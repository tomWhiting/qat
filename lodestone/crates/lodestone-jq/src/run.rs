use super::{Instruction, MAX_OPS, Op, Query};
use lodestone_json::{Cancelled, Children, Value};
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
    ObjectIteration {
        query: usize,
        input: u64,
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
            Self::Type { .. } | Self::ObjectIteration { .. } => false,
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
        key: &str,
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
                        && name.equals_str_with(key, &mut *cancelled)?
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
            if let Some(child) = frame.children.next_with(&mut *cancelled)? {
                return Ok(Some((frame.resume, child.value)));
            }
            *slot = None;
            self.depth -= 1;
        }
        Ok(None)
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
                && let [
                    Instruction {
                        op: Op::Select(key, text),
                        ..
                    },
                    Instruction {
                        op: Op::Field(project),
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
                let Instruction { op, offset } = self.ops[pc];
                match op {
                    Op::Identity => (),
                    Op::Field(key) => item = self.field(item, key, offset, cancelled)?,
                    Op::Select(key, text) => {
                        let field = self.field(item, key, offset, cancelled)?;
                        if !matches!(field, Output::Source(v) if v.equals_str_with(text, &mut *cancelled)?)
                        {
                            continue 'branch;
                        }
                    }
                    Op::Each => {
                        let invalid = Error::Type {
                            query: offset,
                            input: item.offset(),
                        };
                        let Output::Source(value) = item else {
                            return Err(invalid);
                        };
                        match value.raw()[0] {
                            b'[' => {
                                self.charge(value.raw().len())?;
                                self.frames[self.depth] = Some(Frame {
                                    resume: pc + 1,
                                    children: value.children(),
                                });
                                self.depth += 1;
                                continue 'branch;
                            }
                            b'{' => {
                                return Err(Error::ObjectIteration {
                                    query: offset,
                                    input: value.span().start,
                                });
                            }
                            _ => return Err(invalid),
                        }
                    }
                }
            }
            return self.publish(item, cancelled);
        }
        Ok(None)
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
