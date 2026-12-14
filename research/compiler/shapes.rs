//! What can a bounded shape analysis prove about field, iterate, pipe and
//! `select(.key == "text")`? An abstract result bounds the shapes, the
//! number of outputs and whether a failure is possible. A concrete
//! evaluator with last-decoded-key-wins lookup is the reference.
//!
//! rustc --edition=2024 --test research/compiler/shapes.rs -o "$scratch/shapes" && "$scratch/shapes"

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Unknown,
    Null,
    /// True, false or a number.
    Scalar,
    /// A known constant, or any string.
    Str(Option<String>),
    /// A union of element shapes. Length is not tracked.
    Array(Vec<Shape>),
    /// Names are decoded. An open object may hold other names.
    Object {
        fields: Vec<(String, Slot)>,
        open: bool,
    },
}

/// Absence stays apart from a source null until a field access reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub may: Vec<Shape>,
    pub absent: bool,
}

/// A pipe is the sequence. The empty program is identity.
pub enum Op {
    Field(&'static str),
    Iter,
    Select(&'static str, &'static str),
}

/// Outputs per run lie in `lo..=hi`, unless a possible failure cuts them short.
#[derive(Debug, PartialEq)]
pub struct Abs {
    pub may: Vec<Shape>,
    pub lo: u32,
    pub hi: Option<u32>,
    pub fail: bool,
}

/// Distinct shapes per site before widening to the general operation.
pub const SHAPES: usize = 4;

fn top() -> Abs {
    Abs {
        may: vec![Shape::Unknown],
        lo: 0,
        hi: None,
        fail: true,
    }
}

fn join(into: &mut Vec<Shape>, shape: Shape) {
    if !into.contains(&shape) {
        into.push(shape);
    }
}

// A passed comparison proves an object whose decoded key holds the text.
fn narrowed(fields: &[(String, Slot)], open: bool, key: &str, text: &str) -> Shape {
    let mut fields: Vec<_> = fields.iter().filter(|f| f.0 != key).cloned().collect();
    let exact = Slot {
        may: vec![Shape::Str(Some(text.into()))],
        absent: false,
    };
    fields.push((key.into(), exact));
    Shape::Object { fields, open }
}

// Shapes out, then the output bounds for one input, then possible failure.
fn step(op: &Op, shape: &Shape) -> (Vec<Shape>, u32, Option<u32>, bool) {
    match (op, shape) {
        (Op::Field(_), Shape::Unknown) => (vec![Shape::Unknown], 0, Some(1), true),
        (Op::Field(_), Shape::Null) => (vec![Shape::Null], 1, Some(1), false),
        (Op::Field(key), Shape::Object { fields, open }) => {
            let may = match fields.iter().find(|f| f.0 == *key) {
                Some((_, field)) => {
                    let mut may = field.may.clone();
                    if field.absent {
                        join(&mut may, Shape::Null);
                    }
                    may
                }
                None if *open => vec![Shape::Unknown],
                None => vec![Shape::Null],
            };
            (may, 1, Some(1), false)
        }
        (Op::Iter, Shape::Unknown) => (vec![Shape::Unknown], 0, None, true),
        (Op::Iter, Shape::Array(items)) => (items.clone(), 0, None, false),
        (Op::Iter, Shape::Object { open: true, .. }) => (vec![Shape::Unknown], 0, None, false),
        (
            Op::Iter,
            Shape::Object {
                fields,
                open: false,
            },
        ) => {
            let mut may = vec![];
            for (_, field) in fields {
                // A missing name emits nothing, even for an optional slot.
                for shape in &field.may {
                    join(&mut may, shape.clone());
                    if may.len() > SHAPES {
                        return (vec![Shape::Unknown], 0, None, true);
                    }
                }
            }
            (may, 0, None, false)
        }
        (Op::Select(key, text), Shape::Unknown) => {
            (vec![narrowed(&[], true, key, text)], 0, Some(1), true)
        }
        (Op::Select(..), Shape::Null) => (vec![], 0, Some(0), false),
        (Op::Select(key, text), Shape::Object { fields, open }) => {
            let exact = Shape::Str(Some((*text).into()));
            let (can, must) = match fields.iter().find(|f| f.0 == *key) {
                Some((_, f)) => (
                    f.may
                        .iter()
                        .any(|s| matches!(s, Shape::Unknown | Shape::Str(None)) || *s == exact),
                    !f.absent && f.may == [exact.clone()],
                ),
                None => (*open, false),
            };
            if can {
                (
                    vec![narrowed(fields, *open, key, text)],
                    u32::from(must),
                    Some(1),
                    false,
                )
            } else {
                (vec![], 0, Some(0), false)
            }
        }
        _ => (vec![], 0, Some(0), true),
    }
}

/// Spend one step per shape per operation. Out of steps or shapes, widen.
pub fn analyse(ops: &[Op], input: Vec<Shape>, mut steps: usize) -> Abs {
    let mut abs = Abs {
        may: input,
        lo: 1,
        hi: Some(1),
        fail: false,
    };
    for op in ops {
        let (mut may, mut lo, mut hi) = (Vec::new(), u32::from(!abs.may.is_empty()), Some(0));
        for shape in &abs.may {
            if steps == 0 {
                return top();
            }
            steps -= 1;
            let (out, min, max, fail) = step(op, shape);
            out.into_iter().for_each(|s| join(&mut may, s));
            lo = lo.min(min);
            hi = hi.zip(max).map(|(a, b): (u32, u32)| a.max(b));
            abs.fail |= fail;
        }
        if may.len() > SHAPES {
            return top();
        }
        let product = match (abs.hi, hi) {
            (Some(0), _) | (_, Some(0)) => Some(0),
            (a, b) => a.zip(b).map(|(a, b)| a.saturating_mul(b)),
        };
        abs = Abs {
            may,
            lo: abs.lo * lo,
            hi: product,
            fail: abs.fail,
        };
    }
    abs
}

/// Reference values. Object keys keep their raw spelling and source order.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Null,
    Bool(bool),
    Num(i64),
    Str(String),
    Arr(Vec<Val>),
    Obj(Vec<(&'static str, Val)>),
}

fn decode(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find("\\u") {
        let unit = u32::from_str_radix(&rest[i + 2..i + 6], 16).expect("hex escape");
        out.push_str(&rest[..i]);
        out.push(char::from_u32(unit).expect("scalar escape"));
        rest = &rest[i + 6..];
    }
    out + rest
}

fn get<'a>(value: &'a Val, key: &str) -> Option<&'a Val> {
    let Val::Obj(members) = value else {
        return None;
    };
    members
        .iter()
        .rev()
        .find(|m| decode(m.0) == key)
        .map(|m| &m.1)
}

/// Outputs reach the caller before a later error.
pub fn run(ops: &[Op], value: &Val, out: &mut Vec<Val>) -> Result<(), ()> {
    let Some((op, rest)) = ops.split_first() else {
        out.push(value.clone());
        return Ok(());
    };
    match (op, value) {
        (Op::Field(key), Val::Obj(_) | Val::Null) => {
            run(rest, get(value, key).unwrap_or(&Val::Null), out)
        }
        (Op::Iter, Val::Arr(items)) => items.iter().try_for_each(|item| run(rest, item, out)),
        (Op::Iter, Val::Obj(members)) => {
            for (i, (raw, _)) in members.iter().enumerate() {
                let name = decode(raw);
                if members[..i].iter().all(|m| decode(m.0) != name) {
                    run(rest, get(value, &name).expect("last occurrence"), out)?;
                }
            }
            Ok(())
        }
        (Op::Select(key, text), Val::Obj(_) | Val::Null) => match get(value, key) {
            Some(Val::Str(found)) if found == text => run(rest, value, out),
            _ => Ok(()),
        },
        _ => Err(()),
    }
}

pub fn fits(shape: &Shape, value: &Val) -> bool {
    match (shape, value) {
        (Shape::Unknown, _)
        | (Shape::Null, Val::Null)
        | (Shape::Scalar, Val::Bool(_) | Val::Num(_)) => true,
        (Shape::Str(text), Val::Str(found)) => text.as_ref().is_none_or(|t| t == found),
        (Shape::Array(may), Val::Arr(items)) => {
            items.iter().all(|i| may.iter().any(|s| fits(s, i)))
        }
        (Shape::Object { fields, open }, Val::Obj(members)) => {
            let known = |raw: &str| fields.iter().any(|f| f.0 == decode(raw));
            fields.iter().all(|(name, field)| match get(value, name) {
                Some(found) => field.may.iter().any(|s| fits(s, found)),
                None => field.absent,
            }) && (*open || members.iter().all(|m| known(m.0)))
        }
        _ => false,
    }
}

/// The exact shape of one observed value. The unsound variant trusts raw
/// spellings and the first occurrence, as a byte-level key probe would.
pub fn observe(value: &Val, raw_first: bool) -> Shape {
    match value {
        Val::Null => Shape::Null,
        Val::Bool(_) | Val::Num(_) => Shape::Scalar,
        Val::Str(text) => Shape::Str(Some(text.clone())),
        Val::Arr(items) => {
            let mut may = Vec::new();
            items
                .iter()
                .for_each(|item| join(&mut may, observe(item, raw_first)));
            Shape::Array(may)
        }
        Val::Obj(members) => {
            let mut fields: Vec<(String, Slot)> = Vec::new();
            for (raw, _) in members {
                let name = if raw_first {
                    (*raw).to_string()
                } else {
                    decode(raw)
                };
                if fields.iter().all(|f| f.0 != name) {
                    let first = members.iter().find(|m| m.0 == *raw).map(|m| &m.1);
                    let found = if raw_first { first } else { get(value, &name) }.expect("member");
                    fields.push((
                        name,
                        Slot {
                            may: vec![observe(found, raw_first)],
                            absent: false,
                        },
                    ));
                }
            }
            Shape::Object {
                fields,
                open: false,
            }
        }
    }
}

/// Does the claim cover what the reference did with this input?
pub fn holds(abs: &Abs, ops: &[Op], value: &Val) -> bool {
    let mut out = Vec::new();
    let failed = run(ops, value, &mut out).is_err();
    let count = u32::try_from(out.len()).expect("small case");
    out.iter().all(|o| abs.may.iter().any(|s| fits(s, o)))
        && abs.hi.is_none_or(|hi| count <= hi)
        && if failed { abs.fail } else { abs.lo <= count }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::{Op::*, Val::*};

    const QUERY: [Op; 4] = [
        Field("messages"),
        Iter,
        Select("role", "assistant"),
        Field("content"),
    ];
    const MESSAGE: [Op; 2] = [Select("role", "assistant"), Field("content")];

    fn text(s: &str) -> Val {
        Str(s.into())
    }
    fn any_string() -> Slot {
        Slot {
            may: vec![Shape::Str(None)],
            absent: false,
        }
    }
    fn messages(may: Vec<Shape>) -> Vec<Shape> {
        let field = Slot {
            may: vec![Shape::Array(may)],
            absent: false,
        };
        vec![Shape::Object {
            fields: vec![("messages".into(), field)],
            open: false,
        }]
    }
    fn open(fields: Vec<(String, Slot)>) -> Shape {
        Shape::Object { fields, open: true }
    }

    #[test]
    fn iterate_objects_in_first_name_order_with_the_last_values() {
        for (fields, expected) in [
            (
                vec![("a", Num(0)), ("b", Null), (r"\u0061", Num(2))],
                vec![Num(2), Null],
            ),
            (
                vec![("b", Null), ("a", Num(0)), (r"\u0061", Num(2))],
                vec![Null, Num(2)],
            ),
        ] {
            let object = Obj(fields);
            let mut out = Vec::new();
            run(&[Iter], &object, &mut out).unwrap();
            assert_eq!(out, expected);
            for shape in [observe(&object, false), open(vec![])] {
                let abs = analyse(&[Iter], vec![shape], 4);
                assert!(!abs.fail && holds(&abs, &[Iter], &object));
            }
        }
    }

    #[test]
    fn a_passed_comparison_proves_an_object_and_nothing_about_content() {
        let branches = vec![
            open(vec![("role".into(), any_string())]),
            open(vec![]),
            Shape::Null,
        ];
        let abs = analyse(&QUERY, messages(branches.clone()), 64);
        // No access can fail, so the object check before `.content` can go.
        // Presence and type of content stay unknown. Zero to many outputs.
        assert_eq!(
            abs,
            Abs {
                may: vec![Shape::Unknown],
                lo: 0,
                hi: None,
                fail: false
            }
        );
        for content in [
            None,
            Some(Null),
            Some(Num(7)),
            Some(Bool(false)),
            Some(text("hi")),
            Some(Arr(vec![])),
        ] {
            let mut message = vec![("role", text("assistant"))];
            message.extend(content.map(|c| ("content", c)));
            let doc = Obj(vec![(
                "messages",
                Arr(vec![Null, Obj(vec![]), Obj(message)]),
            )]);
            assert!(holds(&abs, &QUERY, &doc), "{doc:?}");
        }
        // A scalar branch makes failure possible after earlier outputs.
        let mut mixed = branches;
        mixed.push(Shape::Scalar);
        let abs = analyse(&QUERY, messages(mixed), 64);
        assert!(abs.fail);
        let late = vec![
            Obj(vec![("role", text("assistant")), ("content", Num(1))]),
            Num(2),
        ];
        let doc = Obj(vec![("messages", Arr(late))]);
        let mut out = Vec::new();
        assert_eq!(
            (run(&QUERY, &doc, &mut out), out.as_slice()),
            (Err(()), [Num(1)].as_slice())
        );
        assert!(holds(&abs, &QUERY, &doc));
    }

    #[test]
    fn absence_becomes_null_only_at_the_access() {
        let optional = Slot {
            may: vec![Shape::Str(None)],
            absent: true,
        };
        let closed = Shape::Object {
            fields: vec![("role".into(), any_string()), ("content".into(), optional)],
            open: false,
        };
        let abs = analyse(&MESSAGE, vec![closed], 8);
        assert_eq!(
            abs,
            Abs {
                may: vec![Shape::Str(None), Shape::Null],
                lo: 0,
                hi: Some(1),
                fail: false
            }
        );
        // An exact observation removes the comparison as well: one output.
        let seen = Obj(vec![("role", text("assistant")), ("content", text("hi"))]);
        let abs = analyse(&MESSAGE, vec![observe(&seen, false)], 8);
        assert_eq!(
            abs,
            Abs {
                may: vec![Shape::Str(Some("hi".into()))],
                lo: 1,
                hi: Some(1),
                fail: false
            }
        );
        assert!(holds(&abs, &MESSAGE, &seen));
    }

    #[test]
    fn raw_first_key_narrowing_is_refuted_by_escaped_duplicates() {
        // The escaped spelling decodes to the same name and comes last.
        let hidden = Obj(vec![
            ("role", text("assistant")),
            ("ro\\u006ce", text("user")),
            ("content", Num(1)),
        ]);
        let shown = Obj(vec![
            ("role", text("user")),
            ("ro\\u006ce", text("assistant")),
            ("content", Num(1)),
        ]);
        for (record, outputs) in [(&hidden, 0), (&shown, 1)] {
            let sound = analyse(&MESSAGE, vec![observe(record, false)], 8);
            assert_eq!((sound.lo, sound.hi), (outputs, Some(outputs)));
            assert!(holds(&sound, &MESSAGE, record));
            // Promises an output that never comes, then drops one that does.
            let unsound = analyse(&MESSAGE, vec![observe(record, true)], 8);
            assert_eq!((unsound.lo, unsound.hi), (1 - outputs, Some(1 - outputs)));
            assert!(!holds(&unsound, &MESSAGE, record));
        }
    }

    #[test]
    fn exhaustion_widens_to_the_general_operation() {
        let roles = ["a", "b", "c", "d", "assistant"];
        let role = |r: &str| Slot {
            may: vec![Shape::Str(Some(r.into()))],
            absent: false,
        };
        let branch = |r: &&str| open(vec![("role".into(), role(r)), ((*r).into(), any_string())]);
        let many: Vec<_> = roles.iter().map(branch).collect();
        // Five shapes at one site exceed the cap. So does one step too few.
        assert_eq!(analyse(&QUERY, messages(many.clone()), 64), top());
        assert_eq!(analyse(&QUERY, messages(many[3..].to_vec()), 4), top());
        let exact = analyse(&QUERY, messages(many[3..].to_vec()), 5);
        assert_eq!((&exact.may, exact.fail), (&vec![Shape::Unknown], false));
        let doc = Obj(vec![("messages", Num(0))]);
        assert!(holds(&top(), &QUERY, &doc) && !holds(&exact, &QUERY, &doc));
    }
}
