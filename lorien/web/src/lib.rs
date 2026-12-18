//! Duet. One layout evaluation supplies the ink, the playable paths and
//! the positions of real buttons. The browser owns gestures, sound and time.
#![deny(unsafe_code)]

use lorien::{Area, Error, Knot, Line, Point, Trace};
use one_path::{Mode, Path, sample_between};

#[cfg(target_arch = "wasm32")]
#[expect(
    unsafe_code,
    reason = "The small Wasm ABI exports named functions. There are no unsafe blocks."
)]
mod abi;

#[cfg(target_arch = "wasm32")]
#[expect(
    unsafe_code,
    reason = "The shared margin ABI exports named functions with scalar inputs."
)]
#[path = "../../bridge/margin.rs"]
mod margin_abi;

// Preserve the original Rust entry points for Duet callers.
pub use lorien_components::{Layout, Margin};

const STEPS: u16 = 192;
const N: usize = STEPS as usize + 1;
const SOURCE: usize = 512;

/// Signed entry selects either child. The magnitude is the camera's travel.
/// The balance at both ends can differ from the middle.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub width: f64,
    pub height: f64,
    pub middle: f64,
    pub stacked: bool,
    pub ends: f64,
    pub opening: f64,
    pub entry: f64,
    /// After entering a part, travel into a fraction of its score.
    pub detail: f64,
    pub address: f64,
    pub curls: [f64; 2],
}

/// Source paths live for the whole study. No new shape type is needed.
pub struct Score {
    straight: Path,
    ring: Path,
}

/// A complete pose, including measured hit geometry.
pub struct Drawing {
    // One spine, two lanes. The first two numbers in each record are world position.
    pub vertices: [[[f64; 2]; N]; 3],
    pub traces: [Trace<N>; 3],
    pub centres: [Point; 2],
    pub profile: [f64; N],
}

impl Pose {
    fn validate(&self) -> Result<(), Error> {
        if !(1.0..=16384.0).contains(&self.width) || !(1.0..=16384.0).contains(&self.height) {
            return Err(Error::Coordinate);
        }
        if !(0.1..=0.9).contains(&self.middle)
            || !(0.1..=0.9).contains(&self.ends)
            || ![
                self.opening,
                self.entry.abs(),
                self.curls[0],
                self.curls[1],
                self.detail,
                self.address,
            ]
            .into_iter()
            .all(|v| (0.0..=1.0).contains(&v))
        {
            return Err(Error::Fraction);
        }
        Ok(())
    }
    const fn portrait(self) -> bool {
        self.stacked
    }

    const fn orient(self, p: Point) -> Point {
        if self.portrait() {
            Point::new(p.y, p.x)
        } else {
            p
        }
    }

    // First the same two paths coil up on either side of the original
    // point. Their centres part before their rims unroll. Only the division
    // between them has no extent until the neck begins to pinch.
    fn project(self, world: Point, seam: Point, side: usize, local: Point) -> Point {
        let ext = self.orient(Point::new(self.width, self.height));
        let world = self.orient(world);
        let edge = self.orient(seam).x;
        let target = if self.entry < 0.0 { ext.x } else { 0.0 };
        let selected = (self.entry < 0.0 && side == 0) || (self.entry > 0.0 && side == 1);
        let travel = self.entry.abs();
        let limit = lerp(edge, target, travel);
        let origin = Point::new(self.width * 0.5, self.height * 0.5);
        if side == 2 {
            return origin.toward(
                self.orient(Point::new(limit, world.y)),
                ease((self.opening - 0.25) / 0.75),
            );
        }
        // Carry the neighbour past the viewport without collapsing it.
        let across = if selected {
            let u = if side == 0 {
                world.x / edge
            } else {
                (world.x - edge) / (ext.x - edge)
            };
            lerp(world.x, u * ext.x, travel)
        } else {
            limit + (world.x - edge)
        };
        let destination = self.orient(Point::new(across, world.y));
        if self.opening >= 1. {
            return destination;
        }
        let split = ease(self.opening / 0.34);
        let shift = self.orient(Point::new(if side == 0 { -28. } else { 28. }, 0.));
        let bud = Point::new(
            split.mul_add(9.0f64.mul_add(local.x, shift.x), origin.x),
            split.mul_add(9.0f64.mul_add(local.y, shift.y), origin.y),
        );
        bud.toward(destination, ease((self.opening - 0.30) / 0.70))
    }

    fn lane(
        self,
        child: &Area<'_>,
        side: usize,
        source: Line<'_>,
    ) -> Result<([Point; N], Point), Error> {
        let total = Point::new(self.width, self.height);
        let outer = self.orient(total);
        let share = if side == 0 {
            self.middle
        } else {
            1.0 - self.middle
        };
        let amount = if side == 0 {
            (-self.entry).max(0.)
        } else {
            self.entry.max(0.)
        };
        let extent = self.orient(Point::new(outer.x * lerp(share, 1., amount), outer.y));
        // Make room for each part's own name. This is a placement decision
        // made by Duet, outside the shared geometry.
        let inset = 46.0_f64.min(extent.y * 0.32);
        let centre = inset.mul_add(0.5 / extent.y, 0.5);
        let span = extent.x.min(extent.y - inset);
        let mut reach = 1.0_f64;
        source.walk(|p, _| reach = reach.max(p.x.abs()).max(p.y.abs()));
        let radius = (span * 0.355).min((span - 54.) * 0.46).max(span * 0.22) / reach;
        let boundary = if side == 0 { 1.0 } else { 0.0 };
        let place = |p: Point| -> Result<Point, Error> {
            let uv = Point::new(
                (radius / extent.x).mul_add(p.x, 0.5),
                (radius / extent.y).mul_add(p.y, centre),
            );
            let along = self.orient(uv).y;
            let border = self.orient(Point::new(boundary, along));
            Ok(self.project(
                child.at(uv.x, uv.y)?,
                child.at(border.x, border.y)?,
                side,
                p,
            ))
        };
        let mut points = [Point::default(); N];
        source.distribute(&mut points)?;
        for p in &mut points {
            *p = place(*p)?;
        }
        let centre = place(Point::default())?;
        let zoom = ease((self.detail.min(amount) - 0.52) / 0.48).powi(2);
        if zoom == 0.0 {
            return Ok((points, centre));
        }
        // Once the path is straight, enter 160 ms of the four-second phrase.
        // The selected onset sits at 32% of the viewport, with room for decay.
        let lens = Area::rect(
            Point::new(self.width * 25.0f64.mul_add(-self.address, 0.32), 0.),
            25. * self.width,
            self.height,
        )?;
        for (i, p) in (0..=STEPS).zip(&mut points) {
            *p = p.toward(lens.at(f64::from(i) / f64::from(STEPS), 0.5)?, zoom);
        }
        Ok((points, centre.toward(lens.at(0.5, 0.5)?, zoom)))
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    if t < 0.5 {
        (b - a).mul_add(t, a)
    } else {
        (a - b).mul_add(1. - t, b)
    }
}
fn ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * 2.0_f64.mul_add(-t, 3.)
}

impl Score {
    /// # Errors
    /// Refuses an unsupported source in the paired curve library.
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            straight: Path::line([-1., 0.], [1., 0.]).map_err(|_| Error::Coordinate)?,
            ring: Path::circle([0., 0.], 0.82, 90.).map_err(|_| Error::Coordinate)?,
        })
    }

    /// # Errors
    /// Refuses out-of-range dimensions, poses or exhausted geometry budgets.
    pub fn draw(&self, pose: Pose) -> Result<Drawing, Error> {
        pose.validate()?;
        let mut knots = [Knot::default(); N];
        let seam = Line::sample(&mut knots, |t| {
            let dx = (t - 0.5) * 2.;
            pose.orient(Point::new(lerp(pose.middle, pose.ends, dx * dx), t))
        })?;
        let root = Area::rect(Point::default(), pose.width, pose.height)?;
        let cut = root.divide(seam)?;
        let [left, right] = cut.parts();
        let mut spine = [Point::default(); N];
        let mut profile = [0.; N];
        for i in 0..=STEPS {
            let p = cut.edge(f64::from(i) / f64::from(STEPS))?;
            spine[usize::from(i)] = pose.project(p, p, 2, Point::default());
            profile[usize::from(i)] =
                pose.orient(p).x / pose.orient(Point::new(pose.width, pose.height)).x;
        }
        let (a, first) = self.voice(pose, &left, 0)?;
        let (b, second) = self.voice(pose, &right, 1)?;
        let traces = [
            Trace::through(&spine)?,
            Trace::through(&a)?,
            Trace::through(&b)?,
        ];
        let vertices = [spine, a, b].map(|trace| trace.map(|p| [p.x, p.y]));
        Ok(Drawing {
            vertices,
            traces,
            centres: [first, second],
            profile,
        })
    }

    fn voice(
        &self,
        pose: Pose,
        part: &Area<'_>,
        side: usize,
    ) -> Result<([Point; N], Point), Error> {
        let mut stream = [0.; SOURCE * 2 + 2];
        let zoom = pose.width.min(pose.height).clamp(16., 3200.);
        let active = if side == 0 {
            (-pose.entry).max(0.)
        } else {
            pose.entry.max(0.)
        };
        let curl = lerp(1., pose.curls[side], ease((pose.opening - 0.40) / 0.60))
            * (1. - ease(pose.detail.min(active) / 0.52));
        let used = sample_between(
            &[(&self.straight, &self.ring, curl, Mode::Bend)],
            zoom,
            &mut stream,
        )
        .map_err(|_| Error::Capacity)?;
        let mut knots = [Knot::default(); SOURCE];
        let curve = Line::through(&mut knots, stream[2..used].as_chunks::<2>().0)?;
        pose.lane(part, side, curve)
    }
}
