//! Values shared across the history and execution boundaries.
//! Storage, model protocols and views live with their callers.
#![forbid(unsafe_code)]

use std::ops::Range;

/// A location within one history repository. Resolve moving names before dispatch.
/// The range is half-open, measured in bytes of the original UTF-8 body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Source<'a> {
    pub revision: &'a str,
    pub path: &'a str,
    pub bytes: Option<Range<usize>>,
}

/// One invocation. The caller supplies a fresh identity for every retry.
/// Only the child receives the operation-specific instructions.
#[derive(Debug)]
pub struct Assignment<'a> {
    pub id: &'a str,
    pub inputs: &'a [Source<'a>],
    pub instructions: &'a [Source<'a>],
    pub return_contract: &'a str,
}

/// A successful proposal is still subject to acceptance by the recipient.
#[derive(Debug)]
pub enum Outcome<'a> {
    Proposed {
        document: Source<'a>,
        sources: &'a [Source<'a>],
    },
    Failed(&'a str),
    Cancelled,
    /// Delivery or execution could not be established after a disconnect.
    Unknown,
}

#[derive(Debug)]
pub struct Report<'a> {
    pub assignment_id: &'a str,
    pub outcome: Outcome<'a>,
}
