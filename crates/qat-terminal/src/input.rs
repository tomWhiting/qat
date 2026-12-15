//! Optional decoder from terminal input bytes to keys, mouse and paste.
//!
//! Feed it the bytes of `Event::Key`, one at a time or as a slice. It owns
//! no bindings: what a key means stays with the caller.
//!
//! Memory is fixed. The decoder holds at most one partial sequence as parsed
//! state, never as a byte buffer, and each call returns at most
//! [`Inputs::CAPACITY`] inputs without touching the heap.
//!
//! Three kinds of input stay distinct:
//! - typed input: [`Input::Byte`] for ordinary bytes and [`Input::Key`] for
//!   named keys sent as escape sequences;
//! - pasted input: bracketed paste arrives as [`Input::PasteStart`], one
//!   [`Input::Pasted`] per byte, then [`Input::PasteEnd`]. Pasted bytes are
//!   never decoded as keys or mouse reports;
//! - mouse input: SGR (mode 1006) reports become [`Input::Mouse`].
//!
//! Recognised sequences: CSI and SS3 arrows, Home and End; CSI `~` keys
//! (Home, End, Insert, Delete, Page Up and Down, F1 to F12); F1 to F4 by
//! SS3; Shift-Tab (`CSI Z`); xterm modifier parameters; SGR mouse; bracketed
//! paste. Every other complete or malformed sequence becomes a single
//! [`Input::Unrecognised`], so its parameter bytes never reach the caller as
//! typed bytes.
//!
//! Escape is ambiguous on its own. After Escape the decoder waits, and
//! [`Decoder::pending`] reports that it is waiting. The caller chooses how
//! long to wait and then calls [`Decoder::expire`], which resolves whatever
//! is held. A following byte that cannot continue a sequence resolves it
//! too: Escape then `q` yields [`Key::Escape`] then `Byte(b'q')`, never an
//! Alt chord. [`Decoder::reset`] discards all state, including an open paste.
//!
//! Limits: bytes are not assembled into UTF-8 characters; 8-bit C1 controls
//! are ordinary bytes; colon sub-parameters, the kitty keyboard protocol,
//! X10 and urxvt mouse encodings, and parameters beyond [`MAX_PARAMS`] are
//! unrecognised. Numeric parameters saturate at `u16::MAX`. Mouse columns and
//! rows are reported as sent, counting from 1.

#![forbid(unsafe_code)]

/// Parameters kept per control sequence. More make it unrecognised.
pub const MAX_PARAMS: usize = 4;

const ESC: u8 = 0x1b;
const PASTE_END: &[u8; 6] = b"\x1b[201~";

/// Named keys sent as escape sequences, or Escape itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Escape,
    Up,
    Down,
    Right,
    Left,
    Home,
    End,
    Insert,
    Delete,
    PageUp,
    PageDown,
    /// Shift-Tab, sent as `CSI Z`.
    BackTab,
    /// Function key 1 to 12.
    F(u8),
}

/// Modifier keys held with a key or mouse report.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Mods(u8);

impl Mods {
    pub const NONE: Self = Self(0);
    pub const SHIFT: Self = Self(1);
    pub const ALT: Self = Self(2);
    pub const CTRL: Self = Self(4);
    pub const META: Self = Self(8);

    /// Whether every modifier in `other` is held.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The xterm parameter is one more than a shift, alt, ctrl, meta mask.
    const fn from_parameter(value: u16) -> Self {
        Self(value.saturating_sub(1).to_le_bytes()[0] & 0xf)
    }
}

/// Mouse button named by an SGR report.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Button {
    Left,
    Middle,
    Right,
    /// Motion with no button held.
    None,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
    /// Buttons 8 to 11.
    Extra(u8),
}

/// What the mouse did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseKind {
    /// A button went down, or the wheel moved.
    Press,
    Release,
    /// The pointer moved. `button` is held, or [`Button::None`].
    Motion,
}

/// One SGR mouse report. Column and row count from 1, as sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mouse {
    pub kind: MouseKind,
    pub button: Button,
    pub mods: Mods,
    pub col: u16,
    pub row: u16,
}

/// One decoded input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    /// A typed byte outside any sequence, including controls such as
    /// Enter (13), Tab (9) and Backspace (127). Never Escape.
    Byte(u8),
    Key(Key, Mods),
    Mouse(Mouse),
    /// Bracketed paste began. Bytes up to [`Input::PasteEnd`] are pasted.
    PasteStart,
    /// One pasted byte, delivered as sent.
    Pasted(u8),
    PasteEnd,
    /// A complete or malformed sequence that names nothing known here. Its
    /// bytes are consumed so none of them acts as a typed key.
    Unrecognised,
}

/// Inputs produced by one call. Iterate to read them in order.
#[derive(Clone, Debug)]
pub struct Inputs {
    items: [Input; Self::CAPACITY],
    next: u8,
    len: u8,
}

impl Inputs {
    /// Most inputs one call can produce: a held paste terminator released
    /// as five pasted bytes, then the byte that broke it.
    pub const CAPACITY: usize = 6;

    const fn new() -> Self {
        Self {
            items: [Input::Unrecognised; Self::CAPACITY],
            next: 0,
            len: 0,
        }
    }

    fn push(&mut self, input: Input) {
        // The state machine bounds each call at CAPACITY; see the tests.
        self.items[usize::from(self.len)] = input;
        self.len += 1;
    }
}

impl Iterator for Inputs {
    type Item = Input;

    fn next(&mut self) -> Option<Input> {
        (self.next < self.len).then(|| {
            self.next += 1;
            self.items[usize::from(self.next - 1)]
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = usize::from(self.len - self.next);
        (left, Some(left))
    }
}

impl ExactSizeIterator for Inputs {}

/// A control sequence parsed so far.
#[derive(Clone, Copy, Debug)]
struct Csi {
    /// `<`, `=`, `>` or `?` before any parameter, else 0.
    private: u8,
    params: [u16; MAX_PARAMS],
    /// Parameters started. Zero until a digit or separator arrives.
    count: u8,
    /// Too many parameters, a misplaced marker, a sub-parameter or an
    /// intermediate byte. The sequence is consumed and unrecognised.
    odd: bool,
}

impl Csi {
    const fn new() -> Self {
        Self {
            private: 0,
            params: [0; MAX_PARAMS],
            count: 0,
            odd: false,
        }
    }

    const fn started(&self) -> bool {
        self.private != 0 || self.count != 0 || self.odd
    }

    const fn param(&self, index: usize) -> u16 {
        self.params[index]
    }

    fn take(&mut self, byte: u8) {
        match byte {
            b'0'..=b'9' => {
                if self.count == 0 {
                    self.count = 1;
                }
                if let Some(value) = self.params.get_mut(usize::from(self.count) - 1) {
                    *value = value
                        .saturating_mul(10)
                        .saturating_add(u16::from(byte - b'0'));
                }
            }
            b';' => {
                self.count = self.count.max(1);
                if usize::from(self.count) < MAX_PARAMS {
                    self.count += 1;
                } else {
                    self.odd = true;
                }
            }
            b'<'..=b'?' if !self.started() => self.private = byte,
            // Sub-parameters, late markers and intermediates.
            _ => self.odd = true,
        }
    }

    /// Modifiers in parameter 2, when the first is absent or 1.
    const fn keyed(&self, key: Key) -> Input {
        match self.count {
            0 | 1 if self.param(0) <= 1 => Input::Key(key, Mods::NONE),
            2 if self.param(0) <= 1 => Input::Key(key, Mods::from_parameter(self.param(1))),
            _ => Input::Unrecognised,
        }
    }

    fn finish(&self, last: u8) -> Input {
        if self.odd {
            return Input::Unrecognised;
        }
        match (self.private, last) {
            (0, b'A') => self.keyed(Key::Up),
            (0, b'B') => self.keyed(Key::Down),
            (0, b'C') => self.keyed(Key::Right),
            (0, b'D') => self.keyed(Key::Left),
            (0, b'H') => self.keyed(Key::Home),
            (0, b'F') => self.keyed(Key::End),
            (0, b'P') => self.keyed(Key::F(1)),
            (0, b'Q') => self.keyed(Key::F(2)),
            (0, b'R') => self.keyed(Key::F(3)),
            (0, b'S') => self.keyed(Key::F(4)),
            (0, b'Z') if self.count == 0 => Input::Key(Key::BackTab, Mods::NONE),
            (0, b'~') => self.tilde(),
            (b'<', b'M' | b'm') => self.mouse(last == b'm'),
            _ => Input::Unrecognised,
        }
    }

    fn tilde(&self) -> Input {
        let mods = match self.count {
            1 => Mods::NONE,
            2 => Mods::from_parameter(self.param(1)),
            _ => return Input::Unrecognised,
        };
        let key = match self.param(0) {
            1 | 7 => Key::Home,
            2 => Key::Insert,
            3 => Key::Delete,
            4 | 8 => Key::End,
            5 => Key::PageUp,
            6 => Key::PageDown,
            // F5 is 15, then F6 to F10 skip 16, F11 and F12 skip 22.
            11..=15 => Key::F(fkey(self.param(0) - 10)),
            17..=21 => Key::F(fkey(self.param(0) - 11)),
            23 | 24 => Key::F(fkey(self.param(0) - 12)),
            200 if self.count == 1 => return Input::PasteStart,
            _ => return Input::Unrecognised,
        };
        Input::Key(key, mods)
    }

    fn mouse(&self, released: bool) -> Input {
        if self.count != 3 {
            return Input::Unrecognised;
        }
        let code = self.param(0);
        if code > 0xff {
            return Input::Unrecognised;
        }
        let low = code & 0b11;
        let button = match (code & 0b1100_0000, low) {
            (0, 0) => Button::Left,
            (0, 1) => Button::Middle,
            (0, 2) => Button::Right,
            (0, _) => Button::None,
            (64, 0) => Button::WheelUp,
            (64, 1) => Button::WheelDown,
            (64, 2) => Button::WheelLeft,
            (64, _) => Button::WheelRight,
            (128, _) => Button::Extra(fkey(8 + low)),
            _ => return Input::Unrecognised,
        };
        let kind = if released {
            MouseKind::Release
        } else if code & 32 != 0 {
            MouseKind::Motion
        } else {
            MouseKind::Press
        };
        let mut mods = Mods::NONE;
        for (bit, held) in [(4, Mods::SHIFT), (8, Mods::ALT), (16, Mods::CTRL)] {
            if code & bit != 0 {
                mods = mods.union(held);
            }
        }
        Input::Mouse(Mouse {
            kind,
            button,
            mods,
            col: self.param(1),
            row: self.param(2),
        })
    }
}

/// Key numbers here are at most 12, so they always fit.
fn fkey(n: u16) -> u8 {
    u8::try_from(n).unwrap_or(u8::MAX)
}

#[derive(Clone, Copy, Debug)]
enum State {
    Ground,
    Escape,
    Ss3,
    Csi(Csi),
    /// Inside bracketed paste, having matched this much of its terminator.
    Paste(u8),
}

/// Byte-at-a-time terminal input decoder with fixed memory.
///
/// ```
/// use qat_terminal::input::{Decoder, Input, Key, Mods};
/// let mut decoder = Decoder::new();
/// let got: Vec<Input> = b"\x1b[Aq".iter().flat_map(|&b| decoder.feed(b)).collect();
/// assert_eq!(got, [Input::Key(Key::Up, Mods::NONE), Input::Byte(b'q')]);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Decoder {
    state: State,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: State::Ground,
        }
    }

    /// Whether bytes are held awaiting more: Escape, a partial sequence or
    /// a partial paste terminator. Wait for more input as long as the
    /// caller chooses, then call [`Decoder::expire`].
    #[must_use]
    pub const fn pending(&self) -> bool {
        !matches!(self.state, State::Ground | State::Paste(0))
    }

    /// Whether a bracketed paste is open.
    #[must_use]
    pub const fn in_paste(&self) -> bool {
        matches!(self.state, State::Paste(_))
    }

    /// Decode one byte.
    pub fn feed(&mut self, byte: u8) -> Inputs {
        let mut out = Inputs::new();
        self.step(byte, &mut out);
        out
    }

    /// Decode a run of bytes, handing each input to `each` in order.
    pub fn feed_all(&mut self, bytes: &[u8], mut each: impl FnMut(Input)) {
        for &byte in bytes {
            self.feed(byte).for_each(&mut each);
        }
    }

    /// Resolve whatever is held because the caller stopped waiting. A lone
    /// Escape becomes [`Key::Escape`]; Escape with `[` or `O` becomes Escape
    /// and that byte; a longer partial sequence is unrecognised. A partial
    /// paste terminator is released as pasted bytes and the paste stays open.
    pub fn expire(&mut self) -> Inputs {
        let mut out = Inputs::new();
        match self.state {
            State::Ground => {}
            State::Escape => out.push(Input::Key(Key::Escape, Mods::NONE)),
            State::Ss3 => {
                out.push(Input::Key(Key::Escape, Mods::NONE));
                out.push(Input::Byte(b'O'));
            }
            State::Csi(csi) if !csi.started() => {
                out.push(Input::Key(Key::Escape, Mods::NONE));
                out.push(Input::Byte(b'['));
            }
            State::Csi(_) => out.push(Input::Unrecognised),
            State::Paste(held) => {
                release(held, &mut out);
                self.state = State::Paste(0);
                return out;
            }
        }
        self.state = State::Ground;
        out
    }

    /// Forget everything held, including an open paste. For recovery when
    /// the caller knows the stream was interrupted, such as after resume.
    pub const fn reset(&mut self) {
        self.state = State::Ground;
    }

    fn step(&mut self, byte: u8, out: &mut Inputs) {
        match self.state {
            State::Ground => self.ground(byte, out),
            State::Escape => match byte {
                b'[' => self.state = State::Csi(Csi::new()),
                b'O' => self.state = State::Ss3,
                _ => {
                    out.push(Input::Key(Key::Escape, Mods::NONE));
                    self.ground(byte, out);
                }
            },
            State::Ss3 => {
                let key = match byte {
                    b'A' => Some(Key::Up),
                    b'B' => Some(Key::Down),
                    b'C' => Some(Key::Right),
                    b'D' => Some(Key::Left),
                    b'H' => Some(Key::Home),
                    b'F' => Some(Key::End),
                    b'P'..=b'S' => Some(Key::F(byte - b'O')),
                    _ => None,
                };
                if let Some(key) = key {
                    self.state = State::Ground;
                    out.push(Input::Key(key, Mods::NONE));
                } else if (0x40..=0x7e).contains(&byte) {
                    self.state = State::Ground;
                    out.push(Input::Unrecognised);
                } else {
                    out.push(Input::Unrecognised);
                    self.ground(byte, out);
                }
            }
            State::Csi(mut csi) => match byte {
                0x20..=0x3f => {
                    csi.take(byte);
                    self.state = State::Csi(csi);
                }
                0x40..=0x7e => {
                    let input = csi.finish(byte);
                    self.state = if input == Input::PasteStart {
                        State::Paste(0)
                    } else {
                        State::Ground
                    };
                    out.push(input);
                }
                // A control or high byte cannot continue the sequence.
                _ => {
                    out.push(Input::Unrecognised);
                    self.ground(byte, out);
                }
            },
            State::Paste(held) => {
                if byte == PASTE_END[usize::from(held)] {
                    if usize::from(held) + 1 == PASTE_END.len() {
                        self.state = State::Ground;
                        out.push(Input::PasteEnd);
                    } else {
                        self.state = State::Paste(held + 1);
                    }
                    return;
                }
                release(held, out);
                // Only the terminator's first byte is Escape.
                if byte == ESC {
                    self.state = State::Paste(1);
                } else {
                    self.state = State::Paste(0);
                    out.push(Input::Pasted(byte));
                }
            }
        }
    }

    fn ground(&mut self, byte: u8, out: &mut Inputs) {
        if byte == ESC {
            self.state = State::Escape;
        } else {
            self.state = State::Ground;
            out.push(Input::Byte(byte));
        }
    }
}

fn release(held: u8, out: &mut Inputs) {
    for &byte in &PASTE_END[..usize::from(held)] {
        out.push(Input::Pasted(byte));
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests collect decoded inputs to compare them whole"
)]
mod tests {
    use super::{Button, Decoder, Input, Inputs, Key, Mods, Mouse, MouseKind};

    const NO: Mods = Mods::NONE;

    fn decode(decoder: &mut Decoder, bytes: &[u8]) -> Vec<Input> {
        let mut got = Vec::new();
        decoder.feed_all(bytes, |input| got.push(input));
        got
    }

    fn fresh(bytes: &[u8]) -> Vec<Input> {
        decode(&mut Decoder::new(), bytes)
    }

    fn key(key: Key) -> Input {
        Input::Key(key, NO)
    }

    #[test]
    fn plain_bytes_and_controls_are_typed_bytes() {
        let mut bytes: Vec<u8> = (0..=u8::MAX).filter(|&b| b != 0x1b).collect();
        bytes.extend_from_slice("é".as_bytes());
        let got = fresh(&bytes);
        let want: Vec<Input> = bytes.iter().map(|&b| Input::Byte(b)).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn navigation_matches_the_pager_decoder() {
        // Every sequence qat-session reads, by CSI and by SS3.
        for (seq, want) in [
            (&b"\x1b[A"[..], Key::Up),
            (b"\x1b[B", Key::Down),
            (b"\x1b[C", Key::Right),
            (b"\x1b[D", Key::Left),
            (b"\x1b[H", Key::Home),
            (b"\x1b[F", Key::End),
            (b"\x1bOA", Key::Up),
            (b"\x1bOB", Key::Down),
            (b"\x1bOC", Key::Right),
            (b"\x1bOD", Key::Left),
            (b"\x1bOH", Key::Home),
            (b"\x1bOF", Key::End),
            (b"\x1b[5~", Key::PageUp),
            (b"\x1b[6~", Key::PageDown),
        ] {
            let mut decoder = Decoder::new();
            assert_eq!(decode(&mut decoder, seq), [key(want)], "{seq:?}");
            assert!(!decoder.pending());
            // The decoder is back at rest: the next byte is plain.
            assert_eq!(decode(&mut decoder, b"["), [Input::Byte(b'[')]);
        }
    }

    #[test]
    fn other_keys_and_modifiers() {
        for (seq, want) in [
            (&b"\x1b[1~"[..], key(Key::Home)),
            (b"\x1b[7~", key(Key::Home)),
            (b"\x1b[4~", key(Key::End)),
            (b"\x1b[8~", key(Key::End)),
            (b"\x1b[2~", key(Key::Insert)),
            (b"\x1b[3~", key(Key::Delete)),
            (b"\x1b[Z", key(Key::BackTab)),
            (b"\x1bOP", key(Key::F(1))),
            (b"\x1bOS", key(Key::F(4))),
            (b"\x1b[15~", key(Key::F(5))),
            (b"\x1b[17~", key(Key::F(6))),
            (b"\x1b[21~", key(Key::F(10))),
            (b"\x1b[23~", key(Key::F(11))),
            (b"\x1b[24~", key(Key::F(12))),
            (b"\x1b[1;5A", Input::Key(Key::Up, Mods::CTRL)),
            (b"\x1b[1;2P", Input::Key(Key::F(1), Mods::SHIFT)),
            (
                b"\x1b[5;7~",
                Input::Key(Key::PageUp, Mods::CTRL.union(Mods::ALT)),
            ),
            (b"\x1b[3;1~", key(Key::Delete)),
        ] {
            assert_eq!(fresh(seq), [want], "{seq:?}");
        }
        assert!(Mods::CTRL.union(Mods::SHIFT).contains(Mods::CTRL));
        assert!(!Mods::CTRL.contains(Mods::SHIFT));
        assert!(Mods::NONE.is_empty());
    }

    #[test]
    fn unknown_sequences_are_consumed_whole() {
        // As in qat-session: parameters of a private sequence never become
        // shortcuts or counts, and the decoder is at rest afterwards.
        for seq in [
            &b"\x1b[?25h"[..],
            b"\x1b[1;5q",
            b"\x1b[5x",
            b"\x1b[16~",
            b"\x1b[99~",
            b"\x1b[2A",
            b"\x1b[1;2;3A",
            b"\x1b[1;2;3;4;5~",
            b"\x1b[1:5A",
            b"\x1b[1 q",
            b"\x1b[1<A",
            b"\x1b[201~",
            b"\x1b[200;1~",
            b"\x1b[>c",
            b"\x1bOx",
        ] {
            let mut decoder = Decoder::new();
            assert_eq!(decode(&mut decoder, seq), [Input::Unrecognised], "{seq:?}");
            assert!(!decoder.pending(), "{seq:?}");
            assert_eq!(decode(&mut decoder, b"g"), [Input::Byte(b'g')]);
        }
    }

    #[test]
    fn interrupted_sequences_report_and_keep_the_breaking_byte() {
        for (seq, want) in [
            (
                &b"\x1b[1\r"[..],
                &[Input::Unrecognised, Input::Byte(b'\r')][..],
            ),
            (b"\x1b[\x7f", &[Input::Unrecognised, Input::Byte(0x7f)]),
            (b"\x1b[5\xc3", &[Input::Unrecognised, Input::Byte(0xc3)]),
            (b"\x1bO1", &[Input::Unrecognised, Input::Byte(b'1')]),
            (b"\x1bO\r", &[Input::Unrecognised, Input::Byte(b'\r')]),
            // Escape restarts: the abandoned sequence and the new one.
            (b"\x1b[1\x1b[B", &[Input::Unrecognised, key(Key::Down)]),
            (b"\x1bO\x1bOA", &[Input::Unrecognised, key(Key::Up)]),
        ] {
            assert_eq!(fresh(seq), want, "{seq:?}");
        }
    }

    #[test]
    fn escape_waits_for_the_next_byte_or_expiry() {
        let mut decoder = Decoder::new();
        assert!(decoder.feed(0x1b).next().is_none());
        assert!(decoder.pending());
        assert_eq!(decoder.expire().collect::<Vec<_>>(), [key(Key::Escape)]);
        assert!(!decoder.pending());
        assert_eq!(decoder.expire().count(), 0);

        // A byte that cannot continue resolves Escape without the caller.
        assert_eq!(
            fresh(b"\x1bq"),
            [key(Key::Escape), Input::Byte(b'q')],
            "no Alt chord"
        );
        assert_eq!(
            fresh(b"\x1b\x1b\x1b[A"),
            [key(Key::Escape), key(Key::Escape), key(Key::Up)]
        );
        assert_eq!(fresh(b"\x1b\r"), [key(Key::Escape), Input::Byte(b'\r')]);
    }

    #[test]
    fn expiry_resolves_each_partial_state() {
        for (seq, want) in [
            (&b"\x1b["[..], &[key(Key::Escape), Input::Byte(b'[')][..]),
            (b"\x1bO", &[key(Key::Escape), Input::Byte(b'O')]),
            (b"\x1b[1;", &[Input::Unrecognised]),
            (b"\x1b[<0;3", &[Input::Unrecognised]),
            (b"\x1b[?", &[Input::Unrecognised]),
        ] {
            let mut decoder = Decoder::new();
            assert!(decode(&mut decoder, seq).is_empty(), "{seq:?}");
            assert!(decoder.pending(), "{seq:?}");
            assert_eq!(decoder.expire().collect::<Vec<_>>(), want, "{seq:?}");
            assert!(!decoder.pending());
            // The completing bytes, arriving late, are now plain typing.
            assert_eq!(decode(&mut decoder, b"A"), [Input::Byte(b'A')]);
        }
    }

    #[test]
    fn sgr_mouse_reports() {
        use Button as B;
        use MouseKind as K;
        let at = |kind, button, mods, col, row| {
            Input::Mouse(Mouse {
                kind,
                button,
                mods,
                col,
                row,
            })
        };
        for (seq, want) in [
            (&b"\x1b[<0;12;4M"[..], at(K::Press, B::Left, NO, 12, 4)),
            (b"\x1b[<0;12;4m", at(K::Release, B::Left, NO, 12, 4)),
            (b"\x1b[<1;1;1M", at(K::Press, B::Middle, NO, 1, 1)),
            (b"\x1b[<2;1;1M", at(K::Press, B::Right, NO, 1, 1)),
            (b"\x1b[<64;5;6M", at(K::Press, B::WheelUp, NO, 5, 6)),
            (b"\x1b[<65;5;6M", at(K::Press, B::WheelDown, NO, 5, 6)),
            (b"\x1b[<66;5;6M", at(K::Press, B::WheelLeft, NO, 5, 6)),
            (b"\x1b[<67;5;6M", at(K::Press, B::WheelRight, NO, 5, 6)),
            (b"\x1b[<32;7;8M", at(K::Motion, B::Left, NO, 7, 8)),
            (b"\x1b[<35;7;8M", at(K::Motion, B::None, NO, 7, 8)),
            (b"\x1b[<129;2;2M", at(K::Press, B::Extra(9), NO, 2, 2)),
            (b"\x1b[<4;3;3M", at(K::Press, B::Left, Mods::SHIFT, 3, 3)),
            (b"\x1b[<8;3;3M", at(K::Press, B::Left, Mods::ALT, 3, 3)),
            (b"\x1b[<16;3;3M", at(K::Press, B::Left, Mods::CTRL, 3, 3)),
            (
                b"\x1b[<84;3;3M",
                at(K::Press, B::WheelUp, Mods::SHIFT.union(Mods::CTRL), 3, 3),
            ),
            (
                b"\x1b[<0;300;99999M",
                at(K::Press, B::Left, NO, 300, u16::MAX),
            ),
        ] {
            assert_eq!(fresh(seq), [want], "{seq:?}");
        }
    }

    #[test]
    fn reader_mouse_semantics_are_kept() {
        // kks-reader's own parser clicked on a left press with any held
        // modifier, scrolled on wheel up or down, and ignored the rest.
        fn reader(input: Input) -> Option<&'static str> {
            match input {
                Input::Mouse(Mouse {
                    kind: MouseKind::Press,
                    button,
                    ..
                }) => match button {
                    Button::Left => Some("click"),
                    Button::WheelUp => Some("up"),
                    Button::WheelDown => Some("down"),
                    _ => None,
                },
                _ => None,
            }
        }
        for code in 0..=255_u16 {
            let seq = format!("\x1b[<{code};4;9M");
            let got = fresh(seq.as_bytes());
            assert_eq!(got.len(), 1, "{seq:?}");
            let old = match code & !0b1_1100 {
                0 => Some("click"),
                64 => Some("up"),
                65 => Some("down"),
                _ => None,
            };
            assert_eq!(reader(got[0]), old, "code {code}");
        }
    }

    #[test]
    fn malformed_mouse_reports_are_unrecognised() {
        for seq in [
            &b"\x1b[<0;1M"[..],
            b"\x1b[<0;1;2;3M",
            b"\x1b[<256;1;1M",
            b"\x1b[<192;1;1M",
            b"\x1b[<0;1;1X",
            b"\x1b[0;1;1M",
            b"\x1b[<0;1<;1M",
        ] {
            let mut decoder = Decoder::new();
            assert_eq!(decode(&mut decoder, seq), [Input::Unrecognised], "{seq:?}");
            assert!(!decoder.pending());
        }
    }

    #[test]
    fn paste_is_distinct_from_typing() {
        let mut decoder = Decoder::new();
        let got = decode(&mut decoder, b"a\x1b[200~q\x1b[A\x1b[<0;1;1M\r\x1b[201~q");
        let mut want = vec![Input::Byte(b'a'), Input::PasteStart];
        want.extend(b"q\x1b[A\x1b[<0;1;1M\r".iter().map(|&b| Input::Pasted(b)));
        want.extend([Input::PasteEnd, Input::Byte(b'q')]);
        assert_eq!(got, want);
        assert!(!decoder.in_paste());
    }

    #[test]
    fn partial_paste_terminators_are_released_as_content() {
        let pasted = |bytes: &[u8]| bytes.iter().map(|&b| Input::Pasted(b)).collect::<Vec<_>>();
        for body in [
            &b"\x1b"[..],
            b"\x1b[",
            b"\x1b[2",
            b"\x1b[20",
            b"\x1b[201",
            b"\x1b[200~",
            b"\x1b\x1b[201",
            b"\x1b[201x",
        ] {
            let mut decoder = Decoder::new();
            let mut input = Vec::from(&b"\x1b[200~"[..]);
            input.extend_from_slice(body);
            input.extend_from_slice(b"\x1b[201~");
            let mut want = vec![Input::PasteStart];
            want.extend(pasted(body));
            want.push(Input::PasteEnd);
            assert_eq!(decode(&mut decoder, &input), want, "{body:?}");
        }

        // Expiry releases a held prefix and leaves the paste open.
        let mut decoder = Decoder::new();
        assert_eq!(
            decode(&mut decoder, b"\x1b[200~\x1b[20"),
            [Input::PasteStart]
        );
        assert!(decoder.pending() && decoder.in_paste());
        assert_eq!(decoder.expire().collect::<Vec<_>>(), pasted(b"\x1b[20"));
        assert!(!decoder.pending() && decoder.in_paste());
        assert_eq!(decode(&mut decoder, b"1~"), pasted(b"1~"));
        assert_eq!(decode(&mut decoder, b"\x1b[201~"), [Input::PasteEnd]);
    }

    #[test]
    fn the_largest_release_fits_one_call() {
        let mut decoder = Decoder::new();
        drop(decode(&mut decoder, b"\x1b[200~\x1b[201"));
        let out = decoder.feed(b'x');
        assert_eq!(out.len(), Inputs::CAPACITY);
        let mut want = b"\x1b[201"
            .iter()
            .map(|&b| Input::Pasted(b))
            .collect::<Vec<_>>();
        want.push(Input::Pasted(b'x'));
        assert_eq!(out.collect::<Vec<_>>(), want);
    }

    #[test]
    fn every_two_byte_tail_stays_within_capacity() {
        // Exhaust short inputs from every reachable prefix state.
        let prefixes: [&[u8]; 8] = [
            b"",
            b"\x1b",
            b"\x1b[",
            b"\x1bO",
            b"\x1b[<1;2",
            b"\x1b[200~",
            b"\x1b[200~\x1b[20",
            b"\x1b[200~\x1b[201",
        ];
        for prefix in prefixes {
            for a in 0..=u8::MAX {
                for b in [0x1b, b'[', b'~', b'1', b'A', b'M', b'x', 0x03, 0xff, a] {
                    let mut decoder = Decoder::new();
                    drop(decode(&mut decoder, prefix));
                    for byte in [a, b] {
                        let out = decoder.feed(byte);
                        assert!(out.len() <= Inputs::CAPACITY);
                    }
                    assert!(decoder.expire().len() <= Inputs::CAPACITY);
                }
            }
        }
    }

    #[test]
    fn reset_is_caller_controlled_recovery() {
        let mut decoder = Decoder::new();
        drop(decode(&mut decoder, b"\x1b[200~abc\x1b[2"));
        assert!(decoder.in_paste() && decoder.pending());
        decoder.reset();
        assert!(!decoder.in_paste() && !decoder.pending());
        assert_eq!(decode(&mut decoder, b"q"), [Input::Byte(b'q')]);
        drop(decode(&mut decoder, b"\x1b[1;"));
        decoder.reset();
        assert_eq!(
            decode(&mut decoder, b"5A"),
            [Input::Byte(b'5'), Input::Byte(b'A')]
        );
    }

    #[test]
    fn decoding_is_independent_of_how_bytes_are_split() {
        let stream: &[u8] = b"x\x1b[1;5C\x1bOP\x1b[<64;2;3M\x1b[200~p\x1b[201~\x1b[?1hz";
        let whole = fresh(stream);
        let mut decoder = Decoder::new();
        let single: Vec<Input> = stream.iter().flat_map(|&b| decoder.feed(b)).collect();
        assert_eq!(whole, single);
        assert_eq!(whole.len(), 9);
    }
}
