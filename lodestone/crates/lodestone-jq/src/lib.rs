//! A borrowing reference interpreter for a jq selection subset.
//!
//! Compile before reading input. Each run borrows one validated JSON value.
//! Arrays preserve source order. Object lookup resolves the last matching
//! decoded key. Results retain their source spelling, including escapes.
#![forbid(unsafe_code)]

mod compile;
mod number;
mod run;

use lodestone_json::Value;

pub use compile::{CompileError, MAX_QUERY_BYTES};
pub use run::{Error, Limits, Output, Run};

/// Most recent elements retained by a one-pass negative index such as
/// `.[-64]`. Further from the end, the run opens the array twice.
pub const RING: usize = 64;

/// Maximum number of operations, including identity, each array iterator
/// and each index.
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
    /// A trailing `?` on this field, index or iteration alone. Its branch ends with no
    /// output when the input has the wrong kind. Limits and cancellation
    /// still stop the run.
    optional: bool,
}

#[derive(Clone, Copy)]
enum Op<'q> {
    Identity,
    Field(&'q str),
    /// A name written as a JSON string token with escapes, compared once
    /// decoded. An unescaped token compiles to [`Op::Field`].
    Quoted(Value<'q>),
    Each,
    /// Non-negative array position. A magnitude beyond `usize` saturates
    /// and so finds no element.
    Index(usize),
    /// Position counted from the end, at least one. Up to [`RING`] uses one
    /// pass with fixed storage. Larger positions count, then fetch, and pay
    /// for both passes. The choice is fixed when the query compiles.
    FromEnd(usize),
    /// Unescaped name and text, eligible for the paired walk.
    Select(&'q str, &'q str),
    /// `select(has(KEY))`: keep an object with a member of that decoded
    /// name, whatever its value. Null has no member. The lookup charges as
    /// [`Op::Compare`] and any other kind is a type error.
    Has(Name<'q>),
    /// Any other selection: `==` or `!=` against decoded text, an exact
    /// decimal number, null or a Boolean. The general path charges as
    /// [`Op::Select`], plus the literal's length for a number.
    Compare {
        key: Name<'q>,
        literal: Literal<'q>,
        negate: bool,
    },
}

/// The constant on the right of a comparison. A string or number keeps
/// only its validated spelling, told apart by the first byte, so the
/// keywords fit in the reference's niche and every instruction stays small.
/// A number is located again at each comparison, within its charge.
#[derive(Clone, Copy)]
enum Literal<'q> {
    Constant(Value<'q>),
    Null,
    True,
    False,
}

/// A field name as written: unescaped text, or a JSON string token
/// compared once both spellings are decoded.
#[derive(Clone, Copy)]
enum Name<'q> {
    Ident(&'q str),
    Quoted(Value<'q>),
}
