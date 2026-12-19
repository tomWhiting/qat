//! A read-only window onto one complete pose. A zero pointer signals refusal.
//! No caller pointers, global allocator protocol or callbacks across the borrow.
use super::{Drawing, N, Pose, Score};
use core::ptr;
use lorien::{Motion, Point};
use lorien_components::{
    navigation::{Landing, Stop},
    passage,
};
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

thread_local! {
    static SOURCES: RefCell<[f64; 7]> = const { RefCell::new([0.; 7]) };
}

// SAFETY: The result belongs to this Wasm instance until the next successful
// sources call. A rejected layout leaves the previous result alone.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_sources(w: f64, h: f64, at: f64, progress: f64) -> *const f64 {
    let Ok(s) = super::Sources::layout(w, h, at, progress) else {
        return ptr::null();
    };
    SOURCES.with_borrow_mut(|out| {
        let [first, middle, last] = s.rows;
        *out = [s.left, s.width, s.fan, s.expand, first, middle, last];
        out.as_ptr()
    })
}

const PAGE: usize = 64;
thread_local! {
    static CENTRES: RefCell<[f64; PAGE]> = const { RefCell::new([0.; PAGE]) };
}

// SAFETY: Read only the requested count before the next successful call.
// The page is host scratch space. A failed projection publishes nothing.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_rows(top: f64, height: f64, count: usize) -> *const f64 {
    let mut centres = [0.; PAGE];
    let Some(page) = centres.get_mut(..count).filter(|p| !p.is_empty()) else {
        return ptr::null();
    };
    let Ok(area) = lorien::Area::rect(Point::new(0., top), 1., height) else {
        return ptr::null();
    };
    let Ok(rows) = lorien_components::Rows::new(&area, count) else {
        return ptr::null();
    };
    for (i, y) in page.iter_mut().enumerate() {
        let Ok(point) = rows.at(i, 0.5) else {
            return ptr::null();
        };
        *y = point.y;
    }
    CENTRES.with_borrow_mut(|out| {
        *out = centres;
        out.as_ptr()
    })
}

// SAFETY: Only scalar values cross the boundary. The caller supplies the same
// ends it drew. Reject a malformed segment rather than hitting a fallback.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_distance(x: f64, y: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let query = Point::new(x, y);
    lorien::Trace::<2>::through(&[[ax, ay], [bx, by]])
        .and_then(|edge| edge.line().nearest(query))
        .map_or(f64::INFINITY, |hit| query.distance(hit.point))
}

thread_local! {
    static VIEW:RefCell<[f64;4]>=const{RefCell::new([0.;4])};
    static BOUNDARY: RefCell<[f64; 1+2*passage::CAPACITY]> = const { RefCell::new([0.;1+2*passage::CAPACITY]) };
}

// SAFETY: Instance-owned read-only view until the next successful approach.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_approach(
    width: f64,
    height: f64,
    u: f64,
    v: f64,
    ratio: f64,
    progress: f64,
    px: f64,
    py: f64,
) -> *const f64 {
    let Ok(parent) = lorien_components::passage::approach(
        Point::new(width, height),
        Point::new(u, v),
        Point::new(px, py),
        ratio,
        progress,
    ) else {
        return ptr::null();
    };
    let mid = parent.at(Point::new(0.5, 0.5));
    VIEW.with_borrow_mut(|out| {
        let a = parent.at(Point::default());
        let b = parent.at(Point::new(1., 1.));
        *out = [mid.x, mid.y, b.x - a.x, b.y - a.y];
        out.as_ptr()
    })
}

// SAFETY: Only scalar fractions cross the boundary.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_span(v: f64, progress: f64) -> f64 {
    passage::span(v, progress).unwrap_or(f64::NAN)
}

// SAFETY: Read the pair count and that many pairs before the next successful perimeter.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_perimeter(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    progress: f64,
) -> *const f64 {
    let Ok(trace) = lorien_components::passage::perimeter(
        Point::new(x, y),
        Point::new(width, height),
        progress,
    ) else {
        return ptr::null();
    };
    BOUNDARY.with_borrow_mut(|out| {
        let mut n = 0_u16;
        trace.line().walk(|p, _| {
            let i = usize::from(n) * 2;
            out[i + 1] = p.x;
            out[i + 2] = p.y;
            n += 1;
        });
        out[0] = f64::from(n);
        out.as_ptr()
    })
}

// SAFETY: Only scalar inputs. Copy the three numbers before the next
// successful branch on this instance. A rejected movement publishes nothing.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_branch(x: f64, y: f64, u: f64, v: f64, progress: f64) -> *const f64 {
    thread_local! {static BRANCH:RefCell<[f64;3]>=const{RefCell::new([0.;3])};}
    let source = Point::new(x, y);
    let Ok(child) = Motion::from_point(source)
        .and_then(|motion| motion.at(0.))
        .and_then(|[parent]| parent.branch(Point::new(u, v), progress))
    else {
        return ptr::null();
    };
    BRANCH.with_borrow_mut(|out| {
        *out = [child.point().x, child.point().y, child.separation()];
        out.as_ptr()
    })
}

// Endpoints must meet their actual stations before any prefix is exposed.
// The route budget covers both the overview and the moving local curves.
const LIMIT: usize = 256;
thread_local! {
    static ROUTE: RefCell<[[f64;2]; LIMIT]> = const { RefCell::new([[f64::NAN;2];LIMIT]) };
    static VISIBLE: RefCell<[f64;1+2*LIMIT]> = const { RefCell::new([0.;1+2*LIMIT]) };
}

// SAFETY: The single-threaded Wasm host writes only the array of doubles
// between calls. No pointer supplied by the caller is dereferenced.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_route_input() -> *mut f64 {
    ROUTE.with_borrow_mut(|buf| {
        buf.fill([f64::NAN; 2]);
        buf.as_mut_ptr().cast()
    })
}

fn incident(centre: Point, radius: f64, p: Point) -> bool {
    // JS trim intersects a circle with a segment in logical pixels.
    (0.0..=1e6).contains(&radius) && (p.distance(centre) - radius).abs() <= 1e-7
}

// SAFETY: As with the contour, read the count then the coordinate pairs
// until the next successful result. Validation precedes the first write.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_route(
    size: usize,
    from_x: f64,
    from_y: f64,
    from_radius: f64,
    to_x: f64,
    to_y: f64,
    to_radius: f64,
    progress: f64,
) -> *const f64 {
    ROUTE.with_borrow(|input| {
        let Some(points) = input.get(..size) else {
            return ptr::null();
        };
        let mut knots = [lorien::Knot::default(); LIMIT];
        let Ok(line) = lorien::Line::through(&mut knots, points) else {
            return ptr::null();
        };
        let first = Point::from(points[0]);
        let last = Point::from(points[size - 1]);
        if !incident(Point::new(from_x, from_y), from_radius, first)
            || !incident(Point::new(to_x, to_y), to_radius, last)
        {
            return ptr::null();
        }
        let Ok([start]) = Motion::from_point(first).and_then(|m| m.at(0.)) else {
            return ptr::null();
        };
        VISIBLE.with_borrow_mut(|out| {
            let mut count = 0u16;
            let result = start.follow(line, progress, |p| {
                let i = 1 + 2 * usize::from(count);
                out[i] = p.point().x;
                out[i + 1] = p.point().y;
                count += 1;
            });
            if result.is_err() {
                return ptr::null();
            }
            out[0] = f64::from(count);
            out.as_ptr()
        })
    })
}

// One instance per Station study. Addresses are fractions of the allotted
// view, so resizing need not discard the journey. The first three children
// carry the activity strokes. Their captions separate on entering Console.
// The last three parts are rail endpoints. The host binds them to a visit.
const PARTS: usize = 10;
type Station = lorien_components::Composition<u8, PARTS, 2>;

fn station() -> Result<Station, lorien::Error> {
    use lorien::Target::{At, Joined};
    let at = |x, y| At(Point::new(x, y));
    let ids = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    let mut s = Station::new(Point::new(0.5, 0.5), ids)?;
    s.plan(
        ids,
        &[
            [
                at(0.14, 0.5),
                at(0.49, 0.2),
                at(0.61, 0.2),
                at(0.73, 0.2),
                Joined(1),
                Joined(2),
                Joined(3),
                at(0.83, 0.2),
                at(0.83, 0.5),
                at(0.83, 0.8),
            ],
            [
                at(0.14, 0.19),
                at(0.28, 0.45),
                at(0.505, 0.45),
                at(0.73, 0.45),
                at(0.28, 0.505),
                at(0.505, 0.505),
                at(0.73, 0.505),
                at(0.83, 0.10),
                at(0.83, 0.224),
                at(0.83, 0.348),
            ],
        ],
    )?;
    Ok(s)
}

thread_local! {
    static STATION: RefCell<Option<(Station, [[f64; 3]; PARTS])>> =
        RefCell::new(station().ok().map(|s| (s, [[0.; 3]; PARTS])));
}

// SAFETY: Unique symbol. Ten borrowed (x, y, separation) triples remain
// readable until the next accepted Station frame on the same Wasm instance.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_station(progress: f64) -> *const f64 {
    STATION.with_borrow_mut(|state| {
        let Some((s, packet)) = state else {
            return ptr::null();
        };
        let Ok(frame) = s.present(progress, |parts| {
            Ok(parts.map(|(_, part)| {
                let p = part.point();
                [p.x, p.y, part.separation()]
            }))
        }) else {
            return ptr::null();
        };
        *packet = frame;
        packet.as_ptr().cast()
    })
}

// SAFETY: Unique symbol. The host supplies a hit id, never a pointer.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_station_press(hit: u32) -> bool {
    STATION.with_borrow_mut(|state| {
        state
            .as_mut()
            .is_some_and(|(s, _)| s.press(|id, _, _| u32::from(id) == hit).is_some())
    })
}

// SAFETY: Unique symbol. A miss consumes the press too.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_station_release(hit: u32) -> bool {
    STATION.with_borrow_mut(|state| {
        state.as_mut().and_then(|(s, _)| s.release()).map(u32::from) == Some(hit)
    })
}

// SAFETY: Unique symbol. Only the current instance's gesture changes.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_station_cancel() {
    STATION.with_borrow_mut(|state| {
        if let Some((s, _)) = state {
            s.cancel();
        }
    });
}

// One active wheel stream per viewport. A delayed event from a replaced
// landing must never advance the next one.
thread_local! {
    static WHEEL: RefCell<(u32, Option<Landing>)> = const { RefCell::new((0, None)) };
}

// SAFETY: Scalar arguments and an instance-local handle. Zero refuses the start.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_land(
    peak: f64,
    now: f64,
    cancelled: u32,
    dead_zone: f64,
    hold: f64,
) -> u32 {
    let Ok(next) = Stop::new(dead_zone, hold).and_then(|stop| stop.land(peak, now, cancelled != 0))
    else {
        return 0;
    };
    WHEEL.with_borrow_mut(|(id, slot)| {
        let Some(key) = id.checked_add(1) else {
            return 0;
        };
        *id = key;
        *slot = Some(next);
        key
    })
}

// SAFETY: Scalar input only. A stale handle cannot access another stream.
#[unsafe(no_mangle)]
pub extern "C" fn lorien_roll(key: u32, delta: f64, now: f64, moving: u32) -> f64 {
    WHEEL.with_borrow_mut(|(id, slot)| {
        if key != *id {
            return 0.;
        }
        slot.as_mut()
            .and_then(|s| s.roll(delta, now, moving != 0).ok())
            .unwrap_or(0.)
    })
}
