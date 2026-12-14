//! One validation domain. JSON and each admitted JSONL record share
//! the same grant, cancellation and absolute source-span contract.
use super::{Hit, Progress};
use lodestone_json::{Error, Key, KeyOrder, KeyScan};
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

    pub fn keep(&self) -> u64 {
        self.scan
            .as_ref()
            .and_then(KeyScan::retain_from)
            .map_or(self.at, |start| self.base + start)
    }

    pub fn document(
        &mut self,
        pages: &mut Pages,
        key: &Key,
        file: usize,
        waiting: &mut bool,
    ) -> io::Result<Progress> {
        let end = (!pages.is_live()).then(|| pages.end());
        if std::mem::take(&mut self.begins) {
            self.head = pages.resident_head();
        }
        let mut budget = 4 * qat_source::pages::LIMIT;
        let progress = self.step(pages, key, file, end, &mut budget)?;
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
            if let Err(error) = scan.feed(key, &part[..n]) {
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
        match self.scan.take().expect("still active").finish_member() {
            Ok(Some(hit)) => Progress::Member {
                key: absolute(hit.key),
                value: absolute(hit.value),
            },
            Ok(None) => Progress::Exhausted,
            Err(error) => invalid(error),
        }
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
