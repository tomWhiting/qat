//! Foreground terminal ownership and renderer supervision.
//!
//! Only the owner changes the terminal or reads its input queue. The renderer
//! receives keys over a private socket. Its stdout is the opposite direction
//! of that socket, so a stop or a crash cannot race restoration with a frame.

use std::io;

#[cfg(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
mod sys;

#[cfg(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
mod owner;
#[cfg(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
pub use owner::{Control, Terminal, probe, readable};

/// Dimensions in terminal cells.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Size {
    pub rows: usize,
    pub cols: usize,
}

impl Size {
    const fn usable(self) -> bool {
        self.rows >= 2 && self.cols > 0
    }
}

/// Keyboard events are separate from the document descriptor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Key(u8),
    Resize(Size),
    Document,
    Timeout,
}

#[cfg(not(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
)))]
mod fallback {
    use super::{Event, Size, io};
    pub enum Terminal {}
    pub enum Control {}
    /// # Errors
    /// Unsupported platforms always stream.
    pub const fn probe() -> io::Result<Option<Terminal>> {
        Ok(None)
    }
    /// # Errors
    /// No native descriptor polling on this platform.
    pub fn readable(_: i32, _: i32) -> io::Result<bool> {
        Err(io::ErrorKind::Unsupported.into())
    }
    impl Terminal {
        #[must_use]
        pub const fn size(&self) -> Size {
            match *self {}
        }
        #[must_use]
        pub const fn is_foreground(&self) -> bool {
            match *self {}
        }
        /// # Safety
        /// Unreachable on this platform.
        /// # Errors
        /// Unreachable on this platform.
        pub unsafe fn run(
            self,
            _: impl FnOnce(&mut Control) -> io::Result<bool>,
        ) -> io::Result<Option<bool>> {
            match self {}
        }
    }
    impl Control {
        #[must_use]
        pub const fn size(&self) -> Size {
            match *self {}
        }
        /// # Errors
        /// Unreachable on this platform.
        pub fn poll(&mut self, _: Option<i32>, _: i32) -> io::Result<Event> {
            match *self {}
        }
    }
}
#[cfg(not(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
)))]
pub use fallback::{Control, Terminal, probe, readable};
