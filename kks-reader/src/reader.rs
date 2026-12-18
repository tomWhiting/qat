//! The reader's state and commands. No terminal, no threads, no I/O: a host
//! feeds commands and produced audio in, and asks what to show.
//!
//! Three things are kept apart. The document and its renditions say what
//! exists. The clock says where playback is. Each view keeps its own place.
//! Switching views changes only which view is shown.

use crate::clock::PlaybackClock;
use crate::document::{BlockId, Document};
use crate::render::{self, Scroll};
use crate::rendition::{Rendition, Sentence, State};
use crate::transform::Produced;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Original,
    Spoken,
}

impl View {
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Original => Self::Spoken,
            Self::Spoken => Self::Original,
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Spoken => "spoken",
        }
    }
}

pub use qat_view::viewport::Anchor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewState {
    /// Following the voice. Otherwise the view stays at `anchor`.
    pub follow: bool,
    pub anchor: Anchor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    TogglePause,
    ToggleView,
    ToggleWord,
    Follow,
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    /// One notch of a mouse wheel.
    WheelUp,
    WheelDown,
    Top,
    Bottom,
    PreviousSentence,
    NextSentence,
    ReplaySentence,
    Restart,
    ScrubBack,
    ScrubForward,
    NextRendition,
    Save,
    Help,
    Quit,
    Resize {
        rows: usize,
        cols: usize,
    },
    /// One-based screen cell.
    Click {
        row: usize,
        col: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Save,
    Quit,
}

/// What is being heard at the last clock reading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub pos_ms: u64,
    pub sentence: Option<usize>,
    pub word: Option<usize>,
    pub word_text: String,
    /// False when the word time is an estimate.
    pub exact: bool,
    /// Source blocks the sentence is verified to come from. Empty when
    /// unaligned or unmapped: never guessed.
    pub blocks: Vec<BlockId>,
}

pub const SCRUB_MS: u64 = 5000;
/// The view state of a place that follows the voice.
const FOLLOW: ViewState = ViewState {
    follow: true,
    anchor: Anchor { item: 0, offset: 0 },
};
/// Rows moved by one notch of the wheel.
pub const WHEEL_ROWS: i64 = 3;

/// Columns at the left of the body lent to the host. The info and status
/// rows keep the full width, so the scrub bar never moves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    pub cols: usize,
    /// One row per body row, each exactly `cols` cells of trusted text
    /// with self-contained SGR styles.
    pub rows: Vec<Vec<u8>>,
}

pub struct Reader {
    pub doc: Document,
    pub renditions: Vec<Rendition>,
    pub active: usize,
    clock: Box<dyn PlaybackClock>,
    pub view: View,
    pub views: [ViewState; 2],
    pub rows: usize,
    pub cols: usize,
    /// Set it through `render::Display::beside` while a layout is cached.
    pub side: Side,
    /// Last position the player reported.
    pub pos_ms: u64,
    /// Furthest position heard, per rendition.
    pub played_ms: Vec<u64>,
    /// The Spoken view of each rendition while another is active: a held
    /// place stays held when its rendition returns.
    #[expect(
        clippy::disallowed_types,
        reason = "one view state per rendition, grown only with renditions"
    )]
    spoken: Vec<ViewState>,
    pub positions: Vec<u64>,
    pub help: bool,
    /// Invert the current word in addition to marking its section.
    pub emphasize_word: bool,
    pub message: String,
    /// Stage and reason of the first failure.
    pub failure: Option<(String, String)>,
    player_lost: bool,
    fed: usize,
}

impl Reader {
    #[must_use]
    pub fn new(doc: Document, clock: Box<dyn PlaybackClock>, rows: usize, cols: usize) -> Self {
        Self {
            doc,
            renditions: Vec::new(),
            active: 0,
            clock,
            view: View::Spoken,
            views: [FOLLOW; 2],
            rows,
            cols,
            side: Side::default(),
            pos_ms: 0,
            played_ms: Vec::new(),
            spoken: Default::default(),
            positions: Vec::new(),
            help: false,
            emphasize_word: true,
            message: String::new(),
            failure: None,
            player_lost: false,
            fed: 0,
        }
    }

    /// Whether the host has borrowed the whole body.
    #[must_use]
    pub const fn covered(&self) -> bool {
        self.side.cols >= self.cols && self.side.cols > 0
    }

    /// Columns the text is laid out in. A covered body keeps its layout,
    /// so uncovering it returns to the same rows.
    #[must_use]
    pub const fn body_cols(&self) -> usize {
        if self.covered() {
            self.cols
        } else {
            self.cols - self.side.cols
        }
    }

    /// Add a rendition and make it the one being heard.
    pub fn begin(&mut self, rendition: Rendition) -> usize {
        self.renditions.push(rendition);
        self.played_ms.push(0);
        self.positions.push(0);
        self.spoken.push(FOLLOW);
        let index = self.renditions.len() - 1;
        self.activate(index, 0);
        index
    }

    /// Attach renditions that already exist, as when reopening.
    pub fn restore(&mut self, renditions: Vec<Rendition>, active: usize, positions: Vec<u64>) {
        self.played_ms = positions.clone();
        self.positions = positions;
        self.renditions = renditions;
        self.positions.resize(self.renditions.len(), 0);
        self.played_ms.resize(self.renditions.len(), 0);
        self.spoken.clear();
        self.spoken.resize(self.renditions.len(), FOLLOW);
        // Saved places start following; nothing carries over from before.
        self.views = [FOLLOW; 2];
        if !self.renditions.is_empty() {
            let index = active.min(self.renditions.len() - 1);
            self.pause(true);
            self.activate(index, self.positions[index]);
        }
    }

    fn activate(&mut self, index: usize, pos_ms: u64) {
        if self.fed > 0 {
            // The player still holds another rendition's audio.
            self.clock.close();
        }
        // Keep the leaving rendition's Spoken place and bring back the
        // arriving one's. A rendition never seen yet follows its voice.
        let spoken = View::Spoken.index();
        if let Some(saved) = self.spoken.get_mut(self.active) {
            *saved = self.views[spoken];
        }
        self.active = index;
        self.fed = 0;
        self.views[spoken] = self.spoken.get(index).copied().unwrap_or(FOLLOW);
        self.sync();
        self.seek(pos_ms);
    }

    #[must_use]
    pub fn rendition(&self) -> Option<&Rendition> {
        self.renditions.get(self.active)
    }

    #[must_use]
    pub fn generated_ms(&self) -> u64 {
        self.rendition().map_or(0, Rendition::generated_ms)
    }

    #[must_use]
    pub fn paused(&self) -> bool {
        self.player_lost || self.clock.paused()
    }

    #[must_use]
    pub fn simulated(&self) -> bool {
        self.clock.simulated()
    }

    #[must_use]
    pub fn clock_name(&self) -> String {
        self.clock.name()
    }

    /// Stop any owned player before the host exits.
    pub fn close(&mut self) {
        self.clock.close();
    }

    /// Take one step of a production run for rendition `index`.
    pub fn ingest(&mut self, index: usize, produced: Produced) {
        self.ingest_item(index, produced);
    }

    // Report the sentence actually changed. Spoken messages fill pending
    // sentences in order regardless of the producer's index hint.
    pub(crate) fn ingest_item(&mut self, index: usize, produced: Produced) -> Option<usize> {
        let rendition = self.renditions.get_mut(index)?;
        let mut changed = None;
        match produced {
            Produced::Pending(line) => {
                changed = Some(rendition.sentences.len());
                rendition.sentences.push(Sentence {
                    text: line.text,
                    refs: line.refs,
                    flags: line.flags,
                    source: line.source,
                    timing: None,
                });
            }
            Produced::Spoken(_, spoken) => {
                if let Some(next) = rendition.sentences.iter().position(|s| s.timing.is_none()) {
                    changed = Some(next);
                    rendition.set_spoken(next, spoken);
                }
            }
            Produced::Done(outcome) => {
                rendition.flags.extend(outcome.flags);
                rendition.state = if outcome.complete {
                    State::Complete
                } else {
                    State::Interrupted("the reply stopped before it finished".into())
                };
            }
            Produced::Failed { stage, reason } => {
                rendition.state = State::Failed {
                    stage: stage.into(),
                    reason: reason.clone(),
                };
                self.failure.get_or_insert((stage.into(), reason));
            }
        }
        if index == self.active {
            self.sync();
        }
        changed
    }

    /// Tell the player how much audio exists and hand over the new part.
    fn sync(&mut self) {
        let Some(rendition) = self.renditions.get(self.active) else {
            self.clock.set_limit_ms(0);
            return;
        };
        self.clock.set_limit_ms(rendition.generated_ms());
        if rendition.pcm.len() > self.fed && !self.player_lost {
            let header = (self.fed == 0)
                .then(|| rendition.format.map(|f| f.file(&[])))
                .flatten();
            let fed = self
                .clock
                .feed(header.as_deref(), &rendition.pcm[self.fed..]);
            self.fed = rendition.pcm.len();
            if let Err(reason) = fed {
                self.lose(reason);
            }
        }
    }

    fn lose(&mut self, reason: String) {
        self.player_lost = true;
        self.failure.get_or_insert(("player".into(), reason));
    }

    /// Read the clock. After a lost player the position stays where it was.
    pub fn tick(&mut self) {
        if self.player_lost {
            return;
        }
        match self.clock.position_ms() {
            Ok(pos) => {
                self.pos_ms = pos;
                if let Some(played) = self.played_ms.get_mut(self.active) {
                    *played = (*played).max(pos);
                }
                if let Some(saved) = self.positions.get_mut(self.active) {
                    *saved = pos;
                }
            }
            Err(reason) => self.lose(reason),
        }
    }

    /// Seek within the audio already generated for the active rendition.
    pub fn seek(&mut self, ms: u64) {
        if self.player_lost {
            return;
        }
        let target = ms.min(self.generated_ms());
        match self.clock.seek_ms(target) {
            Ok(()) => self.tick(),
            Err(reason) => self.lose(reason),
        }
    }

    fn pause(&mut self, paused: bool) {
        if self.player_lost {
            return;
        }
        if let Err(reason) = self.clock.set_paused(paused) {
            self.lose(reason);
        }
    }

    #[must_use]
    pub fn now(&self) -> Now {
        let mut now = Now {
            pos_ms: self.pos_ms,
            ..Now::default()
        };
        let Some(rendition) = self.rendition() else {
            return now;
        };
        let Some(index) = rendition.sentence_at(self.pos_ms) else {
            return now;
        };
        let sentence = &rendition.sentences[index];
        now.sentence = Some(index);
        now.blocks.clone_from(&sentence.refs);
        if let Some(timing) = &sentence.timing {
            now.exact = timing.exact_words;
            now.word = rendition.word_at(index, self.pos_ms);
            if let Some(word) = now.word.and_then(|w| timing.words.get(w)) {
                now.word_text = sentence.text[word.range.clone()].to_owned();
            }
        }
        now
    }

    /// Milliseconds until the display next changes by itself. None while
    /// nothing is moving, so a host can block.
    #[must_use]
    pub fn next_deadline_ms(&self) -> Option<u64> {
        if self.paused() || self.pos_ms >= self.generated_ms() {
            return None;
        }
        let rendition = self.rendition()?;
        let pos = self.pos_ms;
        let mut next = (pos / 1000 + 1) * 1000;
        if let Some(timing) = rendition
            .sentence_at(pos)
            .and_then(|i| rendition.sentences[i].timing.as_ref())
        {
            next = next.min(timing.end_ms);
            if let Some(word) = timing.words.iter().find(|w| w.start_ms > pos) {
                next = next.min(word.start_ms);
            }
        }
        Some(next.saturating_sub(pos).max(5))
    }

    fn sentence_start(&self, index: usize) -> Option<u64> {
        self.rendition()?
            .sentences
            .get(index)?
            .timing
            .as_ref()
            .map(|t| t.start_ms)
    }

    pub fn apply(&mut self, command: Command) -> Effect {
        self.apply_with(command, &mut render::Cache::default())
    }

    pub(crate) fn apply_with(&mut self, command: Command, cache: &mut render::Cache) -> Effect {
        self.tick();
        self.message.clear();
        let current = || self.rendition()?.sentence_at(self.pos_ms);
        match command {
            Command::Quit => return Effect::Quit,
            Command::Save => return Effect::Save,
            Command::Help => self.help = !self.help,
            // Nothing but the shown view changes: no seek, no pause.
            Command::ToggleView => self.view = self.view.other(),
            Command::ToggleWord => self.emphasize_word = !self.emphasize_word,
            Command::Follow => self.views[self.view.index()].follow = true,
            Command::TogglePause => {
                let paused = self.clock.paused();
                self.pause(!paused);
            }
            Command::LineUp => render::scroll_with(self, Scroll::Lines(-1), cache),
            Command::LineDown => render::scroll_with(self, Scroll::Lines(1), cache),
            Command::PageUp => render::scroll_with(self, Scroll::Pages(-1), cache),
            Command::PageDown => render::scroll_with(self, Scroll::Pages(1), cache),
            Command::WheelUp => render::scroll_with(self, Scroll::Lines(-WHEEL_ROWS), cache),
            Command::WheelDown => render::scroll_with(self, Scroll::Lines(WHEEL_ROWS), cache),
            Command::Top => render::scroll_with(self, Scroll::Top, cache),
            Command::Bottom => render::scroll_with(self, Scroll::Bottom, cache),
            Command::Restart => self.seek(0),
            Command::ScrubBack => self.seek(self.pos_ms.saturating_sub(SCRUB_MS)),
            Command::ScrubForward => self.seek(self.pos_ms + SCRUB_MS),
            Command::ReplaySentence => {
                if let Some(start) = current().and_then(|i| self.sentence_start(i)) {
                    self.seek(start);
                }
            }
            Command::PreviousSentence => {
                if let Some(start) = current()
                    .and_then(|i| i.checked_sub(1))
                    .and_then(|i| self.sentence_start(i))
                {
                    self.seek(start);
                } else {
                    self.seek(0);
                }
            }
            Command::NextSentence => {
                if let Some(start) = current().and_then(|i| self.sentence_start(i + 1)) {
                    self.seek(start);
                }
            }
            Command::NextRendition => {
                if self.renditions.len() > 1 {
                    let next = (self.active + 1) % self.renditions.len();
                    self.activate(next, self.positions[next]);
                }
            }
            Command::Resize { rows, cols } => {
                self.rows = rows;
                self.cols = cols;
            }
            Command::Click { row, col } => {
                if let Some(ms) = render::hit_with(self, row, col, cache) {
                    self.seek(ms);
                }
            }
        }
        self.tick();
        Effect::None
    }
}
