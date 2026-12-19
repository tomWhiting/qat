//! Independent native caller of Lorien. Keep one accepted movement on
//! the UI thread. No borrowed storage or native handles cross the ABI.
use lorien::{
    Area, Error, Motion, Point,
    Target::{At, Joined},
    Trace,
};
use std::cell::RefCell;

thread_local! {
    static MOVEMENT: RefCell<Option<Motion<5>>> = const { RefCell::new(None) };
}

#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct Dot {
    x: f64,
    y: f64,
}

impl From<Point> for Dot {
    fn from(p: Point) -> Self {
        Self { x: p.x, y: p.y }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Pose {
    face: Dot,
    left: Dot,
    right: Dot,
    lo: Dot,
    hi: Dot,
    open: f64,
    valid: f64,
}

fn distance(p: Point, origin: Point, w: f64, h: f64) -> Result<f64, Error> {
    let area = Area::rect(origin, w, h)?;
    let rim = Trace::<5>::through(&[
        origin,
        area.at(1., 0.)?,
        area.at(1., 1.)?,
        area.at(0., 1.)?,
        origin,
    ])?;
    let edge = rim.line();
    if edge.enclose()?.contains(p, 0.)? {
        return Ok(0.);
    }
    Ok(edge.nearest(p)?.point.distance(p))
}

// SAFETY: unique application-local C symbols with scalar or repr(C) values only.
#[unsafe(no_mangle)]
pub extern "C" fn pip_distance(x: f64, y: f64, l: f64, b: f64, w: f64, h: f64) -> f64 {
    distance(Point::new(x, y), Point::new(l, b), w, h).unwrap_or(f64::INFINITY)
}

// SAFETY: by-value ABI as declared in Pip.h. A refusal retains the prior plan.
#[unsafe(no_mangle)]
pub extern "C" fn pip_aim(x: f64, y: f64, dx: f64, dy: f64, l: f64, b: f64, w: f64, h: f64) -> i32 {
    i32::from(
        MOVEMENT
            .with_borrow_mut(|current| -> Result<(), Error> {
                let face = Point::new(x, y);
                let head = Area::rect(Point::new(x - 16., y - 16.), 32., 32.)?;
                let eye = |u| head.at(u + dx / 32., 0.50 + dy / 32.);
                let (lo, hi) = if w == 0. && h == 0. {
                    (Joined(0), Joined(0))
                } else {
                    let a = Area::rect(Point::new(l, b), w, h)?;
                    (At(a.at(0., 0.)?), At(a.at(1., 1.)?))
                };
                let slots = [At(face), At(eye(0.34)?), At(eye(0.66)?), lo, hi];
                let next = match current {
                    Some(m) => m.to(slots)?,
                    None => Motion::from_point(face)?.to(slots)?,
                };
                *current = Some(next);
                Ok(())
            })
            .is_ok(),
    )
}

// SAFETY: returns a copy. The caller never owns a pointer into the movement.
#[unsafe(no_mangle)]
pub extern "C" fn pip_frame(t: f64) -> Pose {
    MOVEMENT.with_borrow_mut(|current| {
        let Some(m) = current else {
            return Pose::default();
        };
        m.present(t, |[face, left, right, lo, hi]| {
            Ok(Pose {
                face: face.point().into(),
                left: left.point().into(),
                right: right.point().into(),
                lo: lo.point().into(),
                hi: hi.point().into(),
                open: lo.separation(),
                valid: 1.,
            })
        })
        .unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_and_redirect_mid_snap() {
        assert_eq!(pip_aim(30., 60., 0., 0., 0., 0., 0., 0.), 1);
        pip_frame(1.);
        assert_eq!(pip_aim(210., 40., -2., 0., 100., 20., 80., 40.), 1);
        let seen = pip_frame(0.4);
        assert_eq!(seen.open, 0.4);
        assert_eq!(pip_frame(f64::NAN).valid, 0.);
        assert_eq!(pip_aim(-100., 80., 0., 0., 0., 0., 0., 0.), 1);
        let next = pip_frame(0.);
        assert_eq!(
            (next.face.x, next.lo.x, next.open),
            (seen.face.x, seen.lo.x, seen.open)
        );
        let released = pip_frame(1.);
        assert_eq!(
            (released.open, released.face.x, released.lo.x),
            (0., -100., -100.)
        );
    }
    #[test]
    fn rim_and_interior() {
        for (x, y, d) in [(0., 0., 0.), (-2., 2., 0.), (5., 6., 5.)] {
            assert_eq!(pip_distance(x, y, -2., -2., 4., 4.), d);
        }
        assert!(pip_distance(0., 0., 1., 1., -1., 2.).is_infinite());
    }
}
