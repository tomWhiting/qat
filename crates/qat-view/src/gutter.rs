//! Decimal labels for physical source lines.

/// A single source in the streaming view. Six columns grow as needed.
/// The trailing tab separates the label from unmodified line content.
pub struct Gutter {
    number: u64,
    label: [u8; 21],
}

impl Default for Gutter {
    fn default() -> Self {
        let mut label = [b' '; 21];
        label[20] = b'\t';
        Self { number: 0, label }
    }
}

impl Gutter {
    /// Call once at the start of a physical line, including an empty line.
    /// Returns `None` on exhaustion instead of wrapping to zero.
    pub fn advance(&mut self) -> Option<&[u8]> {
        self.number = self.number.checked_add(1)?;
        let mut n = self.number;
        let mut first = 20;
        while n > 0 {
            first -= 1;
            self.label[first] = b'0' + u8::try_from(n % 10).ok()?;
            n /= 10;
        }
        Some(&self.label[first.min(14)..])
    }
}

#[cfg(test)]
mod tests {
    use super::Gutter;

    #[test]
    fn padding_tracks_decimal_width() {
        let mut gutter = Gutter::default();
        for expected in 1..=101 {
            let label = format!("{expected:6}\t");
            assert_eq!(gutter.advance(), Some(label.as_bytes()));
        }
        gutter.number = 999_999;
        assert_eq!(gutter.advance(), Some(b"1000000\t".as_slice()));
    }

    #[test]
    fn exhausted_counter_stays_exhausted() {
        let mut gutter = Gutter {
            number: u64::MAX - 1,
            ..Gutter::default()
        };
        assert_eq!(gutter.advance(), Some(b"18446744073709551615\t".as_slice()));
        assert_eq!(gutter.advance(), None);
        assert_eq!(gutter.advance(), None);
    }
}
