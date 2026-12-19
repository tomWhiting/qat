//! One movement between two arrangements of the same attachment points.
use crate::{Error, Line, Point, unit};
use core::marker::PhantomData;

/// The destination of one stable slot within a movement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// Travel to this point. Lines and regions supply points via `at`.
    At(Point),
    /// Gather into another slot. The destination is the other slot's own point.
    Joined(usize),
}

/// One declared part of a presented movement. Only the movement can
/// supply these. Local drawing samples cannot replace a part.
#[derive(Clone, Copy, Debug)]
pub struct Slot<'pose>(Placement<'pose>);

impl<'pose> Slot<'pose> {
    #[must_use]
    pub const fn point(self) -> Point {
        self.0.point()
    }

    #[must_use]
    pub const fn separation(self) -> f64 {
        self.0.separation()
    }

    /// Attach local geometry. It lives for this drawing alone.
    #[must_use]
    pub const fn ink(self) -> Placement<'pose> {
        self.0
    }
}

/// A point and how far its mark has separated from its source.
/// Use separation for local extent, independently of colour and opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement<'pose> {
    // Invariant so two unrelated presentations cannot be shortened to a
    // common lifetime, even at identical coordinates. No frame ID or counter.
    scope: PhantomData<fn(&'pose ()) -> &'pose ()>,
    origin: Point,
    point: Point,
    separation: f64,
}

impl Placement<'_> {
    /// Require a common geometric origin, including after a change of leg.
    /// The caller still owns the identities of things at the same point.
    ///
    /// # Errors
    /// A separate seed at another position cannot enter this drawing.
    pub fn require_same_origin(self, other: Self) -> Result<Self, Error> {
        if self.origin != other.origin {
            return Err(Error::Unrelated);
        }
        Ok(other)
    }

    /// Trace a measured prefix from this placement, including its bends.
    /// The returned tip can start another branch. Extent stays with the mark.
    ///
    /// # Errors
    /// Before visiting anything, refuse a gap, departure from a folded
    /// slot, or a fraction that cannot be cut from this line.
    pub fn follow(
        self,
        line: Line<'_>,
        fraction: f64,
        mut visit: impl FnMut(Self),
    ) -> Result<Self, Error> {
        let [part, _] = line.split(fraction)?;
        if part.at(0.)?.point != self.point || (self.separation == 0. && part.length() > 0.) {
            return Err(Error::Unrelated);
        }
        let mut tip = self;
        part.walk(|point, _| {
            tip.point = point;
            visit(tip);
        });
        Ok(tip)
    }

    /// Divide locally. A folded parent cannot release a visible child.
    ///
    /// # Errors
    /// Reject an invalid destination, fraction or unrepresentable extent.
    pub fn branch(self, end: Point, progress: f64) -> Result<Self, Error> {
        let t = unit(progress)?;
        let separation = self.separation * t;
        if t > 0. && self.separation > 0. && separation == 0. {
            return Err(Error::Precision);
        }
        Ok(Self {
            scope: self.scope,
            origin: self.origin,
            point: self.point.toward(end.check()?, separation),
            separation,
        })
    }

    #[must_use]
    pub const fn point(self) -> Point {
        self.point
    }

    #[must_use]
    pub const fn separation(self) -> f64 {
        self.separation
    }
}

/// Fixed local correspondence. Slot numbers belong to the composition.
///
/// The only initial arrangement is a single point. A subsequent leg
/// inherits every slot from the last accepted pose, or the destination
/// when planning ahead without presenting.
#[derive(Debug)]
pub struct Motion<const N: usize> {
    origin: Point,
    from: [Target; N],
    to: [Target; N],
    extent: [f64; N],
    shown: Option<f64>,
}

impl<const N: usize> Motion<N> {
    /// # Errors
    /// Requires room for the source and a valid coordinate.
    pub fn from_point(source: Point) -> Result<Self, Error> {
        let mut slots = [Target::Joined(0); N];
        *slots.first_mut().ok_or(Error::Capacity)? = Target::At(source.check()?);
        Ok(Self {
            origin: source,
            from: slots,
            to: slots,
            extent: [1.; N],
            shown: None,
        })
    }

    /// Plan the next leg without altering the previous one.
    ///
    /// # Errors
    /// Reject invalid coordinates, missing or indirect anchors, and
    /// exchanges where a source disappears as its replacement separates.
    pub fn to(&self, next: [Target; N]) -> Result<Self, Error> {
        use Target::{At, Joined};
        let (from, extent) = self.departure()?;
        for (old, new) in from.iter().zip(next) {
            if let At(p) = new {
                p.check()?;
            }
            if let Joined(j) = new
                && !matches!(next.get(j), Some(At(_)))
            {
                return Err(Error::Unrelated);
            }
            match (*old, new) {
                (Joined(i), At(_)) if !matches!(next[i], At(_)) => return Err(Error::Unrelated),
                (At(_), Joined(i)) if !matches!(from[i], At(_)) => return Err(Error::Unrelated),
                // A folded part rides its parent, including when the
                // parent itself divides or reunites at this step.
                (Joined(i), Joined(j))
                    if i != j && from[j] != Joined(i) && next[i] != Joined(j) =>
                {
                    return Err(Error::Unrelated);
                }
                _ => {}
            }
        }
        Ok(Self {
            origin: self.origin,
            from,
            extent,
            shown: self.shown.map(|_| 0.),
            to: next,
        })
    }

    fn departure(&self) -> Result<([Target; N], [f64; N]), Error> {
        use Target::{At, Joined};
        let t = match self.shown {
            None | Some(1.) => return Ok((self.to, [1.; N])),
            Some(0.) => return Ok((self.from, self.extent)),
            Some(t) => t,
        };
        let pose = self.at(t)?;
        let mut slots = self.from;
        for (i, slot) in slots.iter_mut().enumerate() {
            *slot = match (self.from[i], self.to[i]) {
                // During division ride the departing child. During reunion
                // stay with that same child until it reaches its parent.
                (Joined(a), Joined(b)) if self.from[b] == Joined(a) => Joined(b),
                (Joined(a), Joined(_)) => Joined(a),
                _ => At(pose[i].point),
            };
        }
        Ok((slots, pose.map(|p| p.separation)))
    }

    /// Build one pose. Only a successful submission advances the starting
    /// point for the next leg. The first attempt leaves planning mode.
    /// Placements belong to this call alone.
    ///
    /// # Errors
    /// Reject invalid progress before calling the builder. Propagate its
    /// refusal without changing the last accepted pose.
    pub fn present<R>(
        &mut self,
        progress: f64,
        build: impl for<'pose> FnOnce([Slot<'pose>; N]) -> Result<R, Error>,
    ) -> Result<R, Error> {
        // Starting playback ends offline planning. Until the first success
        // we can depart only from the original start, even after refusal.
        self.shown.get_or_insert(0.);
        let result = build(self.sample(progress)?.map(Slot))?;
        self.shown = Some(progress);
        Ok(result)
    }

    /// For callers that rebuild a plan each frame. Keep one history per
    /// composition. The same leg can be sampled in either direction.
    /// A different leg must depart from the last accepted arrangement.
    ///
    /// # Errors
    /// Refuse a disconnected plan before drawing. On any error the
    /// previous movement remains available, including its folded parts.
    #[expect(
        clippy::float_cmp,
        reason = "A retained part must inherit its exact extent, even while barely separated."
    )]
    pub fn present_after<R>(
        mut self,
        last: &mut Option<Self>,
        progress: f64,
        build: impl for<'pose> FnOnce([Slot<'pose>; N]) -> Result<R, Error>,
    ) -> Result<R, Error> {
        if let Some(previous) = last {
            if previous.origin != self.origin {
                return Err(Error::Unrelated);
            }
            if previous.from == self.from
                && previous.to == self.to
                && previous.extent == self.extent
            {
                return previous.present(progress, build);
            }
            let (from, extent) = previous.departure()?;
            if from != self.from || extent != self.extent {
                return Err(Error::Unrelated);
            }
        }
        let result = self.present(progress, build)?;
        *last = Some(self);
        Ok(result)
    }

    /// Preview all positions without accepting a pose. Reversing needs only the same fraction.
    ///
    /// # Errors
    /// Progress must lie in 0–1. Reject underflow of a visible extent.
    pub fn at(&self, progress: f64) -> Result<[Placement<'static>; N], Error> {
        self.sample(progress)
    }

    fn sample<'pose>(&self, progress: f64) -> Result<[Placement<'pose>; N], Error> {
        let t = unit(progress)?;
        let resolve = |slots: &[Target; N], i: usize| match slots[i] {
            Target::At(p) => (p, 1.),
            Target::Joined(j) => {
                let Target::At(p) = slots[j] else {
                    unreachable!("validated direct anchor")
                };
                (p, 0.)
            }
        };
        let mut lost_extent = false;
        let pose = std::array::from_fn(|i| {
            let (start, before) = resolve(&self.from, i);
            let (end, after) = resolve(&self.to, i);
            let separation = crate::mix(before * self.extent[i], after, t);
            lost_extent |= separation == 0. && ((before > 0. && t < 1.) || (after > 0. && t > 0.));
            Placement {
                scope: PhantomData,
                origin: self.origin,
                point: start.toward(end, t),
                separation,
            }
        });
        if lost_extent {
            return Err(Error::Precision);
        }
        Ok(pose)
    }
}
