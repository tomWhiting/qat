//! Relates what an SDK was seen to do to what its API specification
//! declares.
//!
//! Operations are paired by the request actually observed, inputs by where
//! they landed on the wire, and types by walking both descriptions together.
//! Everything that differs is recorded; nothing is resolved in favour of
//! either side here.
//!
//! The result is the `Reconciled` value as JSON, with members in the order
//! and numbers in the form the earlier TypeScript stage wrote, so the two
//! can be compared byte for byte.

use std::fmt;

use ferry_rt::Json;

pub mod doc;
pub mod ir;
pub mod js;
mod operations;
mod output;
pub mod spec;
mod transfer;
mod walk;

/// Nesting of a declared type in the facts beyond which it is refused.
pub const MAX_TYPE_DEPTH: usize = 512;

/// Nested comparisons of a type with a schema beyond which the walk is
/// refused. Each distinct pairing is walked once, so the depth is bounded by
/// the inputs; this bounds the stack whatever they are. The deepest walk
/// measured on a real API is 24.
pub const MAX_WALK_DEPTH: usize = 512;

/// Stack reserved for the walk: half a megabyte for each of
/// [`MAX_WALK_DEPTH`] nested comparisons, far more than one uses. Pages are
/// committed only as they are touched.
const STACK_BYTES: usize = 1 << 28;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The specification bytes are not JSON.
    Specification {
        offset: usize,
        message: &'static str,
    },
    /// The specification is JSON but not an object.
    NotAnObject,
    /// The SDK facts are not shaped as expected.
    Facts {
        pointer: String,
        expected: &'static str,
        found: String,
    },
    /// Nesting exceeded a stated limit.
    TooDeep { pointer: String, limit: usize },
    /// The walk could not be run to completion.
    Interrupted,
}

impl Error {
    pub(crate) fn facts(pointer: &str, expected: &'static str, found: &Json) -> Self {
        Error::Facts {
            pointer: pointer.to_owned(),
            expected,
            found: found.kind().to_owned(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Specification { offset, message } => write!(
                f,
                "only JSON specifications are supported: the pinned specification does not parse as JSON ({message} at byte {offset})"
            ),
            Error::NotAnObject => f.write_str(
                "only JSON specifications are supported: the pinned specification is not a JSON object",
            ),
            Error::Facts { pointer, expected, found } => {
                write!(f, "the SDK facts have {found} at {pointer} where {expected} was expected")
            }
            Error::TooDeep { pointer, limit } => {
                write!(f, "nesting at {pointer} is deeper than the limit of {limit}")
            }
            Error::Interrupted => f.write_str("reconciliation stopped before it finished"),
        }
    }
}

impl std::error::Error for Error {}

/// Reconciles a specification with the inventory and observations of an SDK.
///
/// `spec` is the specification as bytes; `inventory` and `observations` are
/// the members of that name in the extractor's facts. The value returned
/// serialises, with [`Json::to_text`], to the reference `Reconciled` text.
pub fn reconcile(spec: &[u8], inventory: &Json, observations: &Json) -> Result<Json, Error> {
    // The walk recurses once per nested pairing of a type with a schema, so
    // it runs on a stack sized for the stated depth limit.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, || operations::run(spec, inventory, observations))
            .map_err(|_| Error::Interrupted)?
            .join()
            .map_err(|_| Error::Interrupted)?
    })
}
