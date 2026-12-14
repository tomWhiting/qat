//! One resumable array walk. Fuse two lookups without fusing their
//! logical charges. Specialisation may change the number of cancellation
//! checks. Every walk remains interruptible, including before publication.
use super::keys::Keys;
use lodestone_jq::{Error, Limits, Output, Plan, Run};
use lodestone_json::{Children, Value};

enum State<'q, 'a> {
    Start(Value<'a>),
    Messages(Children<'a>),
    Object(Run<'q, 'a, 1>),
    Done,
}

pub struct Fused<'a, 'q, K> {
    plan: &'q Plan<'q>,
    keys: &'q K,
    state: State<'q, 'a>,
    remaining: Limits,
}

impl<'a, 'q, K: Keys> Fused<'a, 'q, K> {
    #[must_use]
    pub const fn new(plan: &'q Plan<'q>, keys: &'q K, input: Value<'a>, limits: Limits) -> Self {
        Self {
            plan,
            keys,
            state: State::Start(input),
            remaining: limits,
        }
    }

    /// Logical work left after the last successful charge.
    #[must_use]
    pub const fn remaining_work(&self) -> usize {
        self.remaining.work
    }

    /// Pull one output, as [`lodestone_jq::Run::pull`] would.
    ///
    /// # Errors
    /// Any cancellation, budget or evaluation error ends this cursor.
    pub fn pull(
        &mut self,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Option<Output<'a>>, Error> {
        let result = self.evaluate(&mut cancelled);
        if result.is_err() {
            self.state = State::Done;
        }
        result
    }

    fn charge(&mut self, units: usize) -> Result<(), Error> {
        self.remaining.work = self.remaining.work.checked_sub(units).ok_or(Error::Work)?;
        Ok(())
    }

    fn evaluate(
        &mut self,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Option<Output<'a>>, Error> {
        loop {
            let message = match &mut self.state {
                State::Done => return Ok(None),
                State::Start(root) => {
                    let root = *root;
                    if cancelled() {
                        return Err(Error::Cancelled);
                    }
                    if root.raw().len() > self.remaining.input_bytes {
                        return Err(Error::InputBytes);
                    }
                    self.state = self.messages(root, cancelled)?;
                    continue;
                }
                State::Object(run) => {
                    let result = run.pull(cancelled);
                    self.remaining.work = run.remaining_work();
                    return result;
                }
                State::Messages(children) => {
                    if cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let word = self.keys.element(children.window(), self.plan);
                    if word != 0 {
                        let len = usize::from(word as u16);
                        let projection = children.commit_object(
                            len,
                            (word >> 32) as u16 as usize,
                            (word >> 48) as u16 as usize,
                        );
                        self.charge(1)?;
                        self.charge(len)?;
                        if word & (1 << 16) == 0 {
                            continue;
                        }
                        return self.publish(len, projection, cancelled);
                    }
                    if let Some(spent) = K::OFFER
                        && let Some(pair) = children.after_probe(
                            [self.plan.test, self.plan.project],
                            spent,
                            &mut *cancelled,
                        )?
                    {
                        let len = pair.object.raw().len();
                        self.charge(1)?;
                        self.charge(len)?;
                        if pair.first_equals_with(self.plan.expected, &mut *cancelled)? {
                            return self.publish(len, pair.fields[1], cancelled);
                        }
                        continue;
                    }
                    let Some(child) = children.next_with(&mut *cancelled)? else {
                        self.state = State::Done;
                        return Ok(None);
                    };
                    child.value
                }
            };
            if let Some(output) = self.message(message, cancelled)? {
                return Ok(Some(output));
            }
        }
    }

    /// Root lookup then iteration, including every charge and error position.
    fn messages(
        &mut self,
        root: Value<'a>,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<State<'q, 'a>, Error> {
        self.charge(1)?;
        let [array, each, _] = self.plan.offsets;
        let field = match root.raw()[0] {
            b'n' => None,
            b'{' => {
                self.charge(root.raw().len())?;
                let mut found = None;
                let mut children = root.children();
                while let Some(child) = children.next_with(&mut *cancelled)? {
                    if let Some(key) = child.key
                        && key.equals_str_with(self.plan.array, &mut *cancelled)?
                    {
                        found = Some(child.value);
                    }
                }
                found
            }
            _ => {
                return Err(Error::Type {
                    query: array,
                    input: Some(root.span().start),
                });
            }
        };
        self.charge(1)?;
        // A missing field is a computed null without a source offset.
        let Some(value) = field else {
            return Err(Error::Type {
                query: each,
                input: None,
            });
        };
        match value.raw()[0] {
            b'[' => {
                self.charge(value.raw().len())?;
                Ok(State::Messages(value.children()))
            }
            b'{' => Ok(State::Object(
                self.plan.resume_object(value, self.remaining)?,
            )),
            _ => Err(Error::Type {
                query: each,
                input: Some(value.span().start),
            }),
        }
    }

    /// `select(.role == "assistant") | .content` for one array element.
    fn message(
        &mut self,
        item: Value<'a>,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Option<Output<'a>>, Error> {
        self.charge(1)?;
        let (role, content) = match item.raw()[0] {
            b'n' => return Ok(None),
            b'{' => {
                self.charge(item.raw().len())?;
                let (mut role, mut content) = (None, None);
                let mut children = item.children();
                while let Some(child) = children.next_with(&mut *cancelled)? {
                    let Some(key) = child.key else { continue };
                    // One member can fill both slots. Later decoded keys
                    // overwrite earlier matches independently.
                    let mask = self.keys.lookup(key, self.plan, cancelled)?;
                    if mask & 1 != 0 {
                        role = Some(child.value);
                    }
                    if mask & 2 != 0 {
                        content = Some(child.value);
                    }
                }
                (role, content)
            }
            _ => {
                return Err(Error::Type {
                    query: self.plan.offsets[2],
                    input: Some(item.span().start),
                });
            }
        };
        let Some(role) = role else {
            return Ok(None);
        };
        if !role.equals_str_with(self.plan.expected, &mut *cancelled)? {
            return Ok(None);
        }
        self.publish(item.raw().len(), content, cancelled)
    }

    // Reproduce both charges for the projection even when the physical
    // second walk has disappeared. Only this point can publish an item.
    fn publish(
        &mut self,
        len: usize,
        content: Option<Value<'a>>,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Option<Output<'a>>, Error> {
        self.charge(1)?;
        self.charge(len)?;
        if cancelled() {
            return Err(Error::Cancelled);
        }
        self.remaining.outputs = self
            .remaining
            .outputs
            .checked_sub(1)
            .ok_or(Error::Outputs)?;
        Ok(Some(content.map_or(Output::Null, Output::Source)))
    }
}
