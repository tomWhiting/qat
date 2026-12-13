//! Validate rows before replaying a selected field. Retain only its source
//! descriptor and one answer. A bare newline cannot restart CSV parsing.
use super::{Column, Document, Hit, Progress, column::Matcher};
use lodestone_search::{Direction, Pattern};
use qat_source::pages::{LIMIT, Pages};
use qat_table::{Error, Field, Scanner};
use std::{io, ops::Range};

/// One bit per queued direction. Opposite repeats do not cancel each
/// other at a wrap boundary. Apply them only once the prior scan settles.
#[derive(Default)]
pub(super) struct Repeats {
    backwards: u64,
    count: u32,
}

impl Repeats {
    pub fn push(&mut self, direction: Direction) -> bool {
        if self.count == u64::BITS {
            return false;
        }
        self.backwards |= u64::from(direction == Direction::Backward) << self.count;
        self.count += 1;
        true
    }

    pub const fn pop(&mut self) -> Option<Direction> {
        if self.count == 0 {
            return None;
        }
        let backward = self.backwards & 1 != 0;
        self.backwards >>= 1;
        self.count -= 1;
        Some(if backward {
            Direction::Backward
        } else {
            Direction::Forward
        })
    }
}

pub(super) struct Fields {
    column: Column,
    direction: Direction,
    starts: Range<u64>,
    scanner: Scanner,
    head: u64,
    index: u64,
    selected: Option<Field>,
    matcher: Option<(u64, Matcher)>,
    pub hit_row: Option<u64>,
    last: Option<Hit>,
}

impl Fields {
    pub fn new(doc: &Document, column: Column, direction: Direction, starts: Range<u64>) -> Self {
        // A table selection is already a verified record boundary.
        let (scanner, head) = if direction == Direction::Forward
            && column.row >= doc.pages.start()
            && column.row <= starts.start
        {
            (Scanner::at(column.dialect, column.row), column.row)
        } else {
            doc.floor.as_ref().map_or_else(
                || (Scanner::new(column.dialect), 0),
                crate::pager::table::Floor::checkpoint,
            )
        };
        Self {
            column,
            direction,
            starts,
            scanner,
            head,
            index: 0,
            selected: None,
            matcher: None,
            hit_row: None,
            last: None,
        }
    }

    // Waiting for a delimiter. A partially evicted first row cannot match.
    pub const fn keep(&self) -> u64 {
        self.head
    }

    fn finish(&self, miss: Progress) -> Progress {
        self.last.map_or(miss, Progress::Found)
    }

    fn accept(&mut self, field: Field, floor: u64, pattern: &Pattern, quotes: usize) {
        let last = field.last();
        let next = field.next_offset();
        if self.index == self.column.index
            && self.head >= floor
            && field.span.end > self.starts.start
            && field.span.start < self.starts.end
        {
            self.selected = Some(field);
        }
        self.index += 1;
        if last {
            let row = self.head;
            self.head = next;
            self.index = 0;
            if let Some(field) = self.selected.take() {
                self.matcher = Some((
                    row,
                    Matcher::new(&field, pattern, quotes, self.starts.clone(), self.direction),
                ));
            }
        }
    }

    fn malformed(&self, error: Error) -> Progress {
        self.finish(Progress::TableError(error.offset))
    }

    pub fn step(
        &mut self,
        pages: &mut Pages,
        pattern: &Pattern,
        quotes: usize,
        waiting: &mut bool,
    ) -> io::Result<Progress> {
        let mut grant = 4 * LIMIT;
        let mut fields = 4096;
        let floor = pages.start();
        while grant != 0 && fields != 0 {
            if let Some((row, matcher)) = &mut self.matcher {
                if !matcher.done() {
                    if matcher.offset() < floor {
                        return Ok(Progress::Stop("history expired"));
                    }
                    let bytes = pages.window(matcher.offset())?;
                    let n = bytes.len().min(grant);
                    let before = matcher.offset();
                    if let Err(error) = matcher.feed(pattern, &bytes[..n]) {
                        return Ok(self.malformed(error));
                    }
                    grant -= usize::try_from(matcher.offset() - before).expect("one window");
                    if !matcher.done() {
                        continue;
                    }
                }
                if let Some(span) = matcher.hit() {
                    self.hit_row = Some(*row);
                    let hit = Hit {
                        file: self.column.file,
                        start: span.start,
                        end: span.end,
                    };
                    if self.direction == Direction::Forward {
                        return Ok(Progress::Found(hit));
                    }
                    self.last = Some(hit);
                }
                self.matcher = None;
                continue;
            }
            if self.head >= self.starts.end {
                return Ok(self.finish(Progress::Exhausted));
            }
            let at = self.scanner.offset();
            if at < floor {
                return Ok(Progress::Stop("history expired"));
            }
            if at == pages.end() {
                if pages.is_live() {
                    if self.direction == Direction::Backward {
                        return Ok(self.finish(Progress::Exhausted));
                    }
                    if pages.paused(self.head.max(floor)) {
                        return Ok(Progress::Stop("record exceeds live history"));
                    }
                    *waiting = true;
                    return Ok(Progress::Pending);
                }
                match self.scanner.clone().finish() {
                    Ok(Some(field)) if self.head < at => {
                        self.accept(field, floor, pattern, quotes);
                        continue;
                    }
                    Ok(_) => return Ok(self.finish(Progress::Exhausted)),
                    Err(error) => return Ok(self.malformed(error)),
                }
            }
            let bytes = pages.window(at)?;
            let mut input = &bytes[..bytes.len().min(grant)];
            let len = input.len();
            while !input.is_empty()
                && fields != 0
                && self.head < self.starts.end
                && self.matcher.is_none()
            {
                match self.scanner.next(&mut input) {
                    Ok(Some(field)) => {
                        self.accept(field, floor, pattern, quotes);
                        fields -= 1;
                    }
                    Ok(None) => break,
                    Err(error) => return Ok(self.malformed(error)),
                }
            }
            grant -= len - input.len();
        }
        Ok(Progress::Pending)
    }
}

#[cfg(test)]
mod tests {
    use super::{Direction, Repeats};

    #[test]
    fn rapid_turns_preserve_order_up_to_the_explicit_bound() {
        let mut repeats = Repeats::default();
        let order = [Direction::Backward, Direction::Forward, Direction::Forward];
        for index in 0..64 {
            assert!(repeats.push(order[index % order.len()]));
        }
        assert!(!repeats.push(Direction::Forward));
        for index in 0..64 {
            assert_eq!(repeats.pop(), Some(order[index % order.len()]));
        }
        assert_eq!(repeats.pop(), None);
    }
}
