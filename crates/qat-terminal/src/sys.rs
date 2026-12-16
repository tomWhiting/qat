//! Thin POSIX ABI layer. Only the single-threaded owner may install handlers
//! or create a renderer. The renderer has no terminal-mode responsibilities.

use std::ffi::c_int;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use super::Size;

// The layout and constants below match Darwin <sys/termios.h> and Linux
// generic termios on x86_64 and aarch64. Keep unsupported ABIs on streaming.
#[cfg(target_os = "macos")]
mod abi {
    pub type Flag = u64;
    pub type Count = u32;
    pub type Request = std::ffi::c_ulong;
    pub const CC: usize = 20;
    pub const MIN: usize = 16;
    pub const CANON_ECHO_SIGNAL: Flag = 0x100 | 8 | 16 | 0x80;
    pub const IEXTEN: Flag = 0x400;
    pub const IXON: Flag = 0x200;
    pub const PENDIN: Flag = 0x2000_0000;
    pub const WINSIZE: Request = 0x4008_7468;
    pub const OPEN_FLAGS: i32 = 4 | 0x20000;
    pub const STOP: i32 = 17;
    pub const TSTP: i32 = 18;
    pub const CONT: i32 = 19;
    pub const CHLD: i32 = 20;
}

#[cfg(target_os = "linux")]
mod abi {
    pub type Flag = u32;
    // Linux nfds_t follows C long, including on x32. The ioctl request
    // parameter is unsigned long in glibc and int in musl.
    pub type Count = std::ffi::c_ulong;
    #[cfg(target_env = "musl")]
    pub type Request = std::ffi::c_int;
    #[cfg(not(target_env = "musl"))]
    pub type Request = std::ffi::c_ulong;
    pub const CC: usize = 32;
    pub const MIN: usize = 6;
    pub const CANON_ECHO_SIGNAL: Flag = 2 | 8 | 64 | 1;
    pub const IEXTEN: Flag = 0x8000;
    pub const IXON: Flag = 0x400;
    pub const PENDIN: Flag = 0x4000;
    pub const WINSIZE: Request = 0x5413;
    pub const OPEN_FLAGS: i32 = 0x800 | 0x100;
    pub const STOP: i32 = 19;
    pub const TSTP: i32 = 20;
    pub const CONT: i32 = 18;
    pub const CHLD: i32 = 17;
}

use abi::{CC, Count, Flag, MIN};
pub use abi::{CONT, OPEN_FLAGS, STOP};

const ISTRIP: Flag = 0x20;
const IGNCR: Flag = 0x80;

/// Opaque terminal mode snapshot. Keep the original for restoration on
/// the same terminal. Copying or dropping a snapshot has no system effects.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Attributes {
    input: Flag,
    output: Flag,
    control: Flag,
    local: Flag,
    #[cfg(target_os = "linux")]
    line: u8,
    cc: [u8; CC],
    input_speed: Flag,
    output_speed: Flag,
}

impl Attributes {
    /// Read the current terminal modes without changing them.
    ///
    /// # Errors
    /// Reports the operating system error if `tcgetattr` fails.
    pub fn get(fd: i32) -> io::Result<Self> {
        let mut value = Self {
            input: 0,
            output: 0,
            control: 0,
            local: 0,
            #[cfg(target_os = "linux")]
            line: 0,
            cc: [0; CC],
            input_speed: 0,
            output_speed: 0,
        };
        // SAFETY: value is a writable, fully sized termios for this platform.
        check(unsafe { tcgetattr(fd, &raw mut value) })?;
        Ok(value)
    }

    /// Derive the supervisor's single-byte input settings without applying
    /// them. Disables canonical mode, echo, signals, extended editing, IXON,
    /// stripping and ignoring CR. Other translations and output modes remain.
    #[must_use]
    pub const fn keys(mut self) -> Self {
        // Extended editing can intercept shortcuts even in noncanonical
        // mode. Preserve UTF-8 bytes and let the renderer handle Enter.
        self.local &= !(abi::CANON_ECHO_SIGNAL | abi::IEXTEN);
        self.input &= !(abi::IXON | ISTRIP | IGNCR);
        self.cc[MIN] = 1;
        #[cfg(target_os = "macos")]
        {
            self.cc[17] = 0;
        }
        #[cfg(target_os = "linux")]
        {
            self.cc[5] = 0;
        }
        self
    }

    /// Set modes immediately, then verify by reading them back. Ignore
    /// only the line discipline's pending-input flag. The caller must own
    /// the terminal and arrange restoration with the original snapshot.
    ///
    /// # Errors
    /// Reports a failed set, read or mismatch. The terminal may already
    /// have changed on error. Attempt restoration even after a failed set.
    pub fn apply(self, fd: i32) -> io::Result<()> {
        // SAFETY: self has native termios layout and lives through TCSANOW.
        check(unsafe { tcsetattr(fd, 0, &raw const self) })?;
        let mut actual = Self::get(fd)?;
        // The line discipline sets PENDIN on switching back to canonical
        // input. Reading a sentinel to clear it would consume shell input.
        actual.local = (actual.local & !abi::PENDIN) | (self.local & abi::PENDIN);
        if actual != self {
            return Err(io::Error::other("terminal mode readback failed"));
        }
        Ok(())
    }
}

pub fn tty_name(buf: &mut [u8]) -> Option<&std::ffi::OsStr> {
    use std::os::unix::ffi::OsStrExt;
    // SAFETY: ttyname_r receives a writable buffer of the indicated length.
    if unsafe { ttyname_r(1, buf.as_mut_ptr(), buf.len()) } != 0 {
        return None;
    }
    let n = buf.iter().position(|&b| b == 0)?;
    Some(std::ffi::OsStr::from_bytes(&buf[..n]))
}

pub fn duplex_stdout() -> bool {
    // SAFETY: F_GETFL has no third argument. O_RDWR is 2 on both ABIs.
    let flags = unsafe { fcntl(1, 3) };
    flags >= 0 && flags & 3 == 2
}

/// Whether the calling process currently belongs to the terminal's
/// foreground group. Returns false on lookup failure. This is a snapshot.
#[must_use]
pub fn foreground(fd: i32) -> bool {
    // SAFETY: both queries take only scalar arguments. tcgetpgrp fails
    // for an unrelated terminal.
    unsafe {
        let group = getpgrp();
        group > 0 && tcgetpgrp(fd) == group
    }
}

/// Read the terminal's actual dimensions, including any zero values.
///
/// # Errors
/// Reports a failed window size query.
pub fn size(fd: i32) -> io::Result<Size> {
    let mut value = [0_u16; 4];
    // SAFETY: TIOCGWINSZ writes four consecutive unsigned shorts.
    check(unsafe { ioctl(fd, abi::WINSIZE, &raw mut value) })?;
    Ok(Size {
        rows: value[0].into(),
        cols: value[1].into(),
    })
}

use super::Watch;

/// Wait once for [`Watch::read`] or [`Watch::write`] slots. No reserved
/// slot. Returns the number of ready slots, including errors and hangups.
///
/// Zero milliseconds probes immediately. A negative timeout waits indefinitely.
///
/// # Errors
/// Reports invalid lengths and system errors, including interruption.
/// Ignore slot results after an error and recompute any deadline on retry.
pub fn poll(fds: &mut [Watch], timeout_ms: i32) -> io::Result<usize> {
    let count = Count::try_from(fds.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
    // SAFETY: each Watch has the native pollfd layout, with exactly count
    // writable elements. poll borrows the array only until it returns.
    usize::try_from(unsafe { c_poll(fds.as_mut_ptr(), count, timeout_ms) })
        .map_err(|_| io::Error::last_os_error())
}

pub const KILL: i32 = 9;
pub const UNTRACED: i32 = 2;

pub fn send(pid: i32, signal: i32) -> io::Result<()> {
    if pid <= 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // SAFETY: the caller supplies an individual, unreaped child or self.
    check(unsafe { kill(pid, signal) })
}

pub fn suspend() -> io::Result<()> {
    // SAFETY: getpid has no preconditions.
    send(unsafe { getpid() }, STOP)
}

pub fn wait(pid: i32, options: i32) -> io::Result<Option<i32>> {
    let mut status = 0;
    loop {
        // SAFETY: status points to a writable int. pid is the owned child.
        let result = unsafe { waitpid(pid, &raw mut status, options) };
        if result == 0 {
            return Ok(None);
        }
        if result == pid {
            return Ok(Some(status));
        }
        let err = io::Error::last_os_error();
        if err.kind() != io::ErrorKind::Interrupted {
            return Err(err);
        }
    }
}

pub fn redirect(fd: i32) -> io::Result<()> {
    // SAFETY: only in the renderer, before any write or borrow of stdout.
    check(unsafe { dup2(fd, 1) })
}

pub fn exit(status: i32) -> ! {
    // SAFETY: the renderer exits without running inherited destructors.
    unsafe { _exit(status) }
}

pub static END: AtomicBool = AtomicBool::new(false);
pub static PAUSE: AtomicBool = AtomicBool::new(false);
const WINCH: i32 = 28;
static WAKE: AtomicI32 = AtomicI32::new(-1);

extern "C" fn notify(signal: i32) {
    if signal == abi::TSTP {
        PAUSE.store(true, Ordering::Relaxed);
    } else if signal != WINCH {
        END.store(true, Ordering::Relaxed);
    }
    // Close the gap between checking flags and going to sleep. A full
    // socket already contains a wakeup. The owner rechecks size and flags.
    let fd = WAKE.load(Ordering::Relaxed);
    // SAFETY: the single-threaded owner keeps both socket ends alive
    // through handler restoration. Only async-signal-safe write and native
    // errno access run here. Preserve the interrupted call's errno.
    unsafe {
        let errno = errno_location();
        let saved = *errno;
        while write(fd, b"!".as_ptr().cast(), 1) < 0 && *errno == 4 {} // EINTR
        *errno = saved;
    }
}

const SIGNALS: [i32; 7] = [1, 2, 3, 15, abi::TSTP, abi::CHLD, WINCH];
pub struct Handlers {
    saved: [usize; SIGNALS.len()],
    installed: usize,
    pub wake: UnixStream,
    writer: UnixStream,
}

impl Handlers {
    pub fn install() -> io::Result<Self> {
        let (wake, writer) = UnixStream::pair()?;
        writer.set_nonblocking(true)?;
        let mut guard = Self {
            saved: [0; SIGNALS.len()],
            installed: 0,
            wake,
            writer,
        };
        WAKE.store(guard.writer.as_raw_fd(), Ordering::Relaxed);
        END.store(false, Ordering::Relaxed);
        PAUSE.store(false, Ordering::Relaxed);
        for (i, sig) in SIGNALS.into_iter().enumerate() {
            // Explicitly ignoring SIGCHLD permits automatic reaping and PID
            // reuse. Restore SIG_DFL before fork so only waitpid reaps.
            let handler = if sig == abi::CHLD {
                0
            } else {
                notify as *const () as usize
            };
            // SAFETY: POSIX signal handlers have the extern C fn(int) ABI.
            // The handler sets flags and wakes the owner. Save the opaque
            // previous disposition including SIG_DFL and SIG_IGN.
            let saved = unsafe { signal(sig, handler) };
            if saved == usize::MAX {
                return Err(io::Error::last_os_error());
            }
            guard.saved[i] = saved;
            guard.installed += 1;
        }
        Ok(guard)
    }
}

impl Drop for Handlers {
    fn drop(&mut self) {
        self.restore();
    }
}
impl Handlers {
    fn restore(&self) {
        for (i, &sig) in SIGNALS.iter().enumerate().take(self.installed) {
            // SAFETY: only dispositions returned by signal are restored.
            unsafe {
                signal(sig, self.saved[i]);
            }
        }
    }
}

fn check(status: i32) -> io::Result<()> {
    if status < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

unsafe extern "C" {
    #[cfg_attr(target_os = "macos", link_name = "__error")]
    #[cfg_attr(target_os = "linux", link_name = "__errno_location")]
    fn errno_location() -> *mut c_int;
    fn write(fd: c_int, buf: *const std::ffi::c_void, count: usize) -> isize;
    fn ttyname_r(fd: c_int, buf: *mut u8, len: usize) -> c_int;
    fn fcntl(fd: c_int, op: c_int, ...) -> c_int;
    fn tcgetattr(fd: c_int, term: *mut Attributes) -> c_int;
    fn tcsetattr(fd: c_int, action: c_int, term: *const Attributes) -> c_int;
    fn tcgetpgrp(fd: c_int) -> c_int;
    fn getpgrp() -> c_int;
    fn ioctl(fd: c_int, request: abi::Request, ...) -> c_int;
    #[link_name = "poll"]
    fn c_poll(fds: *mut Watch, count: Count, timeout: c_int) -> c_int;
    pub fn fork() -> c_int;
    fn getpid() -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn dup2(fd: c_int, target: c_int) -> c_int;
    fn signal(sig: c_int, disposition: usize) -> usize;
    fn _exit(status: c_int) -> !;
}

#[cfg(test)]
mod tests {
    use crate::Watch;
    use crate::native::{Modes, foreground, poll, size};
    use std::io::{self, Read, Write};
    use std::os::fd::AsRawFd;

    #[test]
    fn standalone_poll_reports_every_ready_slot_without_consuming_data() -> io::Result<()> {
        let (mut reader, mut writer) = io::pipe()?;
        let mut slots = [
            Watch::read(reader.as_raw_fd()),
            Watch::read(-1),
            Watch::write(writer.as_raw_fd()),
        ];
        assert_eq!(poll(&mut slots[..1], 0)?, 0);
        assert_eq!(poll(&mut slots, 0)?, 1);
        assert!(!slots[0].ready() && !slots[1].ready() && slots[2].ready());
        writer.write_all(b"x")?;
        assert_eq!(poll(&mut slots, 0)?, 2);
        assert!(slots[0].ready() && !slots[1].ready() && slots[2].ready());
        let mut byte = [0];
        reader.read_exact(&mut byte)?;
        assert_eq!(byte, *b"x");
        assert_eq!(poll(&mut slots[..2], 0)?, 0);
        assert!(!slots[0].ready());
        drop(writer);
        assert_eq!(poll(&mut slots[..2], 0)?, 1);
        assert!(slots[0].ready());
        assert_eq!(reader.read(&mut byte)?, 0);
        Ok(())
    }

    #[test]
    fn a_pipe_has_no_terminal_properties() -> io::Result<()> {
        let (reader, _writer) = io::pipe()?;
        let fd = reader.as_raw_fd();
        assert!(!foreground(fd));
        assert!(size(fd).is_err());
        assert!(Modes::get(fd).is_err());
        Ok(())
    }
}
