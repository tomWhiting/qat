//! Per-terminal composer shortcuts. Only the shared decoder opens or closes
//! a paste. Never interpret pasted bytes as keys, even during a chord.
use super::{Decoder, Input, Key, Mods, io};
use std::cell::{Ref, RefCell};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::Command;

const LIMIT: usize = 64 * 1024;
const DEFAULTS: &str = "
Ctrl-: = palette
Ctrl-W c = palette
Ctrl-/ = palette
Ctrl-W h = help
Ctrl-W r = read
Ctrl-W d = dictate
Ctrl-W a = auto-read
Ctrl-W t = fold
Ctrl-W k = tool-previous
Ctrl-W j = tool-next
Ctrl-W b = tool-result
Ctrl-W g = keep-touchstone
Ctrl-W v = list-touchstones
Ctrl-W s = split
Ctrl-W f = focus
Ctrl-W m = mouse
Ctrl-W p = rich
Ctrl-W l = recent
Ctrl-W e = select-all
Enter = send
Ctrl-Q = queue
Ctrl-O = newline
Ctrl-S = stash
Ctrl-K = record
Ctrl-N = new
Ctrl-P = picker
Tab = next
Shift-Tab = previous
Ctrl-] = back
Ctrl-G = reply
Ctrl-C = interrupt
Ctrl-D = detach
Ctrl-F = search
Ctrl-L = details
Ctrl-Y = copy
Ctrl-X = edit
Ctrl-B = fork
Esc = cancel
Ctrl-A = start
Home = start
Ctrl-E = end
Ctrl-U = clear
Ctrl-Space = select-all
Ctrl-R = older
Ctrl-T = newer
Backspace = backspace
Ctrl-H = backspace
Delete = delete
Left = left
Right = right
Up = up
Down = down
PageUp = page-up
PageDown = page-down
End = follow
Option-Left = word-left
Option-Right = word-right
Option-Backspace = backspace-word
Option-Delete = delete-word
Shift-Left = select-left
Shift-Right = select-right
Shift-Home = select-start
Shift-End = select-end
Shift-Up = select-up
Shift-Down = select-down
Shift-Option-Left = select-word-left
Shift-Option-Right = select-word-right
F1 = help
F2 = read
F3 = dictate
F4 = auto-read
F5 = fold
F6 = split
F7 = focus
F8 = mouse
F9 = rich
F10 = recent
F11 = palette
Shift-Enter = newline
Option-Enter = newline
Ctrl-Enter = queue
";

// The shared decoder represents Backspace as a byte, with no modifiers.
// F0 is outside its range and carries the distinct backwards edit internally.
pub(super) const BACKSPACE_WORD: Input = Input::Key(Key::F(0), Mods::ALT);
// Stepping between tool rows has no key of its own either. Whatever chord
// is bound to it, the arrows keep moving the caret and the transcript.
pub(super) const TOOL_PREVIOUS: Input = Input::Key(Key::F(0), Mods::SHIFT);
pub(super) const TOOL_NEXT: Input = Input::Key(Key::F(0), Mods::CTRL);
pub(super) const TOOL_RESULT: Input = Input::Key(Key::F(0), Mods::CTRL.union(Mods::SHIFT));
pub(super) const KEEP_TOUCHSTONE: Input = Input::Key(Key::F(0), Mods::CTRL.union(Mods::ALT));
pub(super) const LIST_TOUCHSTONES: Input = Input::Key(Key::F(0), Mods::SHIFT.union(Mods::ALT));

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
        "backspace-word" => BACKSPACE_WORD,
        "delete-word" => Input::Key(Key::Delete, Mods::ALT),
        "word-left" => Input::Key(Key::Left, Mods::ALT),
        "word-right" => Input::Key(Key::Right, Mods::ALT),
        "select-left" => Input::Key(Key::Left, Mods::SHIFT),
        "select-right" => Input::Key(Key::Right, Mods::SHIFT),
        "select-start" => Input::Key(Key::Home, Mods::SHIFT),
        "select-end" => Input::Key(Key::End, Mods::SHIFT),
        "select-up" => Input::Key(Key::Up, Mods::SHIFT),
        "select-down" => Input::Key(Key::Down, Mods::SHIFT),
        "select-word-left" => Input::Key(Key::Left, Mods::SHIFT.union(Mods::ALT)),
        "select-word-right" => Input::Key(Key::Right, Mods::SHIFT.union(Mods::ALT)),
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
        "tool-previous" => TOOL_PREVIOUS,
        "tool-next" => TOOL_NEXT,
        "tool-result" => TOOL_RESULT,
        "keep-touchstone" => KEEP_TOUCHSTONE,
        "list-touchstones" => LIST_TOUCHSTONES,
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
    CtrlColon,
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
            "backspace" if mods == Mods::ALT => return Some(Self::Plain(BACKSPACE_WORD)),
            "backspace" if mods.is_empty() => return Some(Self::Plain(Input::Byte(127))),
            "space" if mods.is_empty() => return Some(Self::Plain(Input::Byte(32))),
            ":" if mods == Mods::CTRL => return Some(Self::CtrlColon),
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
struct Map {
    leader: Option<u8>,
    toolbar: super::chrome::Toolbar,
    nodes: Vec<Node>,
    hints: Vec<(Input, String)>,
    at: usize,
    prefix: String,
}

#[expect(
    clippy::disallowed_types,
    reason = "one launch-directory path, independent of pane changes"
)]
fn path() -> io::Result<std::path::PathBuf> {
    match std::env::var_os("ROOST_KEYS") {
        Some(path) => std::path::absolute(path),
        None => {
            let home = std::env::var_os("HOME")
                .filter(|p| Path::new(p).is_absolute())
                .ok_or_else(|| io::Error::other("Set ROOST_KEYS to choose a bindings file"))?;
            Ok(Path::new(&home).join(".roost-keys"))
        }
    }
}

fn regular(meta: std::fs::Metadata) -> io::Result<()> {
    if meta.is_file() {
        Ok(())
    } else {
        Err(io::Error::other("Expected a regular bindings file"))
    }
}

// This command is only requested explicitly. Create an editable reference
// without overwriting a user's map. Pass the path as one absolute argument.
pub(crate) fn editor() -> io::Result<Command> {
    let path = path()?;
    let mut cmd = match std::env::var_os("ROOST_KEYS_EDITOR") {
        Some(p) if p.is_empty() => return Err(io::Error::other("Bindings editor disabled")),
        Some(p) => Command::new(p),
        None if cfg!(target_os = "macos") => {
            let mut c = Command::new("/usr/bin/open");
            c.arg("-t");
            c
        }
        None => Command::new("xdg-open"),
    };
    match std::fs::File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
    {
        Ok(mut f) => {
            writeln!(
                f,
                "# Uncomment and change shortcuts, save, then choose Reload keybindings."
            )?;
            writeln!(
                f,
                "# On an empty draft: Space, punctuation such as ;, or off."
            )?;
            writeln!(f, "# Leader = Space")?;
            for line in DEFAULTS.trim().lines() {
                writeln!(f, "# {line}")?;
            }
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => regular(path.metadata()?)?,
        Err(e) => return Err(e),
    }
    cmd.arg(path);
    Ok(cmd)
}

#[derive(Clone)]
#[expect(
    clippy::disallowed_types,
    reason = "one shared keymap for the decoder and up to two panes"
)]
pub(super) struct Keymap(std::rc::Rc<RefCell<Map>>);

#[expect(
    clippy::disallowed_types,
    reason = "short labels from one bounded keymap and help template"
)]
impl Keymap {
    pub(super) fn leader(&self) -> Option<u8> {
        self.0.borrow().leader
    }

    pub(super) fn toolbar(&self) -> Ref<'_, super::chrome::Toolbar> {
        Ref::map(self.0.borrow(), |map| &map.toolbar)
    }

    pub(super) fn reload(&self) -> io::Result<()> {
        let next = Map::load(false)?;
        self.0.replace(next);
        Ok(())
    }

    pub(super) fn hint(&self, name: &str) -> String {
        let target = action(name);
        self.0
            .borrow()
            .hints
            .iter()
            .find(|(i, _)| Some(*i) == target)
            .map_or_else(|| "Unbound".into(), |(_, s)| s.clone())
    }

    pub(super) fn help(&self, mut line: &str) -> String {
        let mut out = String::new();
        while let Some((before, after)) = line.split_once('{')
            && let Some((name, rest)) = after.split_once('}')
        {
            out.push_str(before);
            out.push_str(&self.hint(name));
            line = rest;
        }
        out.push_str(line);
        out
    }
}

impl Map {
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "read one bounded user-specified map and report file errors"
    )]
    fn load(initial: bool) -> io::Result<Self> {
        let optional = initial && std::env::var_os("ROOST_KEYS").is_none();
        let path = match path() {
            Ok(path) => path,
            Err(_) if optional => return Self::parse(""),
            Err(e) => return Err(e),
        };
        let mut source = String::new();
        // O_NONBLOCK avoids wedging the terminal on an accidental FIFO.
        // Check the opened file so replacement during a reload is safe.
        let mut options = std::fs::File::options();
        options.read(true);
        #[cfg(target_os = "macos")]
        options.custom_flags(0x4);
        #[cfg(target_os = "linux")]
        options.custom_flags(0o4000);
        let read = options.open(path).and_then(|f| {
            regular(f.metadata()?)?;
            f.take(LIMIT as u64 + 1).read_to_string(&mut source)
        });
        match read {
            Ok(_) => Self::parse(&source),
            Err(e) if optional && e.kind() == io::ErrorKind::NotFound => Self::parse(""),
            Err(e) => Err(io::Error::new(e.kind(), format!("ROOST_KEYS: {e}"))),
        }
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
            leader: Some(b' '),
            toolbar: Default::default(),
            nodes: Default::default(),
            at: 0,
            prefix: Default::default(),
            hints: Default::default(),
        };
        map.nodes.push(Node::default());
        let mut leader_set = false;
        let mut defaults = true;
        for (text, fallback) in [(source, false), (DEFAULTS, true)] {
            for (n, line) in text.lines().enumerate() {
                let line = line.trim();
                if !line.is_empty() && !line.starts_with('#') {
                    if let Some((key, value)) = line.split_once('=')
                        && key.trim().eq_ignore_ascii_case("leader")
                    {
                        map.leader =
                            Self::parse_leader(value.trim(), leader_set).map_err(|reason| {
                                io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    format!("ROOST_KEYS line {}: {reason}", n + 1),
                                )
                            })?;
                        leader_set = true;
                        continue;
                    }
                    defaults &= fallback;
                    map.bind(line, fallback).map_err(|reason| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("ROOST_KEYS line {}: {reason}", n + 1),
                        )
                    })?;
                }
            }
        }
        map.toolbar = super::chrome::Toolbar::build(&map.hints, defaults);
        Ok(map)
    }

    fn parse_leader(value: &str, duplicate: bool) -> Result<Option<u8>, &'static str> {
        match value.as_bytes() {
            _ if duplicate => Err("duplicate leader"),
            _ if value.eq_ignore_ascii_case("off") => Ok(None),
            _ if value.eq_ignore_ascii_case("space") => Ok(Some(b' ')),
            [b] if b.is_ascii_punctuation() && !matches!(b, b'?' | b':' | b'/') => Ok(Some(*b)),
            _ => Err("invalid leader; use Space, punctuation other than ? : /, or off"),
        }
    }

    #[expect(
        clippy::disallowed_types,
        reason = "one effective hint per supported action"
    )]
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
        // User bindings precede defaults. Show the first effective shortcut
        // and keep unusually long chords from consuming a whole help row.
        if !self.hints.iter().any(|(input, _)| *input == target) {
            let mut label = String::new();
            for key in words.split_ascii_whitespace() {
                if label.len() + key.len() + 1 > 32 {
                    label.push('…');
                    break;
                }
                if !label.is_empty() {
                    label.push(' ')
                }
                label.push_str(key);
            }
            self.hints.push((target, label));
        }
        Ok(())
    }

    fn dispatch(&mut self, key: Stroke, composer: bool) -> Option<Input> {
        let original = match key {
            Stroke::Plain(input) => input,
            Stroke::ModifiedEnter(Mods::ALT | Mods::SHIFT) => Input::Byte(15),
            Stroke::ModifiedEnter(_) | Stroke::CtrlColon => Input::Unrecognised,
        };
        let bindable = composer
            && matches!(
                key,
                Stroke::Plain(Input::Key(..) | Input::Byte(_))
                    | Stroke::ModifiedEnter(_)
                    | Stroke::CtrlColon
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
}

pub(super) struct Keys {
    map: Keymap,
    decoder: Decoder,
    sequence: [u8; 32],
    len: usize,
}

impl Keys {
    pub(super) fn load() -> io::Result<Self> {
        Ok(Self::new(Map::load(true)?))
    }

    #[cfg(test)]
    pub(super) fn parse(source: &str) -> io::Result<Self> {
        Ok(Self::new(Map::parse(source)?))
    }

    #[expect(clippy::disallowed_types, reason = "one shared map for this terminal")]
    fn new(map: Map) -> Self {
        Self {
            map: Keymap(std::rc::Rc::new(RefCell::new(map))),
            decoder: Decoder::new(),
            sequence: [0; 32],
            len: 0,
        }
    }

    pub(super) fn keymap(&self) -> Keymap {
        self.map.clone()
    }

    pub(super) fn chord(&self) -> Option<Ref<'_, str>> {
        Ref::filter_map(self.map.0.borrow(), |map| {
            (map.at != 0).then_some(map.prefix.as_str())
        })
        .ok()
    }

    fn dispatch(&self, key: Stroke, composer: bool) -> Option<Input> {
        self.map.0.borrow_mut().dispatch(key, composer)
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
    match bytes {
        b"\x1b\r" | b"\x1b\n" => return Some(Stroke::ModifiedEnter(Mods::ALT)),
        b"\x1bb" => return Some(Stroke::Plain(Input::Key(Key::Left, Mods::ALT))),
        b"\x1bf" => return Some(Stroke::Plain(Input::Key(Key::Right, Mods::ALT))),
        b"\x1bd" => return Some(Stroke::Plain(Input::Key(Key::Delete, Mods::ALT))),
        b"\x1b\x7f" | b"\x1b\x08" => return Some(Stroke::Plain(BACKSPACE_WORD)),
        _ => {}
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
    // Some terminals report the shifted character, others the base
    // semicolon plus Shift, optionally followed by the shifted code point.
    let code = if code == "59:58" { "59" } else { code };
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
        (b':', 4 | 5) | (b';', 5) => Stroke::CtrlColon,
        (13, 1..=7) => {
            let mut held = Mods::NONE;
            for (bit, flag) in [(1, Mods::SHIFT), (2, Mods::ALT), (4, Mods::CTRL)] {
                if mask & bit != 0 {
                    held = held.union(flag);
                }
            }
            Stroke::ModifiedEnter(held)
        }
        (127 | 8, 2) => Stroke::Plain(BACKSPACE_WORD),
        (b'b', 2) => Stroke::Plain(Input::Key(Key::Left, Mods::ALT)),
        (b'f', 2) => Stroke::Plain(Input::Key(Key::Right, Mods::ALT)),
        (b'd', 2) => Stroke::Plain(Input::Key(Key::Delete, Mods::ALT)),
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
    fn leader_configuration_leaves_text_and_reserved_prefixes_available() {
        for (setting, expected) in [
            ("", Some(b' ')),
            ("leader = off", None),
            ("Leader = ;", Some(b';')),
        ] {
            let keys = Keys::parse(setting).unwrap();
            assert_eq!(keys.keymap().leader(), expected);
            assert_eq!(keys.keymap().hint("read"), "Ctrl-W r");
        }
        for invalid in [
            "Leader = /",
            "Leader = ?",
            "Leader = :",
            "Leader = z",
            "Leader = off\nLeader = Space",
        ] {
            assert!(Keys::parse(invalid).is_err());
        }
    }

    #[test]
    fn colon_reports_are_remappable_and_paste_stays_literal() {
        let mut keys = Keys::parse("").unwrap();
        for bytes in [
            b"\x1b[58;5u".as_slice(),
            b"\x1b[59;6u",
            b"\x1b[59:58;6u",
            b"\x1b[58;6:1u",
            b"\x1b[27;5;58~",
            b"\x1b[27;6;59~",
        ] {
            assert_eq!(typed(&mut keys, bytes, true), [action("palette").unwrap()]);
        }
        for report in [b"\x1b[59;5u".as_slice(), b"\x1b[58;5:3u"] {
            assert_eq!(typed(&mut keys, report, true), [Input::Unrecognised]);
        }
        let mut keys = Keys::parse("Ctrl-: = stash").unwrap();
        assert_eq!(typed(&mut keys, b"\x1b[59;6u", true), [Input::Byte(19)]);
        assert_eq!(
            typed(&mut keys, b"\x1b[200~:\x1b[201~", true),
            [Input::PasteStart, Input::Pasted(b':'), Input::PasteEnd]
        );
    }

    #[test]
    fn option_aliases_are_one_stroke_and_paste_is_literal() {
        let mut keys = Keys::parse("").unwrap();
        let left = Input::Key(Key::Left, Mods::ALT);
        let right = Input::Key(Key::Right, Mods::ALT);
        let delete = Input::Key(Key::Delete, Mods::ALT);
        assert_eq!(
            typed(&mut keys, b"\x1b[1;3D\x1b[1;3C\x1b[3;3~", true),
            [left, right, delete]
        );
        assert_eq!(
            typed(&mut keys, b"\x1bb\x1bf\x1bd\x1b\x7f\x1b\x08", true),
            [left, right, delete, BACKSPACE_WORD, BACKSPACE_WORD]
        );
        assert_eq!(
            typed(&mut keys, b"\x1b[127;3u\x1b[27;3;127~", true),
            [BACKSPACE_WORD; 2]
        );
        assert_eq!(
            typed(&mut keys, b"\x1b[127;3:3u", true),
            [Input::Unrecognised]
        );
        let mut keys = Keys::parse("Option-Left = start\nAlt-Backspace = ignore").unwrap();
        assert_eq!(
            typed(&mut keys, b"\x1bb\x1b[1;3D\x1b\x7f", true),
            [Input::Byte(1); 2]
        );
        let bytes = b"\x1bb\x1bf\x1b\x7f\x1b[1;3D";
        assert_eq!(typed(&mut keys, b"\x1b[200~", true), [Input::PasteStart]);
        assert_eq!(typed(&mut keys, bytes, true), bytes.map(Input::Pasted));
        assert_eq!(typed(&mut keys, b"\x1b[201~", true), [Input::PasteEnd]);
    }

    #[test]
    fn each_default_has_one_searchable_explanation() {
        let guide = super::super::palette::guide::GUIDE;
        for line in DEFAULTS.trim().lines() {
            let (_, name) = line.split_once(" = ").unwrap();
            assert_eq!(
                guide.iter().filter(|(key, _)| *key == name).count(),
                1,
                "{name}"
            );
        }
        for (name, _) in guide {
            assert!(action(name).is_some(), "{name}");
        }
    }

    #[test]
    fn effective_shortcuts_follow_overrides_and_unbound_actions() {
        let defaults = Keys::parse(DEFAULTS).unwrap().keymap();
        for line in super::super::HELP {
            assert!(!defaults.help(line).contains("Unbound"), "{line}");
        }
        let keys =
            Keys::parse("Ctrl-W = ignore\nEnter = newline\nCtrl-Enter = send\nCtrl-P = ignore")
                .unwrap();
        let map = keys.keymap();
        assert_eq!(map.hint("picker"), "Unbound");
        assert_eq!(map.hint("help"), "F1");
        assert_eq!(
            map.help("{send} send · {newline} newline"),
            "Ctrl-Enter send · Enter newline"
        );
        assert!(Keys::parse("Option-Backspace = ignore\nAlt-Backspace = clear").is_err());
    }

    #[test]
    fn tool_rows_have_a_chord_and_leave_the_arrows_to_the_composer() {
        let up = Input::Key(Key::Up, Mods::ALT);
        let down = Input::Key(Key::Down, Mods::ALT);
        let mut keys = Keys::parse("").unwrap();
        // Option with an arrow reaches the composer as the arrow it is.
        assert_eq!(typed(&mut keys, b"\x1b[1;3A\x1b[1;3B", true), [up, down]);
        assert_eq!(
            typed(&mut keys, b"\x17k\x17j\x17b", true),
            [TOOL_PREVIOUS, TOOL_NEXT, TOOL_RESULT]
        );
        assert_eq!(keys.keymap().hint("tool-next"), "Ctrl-W j");
        // Anyone who wants the arrows for tool rows can say so.
        let mut keys = Keys::parse("Option-Up = tool-previous\nOption-Down = tool-next").unwrap();
        assert_eq!(
            typed(&mut keys, b"\x1b[1;3A\x1b[1;3B", true),
            [TOOL_PREVIOUS, TOOL_NEXT]
        );
        assert_eq!(
            typed(&mut keys, b"\x1b[A", true),
            [Input::Key(Key::Up, Mods::NONE)]
        );
    }

    #[test]
    fn touchstone_chords_are_composer_only_and_remappable() {
        let chords = b"\x17g\x17v";
        let mut keys = Keys::parse("").unwrap();
        assert_eq!(
            typed(&mut keys, chords, true),
            [KEEP_TOUCHSTONE, LIST_TOUCHSTONES]
        );
        assert_eq!(typed(&mut keys, chords, false), chords.map(Input::Byte));
        let mut keys =
            Keys::parse("Ctrl-W g = list-touchstones\nCtrl-W v = keep-touchstone").unwrap();
        assert_eq!(
            typed(&mut keys, chords, true),
            [LIST_TOUCHSTONES, KEEP_TOUCHSTONE]
        );
    }

    #[test]
    fn touchstone_help_respects_custom_prefixes() {
        let defaults = Keys::parse("").unwrap().keymap();
        assert_eq!(defaults.hint("keep-touchstone"), "Ctrl-W g");
        assert_eq!(defaults.hint("list-touchstones"), "Ctrl-W v");
        let mut keys = Keys::parse("Ctrl-W v r = read\nCtrl-W g = list-touchstones").unwrap();
        assert_eq!(keys.keymap().hint("keep-touchstone"), "Unbound");
        assert_eq!(keys.keymap().hint("list-touchstones"), "Ctrl-W g");
        assert_eq!(
            typed(&mut keys, b"\x17vr", true),
            [Input::Key(Key::F(2), Mods::NONE)]
        );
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
        assert_eq!(keys.chord().as_deref(), None);
    }

    #[test]
    fn prefixes_wait_for_keys_only_and_cannot_leak_into_a_reply() {
        let mut keys = Keys::parse("Ctrl-S a = send\nEnter = queue").unwrap();
        assert!(typed(&mut keys, b"\x13", true).is_empty());
        assert_eq!(keys.chord().as_deref(), Some("Ctrl-S"));
        assert!(!keys.pending());
        assert_eq!(
            typed(&mut keys, b"a\r", false),
            [Input::Byte(b'a'), Input::Byte(13)]
        );
        assert_eq!(keys.chord().as_deref(), None);
        assert!(typed(&mut keys, b"\x13\x1b", true).is_empty());
        assert!(keys.pending());
        assert_eq!(keys.expire(true).next(), None);
        assert_eq!(keys.chord().as_deref(), None);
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
