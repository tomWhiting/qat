//! An instant with millisecond precision, as a JavaScript `Date` holds it.
//!
//! On the wire it is the text `Date.prototype.toISOString` writes, which is
//! also what `JSON.stringify` writes for a `Date`. Nothing here reads a clock.

use super::codec::{Cx, Decode, DecodeError, Encode};
use super::json::Json;

/// The furthest a JavaScript `Date` reaches either side of the epoch.
pub const MAX_MILLIS: i64 = 8_640_000_000_000_000;

const DAY: i64 = 86_400_000;

/// Milliseconds since 1970-01-01T00:00:00Z, within the range of a `Date`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl Timestamp {
    /// `None` outside the range of a JavaScript `Date`, where `toISOString`
    /// throws.
    pub fn from_millis(millis: i64) -> Option<Self> {
        (-MAX_MILLIS..=MAX_MILLIS)
            .contains(&millis)
            .then_some(Self(millis))
    }

    pub fn millis(self) -> i64 {
        self.0
    }

    /// The text `toISOString` writes: `YYYY-MM-DDTHH:mm:ss.sssZ`, with a
    /// signed six-digit year outside 0000 to 9999.
    pub fn to_text(self) -> String {
        let (year, month, day) = civil(self.0.div_euclid(DAY));
        let rest = self.0.rem_euclid(DAY);
        let (hour, minute) = (rest / 3_600_000, rest / 60_000 % 60);
        let (second, milli) = (rest / 1000 % 60, rest % 1000);
        let year = if (0..=9999).contains(&year) {
            format!("{year:04}")
        } else {
            format!("{}{:06}", if year < 0 { '-' } else { '+' }, year.abs())
        };
        format!("{year}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z")
    }

    /// Reads exactly the text [`Timestamp::to_text`] writes. Other spellings
    /// of the same instant are refused, so decoding then encoding a value
    /// never changes its bytes.
    pub fn parse(text: &str) -> Option<Self> {
        let (year, rest) = match text.as_bytes().first()? {
            b'+' | b'-' => (text.get(..7)?, text.get(7..)?),
            _ => (text.get(..4)?, text.get(4..)?),
        };
        let year: i64 = year.parse().ok()?;
        let bytes = rest.as_bytes();
        if bytes.len() != 20 {
            return None;
        }
        let field = |at: usize, len: usize| -> Option<i64> {
            let digits = rest.get(at..at + len)?;
            digits
                .bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| digits.parse().ok())?
        };
        let (month, day) = (field(1, 2)?, field(4, 2)?);
        let (hour, minute) = (field(7, 2)?, field(10, 2)?);
        let (second, milli) = (field(13, 2)?, field(16, 3)?);
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let millis = days(year, month, day)
            .checked_mul(DAY)?
            .checked_add(hour * 3_600_000 + minute * 60_000 + second * 1000 + milli)?;
        // Writing it back rejects every other spelling: separators, a day past
        // the end of its month, an hour of 24, a padded or negative-zero year.
        Self::from_millis(millis).filter(|stamp| stamp.to_text() == text)
    }
}

/// Year, month and day of a count of days since the epoch, in the proleptic
/// Gregorian calendar.
fn civil(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Days since the epoch of a date in the proleptic Gregorian calendar.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

impl Encode for Timestamp {
    fn encode(&self) -> Json {
        Json::String(self.to_text())
    }
}

impl Decode for Timestamp {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        let expected = "an instant as toISOString writes it";
        match value {
            Json::String(text) => Self::parse(text).ok_or_else(|| cx.error(expected, value)),
            other => Err(cx.error(expected, other)),
        }
    }
}
