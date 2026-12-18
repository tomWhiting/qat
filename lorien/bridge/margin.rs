//! Two single-margin hosts. Each thread or Wasm instance owns its buffers.
//! Consume the returned data before another call on the same thread.
//! The host never passes pointers or gives up ownership of the text.
use core::ptr;
use lorien_components::{Margin, margin::Tuck};
use std::cell::RefCell;

thread_local! {static MARGIN:RefCell<[f64;18]>=const{RefCell::new([0.;18])};}

// SAFETY: Independent read-only buffer of 18 numbers valid until the next layout call.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_margin(
    width: f64,
    height: f64,
    tools: f64,
    note: f64,
    full: f64,
    push: f64,
    tuck: f64,
) -> *const f64 {
    let Ok(view) = (Margin {
        width,
        height,
        tools,
        note,
        full,
        push,
        tuck,
    })
    .layout() else {
        return ptr::null();
    };
    MARGIN.with_borrow_mut(|buf| {
        buf[..4].copy_from_slice(&view.work);
        buf[4..8].copy_from_slice(&view.sheet);
        for (chunk, p) in buf[8..16].as_chunks_mut::<2>().0.iter_mut().zip([
            view.launcher,
            view.expand,
            view.mark,
            view.write,
        ]) {
            chunk.copy_from_slice(&[p.x, p.y]);
        }
        buf[16] = f64::from(view.bottom);
        buf[17] = f64::from(view.can_push);
        buf.as_ptr()
    })
}

// The bookmark stores UTF-16 start and end, direction (0 none, 1 forward,
// 2 backward) and scroll offset. Neither host sends text through the bridge.
type Place = [f64; 4];
thread_local! {
    static SHEET: RefCell<Tuck<Place>> = const { RefCell::new(Tuck::new()) };
    static LANDING: RefCell<Place> = const { RefCell::new([0.;4]) };
}

// SAFETY: Unique symbol. Only scalar arguments cross this boundary.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_tuck(start: u32, end: u32, direction: u32, scroll: f64) -> bool {
    if start > end || direction > 2 || !scroll.is_finite() {
        return false;
    }
    SHEET.with_borrow_mut(|s| s.park([start.into(), end.into(), direction.into(), scroll]));
    true
}

// SAFETY: Unique symbol. Scalar return only.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_parked() -> bool {
    SHEET.with_borrow(Tuck::parked)
}

// SAFETY: Unique symbol. Scalar return only.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_reveal() -> bool {
    SHEET.with_borrow_mut(Tuck::reveal)
}

// SAFETY: Unique symbol. Result points to four thread-local values until
// the next successful landing or thread exit. No pointers are accepted.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_landing() -> *const f64 {
    let Some(place) = SHEET.with_borrow_mut(Tuck::take_return) else {
        return ptr::null();
    };
    LANDING.with_borrow_mut(|values| {
        *values = place;
        values.as_ptr()
    })
}

// SAFETY: Unique symbol. No pointers or parameters. A fresh interaction
// supersedes a pending return. Activity while parked leaves the bookmark alone.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_intervene() {
    SHEET.with_borrow_mut(Tuck::take_return);
}

// SAFETY: Unique symbol. No pointers or parameters.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_close_margin() {
    SHEET.set(Tuck::new());
}
