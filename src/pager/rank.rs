//! Resolve physical line numbers independently of wrapping and highlighting.
//! Only the active regular file owns an index. Live history has its own
//! moving origin and is small enough to replay in cancellable batches.

use std::io;

use qat_index::{Index, count, select};

use super::{Budget, Pager, Place, document::Document};

#[derive(Default)]
pub(super) struct Cache {
    file: usize,
    index: Index,
}

#[derive(Clone, Copy)]
pub(super) enum Goal {
    Line(u64),
    Byte(u64),
}

pub(super) struct Rank {
    goal: Goal,
    file: usize,
    byte: u64,
    before: u64,
}

impl Pager {
    pub(super) fn rank(&mut self, goal: Goal) -> Rank {
        let file = self.top.file;
        let doc = &self.inputs.docs[file];
        let (byte, before) = if doc.pipe.is_some() {
            (doc.pages.start(), doc.pages.first_line() - 1)
        } else {
            if self.cache.file != file {
                self.cache = Cache {
                    file,
                    index: Index::new(),
                };
            }
            match goal {
                Goal::Line(n) => self.cache.index.for_line(n),
                Goal::Byte(byte) => self.cache.index.for_byte(byte),
            }
        };
        Rank {
            goal,
            file,
            byte,
            before,
        }
    }

    /// A distant jump can be interrupted between batches. A jump past
    /// EOF resolves to the start of the last real line, even if it spans
    /// several display pieces. A final LF adds no phantom line.
    pub(super) fn resolve(&mut self, mut job: Rank) -> io::Result<Option<Rank>> {
        let doc = &mut self.inputs.docs[job.file];
        doc.pages.verify()?;
        if job.byte < doc.pages.start() {
            return Ok(Some(self.rank(job.goal)));
        }
        let end = doc.pages.end();
        for _ in 0..4 {
            match job.goal {
                Goal::Byte(target) if job.byte >= target => {
                    self.top.number = Some(job.before + 1);
                    return Ok(None);
                }
                Goal::Line(_) if job.byte == end && end > doc.pages.start() => {
                    let lf = doc.pages.window(end - 1)?[0] == b'\n';
                    return Ok(Some(self.rank(Goal::Line(job.before + u64::from(!lf)))));
                }
                Goal::Line(n) if job.before >= n.saturating_sub(1) || job.byte == end => {
                    // Keep the old viewport authoritative until the
                    // requested row is ready. A key can cancel either phase.
                    if doc.recover(job.byte, &mut Budget::new())? {
                        return Ok(Some(job));
                    }
                    let number = job.before + 1;
                    if doc.pipe.is_none() {
                        self.cache.index.remember_line(number, job.byte);
                    }
                    self.top = Place {
                        file: job.file,
                        byte: job.byte,
                        number: Some(number),
                        header: false,
                        anchor: 0,
                    };
                    return Ok(None);
                }
                _ => job.step(doc, &mut self.cache.index)?,
            }
        }
        Ok(Some(job))
    }
}

impl Rank {
    fn step(&mut self, doc: &mut Document, index: &mut Index) -> io::Result<()> {
        let data = doc.pages.window(self.byte)?;
        let stop = match self.goal {
            Goal::Byte(end) => end - self.byte,
            Goal::Line(_) => u64::MAX,
        };
        let len = usize::try_from(stop.min(data.len() as u64)).expect("one window");
        let part = &data[..len];
        let (prefix, _) = index.prefix();
        let end = self.byte + len as u64;
        let rank = if doc.pipe.is_none() && (self.byte..end).contains(&prefix) {
            let skip = usize::try_from(prefix - self.byte).expect("one window");
            if !index.feed(prefix, &part[skip..]) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            index.prefix().1
        } else {
            self.before + count(part)
        };
        if let Goal::Line(n) = self.goal
            && rank >= n - 1
        {
            let length = select(part, n - 1 - self.before).ok_or(io::ErrorKind::InvalidData)?;
            self.byte += length as u64;
            self.before = n - 1;
        } else {
            self.byte = end;
            self.before = rank;
        }
        Ok(())
    }
}
