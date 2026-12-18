//! One buffer per thread or Wasm instance. The host paints only a complete set of lines.
use super::{Area, N, Point, Stroke, drag, draw};
use std::{cell::RefCell, ptr};

const ROWS: usize = 3 + 4 * 18;
thread_local! {
    static INK: RefCell<[Stroke; ROWS]> = const { RefCell::new([[[0.; 2]; N]; ROWS]) };
}

// SAFETY: Unique export. Read the returned coordinates before the next draw attempt.
#[unsafe(no_mangle)]
pub extern "C" fn weave_draw(
    width: f64,
    height: f64,
    bend: f64,
    branch: f64,
    fork: f64,
) -> *const f64 {
    let Ok(page) = Area::rect(Point::default(), width, height) else {
        return ptr::null();
    };
    INK.with_borrow_mut(|out| {
        if draw(&page, [bend, branch, fork], out).is_ok() {
            out.as_ptr().cast()
        } else {
            ptr::null()
        }
    })
}

// SAFETY: Unique scalar export. Negative signals refusal.
#[unsafe(no_mangle)]
pub extern "C" fn weave_place(
    width: f64,
    height: f64,
    bend: f64,
    branch: f64,
    fork: f64,
    index: u32,
    x: f64,
    y: f64,
) -> f64 {
    Area::rect(Point::default(), width, height)
        .and_then(|page| drag(&page, [bend, branch, fork], index, Point::new(x, y)))
        .unwrap_or(-1.)
}

// SAFETY: Unique scalar exports describe the read-only buffer's dimensions.
#[unsafe(no_mangle)]
pub const extern "C" fn weave_rows() -> usize {
    ROWS
}
// SAFETY: Unique scalar export with no arguments.
#[unsafe(no_mangle)]
pub const extern "C" fn weave_count() -> usize {
    N
}
