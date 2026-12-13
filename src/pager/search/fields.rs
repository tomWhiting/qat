//! Validate rows before replaying a selected field. Retain only its source
//! descriptor and one answer. A bare newline cannot restart CSV parsing.
use super::{Column, Document, Hit, Progress, column::Matcher};
use crate::pager::table::Floor;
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
        Self::over(&doc.pages, doc.floor.as_ref(), column, direction, starts)
    }

    pub fn restart_file(&self, doc: &Document, starts: Range<u64>) -> Self {
        // A changed quote can invalidate both the selected row and the
        // earlier history entry. Keep the column and byte limits only.
        let column = Column {
            row: 0,
            restart: 0,
            ..self.column
        };
        Self::new(doc, column, self.direction, starts)
    }

    fn over(
        pages: &Pages,
        floor: Option<&Floor>,
        mut column: Column,
        direction: Direction,
        starts: Range<u64>,
    ) -> Self {
        // A reverse repeat near the end need not replay every earlier
        // row. Only a whole regular file has a restart validated from
        // its first byte.
        let suffix = direction == Direction::Backward
            && floor.is_none()
            && !pages.is_live()
            && pages.start() == 0
            && starts.start < column.restart
            && column.restart < starts.end
            && column.restart <= pages.end();
        if !suffix {
            column.restart = 0;
        }
        // A table selection is already a verified record boundary.
        let (scanner, head) = if suffix {
            (Scanner::at(column.dialect, column.restart), column.restart)
        } else if direction == Direction::Forward
            && column.row >= pages.start()
            && column.row <= starts.start
        {
            (Scanner::at(column.dialect, column.row), column.row)
        } else {
            floor.map_or_else(|| (Scanner::new(column.dialect), 0), Floor::checkpoint)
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

    /// One bounded batch. A search that began at a restart turns to the
    /// earlier rows only once the later ones hold no hit.
    pub fn step(
        &mut self,
        pages: &mut Pages,
        pattern: &Pattern,
        quotes: usize,
        waiting: &mut bool,
    ) -> io::Result<Progress> {
        let progress = self.batch(pages, pattern, quotes, waiting)?;
        if self.column.restart == 0 {
            return Ok(progress);
        }
        match progress {
            Progress::Exhausted => self.starts.end = self.column.restart,
            // Only a scan from the first byte can choose between an
            // earlier hit and the first malformed row.
            Progress::TableError(_) => (),
            other => return Ok(other),
        }
        self.column.restart = 0;
        self.scanner = Scanner::new(self.column.dialect);
        self.head = 0;
        self.index = 0;
        self.selected = None;
        self.matcher = None;
        // The caller checks for input before granting the fallback.
        Ok(Progress::Pending)
    }

    fn batch(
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
    use super::*;
    use qat_table::Dialect;
    use std::io::Write;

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

    /// Column 1 holds x at 2, 13, 15 and 29. The second row spans two
    /// lines and the third has x only in another column.
    const TABLE: &[u8] = b"a,x1,k\nb,\"m\"\"x\nx2\",k\nc,y,x\nd,x3,k\ne,q,k\n";

    fn file(name: &str, data: &[u8]) -> Pages {
        let path = std::env::temp_dir().join(format!("qat-fields-{name}-{}", std::process::id()));
        let mut file = std::fs::File::create_new(&path).expect("private input");
        std::fs::remove_file(&path).expect("unlink owned test input");
        file.write_all(data).expect("populate input");
        Pages::file(file).expect("cache")
    }

    fn column(restart: u64) -> Column {
        Column {
            file: 0,
            dialect: Dialect::Csv,
            index: 1,
            row: 7,
            end: 0,
            restart,
        }
    }

    /// Row boundaries a table could have validated before any error.
    fn boundaries(data: &[u8]) -> Vec<u64> {
        let (mut scanner, mut rest, mut out) = (Scanner::new(Dialect::Csv), data, vec![0]);
        while let Ok(Some(field)) = scanner.next(&mut rest) {
            if field.last() {
                out.push(field.next_offset());
            }
        }
        out
    }

    type Answer = Result<(u64, u64, u64), Option<u64>>;

    /// Settle one reverse search below `end`. Return the grants it took
    /// and the hit with its row, or the malformed offset if any.
    fn settle(pages: &mut Pages, restart: u64, end: u64, needle: &[u8]) -> (usize, Answer) {
        let pattern = Pattern::new(needle).expect("nonempty");
        let mut fields = Fields::over(pages, None, column(restart), Direction::Backward, 0..end);
        for grants in 1..1000 {
            let step = fields
                .step(pages, &pattern, 0, &mut false)
                .expect("readable");
            let answer = match step {
                Progress::Pending => continue,
                Progress::Found(hit) => Ok((hit.start, hit.end, fields.hit_row.expect("row"))),
                Progress::Exhausted => Err(None),
                Progress::TableError(at) => Err(Some(at)),
                _ => panic!("unexpected stop"),
            };
            return (grants, answer);
        }
        panic!("unsettled search");
    }

    #[test]
    fn a_restart_answers_like_a_scan_from_the_first_byte() {
        let mut pages = file("pins", TABLE);
        for (end, expected) in [
            (41, Ok((29, 30, 27))),
            (29, Ok((15, 16, 7))),
            (15, Ok((13, 14, 7))),
            (13, Ok((2, 3, 0))),
            (2, Err(None)),
        ] {
            assert_eq!(settle(&mut pages, 0, end, b"x"), (1, expected), "end {end}");
        }
        // The hit lies after the restart, so one grant settles it.
        assert_eq!(settle(&mut pages, 27, 41, b"x"), (1, Ok((29, 30, 27))));
        // No hit after the restart. The earlier rows wait for a second grant.
        assert_eq!(settle(&mut pages, 34, 41, b"x"), (2, Ok((29, 30, 27))));
        assert_eq!(settle(&mut pages, 40, 41, b"w"), (2, Err(None)));

        // Rows after a malformed one are unreachable from either origin.
        let broken = [TABLE, b"f,x4,k\ng,z\"z,k\nh,x5,k\n"].concat();
        for (name, data) in [("whole", TABLE.to_vec()), ("broken", broken)] {
            let mut pages = file(name, &data);
            let (mut later, mut earlier, mut malformed) = (0, 0, 0);
            let restarts = boundaries(&data);
            for needle in [&b"x"[..], b"w"] {
                for end in 0..=data.len() as u64 + 1 {
                    let (_, expected) = settle(&mut pages, 0, end, needle);
                    for &restart in &restarts {
                        let (_, answer) = settle(&mut pages, restart, end, needle);
                        assert_eq!(answer, expected, "{name} {needle:?} {restart} {end}");
                        if restart != 0 && restart < end {
                            later += usize::from(answer.is_ok_and(|hit| hit.0 >= restart));
                            earlier += usize::from(answer.is_ok_and(|hit| hit.0 < restart));
                            malformed += usize::from(matches!(answer, Err(Some(_))));
                        }
                    }
                }
            }
            assert!(later > 0 && earlier > 0, "{name} {later} {earlier}");
            assert_eq!(malformed > 0, name == "broken", "{name} {malformed}");
        }
    }

    #[test]
    fn a_malformed_suffix_keeps_the_earlier_hit_or_the_first_error() {
        let data = [TABLE, b"f,x4,k\ng,z\"z,k\nh,x5,k\n"].concat();
        let mut pages = file("suffix", &data);
        let end = data.len() as u64 + 1;
        // Row g starts at 47 and fails at its quote. No hit follows the
        // restart, so the scan from the first byte decides.
        assert_eq!(&data[47..51], b"g,z\"");
        assert_eq!(settle(&mut pages, 47, end, b"x"), (2, Ok((42, 43, 40))));
        assert_eq!(settle(&mut pages, 47, end, b"w"), (2, Err(Some(50))));
        // A hit between the restart and the error needs no fallback.
        assert_eq!(settle(&mut pages, 40, end, b"x"), (1, Ok((42, 43, 40))));
        assert_eq!(settle(&mut pages, 0, end, b"x"), (1, Ok((42, 43, 40))));
    }

    #[test]
    fn a_restart_near_the_end_skips_a_prefix_longer_than_one_grant() {
        let row = b"r,aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa,k\n";
        let mut data = row.repeat(2000);
        let restart = data.len() as u64;
        assert!(data.len() > 4 * LIMIT);
        data.extend_from_slice(b"t,x,k\nt,x,k\nu,q,k\n");
        let mut pages = file("prefix", &data);
        let (end, hit) = (
            data.len() as u64 + 1,
            (restart + 8, restart + 9, restart + 6),
        );
        assert_eq!(settle(&mut pages, restart, end, b"x"), (1, Ok(hit)));
        let (grants, answer) = settle(&mut pages, 0, end, b"x");
        assert!(grants > 1 && answer == Ok(hit), "{grants} {answer:?}");
        // A hit only in the prefix costs the short suffix first.
        let last = (restart - 4, restart - 3, restart - row.len() as u64);
        let (from_restart, answer) = settle(&mut pages, restart, end, b"a");
        assert_eq!(answer, Ok(last));
        assert_eq!(
            settle(&mut pages, 0, end, b"a"),
            (from_restart - 1, Ok(last))
        );
    }

    #[test]
    fn only_a_reverse_search_of_a_whole_regular_file_begins_at_its_restart() {
        let pages = file("origin", TABLE);
        let begin = |restart, direction, floor: Option<&Floor>, starts: Range<u64>| {
            Fields::over(&pages, floor, column(restart), direction, starts).keep()
        };
        assert_eq!(begin(27, Direction::Backward, None, 0..41), 27);
        assert_eq!(begin(40, Direction::Backward, None, 0..41), 40);
        assert_eq!(begin(0, Direction::Backward, None, 0..41), 0);
        // The bound is at or before the restart.
        assert_eq!(begin(27, Direction::Backward, None, 0..27), 0);
        assert_eq!(begin(27, Direction::Backward, None, 0..9), 0);
        // Beyond the file, a pipe floor and a forward search are unchanged.
        assert_eq!(begin(41, Direction::Backward, None, 0..42), 0);
        let floor = Floor::new(Dialect::Csv);
        assert_eq!(begin(27, Direction::Backward, Some(&floor), 0..41), 0);
        assert_eq!(begin(27, Direction::Forward, None, 8..u64::MAX), 7);
    }
}
