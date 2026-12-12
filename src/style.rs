//! Colour: the palette, and the escape sequences that carry it to a terminal.

#[cfg(verus_only)]
use vstd::prelude::*;

/// A 24-bit colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// Text attributes, as a bit set.
pub const BOLD: u8 = 1;
pub const DIM: u8 = 1 << 1;
pub const ITALIC: u8 = 1 << 2;
pub const UNDERLINE: u8 = 1 << 3;
pub const STRIKE: u8 = 1 << 4;

/// Everything that decides how a run of text looks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Style {
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    pub attrs: u8,
}

impl Style {
    /// The terminal's own default look.
    pub const PLAIN: Self = Self {
        fg: None,
        bg: None,
        attrs: 0,
    };

    const fn fg(r: u8, g: u8, b: u8) -> Self {
        Self {
            fg: Some(Rgb(r, g, b)),
            bg: None,
            attrs: 0,
        }
    }

    /// This style with `attrs` added.
    #[must_use]
    pub const fn with(self, attrs: u8) -> Self {
        Self {
            fg: self.fg,
            bg: self.bg,
            attrs: self.attrs | attrs,
        }
    }

    /// `over` laid on top of `self`: its colours win where it has them, attributes merge.
    #[must_use]
    pub const fn under(self, over: Self) -> Self {
        Self {
            fg: if over.fg.is_some() { over.fg } else { self.fg },
            bg: if over.bg.is_some() { over.bg } else { self.bg },
            attrs: self.attrs | over.attrs,
        }
    }
}

/// How many colours the terminal can show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depth {
    /// No escape sequences at all.
    None,
    /// The xterm 256-colour palette.
    Ansi256,
    /// 24-bit colour.
    TrueColor,
}

/// The palette. Muted, warm, and quiet enough to read all day.
pub mod theme {
    use super::{BOLD, DIM, ITALIC, STRIKE, Style};

    pub const KEYWORD: Style = Style::fg(0xCF, 0x8E, 0x6D);
    pub const TYPE: Style = Style::fg(0xE2, 0xC0, 0x8D);
    pub const FUNCTION: Style = Style::fg(0x8C, 0xB4, 0xD8);
    pub const MACRO: Style = Style::fg(0x8C, 0xB4, 0xD8).with(ITALIC);
    pub const STRING: Style = Style::fg(0xA8, 0xC0, 0x8A);
    pub const ESCAPE: Style = Style::fg(0xD9, 0xA0, 0x6A);
    pub const NUMBER: Style = Style::fg(0xD4, 0xA0, 0xC4);
    pub const CONSTANT: Style = Style::fg(0xD4, 0xA0, 0xC4);
    pub const COMMENT: Style = Style::fg(0x6E, 0x73, 0x82).with(ITALIC);
    pub const ATTRIBUTE: Style = Style::fg(0x92, 0x9C, 0xAE);
    pub const LIFETIME: Style = Style::fg(0xE0, 0xAF, 0x68).with(ITALIC);
    pub const VARIABLE: Style = Style::fg(0xE0, 0xAF, 0x68);
    pub const KEY: Style = Style::fg(0x9C, 0xC5, 0xC0);
    pub const OPERATOR: Style = Style::fg(0x9A, 0xA4, 0xB4);
    pub const PUNCT: Style = Style::fg(0x7C, 0x84, 0x94);

    // Headings rank by colour and weight alone: no underlines, nothing centred.
    pub const HEADING: Style = Style::fg(0xD9, 0xAE, 0x6A).with(BOLD);
    pub const HEADING_2: Style = Style::fg(0xD9, 0xAE, 0x6A);
    pub const HEADING_MINOR: Style = Style::fg(0xB8, 0x9E, 0x78);
    pub const BULLET: Style = Style::fg(0xB8, 0x96, 0x60);
    pub const QUOTE_MARK: Style = Style::fg(0x5C, 0x63, 0x70);
    pub const QUOTE: Style = Style::fg(0xB8, 0xBE, 0xC9).with(ITALIC);
    pub const RULE: Style = Style::fg(0x4C, 0x52, 0x5E);
    pub const INLINE_CODE: Style = Style {
        fg: Some(super::Rgb(0xE6, 0xCF, 0xA8)),
        bg: Some(super::Rgb(0x2C, 0x30, 0x38)),
        attrs: 0,
    };
    pub const FENCE: Style = Style::fg(0x5C, 0x63, 0x70);
    pub const LINK: Style = Style::fg(0x8C, 0xA8, 0xC4);
    pub const URL: Style = Style::PLAIN.with(DIM);
    pub const TABLE: Style = Style::fg(0x5C, 0x63, 0x70);
    pub const EMPHASIS: Style = Style::PLAIN.with(ITALIC);
    pub const STRONG: Style = Style::PLAIN.with(BOLD);
    pub const STRUCK: Style = Style::PLAIN.with(STRIKE | DIM);
    pub const NOTICE: Style = Style::PLAIN.with(DIM | ITALIC);
}

/// Index, 0 to 5, of the colour-cube level nearest `v`.
/// The cube's levels are 0, 95, 135, 175, 215 and 255.
#[cfg_attr(verus_only, verus_spec(r => ensures r < 6))]
#[must_use]
pub const fn cube_index(v: u8) -> u8 {
    if v < 48 {
        0
    } else if v < 115 {
        1
    } else {
        (v - 35) / 40
    }
}

/// The value of colour-cube level `i`.
#[must_use]
pub const fn cube_level(i: u8) -> u8 {
    if i == 0 { 0 } else { 55 + 40 * i }
}

/// Squared distance between two colours.
const fn distance(a: Rgb, b: Rgb) -> u32 {
    let dr = a.0.abs_diff(b.0) as u32;
    let dg = a.1.abs_diff(b.1) as u32;
    let db = a.2.abs_diff(b.2) as u32;
    dr * dr + dg * dg + db * db
}

/// The nearest colour in the xterm 256-colour palette. Never one of the first
/// 16, whose look the user's terminal theme decides.
#[must_use]
pub const fn to_ansi256(c: Rgb) -> u8 {
    let (ri, gi, bi) = (cube_index(c.0), cube_index(c.1), cube_index(c.2));
    let cube = Rgb(cube_level(ri), cube_level(gi), cube_level(bi));
    let cube_code = 16 + 36 * ri + 6 * gi + bi;

    // The grey ramp, 232 to 255, runs 8, 18, ... 238.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the mean of three u8s is at most 255"
    )]
    let mean = ((c.0 as u16 + c.1 as u16 + c.2 as u16) / 3) as u8;
    let step = if mean < 8 {
        0
    } else if mean > 238 {
        23
    } else {
        (mean - 3) / 10
    };
    let level = 8 + 10 * step;
    let grey = Rgb(level, level, level);

    if distance(c, grey) < distance(c, cube) {
        232 + step
    } else {
        cube_code
    }
}

/// Writes `n` in decimal to the front of `buf`, returning how many bytes it took.
#[cfg_attr(verus_only, verus_spec(r => ensures 1 <= r && r <= 3))]
pub const fn decimal(n: u8, buf: &mut [u8; 3]) -> usize {
    if n >= 100 {
        buf[0] = b'0' + n / 100;
        buf[1] = b'0' + n / 10 % 10;
        buf[2] = b'0' + n % 10;
        3
    } else if n >= 10 {
        buf[0] = b'0' + n / 10;
        buf[1] = b'0' + n % 10;
        2
    } else {
        buf[0] = b'0' + n;
        1
    }
}

/// The longest SGR sequence `sgr` can produce.
pub const SGR_MAX: usize = 64;

/// The SGR escape sequence that switches a terminal to `style`, from any
/// previous style. Returns the number of bytes written to `buf`.
pub fn sgr(style: Style, depth: Depth, buf: &mut [u8; SGR_MAX]) -> usize {
    let mut w = Cursor { buf, len: 0 };
    w.put(b"\x1b[0");
    for (bit, code) in [
        (BOLD, b'1'),
        (DIM, b'2'),
        (ITALIC, b'3'),
        (UNDERLINE, b'4'),
        (STRIKE, b'9'),
    ] {
        if style.attrs & bit != 0 {
            w.put(&[b';', code]);
        }
    }
    for (colour, layer) in [(style.fg, b"38"), (style.bg, b"48")] {
        let Some(c) = colour else { continue };
        w.put(b";");
        w.put(layer);
        match depth {
            Depth::TrueColor => {
                w.put(b";2");
                for v in [c.0, c.1, c.2] {
                    w.put(b";");
                    w.num(v);
                }
            }
            Depth::Ansi256 | Depth::None => {
                w.put(b";5;");
                w.num(to_ansi256(c));
            }
        }
    }
    w.put(b"m");
    w.len
}

struct Cursor<'a> {
    buf: &'a mut [u8; SGR_MAX],
    len: usize,
}

impl Cursor<'_> {
    fn put(&mut self, bytes: &[u8]) {
        self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
    }

    fn num(&mut self, n: u8) {
        let mut digits = [0; 3];
        let len = decimal(n, &mut digits);
        self.put(&digits[..len]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn sgr_string(style: Style, depth: Depth) -> String {
        let mut buf = [0; SGR_MAX];
        let len = sgr(style, depth, &mut buf);
        String::from_utf8(buf[..len].to_vec()).expect("SGR is ASCII")
    }

    #[test]
    fn plain_resets() {
        assert_eq!(sgr_string(Style::PLAIN, Depth::TrueColor), "\x1b[0m");
    }

    #[test]
    fn truecolor_sequence() {
        let s = Style {
            fg: Some(Rgb(1, 22, 255)),
            bg: Some(Rgb(0, 0, 9)),
            attrs: BOLD | ITALIC,
        };
        assert_eq!(
            sgr_string(s, Depth::TrueColor),
            "\x1b[0;1;3;38;2;1;22;255;48;2;0;0;9m"
        );
    }

    #[test]
    fn every_attribute() {
        let s = Style::PLAIN.with(BOLD | DIM | ITALIC | UNDERLINE | STRIKE);
        assert_eq!(sgr_string(s, Depth::Ansi256), "\x1b[0;1;2;3;4;9m");
    }

    #[test]
    fn ansi256_sequence() {
        let s = Style {
            fg: Some(Rgb(255, 0, 0)),
            bg: None,
            attrs: 0,
        };
        assert_eq!(sgr_string(s, Depth::Ansi256), "\x1b[0;38;5;196m");
    }

    #[test]
    fn longest_sequence_fits() {
        let s = Style {
            fg: Some(Rgb(255, 255, 255)),
            bg: Some(Rgb(255, 255, 255)),
            attrs: 0xFF,
        };
        assert!(sgr_string(s, Depth::TrueColor).len() <= SGR_MAX);
    }

    #[test]
    fn known_palette_points() {
        assert_eq!(to_ansi256(Rgb(0, 0, 0)), 16);
        assert_eq!(to_ansi256(Rgb(255, 255, 255)), 231);
        assert_eq!(to_ansi256(Rgb(95, 135, 175)), 67);
        assert_eq!(to_ansi256(Rgb(128, 128, 128)), 244);
        assert_eq!(to_ansi256(Rgb(18, 18, 18)), 233);
        assert_eq!(to_ansi256(Rgb(238, 238, 238)), 255);
    }

    #[test]
    fn cube_boundaries() {
        let pairs = [
            (0, 0),
            (47, 0),
            (48, 1),
            (114, 1),
            (115, 2),
            (154, 2),
            (155, 3),
            (255, 5),
        ];
        for (v, i) in pairs {
            assert_eq!(cube_index(v), i, "cube_index({v})");
        }
        let levels: Vec<u8> = (0..6).map(cube_level).collect();
        assert_eq!(levels, [0, 95, 135, 175, 215, 255]);
    }

    #[test]
    fn layering() {
        let base = Style::fg(1, 2, 3).with(BOLD);
        let over = Style {
            fg: None,
            bg: Some(Rgb(4, 5, 6)),
            attrs: ITALIC,
        };
        let both = base.under(over);
        assert_eq!(
            both,
            Style {
                fg: Some(Rgb(1, 2, 3)),
                bg: Some(Rgb(4, 5, 6)),
                attrs: BOLD | ITALIC
            }
        );
        assert_eq!(base.under(Style::fg(7, 8, 9)).fg, Some(Rgb(7, 8, 9)));
    }

    proptest! {
        #[test]
        fn decimal_round_trips(n: u8) {
            let mut buf = [0; 3];
            let len = decimal(n, &mut buf);
            let text = std::str::from_utf8(&buf[..len]).expect("ASCII digits");
            prop_assert_eq!(text, n.to_string());
        }

        #[test]
        fn nearest_is_never_a_system_colour(r: u8, g: u8, b: u8) {
            prop_assert!(to_ansi256(Rgb(r, g, b)) >= 16);
        }

        #[test]
        fn nearest_is_no_worse_than_the_cube(r: u8, g: u8, b: u8) {
            let c = Rgb(r, g, b);
            let code = to_ansi256(c);
            let cube = Rgb(cube_level(cube_index(r)), cube_level(cube_index(g)), cube_level(cube_index(b)));
            let picked = if code >= 232 {
                let l = 8 + 10 * (code - 232);
                Rgb(l, l, l)
            } else {
                let i = code - 16;
                Rgb(cube_level(i / 36), cube_level(i / 6 % 6), cube_level(i % 6))
            };
            prop_assert!(distance(c, picked) <= distance(c, cube));
        }

        #[test]
        fn cube_index_is_nearest(v: u8) {
            let i = cube_index(v);
            let best = (0..6).map(|j| cube_level(j).abs_diff(v)).min().expect("six levels");
            prop_assert_eq!(cube_level(i).abs_diff(v), best);
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn cube_index_in_range() {
        let v: u8 = kani::any();
        assert!(cube_index(v) < 6);
    }

    #[kani::proof]
    fn ansi256_never_system_colour() {
        let c = Rgb(kani::any(), kani::any(), kani::any());
        assert!(to_ansi256(c) >= 16);
    }

    #[kani::proof]
    // Three decimal digits at most, plus the terminating iterator check.
    #[kani::unwind(4)]
    fn decimal_length_in_range() {
        let n: u8 = kani::any();
        let mut buf = [0; 3];
        let len = decimal(n, &mut buf);
        assert!((1..=3).contains(&len));
        assert!(buf[..len].iter().all(u8::is_ascii_digit));
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn sgr_fits() {
        let style = Style {
            fg: if kani::any() {
                Some(Rgb(kani::any(), kani::any(), kani::any()))
            } else {
                None
            },
            bg: if kani::any() {
                Some(Rgb(kani::any(), kani::any(), kani::any()))
            } else {
                None
            },
            attrs: kani::any(),
        };
        let mut buf = [0; SGR_MAX];
        let len = sgr(style, Depth::TrueColor, &mut buf);
        assert!(len <= SGR_MAX);
        assert_eq!(buf[len - 1], b'm');
    }
}
