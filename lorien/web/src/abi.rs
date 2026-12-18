//! A read-only window onto one complete pose. A zero pointer signals refusal.
//! No caller pointers, global allocator protocol or callbacks across the borrow.
use super::{Drawing, N, Pose, Score};
use core::ptr;
use lorien::Point;
use std::cell::RefCell;

struct Player {
    score: Score,
    current: Option<Drawing>,
    result: [f64; 4],
}

thread_local! {
    static PLAYER:RefCell<Option<Player>>=RefCell::new(Score::new().ok().map(|score|Player{score,current:None,result:[0.;4]}));
}

// SAFETY: All exported symbols have unique lorien_ names in this standalone Wasm binary.
#[unsafe(no_mangle)]
pub const extern "C" fn lorien_count() -> usize {
    N
}

// SAFETY: Read-only pointer remains valid until the next successful frame on the same instance.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_pose(
    width: f64,
    height: f64,
    middle: f64,
    ends: f64,
    opening: f64,
    entry: f64,
    first: f64,
    second: f64,
    stacked: u32,
    detail: f64,
    address: f64,
) -> *const f64 {
    PLAYER.with_borrow_mut(|slot| {
        let Some(player) = slot else {
            return ptr::null();
        };
        let Ok(drawing) = player.score.draw(Pose {
            width,
            height,
            middle,
            ends,
            opening,
            entry,
            curls: [first, second],
            stacked: stacked != 0,
            detail,
            address,
        }) else {
            return ptr::null();
        };
        player
            .current
            .insert(drawing)
            .vertices
            .as_ptr()
            .cast::<f64>()
    })
}

// SAFETY: Reuses one four-number result in this instance. Copy it before another query.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_anchor(index: usize, fraction: f64) -> *const f64 {
    PLAYER.with_borrow_mut(|slot| {
        let Some(player) = slot else {
            return ptr::null();
        };
        let Some(trace) = player.current.as_ref().and_then(|d| d.traces.get(index)) else {
            return ptr::null();
        };
        let Ok(loc) = trace.line().at(fraction) else {
            return ptr::null();
        };
        player.result = [loc.point.x, loc.point.y, loc.direction.x, loc.direction.y];
        player.result.as_ptr()
    })
}

// SAFETY: Scalar input and return value only. Negative values report refusal.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_nearest(index: usize, x: f64, y: f64) -> f64 {
    PLAYER.with_borrow(|slot| {
        slot.as_ref()
            .and_then(|player| player.current.as_ref())
            .and_then(|d| d.traces.get(index))
            .and_then(|trace| trace.line().nearest(Point::new(x, y)).ok())
            .map_or(-1., |loc| loc.fraction)
    })
}

// SAFETY: Read-only samples with the same lifetime as the published frame.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_profile() -> *const f64 {
    PLAYER.with_borrow(|slot| {
        slot.as_ref()
            .and_then(|p| p.current.as_ref())
            .map_or(ptr::null(), |d| d.profile.as_ptr())
    })
}
