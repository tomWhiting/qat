//! Keyboard bindings for the native reader. Input bytes come only from the
//! command terminal. Source bytes never pass through this decoder.

#![forbid(unsafe_code)]

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Action {
    Quit,
    ToggleNumbers,
    ToggleTable,
    TogglePretty,
    ToggleWrap,
    ToggleDecode,
    ToggleHeaderRow,
    ToggleHeaderColumn,
    /// Narrow the current collection. Distinct from moving to a match.
    Filter,
    SearchForward,
    SearchBackward,
    NextMatch,
    PreviousMatch,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Start,
    End,
    Line(u64),
    Cancel,
}

/// Configurable single-byte actions. Fixed navigation keys take precedence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bindings {
    pub toggle: u8,
    pub forward: u8,
    pub backward: u8,
    pub next: u8,
    pub previous: u8,
    pub table: u8,
    pub pretty: u8,
    pub wrap: u8,
    pub decode: u8,
    pub header_row: u8,
    pub header_column: u8,
    pub filter: u8,
}

impl Default for Bindings {
    fn default() -> Self {
        Self {
            toggle: b'n',
            forward: b'/',
            backward: b'?',
            next: b']',
            previous: b'[',
            table: b't',
            pretty: b'p',
            wrap: b'w',
            decode: b'u',
            header_row: b'H',
            header_column: b'C',
            filter: b'f',
        }
    }
}

impl Bindings {
    /// Whether the byte can be assigned to a configurable action.
    #[must_use]
    pub const fn can_bind(key: u8) -> bool {
        key.is_ascii_graphic() && !key.is_ascii_digit() && fixed(key).is_none()
    }

    const fn action(self, key: u8) -> Option<Action> {
        match key {
            k if k == self.toggle => Some(Action::ToggleNumbers),
            k if k == self.forward => Some(Action::SearchForward),
            k if k == self.backward => Some(Action::SearchBackward),
            k if k == self.next => Some(Action::NextMatch),
            k if k == self.previous => Some(Action::PreviousMatch),
            k if k == self.wrap => Some(Action::ToggleWrap),
            k if k == self.decode => Some(Action::ToggleDecode),
            k if k == self.pretty => Some(Action::TogglePretty),
            k if k == self.table => Some(Action::ToggleTable),
            k if k == self.header_row => Some(Action::ToggleHeaderRow),
            k if k == self.header_column => Some(Action::ToggleHeaderColumn),
            k if k == self.filter => Some(Action::Filter),
            // Existing configurations may already use either key. Arrows
            // remain available for moving between columns in that case.
            b'h' => Some(Action::Left),
            b'l' => Some(Action::Right),
            _ => None,
        }
    }
}

const fn fixed(key: u8) -> Option<Action> {
    match key {
        b'g' => Some(Action::Start),
        b'G' => Some(Action::End),
        b'j' | b'\n' | b'\r' => Some(Action::Down),
        b'k' => Some(Action::Up),
        b' ' | 6 => Some(Action::PageDown),
        b'b' | 2 => Some(Action::PageUp),
        b'q' | b'Q' => Some(Action::Quit),
        _ => None,
    }
}

#[derive(Clone, Default)]
pub struct Keys {
    digits: Option<u64>,
    escape: Escape,
    bindings: Bindings,
}

#[derive(Clone, Default)]
enum Escape {
    #[default]
    None,
    Prefix,
    Csi,
    Page(Action),
    Discard,
}

impl Keys {
    #[must_use]
    pub const fn new(bindings: Bindings) -> Self {
        Self {
            digits: None,
            escape: Escape::None,
            bindings,
        }
    }

    /// CSI and SS3 both introduce navigation keys after Escape.
    #[must_use]
    pub const fn introduces_sequence(key: u8) -> bool {
        matches!(key, b'[' | b'O')
    }

    /// The next byte may still complete or introduce an arrow key.
    #[must_use]
    pub const fn arrow_pending(&self) -> bool {
        matches!(self.escape, Escape::Prefix | Escape::Csi)
    }

    /// Decode one key byte. Always feed Escape here, even when it also
    /// dismisses a prompt. The next byte may introduce an arrow sequence.
    pub fn feed(&mut self, key: u8) -> Option<Action> {
        if key == 27 {
            self.digits = None;
            self.escape = Escape::Prefix;
            return Some(Action::Cancel);
        }
        match std::mem::take(&mut self.escape) {
            Escape::Prefix if Self::introduces_sequence(key) => {
                self.escape = Escape::Csi;
                return None;
            }
            Escape::Csi => {
                return match key {
                    b'A' => Some(Action::Up),
                    b'B' => Some(Action::Down),
                    b'C' => Some(Action::Right),
                    b'D' => Some(Action::Left),
                    b'H' => Some(Action::Start),
                    b'F' => Some(Action::End),
                    b'5' | b'6' => {
                        self.escape = Escape::Page(if key == b'5' {
                            Action::PageUp
                        } else {
                            Action::PageDown
                        });
                        None
                    }
                    _ => self.discard(key),
                };
            }
            Escape::Page(page) if key == b'~' => return Some(page),
            Escape::Page(_) | Escape::Discard => return self.discard(key),
            Escape::None | Escape::Prefix => {}
        }
        let digits = self.digits.take();
        match key {
            b'0'..=b'9' => {
                self.digits = Some(
                    digits
                        .unwrap_or(0)
                        .saturating_mul(10)
                        .saturating_add(u64::from(key - b'0')),
                );
                None
            }
            b'g' if digits.is_some() => digits.map(|n| Action::Line(n.max(1))),
            _ => fixed(key).or_else(|| self.bindings.action(key)),
        }
    }

    // Consume all CSI parameter and intermediate bytes, then its final byte.
    // A private sequence such as ESC [ ? 2 5 h must never launch a search.
    fn discard(&mut self, key: u8) -> Option<Action> {
        if (0x20..=0x3f).contains(&key) {
            self.escape = Escape::Discard;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Bindings, Keys};

    #[test]
    fn every_configurable_command_follows_its_binding() {
        let custom = Bindings {
            toggle: b'#',
            forward: b'S',
            backward: b'F',
            next: b'>',
            previous: b'<',
            table: b'T',
            pretty: b'P',
            wrap: b'W',
            decode: b'U',
            header_row: b'R',
            header_column: b'X',
            filter: b'I',
        };
        let mut ordinary = Keys::default();
        let mut rebound = Keys::new(custom);
        for (default, replacement, action) in [
            (b'n', b'#', Action::ToggleNumbers),
            (b'/', b'S', Action::SearchForward),
            (b'?', b'F', Action::SearchBackward),
            (b']', b'>', Action::NextMatch),
            (b'[', b'<', Action::PreviousMatch),
            (b't', b'T', Action::ToggleTable),
            (b'p', b'P', Action::TogglePretty),
            (b'w', b'W', Action::ToggleWrap),
            (b'u', b'U', Action::ToggleDecode),
            (b'H', b'R', Action::ToggleHeaderRow),
            (b'C', b'X', Action::ToggleHeaderColumn),
            (b'f', b'I', Action::Filter),
        ] {
            assert_eq!(ordinary.feed(default), Some(action));
            assert_eq!(rebound.feed(default), None);
            assert_eq!(ordinary.feed(replacement), None);
            assert_eq!(rebound.feed(replacement), Some(action));
        }
    }

    #[test]
    fn filter_defaults_to_f_and_follows_a_swap() {
        let mut ordinary = Keys::default();
        assert_eq!(ordinary.feed(b'f'), Some(Action::Filter));
        assert_eq!(ordinary.feed(b'4'), None);
        assert_eq!(ordinary.feed(b'f'), Some(Action::Filter));
        assert_eq!(ordinary.feed(b'g'), Some(Action::Start));
        let mut swapped = Keys::new(Bindings {
            forward: b'f',
            filter: b'/',
            ..Bindings::default()
        });
        assert_eq!(swapped.feed(b'f'), Some(Action::SearchForward));
        assert_eq!(swapped.feed(b'/'), Some(Action::Filter));
        assert!(Bindings::can_bind(b'f'));
    }

    #[test]
    fn column_shortcuts_yield_to_configured_actions() {
        let mut ordinary = Keys::default();
        let mut custom = Keys::new(Bindings {
            toggle: b'h',
            table: b'l',
            ..Bindings::default()
        });
        assert_eq!(ordinary.feed(b'h'), Some(Action::Left));
        assert_eq!(ordinary.feed(b'l'), Some(Action::Right));
        assert_eq!(custom.feed(b'h'), Some(Action::ToggleNumbers));
        assert_eq!(custom.feed(b'l'), Some(Action::ToggleTable));
        for (key, action) in [(b'D', Action::Left), (b'C', Action::Right)] {
            assert_eq!(custom.feed(27), Some(Action::Cancel));
            assert_eq!(custom.feed(b'['), None);
            assert_eq!(custom.feed(key), Some(action));
        }
    }

    #[test]
    fn navigation_and_digits_cannot_be_rebound() {
        for key in 0..=u8::MAX {
            let allowed = (b'!'..=b'~').contains(&key) && !b"0123456789gGjkqbQ".contains(&key);
            assert_eq!(Bindings::can_bind(key), allowed, "key {key}");
        }
    }

    #[test]
    fn escape_and_sequence_prefixes_cannot_trigger_match_navigation() {
        let mut keys = Keys::default();
        for (prefix, last, action) in [
            (&b"["[..], b'A', Action::Up),
            (&b"O"[..], b'B', Action::Down),
            (&b"["[..], b'C', Action::Right),
            (&b"O"[..], b'D', Action::Left),
            (&b"[5"[..], b'~', Action::PageUp),
            (&b"[6"[..], b'~', Action::PageDown),
            (&b"["[..], b'H', Action::Start),
            (&b"O"[..], b'F', Action::End),
        ] {
            assert_eq!(keys.feed(27), Some(Action::Cancel));
            for &byte in prefix {
                assert_eq!(keys.feed(byte), None);
            }
            assert_eq!(keys.feed(last), Some(action));
            assert_eq!(keys.feed(b'['), Some(Action::PreviousMatch));
        }
        assert_eq!(keys.feed(27), Some(Action::Cancel));
        assert_eq!(keys.feed(27), Some(Action::Cancel));
        assert_eq!(keys.feed(b'['), None);
        assert_eq!(keys.feed(b'B'), Some(Action::Down));
    }

    #[test]
    fn unknown_csi_parameters_never_become_shortcuts_or_counts() {
        let mut keys = Keys::default();
        assert_eq!(keys.feed(27), Some(Action::Cancel));
        for &byte in b"[?25h" {
            assert_eq!(keys.feed(byte), None);
        }
        assert_eq!(keys.feed(b'g'), Some(Action::Start));
        assert_eq!(keys.feed(27), Some(Action::Cancel));
        for &byte in b"[1;5q" {
            assert_eq!(keys.feed(byte), None);
        }
        assert_eq!(keys.feed(b'q'), Some(Action::Quit));
    }

    #[test]
    fn counts_are_cancelled_and_arrows_are_atomic() {
        let mut keys = Keys::default();
        assert_eq!(keys.feed(b'4'), None);
        assert_eq!(keys.feed(b'2'), None);
        assert_eq!(keys.feed(b'g'), Some(Action::Line(42)));
        assert_eq!(keys.feed(b'3'), None);
        assert_eq!(keys.feed(27), Some(Action::Cancel));
        assert_eq!(keys.feed(b'g'), Some(Action::Start));
        assert_eq!(keys.feed(27), Some(Action::Cancel));
        assert_eq!(keys.feed(b'['), None);
        assert_eq!(keys.feed(b'B'), Some(Action::Down));
        assert_eq!(keys.feed(b'n'), Some(Action::ToggleNumbers));
        assert_eq!(keys.feed(b'q'), Some(Action::Quit));
    }
}
