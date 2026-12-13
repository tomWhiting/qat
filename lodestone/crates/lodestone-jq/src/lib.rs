//! A borrowing reference interpreter for a jq selection subset.
//!
//! Compile before reading input. Each run borrows one validated JSON value.
//! Arrays preserve source order. Object lookup resolves the last matching
//! decoded key. Results retain their source spelling, including escapes.
#![forbid(unsafe_code)]

mod compile;
mod run;

pub use compile::{CompileError, MAX_QUERY_BYTES};
pub use run::{Error, Limits, Output, Run};

/// Maximum number of operations, including identity and each array iterator.
pub const MAX_OPS: usize = 64;

/// Immutable filter. Names and string constants borrow the query.
pub struct Query<'q> {
    ops: [Instruction<'q>; MAX_OPS],
    len: usize,
    iterators: usize,
}

#[derive(Clone, Copy)]
struct Instruction<'q> {
    offset: usize,
    op: Op<'q>,
}

#[derive(Clone, Copy)]
enum Op<'q> {
    Identity,
    Field(&'q str),
    Each,
    Select(&'q str, &'q str),
}
