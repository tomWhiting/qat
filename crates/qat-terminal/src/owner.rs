//! Keep mode transitions in the supervisor. No document parsing here.

use std::fs::File;
use std::io::{Read, Write};
use std::marker::PhantomData;
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::{fs::OpenOptionsExt, net::UnixStream};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::sys::{self, Attributes};
use super::{BAD, Checked, Event, IN, OUT, Pager, Profile, REDRAW, Size, Watch, io};

// The default profile's transitions, kept by name for fault injection.
#[cfg_attr(not(test), expect(dead_code, reason = "named for patched builds"))]
const ENTER: &[u8] = Pager::ENTER;
#[cfg_attr(not(test), expect(dead_code, reason = "named for patched builds"))]
const LEAVE: &[u8] = Pager::LEAVE;

// Only a double failure needs this allocation. Keep both original errors
// for the caller and defer formatting until the supervisor is finished.
#[derive(Debug)]
struct RestoreError {
    primary: io::Error,
    restoration: io::Error,
}

impl std::fmt::Display for RestoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} (terminal restoration also failed: {})",
            self.primary, self.restoration
        )
    }
}

impl std::error::Error for RestoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.primary)
    }
}

fn both(primary: io::Error, restoration: io::Error) -> io::Error {
    io::Error::new(
        primary.kind(),
        RestoreError {
            primary,
            restoration,
        },
    )
}

fn restored<T>(result: io::Result<T>, cleanup: io::Result<()>) -> io::Result<T> {
    match (result, cleanup) {
        (result, Ok(())) => result,
        (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(other)) => Err(both(error, other)),
    }
}

/// The candidate controlling terminal. Probing never changes its modes.
pub struct Terminal<P: Profile = Pager> {
    tty: File,
    size: Size,
    original: Option<Attributes>,
    screen: bool,
    stalled: Option<Instant>,
    profile: PhantomData<fn() -> P>,
}

/// Try opening the controlling terminal for a foreground stdout.
///
/// # Errors
/// An unavailable terminal is a normal streaming fallback.
pub fn probe() -> io::Result<Option<Terminal>> {
    probe_with::<Pager>()
}

/// Probe for an application profile. Changes no mode, writes nothing and
/// reads no input. `None` covers a background or redirected stdout, no
/// pollable device, a size mismatch or a size below `P::MIN`.
///
/// # Errors
/// An unavailable terminal is a normal streaming fallback.
pub fn probe_with<P: Profile>() -> io::Result<Option<Terminal<P>>> {
    const { Checked::<P>::VALID };
    if !sys::foreground(1) {
        return Ok(None);
    }
    let mut options = File::options();
    options.read(true).write(true).custom_flags(sys::OPEN_FLAGS);
    // Darwin accepts termios calls on /dev/tty but poll reports POLLNVAL
    // for the alias. Open stdout's concrete PTY so nonblocking I/O cannot
    // change the shell's flags. A sandbox may permit only the inherited fd.
    let mut name = [0; 1024];
    let tty = sys::tty_name(&mut name)
        .and_then(|path| options.open(path).ok())
        .or_else(|| {
            if cfg!(target_os = "linux") {
                options.open("/dev/tty").ok()
            } else {
                None
            }
        })
        .or_else(|| {
            if !sys::duplex_stdout() {
                return None;
            }
            io::stdout()
                .as_fd()
                .try_clone_to_owned()
                .ok()
                .map(File::from)
        });
    let Some(tty) = tty else {
        return Ok(None);
    };
    let fd = tty.as_raw_fd();
    // Reject unpollable descriptors before consuming input or changing modes.
    let mut watch = [Watch::new(fd, IN | OUT)];
    sys::poll(&mut watch, 0)?;
    if watch[0].has(BAD) || !sys::foreground(fd) {
        return Ok(None);
    }
    let Ok(size) = sys::size(fd) else {
        return Ok(None);
    };
    if !size.usable(P::MIN) || sys::size(1).ok() != Some(size) {
        return Ok(None);
    }
    Ok(Some(Terminal {
        tty,
        size,
        original: None,
        screen: false,
        stalled: None,
        profile: PhantomData,
    }))
}

/// Poll a descriptor, such as a document before promotion. EOF counts as ready.
///
/// # Errors
/// Reports system polling failures.
pub fn readable(fd: i32, timeout_ms: i32) -> io::Result<bool> {
    let mut fds = [Watch::new(fd, IN)];
    sys::poll(&mut fds, timeout_ms)?;
    Ok(fds[0].has(IN | BAD))
}

/// Renderer-side endpoint. Only the supervisor touches the keyboard.
pub struct Control<P: Profile = Pager> {
    socket: UnixStream,
    ack: io::PipeWriter,
    received_key: bool,
    tty: i32,
    size: Size,
    profile: PhantomData<fn() -> P>,
}

impl<P: Profile> Control<P> {
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    /// After a key, sample the terminal input queue without reading it or
    /// acknowledging the key. Otherwise return false. This hint includes
    /// control bytes, hangups and errors. Use a bounded wait for the next
    /// event because a readable terminal need not produce another key.
    ///
    /// # Errors
    /// Reports polling errors, including interruption.
    pub fn input_pending(&self) -> io::Result<bool> {
        if self.received_key {
            readable(self.tty, 0)
        } else {
            Ok(false)
        }
    }

    /// Prefer keys to auxiliary readiness. Negative timeouts wait indefinitely.
    /// An interrupted wait returns `Timeout`.
    ///
    /// # Errors
    /// Reports polling failures, a lost owner or a failed size query.
    pub fn poll(&mut self, document: Option<i32>, timeout_ms: i32) -> io::Result<Event> {
        self.poll_many(
            &mut [Watch::CONTROL, Watch::read(document.unwrap_or(-1))],
            timeout_ms,
        )
    }

    /// Wait once for input, resize, or any of the caller's descriptors.
    /// Start the slice with [`Watch::CONTROL`]. Remaining slots report
    /// readiness independently, even when a control event wins. Service
    /// them in the order and within the budget your application chooses.
    ///
    /// As with [`Self::poll`], a valid wait acknowledges the previous key.
    /// A negative timeout sleeps until activity, zero only samples readiness.
    /// An interrupted wait returns [`Event::Timeout`].
    ///
    /// # Errors
    /// A missing control slot is invalid. Reports the same I/O failures as
    /// [`Self::poll`]. Ignore readiness on error.
    pub fn poll_many(&mut self, fds: &mut [Watch], timeout_ms: i32) -> io::Result<Event> {
        if fds.first().is_none_or(|w| w.events != 0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // A request for another event acknowledges the previous key. A
        // renderer that exits on quit never reads ahead into shell input.
        if self.received_key {
            self.ack.write_all(&[1])?;
            self.received_key = false;
        }
        fds[0] = Watch::read(self.socket.as_raw_fd());
        let result = sys::poll(fds, timeout_ms);
        let key_ready = fds[0].ready();
        fds[0] = Watch::CONTROL;
        match result {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                for slot in fds {
                    slot.ready = 0;
                }
                return Ok(Event::Timeout);
            }
            Err(error) => return Err(error),
            Ok(0) => return Ok(Event::Timeout),
            Ok(_) if !key_ready => return Ok(Event::Document),
            Ok(_) => (),
        }
        let mut key = [0];
        self.socket.read_exact(&mut key)?;
        if key[0] == REDRAW {
            let size = sys::size(self.tty)?;
            if size.usable(P::MIN) {
                self.size = size;
            }
            return Ok(Event::Resize(self.size));
        }
        self.received_key = true;
        Ok(Event::Key(key[0]))
    }
}

impl<P: Profile> Terminal<P> {
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    #[must_use]
    pub fn is_foreground(&self) -> bool {
        sys::foreground(self.tty.as_raw_fd()) && sys::foreground(1)
    }

    fn timeout(&mut self) -> io::Result<i32> {
        let elapsed = self.stalled.get_or_insert_with(Instant::now).elapsed();
        if elapsed >= Duration::from_millis(u64::from(P::DEADLINE_MS)) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(
            Checked::<P>::DEADLINE
                - i32::try_from(elapsed.as_millis()).expect("under the deadline"),
        )
    }

    // Quit can arrive with a full terminal queue. Finish even a partial
    // escape sequence, sharing the frame deadline until a write progresses.
    fn transition(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        let fd = self.tty.as_raw_fd();
        while !bytes.is_empty() {
            if !sys::foreground(fd) {
                return Err(io::Error::other("lost terminal foreground"));
            }
            match self.tty.write(bytes) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => {
                    self.stalled = None;
                    bytes = &bytes[n..];
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let mut watch = [Watch::new(fd, OUT)];
                    match sys::poll(&mut watch, self.timeout()?) {
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        result => result?,
                    };
                    if watch[0].has(BAD) {
                        return Err(io::ErrorKind::BrokenPipe.into());
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                    self.timeout()?;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn enter(&mut self) -> io::Result<bool> {
        let fd = self.tty.as_raw_fd();
        if !self.is_foreground() {
            return Ok(false);
        }
        self.size = sys::size(fd)?;
        if !self.size.usable(P::MIN) {
            return Ok(false);
        }
        let original = Attributes::get(fd)?;
        self.original = Some(original);
        if let Err(error) = original.keys().apply(fd) {
            self.restore().map_err(|other| both(error, other))?;
            return Ok(false);
        }
        self.screen = true;
        self.transition(P::ENTER)?;
        Ok(true)
    }

    fn restore(&mut self) -> io::Result<()> {
        let Some(saved) = self.original.take() else {
            return Ok(());
        };
        let fd = self.tty.as_raw_fd();
        let check = || {
            if sys::foreground(fd) {
                Ok(())
            } else {
                Err(io::Error::other(
                    "lost terminal foreground before restoration",
                ))
            }
        };
        check()?;
        let screen = if std::mem::take(&mut self.screen) {
            self.transition(P::LEAVE)
        } else {
            Ok(())
        };
        // LEAVE may have waited for output. Check ownership again, and
        // retry an interrupted set or readback just once. Never repeat
        // escape sequences or allow Drop to restart a failed rollback.
        let apply = || check().and_then(|()| saved.apply(fd));
        let modes = match apply() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                apply().map_err(|other| both(error, other))
            }
            result => result,
        };
        restored(screen, modes)
    }

    /// Run the renderer under a supervisor and return its failure flag.
    /// `None` means setup was refused before consuming any document input.
    ///
    /// # Safety
    /// The calling program must be single-threaded through fork, with no
    /// outstanding mutable stdout borrow or external child reaper. Only
    /// call from a CLI process with standard signal dispositions.
    ///
    /// # Errors
    /// Reports setup, worker, job control and restoration failures.
    pub unsafe fn run(
        mut self,
        worker: impl FnOnce(&mut Control<P>) -> io::Result<bool>,
    ) -> io::Result<Option<bool>> {
        let (mut receipt, ack) = io::pipe()?;
        let (mut owner, socket) = UnixStream::pair()?;
        owner.set_nonblocking(true)?;
        let mut handlers = sys::Handlers::install()?;
        let result = (|| {
            if !self.enter()? {
                return Ok(None);
            }
            // SAFETY: run requires a single-threaded caller. The child exits
            // via _exit, bypassing inherited terminal restoration guards.
            let pid = unsafe { sys::fork() };
            if pid < 0 {
                return Err(io::Error::last_os_error());
            }
            if pid == 0 {
                // A debug unwind in the renderer must never restore modes.
                self.original = None;
                drop(receipt);
                drop(owner);
                drop(handlers);
                if sys::redirect(socket.as_raw_fd()).is_err() {
                    sys::exit(2);
                }
                let mut control = Control {
                    socket,
                    ack,
                    received_key: false,
                    tty: self.tty.as_raw_fd(),
                    size: self.size,
                    profile: PhantomData,
                };
                let result = worker(&mut control);
                if io::stdout().flush().is_err() {
                    sys::exit(2);
                }
                sys::exit(result.map_or(2, i32::from));
            }
            drop(socket);
            drop(ack);
            let mut child = Child(pid);
            self.pump(&mut owner, &mut receipt, &mut handlers.wake, &mut child)
                .map(Some)
        })();
        restored(result, self.restore())
    }

    fn pause(&mut self, child: &mut Child) -> io::Result<()> {
        sys::send(child.0, sys::STOP)?;
        let Some(status) = sys::wait(child.0, sys::UNTRACED)? else {
            return Err(io::ErrorKind::Interrupted.into());
        };
        if status & 0xff != 0x7f {
            child.0 = 0;
            return Err(io::Error::other("renderer exited during suspend"));
        }
        self.restore()?;
        loop {
            if sys::END.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            sys::suspend()?;
            if sys::END.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if self.is_foreground() {
                break;
            }
            // A group-wide SIGCONT may have woken the child in the
            // background. Keep producers paused until foreground entry.
            sys::send(child.0, sys::STOP)?;
        }
        if !self.enter()? {
            return Err(io::Error::other("terminal unavailable on resume"));
        }
        sys::send(child.0, sys::CONT)
    }

    fn pump(
        &mut self,
        socket: &mut UnixStream,
        receipt: &mut io::PipeReader,
        wake: &mut UnixStream,
        child: &mut Child,
    ) -> io::Result<bool> {
        let fd = self.tty.as_raw_fd();
        let mut buffer = [0_u8; 8192];
        let mut bytes = &[][..];
        let mut redraw = false;
        let mut pending = false;
        loop {
            if sys::END.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if sys::PAUSE.swap(false, Ordering::Relaxed) {
                self.pause(child)?;
                bytes = &[];
                redraw = true;
                self.stalled = None;
            }
            if !self.is_foreground() {
                return Err(io::Error::other("lost terminal foreground"));
            }
            let now = sys::size(fd)?;
            if now.usable(P::MIN) && self.size != now {
                self.size = now;
                redraw = true;
            }
            if redraw {
                match socket.write(&[REDRAW]) {
                    Ok(1) => redraw = false,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
                    Err(e) => return Err(e),
                    _ => return Err(io::ErrorKind::WriteZero.into()),
                }
            }
            // Sleep indefinitely at rest. Only undelivered terminal bytes
            // have a deadline. Progress starts a new deadline interval.
            let timeout = if bytes.is_empty() {
                -1
            } else {
                self.timeout()?
            };
            let input = if pending { 0 } else { IN };
            let frames = if bytes.is_empty() { IN } else { 0 };
            let mut watches = [
                Watch::new(fd, if bytes.is_empty() { input } else { input | OUT }),
                Watch::new(
                    if frames != 0 || redraw {
                        socket.as_raw_fd()
                    } else {
                        -1
                    },
                    if redraw { frames | OUT } else { frames },
                ),
                Watch::new(if pending { receipt.as_raw_fd() } else { -1 }, IN),
                Watch::new(wake.as_raw_fd(), IN),
            ];
            match sys::poll(&mut watches, timeout) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                result => result?,
            };
            if watches[3].has(IN | BAD) {
                if wake.read(&mut [0; 256])? == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                continue;
            }
            if watches[0].has(BAD) {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            // Foreground ownership can pass back to the shell during poll.
            // A ready byte may already belong to the shell.
            if watches[0].has(IN | OUT) && !sys::foreground(fd) {
                return Err(io::Error::other("lost terminal foreground"));
            }
            if watches[2].has(IN | BAD) {
                let mut ack = [0];
                if receipt.read(&mut ack)? == 0 {
                    return child.finish();
                }
                pending = false;
            }
            if watches[0].has(OUT) {
                match self.tty.write(bytes) {
                    Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                    Ok(n) => {
                        bytes = &bytes[n..];
                        self.stalled = None;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
                    Err(e) => return Err(e),
                }
            }
            if bytes.is_empty() && watches[1].has(IN | BAD) {
                let n = socket.read(&mut buffer)?;
                if n == 0 {
                    return child.finish();
                }
                bytes = &buffer[..n];
            }
            if watches[0].has(IN) {
                pending = self.forward_key(socket)?;
            }
        }
    }

    /// A forwarded key needs an acknowledgement before the next read.
    fn forward_key(&mut self, socket: &mut UnixStream) -> io::Result<bool> {
        let mut key = [0];
        match self.tty.read(&mut key) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            // Profile bytes are constants; a valid profile excludes REDRAW
            // and keeps END and SUSPEND disjoint, so the order is immaterial.
            Ok(_) => match key[0] {
                byte if P::END.contains(&byte) => return Err(io::ErrorKind::Interrupted.into()),
                byte if P::SUSPEND == Some(byte) => sys::PAUSE.store(true, Ordering::Relaxed),
                REDRAW => (),
                _ => {
                    socket.write_all(&key)?;
                    return Ok(true);
                }
            },
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
            Err(e) => return Err(e),
        }
        Ok(false)
    }
}

impl<P: Profile> Drop for Terminal<P> {
    fn drop(&mut self) {
        drop(self.restore());
    }
}

struct Child(i32);
impl Child {
    fn finish(&mut self) -> io::Result<bool> {
        let status = sys::wait(self.0, 0)?;
        self.0 = 0;
        match status {
            Some(0) => Ok(false),
            Some(256) => Ok(true),
            _ => Err(io::Error::other("pager renderer failed")),
        }
    }
}
impl Drop for Child {
    fn drop(&mut self) {
        if self.0 != 0 {
            drop(sys::send(self.0, sys::KILL));
            drop(sys::wait(self.0, 0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ENTER, LEAVE, PhantomData, Terminal, both};
    use crate::{Pager, Profile, Size};
    use std::io::{self, Read, Write};
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::Ordering;

    #[test]
    fn wait_reports_all_sources_without_reading_ahead() -> io::Result<()> {
        use crate::{Control, Event, Watch};
        use std::os::fd::AsRawFd;

        let (mut owner, socket) = UnixStream::pair()?;
        let (mut receipt, ack) = io::pipe()?;
        let mut control = Control::<Pager> {
            socket,
            ack,
            received_key: false,
            tty: -1,
            size: Size { rows: 2, cols: 1 },
            profile: PhantomData,
        };
        let (mut left, mut a) = io::pipe()?;
        let (right, b) = io::pipe()?;
        let mut set = [
            Watch::CONTROL,
            Watch::read(left.as_raw_fd()),
            Watch::read(right.as_raw_fd()),
        ];
        assert_eq!(control.poll_many(&mut set, 0)?, Event::Timeout);
        assert!(set.iter().all(|slot| !slot.ready()));
        a.write_all(b"x")?;
        owner.write_all(b"a")?;
        assert_eq!(control.poll_many(&mut set, 0)?, Event::Key(b'a'));
        assert!(set[1].ready() && !set[2].ready());
        for bad in [&mut set[1..], &mut []] {
            assert_eq!(
                control
                    .poll_many(bad, 0)
                    .expect_err("missing control")
                    .kind(),
                io::ErrorKind::InvalidInput
            );
        }
        assert!(!super::readable(receipt.as_raw_fd(), 0)?);
        drop(b);
        assert_eq!(control.poll_many(&mut set, 0)?, Event::Document);
        assert!(set[1].ready() && set[2].ready());
        assert!(super::readable(receipt.as_raw_fd(), 0)?);
        let mut byte = [0];
        receipt.read_exact(&mut byte)?;
        assert_eq!(byte, [1]);
        left.read_exact(&mut byte)?;
        assert_eq!(byte, *b"x");
        assert_eq!(control.poll_many(&mut set, 0)?, Event::Document);
        assert!(!set[1].ready() && set[2].ready());
        assert_eq!(control.poll_many(&mut set[..2], 0)?, Event::Timeout);
        set[1] = Watch::write(a.as_raw_fd());
        assert_eq!(control.poll_many(&mut set[..2], 0)?, Event::Document);
        assert!(set[1].ready());
        assert!(!super::readable(receipt.as_raw_fd(), 0)?);
        Ok(())
    }

    #[test]
    fn pending_input_neither_reads_nor_acknowledges_a_key() -> io::Result<()> {
        use crate::{Control, Event};
        use std::os::fd::AsRawFd;

        let (mut owner, socket) = UnixStream::pair()?;
        let (receipt, ack) = io::pipe()?;
        let (mut tty, mut writer) = io::pipe()?;
        let mut control = Control::<Pager> {
            socket,
            ack,
            received_key: false,
            tty: tty.as_raw_fd(),
            size: Size { rows: 2, cols: 1 },
            profile: PhantomData,
        };
        writer.write_all(b"b")?;
        assert!(!control.input_pending()?);
        owner.write_all(b"a")?;
        assert_eq!(control.poll(None, 0)?, Event::Key(b'a'));
        assert!(control.input_pending()?);
        assert!(!super::readable(receipt.as_raw_fd(), 0)?);
        let mut byte = [0];
        tty.read_exact(&mut byte)?;
        assert_eq!(&byte, b"b");
        assert!(!control.input_pending()?);
        assert_eq!(control.poll(None, 0)?, Event::Timeout);
        assert!(super::readable(receipt.as_raw_fd(), 0)?);
        Ok(())
    }

    #[test]
    fn default_transitions_keep_their_names() {
        assert_eq!(ENTER, b"\x1b[?1049h\x1b[?25l");
        assert_eq!(LEAVE, b"\x1b[0m\x1b[?25h\x1b[?1049l");
    }

    #[test]
    fn double_failure_text_is_unchanged() {
        let error = both(
            io::Error::other("terminal mode readback failed"),
            io::Error::other("refused set"),
        );
        assert_eq!(
            error.to_string(),
            "terminal mode readback failed (terminal restoration also failed: refused set)"
        );
        let source = std::error::Error::source(error.get_ref().expect("wrapped"));
        assert_eq!(
            source.expect("primary").to_string(),
            "terminal mode readback failed"
        );
    }

    // Disjoint from the pager's choices: Ctrl-C is a key, Ctrl-G ends, no
    // suspend byte.
    struct Prompt;
    impl Profile for Prompt {
        const ENTER: &'static [u8] = b"\x1b[?2004h";
        const LEAVE: &'static [u8] = b"\x1b[?2004l";
        const END: &'static [u8] = &[7];
        const SUSPEND: Option<u8> = None;
        const MIN: Size = Size { rows: 1, cols: 1 };
        const DEADLINE_MS: u32 = 1;
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Seen {
        Forwarded(u8),
        Held,
        Ended,
    }
    use Seen::{Ended, Forwarded, Held};

    fn ago(elapsed: std::time::Duration) -> std::time::Instant {
        std::time::Instant::now()
            .checked_sub(elapsed)
            .expect("monotonic clock past the interval")
    }

    /// Feed bytes through the owner's key path, one read each.
    fn forward<P: Profile>(bytes: &[u8]) -> Vec<Seen> {
        let (reader, mut writer) = io::pipe().expect("pipe");
        writer.write_all(bytes).expect("write");
        let mut terminal = Terminal::<P> {
            tty: std::os::fd::OwnedFd::from(reader).into(),
            size: Size { rows: 2, cols: 1 },
            original: None,
            screen: false,
            stalled: None,
            profile: PhantomData,
        };
        let (mut owner, mut renderer) = UnixStream::pair().expect("socket");
        let mut seen = Vec::new();
        for _ in bytes {
            seen.push(match terminal.forward_key(&mut owner) {
                Ok(true) => {
                    let mut key = [0];
                    renderer.read_exact(&mut key).expect("forwarded");
                    Forwarded(key[0])
                }
                Ok(false) => Held,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => Ended,
                Err(error) => panic!("{error}"),
            });
        }
        seen
    }

    #[test]
    fn profiles_choose_intercepted_bytes() {
        crate::sys::PAUSE.store(false, Ordering::Relaxed);
        assert_eq!(
            forward::<Pager>(&[b'q', 3, 28, 0xff, 7]),
            [Forwarded(b'q'), Ended, Ended, Held, Forwarded(7)]
        );
        assert!(!crate::sys::PAUSE.load(Ordering::Relaxed));
        assert_eq!(forward::<Pager>(&[26]), [Held]);
        assert!(crate::sys::PAUSE.swap(false, Ordering::Relaxed));
        assert_eq!(
            forward::<Prompt>(&[3, 28, 26, 0xff, 7]),
            [Forwarded(3), Forwarded(28), Forwarded(26), Held, Ended]
        );
        assert!(!crate::sys::PAUSE.load(Ordering::Relaxed));
    }

    #[test]
    fn profiles_choose_the_deadline() {
        let mut terminal = Terminal::<Prompt> {
            tty: std::os::fd::OwnedFd::from(io::pipe().expect("pipe").0).into(),
            size: Size { rows: 1, cols: 1 },
            original: None,
            screen: false,
            stalled: Some(ago(std::time::Duration::from_millis(1))),
            profile: PhantomData,
        };
        assert_eq!(
            terminal.timeout().expect_err("expired").kind(),
            io::ErrorKind::TimedOut
        );
        // The pager keeps its two-second interval from a fresh start.
        let mut pager = Terminal::<Pager> {
            tty: terminal.tty.try_clone().expect("clone"),
            size: Size { rows: 2, cols: 1 },
            original: None,
            screen: false,
            stalled: Some(ago(std::time::Duration::from_secs(2))),
            profile: PhantomData,
        };
        pager.stalled = Some(ago(std::time::Duration::from_secs(2)));
        assert_eq!(
            pager.timeout().expect_err("expired").kind(),
            io::ErrorKind::TimedOut
        );
        pager.stalled = None;
        assert!(matches!(pager.timeout(), Ok(1..=2000)));
    }
}
