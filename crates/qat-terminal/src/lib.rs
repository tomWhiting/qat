//! Terminal access with optional foreground ownership and renderer supervision.
//!
//! [`native`] works with a caller's existing descriptors and event loop.
//! The rest of this introduction describes the supervised path.
//!
//! Only the owner changes the terminal or reads its input queue. The renderer
//! receives keys over a private socket. Its stdout is the opposite direction
//! of that socket, so a stop or a crash cannot race restoration with a frame.
//!
//! An application chooses its screen modes, session keys, minimum size and
//! write deadline with a compile-time [`Profile`]. [`probe`] uses [`Pager`],
//! qat's own choices. [`probe_with`] accepts any other profile and rejects an
//! invalid one at build time. Key bindings, frames, colour, the `TERM` check
//! and the fallback output stay with the application.
//!
//! Limits: native support covers macOS and Linux on `x86_64` and `aarch64`;
//! elsewhere every probe returns `None`. One owner per process, because the
//! signal handlers are process-wide. The keyboard mode is fixed: canonical
//! input, echo, signals, extended editing, flow control, stripping and
//! carriage-return dropping are off, reads return each byte. Byte `0xff` is
//! reserved for redraw and never delivered. Use [`Control::poll_many`] for multiple
//! auxiliary descriptors. Modes switched on inside frames are not restored.
//!
//! ```
//! use qat_terminal::{Profile, Size};
//!
//! // Visible cursor with bracketed paste, Ctrl-C delivered, no suspend key.
//! struct Prompt;
//! impl Profile for Prompt {
//!     const ENTER: &'static [u8] = b"\x1b[?2004h";
//!     const LEAVE: &'static [u8] = b"\x1b[?2004l";
//!     const END: &'static [u8] = &[28];
//!     const SUSPEND: Option<u8> = None;
//!     const MIN: Size = Size { rows: 1, cols: 1 };
//!     const DEADLINE_MS: u32 = 500;
//! }
//! assert!(qat_terminal::valid::<Prompt>());
//! // Stdout is not a foreground terminal under the test harness.
//! # if false {
//! let terminal = qat_terminal::probe_with::<Prompt>();
//! # }
//! ```
//!
//! A profile that reserves `REDRAW`, overlaps its end and suspend keys, has
//! an empty minimum or an out-of-range deadline does not build:
//!
//! ```compile_fail
//! use qat_terminal::{Profile, Size};
//!
//! struct Overlap;
//! impl Profile for Overlap {
//!     const ENTER: &'static [u8] = b"";
//!     const LEAVE: &'static [u8] = b"";
//!     const END: &'static [u8] = &[3, 26];
//!     const SUSPEND: Option<u8> = Some(26);
//!     const MIN: Size = Size { rows: 1, cols: 1 };
//!     const DEADLINE_MS: u32 = 2000;
//! }
//! let _ = qat_terminal::probe_with::<Overlap>();
//! ```

use std::io;

pub mod input;

/// Independent descriptor operations for hosts that own their terminal.
///
/// No fork, signal handlers, screen transitions, reserved bytes, key decoding
/// or automatic cleanup. Keep each descriptor open for its entire use.
/// Accessing a shared terminal requires coordination with its other users.
/// The host owns job control, resize notifications, errors and restoration,
/// including on suspension and exit. Use [`crate::Terminal`] for supervision.
///
/// On unsupported targets `foreground` returns false and I/O reports
/// [`std::io::ErrorKind::Unsupported`].
pub mod native {
    pub use super::sys::{Attributes as Modes, foreground, poll, size};
}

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
pub use owner::{Control, Terminal, probe, probe_with, readable};

/// Dimensions in terminal cells.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Size {
    pub rows: usize,
    pub cols: usize,
}

impl Size {
    /// The owner never reports a size below the profile minimum.
    const fn usable(self, min: Self) -> bool {
        self.rows >= min.rows && self.cols >= min.cols
    }
}

/// Byte the owner reserves for redraw requests. Never delivered as a key.
pub const REDRAW: u8 = 0xff;

/// Application choices, resolved at compile time so the owner's loop has no
/// runtime configuration. Restoration follows these on every path: quit,
/// worker error, renderer loss, signal and suspend.
pub trait Profile {
    /// Written once the keyboard mode is set, and again on resume. Declare
    /// every screen or input mode the application switches on.
    const ENTER: &'static [u8];
    /// Written once before the keyboard mode is restored, on every exit and
    /// suspend that follows a successful `ENTER`. Undo every mode in `ENTER`.
    const LEAVE: &'static [u8];
    /// Bytes that end the session as `Interrupted` after restoration.
    const END: &'static [u8];
    /// Byte that suspends like `SIGTSTP`. `None` delivers every byte.
    const SUSPEND: Option<u8>;
    /// Smallest usable size. Setup is refused below it, and a smaller
    /// resize keeps the last usable size. At least one row and column.
    const MIN: Size;
    /// Milliseconds a terminal write may make no progress before the session
    /// fails with `TimedOut`. Between 1 and `i32::MAX`.
    const DEADLINE_MS: u32;
}

/// qat's pager: alternate screen with a hidden cursor, Ctrl-C and Ctrl-\\ end,
/// Ctrl-Z suspends, two rows, two seconds.
#[derive(Clone, Copy, Debug)]
pub struct Pager;

impl Profile for Pager {
    const ENTER: &'static [u8] = b"\x1b[?1049h\x1b[?25l";
    const LEAVE: &'static [u8] = b"\x1b[0m\x1b[?25h\x1b[?1049l";
    const END: &'static [u8] = &[3, 28];
    const SUSPEND: Option<u8> = Some(26);
    const MIN: Size = Size { rows: 2, cols: 1 };
    const DEADLINE_MS: u32 = 2000;
}

const fn contains(bytes: &[u8], byte: u8) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == byte {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether a profile can be honoured: no session key is `REDRAW`, the end
/// and suspend keys differ, the minimum has a cell and the deadline fits a
/// poll timeout.
#[must_use]
pub const fn valid<P: Profile>() -> bool {
    let mut i = 0;
    while i < P::END.len() {
        if P::END[i] == REDRAW {
            return false;
        }
        i += 1;
    }
    if let Some(byte) = P::SUSPEND
        && (byte == REDRAW || contains(P::END, byte))
    {
        return false;
    }
    P::MIN.rows > 0
        && P::MIN.cols > 0
        && P::DEADLINE_MS > 0
        && P::DEADLINE_MS <= i32::MAX.unsigned_abs()
}

/// Evaluated once per profile. An invalid profile fails the build.
struct Checked<P>(std::marker::PhantomData<P>);

impl<P: Profile> Checked<P> {
    const VALID: () = assert!(valid::<P>(), "invalid terminal profile");
    #[cfg_attr(
        not(any(
            target_os = "macos",
            all(
                target_os = "linux",
                any(target_arch = "x86_64", target_arch = "aarch64")
            )
        )),
        expect(dead_code, reason = "the fallback never waits on output")
    )]
    #[expect(
        clippy::cast_possible_wrap,
        reason = "valid bounds DEADLINE_MS by i32::MAX"
    )]
    const DEADLINE: i32 = P::DEADLINE_MS as i32;
}

const IN: i16 = 1;
const OUT: i16 = 4;
const BAD: i16 = 8 | 16 | 32;

/// One caller-owned slot for [`native::poll`] or [`Control::poll_many`].
/// Keep each file open until the call returns. Neither wait reads auxiliary data.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Watch {
    fd: i32,
    events: i16,
    ready: i16,
}

impl Watch {
    /// Reserve the first slot for [`Control::poll_many`]. Its result is the returned
    /// [`Event`]. The slot itself stays unready and can be reused.
    pub const CONTROL: Self = Self::new(-1, 0);

    /// Watch a descriptor for input. Negative descriptors are ignored.
    #[must_use]
    pub const fn read(fd: i32) -> Self {
        Self::new(fd, IN)
    }

    /// Watch a descriptor for output space while a write is pending.
    #[must_use]
    pub const fn write(fd: i32) -> Self {
        Self::new(fd, OUT)
    }

    /// The requested operation may proceed, or the descriptor has closed
    /// or failed. Use nonblocking I/O when readiness can change.
    #[must_use]
    pub const fn ready(&self) -> bool {
        self.has(self.events | BAD)
    }

    const fn new(fd: i32, events: i16) -> Self {
        Self {
            fd,
            events,
            ready: 0,
        }
    }
    const fn has(self, flags: i16) -> bool {
        self.ready & flags != 0
    }
}

/// Keyboard events are separate from auxiliary readiness.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Key(u8),
    /// The current usable size, after a change or a resume.
    Resize(Size),
    /// At least one auxiliary descriptor is ready or closed.
    /// qat watches its document; other applications may watch any pipe.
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
mod sys {
    use super::{Checked, Event, Pager, Profile, Size, Watch, io};
    use std::marker::PhantomData;
    /// No supported native terminal ABI on this target.
    #[derive(Clone, Copy, Eq, PartialEq)]
    pub enum Attributes {}
    impl Attributes {
        /// # Errors
        /// Always returns [`io::ErrorKind::Unsupported`].
        pub fn get(_: i32) -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
        #[must_use]
        pub const fn keys(self) -> Self {
            match self {}
        }
        /// # Errors
        /// Unreachable on this platform.
        pub fn apply(self, _: i32) -> io::Result<()> {
            match self {}
        }
    }
    #[must_use]
    pub const fn foreground(_: i32) -> bool {
        false
    }
    /// # Errors
    /// No native terminal size on this target.
    pub fn size(_: i32) -> io::Result<Size> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// # Errors
    /// No native descriptor polling on this target.
    pub fn poll(_: &mut [Watch], _: i32) -> io::Result<usize> {
        Err(io::ErrorKind::Unsupported.into())
    }
    enum Never {}
    pub struct Terminal<P: Profile = Pager>(Never, PhantomData<fn() -> P>);
    pub struct Control<P: Profile = Pager>(Never, PhantomData<fn() -> P>);
    /// # Errors
    /// Unsupported platforms always stream.
    pub const fn probe() -> io::Result<Option<Terminal>> {
        probe_with::<Pager>()
    }
    /// # Errors
    /// Unsupported platforms always stream.
    pub const fn probe_with<P: Profile>() -> io::Result<Option<Terminal<P>>> {
        const { Checked::<P>::VALID };
        Ok(None)
    }
    /// # Errors
    /// No native descriptor polling on this platform.
    pub fn readable(_: i32, _: i32) -> io::Result<bool> {
        Err(io::ErrorKind::Unsupported.into())
    }
    impl<P: Profile> Terminal<P> {
        #[must_use]
        pub const fn size(&self) -> Size {
            match self.0 {}
        }
        #[must_use]
        pub const fn is_foreground(&self) -> bool {
            match self.0 {}
        }
        /// # Safety
        /// Unreachable on this platform.
        /// # Errors
        /// Unreachable on this platform.
        pub unsafe fn run(
            self,
            _: impl FnOnce(&mut Control<P>) -> io::Result<bool>,
        ) -> io::Result<Option<bool>> {
            match self.0 {}
        }
    }
    impl<P: Profile> Control<P> {
        #[must_use]
        pub const fn size(&self) -> Size {
            match self.0 {}
        }
        /// # Errors
        /// Unreachable on this platform.
        pub fn input_pending(&self) -> io::Result<bool> {
            match self.0 {}
        }
        /// # Errors
        /// Unreachable on this platform.
        pub fn poll_many(&mut self, _: &mut [Watch], _: i32) -> io::Result<Event> {
            match self.0 {}
        }
        /// # Errors
        /// Unreachable on this platform.
        pub fn poll(&mut self, _: Option<i32>, _: i32) -> io::Result<Event> {
            match self.0 {}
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
pub use sys::{Control, Terminal, probe, probe_with, readable};

#[cfg(test)]
mod tests {
    use super::{Pager, Profile, REDRAW, Size, valid};

    // The pager's choices at 20e292b, written out rather than derived.
    #[test]
    fn pager_profile_matches_baseline() {
        assert_eq!(Pager::ENTER, b"\x1b[?1049h\x1b[?25l");
        assert_eq!(Pager::LEAVE, b"\x1b[0m\x1b[?25h\x1b[?1049l");
        assert_eq!(Pager::END, &[3, 28]);
        assert_eq!(Pager::SUSPEND, Some(26));
        assert_eq!(Pager::DEADLINE_MS, 2000);
        assert_eq!(REDRAW, 0xff);
        assert!(valid::<Pager>());
        // Formerly rows >= 2 && cols > 0.
        for rows in 0..4 {
            for cols in 0..4 {
                let size = Size { rows, cols };
                assert_eq!(size.usable(Pager::MIN), rows >= 2 && cols > 0, "{size:?}");
            }
        }
    }

    struct Custom<const END: u8, const SUSPEND: u16, const ROWS: usize, const MS: u32>;
    impl<const END: u8, const SUSPEND: u16, const ROWS: usize, const MS: u32> Profile
        for Custom<END, SUSPEND, ROWS, MS>
    {
        const ENTER: &'static [u8] = b"";
        const LEAVE: &'static [u8] = b"";
        const END: &'static [u8] = &[END];
        #[expect(clippy::cast_possible_truncation, reason = "checked below 256")]
        const SUSPEND: Option<u8> = if SUSPEND < 256 {
            Some(SUSPEND as u8)
        } else {
            None
        };
        const MIN: Size = Size {
            rows: ROWS,
            cols: 1,
        };
        const DEADLINE_MS: u32 = MS;
    }

    #[test]
    fn invalid_profiles_are_rejected() {
        assert!(valid::<Custom<28, 256, 1, 1>>());
        assert!(valid::<Custom<28, 26, 1, { i32::MAX.unsigned_abs() }>>());
        assert!(!valid::<Custom<0xff, 26, 2, 2000>>(), "end reserves redraw");
        assert!(
            !valid::<Custom<3, 0xff, 2, 2000>>(),
            "suspend reserves redraw"
        );
        assert!(!valid::<Custom<26, 26, 2, 2000>>(), "end overlaps suspend");
        assert!(!valid::<Custom<3, 26, 0, 2000>>(), "no rows");
        assert!(!valid::<Custom<3, 26, 2, 0>>(), "no deadline");
        let wide = i32::MAX.unsigned_abs() + 1;
        assert!(
            !valid::<Custom<3, 26, 2, { i32::MAX.unsigned_abs() + 1 }>>(),
            "{wide}"
        );
    }
}
