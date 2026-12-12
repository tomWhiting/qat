//! The terminal's width.

/// Columns assumed when the terminal will not say.
const FALLBACK: usize = 80;

/// The width of the terminal on standard output, then `$COLUMNS`, then 80.
pub fn width() -> usize {
    ioctl_width().or_else(columns_env).unwrap_or(FALLBACK)
}

fn columns_env() -> Option<usize> {
    let columns = std::env::var_os("COLUMNS")?;
    parse_columns(columns.as_encoded_bytes())
}

/// Match the positive width range of the native terminal size field.
fn parse_columns(text: &[u8]) -> Option<usize> {
    let n = std::str::from_utf8(text).ok()?.trim().parse::<u16>().ok()?;
    (n > 0).then_some(usize::from(n))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn ioctl_width() -> Option<usize> {
    use std::ffi::{c_int, c_ulong};

    #[repr(C)]
    struct Winsize {
        rows: u16,
        cols: u16,
        x_pixels: u16,
        y_pixels: u16,
    }

    #[cfg(target_os = "macos")]
    const TIOCGWINSZ: c_ulong = 0x4008_7468;
    #[cfg(target_os = "linux")]
    const TIOCGWINSZ: c_ulong = 0x5413;
    const STDOUT: c_int = 1;

    unsafe extern "C" {
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    }

    let mut size = Winsize {
        rows: 0,
        cols: 0,
        x_pixels: 0,
        y_pixels: 0,
    };
    // SAFETY: TIOCGWINSZ writes one `struct winsize`, which `Winsize` matches
    // field for field, through a pointer to a live, exclusively borrowed value.
    // On any failure it writes nothing and returns -1.
    let status = unsafe { ioctl(STDOUT, TIOCGWINSZ, &raw mut size) };
    (status == 0 && size.cols > 0).then_some(usize::from(size.cols))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const fn ioctl_width() -> Option<usize> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns() {
        assert_eq!(parse_columns(b"120"), Some(120));
        assert_eq!(parse_columns(b" 7\n"), Some(7));
        assert_eq!(parse_columns(b"0"), None);
        assert_eq!(parse_columns(b"65535"), Some(65535));
        assert_eq!(parse_columns(b"65536"), None);
        assert_eq!(parse_columns(b"18446744073709551615"), None);
        assert_eq!(parse_columns(b"wide"), None);
        assert_eq!(parse_columns(b"\xff"), None);
    }

    #[test]
    fn width_is_positive() {
        assert!(width() > 0);
    }
}
