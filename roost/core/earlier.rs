//! Entries that leave a conversation's window go to one file when their
//! backend will not send them again. They are read from it by position,
//! the way an item's own file is, so nothing is held for them.
//!
//! The file is the conversation's earlier entries, oldest first. A record
//! is `N STATE HEADER TEXT N`. Both `N` are the same four-byte little-endian
//! count of the bytes between them, so a reader steps through the file in
//! either direction from any record end. `STATE` is one byte, a space, or
//! `x` once a later entry in the conversation has taken the record's place.
//! That byte is the only one ever rewritten. `HEADER` is one line of
//! `observed id kind turn key form` separated by tabs. `TEXT` is the
//! entry's text as it was held, which for the form `C` was cut at the item
//! limit, or for the form `F` the range and path of the file a backend
//! keeps it in.
//!
//! The room that writes the file tells its readers how long it is. A
//! reader looks no further than the length it was last told, so it never
//! meets a record that is still being written, and every piece it reads
//! says which length that was.
//!
//! An entry can change for as long as its turn runs, so the room must find
//! the record of one that has left. A second file beside the first says
//! where, by a hash of the entry's turn and key, and nothing is held for
//! it either. See [`Keys`].
//!
//! Nothing is synced. The files live as long as their host does and are
//! not a record of the conversation: the backend has that.
use crate::source::Source;
use std::{
    fs::File,
    io,
    ops::Range,
    os::unix::fs::{FileExt, OpenOptionsExt},
    sync::Arc,
};

/// The most a reader takes in one piece when it has no reason to ask for
/// less. A piece always holds at least one record.
pub const PIECE: usize = 16 * 1024;
/// A record longer than any entry can be is damage, not an entry.
const RECORD: u64 = crate::model::PROMPT as u64 + 8 * 1024;
const KEPT: u8 = b' ';
const REPLACED: u8 = b'x';

thread_local! {
    static READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many bytes of earlier entries this thread has read, so that a test
/// or a measurement can say what one request cost.
pub fn read() -> u64 {
    READ.with(|read| read.get())
}

fn damaged() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "the file of earlier entries is damaged",
    )
}

/// One earlier entry and where its record is.
#[derive(Debug)]
#[expect(clippy::disallowed_types, reason = "one entry within its item limit")]
pub struct Row {
    pub at: Range<u64>,
    pub observed: u64,
    pub id: u64,
    pub kind: String,
    pub turn: String,
    pub key: String,
    /// Empty when `source` says where the text is.
    pub text: String,
    /// The text was cut at the item limit.
    pub clipped: bool,
    pub source: Option<Source>,
}

/// Some neighbouring entries, oldest first, and the stretch of the file
/// that was looked at for them. A record that was replaced is within the
/// stretch and not among the entries.
#[derive(Debug)]
#[expect(
    clippy::disallowed_types,
    reason = "one piece of at most PIECE bytes or one record"
)]
pub struct Piece {
    pub rows: Vec<Row>,
    pub at: Range<u64>,
    /// How long the file was said to be when this was read.
    pub len: u64,
}

/// Where the records of entries that can still change are: a table of
/// `hash place` pairs of eight bytes each, in a file. A pair is put at the
/// first free slot from the one its hash names, so it is found by reading
/// from there to the first free slot. The table is a run of levels, each
/// four times the last. A level takes pairs until it is half full and then
/// the next is begun, so no pair ever moves. A slot of zeros is free.
struct Keys {
    file: File,
    /// How many levels have been begun and how many pairs the last holds.
    levels: u32,
    used: u64,
    /// The file's length. What lies past it was never written.
    len: u64,
}

const SLOT: u64 = 16;
const FIRST: u64 = 1 << 16;

fn key(turn: &str, key: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (turn, key).hash(&mut hasher);
    hasher.finish().max(1)
}

impl Keys {
    /// How many slots a level has and where it starts in the file.
    fn level(n: u32) -> (u64, u64) {
        let slots = FIRST << (2 * n);
        // The levels before it hold FIRST * (4^n - 1) / 3 slots.
        (slots, (slots - FIRST) / 3 * SLOT)
    }
    /// Walk the slots of one level from the one `hash` names. `each` is
    /// given a slot's place in the file and its pair and says when to stop.
    fn walk(
        &self,
        level: u32,
        hash: u64,
        mut each: impl FnMut(u64, u64, u64) -> bool,
    ) -> io::Result<()> {
        let (slots, start) = Self::level(level);
        let mut slot = hash % slots;
        let mut block = [0; 8 * SLOT as usize];
        for _ in 0..slots.div_ceil(8) {
            let take = (slots - slot).min(8);
            let block = &mut block[..(take * SLOT) as usize];
            let at = start + slot * SLOT;
            block.fill(0);
            let held = (self.len.saturating_sub(at) as usize).min(block.len());
            self.file.read_exact_at(&mut block[..held], at)?;
            for (n, pair) in block.as_chunks::<{ SLOT as usize }>().0.iter().enumerate() {
                let found = u64::from_le_bytes(pair[..8].try_into().unwrap());
                let place = u64::from_le_bytes(pair[8..].try_into().unwrap());
                if each(at + n as u64 * SLOT, found, place) {
                    return Ok(());
                }
            }
            slot = (slot + take) % slots;
        }
        Err(damaged())
    }
    fn insert(&mut self, hash: u64, place: u64) -> io::Result<()> {
        if self.levels == 0 || self.used >= Self::level(self.levels - 1).0 / 2 {
            (self.levels, self.used) = (self.levels + 1, 0);
        }
        let mut free = 0;
        self.walk(self.levels - 1, hash, |at, found, _| {
            free = at;
            found == 0
        })?;
        let mut pair = [0; SLOT as usize];
        pair[..8].copy_from_slice(&hash.to_le_bytes());
        pair[8..].copy_from_slice(&place.to_le_bytes());
        self.file.write_all_at(&pair, free)?;
        self.used += 1;
        self.len = self.len.max(free + SLOT);
        Ok(())
    }
    /// Every place recorded for `hash`, newest level first.
    fn places(&self, hash: u64, mut each: impl FnMut(u64) -> bool) -> io::Result<()> {
        let mut stop = false;
        for level in (0..self.levels).rev() {
            self.walk(level, hash, |_, found, place| {
                stop = found == hash && each(place);
                stop || found == 0
            })?;
            if stop {
                break;
            }
        }
        Ok(())
    }
}

/// The writing end, held by the room whose entries these are. The files
/// are made on the first write and removed with the room.
#[expect(clippy::disallowed_types, reason = "one path shared with readers")]
pub struct Log {
    path: Arc<str>,
    file: Option<File>,
    keys: Option<Keys>,
    len: u64,
    /// Records written and not since replaced.
    count: u64,
    /// How many records a later entry has replaced.
    replaced: u64,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one record within the item limit, written and released"
)]
impl Log {
    /// `path` is private to the host: a file it alone names, in a
    /// directory only its user can enter.
    pub fn at(path: &str) -> Option<Self> {
        crate::source::valid(path, 0, 0).then(|| Self {
            path: path.into(),
            file: None,
            keys: None,
            len: 0,
            count: 0,
            replaced: 0,
        })
    }
    pub fn count(&self) -> u64 {
        self.count
    }
    pub fn replaced(&self) -> u64 {
        self.replaced
    }
    /// What a reader needs: the path and how much of it is written.
    pub fn earlier(&self) -> Earlier {
        Earlier {
            path: self.path.clone(),
            len: self.len,
        }
    }
    /// Write one entry after the last and return where its record starts.
    /// A failure leaves the file as it was and the entry with its caller.
    #[expect(clippy::too_many_arguments, reason = "the fields of one entry")]
    pub fn append(
        &mut self,
        observed: u64,
        id: u64,
        kind: &str,
        turn: &str,
        key: &str,
        text: &str,
        clipped: bool,
        source: Option<&Source>,
    ) -> io::Result<u64> {
        if self.file.is_none() {
            self.file = Some(Self::create(&self.path)?);
            self.len = 0;
        }
        let token = crate::wire::token;
        let mut record = vec![0; 4];
        record.push(KEPT);
        record.extend_from_slice(
            format!(
                "{observed}\t{id}\t{}\t{}\t{}\t{}\n",
                token(kind),
                token(turn),
                token(key),
                match source {
                    Some(_) => 'F',
                    None if clipped => 'C',
                    None => 'T',
                }
            )
            .as_bytes(),
        );
        match source {
            Some(source) => record.extend_from_slice(
                format!(
                    "{}\t{}\t{}",
                    source.item.start, source.item.end, source.path
                )
                .as_bytes(),
            ),
            None => record.extend_from_slice(text.as_bytes()),
        }
        let n = (record.len() - 4) as u64;
        if n > RECORD {
            return Err(damaged());
        }
        record[..4].copy_from_slice(&(n as u32).to_le_bytes());
        record.extend_from_slice(&(n as u32).to_le_bytes());
        let at = self.len;
        self.file.as_ref().unwrap().write_all_at(&record, at)?;
        self.len += record.len() as u64;
        self.count += 1;
        Ok(at)
    }
    /// A new file that only its user can read. A file that is already
    /// there is not this conversation's and is never written over: the
    /// host removes what an earlier one left before any room writes.
    fn create(path: &str) -> io::Result<File> {
        File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }
    /// Remove the file at `path` if it is still the one that was opened.
    /// Its directory may have been moved since, and whatever is under the
    /// name now is then someone else's. No link is followed to find out.
    fn remove(file: &File, path: &str) {
        use std::os::unix::fs::MetadataExt;
        let same = file.metadata().is_ok_and(|open| {
            std::fs::symlink_metadata(path).is_ok_and(|named| {
                named.is_file() && (named.dev(), named.ino()) == (open.dev(), open.ino())
            })
        });
        if same {
            let _ = std::fs::remove_file(path);
        }
    }
    fn keys_path(&self) -> String {
        format!("{}.keys", self.path)
    }
    /// Remember that the next record written is the entry `turn` and `key`
    /// name, so that [`Log::changing`] finds it. Called before `append`
    /// for an entry whose turn still runs.
    pub fn expect(&mut self, turn: &str, name: &str) -> io::Result<()> {
        if self.keys.is_none() {
            self.keys = Some(Keys {
                file: Self::create(&self.keys_path())?,
                levels: 0,
                used: 0,
                len: 0,
            });
        }
        let at = if self.file.is_some() { self.len } else { 0 };
        self.keys.as_mut().unwrap().insert(key(turn, name), at)
    }
    /// The record of the entry `turn` and `key` name, if one was expected
    /// and written and no later entry has replaced it.
    pub fn changing(&self, turn: &str, name: &str) -> io::Result<Option<Row>> {
        let (Some(keys), true) = (&self.keys, self.file.is_some()) else {
            return Ok(None);
        };
        let earlier = self.earlier();
        let (mut row, mut failed) = (None, None);
        keys.places(key(turn, name), |at| {
            match earlier.row(at) {
                Ok(found) => row = found.filter(|row| row.turn == turn && row.key == name),
                // A place expected and never written names no record.
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {}
                Err(error) => failed = Some(error),
            }
            row.is_some() || failed.is_some()
        })?;
        failed.map_or(Ok(row), Err)
    }
    /// No turn that has records here still runs, so none will be looked
    /// for again.
    pub fn settled(&mut self) {
        if let Some(keys) = &mut self.keys
            && keys.file.set_len(0).is_ok()
        {
            (keys.levels, keys.used, keys.len) = (0, 0, 0);
        }
    }
    /// Say that a later entry has taken the place of the record at `at`.
    /// Readers pass over it from now on.
    pub fn replace(&mut self, at: u64) -> io::Result<()> {
        let file = self.file.as_ref().ok_or_else(damaged)?;
        if at + 8 >= self.len {
            return Err(damaged());
        }
        file.write_all_at(&[REPLACED], at + 4)?;
        self.count = self.count.saturating_sub(1);
        self.replaced += 1;
        Ok(())
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        if let Some(file) = &self.file {
            Self::remove(file, &self.path);
        }
        if let Some(keys) = &self.keys {
            Self::remove(&keys.file, &self.keys_path());
        }
    }
}

/// The reading end: a path and the length that was written when the host
/// last said. A reader never looks past that length.
#[derive(Clone, Debug, PartialEq)]
#[expect(clippy::disallowed_types, reason = "one path shared with the host")]
pub struct Earlier {
    pub path: Arc<str>,
    pub len: u64,
}

impl Eq for Earlier {}

fn count(bytes: &[u8]) -> u64 {
    u64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// One record where it lies in the block that was read. Nothing of it is
/// copied until a caller asks for the entry.
pub struct Seen<'a> {
    pub at: Range<u64>,
    pub observed: u64,
    pub id: u64,
    pub kind: &'a str,
    pub turn: &'a str,
    pub key: &'a str,
    /// The text was cut at the item limit.
    pub clipped: bool,
    /// The record says where the text is, and `text` holds that.
    filed: bool,
    text: &'a [u8],
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "one entry within its item limit"
)]
impl<'a> Seen<'a> {
    /// The entry's text. Empty when a file holds it.
    pub fn text(&self) -> std::borrow::Cow<'a, str> {
        if self.filed {
            return "".into();
        }
        String::from_utf8_lossy(self.text)
    }
    /// Where the text is when a file holds it.
    pub fn source(&self) -> io::Result<Option<Source>> {
        if !self.filed {
            return Ok(None);
        }
        let text = std::str::from_utf8(self.text).map_err(|_| damaged())?;
        let mut parts = text.splitn(3, '\t');
        let mut number = || parts.next()?.parse::<u64>().ok();
        let (start, end) = (number().ok_or_else(damaged)?, number().ok_or_else(damaged)?);
        let path = parts.next().ok_or_else(damaged)?;
        if !crate::source::valid(path, start, end) {
            return Err(damaged());
        }
        Ok(Some(Source {
            path: path.into(),
            page: start..end,
            item: start..end,
        }))
    }
    /// The entry, with its text only when `text` asks for it.
    pub fn row(&self, text: bool) -> io::Result<Row> {
        Ok(Row {
            at: self.at.clone(),
            observed: self.observed,
            id: self.id,
            kind: self.kind.to_owned(),
            turn: self.turn.to_owned(),
            key: self.key.to_owned(),
            text: if text {
                self.text().into_owned()
            } else {
                String::new()
            },
            clipped: self.clipped,
            source: self.source()?,
        })
    }
}

/// Look at one whole record that starts at `at`. `None` for one that a
/// later entry replaced.
fn seen(record: &[u8], at: u64) -> io::Result<Option<Seen<'_>>> {
    let n = record.len();
    if n < 9 || count(record) != (n - 8) as u64 || count(&record[n - 4..]) != (n - 8) as u64 {
        return Err(damaged());
    }
    if record[4] == REPLACED {
        return Ok(None);
    }
    let payload = &record[5..n - 4];
    let line = payload
        .iter()
        .position(|b| *b == b'\n')
        .ok_or_else(damaged)?;
    let header = std::str::from_utf8(&payload[..line]).map_err(|_| damaged())?;
    let mut fields = header.split('\t');
    let mut field = || fields.next().ok_or_else(damaged);
    let observed = field()?.parse().map_err(|_| damaged())?;
    let id = field()?.parse().map_err(|_| damaged())?;
    let (kind, turn, key) = (field()?, field()?, field()?);
    let form = field()?;
    if !matches!(form, "T" | "C" | "F") {
        return Err(damaged());
    }
    let seen = Seen {
        at: at..at + n as u64,
        observed,
        id,
        kind,
        turn,
        key,
        clipped: form == "C",
        filed: form == "F",
        text: &payload[line + 1..],
    };
    // A record that names a file must name one that can be read.
    seen.source()?;
    Ok(Some(seen))
}

/// How much of the file one read takes. It is on the stack, so walking a
/// file of any length holds nothing. A longer record is read alone.
const BLOCK: usize = PIECE;

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one piece of at most PIECE bytes or one record, read and released"
)]
impl Earlier {
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn fill(&self, file: &File, block: &mut [u8], from: u64) -> io::Result<()> {
        file.read_exact_at(block, from)?;
        READ.with(|read| read.set(read.get() + block.len() as u64));
        Ok(())
    }

    /// A record too long for the block, read alone.
    fn bytes(&self, file: &File, range: Range<u64>) -> io::Result<Vec<u8>> {
        let mut block = vec![0; (range.end - range.start) as usize];
        self.fill(file, &mut block, range.start)?;
        Ok(block)
    }

    /// Where the record that ends at `end` starts.
    fn start(&self, file: &File, end: u64) -> io::Result<u64> {
        if end < 9 || end > self.len {
            return Err(damaged());
        }
        let n = count(&self.bytes(file, end - 4..end)?);
        end.checked_sub(n + 8)
            .filter(|_| n <= RECORD)
            .ok_or_else(damaged)
    }

    /// Where the record that starts at `start` ends.
    fn end(&self, file: &File, start: u64) -> io::Result<u64> {
        if start + 9 > self.len {
            return Err(damaged());
        }
        let n = count(&self.bytes(file, start..start + 4)?);
        Some(start + n + 8)
            .filter(|end| n <= RECORD && *end <= self.len)
            .ok_or_else(damaged)
    }

    /// Walk back from `end` over the records that lie whole within
    /// `budget` bytes before it, newest first, and over one record at
    /// least. A replaced record is passed over. `each` says whether to go
    /// on. The walk returns where the oldest record it passed starts.
    pub(crate) fn back(
        &self,
        end: u64,
        budget: usize,
        mut each: impl FnMut(Seen<'_>) -> io::Result<bool>,
    ) -> io::Result<u64> {
        let end = end.min(self.len);
        if end == 0 {
            return Ok(0);
        }
        let (file, _) = crate::source::open(&self.path)?;
        let floor = end.saturating_sub(budget as u64);
        let mut block = [0; BLOCK];
        let mut at = end;
        while at > floor {
            let from = at.saturating_sub(BLOCK as u64).max(floor);
            let held = &mut block[..(at - from) as usize];
            self.fill(&file, held, from)?;
            let top = at;
            while at > from {
                let start = match ((at - from) as usize).checked_sub(4) {
                    Some(tail) => {
                        let n = count(&held[tail..]);
                        let start = at.checked_sub(n + 8).filter(|_| n <= RECORD);
                        start.ok_or_else(damaged)?
                    }
                    None => 0,
                };
                if start < from {
                    // The record starts before this block. Past the floor
                    // it is the next walk's, unless it is the only one.
                    if from == floor && at < end {
                        return Ok(at);
                    }
                    break;
                }
                let record = &held[(start - from) as usize..(at - from) as usize];
                at = start;
                if let Some(seen) = seen(record, start)?
                    && !each(seen)?
                {
                    return Ok(at);
                }
            }
            if at == top {
                // The record that ends here starts before this block.
                let start = self.start(&file, at)?;
                if start < floor && at < end {
                    break;
                }
                let record = self.bytes(&file, start..at)?;
                at = start;
                if let Some(seen) = seen(&record, start)?
                    && !each(seen)?
                {
                    break;
                }
            }
        }
        Ok(at)
    }

    /// Walk on from `start` over the records that lie whole within
    /// `budget` bytes after it, oldest first, and over one record at
    /// least. The walk returns where the newest record it passed ends.
    fn forth(
        &self,
        start: u64,
        budget: usize,
        mut each: impl FnMut(Seen<'_>) -> io::Result<bool>,
    ) -> io::Result<u64> {
        if start >= self.len {
            return Ok(self.len);
        }
        let (file, _) = crate::source::open(&self.path)?;
        let roof = self.len.min(start.saturating_add(budget as u64));
        let mut block = [0; BLOCK];
        let mut at = start;
        while at < roof {
            let to = roof.min(at + BLOCK as u64);
            let held = &mut block[..(to - at) as usize];
            self.fill(&file, held, at)?;
            let base = at;
            while at < to {
                let end = if at + 4 <= to {
                    let n = count(&held[(at - base) as usize..]);
                    if n > RECORD || at + n + 8 > self.len {
                        return Err(damaged());
                    }
                    at + n + 8
                } else {
                    u64::MAX
                };
                if end > to {
                    // The record ends after this block. Past the roof it
                    // is the next walk's, unless it is the only one.
                    if to == roof && at > start {
                        return Ok(at);
                    }
                    break;
                }
                let record = &held[(at - base) as usize..(end - base) as usize];
                let from = at;
                at = end;
                if let Some(seen) = seen(record, from)?
                    && !each(seen)?
                {
                    return Ok(at);
                }
            }
            if at == base {
                // The record that starts here ends after this block.
                let end = self.end(&file, at)?;
                if end > roof && at > start {
                    break;
                }
                let record = self.bytes(&file, at..end)?;
                let from = at;
                at = end;
                if let Some(seen) = seen(&record, from)?
                    && !each(seen)?
                {
                    break;
                }
            }
        }
        Ok(at)
    }

    /// The entries whose records end at or before `end`: as many as fit
    /// in about `budget` bytes, and at least one record is looked at. The
    /// piece starts at zero once it holds the oldest entry.
    pub fn before(&self, end: u64, budget: usize) -> io::Result<Piece> {
        let end = end.min(self.len);
        let mut rows = Vec::new();
        let start = self.back(end, budget, |seen| {
            rows.push(seen.row(true)?);
            Ok(true)
        })?;
        rows.reverse();
        Ok(self.piece(rows, start..end))
    }

    fn piece(&self, rows: Vec<Row>, at: Range<u64>) -> Piece {
        Piece {
            rows,
            at,
            len: self.len,
        }
    }

    /// The entries whose records start at or after `start`. The piece
    /// ends at the file's length once it holds the newest of them.
    pub fn after(&self, start: u64, budget: usize) -> io::Result<Piece> {
        let start = start.min(self.len);
        let mut rows = Vec::new();
        let end = self.forth(start, budget, |seen| {
            rows.push(seen.row(true)?);
            Ok(true)
        })?;
        Ok(self.piece(rows, start..end))
    }

    /// The newest entry that `wanted` accepts, looking back from `end`.
    /// Only that entry is ever held.
    pub fn find(
        &self,
        end: u64,
        mut wanted: impl FnMut(&Seen<'_>) -> bool,
    ) -> io::Result<Option<Row>> {
        let (mut end, mut found) = (end.min(self.len), None);
        while end > 0 && found.is_none() {
            end = self.back(end, BLOCK, |seen| {
                if wanted(&seen) {
                    found = Some(seen.row(true)?);
                }
                Ok(found.is_none())
            })?;
        }
        Ok(found)
    }

    /// The entry numbered `id`. Entries are in order of their numbers, so
    /// the looking stops at the first one below it.
    pub fn numbered(&self, id: u64) -> io::Result<Option<Row>> {
        Ok(self
            .find(self.len, |row| row.id <= id)?
            .filter(|row| row.id == id))
    }

    /// The entries numbered in `ids`, which are in rising order, found in
    /// one pass back from the end of the file. `wanted` says whether an
    /// entry's text is needed. The text of one it declines is not kept.
    /// The entries come newest first.
    pub fn numbered_among(
        &self,
        ids: &[u64],
        mut wanted: impl FnMut(&Seen<'_>) -> bool,
    ) -> io::Result<Vec<Row>> {
        let mut rows = Vec::new();
        let (Some(&lowest), mut end) = (ids.first(), self.len) else {
            return Ok(rows);
        };
        // Entries are in order of their numbers, so the pass stops at the
        // first one below the lowest that is asked for.
        let mut below = false;
        while end > 0 && rows.len() < ids.len() && !below {
            end = self.back(end, BLOCK, |seen| {
                below = seen.id < lowest;
                if !below && ids.binary_search(&seen.id).is_ok() {
                    rows.push(seen.row(wanted(&seen))?);
                }
                Ok(!below && rows.len() < ids.len())
            })?;
        }
        Ok(rows)
    }

    /// The entry whose record starts at `at`, unless it was replaced.
    pub fn row(&self, at: u64) -> io::Result<Option<Row>> {
        let (file, _) = crate::source::open(&self.path)?;
        let end = self.end(&file, at)?;
        let record = self.bytes(&file, at..end)?;
        seen(&record, at)?.map(|seen| seen.row(true)).transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A directory of the running test's own, removed when it passes.
    fn dir() -> std::path::PathBuf {
        let test = std::thread::current()
            .name()
            .unwrap_or("main")
            .replace("::", "-");
        std::env::temp_dir().join(format!("roost-earlier-{}-{test}", std::process::id()))
    }

    fn log(name: &str) -> Log {
        std::fs::create_dir_all(dir()).unwrap();
        Log::at(dir().join(name).to_str().unwrap()).unwrap()
    }

    /// Entries of every size are read back in both directions in pieces
    /// far smaller than the file, each exactly once and as written.
    #[test]
    fn entries_are_read_back_in_either_direction_exactly_once() {
        let mut log = log("both");
        let body = |n: u64| match n % 7 {
            0 => "x".repeat(40_000),
            1 => String::new(),
            2 => "tabs\tand\nlines\0and a nul \u{1}".into(),
            _ => format!("entry {n}"),
        };
        let file = Source {
            path: "/kept/elsewhere".into(),
            page: 5..70_000_000_000,
            item: 5..70_000_000_000,
        };
        for n in 0..300 {
            let source = (n % 11 == 3).then_some(&file);
            let turn = format!("run-{}", n / 10);
            let (key, text) = (format!("k{n}"), body(n));
            log.append(
                n + 1000,
                n + 1,
                "agent",
                &turn,
                &key,
                &text,
                n % 5 == 0,
                source,
            )
            .unwrap();
        }
        let earlier = log.earlier();
        let path = std::path::Path::new(&*earlier.path);
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        let check = |rows: &[Row]| {
            for row in rows {
                let n = row.id - 1;
                assert_eq!(
                    (row.observed, row.key.as_str()),
                    (n + 1000, &*format!("k{n}"))
                );
                assert_eq!(
                    (row.kind.as_str(), &*row.turn),
                    ("agent", &*format!("run-{}", n / 10))
                );
                if n % 11 == 3 {
                    assert_eq!(row.source.as_ref(), Some(&file));
                } else {
                    assert_eq!((row.text.as_str(), &row.source), (body(n).as_str(), &None));
                    assert_eq!(row.clipped, n % 5 == 0);
                }
            }
        };
        for budget in [1, 100, 5000, 1 << 20] {
            let (mut ids, mut at) = (Vec::new(), 0);
            while at < earlier.len {
                let piece = earlier.after(at, budget).unwrap();
                let rows = &piece.rows;
                assert!(!rows.is_empty() && rows[0].at.start == at && piece.at.start == at);
                assert!(rows.last().unwrap().at.end == piece.at.end && piece.len == earlier.len);
                check(rows);
                ids.extend(rows.iter().map(|row| row.id));
                at = piece.at.end;
            }
            assert_eq!(ids, (1..=300).collect::<Vec<_>>(), "forward {budget}");
            let (mut ids, mut at) = (Vec::new(), earlier.len);
            while at > 0 {
                let piece = earlier.before(at, budget).unwrap();
                let rows = &piece.rows;
                assert!(!rows.is_empty() && rows.last().unwrap().at.end == at);
                assert!(piece.at == (rows[0].at.start..at) && piece.len == earlier.len);
                check(rows);
                ids.extend(rows.iter().rev().map(|row| row.id));
                at = piece.at.start;
            }
            assert_eq!(
                ids,
                (1..=300).rev().collect::<Vec<_>>(),
                "backward {budget}"
            );
        }
        let found = earlier.find(earlier.len, |row| row.key == "k17").unwrap();
        assert_eq!(found.map(|row| row.id), Some(18));
        assert!(
            earlier
                .find(earlier.len, |row| row.key == "none")
                .unwrap()
                .is_none()
        );
        assert_eq!(earlier.numbered(100).unwrap().unwrap().key, "k99");
        let before = read();
        let some = earlier
            .numbered_among(&[2, 8, 150, 300, 900], |row| row.id != 8)
            .unwrap();
        let found: Vec<_> = some.iter().map(|row| (row.id, row.text.len())).collect();
        assert_eq!(found, [(300, 9), (150, 26), (8, 0), (2, 0)]);
        // One pass. A record cut by the start of a piece is read again
        // with the piece before, which here is most of the long ones.
        assert!(read() - before < 2 * earlier.len, "more than one pass");
        let before = read();
        assert_eq!(
            earlier.numbered_among(&[299, 300], |_| true).unwrap().len(),
            2
        );
        assert!(
            read() - before <= 8 * PIECE as u64,
            "the pass went on past what it sought"
        );
        assert!(earlier.numbered_among(&[], |_| true).unwrap().is_empty());
        assert!(earlier.numbered(301).unwrap().is_none() && earlier.numbered(0).unwrap().is_none());
        // A reader never looks past the length it was told, though the
        // file has grown since and its newest record is half written.
        let short = Earlier {
            path: earlier.path.clone(),
            len: earlier.numbered(100).unwrap().unwrap().at.end,
        };
        log.append(
            0,
            301,
            "agent",
            "late",
            "k300",
            "written since",
            false,
            None,
        )
        .unwrap();
        let file = std::fs::File::options().append(true).open(path).unwrap();
        std::io::Write::write_all(&mut &file, &[200, 0, 0, 0, b' ', b'h', b'a', b'l', b'f'])
            .unwrap();
        let piece = short.after(0, 1 << 20).unwrap();
        assert_eq!(
            (piece.rows.len(), piece.at.end, piece.len),
            (100, short.len, short.len)
        );
        let piece = short.before(u64::MAX, 1 << 20).unwrap();
        assert_eq!((piece.rows.len(), piece.at.clone()), (100, 0..short.len));
        // The length the room says covers whole records only.
        let grown = log.earlier();
        assert_eq!(grown.after(short.len, 8 << 20).unwrap().rows.len(), 201);
        assert_eq!(
            grown.before(grown.len, 64).unwrap().rows[0].text,
            "written since"
        );
        // A file the reader opened is still read after the room has gone.
        let open = std::fs::File::open(path).unwrap();
        drop(log);
        assert!(!path.exists(), "the file outlived its room");
        assert!(open.metadata().unwrap().len() > short.len);
        let error = short.after(0, 64).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        std::fs::remove_dir_all(dir()).unwrap();
    }

    /// A record that a later entry replaced is passed over, and anything
    /// that is not a record is an error and never an entry.
    #[test]
    fn a_replaced_record_is_passed_over_and_damage_is_refused() {
        let mut log = log("replaced");
        let mut at = Vec::new();
        for n in 0..5 {
            let text = format!("version {n}");
            at.push(
                log.append(0, n + 1, "tool", "t", "k", &text, false, None)
                    .unwrap(),
            );
        }
        log.replace(at[1]).unwrap();
        log.replace(at[4]).unwrap();
        assert_eq!((log.count(), log.replaced()), (3, 2));
        let earlier = log.earlier();
        let ids = |rows: Vec<Row>| rows.iter().map(|row| row.id).collect::<Vec<_>>();
        assert_eq!(ids(earlier.after(0, 1 << 20).unwrap().rows), [1, 3, 4]);
        let piece = earlier.before(earlier.len, 1 << 20).unwrap();
        assert_eq!(
            (piece.at.clone(), ids(piece.rows)),
            (0..earlier.len, vec![1, 3, 4])
        );
        // A reader that holds the piece around a replaced record reads it
        // again and no longer finds the record in it.
        let around = earlier.after(at[3], 1 << 20).unwrap();
        assert_eq!(
            (around.at.clone(), ids(around.rows)),
            (at[3]..earlier.len, vec![4])
        );
        assert!(earlier.row(at[1]).unwrap().is_none());
        assert_eq!(earlier.row(at[2]).unwrap().unwrap().text, "version 2");
        assert!(log.replace(earlier.len).is_err());
        // Not at a record start, and a file that is something else.
        assert!(earlier.after(3, 1 << 20).is_err() && earlier.before(earlier.len - 2, 64).is_err());
        std::fs::write(&*earlier.path, "not records at all, only some text").unwrap();
        let other = Earlier {
            path: earlier.path.clone(),
            len: 34,
        };
        assert!(other.after(0, 64).is_err() && other.before(34, 64).is_err());
        assert!(Log::at("relative").is_none() && Log::at("/has\ttab").is_none());
        std::fs::remove_dir_all(dir()).unwrap();
    }

    /// The record of an entry that may still change is found by its turn
    /// and key among a hundred thousand, with nothing held for it, until
    /// it is replaced or every turn has ended.
    #[test]
    fn a_record_that_may_change_is_found_by_its_turn_and_key() {
        let mut log = log("keys");
        assert!(log.changing("run", "k0").unwrap().is_none());
        let count = 100_000;
        let mut at = Vec::new();
        for n in 0..count {
            let name = format!("k{n}");
            // Every third entry belongs to a turn that has ended.
            if n % 3 != 0 {
                log.expect("run", &name).unwrap();
            }
            at.push(
                log.append(0, n + 1, "agent", "run", &name, "text", false, None)
                    .unwrap(),
            );
        }
        // Two levels: 65,536 slots half full, and the rest in the next.
        let keys = log.keys.as_ref().unwrap();
        assert_eq!((keys.levels, keys.used), (2, 66_666 - 32_768));
        let size = std::fs::metadata(log.keys_path()).unwrap().len();
        assert!(size <= 5 * FIRST * SLOT, "{size}");
        let mode = std::fs::metadata(log.keys_path())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        for n in (0..count).step_by(7) {
            let found = log.changing("run", &format!("k{n}")).unwrap();
            assert_eq!(
                found.map(|row| row.id),
                (n % 3 != 0).then_some(n + 1),
                "{n}"
            );
        }
        assert!(log.changing("other", "k1").unwrap().is_none());
        assert!(log.changing("run", "k100000").unwrap().is_none());
        // Replaced, the record is not found. Written again, the new one is.
        log.replace(at[1]).unwrap();
        assert!(log.changing("run", "k1").unwrap().is_none());
        log.expect("run", "k1").unwrap();
        let again = log
            .append(0, 200_000, "agent", "run", "k1", "again", false, None)
            .unwrap();
        assert_eq!(log.changing("run", "k1").unwrap().unwrap().at.start, again);
        // An expected record that was never written names nothing.
        log.expect("run", "never").unwrap();
        assert!(log.changing("run", "never").unwrap().is_none());
        log.append(
            0,
            200_001,
            "agent",
            "run",
            "other",
            "in its place",
            false,
            None,
        )
        .unwrap();
        assert!(log.changing("run", "never").unwrap().is_none());
        // Once every turn has ended nothing is looked for or kept.
        log.settled();
        assert!(log.changing("run", "k2").unwrap().is_none());
        assert_eq!(std::fs::metadata(log.keys_path()).unwrap().len(), 0);
        log.expect("next", "a").unwrap();
        let next = log
            .append(0, 200_002, "agent", "next", "a", "new turn", false, None)
            .unwrap();
        assert_eq!(log.changing("next", "a").unwrap().unwrap().at.start, next);
        let keys = std::path::PathBuf::from(log.keys_path());
        drop(log);
        assert!(!keys.exists(), "the table outlived its room");
        std::fs::remove_dir_all(dir()).unwrap();
    }
}
