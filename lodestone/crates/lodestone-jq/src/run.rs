use super::{Instruction, Literal, MAX_OPS, Name, Op, Query, RING, number};
use lodestone_json::{Cancelled, Child, Children, Value};
use std::iter::FusedIterator;

/// Limits cover execution on one already validated input. The host owns
/// validation, lifetime of the backing record and result serialization.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Maximum raw length of the supplied value.
    pub input_bytes: usize,
    /// One per instruction plus the full size of each object or array
    /// opened for traversal, charged before inspecting its contents.
    pub work: usize,
    pub outputs: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            input_bytes: 1 << 20,
            work: 16 << 20,
            outputs: 65536,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    InputBytes,
    Work,
    Outputs,
    /// Offsets in query and record bytes. A computed null has no source.
    Type {
        query: usize,
        input: Option<u64>,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum Output<'a> {
    Source(Value<'a>),
    /// Accessing a missing field or indexing null produces a new null.
    Null,
}

impl From<Cancelled> for Error {
    fn from(_: Cancelled) -> Self {
        Self::Cancelled
    }
}

impl Error {
    /// A safety cap or cancellation cut this attempt short. Its prefix
    /// cannot stand in for an exhausted stream or a language error.
    #[must_use]
    pub const fn is_incomplete(self) -> bool {
        match self {
            Self::Cancelled | Self::InputBytes | Self::Work | Self::Outputs => true,
            Self::Type { .. } => false,
        }
    }
}

impl<'a> Output<'a> {
    #[must_use]
    pub const fn raw(self) -> &'a [u8] {
        match self {
            Self::Source(value) => value.raw(),
            Self::Null => b"null",
        }
    }

    const fn offset(self) -> Option<u64> {
        match self {
            Self::Source(value) => Some(value.span().start),
            Self::Null => None,
        }
    }
}

struct Frame<'a> {
    resume: usize,
    children: Children<'a>,
    /// For an object, the object itself and the position of the next member.
    object: Option<(Value<'a>, usize)>,
}

/// A depth-first cursor. Every active iterator corresponds to a distinct
/// array instruction. No future result is evaluated until the next pull.
pub struct Run<'q, 'a, const N: usize = MAX_OPS> {
    ops: &'q [Instruction<'q>],
    initial: Option<Value<'a>>,
    frames: [Option<Frame<'a>>; N],
    depth: usize,
    remaining: Limits,
}

impl Query<'_> {
    /// Start an independent run. Drop it at any output to release the cursor.
    #[must_use]
    pub fn run<'a>(&self, input: Value<'a>, limits: Limits) -> Run<'_, 'a> {
        self.start(input, limits)
    }

    fn start<'a, const N: usize>(&self, input: Value<'a>, limits: Limits) -> Run<'_, 'a, N> {
        Run {
            ops: &self.ops[..self.len],
            initial: Some(input),
            frames: [const { None }; N],
            depth: 0,
            remaining: limits,
        }
    }

    /// Stop at the first result other than null or false. Never request
    /// an error or result after that point. Use a single iterator frame
    /// when the complete program contains at most one array iteration.
    ///
    /// # Errors
    /// Return the first evaluation error or interruption before a decision.
    pub fn any_truthy(
        &self,
        input: Value<'_>,
        limits: Limits,
        cancelled: impl FnMut() -> bool,
    ) -> Result<bool, Error> {
        if self.iterators > 1 {
            self.run(input, limits).truthy(cancelled)
        } else {
            self.start::<1>(input, limits).truthy(cancelled)
        }
    }
}

impl<'a, const N: usize> Run<'_, 'a, N> {
    fn truthy(&mut self, mut cancelled: impl FnMut() -> bool) -> Result<bool, Error> {
        while let Some(o) = self.pull(&mut cancelled)? {
            if !matches!(o.raw(), b"null" | b"false") {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Logical work left after the last successful charge. A rejected
    /// charge does not spend any part of the requested amount.
    #[must_use]
    pub const fn remaining_work(&self) -> usize {
        self.remaining.work
    }

    fn charge(&mut self, units: usize) -> Result<(), Error> {
        self.remaining.work = self.remaining.work.checked_sub(units).ok_or(Error::Work)?;
        Ok(())
    }

    fn field(
        &mut self,
        item: Output<'a>,
        key: Name<'_>,
        query: usize,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Output<'a>, Error> {
        let Output::Source(value) = item else {
            return Ok(Output::Null);
        };
        match value.raw()[0] {
            b'n' => Ok(Output::Null),
            b'{' => {
                self.charge(value.raw().len())?;
                let mut result = Output::Null;
                let mut children = value.children();
                while let Some(child) = children.next_with(&mut *cancelled)? {
                    if let Some(name) = child.key
                        && match key {
                            Name::Ident(key) => name.equals_str_with(key, &mut *cancelled)?,
                            Name::Quoted(key) => name.same_name_with(key, &mut *cancelled)?,
                        }
                    {
                        result = Output::Source(child.value);
                    }
                }
                Ok(result)
            }
            _ => Err(Error::Type {
                query,
                input: item.offset(),
            }),
        }
    }

    /// The array to index, or the result for null and the error for any
    /// other kind. Nothing is charged for a value that is not an array.
    const fn array(item: Output<'a>, query: usize) -> Result<Result<Value<'a>, Output<'a>>, Error> {
        let Output::Source(value) = item else {
            return Ok(Err(Output::Null));
        };
        match value.raw()[0] {
            b'n' => Ok(Err(Output::Null)),
            b'[' => Ok(Ok(value)),
            _ => Err(Error::Type {
                query,
                input: item.offset(),
            }),
        }
    }

    /// Charge the array once before scanning, then stop at the element.
    /// A missing element and an earlier stop pay the same opening charge.
    fn index(
        &mut self,
        item: Output<'a>,
        position: usize,
        query: usize,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Output<'a>, Error> {
        let value = match Self::array(item, query)? {
            Ok(value) => value,
            Err(result) => return Ok(result),
        };
        self.charge(value.raw().len())?;
        let mut children = value.children();
        let mut seen = 0_usize;
        while let Some(child) = children.next_with(&mut *cancelled)? {
            if seen == position {
                return Ok(Output::Source(child.value));
            }
            seen += 1;
        }
        Ok(Output::Null)
    }

    /// Up to [`RING`] from the end, one pass retains the latest elements in
    /// fixed storage and costs one opening. Further back, count and then
    /// fetch, charging both openings before the first scan.
    fn last(
        &mut self,
        item: Output<'a>,
        back: usize,
        query: usize,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Output<'a>, Error> {
        let value = match Self::array(item, query)? {
            Ok(value) => value,
            Err(result) => return Ok(result),
        };
        let len = value.raw().len();
        let mut children = value.children();
        let mut count = 0_usize;
        if back <= RING {
            self.charge(len)?;
            let mut ring = [None; RING];
            while let Some(child) = children.next_with(&mut *cancelled)? {
                ring[count % RING] = Some(child.value);
                count += 1;
            }
            let Some(target) = count.checked_sub(back) else {
                return Ok(Output::Null);
            };
            return Ok(ring[target % RING].map_or(Output::Null, Output::Source));
        }
        self.charge(len.checked_mul(2).ok_or(Error::Work)?)?;
        while children.next_with(&mut *cancelled)?.is_some() {
            count += 1;
        }
        let Some(target) = count.checked_sub(back) else {
            return Ok(Output::Null);
        };
        let mut children = value.children();
        let mut seen = 0_usize;
        while let Some(child) = children.next_with(&mut *cancelled)? {
            if seen == target {
                return Ok(Output::Source(child.value));
            }
            seen += 1;
        }
        Ok(Output::Null)
    }

    fn branch(
        &mut self,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Option<(usize, Value<'a>)>, Error> {
        if let Some(input) = self.initial.take() {
            return Ok(Some((0, input)));
        }
        while self.depth != 0 {
            let slot = &mut self.frames[self.depth - 1];
            let frame = slot.as_mut().expect("one frame per active iterator");
            let resume = frame.resume;
            let Some(child) = frame.children.next_with(&mut *cancelled)? else {
                *slot = None;
                self.depth -= 1;
                continue;
            };
            let member = frame.object.as_mut().map(|(object, next)| {
                let at = *next;
                *next += 1;
                (*object, at)
            });
            let Some((object, at)) = member else {
                return Ok(Some((resume, child.value)));
            };
            if let Some(value) = self.member(object, at, child, cancelled)? {
                return Ok(Some((resume, value)));
            }
        }
        Ok(None)
    }

    /// jq order: the first occurrence of each decoded name, with the value
    /// of its last occurrence. A later duplicate produces nothing. Each
    /// member costs one rescan, charged as a full opening before it starts.
    /// A name comparison scans at most the shorter spelling and its quotes,
    /// so a rescan's comparisons stay within the object's bytes.
    fn member(
        &mut self,
        object: Value<'a>,
        at: usize,
        child: Child<'a>,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Option<Value<'a>>, Error> {
        self.charge(object.raw().len())?;
        let name = child.key.expect("object members have names");
        let mut last = child.value;
        let mut members = object.children();
        let mut index = 0_usize;
        while let Some(other) = members.next_with(&mut *cancelled)? {
            if index != at {
                let other_name = other.key.expect("object members have names");
                if name.same_name_with(other_name, &mut *cancelled)? {
                    if index < at {
                        return Ok(None);
                    }
                    last = other.value;
                }
            }
            index += 1;
        }
        Ok(Some(last))
    }

    /// Pull one output. Check before each branch, within child traversal
    /// and string equality, and immediately before committing an output.
    /// Validation is a host responsibility. See [`Value::parse_with`].
    ///
    /// # Errors
    /// Any cancellation, budget or evaluation error ends this run.
    pub fn pull(
        &mut self,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Option<Output<'a>>, Error> {
        let result = self.evaluate(&mut cancelled);
        if result.is_err() {
            self.initial = None;
            self.depth = 0;
        }
        result
    }

    fn evaluate(
        &mut self,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Option<Output<'a>>, Error> {
        'branch: while self.initial.is_some() || self.depth > 0 {
            // A terminal select and projection can share one object walk.
            // try_pair_with supplies the branch entry cancellation check.
            if N == 1
                && self.depth != 0
                && let Some(frame) = self.frames[0].as_mut()
                && frame.object.is_none()
                && let [
                    Instruction {
                        op: Op::Select(key, text),
                        ..
                    },
                    Instruction {
                        op: Op::Field(project),
                        optional: false,
                        ..
                    },
                ] = &self.ops[frame.resume..]
                && let Some(pair) = frame
                    .children
                    .try_pair_with([key, project], &mut *cancelled)?
            {
                let len = pair.object.raw().len();
                self.charge(1)?;
                self.charge(len)?;
                if !pair.first_equals_with(text, &mut *cancelled)? {
                    continue;
                }
                // The second lookup still costs its original logical work.
                self.charge(1)?;
                self.charge(len)?;
                return self.publish(
                    pair.fields[1].map_or(Output::Null, Output::Source),
                    cancelled,
                );
            }
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let Some((start, input)) = self.branch(cancelled)? else {
                break;
            };
            if start == 0 && input.raw().len() > self.remaining.input_bytes {
                return Err(Error::InputBytes);
            }
            let mut item = Output::Source(input);
            for pc in start..self.ops.len() {
                self.charge(1)?;
                let Instruction {
                    op,
                    offset,
                    optional,
                } = self.ops[pc];
                let step = match op {
                    Op::Field(key) => self.field(item, Name::Ident(key), offset, cancelled),
                    Op::Quoted(key) => self.field(item, Name::Quoted(key), offset, cancelled),
                    Op::Index(position) => self.index(item, position, offset, cancelled),
                    Op::FromEnd(back) => self.last(item, back, offset, cancelled),
                    _ => Ok(item),
                };
                // Only a wrong kind at this instruction is optional.
                item = match step {
                    Err(Error::Type { .. }) if optional => continue 'branch,
                    step => step?,
                };
                match op {
                    Op::Identity | Op::Field(_) | Op::Quoted(_) | Op::Index(_) | Op::FromEnd(_) => {
                    }
                    Op::Select(..) | Op::Compare { .. } | Op::Has(_) => {
                        if !self.test(item, op, offset, cancelled)? {
                            continue 'branch;
                        }
                    }
                    Op::Each => {
                        // Either a new frame or a skipped branch.
                        self.iterate(item, pc, offset, optional)?;
                        continue 'branch;
                    }
                }
            }
            return self.publish(item, cancelled);
        }
        Ok(None)
    }

    /// Whether a selection keeps its input. Errors are those of the field
    /// lookup, so presence and comparison share kind errors and charges.
    /// Only a string equals text, and names and string values share
    /// decoded equality. A number literal also charges its own length,
    /// which bounds the query side of an exact decimal comparison.
    fn test(
        &mut self,
        item: Output<'a>,
        op: Op<'_>,
        offset: usize,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<bool, Error> {
        let (key, literal, negate) = match op {
            Op::Select(key, text) => {
                let field = self.field(item, Name::Ident(key), offset, cancelled)?;
                return Ok(
                    matches!(field, Output::Source(v) if v.equals_str_with(text, &mut *cancelled)?),
                );
            }
            // A member holding null is a source value. Absence, a null
            // input and a computed null are not.
            Op::Has(key) => {
                let field = self.field(item, key, offset, cancelled)?;
                return Ok(matches!(field, Output::Source(_)));
            }
            Op::Compare {
                key,
                literal,
                negate,
            } => (key, literal, negate),
            _ => unreachable!("only selections are tested"),
        };
        let field = self.field(item, key, offset, cancelled)?;
        let equal = match (literal, field) {
            (Literal::Null, Output::Null) => true,
            (Literal::Null, Output::Source(v)) => v.raw() == b"null",
            (Literal::True, Output::Source(v)) => v.raw() == b"true",
            (Literal::False, Output::Source(v)) => v.raw() == b"false",
            (Literal::Constant(text), Output::Source(v)) if text.raw()[0] == b'"' => {
                v.raw()[0] == b'"' && v.same_name_with(text, &mut *cancelled)?
            }
            (Literal::Constant(number), field) if number.raw()[0] != b'"' => {
                self.charge(number.raw().len())?;
                match field {
                    Output::Source(v) if matches!(v.raw()[0], b'-' | b'0'..=b'9') => {
                        let mut pace = number::Pace::new(cancelled);
                        let constant = number::Number::locate(number.raw(), &mut pace)?;
                        let located = number::Number::locate(v.raw(), &mut pace)?;
                        number::equal(&located, &constant, &mut pace)?
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        Ok(equal != negate)
    }

    /// Open a frame for an array or object, charged in full. An optional
    /// iteration skips only a wrong kind.
    fn iterate(
        &mut self,
        item: Output<'a>,
        pc: usize,
        query: usize,
        optional: bool,
    ) -> Result<(), Error> {
        let invalid = Error::Type {
            query,
            input: item.offset(),
        };
        let Output::Source(value) = item else {
            return if optional { Ok(()) } else { Err(invalid) };
        };
        match value.raw()[0] {
            b'[' => {
                self.charge(value.raw().len())?;
                self.frames[self.depth] = Some(Frame {
                    resume: pc + 1,
                    children: value.children(),
                    object: None,
                });
                self.depth += 1;
                Ok(())
            }
            b'{' => {
                self.charge(value.raw().len())?;
                self.frames[self.depth] = Some(Frame {
                    resume: pc + 1,
                    children: value.children(),
                    object: Some((value, 0)),
                });
                self.depth += 1;
                Ok(())
            }
            _ if optional => Ok(()),
            _ => Err(invalid),
        }
    }

    fn publish(
        &mut self,
        item: Output<'a>,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Option<Output<'a>>, Error> {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        self.remaining.outputs = self
            .remaining
            .outputs
            .checked_sub(1)
            .ok_or(Error::Outputs)?;
        Ok(Some(item))
    }
}

impl<'a> Iterator for Run<'_, 'a> {
    type Item = Result<Output<'a>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        self.pull(|| false).transpose()
    }
}

impl FusedIterator for Run<'_, '_> {}

#[cfg(test)]
#[path = "membership.rs"]
mod membership;
