//! Ordered, typed pull pipelines over a closed slice. The host supplies
//! already compiled stages. Plans have no clock, I/O or language dependency.
#![forbid(unsafe_code)]

mod chain;
pub mod ordered;

pub use chain::Chain;
use std::{marker::PhantomData, num::NonZeroUsize};

/// Includes the source. The cursor stores one counter per logical stage.
pub const MAX_STAGES: usize = 16;

/// One bounded operation in a trusted host stage.
pub enum Action<T> {
    Emit(T),
    /// Progress was made without an output. Another step is required.
    Continue,
    /// This input is exhausted. Request another one on demand.
    Done,
}

/// A host extension drains one input before accepting the next.
///
/// Each step must do bounded work and cooperate with cancellation.
/// State and any backing storage are part of the host's retention budget.
pub trait Stage<I, E> {
    type Output;
    type State;

    const NAME: &'static str;
    const VERSION: u32;

    /// Transfer the input in constant time, charged to the upstream item.
    /// Defer all evaluation, fallible work and scans to `step`.
    fn start(&self, input: I) -> Self::State;

    /// # Errors
    /// Return the first host error. No later input will be requested.
    fn step(
        &self,
        state: &mut Self::State,
        cancelled: &mut dyn FnMut() -> bool,
    ) -> Result<Action<Self::Output>, E>;
}

/// Descriptions in source-to-sink order. No physical rewrite is implicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    Source,
    Host { name: &'static str, version: u32 },
    Limit(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    TooManyStages,
    EmptyName,
}

/// The input and error types are fixed before attaching a source.
pub struct Plan<C> {
    chain: C,
    len: usize,
}

#[must_use]
pub const fn source<I: Copy, E: Copy>() -> Plan<chain::Source<I, E>> {
    Plan {
        chain: chain::Source(PhantomData),
        len: 1,
    }
}

impl<C: Chain> Plan<C> {
    /// Append a compiled, strictly ordered host stage.
    ///
    /// # Errors
    /// Reject an anonymous stage or a plan exceeding [`MAX_STAGES`].
    pub fn then<S: Stage<C::Output, C::Error>>(
        self,
        stage: S,
    ) -> Result<Plan<chain::Then<C, S>>, BindError> {
        if S::NAME.is_empty() {
            return Err(BindError::EmptyName);
        }
        if self.len == MAX_STAGES {
            return Err(BindError::TooManyStages);
        }
        Ok(Plan {
            chain: chain::Then {
                prev: self.chain,
                stage,
                index: self.len,
            },
            len: self.len + 1,
        })
    }

    /// Limit values at this exact point. Zero prevents any upstream work.
    ///
    /// # Errors
    /// Reject a plan exceeding [`MAX_STAGES`].
    pub fn limit(self, count: usize) -> Result<Plan<chain::Take<C>>, BindError> {
        if self.len == MAX_STAGES {
            return Err(BindError::TooManyStages);
        }
        Ok(Plan {
            chain: chain::Take {
                prev: self.chain,
                count,
                index: self.len,
            },
            len: self.len + 1,
        })
    }

    pub fn explain(&self, mut visit: impl FnMut(Operator)) {
        self.chain.describe(&mut visit);
    }

    /// Borrow the immutable input for the lifetime of this run.
    ///
    /// Each source request and host step costs one unit. Output limits
    /// are safety caps, distinct from semantic limit operators.
    #[must_use]
    pub fn run<'a>(
        &'a self,
        input: &'a [Result<C::Input, C::Error>],
        limits: Limits,
    ) -> Run<'a, C> {
        Run {
            plan: self,
            input,
            state: Some(self.chain.initial()),
            account: Account {
                next: 0,
                ordinal: 0,
                passed: [0; MAX_STAGES],
                remaining: limits,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub work: usize,
    pub outputs: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<T> {
    /// Zero-based source position and final emission ordinal in that record.
    Output {
        record: usize,
        ordinal: usize,
        value: T,
    },
    /// Grant spent. Continue with a fresh grant on the same run.
    Yield,
    /// Known end of the source.
    End,
    /// Logical index of the operator that stopped upstream demand.
    Limit(usize),
    /// Already ended or failed. No further work or callbacks.
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure<E> {
    Source(E),
    Host(E),
    Cancelled,
    Work,
    Outputs,
}

impl<E> Failure<E> {
    /// Safety stops always leave an incomplete answer. The caller classifies
    /// its own errors, including any nested evaluator's safety stops.
    pub fn is_incomplete(self, classify: impl FnOnce(E) -> bool) -> bool {
        match self {
            Self::Source(e) | Self::Host(e) => classify(e),
            Self::Cancelled | Self::Work | Self::Outputs => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error<E> {
    /// Zero-based index in the explanation, starting at the source.
    pub stage: usize,
    pub record: usize,
    /// Number of final results already published from this record.
    pub ordinal: usize,
    pub failure: Failure<E>,
}

struct Account {
    next: usize,
    ordinal: usize,
    passed: [usize; MAX_STAGES],
    remaining: Limits,
}

type Pull<C> = Result<Step<<C as Chain>::Output>, Error<<C as Chain>::Error>>;

pub struct Run<'a, C: Chain> {
    plan: &'a Plan<C>,
    input: &'a [Result<C::Input, C::Error>],
    state: Option<C::State>,
    account: Account,
}

impl<C: Chain> Run<'_, C> {
    /// Includes a failed source read. A known end requires no read.
    #[must_use]
    pub const fn reads(&self) -> usize {
        self.account.next
    }

    /// Successful outputs at each logical operator, before downstream refusal.
    #[must_use]
    pub fn passed(&self) -> &[usize] {
        &self.account.passed[..self.plan.len]
    }

    #[must_use]
    pub const fn remaining(&self) -> Limits {
        self.account.remaining
    }

    /// Request at most one result. A yield preserves every pending cursor.
    /// Dropping the run releases the stage states without another pull.
    ///
    /// # Errors
    /// The first error ends the run and releases stage state immediately.
    pub fn pull(
        &mut self,
        grant: NonZeroUsize,
        cancelled: impl FnMut() -> bool,
    ) -> Result<Step<C::Output>, Error<C::Error>> {
        self.turn(grant, cancelled, true).0
    }

    /// One pull, and the stage of the last unit it paid for. A caller that
    /// publishes nothing itself passes `publishing` false and is not asked
    /// whether to stop between a value and its publication.
    fn turn(
        &mut self,
        grant: NonZeroUsize,
        mut cancelled: impl FnMut() -> bool,
        publishing: bool,
    ) -> (Pull<C>, Option<usize>) {
        let Some(cursor) = self.state.as_mut() else {
            return (Ok(Step::Closed), None);
        };
        let mut turn = chain::Turn {
            account: &mut self.account,
            grant: grant.get(),
            cancelled: &mut cancelled,
            charged: None,
        };
        let result = self.plan.chain.drive(cursor, self.input, &mut turn);
        let charged = turn.charged;
        let output = match result {
            Ok(chain::Event::Item(value)) => {
                let a = &mut self.account;
                let record = a.next - 1;
                let stage = self.plan.len - 1;
                if publishing && cancelled() {
                    Err(Error {
                        stage,
                        record,
                        ordinal: a.ordinal,
                        failure: Failure::Cancelled,
                    })
                } else if a.remaining.outputs == 0 {
                    Err(Error {
                        stage,
                        record,
                        ordinal: a.ordinal,
                        failure: Failure::Outputs,
                    })
                } else {
                    let ordinal = a.ordinal;
                    a.ordinal += 1;
                    a.remaining.outputs -= 1;
                    let output = Step::Output {
                        record,
                        ordinal,
                        value,
                    };
                    return (Ok(output), charged);
                }
            }
            Ok(chain::Event::Yield) => return (Ok(Step::Yield), charged),
            Ok(chain::Event::Limit(at)) => Ok(Step::Limit(at)),
            Ok(chain::Event::End) => Ok(Step::End),
            Err(error) => Err(error),
        };
        self.state = None;
        (output, charged)
    }
}
