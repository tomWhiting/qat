//! A number can end immediately before a structural byte. Return that
//! byte to the grammar. All other token endings consume their final byte.
pub enum Progress {
    Start,
    Inside,
    End,
    Delimiter,
}

pub enum Lex {
    Idle,
    Text,
    Escape,
    Hex(u8),
    Utf8(u8, u8, u8),
    Word(&'static [u8]),
    Minus,
    Zero,
    Integer,
    Dot,
    Fraction,
    Exp,
    Sign,
    Power,
}
impl Lex {
    pub const fn start(b: u8) -> Option<Self> {
        Some(match b {
            b'"' => Self::Text,
            b'-' => Self::Minus,
            b'0' => Self::Zero,
            b'1'..=b'9' => Self::Integer,
            b't' => Self::Word(b"rue"),
            b'f' => Self::Word(b"alse"),
            b'n' => Self::Word(b"ull"),
            _ => return None,
        })
    }
    pub const fn number_complete(&self) -> bool {
        matches!(
            self,
            Self::Zero | Self::Integer | Self::Fraction | Self::Power
        )
    }
    pub fn step(&mut self, b: u8) -> Option<Progress> {
        *self = match (&*self, b) {
            (Self::Idle, _) => return Some(Progress::Start),
            (Self::Text, b'"') => return Some(Progress::End),
            (Self::Text, b'\\') => Self::Escape,
            (Self::Text, 0x20..=0x7f)
            | (Self::Escape, b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => Self::Text,
            (Self::Text, 0xc2..=0xdf) => Self::Utf8(1, 0x80, 0xbf),
            (Self::Text, 0xe0) => Self::Utf8(2, 0xa0, 0xbf),
            (Self::Text, 0xed) => Self::Utf8(2, 0x80, 0x9f),
            (Self::Text, 0xe1..=0xef) => Self::Utf8(2, 0x80, 0xbf),
            (Self::Text, 0xf0) => Self::Utf8(3, 0x90, 0xbf),
            (Self::Text, 0xf1..=0xf3) => Self::Utf8(3, 0x80, 0xbf),
            (Self::Text, 0xf4) => Self::Utf8(3, 0x80, 0x8f),
            (Self::Utf8(n, lo, hi), _) if (*lo..=*hi).contains(&b) => {
                if *n == 1 {
                    Self::Text
                } else {
                    Self::Utf8(n - 1, 0x80, 0xbf)
                }
            }
            (Self::Escape, b'u') => Self::Hex(4),
            (Self::Hex(n), _) if b.is_ascii_hexdigit() => {
                if *n == 1 {
                    Self::Text
                } else {
                    Self::Hex(n - 1)
                }
            }
            (Self::Word([first, rest @ ..]), _) if *first == b => {
                if rest.is_empty() {
                    return Some(Progress::End);
                }
                Self::Word(rest)
            }
            (Self::Minus, b'0') => Self::Zero,
            (Self::Minus, b'1'..=b'9') | (Self::Integer, b'0'..=b'9') => Self::Integer,
            (Self::Integer | Self::Zero, b'.') => Self::Dot,
            (Self::Dot | Self::Fraction, b'0'..=b'9') => Self::Fraction,
            (Self::Zero | Self::Integer | Self::Fraction, b'e' | b'E') => Self::Exp,
            (Self::Exp, b'+' | b'-') => Self::Sign,
            (Self::Exp | Self::Sign | Self::Power, b'0'..=b'9') => Self::Power,
            _ if self.number_complete() => return Some(Progress::Delimiter),
            _ => return None,
        };
        Some(Progress::Inside)
    }
}
