//! Resolve physical line numbers independently of wrapping and highlighting.
//! Only the active regular file owns an index. Live history has its own
//! moving origin and is small enough to replay in cancellable batches.

use std::io;

pub(super) use qat_index::Goal;
use qat_index::{Index, Point};

use super::{Budget, Pager, Place};

const _: () = assert!(qat_source::pages::LIMIT <= qat_index::MAX_FEED);

#[derive(Default)]
pub(super) struct Cache {
    file: usize,
    index: Index,
}

impl Cache {
    // A parked file loses the bytes needed to validate old line starts.
    pub(super) const fn select(&mut self, file: usize) {
        if self.file != file {
            self.file = file;
            self.index = Index::new();
        }
    }
}

pub(super) struct Rank {
    goal: Goal,
    file: usize,
    point: Point,
}

impl Pager {
    pub(super) fn rank(&mut self, goal: Goal) -> Rank {
        let file = self.top.file;
        let doc = &self.inputs.docs[file];
        let point = if doc.pipe.is_some() {
            (doc.pages.start(), doc.pages.first_line() - 1)
        } else {
            self.cache.select(file);
            goal.start(&self.cache.index)
        };
        Rank { goal, file, point }
    }

    /// A distant jump can be interrupted between batches. A jump past
    /// EOF resolves to the start of the last real line, even if it spans
    /// several display pieces. A final LF adds no phantom line.
    pub(super) fn resolve(&mut self, mut job: Rank) -> io::Result<Option<Rank>> {
        let doc = &mut self.inputs.docs[job.file];
        doc.pages.verify()?;
        if job.point.0 < doc.pages.start() {
            return Ok(Some(self.rank(job.goal)));
        }
        let end = doc.pages.end();
        for _ in 0..4 {
            let (byte, before) = job.point;
            match job.goal {
                Goal::Byte(_) if job.goal.reached(job.point) => {
                    self.top.number = Some(before + 1);
                    return Ok(None);
                }
                Goal::Line(_) if byte == end && end > doc.pages.start() => {
                    let lf = doc.pages.window(end - 1)?[0] == b'\n';
                    return Ok(Some(self.rank(Goal::Line(before + u64::from(!lf)))));
                }
                Goal::Line(_) if job.goal.reached(job.point) || byte == end => {
                    // Keep the old viewport authoritative until the
                    // requested row is ready. A key can cancel either phase.
                    if doc.recover(byte, &mut Budget::new())? {
                        return Ok(Some(job));
                    }
                    let number = before + 1;
                    if doc.pipe.is_none() {
                        self.cache.index.remember_line(number, byte);
                    }
                    self.top = Place {
                        file: job.file,
                        byte,
                        number: Some(number),
                        header: false,
                        anchor: 0,
                    };
                    return Ok(None);
                }
                _ => {
                    let window = doc.pages.window(byte)?;
                    let index = doc.pipe.is_none().then_some(&mut self.cache.index);
                    job.point = job
                        .goal
                        .advance(job.point, window, index)
                        .ok_or(io::ErrorKind::InvalidData)?;
                }
            }
        }
        Ok(Some(job))
    }
}
