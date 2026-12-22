//! Empty-composer shortcuts. The deadline reveals the hint, never runs a key.
use super::*;

#[derive(Default)]
pub(super) enum Leader {
    #[default]
    Idle,
    Waiting(Instant),
    Visible,
}

// The same rows drive dispatch, the compact menu and searchable Help.
const CHOICES: &[(u8, &str, &str)] = &[
    (b'a', "Agents", "device"),
    (b'd', "Dictate", "dictate"),
    (b'r', "Read", "read"),
    (b't', "Tools", "fold"),
    (b's', "Split", "split"),
    (b'f', "Find", "picker"),
    (b'b', "Branch", "fork"),
    (b'n', "Notes", "list-touchstones"),
];

pub(super) fn choices(provider: &str) -> &'static [(u8, &'static str, &'static str)] {
    let mut caps = provider.split_whitespace();
    if caps.next() == Some("touchstone") && caps.any(|c| c == "references") {
        CHOICES
    } else {
        // The notes key is ordinary text on hosts without a document browser.
        &CHOICES[..CHOICES.len() - 1]
    }
}

impl Leader {
    pub(super) fn deadline(&self) -> Option<Instant> {
        match self {
            Self::Waiting(at) => Some(*at),
            _ => None,
        }
    }

    pub(super) fn reveal(&mut self, now: Instant) -> bool {
        if self.deadline().is_some_and(|at| now >= at) {
            *self = Self::Visible;
            return true;
        }
        false
    }

    fn columns(w: usize) -> usize {
        (w / 13).clamp(1, 4)
    }

    pub(super) fn height(&self, w: usize, available: usize, provider: &str) -> usize {
        if matches!(self, Self::Visible) {
            available.min(choices(provider).len().div_ceil(Self::columns(w)))
        } else {
            0
        }
    }

    pub(super) fn draw(
        rows: &mut impl RowSink,
        w: usize,
        top: usize,
        height: usize,
        provider: &str,
    ) -> io::Result<()> {
        let choices = choices(provider);
        for (i, group) in choices.chunks(Self::columns(w)).take(height).enumerate() {
            let mut row = rows.writer(top + i)?;
            for &(key, title, _) in group {
                write!(row, "  {TEAL}{}{RESET} {title:<9}", char::from(key))?;
            }
            if group.last() == choices.last() && (group.len() + 1) * 13 <= w {
                write!(row, "  {DIM}Esc close{RESET}")?;
            }
        }
        Ok(())
    }
}

impl View {
    // Only text typed into an empty composer is eligible. In particular,
    // the decoder keeps bracketed paste separate from Input::Byte.
    pub(super) fn leader_key(&mut self, input: Input) -> Option<Input> {
        if matches!(input, Input::Mouse(m) if m.kind == MouseKind::Motion && m.button == Button::None)
        {
            return Some(input);
        }
        let pending = !matches!(std::mem::take(&mut self.leader), Leader::Idle);
        let draft = &self.drafts[&self.slot];
        if self.output.is_some() || !draft.text.is_empty() || draft.listening() {
            return Some(input);
        }
        if pending && matches!(input, Input::Key(Key::Escape, _)) {
            return None;
        }
        let Input::Byte(byte @ (32..=126 | 128..=255)) = input else {
            return Some(input);
        };
        let Some(prefix) = self.keymap.leader() else {
            return Some(input);
        };
        if !pending {
            if byte != prefix {
                return Some(input);
            }
            self.leader = Leader::Waiting(Instant::now() + Duration::from_millis(300));
            return None;
        }
        if byte == prefix {
            return Some(input);
        }
        match choices(&self.provider)
            .iter()
            .find(|&&(key, _, _)| key == byte)
        {
            Some((_, _, "device")) => {
                self.palette = palette::Palette::field(self, "device");
                None
            }
            Some((_, _, "fork"))
                if self.provider.split_whitespace().next() == Some("touchstone")
                    && !self
                        .provider
                        .split_whitespace()
                        .any(|c| matches!(c, "fork" | "timeline")) =>
            {
                self.notice =
                    "Branch unavailable · this Longhand host lacks timeline support".into();
                None
            }
            Some((_, _, name)) => bindings::action(name),
            None => {
                // An unrecognised printable pair is ordinary draft text.
                self.drafts
                    .get_mut(&self.slot)
                    .unwrap()
                    .edit(Input::Byte(prefix));
                Some(input)
            }
        }
    }
}
