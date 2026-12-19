//! Shared by the two compositions. Only this module can write a GPU row.
use super::{Error, Frame, LIMIT, RefCell, screen, unit};
use lorien::{Line, Motion, Placement, Point, Target};
use std::ptr;

// One surface per trial thread. Keep the zeroed packet separate so the
// Wasm data section need not carry a frame of zeros beside the motion tag.
thread_local! {
    static LAST: RefCell<Frame> = const { RefCell::new(Frame::EMPTY) };
    static ROOT: RefCell<Option<Motion<1>>> = const { RefCell::new(None) };
}

// Construction is private. Only the checked pass can finish a frame.
pub struct Ready<'a>(&'a Frame, Motion<1>);

pub fn publish(draw: impl FnOnce(&mut Frame) -> Result<Ready<'_>, Error>) -> *const Frame {
    let mut scratch = Frame::EMPTY;
    let candidate = ptr::from_ref(&scratch);
    let Ok(Ready(next, motion)) = draw(&mut scratch) else {
        return ptr::null();
    };
    if !ptr::eq(next, candidate) {
        return ptr::null();
    }
    LAST.with_borrow_mut(|frame| {
        ROOT.with_borrow_mut(|root| {
            *frame = scratch;
            *root = Some(motion);
            ptr::from_ref(frame)
        })
    })
}

pub fn read<R>(inspect: impl FnOnce(&Frame) -> R) -> R {
    LAST.with_borrow(inspect)
}

#[repr(transparent)]
pub struct Ink([[f32; 8]; LIMIT]);

impl Ink {
    pub(super) const EMPTY: Self = Self([[0.; 8]; LIMIT]);
}

pub struct Pen<'a, 'pose> {
    pub(super) frame: &'a mut Frame,
    root: Placement<'pose>,
    budget: usize,
}

impl Frame {
    pub(super) fn draw_from(
        &mut self,
        point: Point,
        budget: usize,
        build: impl for<'pose> FnOnce(&mut Pen<'_, 'pose>, Placement<'pose>) -> Result<(), Error>,
    ) -> Result<Ready<'_>, Error> {
        let mut plan = ROOT.with_borrow(|root| {
            root.as_ref().map_or_else(
                || Motion::from_point(point),
                |previous| previous.to([Target::At(point)]),
            )
        })?;
        plan.present(1., |[root]| {
            build(&mut self.begin(root.ink(), budget)?, root.ink())
        })?;
        Ok(Ready(self, plan))
    }

    const fn begin<'pose>(
        &mut self,
        root: Placement<'pose>,
        budget: usize,
    ) -> Result<Pen<'_, 'pose>, Error> {
        if self.count != 0 || self.vertices != 0 || self.label[0] != 0 {
            return Err(Error::Unrelated);
        }
        if budget > LIMIT {
            return Err(Error::Capacity);
        }
        Ok(Pen {
            frame: self,
            root,
            budget,
        })
    }
}

impl<'pose> Pen<'_, 'pose> {
    pub(super) fn check(&self, at: Placement<'pose>) -> Result<Placement<'pose>, Error> {
        self.root.require_same_origin(at)
    }

    pub(super) fn boundary(&mut self, path: Line<'_>) -> Result<(), Error> {
        let start = self.root.branch(path.at(0.)?.point, 1.)?;
        if self.frame.vertices != 0 || path.at(1.)?.point != start.point() {
            return Err(Error::Open);
        }
        let mut slots = self.frame.contour.iter_mut();
        let mut n = 0u32;
        start.follow(path, 1., |p| {
            if let Some(slot) = slots.next() {
                *slot = screen(p.point());
            }
            n += 1;
        })?;
        if n as usize > self.frame.contour.len() {
            return Err(Error::Capacity);
        }
        self.frame.vertices = n;
        Ok(())
    }
    pub(super) fn caption(
        &mut self,
        at: Placement<'pose>,
        size: f32,
        args: std::fmt::Arguments<'_>,
    ) -> Result<(), Error> {
        use std::fmt::Write;
        let [x, y] = screen(self.check(at)?.point());
        self.frame.caption = [x, y, size * unit(at.separation())];
        super::Caption(&mut self.frame.label, 0)
            .write_fmt(args)
            .map_err(|_| Error::Capacity)
    }

    fn segment(
        &mut self,
        start: Placement<'pose>,
        end: Placement<'pose>,
        radius: f32,
        colour: [f32; 3],
    ) -> Result<(), Error> {
        let radius = radius * unit(start.separation());
        if radius == 0. {
            return Ok(());
        }
        if !radius.is_finite()
            || radius < 0.
            || !colour.into_iter().all(|n| (0.0..=1.0).contains(&n))
        {
            return Err(Error::Coordinate);
        }
        let row = self
            .frame
            .ink
            .0
            .get_mut(..self.budget)
            .and_then(|rows| rows.get_mut(self.frame.count as usize))
            .ok_or(Error::Capacity)?;
        let [x, y] = screen(start.point());
        let [u, v] = screen(end.point());
        *row = [x, y, u, v, radius, colour[0], colour[1], colour[2]];
        self.frame.count += 1;
        Ok(())
    }

    pub(super) fn dot(
        &mut self,
        at: Placement<'pose>,
        radius: f32,
        colour: [f32; 3],
    ) -> Result<(), Error> {
        self.segment(self.check(at)?, at, radius, colour)
    }

    pub(super) fn trace(
        &mut self,
        start: Placement<'pose>,
        path: Line<'_>,
        radius: f32,
        colour: [f32; 3],
    ) -> Result<Placement<'pose>, Error> {
        let count = self.frame.count;
        let mut previous = self.check(start)?;
        let mut result = Ok(());
        let tip = start.follow(path, 1., |next| {
            // A cut can round to its neighbouring knot on one host.
            if result.is_ok()
                && screen(previous.point()).map(f32::to_bits)
                    != screen(next.point()).map(f32::to_bits)
            {
                result = self.segment(previous, next, radius, colour);
            }
            previous = next;
        })?;
        if result.is_err() {
            self.frame.count = count;
        }
        result.map(|()| tip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lorien::{Motion, Point, Trace};

    #[test]
    fn rejected_draw_preserves_the_previous_leg_and_its_origin() -> Result<(), Error> {
        use super::super::bridge::trial_draw;
        let poses = || {
            ROOT.with_borrow(|root| {
                let leg = root.as_ref().ok_or(Error::Unrelated)?;
                Ok::<_, Error>((leg.at(0.)?[0], leg.at(1.)?[0]))
            })
        };
        assert!(trial_draw(390., 640., 0., 2, 0).is_null());
        assert!(ROOT.with_borrow(Option::is_none));
        assert!(!trial_draw(390., 640., 0., 2, 512).is_null());
        let first = poses()?;
        assert!(trial_draw(760., 640., 0.5, 2, 1).is_null());
        assert_eq!(poses()?, first);
        assert!(!trial_draw(1280., 720., 1., 2, 512).is_null());
        let (start, end) = poses()?;
        assert_eq!(start, first.1);
        assert_ne!(end.point(), first.1.point());
        first.1.require_same_origin(end)?;
        #[cfg(feature = "lines")]
        {
            assert!(!super::super::lines::trial_view(1280., 720., 1., 2, 40., 80.).is_null());
            let (before_pan, after_pan) = poses()?;
            assert_eq!(before_pan, end);
            assert_eq!(
                after_pan.point(),
                Point::new(end.point().x + 40., end.point().y + 80.)
            );
        }
        Ok(())
    }

    #[test]
    fn a_second_seed_cannot_replace_the_tip_even_at_the_same_position() -> Result<(), Error> {
        let mut frame = Frame::EMPTY;
        let a = Point::default();
        let b = Point::new(4., 8.);
        let [root] = Motion::from_point(a)?.at(0.)?;
        let [stray] = Motion::from_point(b)?.at(0.)?;
        let route = Trace::<2>::through(&[a, b])?;
        let mut pen = frame.begin(root, 2)?;
        let tip = pen.trace(root, route.line(), 1., [1.; 3])?;
        assert_eq!(tip.point(), stray.point());
        assert_eq!(pen.dot(stray, 2., [1.; 3]), Err(Error::Unrelated));
        pen.dot(tip, 2., [1.; 3])?;
        assert!(matches!(frame.begin(stray, 2), Err(Error::Unrelated)));
        Ok(())
    }

    #[test]
    fn a_detached_or_folded_mark_cannot_add_ink() -> Result<(), Error> {
        let mut frame = Frame::EMPTY;
        let a = Point::default();
        let b = Point::new(4., 8.);
        let [start, folded] = Motion::from_point(a)?.at(0.)?;
        let route = Trace::<2>::through(&[b, a])?;
        let colour = [1.; 3];
        let mut pen = frame.begin(start, 1)?;
        pen.dot(folded, 4., colour)?;
        assert_eq!(
            pen.trace(start, route.line(), 1., colour),
            Err(Error::Unrelated)
        );
        assert_eq!(pen.frame.count, 0);
        let end = pen.trace(start, route.line().reverse(), 1., colour)?;
        assert_eq!(pen.frame.count, 1);
        assert_eq!(end.point(), b);
        assert_eq!(pen.dot(end, 1., colour), Err(Error::Capacity));
        Ok(())
    }
}
