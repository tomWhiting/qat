//! Filter membership is existential. An error before the first truthy
//! result keeps the source row accessible with a diagnostic. Retain only
//! the viewport and one reusable record buffer, even for a sparse match.
use super::reverse::{Reverse, Step};
use super::{Action, LIMIT, Pages, Place, View, project};
use lodestone_jq::{Error, Limits, Query};
use lodestone_json::{CHECKPOINT_BYTES, ParseError, Value};
use std::io;
use std::ops::Range;

enum Decision {
    Keep,
    Omit,
    Notice(&'static str),
    Retry,
}

fn decide(query: &Query<'_>, bytes: &[u8], stop: &mut impl FnMut() -> bool) -> Decision {
    let input = match Value::parse_with(bytes, &mut *stop) {
        Ok(value) => value,
        Err(ParseError::Cancelled) => return Decision::Retry,
        Err(ParseError::Invalid(lodestone_json::Error::Syntax(_))) => {
            return Decision::Notice("malformed");
        }
        Err(ParseError::Invalid(lodestone_json::Error::Depth(_))) => {
            return Decision::Notice("depth → source");
        }
    };
    let mut run = query.run(input, Limits::default());
    loop {
        match run.pull(&mut *stop) {
            Ok(Some(item)) if matches!(item.raw(), b"null" | b"false") => (),
            Ok(Some(_)) => return Decision::Keep,
            Ok(None) => return Decision::Omit,
            Err(Error::Cancelled) => return Decision::Retry,
            Err(Error::InputBytes) => return Decision::Notice("filter byte limit"),
            Err(Error::Work) => return Decision::Notice("filter work limit"),
            Err(Error::Outputs) => return Decision::Notice("filter output limit"),
            Err(Error::Type { .. }) => return Decision::Notice("filter type"),
            Err(Error::ObjectIteration { .. }) => return Decision::Notice("filter object order"),
        }
    }
}

struct Seek {
    walk: Reverse,
    remaining: usize,
    number: Option<u64>,
    found: Option<(u64, Option<u64>)>,
    retry: Option<Range<u64>>,
}

impl Seek {
    const fn new(before: u64, remaining: usize, number: Option<u64>) -> Self {
        Self {
            walk: Reverse::new(before),
            remaining,
            number,
            found: None,
            retry: None,
        }
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "bounded prompt and one reusable input, allocated only for records larger than one window"
)]
pub(super) struct Filter {
    text: Vec<u8>,
    buffer: Vec<u8>,
    rank: u64,
    seek: Option<Seek>,
    searched_prefix: bool,
}

impl Filter {
    #[expect(
        clippy::disallowed_types,
        reason = "move the bounded prompt, defer allocating record storage"
    )]
    pub(super) const fn new(text: Vec<u8>) -> Self {
        Self {
            text,
            buffer: Vec::new(),
            rank: 0,
            seek: None,
            searched_prefix: false,
        }
    }

    pub(super) const fn seeking(&self) -> bool {
        self.seek.is_some()
    }

    pub(super) const fn reset(&mut self) {
        self.rank = 0;
        self.seek = None;
        self.searched_prefix = false;
    }

    pub(super) const fn previous(&mut self, steps: usize, top: &Place) {
        if let Some(seek) = &mut self.seek {
            seek.remaining = seek.remaining.saturating_add(steps);
        } else {
            self.seek = Some(Seek::new(top.byte, steps, top.number));
        }
    }

    pub(super) fn navigate(
        &mut self,
        view: &mut View,
        key: Action,
        pages: &mut Pages,
        top: &mut Place,
        height: usize,
    ) -> io::Result<()> {
        match key {
            Action::End => {
                view.back = None;
                view.ahead = 0;
                self.seek = Some(Seek::new(pages.end(), 1, None));
            }
            Action::Down | Action::PageDown => {
                if key == Action::PageDown
                    && pages.paused(top.byte)
                    && !view.busy
                    && view.rows.len() <= height
                {
                    // Space releases the rejected prefix as well as any
                    // visible rows. Never treat an expired tail as a value.
                    if view.start > top.byte {
                        top.number = top
                            .number
                            .map(|n| n + (self.rank - view.rows.first().map_or(0, |row| row.rank)));
                        top.byte = view.start;
                        view.rows.clear();
                        view.busy = true;
                    } else if view.rows.is_empty() {
                        view.forward(true, 0, pages, top)?;
                    }
                    self.rank = 0;
                    // Never rewind into history that Space just released.
                    self.searched_prefix = true;
                    return Ok(());
                }
                view.ahead =
                    view.ahead
                        .saturating_add(if key == Action::Down { 1 } else { height });
            }
            _ => unreachable!(),
        }
        view.busy = true;
        Ok(())
    }

    fn slide(&mut self, view: &mut View, pages: &mut Pages, top: &mut Place) -> io::Result<()> {
        let steps = view.ahead.min(view.rows.len().saturating_sub(1));
        if steps == 0 {
            return Ok(());
        }
        let row = &view.rows[steps];
        top.byte = row.at;
        top.number = top.number.map(|n| n + (row.rank - view.rows[0].rank));
        let remaining = view.ahead - steps;
        if row.notice == Some(project::REBASE) {
            view.reposition(top.byte, pages)?;
            self.reset();
        } else {
            view.rows.drain(..steps);
        }
        view.ahead = remaining;
        Ok(())
    }

    pub(super) fn advance(
        &mut self,
        view: &mut View,
        pages: &mut Pages,
        top: &mut Place,
        height: usize,
        stop: &mut impl FnMut() -> bool,
    ) -> io::Result<bool> {
        pages.verify()?;
        let old = (top.byte, view.rows.len());
        let mut budget = 4 * LIMIT;
        if self.seek.is_none() {
            self.slide(view, pages, top)?;
        }
        // Instructions borrow their literals. Bind once per batch to
        // avoid a self-reference or heap-owned instructions per row.
        let query = Query::compile(str::from_utf8(&self.text).expect("validated UTF-8"))
            .expect("validated query");
        let mut batch = Batch {
            query,
            buffer: &mut self.buffer,
            stop,
        };
        if let Some(seek) = &mut self.seek {
            if !batch.backward(seek, pages, &mut budget)? {
                return Ok(false);
            }
            let found = seek.found;
            self.seek = None;
            self.searched_prefix = true;
            if let Some((at, number)) = found {
                top.byte = at;
                top.number = number;
                let ahead = view.ahead;
                view.reposition(at, pages)?;
                view.ahead = ahead;
                self.rank = 0;
            }
            return Ok(true);
        }
        for _ in 0..256 {
            if view.rows.len() >= height || budget == 0 {
                break;
            }
            let Some(end) = forward(view, pages, &mut budget)? else {
                break;
            };
            let decision = if let Some(note) = view.pending.notice {
                Decision::Notice(note)
            } else {
                batch.evaluate(pages, view.start..end, Some(&mut view.pending))?
            };
            if matches!(decision, Decision::Retry) {
                break;
            }
            view.cursor = end;
            if matches!(decision, Decision::Omit) {
                view.start = end;
            } else {
                if let Decision::Notice(note) = decision {
                    view.pending.notice = Some(note);
                }
                if view.rows.is_empty() {
                    top.byte = view.start;
                    top.number = top.number.map(|n| n + self.rank);
                }
                view.commit(pages)?;
                view.rows.last_mut().expect("committed").rank = self.rank;
            }
            self.rank += 1;
            if view.ahead > 0 && view.rows.len() > 1 {
                break;
            }
        }
        self.slide(view, pages, top)?;
        view.busy = view.rows.len() < height
            && (view.cursor < pages.end() || !pages.is_live() && view.cursor > view.start);
        if !view.busy {
            view.ahead = 0;
            if view.rows.is_empty() && top.byte > pages.start() && !self.searched_prefix {
                self.seek = Some(Seek::new(top.byte, 1, top.number));
                view.busy = true;
            }
        }
        Ok(!view.busy || old != (top.byte, view.rows.len()))
    }
}

// Advance the LF search independently of evaluation. Leave the final
// segment unconsumed until the decision commits, so a key can interrupt it.
fn forward(view: &mut View, pages: &mut Pages, budget: &mut usize) -> io::Result<Option<u64>> {
    while view.cursor < pages.end() && *budget > 0 {
        let bytes = pages.window(view.cursor)?;
        let n = bytes.len().min(*budget);
        if let Some(i) = bytes[..n].iter().position(|&b| b == b'\n') {
            *budget -= i + 1;
            return Ok(Some(view.cursor + i as u64 + 1));
        }
        view.cursor += n as u64;
        *budget -= n;
    }
    Ok(
        (view.cursor == pages.end() && !pages.is_live() && view.cursor > view.start)
            .then_some(view.cursor),
    )
}

struct Batch<'a, F> {
    query: Query<'a>,
    #[expect(
        clippy::disallowed_types,
        reason = "reuse the filter's bounded record buffer across batches"
    )]
    buffer: &'a mut Vec<u8>,
    stop: &'a mut F,
}

impl<F: FnMut() -> bool> Batch<'_, F> {
    fn evaluate(
        &mut self,
        pages: &mut Pages,
        row: Range<u64>,
        pending: Option<&mut project::Pending>,
    ) -> io::Result<Decision> {
        let lf = pages.window(row.end - 1)?[0] == b'\n';
        if !lf && (pages.is_live() || row.end < pages.end()) {
            return Ok(Decision::Omit);
        }
        let len = row.end - row.start - u64::from(lf);
        if len > Limits::default().input_bytes as u64 {
            return Ok(Decision::Notice("filter byte limit"));
        }
        let n = usize::try_from(len).expect("bounded record");
        let bytes = if n <= LIMIT {
            &pages.window(row.start)?[..n]
        } else {
            self.buffer.clear();
            self.buffer.try_reserve_exact(n).map_err(io::Error::other)?;
            while self.buffer.len() < n {
                if (self.stop)() {
                    return Ok(Decision::Retry);
                }
                let part = pages.window(row.start + self.buffer.len() as u64)?;
                self.buffer
                    .extend_from_slice(&part[..part.len().min(n - self.buffer.len())]);
            }
            self.buffer.as_slice()
        };
        let decision = decide(&self.query, bytes, self.stop);
        if let Some(pending) = pending
            && matches!(decision, Decision::Keep)
        {
            for part in bytes.chunks(CHECKPOINT_BYTES) {
                if (self.stop)() {
                    pending.reset(false);
                    return Ok(Decision::Retry);
                }
                pending.feed(Some(part));
            }
        }
        Ok(decision)
    }

    fn backward(
        &mut self,
        seek: &mut Seek,
        pages: &mut Pages,
        budget: &mut usize,
    ) -> io::Result<bool> {
        for _ in 0..256 {
            let range = match seek.retry.take() {
                Some(row) => row,
                None => match seek.walk.next(pages, budget)? {
                    Step::Row(row) => row,
                    Step::Yield => return Ok(false),
                    Step::End | Step::Expired => return Ok(true),
                },
            };
            let decision = self.evaluate(pages, range.clone(), None)?;
            if matches!(decision, Decision::Retry) {
                seek.retry = Some(range);
                return Ok(false);
            }
            seek.number = seek.number.and_then(|n| n.checked_sub(1));
            if !matches!(decision, Decision::Omit) {
                seek.found = Some((range.start, seek.number));
                seek.remaining -= 1;
                if seek.remaining == 0 {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pager::table::TablePrefs;
    use qat_terminal::Size;

    const SIZE: Size = Size { rows: 7, cols: 80 };

    fn table() -> (View, Place) {
        let prefs = TablePrefs {
            row: true,
            column: true,
            detail: crate::config::Settings::default().detail,
        };
        let mut view = View::new(0, prefs).expect("table");
        view.active = true;
        let top = Place {
            file: 0,
            header: false,
            byte: 0,
            number: Some(1),
            anchor: 0,
        };
        (view, top)
    }

    fn settle(view: &mut View, pages: &mut Pages, top: &mut Place) {
        for _ in 0..64 {
            if !view.busy {
                return;
            }
            view.advance(pages, top, SIZE, &mut || false).expect("scan");
        }
        panic!("scan did not settle");
    }

    #[test]
    fn a_reversal_observes_the_boundary_even_during_a_scan() {
        for filtered in [false, true] {
            let mut data = b"true\n".to_vec();
            if filtered {
                data.extend_from_slice(b"true\n");
                data.extend_from_slice(&b"false\n".repeat(2048));
            } else {
                data.resize(6 * LIMIT * 4, b' ');
                data.extend_from_slice(b"true\n");
            }
            let mut pages = Pages::live().expect("history");
            let mut input = data.as_slice();
            while pages.is_live() {
                pages.ingest(&mut input, 0).expect("feed");
            }
            for burst in [false, true] {
                let (mut view, mut top) = table();
                if filtered {
                    view.activate(b".".to_vec());
                }
                view.reset(0, &mut pages).expect("open");
                view.advance(&mut pages, &mut top, SIZE, &mut || false)
                    .expect("start");
                for key in [Action::Down, Action::Down, Action::Up] {
                    view.navigate(key, &mut pages, &mut top, SIZE)
                        .expect("move");
                    view.advance(&mut pages, &mut top, SIZE, &mut || false)
                        .expect("turn");
                    if !burst {
                        settle(&mut view, &mut pages, &mut top);
                    }
                }
                settle(&mut view, &mut pages, &mut top);
                assert_eq!(
                    (top.byte, top.number),
                    (0, Some(1)),
                    "burst {burst}, filter {filtered}"
                );
            }
        }
    }

    #[test]
    fn space_can_release_the_last_match_to_unblock_live_input() {
        let mut pages = Pages::live().expect("history");
        pages.ingest(&mut &b"true\n"[..], 0).expect("first row");
        while !pages.paused(0) {
            pages.ingest(&mut io::repeat(b' '), 0).expect("pending row");
        }
        let (mut view, mut top) = table();
        view.replace(b".".to_vec(), 0, &mut pages).expect("filter");
        settle(&mut view, &mut pages, &mut top);
        assert_eq!(view.rows.len(), 1);
        view.navigate(Action::PageDown, &mut pages, &mut top, SIZE)
            .expect("release");
        settle(&mut view, &mut pages, &mut top);
        assert_eq!((top.byte, top.number), (5, Some(2)));
        assert!(!pages.paused(top.byte));
        pages.ingest(&mut &b"0\n"[..], top.byte).expect("resume");
        view.busy = true;
        settle(&mut view, &mut pages, &mut top);
        assert_eq!(view.rows[0].at, 5);
        assert!(view.rows[0].notice.is_none());
    }
}
