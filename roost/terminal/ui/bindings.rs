//! Per-terminal composer shortcuts. Only the shared decoder opens or closes
//! a paste. Never interpret pasted bytes as keys, even during a chord.
use super::{Decoder, Input, Key, Mods, io};
use std::io::Read;

const LIMIT: usize = 64 * 1024;
const DEFAULTS: &str = "
Ctrl-W c = palette
Ctrl-/ = palette
Ctrl-W h = help
Ctrl-W r = read
Ctrl-W d = dictate
Ctrl-W a = auto-read
Ctrl-W t = fold
Ctrl-W s = split
Ctrl-W f = focus
Ctrl-W m = mouse
Ctrl-W p = rich
Ctrl-W l = recent
Ctrl-W e = select-all
Shift-Enter = newline
Option-Enter = newline
Ctrl-Enter = queue
";

// Dispatch exactly once through the existing UI handlers. A user who binds
// Enter to newline and Ctrl-Enter to send must not remap the send a second time.
pub(super) fn action(name: &str) -> Option<Input> {
    use Input::Byte;
    let key = |k| Input::Key(k, Mods::NONE);
    Some(match name {
        "send" => Byte(13),
        "queue" => Byte(17),
        "newline" => Byte(15),
        "stash" => Byte(19),
        "record" => Byte(11),
        "new" => Byte(14),
        "picker" => Byte(16),
        "next" => Byte(9),
        "previous" => key(Key::BackTab),
        "back" => Byte(29),
        "reply" => Byte(7),
        "interrupt" => Byte(3),
        "detach" => Byte(4),
        "search" => Byte(6),
        "details" => Byte(12),
        "copy" => Byte(25),
        "edit" => Byte(24),
        "fork" => Byte(2),
        "cancel" => key(Key::Escape),
        "start" => Byte(1),
        "end" => Byte(5),
        "clear" => Byte(21),
        "select-all" => Byte(0),
        "older" => Byte(18),
        "newer" => Byte(20),
        "backspace" => Byte(127),
        "delete" => key(Key::Delete),
        "left" => key(Key::Left),
        "right" => key(Key::Right),
        "up" => key(Key::Up),
        "down" => key(Key::Down),
        "page-up" => key(Key::PageUp),
        "page-down" => key(Key::PageDown),
        "follow" => key(Key::End),
        "palette" => key(Key::F(11)),
        "help" => key(Key::F(1)),
        "read" => key(Key::F(2)),
        "dictate" => key(Key::F(3)),
        "auto-read" => key(Key::F(4)),
        "fold" => key(Key::F(5)),
        "split" => key(Key::F(6)),
        "focus" => key(Key::F(7)),
        "mouse" => key(Key::F(8)),
        "rich" => key(Key::F(9)),
        "recent" => key(Key::F(10)),
        "ignore" => Input::Unrecognised,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Stroke {
    Plain(Input),
    ModifiedEnter(Mods),
}

impl Stroke {
    fn decoded(input: Input) -> Self {
        Self::Plain(match input {
            Input::Byte(10) => Input::Byte(13),
            other => other,
        })
    }

    fn parse(word: &str) -> Option<Self> {
        // Case matters for printable continuations, but not for named keys.
        if let [b @ 33..=126] = *word.as_bytes() {
            return Some(Self::Plain(Input::Byte(b)));
        }
        let lower = word.to_ascii_lowercase();
        let mut name = lower.as_str();
        let mut mods = Mods::NONE;
        while let Some((prefix, rest)) = name.split_once('-') {
            let modifier = match prefix {
                "shift" => Mods::SHIFT,
                "option" | "alt" => Mods::ALT,
                "ctrl" => Mods::CTRL,
                _ => return None,
            };
            if mods.contains(modifier) {
                return None;
            }
            mods = mods.union(modifier);
            name = rest;
        }
        let key = match name {
            "enter" if mods.is_empty() => return Some(Self::Plain(Input::Byte(13))),
            "enter" => return Some(Self::ModifiedEnter(mods)),
            "tab" if mods == Mods::SHIFT => {
                return Some(Self::Plain(Input::Key(Key::BackTab, Mods::NONE)));
            }
            "tab" if mods.is_empty() => return Some(Self::Plain(Input::Byte(9))),
            "backspace" if mods.is_empty() => return Some(Self::Plain(Input::Byte(127))),
            "space" if mods.is_empty() => return Some(Self::Plain(Input::Byte(32))),
            "/" if mods == Mods::CTRL => return Some(Self::Plain(Input::Byte(31))),
            "space" if mods == Mods::CTRL => return Some(Self::Plain(Input::Byte(0))),
            "esc" | "escape" if mods.is_empty() => Key::Escape,
            "home" => Key::Home,
            "end" => Key::End,
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            "pageup" => Key::PageUp,
            "pagedown" => Key::PageDown,
            "insert" => Key::Insert,
            "delete" => Key::Delete,
            _ if name.len() == 1 && mods == Mods::CTRL => {
                let b = name.as_bytes()[0];
                // The terminal supervisor owns suspend and emergency exit.
                if !matches!(b, b'a'..=b'y' | b']') {
                    return None;
                }
                return Some(Self::decoded(Input::Byte(b & 31)));
            }
            _ => {
                let n = name.strip_prefix('f')?.parse::<u8>().ok()?;
                if !(1..=12).contains(&n) {
                    return None;
                }
                Key::F(n)
            }
        };
        Some(Self::Plain(Input::Key(key, mods)))
    }
}

// A flat trie avoids recursion on lookup, construction and drop. Even the
// longest sequence that fits in the config only needs one active index.
#[expect(
    clippy::disallowed_types,
    reason = "one short key label per edge in the bounded config"
)]
#[derive(Default)]
struct Node {
    children: Vec<(Stroke, String, usize)>,
    action: Option<Input>,
}

#[expect(
    clippy::disallowed_types,
    reason = "at most one node per key and one prefix from the 64 KiB map plus defaults"
)]
pub(super) struct Keys {
    nodes: Vec<Node>,
    at: usize,
    prefix: String,
    decoder: Decoder,
    sequence: [u8; 32],
    len: usize,
}

impl Keys {
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "read one bounded user-specified map and report file errors"
    )]
    pub(super) fn load() -> io::Result<Self> {
        let mut source = String::new();
        if let Some(path) = std::env::var_os("ROOST_KEYS") {
            std::fs::File::open(path)
                .and_then(|f| f.take(LIMIT as u64 + 1).read_to_string(&mut source))
                .map_err(|e| io::Error::new(e.kind(), format!("ROOST_KEYS: {e}")))?;
        }
        Self::parse(&source)
    }

    #[expect(
        clippy::disallowed_macros,
        reason = "one line number on an invalid map"
    )]
    fn parse(source: &str) -> io::Result<Self> {
        if source.len() > LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "ROOST_KEYS exceeds 64 KiB",
            ));
        }
        let mut map = Self {
            nodes: Default::default(),
            at: 0,
            prefix: Default::default(),
            decoder: Decoder::new(),
            sequence: [0; 32],
            len: 0,
        };
        map.nodes.push(Node::default());
        for (text, fallback) in [(source, false), (DEFAULTS, true)] {
            for (n, line) in text.lines().enumerate() {
                let line = line.trim();
                if !line.is_empty() && !line.starts_with('#') {
                    map.bind(line, fallback).map_err(|reason| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("ROOST_KEYS line {}: {reason}", n + 1),
                        )
                    })?;
                }
            }
        }
        Ok(map)
    }

    fn bind(&mut self, line: &str, fallback: bool) -> Result<(), &'static str> {
        let (words, name) = line.rsplit_once('=').ok_or("expected keys = action")?;
        let target = action(name.trim()).ok_or("unknown action")?;
        let mut at = 0;
        let collision = if fallback {
            Ok(())
        } else {
            Err("duplicate or overlapping chord")
        };
        for word in words.split_ascii_whitespace() {
            let stroke = Stroke::parse(word).ok_or("unknown key")?;
            if at == 0 && matches!(stroke, Stroke::Plain(Input::Byte(32..=126))) {
                return Err("chords cannot start with ordinary text");
            }
            if at != 0 && stroke == Stroke::Plain(Input::Key(Key::Escape, Mods::NONE)) {
                return Err("Esc cancels a chord");
            }
            if self.nodes[at].action.is_some() {
                return collision;
            }
            at = if let Some((_, _, index)) = self.nodes[at]
                .children
                .iter()
                .find(|(s, _, _)| *s == stroke)
            {
                *index
            } else {
                let index = self.nodes.len();
                self.nodes.push(Node::default());
                self.nodes[at].children.push((stroke, word.into(), index));
                index
            };
        }
        if at == 0 {
            return Err("missing keys");
        }
        if self.nodes[at].action.is_some() || !self.nodes[at].children.is_empty() {
            return collision;
        }
        self.nodes[at].action = Some(target);
        Ok(())
    }

    pub(super) fn chord(&self) -> Option<&str> {
        (self.at != 0).then_some(&self.prefix)
    }

    fn dispatch(&mut self, key: Stroke, composer: bool) -> Option<Input> {
        let original = match key {
            Stroke::Plain(input) => input,
            Stroke::ModifiedEnter(Mods::ALT | Mods::SHIFT) => Input::Byte(15),
            Stroke::ModifiedEnter(_) => Input::Unrecognised,
        };
        let bindable = composer
            && matches!(
                key,
                Stroke::Plain(Input::Key(..) | Input::Byte(_)) | Stroke::ModifiedEnter(_)
            );
        let active = self.at != 0;
        let at = std::mem::take(&mut self.at);
        if bindable
            && let Some((_, label, next)) =
                self.nodes[at].children.iter().find(|(s, _, _)| *s == key)
        {
            if let Some(action) = self.nodes[*next].action {
                self.prefix.clear();
                return (action != Input::Unrecognised).then_some(action);
            }
            self.at = *next;
            if active {
                self.prefix.push(' ');
            }
            self.prefix.push_str(label);
            return None;
        }
        self.prefix.clear();
        // A failed chord must not send, clear or detach the session. Keep
        // unrelated text (including every byte of a UTF-8 character).
        if active && bindable && !matches!(original, Input::Byte(32..=126 | 128..=255)) {
            return None;
        }
        Some(original)
    }

    pub(super) fn pending(&self) -> bool {
        self.decoder.pending()
    }

    pub(super) fn expire(&mut self, composer: bool) -> impl Iterator<Item = Input> + '_ {
        self.len = 0;
        self.decoder
            .expire()
            .filter_map(move |i| self.dispatch(Stroke::decoded(i), composer))
    }

    pub(super) fn feed(&mut self, b: u8, composer: bool) -> impl Iterator<Item = Input> + '_ {
        // Observe one escape sequence alongside the decoder. It remains
        // authoritative for framing, overflow, mouse and all paste bytes.
        if !self.decoder.in_paste() {
            if b == 27 {
                self.len = 0;
            }
            if (b == 27 || self.decoder.pending()) && self.len <= self.sequence.len() {
                if let Some(slot) = self.sequence.get_mut(self.len) {
                    *slot = b;
                }
                self.len += 1;
            }
        }
        let inputs = self.decoder.feed(b);
        let extra = if self.len != 0 && !self.decoder.pending() {
            let len = std::mem::take(&mut self.len);
            self.sequence.get(..len).and_then(report)
        } else {
            None
        };
        // Legacy Option-Enter decodes to Esc and Enter. Consume both, so a
        // newline cannot also close a dialog or submit a request.
        let skip = if extra.is_some() { inputs.len() } else { 0 };
        extra
            .into_iter()
            .chain(inputs.skip(skip).map(Stroke::decoded))
            .filter_map(move |key| self.dispatch(key, composer))
    }
}

fn report(bytes: &[u8]) -> Option<Stroke> {
    if matches!(bytes, b"\x1b\r" | b"\x1b\n") {
        return Some(Stroke::ModifiedEnter(Mods::ALT));
    }
    let csi = std::str::from_utf8(bytes).ok()?.strip_prefix("\x1b[")?;
    let (code, modifiers) = if let Some(kitty) = csi.strip_suffix('u') {
        let (code, mods) = kitty.split_once(';').unwrap_or((kitty, "1"));
        // Accept implicit and explicit key presses, never key releases.
        (code, mods.strip_suffix(":1").unwrap_or(mods))
    } else {
        // xterm modifyOtherKeys
        let (mods, code) = csi
            .strip_prefix("27;")?
            .strip_suffix('~')?
            .split_once(';')?;
        (code, mods)
    };
    if !code
        .bytes()
        .chain(modifiers.bytes())
        .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let code = code.parse::<u8>().ok()?;
    let mask = modifiers.parse::<u8>().ok()?.checked_sub(1)? & 0x3f;
    Some(match (code, mask) {
        (13, 1..=7) => {
            let mut held = Mods::NONE;
            for (bit, flag) in [(1, Mods::SHIFT), (2, Mods::ALT), (4, Mods::CTRL)] {
                if mask & bit != 0 {
                    held = held.union(flag);
                }
            }
            Stroke::ModifiedEnter(held)
        }
        (b'/', 4) => Stroke::Plain(Input::Byte(31)),
        (27, 0) => Stroke::Plain(Input::Key(Key::Escape, Mods::NONE)),
        (9, 1) => Stroke::Plain(Input::Key(Key::BackTab, Mods::NONE)),
        (9 | 13 | 32..=127, 0) => Stroke::Plain(Input::Byte(code)),
        (32 | b'a'..=b'y' | b'A'..=b'Y' | b']', 4) => Stroke::decoded(Input::Byte(code & 31)),
        _ => return None,
    })
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    reason = "bounded keymap examples and observed input streams"
)]
mod tests {
    use super::*;

    fn typed(keys: &mut Keys, bytes: &[u8], composer: bool) -> Vec<Input> {
        let mut out = Vec::new();
        for &byte in bytes {
            out.extend(keys.feed(byte, composer));
        }
        out
    }

    #[test]
    fn enter_variants_and_configured_swap() {
        let mut keys = Keys::parse("").unwrap();
        let variants = b"\x1b[13;2u\x1b[13;3:1u\x1b[27;2;13~\x1b\r\x1b\n";
        assert_eq!(typed(&mut keys, variants, true), [Input::Byte(15); 5]);
        assert_eq!(
            typed(&mut keys, b"\x1b[13;5u\x1b[27;5;13~", true),
            [Input::Byte(17); 2]
        );
        let mut keys =
            Keys::parse("Enter = newline\nCtrl-Enter = send\nShift-Enter = queue").unwrap();
        assert_eq!(
            typed(&mut keys, b"\r\n\x1b[13u\x1b[13;5u\x1b[13;2u", true),
            [15, 15, 15, 13, 17].map(Input::Byte)
        );
        assert_eq!(
            typed(
                &mut keys,
                b"\x1b[13;5:3u\x1b[13;99:9u\x1b[+13;5u\x1b[000000000000000000000000000000013;5u",
                true
            ),
            [Input::Unrecognised; 4]
        );
        assert_eq!(
            typed(&mut keys, b"\x1b[13;2u\x1b\r\x1b[13;5u", false),
            [Input::Byte(15), Input::Byte(15), Input::Unrecognised]
        );
    }

    #[test]
    fn function_actions_without_function_keys_and_mouse_cancellation() {
        let mut keys = Keys::parse("").unwrap();
        for (n, letter) in (1..=10).zip(*b"hrdatsfmpl") {
            assert_eq!(
                typed(&mut keys, &[23, letter], true),
                [Input::Key(Key::F(n), Mods::NONE)]
            );
        }
        let inputs = typed(&mut keys, b"\x17\x1b[<0;1;1Mh", true);
        assert!(matches!(&inputs[..], [Input::Mouse(_), Input::Byte(b'h')]));
        assert_eq!(
            typed(&mut keys, b"\x1b[27u\x1b[9;2u", true),
            [
                Input::Key(Key::Escape, Mods::NONE),
                Input::Key(Key::BackTab, Mods::NONE)
            ]
        );
    }

    #[test]
    fn paste_never_finishes_or_starts_a_chord() {
        let mut keys = Keys::parse("Ctrl-S a = send").unwrap();
        let _ = typed(&mut keys, b"\x13\x1b[200~", true);
        let data = b"a\x13a\x1b[13;2u\x1b\r\x1b[201!";
        assert_eq!(typed(&mut keys, data, true), (*data).map(Input::Pasted));
        assert_eq!(
            typed(&mut keys, b"\x1b[201~a", true),
            [Input::PasteEnd, Input::Byte(b'a')]
        );
        assert_eq!(keys.chord(), None);
    }

    #[test]
    fn prefixes_wait_for_keys_only_and_cannot_leak_into_a_reply() {
        let mut keys = Keys::parse("Ctrl-S a = send\nEnter = queue").unwrap();
        assert!(typed(&mut keys, b"\x13", true).is_empty());
        assert_eq!(keys.chord(), Some("Ctrl-S"));
        assert!(!keys.pending());
        assert_eq!(
            typed(&mut keys, b"a\r", false),
            [Input::Byte(b'a'), Input::Byte(13)]
        );
        assert_eq!(keys.chord(), None);
        assert!(typed(&mut keys, b"\x13\x1b", true).is_empty());
        assert!(keys.pending());
        assert_eq!(keys.expire(true).next(), None);
        assert_eq!(keys.chord(), None);
        assert!(typed(&mut keys, b"\x13\r", true).is_empty());
        assert_eq!(
            typed(&mut keys, "Ω".as_bytes(), true),
            [Input::Byte(206), Input::Byte(169)]
        );
    }

    #[test]
    fn arbitrary_depth_and_sibling_overrides() {
        let mut line = String::from("Ctrl-W ");
        line.push_str(&"h ".repeat(2048));
        line.push_str("= stash");
        let mut keys = Keys::parse(&line).unwrap();
        assert!(typed(&mut keys, b"\x17", true).is_empty());
        assert_eq!(typed(&mut keys, &[b'h'; 2048], true), [Input::Byte(19)]);
        assert_eq!(
            typed(&mut keys, b"\x17r", true),
            [Input::Key(Key::F(2), Mods::NONE)]
        );
        assert_eq!(typed(&mut keys, b"\x1b[115;5u", true), [Input::Byte(19)]);
    }

    #[test]
    fn rejects_ambiguous_or_missing_keys_and_over_budget() {
        for bad in [
            "Ctrl-W = send\nCtrl-W a = stash",
            "Ctrl-W a = stash\nCtrl-W = send",
            "Ctrl-Q = send\nctrl-q = stash",
            "a = send",
            "Ctrl-W nope = queue",
            "Ctrl-W = nonsense",
            "= stash",
            "Enter",
        ] {
            assert!(Keys::parse(bad).is_err(), "{bad}");
        }
        assert!(Keys::parse(&" ".repeat(LIMIT)).is_ok());
        assert!(Keys::parse(&" ".repeat(LIMIT + 1)).is_err());
        let mut keys = Keys::parse("Ctrl-W = ignore").unwrap();
        assert_eq!(typed(&mut keys, b"\x17r", true), [Input::Byte(b'r')]);
        assert_eq!(
            typed(&mut keys, b"\x17r", false),
            [Input::Byte(23), Input::Byte(b'r')]
        );
    }
}
