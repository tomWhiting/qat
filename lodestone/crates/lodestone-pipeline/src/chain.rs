//! Statically composed operators. A grant applies to the entire pull,
//! including discarded inputs. There is no eager intermediate collection.
use super::{Account, Action, Error, Failure, Operator, Stage};
use std::marker::PhantomData;

pub enum Event<T> {
    Item(T),
    Yield,
    End,
    Limit(usize),
}

pub struct Turn<'a> {
    pub(super) account: &'a mut Account,
    pub(super) grant: usize,
    pub(super) cancelled: &'a mut dyn FnMut() -> bool,
    /// Logical stage of the most recent unit this turn paid for.
    pub(super) charged: Option<usize>,
}

impl Turn<'_> {
    fn advance<E>(&mut self, stage: usize, record: usize) -> Result<bool, Error<E>> {
        if self.grant == 0 {
            return Ok(false);
        }
        if (self.cancelled)() {
            return Err(Error {
                stage,
                record,
                ordinal: self.account.ordinal,
                failure: Failure::Cancelled,
            });
        }
        if self.account.remaining.work == 0 {
            return Err(Error {
                stage,
                record,
                ordinal: self.account.ordinal,
                failure: Failure::Work,
            });
        }
        self.grant -= 1;
        self.account.remaining.work -= 1;
        self.charged = Some(stage);
        Ok(true)
    }
}

/// Port types of a compiled plan. Use this bound to return a plan from a
/// factory. Extensions implement [`Stage`].
pub trait Chain {
    type Input: Copy;
    type Error: Copy;
    type Output;
    #[doc(hidden)]
    type State;
    #[doc(hidden)]
    fn initial(&self) -> Self::State;
    #[doc(hidden)]
    fn describe(&self, visit: &mut dyn FnMut(Operator));
    #[doc(hidden)]
    fn drive(
        &self,
        state: &mut Self::State,
        input: &[Result<Self::Input, Self::Error>],
        turn: &mut Turn<'_>,
    ) -> Result<Event<Self::Output>, Error<Self::Error>>;
}

pub struct Source<I, E>(pub(super) PhantomData<(I, E)>);

impl<I: Copy, E: Copy> Chain for Source<I, E> {
    type Input = I;
    type Error = E;
    type Output = I;
    type State = ();
    fn initial(&self) {}
    fn describe(&self, visit: &mut dyn FnMut(Operator)) {
        visit(Operator::Source);
    }
    fn drive(
        &self,
        (): &mut (),
        input: &[Result<I, E>],
        turn: &mut Turn<'_>,
    ) -> Result<Event<I>, Error<E>> {
        let record = turn.account.next;
        if record == input.len() {
            return Ok(Event::End);
        }
        turn.account.ordinal = 0;
        if !turn.advance(0, record)? {
            return Ok(Event::Yield);
        }
        turn.account.next += 1;
        let item = input[record].map_err(|e| Error {
            stage: 0,
            record,
            ordinal: turn.account.ordinal,
            failure: Failure::Source(e),
        })?;
        turn.account.passed[0] += 1;
        Ok(Event::Item(item))
    }
}

pub struct Take<C> {
    pub(super) prev: C,
    pub(super) count: usize,
    pub(super) index: usize,
}

impl<C: Chain> Chain for Take<C> {
    type Input = C::Input;
    type Error = C::Error;
    type Output = C::Output;
    type State = Option<C::State>;
    fn initial(&self) -> Self::State {
        (self.count != 0).then(|| self.prev.initial())
    }
    fn describe(&self, visit: &mut dyn FnMut(Operator)) {
        self.prev.describe(visit);
        visit(Operator::Limit(self.count));
    }
    fn drive(
        &self,
        state: &mut Self::State,
        input: &[Result<Self::Input, Self::Error>],
        turn: &mut Turn<'_>,
    ) -> Result<Event<Self::Output>, Error<Self::Error>> {
        let Some(upstream) = state else {
            return Ok(Event::Limit(self.index));
        };
        let event = self.prev.drive(upstream, input, turn)?;
        if matches!(event, Event::Item(_)) {
            turn.account.passed[self.index] += 1;
            // Downstream may spend a whole page on this one item.
            if turn.account.passed[self.index] == self.count {
                *state = None;
            }
        }
        Ok(event)
    }
}

pub struct Then<C, S> {
    pub(super) prev: C,
    pub(super) stage: S,
    pub(super) index: usize,
}

impl<C: Chain, S: Stage<C::Output, C::Error>> Chain for Then<C, S> {
    type Input = C::Input;
    type Error = C::Error;
    type Output = S::Output;
    type State = (C::State, Option<S::State>);
    fn initial(&self) -> Self::State {
        (self.prev.initial(), None)
    }
    fn describe(&self, visit: &mut dyn FnMut(Operator)) {
        self.prev.describe(visit);
        visit(Operator::Host {
            name: S::NAME,
            version: S::VERSION,
        });
    }
    fn drive(
        &self,
        (upstream, pending): &mut Self::State,
        input: &[Result<Self::Input, Self::Error>],
        turn: &mut Turn<'_>,
    ) -> Result<Event<Self::Output>, Error<Self::Error>> {
        loop {
            if let Some(state) = pending {
                let stage = self.index;
                let record = turn.account.next - 1;
                if !turn.advance(stage, record)? {
                    return Ok(Event::Yield);
                }
                let mut stopped = false;
                let action = self.stage.step(state, &mut || {
                    stopped = stopped || (turn.cancelled)();
                    stopped
                });
                if stopped {
                    return Err(Error {
                        stage,
                        record,
                        ordinal: turn.account.ordinal,
                        failure: Failure::Cancelled,
                    });
                }
                match action.map_err(|e| Error {
                    stage,
                    record,
                    ordinal: turn.account.ordinal,
                    failure: Failure::Host(e),
                })? {
                    Action::Emit(value) => {
                        turn.account.passed[stage] += 1;
                        return Ok(Event::Item(value));
                    }
                    Action::Continue => (),
                    Action::Done => *pending = None,
                }
            } else {
                match self.prev.drive(upstream, input, turn)? {
                    Event::Item(item) => *pending = Some(self.stage.start(item)),
                    Event::End => return Ok(Event::End),
                    Event::Limit(index) => return Ok(Event::Limit(index)),
                    Event::Yield => return Ok(Event::Yield),
                }
            }
        }
    }
}
