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
//!
//! A station opens into a task. Its step travels with the task until
//! the task itself opens. Hold the task through the second movement.
//!
//! ```
//! use lorien::{Point, Target::{At, Joined}};
//! use lorien_components::Composition;
//!
//! let dot = Point::default();
//! let task = Point::new(40., 20.);
//! let ids = ["station", "task", "step"];
//! let mut station = Composition::<_, 3, 2>::new(dot, ids)?;
//! station.plan(ids, &[
//!     [At(dot), At(task), Joined(1)],
//!     [At(dot), At(Point::new(10., 20.)), At(task)],
//! ])?;
//! let map = station.present(0.5, |parts| Ok(parts.map(|(_, s)| s.point())))?;
//! assert_eq!(map, [dot, task, task]);
//! assert_eq!(station.press(|_, p, _| p == task), Some("task"));
//! station.present(1., |_| Ok(()))?;
//! assert_eq!(station.release(), Some("task"));
//! assert_eq!(station.press(|_, p, _| p == task), Some("step"));
//! station.present(0.25, |_| Ok(()))?;
//! assert_eq!(station.release(), None);
//! # Ok::<(), lorien::Error>(())
//! ```
#![forbid(unsafe_code)]

pub mod margin;
pub use margin::{Layout, Margin};

mod attachment;
pub use attachment::Attachment;

mod rows;
pub use rows::Rows;

mod detail;
pub use detail::{Detail, detail};

pub mod passage;

mod composition;
pub use composition::Composition;
pub mod navigation;
