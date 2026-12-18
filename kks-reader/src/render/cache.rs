//! One active geometry per interactive reader. Public Reader fields remain
//! freely editable outside the exclusive borrow, so identities, pointer
//! equality and content hashes are unnecessary.

use super::{
    Item, Layout, body_rows, current_row, describe_with, frame_with, layout, original, spoken,
};
use crate::reader::{Command, Effect, Now, Reader, Side, View};
use crate::transform::Produced;
use qat_view::{rows::Addressed, screen::CachedScreen};
use std::io::{self, Write};
use std::ops::Deref;

/// Reuse wrapping across commands, playback ticks and paints. Cold layout
/// still covers the whole active document. Only the most recent layout can
/// survive a call and only within the supplied vector capacity budget.
pub struct Display<'a> {
    reader: &'a mut Reader,
    cache: Cache,
}

impl Deref for Display<'_> {
    type Target = Reader;
    fn deref(&self) -> &Reader {
        self.reader
    }
}

impl<'a> Display<'a> {
    /// The limit applies to retained heap storage in bytes. Temporary
    /// layout, the document, audio and output buffers have separate costs.
    pub fn new(reader: &'a mut Reader, limit: usize) -> Self {
        Self {
            reader,
            cache: Cache { limit, entry: None },
        }
    }

    /// Discard the layout before permitting arbitrary changes.
    pub fn edit(&mut self) -> &mut Reader {
        self.cache.entry = None;
        self.reader
    }

    /// Lend columns beside the body to the host. The layout survives unless
    /// the text has to wrap to another width.
    pub fn beside(&mut self, side: Side) {
        let cols = self.body_cols();
        self.reader.side = side;
        if cols != self.body_cols() {
            self.cache.entry = None;
        }
    }

    /// Read the playback clock. The next paint or input resolves its marks.
    pub fn tick(&mut self) {
        self.reader.tick();
    }

    /// Collect the earliest changed sentence across a batch of updates.
    pub fn ingest(&mut self, index: usize, produced: Produced) {
        if let Some(at) = self.reader.ingest_item(index, produced)
            && index == self.active
            && self.view == View::Spoken
            && let Some(entry) = &mut self.cache.entry
        {
            entry.changed = Some(entry.changed.map_or(at, |first| first.min(at)));
        }
    }

    /// Total capacity in bytes of vectors retained by this display.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        self.cache.entry.as_ref().map_or(0, Entry::storage)
    }

    /// Use the same layout for clicks and scrolling as the next paint.
    /// A different width, view or active rendition discards that layout.
    pub fn apply(&mut self, command: Command) -> Effect {
        let key = (self.view, self.active, self.body_cols());
        let effect = self.reader.apply_with(command, &mut self.cache);
        if key != (self.view, self.active, self.body_cols()) {
            self.cache.entry = None;
        }
        self.cache.trim();
        effect
    }

    /// Paint the current view.
    ///
    /// # Errors
    /// Propagates write failures.
    pub fn frame(&mut self, out: &mut impl Write) -> io::Result<()> {
        let result = frame_with(self.reader, &mut Addressed(out), &mut self.cache);
        self.cache.trim();
        result
    }

    /// Stage rows directly. Only an oversized image takes the streaming path.
    ///
    /// # Errors
    /// A device error always propagates, even a short write during publication.
    pub fn present<const CAP: usize, const H: usize>(
        &mut self,
        screen: &mut CachedScreen<CAP, H>,
        out: &mut impl Write,
    ) -> io::Result<()> {
        let height = self.reader.rows;
        let body = 0..body_rows(height);
        if height <= H {
            let mut pending = screen.defer(height, body.clone())?;
            let result = frame_with(self.reader, &mut pending, &mut self.cache);
            if !matches!(&result, Err(e) if e.kind() == io::ErrorKind::WriteZero) {
                self.cache.trim();
                result?;
                return pending.present(out);
            }
        }
        let mut frame = screen.begin_region(out, height, body)?;
        self.frame(&mut frame)?;
        frame.finish()
    }

    /// Trace this frame without wrapping a second time.
    pub fn describe(&mut self) -> String {
        let trace = describe_with(self.reader, &mut self.cache);
        self.cache.trim();
        trace
    }
}

#[derive(Default)]
pub(crate) struct Cache {
    limit: usize,
    entry: Option<Entry>,
}

struct Entry {
    image: Layout,
    mark: (Option<usize>, Option<usize>),
    bytes: usize,
    changed: Option<usize>,
    indexed: bool,
}

fn capacity<T>(v: &Vec<T>) -> usize {
    v.capacity() * size_of::<T>()
}

impl Item {
    fn storage(&self) -> usize {
        capacity(&self.bytes)
            + capacity(&self.toks)
            + capacity(&self.row_src)
            + capacity(&self.highlights)
            + capacity(&self.sentences)
    }
}

impl Cache {
    fn trim(&mut self) {
        if self
            .entry
            .as_ref()
            .is_some_and(|e| e.storage() > self.limit || self.limit == 0)
        {
            self.entry = None;
        }
    }

    pub(super) fn get(&mut self, reader: &Reader, now: &Now) -> &Layout {
        let mark = (now.sentence, now.word);
        if let Some(e) = &mut self.entry {
            if let Some(changed) = e.changed.take() {
                e.rewrap_tail(reader, now, changed);
            }
            if e.mark != mark && !e.refresh(reader, now) {
                self.entry = None;
            }
        }
        let entry = self.entry.get_or_insert_with(|| {
            let image = layout(reader, reader.view, now);
            // Uncached callers use the image just once. Avoid a second pass.
            let bytes = if self.limit == 0 {
                0
            } else {
                image.items.iter().map(Item::storage).sum::<usize>()
            };
            // Only document-order IDs permit direct mark updates. A custom
            // segmenter can even emit the same ID more than once.
            let indexed = self.limit != 0
                && reader.view == View::Original
                && reader
                    .doc
                    .blocks
                    .iter()
                    .enumerate()
                    .all(|(i, b)| b.id.0 as usize == i + 1);
            Entry {
                image,
                indexed,
                mark,
                bytes,
                changed: None,
            }
        });
        entry.mark = mark;
        entry.image.body = body_rows(reader.rows);
        &entry.image
    }
}

impl Entry {
    fn storage(&self) -> usize {
        self.bytes + capacity(&self.image.items) + capacity(&self.image.starts)
    }

    fn group(&self, sentence: usize) -> usize {
        self.image
            .items
            .partition_point(|item| item.sentences.first().is_some_and(|p| p.0 <= sentence))
            .saturating_sub(1)
    }

    // An append can extend the last group. Rewrap from the first affected
    // group's first sentence, retaining every earlier row and token.
    fn rewrap_tail(&mut self, reader: &Reader, now: &Now, changed: usize) {
        let start = self.group(changed);
        let image = &mut self.image;
        let first = image.items[start]
            .sentences
            .first()
            .map_or(0, |pair| pair.0);
        image.current = image.current.filter(|(i, _)| *i < start);
        image.total = image.starts[start];
        image.starts.truncate(start);
        for item in image.items.drain(start..) {
            self.bytes -= item.storage();
        }
        image.extend_spoken(reader, now, first);
        self.bytes += image.items[start..]
            .iter()
            .map(Item::storage)
            .sum::<usize>();
    }

    // Gutter and emphasis have fixed geometry. A changed height would
    // invalidate all following starts, so fail back to cold layout.
    fn replace(&mut self, index: usize, item: Item, lead: usize) -> bool {
        let prior = &mut self.image.items[index];
        if prior.row_src.len() != item.row_src.len() {
            return false;
        }
        if item.marked && self.image.current.is_none_or(|(i, _)| index < i) {
            self.image.current = Some((index, current_row(&item, lead)));
        }
        self.bytes = self.bytes - prior.storage() + item.storage();
        *prior = item;
        true
    }

    fn refresh(&mut self, reader: &Reader, now: &Now) -> bool {
        let old = self.image.current.take().map(|(i, _)| i);
        match reader.view {
            View::Original if reader.doc.available => {
                if !self.indexed {
                    return false;
                }
                let previous = reader
                    .rendition()
                    .and_then(|r| r.sentences.get(self.mark.0?))
                    .map_or(&[][..], |s| s.refs.as_slice());
                for id in previous
                    .iter()
                    .filter(|id| !now.blocks.contains(id))
                    .chain(&now.blocks)
                {
                    let Some(index) = (id.0 as usize).checked_sub(1) else {
                        return false;
                    };
                    let Some(block) = reader.doc.blocks.get(index) else {
                        return false;
                    };
                    let (item, lead) = original(reader, block, now);
                    if !self.replace(index, item, lead) {
                        return false;
                    }
                }
            }
            View::Spoken => {
                let new = now.sentence.map(|s| self.group(s));
                for index in old.filter(|i| Some(*i) != new).into_iter().chain(new) {
                    let first = self.image.items[index].sentences[0].0;
                    if !self.replace(index, spoken(reader, first, now), 0) {
                        return false;
                    }
                }
            }
            View::Original => {}
        }
        true
    }
}
