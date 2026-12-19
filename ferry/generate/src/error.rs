//! Why a run stopped.

use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// The command line was not understood.
    Usage(String),
    /// A file could not be read or written.
    Io { path: String, message: String },
    /// A file is not JSON.
    Json { path: String, message: String },
    /// A JSON document does not have the shape the generator reads.
    Shape {
        document: &'static str,
        pointer: String,
        expected: String,
    },
    /// The settings use a pattern outside the supported subset.
    Pattern { pattern: String, reason: &'static str },
    /// A recorded fixture cannot be turned into a case.
    Fixture { name: String, message: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Usage(message) => write!(f, "{message}"),
            Error::Io { path, message } => write!(f, "{path}: {message}"),
            Error::Json { path, message } => write!(f, "{path}: not JSON: {message}"),
            Error::Shape {
                document,
                pointer,
                expected,
            } => write!(
                f,
                "{document}: expected {expected} at {}",
                if pointer.is_empty() { "the root" } else { pointer }
            ),
            Error::Pattern { pattern, reason } => {
                write!(f, "pattern {pattern:?} is not supported: {reason}")
            }
            Error::Fixture { name, message } => write!(f, "fixture {name}: {message}"),
        }
    }
}

impl std::error::Error for Error {}
