//! One playback station. The caller owns its signed block number (+ open,
//! - closed), clock and surface. No device or scheduling policy enters the frame.
#![deny(unsafe_code)]
#[cfg(not(feature = "lines"))]
use lorien::{Area, Trace};
use lorien::{Error, Point};
#[cfg(feature = "lines")]
mod lines;
use lorien_components::passage;
use std::cell::RefCell;

use ink::{publish, read};

// Relay's seven durations in tenths of a millisecond.
#[cfg(not(feature = "lines"))]
const TIMES: [u8; 7] = [49, 68, 64, 136, 65, 71, 53];
const MINT: [f32; 3] = [0.47, 0.89, 0.81];
const GOLD: [f32; 3] = [1., 0.8, 0.43];
const BASE: [f32; 3] = [0.073, 0.125, 0.18];
const LIMIT: usize = 512;
mod ink;

#[repr(C)]
struct Frame {
    count: u32,
    vertices: u32,
    caption: [f32; 3],
    xy: [[f32; 2]; 7],
    label: [u8; 64],
    contour: [[f32; 2]; passage::CAPACITY],
    ink: ink::Ink,
    #[cfg(feature = "lines")]
    labels: [lines::Label; 16],
    #[cfg(feature = "lines")]
    selected: i32,
    #[cfg(feature = "lines")]
    layout: [f64; 5],
}

struct Caption<'a>(&'a mut [u8], usize);
impl std::fmt::Write for Caption<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let end = self.1 + s.len();
        if end >= self.0.len() || !s.is_ascii() {
            return Err(std::fmt::Error);
        }
        self.0[self.1..end].copy_from_slice(s.as_bytes());
        self.1 = end;
        Ok(())
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Only the bounded logical coordinates are rounded for Ribbon's GPU format."
)]
const fn unit(x: f64) -> f32 {
    x as f32
}
const fn screen(p: Point) -> [f32; 2] {
    [unit(p.x), unit(p.y)]
}

impl Frame {
    const EMPTY: Self = Self {
        count: 0,
        vertices: 0,
        caption: [0.; 3],
        xy: [[0.; 2]; 7],
        label: [0; 64],
        contour: [[0.; 2]; passage::CAPACITY],
        ink: ink::Ink::EMPTY,
        #[cfg(feature = "lines")]
        labels: [lines::Label::EMPTY; 16],
        #[cfg(feature = "lines")]
        selected: 0,
        #[cfg(feature = "lines")]
        layout: [0.; 5],
    };

    #[cfg(not(feature = "lines"))]
    fn compose(
        &mut self,
        width: f64,
        height: f64,
        phase: f64,
        state: i32,
        budget: usize,
    ) -> Result<ink::Ready<'_>, Error> {
        if ![width, height].iter().all(|v| (280.0..=4096.).contains(v))
            || !(0.0..=1.).contains(&phase)
            || !valid(state)
        {
            return Err(Error::Coordinate);
        }
        let index = state.unsigned_abs() as usize - 1;
        let t = phase * phase * (2.0f64.mul_add(-phase, 3.));
        let centre = Point::new(width / 2., height / 2.);
        let size = Point::new(
            (width - 120.).mul_add(t, 120.),
            (height - 120.).mul_add(t, 120.),
        );
        let region = Area::rect(
            Point::new(centre.x - size.x / 2., centre.y - size.y / 2.),
            size.x,
            size.y,
        )?;
        let rim = passage::perimeter(centre, size, t)?;
        let mut samples = [Point::default(); 7];
        for (i, ms) in (0..7_u8).zip(TIMES) {
            let x = (f64::from(i) - 3.).mul_add(0.017f64.mul_add(t, 0.12), 0.5);
            let y = (85. - f64::from(ms)).mul_add(0.0009f64.mul_add(t, 0.0028), 0.5);
            let p = region.at(x, y)?;
            samples[usize::from(i)] = p;
            self.xy[usize::from(i)] = screen(p);
        }
        let route = Trace::<7>::through(&samples)?;
        self.draw_from(samples[0], budget, |pen, start| {
            let mut marks = [start; 7];
            let mut slots = marks.iter_mut();
            start.follow(route.line(), 1., |at| {
                if let Some(mark) = slots.next() {
                    *mark = at;
                }
            })?;
            if slots.next().is_some() {
                return Err(Error::Precision);
            }
            let selected = marks[index].point();
            let y = height.mul_add(0.265, -92.).mul_add(t, centre.y + 92.);
            let title =
                marks[index].branch(Point::new(selected.x.clamp(128., width - 128.), y), 1.)?;
            let zoom = unit(t);
            let ms = TIMES[index];
            pen.boundary(rim.line())?;
            pen.caption(
                title,
                zoom.mul_add(4., 14.),
                format_args!(
                    "Playback / Block {} / {}.{} ms",
                    index + 1,
                    ms / 10,
                    ms % 10
                ),
            )?;
            let stem =
                Trace::<2>::through(&[selected, Point::new(selected.x, f64::from(unit(y) - 22.))])?;
            pen.trace(marks[index], stem.line(), 0.72, [0.34, 0.44, 0.53])?;
            pen.trace(start, route.line(), 1.35, MINT)?;
            for (i, p) in marks.into_iter().enumerate() {
                if i != index {
                    pen.dot(p, zoom.mul_add(2.6, 2.4), MINT)?;
                }
            }
            let p = marks[index];
            pen.dot(p, zoom.mul_add(6., 6.), GOLD)?;
            pen.dot(p, zoom.mul_add(3., 2.8), BASE)?;
            pen.dot(p, zoom.mul_add(1.4, 1.4), GOLD)
        })
    }
    #[cfg(not(feature = "lines"))]
    fn pick(&self, x: f64, y: f64) -> i32 {
        if !x.is_finite() || !y.is_finite() || self.count == 0 {
            return 0;
        }
        let at = Point::new(x, y);
        let point = |[a, b]: [f32; 2]| Point::new(a.into(), b.into());
        let [cx, cy, _] = self.caption;
        if (x - f64::from(cx)).abs() < 122. && (y - f64::from(cy)).abs() < 22. {
            return TOGGLE;
        }
        let mut best = (22., 0);
        for (i, p) in (1..=7).zip(self.xy) {
            let d = at.distance(point(p));
            if d < best.0 {
                best = (d, i);
            }
        }
        if best.1 != 0 {
            return best.1;
        }
        let contour = self.contour.map(point);
        let hit = Trace::<{ passage::CAPACITY }>::through(&contour[..self.vertices as usize])
            .and_then(|r| r.line().enclose()?.contains(at, 0.));
        if hit == Ok(true) { TOGGLE } else { 0 }
    }
}

const TOGGLE: i32 = -1;
const fn valid(state: i32) -> bool {
    state != 0 && state >= -7 && state <= 7
}
// SAFETY: Unique exports, scalar inputs only. Read the borrowed frame on
// this thread until the next successful draw. A refusal publishes nothing.
#[expect(
    unsafe_code,
    reason = "Unique symbols for the isolated native and Wasm trial."
)]
mod bridge {
    use super::{Frame, publish, read};
    #[cfg(not(feature = "lines"))]
    use super::{TOGGLE, valid};
    #[unsafe(no_mangle)]
    pub extern "C" fn trial_draw(
        width: f64,
        height: f64,
        phase: f64,
        state: i32,
        budget: u32,
    ) -> *const Frame {
        publish(|frame| frame.compose(width, height, phase, state, budget as usize))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn trial_pick(x: f64, y: f64) -> i32 {
        read(|frame| frame.pick(x, y))
    }
    #[cfg(not(feature = "lines"))]
    #[unsafe(no_mangle)]
    pub const extern "C" fn trial_action(state: i32, op: i32) -> i32 {
        if !valid(state) {
            return 0;
        }
        match op {
            TOGGLE => -state,
            -2 => -state.abs(),
            -3 if state.abs() < 7 => state + state.signum(),
            -4 if state.abs() > 1 => state - state.signum(),
            -5 => state.abs(),
            1..=7 if state < 0 => -state,
            1..=7 => op,
            _ => state,
        }
    }
    #[cfg(not(feature = "lines"))]
    #[unsafe(no_mangle)]
    pub extern "C" fn trial_step(state: i32, phase: f64, seconds: f64) -> f64 {
        if !valid(state) || !seconds.is_finite() || seconds < 0. || !(0.0..=1.).contains(&phase) {
            return phase;
        }
        (seconds / 0.4)
            .mul_add(f64::from(state.signum()), phase)
            .clamp(0., 1.)
    }
    #[unsafe(no_mangle)]
    pub const extern "C" fn trial_help() -> *const u8 {
        #[cfg(feature = "lines")]
        {
            c"Drag to move. Home centres. Arrows select. Enter opens. Escape cancels or returns."
                .as_ptr()
                .cast()
        }
        #[cfg(not(feature = "lines"))]
        c"Playback. Enter or press to open or fold. Arrows select a block. Escape folds."
            .as_ptr()
            .cast()
    }
}

#[cfg(all(test, not(feature = "lines")))]
mod tests {
    use super::{
        Frame,
        bridge::{trial_action, trial_draw, trial_pick, trial_step},
        read,
    };
    #[test]
    fn retrace_keeps_the_selected_block() {
        assert_eq!(size_of::<Frame>(), 18612);
        for (w, h) in [(390., 640.), (1280., 720.)] {
            for state in 1..=7 {
                let at = trial_step(state, 0., 0.2);
                assert_eq!(at.to_bits(), 0.5f64.to_bits());
                assert!(!trial_draw(w, h, at, state, 16).is_null());
                let pose = read(|f| (f.xy.map(|p| p.map(f32::to_bits)), f.label));
                for (n, [x, y]) in (1..=7).zip(pose.0) {
                    let op = trial_pick(f32::from_bits(x).into(), f32::from_bits(y).into());
                    assert_eq!(op, n);
                    assert_eq!(trial_action(state, op), n);
                }
                let away = trial_action(state, -2);
                assert_eq!(away, -state);
                assert_eq!(trial_step(away, 1., 0.2).to_bits(), at.to_bits());
                assert!(!trial_draw(w, h, at, away, 16).is_null());
                assert_eq!(pose, read(|f| (f.xy.map(|p| p.map(f32::to_bits)), f.label)));
            }
        }
    }
    #[test]
    fn refusals_keep_geometry_and_hit_target() {
        assert!(!trial_draw(390., 640., 1., 4, 512).is_null());
        let [x, y] = read(|f| f.xy[3]);
        for (w, t, s, n) in [
            (390., 0., 6, 15),
            (390., 1., -3, 513),
            (390., f64::NAN, 1, 512),
            (390., 0., i32::MIN, 512),
            (f64::INFINITY, 1., 1, 512),
            (0., 0., 3, 512),
        ] {
            assert!(trial_draw(w, 640., t, s, n).is_null());
            assert_eq!(trial_pick(x.into(), y.into()), 4);
        }
        assert_eq!(trial_pick(f64::NAN, 0.), 0);
        assert_eq!(trial_pick(-100., 1.), 0);
        assert!(!trial_draw(390., 640., 0., 6, 16).is_null());
    }
}
