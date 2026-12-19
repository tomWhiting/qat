//! Compositions built from Lorien's public geometry.
//! Supply a snapshot of the state and use the returned positions for
//! both drawing and input. The caller owns time, focus and storage.
//!
//! ```
//! use lorien_components::Margin;
//!
//! let open = Margin {
//!     width: 1280., height: 760.,
//!     tools: 1., note: 1., full: 1., push: 1., tuck: 0.,
//! };
//! let view = open.layout()?;
//! assert_eq!(view.work[2], view.sheet[0]);
//! let tucked = Margin { tuck: 1., ..open }.layout()?;
//! assert_eq!(tucked.work, [0., 0., open.width, open.height]);
//! assert_eq!(open.layout()?, view);
//! # Ok::<(), lorien::Error>(())
//! ```
#![forbid(unsafe_code)]

pub mod margin;
pub use margin::{Layout, Margin};

mod attachment;
pub use attachment::Attachment;

mod rows;
pub use rows::Rows;

pub mod passage;
