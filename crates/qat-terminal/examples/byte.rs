//! Read exactly one byte without a supervisor. The host is responsible for
//! signal handling and job control. Use a disposable terminal for this demo.

#[cfg(unix)]
fn main() -> std::io::Result<()> {
    use qat_terminal::{Watch, native};
    use std::fs::File;
    use std::io::{self, Read, Write};
    use std::os::fd::{AsFd, AsRawFd};

    // Unbuffered reads leave any following input for the next consumer.
    let mut tty = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let fd = tty.as_raw_fd();
    if !native::foreground(fd) {
        return Err(io::Error::other("expected a foreground terminal"));
    }
    let size = native::size(fd)?;
    let saved = native::Modes::get(fd)?;
    let mut read = || -> io::Result<u8> {
        saved.keys().apply(fd)?;
        writeln!(io::stdout(), "{}x{} ready", size.cols, size.rows)?;
        let mut watch = [Watch::read(fd)];
        if native::poll(&mut watch, 5000)? == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut byte = [0];
        tty.read_exact(&mut byte)?;
        Ok(byte[0])
    };
    let result = read();
    saved.apply(fd)?;
    writeln!(io::stdout(), "received {}", result?)
}

#[cfg(not(unix))]
fn main() {}
