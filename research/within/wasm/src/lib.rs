//! A single document per Wasm instance. Projections take a distance, never a clock.
mod paint;
mod sheet;

use paint::{Mark, Screen};
use sheet::{HEIGHT, PAD, Sheet, View};
use std::cell::RefCell;

#[cfg(test)]
mod tests;

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "One reusable visible draw batch per Wasm instance"
)]
struct Page {
    doc: Sheet,
    live: View,
    sheet: View,
    origin: View,
    marks: Vec<Mark>,
}
thread_local! { static PAGE: RefCell<Page> = RefCell::new(Page::default()); }

// All exports have distinct names in this standalone module. The host writes
// into the returned slice before making another call. It never supplies a pointer.
#[unsafe(no_mangle)]
pub extern "C" fn buffer(query: bool, len: usize) -> *mut u16 {
    PAGE.with_borrow_mut(|p| {
        let v = if query {
            &mut p.doc.query
        } else {
            &mut p.doc.text
        };
        v.resize(len, 0);
        v.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn index() -> usize {
    PAGE.with_borrow_mut(|p| {
        p.doc.index();
        p.doc.starts.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn search() -> usize {
    PAGE.with_borrow_mut(|p| {
        p.doc.search();
        p.doc.matches.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rank(at: usize) -> usize {
    PAGE.with_borrow(|p| p.doc.matches.partition_point(|&m| m < at))
}

#[unsafe(no_mangle)]
pub extern "C" fn occurrence(i: usize) -> usize {
    PAGE.with_borrow(|p| p.doc.matches[i])
}

#[unsafe(no_mangle)]
pub extern "C" fn line(at: usize) -> usize {
    PAGE.with_borrow(|p| p.doc.line(at))
}

#[unsafe(no_mangle)]
pub extern "C" fn beginning(i: usize) -> usize {
    PAGE.with_borrow(|p| p.doc.starts[i])
}

#[unsafe(no_mangle)]
pub extern "C" fn column(at: usize) -> usize {
    PAGE.with_borrow(|p| {
        let start = p.doc.starts[p.doc.line(at)];
        p.doc.text[start..at]
            .iter()
            .copied()
            .fold(0, paint::advance)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hit(y: f32) -> usize {
    PAGE.with_borrow(|p| p.sheet.hit(y, p.doc.starts.len()))
}

#[unsafe(no_mangle)]
pub extern "C" fn hold(at: usize, scroll: f32, height: f32) -> usize {
    PAGE.with_borrow(|p| {
        let i = p.doc.line(at);
        let y = PAD + i as f32 * HEIGHT - scroll;
        if y >= 0. && y + HEIGHT <= height {
            i
        } else {
            (((scroll + height / 2. - PAD) / HEIGHT) as usize).min(p.doc.starts.len() - 1)
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn landing(i: usize, height: f32) -> f32 {
    PAGE.with_borrow(|p| {
        let y = p.live.y(i).clamp(PAD, (height - PAD - HEIGHT).max(PAD));
        let limit = (2. * PAD + p.doc.starts.len() as f32 * HEIGHT - height).max(0.);
        (PAD + i as f32 * HEIGHT - y).clamp(0., limit)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn frame(
    held: usize,
    scroll: f32,
    left: f32,
    width: f32,
    height: f32,
    cell: f32,
    start: usize,
    end: usize,
    distance: f32,
    trip: f32,
    inspect: usize,
) -> usize {
    PAGE.with_borrow_mut(|p| {
        p.live = if trip >= 0. {
            p.origin.towards(scroll, trip)
        } else {
            p.sheet = View::at(p.doc.starts.len(), held, scroll, height, distance);
            if inspect < p.doc.starts.len() {
                p.sheet.inspect(inspect, height)
            } else {
                p.sheet
            }
        };
        let screen = Screen {
            width,
            height,
            left,
            cell,
            selection: (start, end),
        };
        screen.paint(&p.doc, p.live, &mut p.marks);
        p.marks.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn marks() -> *const Mark {
    PAGE.with_borrow(|p| p.marks.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn depart() {
    PAGE.with_borrow_mut(|p| p.origin = p.live)
}

// Preserve the return position across an unambiguous edit outside it.
// Insertion at its start travels with the existing text.
#[unsafe(no_mangle)]
pub extern "C" fn rebase(a: i32, b: i32, from: i32, to: i32, delta: i32) -> i32 {
    if to <= a {
        a + delta
    } else if from >= b {
        a
    } else {
        -1
    }
}
