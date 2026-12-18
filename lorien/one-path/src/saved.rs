#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "The saved record is capped at 8 MiB and decoded collections at 65536 entries."
)]
use super::*;
use lodestone_json::Value;
use std::fmt::Write;
const MAX: usize = 8 * 1024 * 1024;
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}
fn num(n: f64) -> String {
    if n == 0. {
        return "0".into();
    }
    if !(1e-6..1e21).contains(&n.abs()) {
        let s = format!("{n:e}");
        if n.abs() >= 1e21 {
            s.replace('e', "e+")
        } else {
            s
        }
    } else {
        n.to_string()
    }
}
fn pair([x, y]: Point) -> String {
    format!("[{},{}]", num(x), num(y))
}
fn id_json(id: &Id) -> String {
    match id {
        Id::Number(n) => n.to_string(),
        Id::Text(s) => quote(s),
    }
}
fn source(out: &mut String, s: &Origin) {
    let _ = write!(
        out,
        "{{\"id\":{},\"range\":{}",
        id_json(&s.id),
        pair(s.range)
    );
    if let Some(parent) = &s.parent {
        out.push_str(",\"parent\":");
        source(out, parent)
    }
    out.push('}')
}
fn encode(out: &mut String, c: &Curve) -> Result<()> {
    match c {
        Curve::Run(r) => {
            let _ = write!(
                out,
                r#"{{"kind":"run","mid":{},"heading":{},"turn":{},"length":{}}}"#,
                pair(r.mid),
                num(r.heading),
                num(r.turn),
                num(r.length)
            );
        }
        Curve::Oval(at, r, a, d) => {
            let _ = write!(
                out,
                r#"{{"kind":"oval","centre":{},"radii":{},"start":{},"sweep":{}}}"#,
                pair(*at),
                pair(*r),
                num(*a),
                num(*d)
            );
        }
        Curve::Knots(v, s) => {
            out.push_str(r#"{"kind":"knots","vertices":["#);
            for (i, &p) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',')
                }
                out.push_str(&pair(p))
            }
            let _ = write!(out, r#"],"smooth":{s}}}"#);
        }
        Curve::Slice(c, r) => {
            out.push_str(r#"{"kind":"slice","base":"#);
            encode(out, c)?;
            let _ = write!(out, r#","range":{}}}"#, pair(*r));
        }
        Curve::Many(v, connect) => {
            out.push_str(r#"{"kind":"many","parts":["#);
            for (i, c) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',')
                }
                encode(out, c)?
            }
            let _ = write!(out, r#"],"connect":{connect}}}"#);
        }
        Curve::Blend(a, b, t, m) => {
            out.push_str(r#"{"kind":"blend","a":"#);
            encode(out, a)?;
            out.push_str(r#","b":"#);
            encode(out, b)?;
            let _ = write!(
                out,
                r#","t":{},"mode":"{}"}}"#,
                num(*t),
                if *m == Mode::Bend { "bend" } else { "straight" }
            );
        }
    }
    require(out.len() <= MAX, "save.bytes", out.len())
}
pub(super) fn fingerprint(c: &Curve) -> Result<Id> {
    let mut s = String::new();
    encode(&mut s, c)?;
    let mut h = s.bytes().fold(2166136261u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    let mut id = String::new();
    loop {
        id.push(char::from(
            b"0123456789abcdefghijklmnopqrstuvwxyz"[(h % 36) as usize],
        ));
        h /= 36;
        if h == 0 {
            break;
        }
    }
    Ok(Id::Text(format!(
        "p{}",
        id.chars().rev().collect::<String>()
    )))
}
fn parse(v: Value<'_>) -> Result<&str> {
    std::str::from_utf8(v.raw()).map_err(|_| "load.invalid UTF-8".into())
}
fn field<'a>(v: Value<'a>, key: &str) -> Result<Value<'a>> {
    let mut hits = v
        .children()
        .filter_map(|c| c.key.filter(|k| k.equals_str(key)).map(|_| c.value));
    let first = hits.next().ok_or_else(|| format!("load.{key} missing"))?;
    if hits.next().is_some() {
        return Err(format!("load.{key} duplicate"));
    }
    Ok(first)
}
fn text(v: Value) -> Result<String> {
    require(v.raw().len() <= 24578, "load.string bytes", v.raw().len())?;
    let mut buf = Vec::new();
    v.decode(|_, s| buf.extend_from_slice(s))
        .map_err(|_| "load.string encoding")?;
    String::from_utf8(buf).map_err(|_| "load.string UTF-8".into())
}
fn boolean(v: Value) -> Result<bool> {
    match v.raw() {
        b"true" => Ok(true),
        b"false" => Ok(false),
        _ => Err("load.expected boolean".into()),
    }
}
fn number(v: Value) -> Result<f64> {
    let n = parse(v)?.parse().map_err(|_| "load.expected number")?;
    require(finite(n), "load.number", n)?;
    Ok(n)
}
fn array<'a, T>(v: Value<'a>, f: impl Fn(Value<'a>) -> Result<T>) -> Result<Vec<T>> {
    if !v.raw().starts_with(b"[") {
        return Err("load.expected array".into());
    }
    let mut a = Vec::new();
    for c in v.children() {
        require(a.len() < LIMIT, "load.array.length", a.len() + 1)?;
        a.push(f(c.value)?)
    }
    Ok(a)
}
fn xy(v: Value) -> Result<Point> {
    let mut it = v.children();
    if !v.raw().starts_with(b"[") {
        return Err("load.expected pair".into());
    }
    let a = number(it.next().ok_or("load.missing x")?.value)?;
    let b = number(it.next().ok_or("load.missing y")?.value)?;
    if it.next().is_some() {
        return Err("load.point.length > 2".into());
    }
    Ok([a, b])
}
fn range(v: Value) -> Result<Point> {
    let [a, b] = xy(field(v, "range")?)?;
    unit("load.range.start", a)?;
    unit("load.range.end", b)?;
    require(b >= a, "load.range.end", b)?;
    Ok([a, b])
}
fn id(v: Value) -> Result<Id> {
    let x = if v.raw().starts_with(b"\"") {
        Id::Text(text(v)?)
    } else {
        let n = number(v)?;
        require(n.fract() == 0., "load.id", n)?;
        Id::Number(n as i64)
    };
    x.check()?;
    Ok(x)
}
fn origin(v: Value, key: &str, depth: u32) -> Result<Option<Rc<Origin>>> {
    if !v
        .children()
        .any(|c| c.key.is_some_and(|k| k.equals_str(key)))
    {
        return Ok(None);
    }
    require(depth < 64, "load.source.depth", depth)?;
    let s = field(v, key)?;
    Ok(Some(Rc::new(Origin {
        id: id(field(s, "id")?)?,
        range: range(s)?,
        parent: origin(s, "parent", depth + 1)?,
    })))
}
fn curve(v: Value, depth: u32) -> Result<Link> {
    require(depth < 64, "load.curve.depth", depth)?;
    let f = |k| field(v, k);
    let n = |k| number(f(k)?);
    let p = |k| xy(f(k)?);
    let child = |k| curve(f(k)?, depth + 1);
    Ok(Rc::new(match text(f("kind")?)?.as_str() {
        "run" => {
            let length = n("length")?;
            let turn = n("turn")?;
            require(turn.abs() <= 1024. * TAU, "load.turn", turn)?;
            require(length >= 0., "load.length", length)?;
            Curve::Run(Run {
                mid: p("mid")?,
                heading: n("heading")?,
                turn,
                length,
            })
        }
        "oval" => {
            let r = p("radii")?;
            let d = n("sweep")?;
            require(
                r[0] >= 0. && r[1] >= 0. && d.abs() <= 1024. * TAU,
                "load.oval.sweep",
                d,
            )?;
            Curve::Oval(p("centre")?, r, n("start")?, d)
        }
        "knots" => {
            let vertices = array(f("vertices")?, xy)?;
            require(vertices.len() >= 2, "load.vertices.length", vertices.len())?;
            Curve::Knots(vertices, boolean(f("smooth")?)?)
        }
        "slice" => Curve::Slice(child("base")?, range(v)?),
        "many" => {
            let parts = array(f("parts")?, |c| curve(c, depth + 1))?;
            require(!parts.is_empty(), "load.parts.length", 0)?;
            Curve::Many(parts, boolean(f("connect")?)?)
        }
        "blend" => {
            let t = n("t")?;
            unit("load.blend.t", t)?;
            let mode = match text(f("mode")?)?.as_str() {
                "bend" => Mode::Bend,
                "straight" => Mode::Straight,
                _ => return Err("load.blend.mode invalid".into()),
            };
            Curve::Blend(child("a")?, child("b")?, t, mode)
        }
        _ => return Err("load.curve.kind invalid".into()),
    }))
}
impl Path {
    pub fn save(&self) -> Result<String> {
        let mut out = String::from("{\"curve\":");
        encode(&mut out, &self.curve)?;
        let s = self.style();
        let colour = |s: &Option<String>| s.as_deref().map_or_else(|| "null".into(), quote);
        let _ = write!(
            out,
            r#","id":{},"style":{{"stroke":{},"width":{},"fill":{},"opacity":{},"cap":{},"join":{},"scaleStroke":{},"dash":[{}],"offset":{},"rule":{},"miterLimit":{}}}"#,
            id_json(&self.id),
            colour(&s.stroke),
            num(s.width),
            colour(&s.fill),
            num(s.opacity),
            quote(&s.cap),
            quote(&s.join),
            s.scale_stroke,
            s.dash.iter().map(|&n| num(n)).collect::<Vec<_>>().join(","),
            num(s.offset),
            quote(&s.rule),
            num(s.miter_limit)
        );
        if let Some(origin) = &self.source {
            out.push_str(",\"source\":");
            source(&mut out, origin)
        }
        out.push('}');
        require(out.len() <= MAX, "save.bytes", out.len())?;
        Ok(out)
    }
    pub fn load(bytes: &[u8]) -> Result<Self> {
        require(bytes.len() <= MAX, "load.bytes", bytes.len())?;
        let v = Value::parse(bytes).map_err(|e| format!("load.json {e:?}"))?;
        let c = curve(field(v, "curve")?, 0)?;
        c.budget(0, &mut 131072)?;
        let s = field(v, "style")?;
        let f = |k| field(s, k);
        let colour = |k| {
            let x = f(k)?;
            if x.raw() == b"null" {
                Ok(None)
            } else {
                text(x).map(Some)
            }
        };
        let style = Style {
            stroke: colour("stroke")?,
            width: number(f("width")?)?,
            fill: colour("fill")?,
            opacity: number(f("opacity")?)?,
            cap: text(f("cap")?)?,
            join: text(f("join")?)?,
            scale_stroke: boolean(f("scaleStroke")?)?,
            dash: array(f("dash")?, number)?,
            offset: number(f("offset")?)?,
            rule: text(f("rule")?)?,
            miter_limit: number(f("miterLimit")?)?,
        };
        style.check()?;
        Ok(Self {
            curve: c,
            id: id(field(v, "id")?)?,
            style: Rc::new(style),
            source: origin(v, "source", 0)?,
        })
    }
}
