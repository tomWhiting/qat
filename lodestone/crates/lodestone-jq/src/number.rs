//! Exact equality of validated JSON number spellings, as jq 1.7 compares
//! number literals. No conversion to binary floating point and no heap.
//!
//! A nonzero number is a sign, its significant digits and the position of
//! the first of them. Two spellings are equal when all three agree. Every
//! zero is equal to every other zero. Exponents of any length are compared
//! digit by digit from the right with a signed carry.
use lodestone_json::Cancelled;

/// Bytes examined between cancellation checks.
const PACE: usize = 4096;

/// Counts examined bytes and asks the caller at each [`PACE`] boundary.
pub struct Pace<'c, F> {
    left: usize,
    cancelled: &'c mut F,
}

impl<'c, F: FnMut() -> bool> Pace<'c, F> {
    pub const fn new(cancelled: &'c mut F) -> Self {
        Self {
            left: PACE,
            cancelled,
        }
    }

    fn step(&mut self) -> Result<(), Cancelled> {
        if self.left == 0 {
            self.left = PACE;
            if (self.cancelled)() {
                return Err(Cancelled);
            }
        }
        self.left -= 1;
        Ok(())
    }
}

/// One spelling, located once. Digit positions count mantissa digits in
/// order, ignoring the decimal point.
#[derive(Clone, Copy, Debug)]
pub struct Number<'a> {
    negative: bool,
    mantissa: &'a [u8],
    /// Exponent digits without their sign, possibly empty.
    exponent: &'a [u8],
    exponent_negative: bool,
    /// Digits before the decimal point.
    integer: usize,
    /// First and last nonzero digit positions, or `None` for zero.
    significant: Option<(usize, usize)>,
}

impl<'a> Number<'a> {
    /// Locate the parts of a validated JSON number.
    ///
    /// # Errors
    /// Return [`Cancelled`] on the first true check.
    pub fn locate(
        raw: &'a [u8],
        pace: &mut Pace<'_, impl FnMut() -> bool>,
    ) -> Result<Self, Cancelled> {
        let negative = raw.first() == Some(&b'-');
        let body = &raw[usize::from(negative)..];
        let split = body
            .iter()
            .position(|&b| matches!(b, b'e' | b'E'))
            .unwrap_or(body.len());
        let (mantissa, rest) = body.split_at(split);
        let (exponent, exponent_negative) = match rest {
            [] => (rest, false),
            [_, b'-', digits @ ..] => (digits, true),
            [_, b'+', digits @ ..] | [_, digits @ ..] => (digits, false),
        };
        let mut integer = 0;
        let mut position = 0;
        let mut significant = None;
        let mut point = false;
        for &byte in mantissa {
            pace.step()?;
            if byte == b'.' {
                point = true;
                continue;
            }
            if !point {
                integer += 1;
            }
            if byte != b'0' {
                significant =
                    Some(significant.map_or((position, position), |(first, _)| (first, position)));
            }
            position += 1;
        }
        Ok(Self {
            negative,
            mantissa,
            exponent,
            exponent_negative,
            integer,
            significant,
        })
    }

    /// Mantissa digits in order, without the decimal point.
    fn digits(&self) -> impl Iterator<Item = u8> + 'a {
        self.mantissa.iter().copied().filter(|&b| b != b'.')
    }
}

/// Exact equality of two located spellings.
///
/// # Errors
/// Return [`Cancelled`] on the first true check.
pub fn equal(
    a: &Number<'_>,
    b: &Number<'_>,
    pace: &mut Pace<'_, impl FnMut() -> bool>,
) -> Result<bool, Cancelled> {
    let (Some((a_first, a_last)), Some((b_first, b_last))) = (a.significant, b.significant) else {
        return Ok(a.significant.is_none() && b.significant.is_none());
    };
    if a.negative != b.negative || a_last - a_first != b_last - b_first {
        return Ok(false);
    }
    // The first significant digit sits at exponent + integer - first.
    // Positions are bounded by the input, so the difference fits.
    let shift = |n: &Number<'_>, first: usize| {
        i64::try_from(n.integer).unwrap_or(i64::MAX) - i64::try_from(first).unwrap_or(i64::MAX)
    };
    let offset = shift(a, a_first) - shift(b, b_first);
    if !same_position(a, b, offset, pace)? {
        return Ok(false);
    }
    let mut left = a.digits().skip(a_first);
    let mut right = b.digits().skip(b_first);
    for _ in a_first..=a_last {
        pace.step()?;
        if left.next() != right.next() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether `a.exponent + offset == b.exponent`, for exponents of any length.
/// Subtract digit by digit from the right with a signed carry. Each column
/// must leave zero, and so must the final carry. The carry stays within
/// one digit of the starting offset's magnitude, divided at every column.
fn same_position(
    a: &Number<'_>,
    b: &Number<'_>,
    offset: i64,
    pace: &mut Pace<'_, impl FnMut() -> bool>,
) -> Result<bool, Cancelled> {
    let sign = |negative: bool| if negative { -1 } else { 1 };
    let (sa, sb) = (sign(a.exponent_negative), sign(b.exponent_negative));
    let (mut i, mut j) = (a.exponent.len(), b.exponent.len());
    let mut carry = offset;
    while i > 0 || j > 0 || carry != 0 {
        pace.step()?;
        let digit = |digits: &[u8], at: &mut usize| {
            if *at == 0 {
                0
            } else {
                *at -= 1;
                i64::from(digits[*at] - b'0')
            }
        };
        let column = sa * digit(a.exponent, &mut i) - sb * digit(b.exponent, &mut j) + carry;
        if column.rem_euclid(10) != 0 {
            return Ok(false);
        }
        carry = column.div_euclid(10);
    }
    Ok(true)
}
