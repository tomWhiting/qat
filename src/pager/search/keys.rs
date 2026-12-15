//! One validation domain. JSON and each admitted JSONL record share
//! the same grant, cancellation and absolute source-span contract.
use super::{Hit, Progress};
use lodestone_json::{Error, Held, Key, KeyHit, KeyOrder, KeyScan};
use lodestone_search::Direction;
use qat_source::pages::Pages;
use std::io;
use std::ops::Range;

pub(in crate::pager) struct Keys {
    base: u64,
    at: u64,
    scan: Option<KeyScan>,
    /// A whole-document scan that has not yet looked at the source.
    begins: bool,
    /// Bytes before this offset were cached when the scan began. Compare
    /// them with the file as they are validated.
    head: u64,
    /// The cached head differed from the file during this scan.
    revised: bool,
    /// Validated pairs held in this document, current and saved. Equal
    /// stamps and an unchanged head cannot vouch for a later rename. The
    /// scan's own grammar events recheck them, so each byte is parsed once.
    #[expect(
        clippy::disallowed_types,
        reason = "two fixed rechecks, allocated only while a pair from this document is held"
    )]
    held: Option<Box<Held>>,
    /// A completed scan found no such pair at the held key start.
    pub refuted: [bool; 2],
}

impl Keys {
    pub fn new(base: u64, starts: Range<u64>, direction: Direction) -> Self {
        let order = match direction {
            Direction::Forward => KeyOrder::First,
            Direction::Backward => KeyOrder::Last,
        };
        let scan = KeyScan::new(starts.start - base..starts.end - base, order);
        Self {
            base,
            at: base,
            scan: Some(scan),
            begins: false,
            head: 0,
            revised: false,
            held: None,
            refuted: [false; 2],
        }
    }

    /// A new scan of one whole regular JSON document. An in-place write
    /// can keep the length and every timestamp, leaving the first page
    /// cached. Its first grant rereads that page as it validates it.
    pub fn document_scan(starts: Range<u64>, direction: Direction) -> Self {
        Self {
            begins: true,
            ..Self::new(0, starts, direction)
        }
    }

    /// Check a held pair of a whole document in this scan. `slot` 0 is
    /// the current selection and 1 the one saved behind a prompt.
    /// Each pair is rechecked only at its exact key start, whatever the
    /// repeat range, so another occurrence of its name cannot satisfy it.
    #[expect(
        clippy::disallowed_types,
        reason = "two fixed rechecks, only while a pair from this regular document is held"
    )]
    pub fn hold(&mut self, slot: usize, key: Range<u64>, value: Range<u64>) {
        assert!(
            self.begins && self.base == 0,
            "a whole document from its start"
        );
        self.held
            .get_or_insert_with(Box::default)
            .hold(slot, KeyHit { key, value });
    }

    /// The same scan from its first byte after a detected change, still
    /// holding the same pairs.
    pub fn restart(&self, starts: Range<u64>, direction: Direction) -> Self {
        let mut scan = Self::document_scan(starts, direction);
        if let Some(held) = &self.held {
            for slot in 0..2 {
                if let Some(pair) = held.pair(slot) {
                    scan.hold(slot, pair.key.clone(), pair.value.clone());
                }
            }
        }
        scan
    }

    pub fn keep(&self) -> u64 {
        self.scan
            .as_ref()
            .and_then(KeyScan::retain_from)
            .map_or(self.at, |start| self.base + start)
    }

    /// `names` holds the decoded name of each held pair. A missing name
    /// abandons its check without a verdict.
    pub fn document(
        &mut self,
        pages: &mut Pages,
        key: &Key,
        names: [Option<&Key>; 2],
        file: usize,
        waiting: &mut bool,
    ) -> io::Result<Progress> {
        let end = (!pages.is_live()).then(|| pages.end());
        if std::mem::take(&mut self.begins) {
            self.head = pages.resident_head();
        }
        let mut budget = 4 * qat_source::pages::LIMIT;
        let progress = self.validate(pages, key, names, file, end, &mut budget)?;
        if matches!(progress, Progress::Pending) && self.at == pages.end() {
            // Even Space cannot release the piece containing an early
            // candidate. Do not wait for EOF behind a full history.
            let keep = pages.containing(self.keep())?;
            if pages.paused(keep) {
                return Ok(Progress::Stop("JSON exceeds live history"));
            }
            *waiting = true;
        }
        Ok(progress)
    }

    pub fn step(
        &mut self,
        pages: &mut Pages,
        key: &Key,
        file: usize,
        end: Option<u64>,
        budget: &mut usize,
    ) -> io::Result<Progress> {
        self.validate(pages, key, [None; 2], file, end, budget)
    }

    fn validate(
        &mut self,
        pages: &mut Pages,
        key: &Key,
        names: [Option<&Key>; 2],
        file: usize,
        end: Option<u64>,
        budget: &mut usize,
    ) -> io::Result<Progress> {
        if self.keep() < pages.start() {
            return Ok(Progress::Stop("history expired"));
        }
        let limit = end.unwrap_or_else(|| pages.end());
        let scan = self.scan.as_mut().expect("active key scan");
        while self.at < limit {
            if *budget == 0 {
                return Ok(Progress::Pending);
            }
            // The reread is the validation read. It spends the same grant.
            let part = if self.at < self.head {
                pages.window_compared(self.at, &mut self.revised)?
            } else {
                pages.window(self.at)?
            };
            let n = part
                .len()
                .min(*budget)
                .min(usize::try_from(limit - self.at).expect("64-bit position"));
            *budget -= n;
            self.at += n as u64;
            // Held pairs observe the same grammar traversal of these bytes.
            let fed = match &mut self.held {
                None => scan.feed(key, &part[..n]),
                Some(held) => scan.feed_held(key, held, names, &part[..n]),
            };
            if let Err(error) = fed {
                return Ok(invalid(error));
            }
        }
        if end.is_none() {
            return Ok(Progress::Pending);
        }
        Ok(self.finish(file))
    }

    fn finish(&mut self, file: usize) -> Progress {
        let absolute = |range: Range<u64>| Hit {
            file,
            start: self.base + range.start,
            end: self.base + range.end,
        };
        let scan = self.scan.take().expect("still active");
        let finished = match self.held.take() {
            None => scan.finish_member().map(|hit| (hit, [None; 2])),
            Some(held) => scan.finish_held(*held),
        };
        let (hit, kept) = match finished {
            Ok(result) => result,
            Err(error) => return invalid(error),
        };
        // The document is valid. A held key start that no longer begins
        // the same decoded name, with the same key and value spans, is
        // refuted, whichever occurrence the scan itself selected.
        for (refuted, kept) in self.refuted.iter_mut().zip(kept) {
            *refuted = kept == Some(false);
        }
        hit.map_or(Progress::Exhausted, |hit| Progress::Member {
            key: absolute(hit.key),
            value: absolute(hit.value),
        })
    }

    pub const fn skip_partial(&mut self) {
        self.scan = None;
    }

    // An unfiltered stream can discard a validated prefix before its
    // record closes. Filter membership instead requires the complete row.
    pub fn lines(
        &mut self,
        pages: &mut Pages,
        key: &Key,
        file: usize,
        waiting: &mut bool,
        skipped: &mut bool,
        mut budget: usize,
    ) -> io::Result<Progress> {
        if self.keep() < pages.start() {
            return Ok(Progress::Stop("history expired"));
        }
        for _ in 0..256 {
            if self.at == pages.end() {
                if pages.is_live() {
                    let keep = pages.containing(self.keep())?;
                    if pages.paused(keep) {
                        return Ok(Progress::Stop("record exceeds live history"));
                    }
                    *waiting = true;
                    return Ok(Progress::Pending);
                }
                if self.at == self.base {
                    return Ok(Progress::Exhausted);
                }
            } else {
                if budget == 0 {
                    break;
                }
                let part = pages.window(self.at)?;
                let part = &part[..part.len().min(budget)];
                let lf = part.iter().position(|&b| b == b'\n');
                let bytes = lf.map_or(part, |n| &part[..=n]);
                budget -= bytes.len();
                self.at += bytes.len() as u64;
                if let Some(scan) = &mut self.scan
                    && let Err(error) = scan.feed(key, bytes)
                {
                    if matches!(error, Error::Depth(_)) {
                        return Ok(invalid(error));
                    }
                    *skipped = true;
                    self.scan = None;
                }
                if lf.is_none() {
                    continue;
                }
            }
            if self.scan.is_some() {
                match self.finish(file) {
                    Progress::Exhausted => (),
                    Progress::Malformed => *skipped = true,
                    result => return Ok(result),
                }
            }
            *self = Self::new(self.at, self.at..u64::MAX, Direction::Forward);
        }
        Ok(Progress::Pending)
    }
}

const fn invalid(error: Error) -> Progress {
    match error {
        Error::Syntax(_) => Progress::Malformed,
        Error::Depth(_) => Progress::Stop("JSON depth limit"),
    }
}

#[cfg(test)]
mod tests {
    use super::{Direction, Keys, Progress};
    use lodestone_json::Key;
    use qat_source::pages::{LIMIT, Pages};
    use std::io::{self, Write};
    use std::ops::Range;
    use std::os::unix::fs::FileExt;

    fn name(text: &str) -> Key {
        let mut key = Key::default();
        key.replace(text).expect("short key");
        key
    }

    fn file(bytes: &[u8], tag: &str) -> io::Result<std::fs::File> {
        let path = std::env::temp_dir().join(format!("qat-held-{tag}-{}", std::process::id()));
        let mut file = std::fs::File::create_new(&path)?;
        std::fs::remove_file(path)?;
        file.write_all(bytes)?;
        Ok(file)
    }

    /// Run one scan to its result with `held` as slot 0. Returns the key
    /// start the scan selected, if any, and the verdict on the held pair.
    fn scan(
        pages: &mut Pages,
        query: &str,
        held: Option<(&str, Range<u64>, Range<u64>)>,
        starts: Range<u64>,
        direction: Direction,
    ) -> io::Result<(Option<u64>, Option<bool>)> {
        let key = name(query);
        let other = held.as_ref().map(|(n, ..)| name(n));
        let mut keys = Keys::document_scan(starts, direction);
        if let Some((_, k, v)) = held {
            keys.hold(0, k, v);
        }
        loop {
            match keys.document(pages, &key, [other.as_ref(), None], 0, &mut false)? {
                Progress::Pending => {}
                Progress::Member { key, .. } => {
                    return Ok((Some(key.start), Some(keys.refuted[0])));
                }
                Progress::Exhausted => return Ok((None, Some(keys.refuted[0]))),
                Progress::Malformed => return Ok((None, None)),
                _ => panic!("unexpected result"),
            }
        }
    }

    #[test]
    fn a_rename_beyond_the_cached_head_refutes_only_that_occurrence() -> io::Result<()> {
        // Past the 64 KiB head a write is read, never compared.
        let at = 4 * LIMIT as u64 + 4;
        let mut doc = br#"{"a":0,"#.to_vec();
        doc.resize(usize::try_from(at).expect("small") - 1, b' ');
        doc.extend_from_slice(br#""id":2} "#);
        let f = file(&doc, "late")?;
        let modified = f.metadata()?.modified()?;
        let mut pages = Pages::file(f.try_clone()?)?;
        let held = || Some(("id", at..at + 2, at + 4..at + 5));
        // Select it, then Ctrl-P from it on unchanged bytes: an ordinary
        // miss. The held pair is confirmed, not refuted.
        let all = 0..u64::MAX;
        assert_eq!(
            scan(&mut pages, "id", None, all.clone(), Direction::Forward)?,
            (Some(at), Some(false))
        );
        assert_eq!(
            scan(&mut pages, "id", held(), 0..at, Direction::Backward)?,
            (None, Some(false))
        );
        pages.window(0)?;
        assert_eq!(pages.resident_head(), 4 * LIMIT as u64);
        // Same length, restored mtime, head untouched: id becomes ix.
        f.write_all_at(b"x", at + 1)?;
        f.set_modified(modified)?;
        let generation = pages.replay_generation();
        assert_eq!(
            scan(&mut pages, "id", held(), 0..at, Direction::Backward)?,
            (None, Some(true))
        );
        assert_eq!(
            pages.replay_generation(),
            generation,
            "no stamp or head reports it"
        );
        // The scan's own starts exclude the held key. Without a check it
        // reports the same miss as on unchanged bytes.
        assert_eq!(
            scan(&mut pages, "id", None, 0..at, Direction::Backward)?,
            (None, Some(false))
        );
        // A fresh read finds no id at all.
        assert_eq!(
            scan(&mut pages, "id", None, all, Direction::Forward)?,
            (None, Some(false))
        );
        // A draft for another name still checks the held pair by its own name.
        assert_eq!(
            scan(&mut pages, "a", held(), 0..u64::MAX, Direction::Forward)?,
            (Some(2), Some(true))
        );
        Ok(())
    }

    /// Name, document, held name, key and value spans, the key the scan
    /// selects and whether the held pair is refuted.
    type Case = (
        &'static str,
        &'static [u8],
        &'static str,
        Range<u64>,
        Range<u64>,
        Option<u64>,
        bool,
    );

    #[test]
    fn another_occurrence_cannot_stand_for_the_held_pair() -> io::Result<()> {
        let cases: [Case; 9] = [
            // A same-name sibling before it answers the repeat. The held
            // key was renamed.
            (
                "sibling",
                br#"{"id":1,"ix":2}"#,
                "id",
                9..11,
                13..14,
                Some(2),
                true,
            ),
            (
                "sibling kept",
                br#"{"id":1,"id":2}"#,
                "id",
                9..11,
                13..14,
                Some(2),
                false,
            ),
            // An escaped spelling decodes to the same name at the same span.
            // Each % below is the six-byte escape of i.
            ("escaped", br#"{"%d":2}"#, "id", 2..9, 11..12, None, false),
            (
                "escaped renamed",
                br#"{"%x":2}"#,
                "id",
                2..9,
                11..12,
                None,
                true,
            ),
            // An escaped equivalent elsewhere is another occurrence.
            (
                "escaped sibling",
                br#"{"%d":1,"ix":2}"#,
                "id",
                14..16,
                18..19,
                Some(2),
                true,
            ),
            // A later duplicate is not the held first one.
            (
                "duplicate",
                br#"{"ix":1,"id":2}"#,
                "id",
                2..4,
                6..7,
                None,
                true,
            ),
            // Same bytes, but now a string value, not a key.
            ("value", br#"["id","zz"]"#, "id", 2..4, 6..10, None, true),
            // The same key with a shorter value: the held value span is stale.
            ("value span", br#"{"id":2 }"#, "id", 2..4, 6..8, None, true),
            // Inside another string.
            (
                "string",
                br#"{"q":"\"id\":2"}"#,
                "id",
                8..10,
                12..13,
                None,
                true,
            ),
        ];
        for (tag, doc, held, key, value, found, refuted) in cases {
            let escape = concat!("\\", "u0069");
            let doc = str::from_utf8(doc).expect("text").replace('%', escape);
            let doc = doc.as_bytes();
            let escaped = tag.starts_with("escaped") || tag == "string";
            assert_eq!(doc.contains(&b'\\'), escaped, "{tag}");
            let mut pages = Pages::file(file(doc, &tag.replace(' ', "-"))?)?;
            // Backward from the held key, as Ctrl-P does.
            let result = scan(
                &mut pages,
                held,
                Some((held, key.clone(), value)),
                0..key.start,
                Direction::Backward,
            )?;
            assert_eq!(result, (found, Some(refuted)), "{tag}");
        }
        Ok(())
    }

    #[test]
    fn only_a_completed_valid_scan_gives_a_verdict() -> io::Result<()> {
        let held = || Some(("id", 2..4, 6..7));
        // Invalid JSON is reported as before, without a verdict here.
        let mut pages = Pages::file(file(br#"{"ix":2}!"#, "invalid")?)?;
        assert_eq!(
            scan(&mut pages, "id", held(), 0..2, Direction::Backward)?,
            (None, None)
        );
        // A name that goes away mid-scan abandons the check. So does
        // dropping a pending scan, which publishes nothing.
        let mut doc = br#"{"ix":2,"q":""#.to_vec();
        doc.resize(8 * LIMIT, b'.');
        doc.extend_from_slice(br#""} "#);
        let mut pages = Pages::file(file(&doc, "abandon")?)?;
        let key = name("id");
        let mut keys = Keys::document_scan(0..2, Direction::Backward);
        let (k, v) = (2..4, 6..7);
        keys.hold(0, k, v);
        assert!(matches!(
            keys.document(&mut pages, &key, [Some(&key), None], 0, &mut false)?,
            Progress::Pending
        ));
        let verdict = loop {
            match keys.document(&mut pages, &key, [None, None], 0, &mut false)? {
                Progress::Pending => {}
                Progress::Exhausted => break keys.refuted,
                _ => panic!("unexpected result"),
            }
        };
        assert_eq!(verdict, [false, false]);
        Ok(())
    }
}
