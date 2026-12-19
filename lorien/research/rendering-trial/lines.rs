//! Two services share both ends. The line itself names the journey.
//! The two hosts receive only drawing data and stable action numbers.
#[expect(
    dead_code,
    reason = "This trial consumes a subset of a separate caller’s public operations."
)]
#[path = "../../components/tests/composition_trial/model.rs"]
mod composition;
#[expect(
    dead_code,
    reason = "This trial consumes a subset of a separate caller’s public operations."
)]
#[path = "../../components/tests/continuity_trial/mod.rs"]
mod continuity;
#[expect(
    dead_code,
    reason = "This trial consumes a subset of a separate caller’s public operations."
)]
#[path = "../../components/tests/relationships_trial/query.rs"]
mod disco;
#[expect(
    dead_code,
    reason = "This trial consumes a subset of a separate caller’s public operations."
)]
#[path = "../../components/tests/navigation_trial/route.rs"]
mod navigation;

use super::{
    BASE, Caption, Error, Frame, GOLD, MINT, Point, RefCell, TOGGLE, passage, read, screen, unit,
    valid,
};
use composition::Offer;
use continuity::{KNOTS, Piece};
use disco::{Address, Direction, Link, Lookup, Question, Source, page};
use lorien::{Knot, Placement, Trace};
use navigation::{Route, Step};
use std::fmt::Write;

const BLUE: [f32; 3] = [0.54, 0.72, 1.];
const PALE: [f32; 3] = [0.88, 0.93, 0.98];
const STOPS: [(&str, u8); 7] = [
    ("Quay", 3),
    ("Park", 6),
    ("Lake", 9),
    ("Pier", 4),
    ("Mill", 8),
    ("Hill", 12),
    ("Arts", 16),
];
const FROM: Question = Question {
    subject: 17,
    direction: Direction::Outgoing,
};
#[derive(Clone, Copy)]
struct Service {
    id: u64,
    name: &'static str,
    minutes: u8,
    first: i32,
    last: i32,
    colour: [f32; 3],
}
impl Service {
    fn fraction(self, n: i32) -> f64 {
        f64::from(n - self.first + 1) / f64::from(self.last - self.first + 2)
    }
}
const fn stop(address: Address, n: i32) -> Offer<Address, i32> {
    Offer {
        subject: address,
        action: n,
        effect: "Inspect this stop",
        help: "Follow the same service to the museum",
    }
}
const EXPRESS: Service = Service {
    id: 101,
    name: "Express",
    minutes: 12,
    first: 1,
    last: 3,
    colour: MINT,
};
const LOCAL: Service = Service {
    id: 102,
    name: "Local",
    minutes: 20,
    first: 4,
    last: 7,
    colour: BLUE,
};
struct Board([Option<Service>; 2]);
const BOARD: Board = Board([Some(EXPRESS), Some(LOCAL)]);
impl Source for Board {
    type Basis = Service;
    fn count(&self, q: Question) -> usize {
        if q == FROM {
            self.0.iter().flatten().count()
        } else {
            0
        }
    }
    fn read(&self, q: Question, k: Lookup) -> Option<(Link, Service)> {
        if q != FROM {
            return None;
        }
        let mut permitted = self.0.into_iter().flatten();
        let s = match k {
            Lookup::Row(j) => permitted.nth(j),
            Lookup::Id(id) => permitted.find(|s| s.id == id),
        }?;
        Some((
            Link {
                id: s.id,
                from: 17,
                to: 40,
            },
            s,
        ))
    }
}
const fn service(state: i32) -> Service {
    if state.abs() <= 3 { EXPRESS } else { LOCAL }
}

// A choice is a relationship. Neither the destination nor its current
// position identifies the chosen train. The route retains the boarding stop.
struct Trip {
    route: Route<Option<Address>, i32>,
    serial: u64,
}
impl Trip {
    const fn new() -> Self {
        Self {
            route: Route::new(None),
            serial: 0,
        }
    }
    fn go(&mut self, step: Step<Option<Address>, i32>, board: &Board) -> Option<i32> {
        self.serial = self.serial.checked_add(1)?;
        let id = self.serial;
        self.route.begin(id, step).ok()?;
        let target = self
            .route
            .arrive(id, |to| to.is_none_or(|a| a.open(board).is_some()))
            .ok()?;
        match step {
            Step::Back => self.route.restore(id).map(|v| -v),
            Step::Enter { leaving, .. } => target.map(|_| leaving),
        }
    }
    fn action(&mut self, state: i32, op: i32) -> i32 {
        let s = service(state);
        if state < 0 {
            let pick = match op {
                -3 => return -5,
                -4 => return -2,
                TOGGLE | -5 => -state,
                1..=7 => op,
                _ => return state,
            };
            let Some(choices) = page::<2, _>(&BOARD, FROM, 0) else {
                return state;
            };
            let Some((address, _)) = choices
                .rows
                .into_iter()
                .flatten()
                .find(|(_, svc)| svc.id == service(pick).id)
            else {
                return state;
            };
            return self
                .go(
                    Step::Enter {
                        to: Some(address),
                        leaving: pick,
                    },
                    &BOARD,
                )
                .unwrap_or(state);
        }
        match op {
            TOGGLE | -2 => self.go(Step::Back, &BOARD).unwrap_or(state),
            -3 => (state + 1).min(s.last),
            -4 => (state - 1).max(s.first),
            n if (s.first..=s.last).contains(&n) => n,
            1..=7 => {
                let at = self.go(Step::Back, &BOARD).unwrap_or(state);
                if at < 0 { self.action(at, op) } else { state }
            }
            _ => state,
        }
    }
}
#[expect(
    unsafe_code,
    reason = "Read-only scalar shared by the two trial hosts."
)]
#[unsafe(no_mangle)]
pub const extern "C" fn trial_goal(state: i32) -> f64 {
    if state <= 0 {
        0.
    } else if state <= 3 {
        1.
    } else {
        -1.
    }
}
#[expect(unsafe_code, reason = "One deterministic step for both trial hosts.")]
#[unsafe(no_mangle)]
pub extern "C" fn trial_step(state: i32, phase: f64, seconds: f64) -> f64 {
    if !valid(state) || !seconds.is_finite() || seconds < 0. || !(-1.0..=1.).contains(&phase) {
        return phase;
    }
    let remaining = trial_goal(state) - phase;
    let delta = seconds / 0.4;
    if remaining.abs() <= delta {
        trial_goal(state)
    } else {
        phase + delta.copysign(remaining)
    }
}
thread_local! {static TRIP:RefCell<Trip>=const{RefCell::new(Trip::new())};}
#[expect(
    unsafe_code,
    reason = "Unique scalar entry point in the lines build of the trial."
)]
#[unsafe(no_mangle)]
pub extern "C" fn trial_action(state: i32, op: i32) -> i32 {
    if !valid(state) {
        return 0;
    }
    TRIP.with_borrow_mut(|trip| trip.action(state, op))
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Label {
    xyz: [f32; 3],
    rgb: [f32; 3],
    text: [u8; 32],
}
impl Label {
    pub(super) const EMPTY: Self = Self {
        xyz: [0.; 3],
        rgb: [0.; 3],
        text: [0; 32],
    };
}
impl<'pose> super::ink::Pen<'_, 'pose> {
    fn label(
        &mut self,
        index: usize,
        placement: lorien::Placement<'pose>,
        size: f64,
        colour: [f32; 3],
        args: std::fmt::Arguments<'_>,
    ) -> Result<(), Error> {
        let p = self.check(placement)?.point();
        let label = self.frame.labels.get_mut(index).ok_or(Error::Capacity)?;
        let extent = size * placement.separation();
        if extent == 0. {
            return Ok(());
        }
        label.xyz = [unit(p.x), unit(p.y), unit(extent)];
        label.rgb = colour;
        Caption(&mut label.text, 0)
            .write_fmt(args)
            .map_err(|_| Error::Capacity)
    }
}
fn offset(p: Point, y: f64) -> Point {
    Point::new(p.x, p.y + y)
}
const fn slot(n: i32) -> usize {
    n.unsigned_abs() as usize - 1
}

impl Frame {
    pub(super) fn compose(
        &mut self,
        width: f64,
        height: f64,
        phase: f64,
        state: i32,
        budget: usize,
    ) -> Result<super::ink::Ready<'_>, Error> {
        self.arrange(
            Point::new(width, height),
            Point::default(),
            phase,
            state,
            budget,
        )
    }

    fn arrange(
        &mut self,
        viewport: Point,
        pan: Point,
        phase: f64,
        state: i32,
        budget: usize,
    ) -> Result<super::ink::Ready<'_>, Error> {
        let Point {
            x: width,
            y: height,
        } = viewport;
        if !(pan.x.abs() <= 1e6 && pan.y.abs() <= 1e6) {
            return Err(Error::Coordinate);
        }
        if !valid(state)
            || ![width, height].iter().all(|n| (280.0..=4096.).contains(n))
            || !(-1.0..=1.).contains(&phase)
        {
            return Err(Error::Coordinate);
        }
        // The sign identifies the branch currently on screen. Reversing
        // across the other train passes through the same closed map.
        let state = if phase < 0. && state.abs() <= 3 {
            -5
        } else if phase > 0. && state.abs() > 3 {
            -2
        } else {
            state
        };
        let phase = phase.abs();
        let t = phase * phase * (2.0f64.mul_add(-phase, 3.));
        let middle = Point::new(width * 0.5, height * 0.5);
        let centre = Point::new(middle.x + pan.x, middle.y + pan.y);
        let half = centre.x;
        let side: f64 = if state.abs() <= 3 { -1. } else { 1. };
        let extent = (width - 96.).min(t.mul_add(460., 620.));
        let gap = (height * 0.135).min(91.);
        let left = Point::new(half - extent / 2., (side * t * gap).mul_add(0.29, centre.y));
        let right = Point::new(half + extent / 2., left.y);
        self.layout = [left.x, left.y, right.x, 0., 0.];
        self.selected = state.abs();
        let current = service(state);

        self.draw_from(left, budget, |pen, origin| {
            pen.boundary(passage::perimeter(middle, viewport, 1.)?.line())?;
            let mut terminus = None;
            let services = page::<2, _>(&BOARD, FROM, 0).ok_or(Error::Coordinate)?;
            for (address, svc) in services.rows.into_iter().flatten() {
                let selected = address.id == current.id;
                let sign = if selected { side } else { -side };
                let bend = sign * gap * if selected { 1. - t } else { 1. };
                pen.frame.layout[if svc.id == EXPRESS.id { 3 } else { 4 }] = bend;
                let mut knots = [Knot::default(); KNOTS];
                let guide = continuity::Link::between((left, 0.), (right, 0.), bend)?
                    .measure(&mut knots, 2.)?;

                let split = if selected {
                    svc.fraction(state.abs())
                } else {
                    0.5
                };
                // Both services leave the same station and must actually reunite.
                let end = pen.track(
                    origin,
                    guide,
                    split,
                    bend == 0.,
                    (if selected { 2.1 } else { 1.25 }, svc.colour),
                )?;
                if terminus.replace(end).is_some_and(|old| old != end) {
                    return Err(Error::Unrelated);
                }
                let mid = origin.follow(guide, 0.5, |_| {})?;
                if selected {
                    let title = mid.branch(
                        Point::new(
                            half,
                            side.mul_add((height * 0.14).min(80.).mul_add(t, gap + 30.), centre.y),
                        ),
                        1.,
                    )?;
                    pen.caption(
                        title,
                        unit(3.0f64.mul_add(t, 16.)),
                        format_args!("{}   /   {} min", svc.name, svc.minutes),
                    )?;
                } else {
                    pen.label(
                        0,
                        mid.branch(offset(mid.point(), sign * 30.), 1.)?,
                        15.,
                        svc.colour,
                        format_args!("{}   /   {} min", svc.name, svc.minutes),
                    )?;
                }
                pen.stops(origin, guide, svc, selected.then_some((extent, t)))?;
            }
            pen.terminals(origin, terminus.ok_or(Error::Unrelated)?, gap)
        })
    }
}

impl<'pose> super::ink::Pen<'_, 'pose> {
    fn track(
        &mut self,
        origin: Placement<'pose>,
        guide: lorien::Line<'_>,
        split: f64,
        flat: bool,
        (radius, colour): (f32, [f32; 3]),
    ) -> Result<Placement<'pose>, Error> {
        let straight;
        let path = if flat {
            straight = Trace::<2>::through(&[origin.point(), guide.at(1.)?.point])?;
            straight.line()
        } else {
            guide
        };
        let [before, after] = path.split(split)?;
        let cut = self.trace(origin, before, radius, colour)?;
        self.trace(cut, after, 1.25, colour)
    }
    fn stops(
        &mut self,
        origin: Placement<'pose>,
        guide: lorien::Line<'_>,
        svc: Service,
        detail: Option<(f64, f64)>,
    ) -> Result<(), Error> {
        for n in svc.first..=svc.last {
            let j = slot(n);
            let p = origin.follow(guide, svc.fraction(n), |_| {})?;
            self.frame.xy[j] = screen(p.point());
            let active = n == self.frame.selected;
            let colour = if active { GOLD } else { svc.colour };
            let radius = if active { 8. } else { 4. };
            self.dot(p, radius, colour)?;
            if active {
                self.dot(p, 4., BASE)?;
                self.dot(p, 1.9, colour)?;
            }
            if let Some((extent, t)) = detail {
                let font = (extent / f64::from(svc.last - svc.first + 2) / 3.).clamp(11., 16.);
                self.stop_labels(p, svc, j, colour, font, t)?;
            }
        }
        Ok(())
    }

    fn stop_labels(
        &mut self,
        p: Placement<'pose>,
        svc: Service,
        j: usize,
        colour: [f32; 3],
        font: f64,
        t: f64,
    ) -> Result<(), Error> {
        let sign = -trial_goal(svc.first);
        let title = p.branch(offset(p.point(), sign * 24.), t)?;
        let time = p.branch(offset(p.point(), sign * 43.), t)?;
        let (name, min) = STOPS[j];

        self.label(3 + j, title, font, colour, format_args!("{name}"))?;
        self.label(
            10 + j - slot(svc.first),
            time,
            font,
            PALE,
            format_args!("08:{min:02}"),
        )?;
        Ok(())
    }
    fn terminals(
        &mut self,
        left: Placement<'pose>,
        right: Placement<'pose>,
        gap: f64,
    ) -> Result<(), Error> {
        for (j, (p, name)) in [(left, "Harbour"), (right, "Museum")]
            .into_iter()
            .enumerate()
        {
            self.dot(p, 10., PALE)?;
            self.dot(p, 6., BASE)?;
            self.label(
                1 + j,
                p.branch(offset(p.point(), -gap.mul_add(0.66, 19.)), 1.)?,
                14.,
                PALE,
                format_args!("{name}"),
            )?;
        }
        Ok(())
    }
}

impl Frame {
    pub(super) fn pick(&self, x: f64, y: f64) -> i32 {
        if self.count == 0 || !x.is_finite() || !y.is_finite() {
            return 0;
        }
        let point = Point::new(x, y);
        let [west, row, east, upper, lower] = self.layout;
        let state = self.selected;
        let [cx, cy, _] = self.caption;
        if (x - f64::from(cx)).abs() < 88. && (y - f64::from(cy)).abs() < 20. {
            return TOGGLE;
        }
        let Some(rows) = page::<2, _>(&BOARD, FROM, 0) else {
            return 0;
        };
        let mut best = (20., 0);
        for (address, svc) in rows.rows.into_iter().flatten() {
            let bend = if svc.id == EXPRESS.id { upper } else { lower };
            let Ok(link) = continuity::Link::between(
                (Point::new(west, row), 0.),
                (Point::new(east, row), 0.),
                bend,
            ) else {
                continue;
            };
            let mut knots = [Knot::default(); KNOTS];
            let Ok(guide) = link.measure(&mut knots, 2.) else {
                continue;
            };
            let Ok((_, _, foot)) = Piece::new(address.id, guide).pick(point) else {
                continue;
            };
            let mut distance = point.distance(foot);
            let mut nearest = (f64::INFINITY, 0);
            for n in svc.first..=svc.last {
                let Ok(mark) = stop(address, n).on(guide, svc.fraction(n)) else {
                    continue;
                };
                let gap = point.distance(mark.centre());
                if gap < nearest.0 {
                    nearest = (gap, mark.offer.action);
                }
                for label in [
                    &self.labels[3 + slot(n)],
                    &self.labels[10 + slot(n) - slot(svc.first)],
                ] {
                    let [lx, ly, size] = label.xyz;
                    if size > 0.
                        && (x - f64::from(lx)).abs() < 21.
                        && (y - f64::from(ly)).abs() < 12.
                        && (state <= 3) == (svc.id == EXPRESS.id)
                    {
                        return n;
                    }
                }
            }
            let [lx, ly, _] = self.labels[0].xyz;
            if (state <= 3) != (svc.id == EXPRESS.id)
                && (x - f64::from(lx)).abs() < 82.
                && (y - f64::from(ly)).abs() < 19.
            {
                distance = 0.;
            }
            if distance < best.0 {
                best = (distance, nearest.1);
            }
        }
        best.1
    }
}

thread_local! {static DESCRIPTION:RefCell<[u8;96]>=const{RefCell::new([0;96])};}
#[expect(
    unsafe_code,
    reason = "Borrowed ASCII description until the next read on this thread."
)]
#[unsafe(no_mangle)]
pub extern "C" fn trial_description() -> *const u8 {
    DESCRIPTION.with(|d| {
        let mut buf = d.borrow_mut();
        buf.fill(0);
        read(|frame| {
            let state = frame.selected;
            let mut caption = Caption(&mut *buf, 0);
            if valid(state) {
                let index = slot(state);
                let svc = service(state);
                let _ = write!(caption, "{}, {} minutes", svc.name, svc.minutes);
                if frame.labels[3 + index].xyz[2] > 0. {
                    let (name, time) = STOPS[index];
                    let _ = write!(caption, ", {name}, 08:{time:02}");
                }
            }
        });
        buf.as_ptr()
    })
}

// Same publication rule as trial_draw. Only the camera moves, so
// the contour stays put and picking uses the actual translated layout.
#[expect(
    unsafe_code,
    reason = "Unique scalar export with the same lifetime as trial_draw."
)]
#[unsafe(no_mangle)]
pub extern "C" fn trial_view(
    w: f64,
    h: f64,
    phase: f64,
    state: i32,
    dx: f64,
    dy: f64,
) -> *const Frame {
    super::publish(|frame| {
        frame.arrange(
            Point::new(w, h),
            Point::new(dx, dy),
            phase,
            state,
            super::LIMIT,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reordering_and_withdrawal_do_not_change_the_ticket() {
        let rows = page::<2, _>(&BOARD, FROM, 0).expect("board").rows;
        let [Some((express, _)), Some((local, _))] = rows else {
            panic!("both services")
        };
        assert_eq!(express.destination, local.destination);
        let board = Board([Some(LOCAL), None]);
        let mut trip = Trip::new();
        let step = Step::Enter {
            to: Some(express),
            leaving: 2,
        };
        assert_eq!(trip.go(step, &board), None);
        assert!(local.open(&board).is_some());
        assert!(trip.route.here().is_none());
        assert_eq!(trip.go(step, &Board([Some(LOCAL), Some(EXPRESS)])), Some(2));
        assert_eq!(trip.route.here(), Some(express));
        assert_eq!(trip.action(2, -3), 3);
        assert_eq!(trip.action(3, -2), -2);
        assert_eq!(trip.action(-2, 6), 6);
        assert_eq!(trip.route.here(), Some(local));
        assert_eq!(trip.action(6, 1), 1);
        assert_eq!(trip.route.here(), Some(express));
    }

    #[test]
    fn a_grab_moves_ink_and_its_pick_together() {
        for phase in [0., 0.44, 1., -1.] {
            let size = Point::new(390., 640.);
            let mut initial = Frame::EMPTY;
            let mut moved = Frame::EMPTY;
            initial
                .arrange(size, Point::default(), phase, 2, 512)
                .expect("start");
            moved
                .arrange(size, Point::new(53., 68.), phase, 2, 512)
                .expect("pan");
            assert_eq!(
                initial.contour.map(|p| p.map(f32::to_bits)),
                moved.contour.map(|p| p.map(f32::to_bits))
            );
            for (n, [x, y]) in (1..=7).zip(initial.xy) {
                let [u, v] = moved.xy[slot(n)];
                assert!((x + 53. - u).abs() < 0.001 && (y + 68. - v).abs() < 0.001);
                assert_eq!(moved.pick(u.into(), v.into()), n);
            }
        }
    }

    #[test]
    fn both_sides_pick_the_painted_stop_at_every_scale() {
        for (w, h) in [
            (280., 280.),
            (390., 640.),
            (649., 610.),
            (650., 610.),
            (1280., 720.),
        ] {
            for k in -40..=40 {
                let mut frame = Frame::EMPTY;
                let state = if k < 0 { 6 } else { 2 };
                frame
                    .compose(w, h, f64::from(k) / 40., state, 512)
                    .expect("frame");
                for (n, [x, y]) in (1..=7).zip(frame.xy) {
                    assert_eq!(frame.pick(x.into(), y.into()), n, "{w} phase {k}");
                }
            }
        }
    }
}
