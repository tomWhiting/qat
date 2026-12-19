use super::bend::{Action, Bend};
use super::{BUDGET, Painter, Stroke, View};
use std::{
    cell::{Cell, RefCell},
    ffi::c_char,
    ptr,
};

thread_local! {
    static INK: RefCell<([Stroke; BUDGET],usize)> = const { RefCell::new(([[0.;8];BUDGET],0)) };
}

// SAFETY: Unique export. No pointer arguments. Copy the returned rows on
// this thread before the next draw, including a failed attempt.
#[unsafe(no_mangle)]
pub extern "C" fn ribbon_draw(w: f64, h: f64, bend: f64) -> *const f32 {
    INK.with_borrow_mut(|(out, count)| {
        *count = 0;
        let Ok(view) = View::new(w, h) else {
            return ptr::null();
        };
        let mut painter = Painter { view, out, used: 0 };
        if painter.draw(bend).is_err() {
            return ptr::null();
        }
        *count = painter.used;
        painter.out.as_ptr().cast()
    })
}

// SAFETY: Unique scalar export, zero on failed draw.
#[unsafe(no_mangle)]
pub extern "C" fn ribbon_count() -> usize {
    INK.with_borrow(|(_, count)| *count)
}

// SAFETY: Unique scalar export. Invalid input leaves the starting bend alone.
#[unsafe(no_mangle)]
pub extern "C" fn ribbon_drag(w: f64, h: f64, start: f64, dx: f64, dy: f64) -> f64 {
    View::new(w, h)
        .and_then(|v| v.move_by(start, dx, dy))
        .unwrap_or(start)
}

thread_local! {
    // Borrowed output, never the caller's state. Two views on one thread
    // can interleave operations by keeping their own two numbers.
    static RESULT: Cell<Bend> = const { Cell::new(Bend::INITIAL) };
}

fn publish(bend: Bend) -> *const Bend {
    RESULT.with(|out| {
        out.set(bend);
        out.as_ptr().cast_const()
    })
}

// SAFETY: Unique export. Copy both doubles before the next initial/action call.
#[unsafe(no_mangle)]
pub extern "C" fn ribbon_initial() -> *const Bend {
    publish(Bend::INITIAL)
}

// SAFETY: Unique export, scalars in, borrowed output as for ribbon_initial.
// Null means unavailable, unchanged or invalid. The host retains its state.
#[unsafe(no_mangle)]
pub extern "C" fn ribbon_action(value: f64, remembered: f64, op: u32, input: f64) -> *const Bend {
    let action = match op {
        0 => Action::Set(input),
        1 => Action::Increase,
        2 => Action::Decrease,
        3 => Action::FineIncrease,
        4 => Action::FineDecrease,
        5 => Action::Minimum,
        6 => Action::Maximum,
        7 => Action::Straighten,
        8 => Action::Restore,
        _ => return ptr::null(),
    };
    Bend { value, remembered }
        .after(action)
        .map_or(ptr::null(), publish)
}

// SAFETY: Unique scalar export. Hosts bind the offered operation to a control.
#[unsafe(no_mangle)]
pub const extern "C" fn ribbon_primary(value: f64) -> u32 {
    match Bend::primary(value) {
        Action::Restore => 8,
        _ => 7,
    }
}

// SAFETY: Unique export. Borrowed static UTF-8 strings, nul terminated.
#[unsafe(no_mangle)]
pub const extern "C" fn ribbon_text(value: f64, field: u32) -> *const c_char {
    let restoring = ribbon_primary(value) == 8;
    match field {
        0 => c"Bend the line",
        1 if restoring => c"Restore bend",
        1 => c"Straighten",
        2 => c"Drag the centre or use the arrows. Shift makes smaller steps. Escape cancels a drag. Press 0 to straighten or R to restore.",
        3 if restoring => c"Return to your last bend.",
        3 => c"Straighten the line and remember this bend.",
        _ => return ptr::null(),
    }.as_ptr()
}
