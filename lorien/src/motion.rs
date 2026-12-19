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

    // Only a joint presentation may attach a slot from another journey.
    fn carry(self, local: Slot<'_>) -> Result<Self, Error> {
        let offset = local.point().difference(local.0.origin);
        let p = self.point();
        let scale = self.separation();
        let point =
            Point::new(offset.x.mul_add(scale, p.x), offset.y.mul_add(scale, p.y)).check()?;
        let separation = scale * local.separation();
        if scale > 0.
            && ((local.separation() > 0. && separation == 0.)
                || (offset != Point::default() && point == p))
        {
            return Err(Error::Precision);
        }
        Ok(Self(Placement {
            point,
            separation,
            ..self.0
        }))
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

// Sampling is read-only. Nothing can advance while a sibling may still refuse.
struct Sample<'pose, const N: usize> {
    index: usize,
    local: f64,
    slots: [Slot<'pose>; N],
}

// An open pair must come back together, even if another instance has
// identical subjects and geometry. Addresses change when Rust values move.
#[derive(Debug, Clone, Copy)]
enum Pair {
    Free,
    Outer(usize, usize),
    Inner(usize),
}

/// A bounded series of connected movements with one reversible playhead.
/// The caller supplies progress. No time, drawing or subject policy lives here.
#[derive(Debug)]
pub struct Journey<const N: usize, const LEGS: usize> {
    legs: [Option<Motion<N>>; LEGS],
    count: u16,
    current: usize,
    pair: Pair,
}

impl<const N: usize, const LEGS: usize> Journey<N, LEGS> {
    /// Initially only the source is separate. The remaining slots ride it.
    ///
    /// # Errors
    /// Reject empty storage or an invalid source.
    pub fn new(source: Point) -> Result<Self, Error> {
        let mut legs = [const { None }; LEGS];
        *legs.first_mut().ok_or(Error::Capacity)? = Some(Motion::from_point(source)?);
        Ok(Self {
            legs,
            count: 1,
            current: 0,
            pair: Pair::Free,
        })
    }

    /// Replace the itinerary from the last accepted pose. Equal portions
    /// of the unit interval go to each leg. A repeated plan is a redirect,
    /// so call this only when the destinations change.
    ///
    /// # Errors
    /// Reject an empty plan, more than LEGS or 65,535 destinations, or
    /// any disconnected step. A refusal leaves the old journey usable.
    pub fn plan(&mut self, stops: &[[Target; N]]) -> Result<(), Error> {
        if !matches!(self.pair, Pair::Free) {
            return Err(Error::Unrelated);
        }
        let count = u16::try_from(stops.len()).map_err(|_| Error::Capacity)?;
        if count == 0 || stops.len() > LEGS {
            return Err(Error::Capacity);
        }
        let mut legs = [const { None }; LEGS];
        let mut previous = self.legs[self.current].as_ref().ok_or(Error::Capacity)?;
        for (leg, &stop) in legs.iter_mut().zip(stops) {
            let mut next = previous.to(stop)?;
            // Only the first departure uses the retained sample. Subsequent
            // departures inherit the preceding endpoint, including its joins.
            next.shown = None;
            previous = leg.insert(next);
        }
        // Even a second redirect before the first frame departs from here.
        legs[0].as_mut().ok_or(Error::Capacity)?.shown = Some(0.);
        self.legs = legs;
        self.count = count;
        self.current = 0;
        Ok(())
    }

    /// Sample in either direction without traversing intervening frames.
    ///
    /// # Errors
    /// Invalid progress or a rejected drawing leaves the playhead unchanged.
    pub fn present<R>(
        &mut self,
        progress: f64,
        build: impl for<'pose> FnOnce([Slot<'pose>; N]) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.present_tracking(progress, None, build)
            .map(|(result, _)| result)
    }

    /// Follow this journey to a slot, then open a local journey there.
    /// The shared stop is at half progress. Both arrays use the outer
    /// coordinates and share one root mark at `through` and inner slot zero.
    /// Report folds of the two tracked slots as in [`Self::present_tracking`].
    /// Keep both journeys together while progress exceeds half. Return through
    /// this same entrance before presenting or replanning either one alone.
    ///
    /// # Errors
    /// Refuse a mismatched pair, missing or folded entrance, an inner route that no longer
    /// starts at its seed, invalid progress, unrepresentable placement or
    /// rejected drawing without advancing either journey.
    pub fn unfold<const M: usize, const STEPS: usize, R>(
        &mut self,
        progress: f64,
        through: usize,
        inner: &mut Journey<M, STEPS>,
        tracked: [Option<usize>; 2],
        build: impl for<'pose> FnOnce([Slot<'pose>; N], [Slot<'pose>; M]) -> Result<R, Error>,
    ) -> Result<(R, [bool; 2]), Error> {
        let t = unit(progress)? * 2.;
        // A redirect may have replaced the local point with an open view.
        let start = inner.legs[0].as_ref().ok_or(Error::Capacity)?;
        if start.from[0] != Target::At(start.origin)
            || start.extent[0] < 1.
            || start.from[1..]
                .iter()
                .any(|part| *part != Target::Joined(0))
        {
            return Err(Error::Unrelated);
        }
        let mut outer = self.sample(t.min(1.))?;
        // A join i/n in the child has address (n+i)/(2n) in this journey.
        // Subtracting 1 from the doubled address can miss i/n by one ulp.
        // Recognise only the exact composite address, never its neighbours.
        let n = f64::from(inner.count);
        let local = (t - 1.).max(0.);
        let i = (local * n).round();
        let mut child = inner.sample(if t.to_bits() == ((n + i) / n).to_bits() {
            i / n
        } else {
            local
        })?;
        let anchor = *outer.slots.get(through).ok_or(Error::Unrelated)?;
        if t > 1. && anchor.separation() == 0. {
            return Err(Error::Unrelated);
        }
        for slot in &mut child.slots {
            *slot = anchor.carry(*slot)?;
        }
        outer.slots[through] = child.slots[0];
        if t > 1. {
            // Folded passengers still belong to the shared mark as it moves.
            let end = self.legs[outer.index].as_ref().ok_or(Error::Capacity)?;
            for (slot, target) in outer.slots.iter_mut().zip(&end.to) {
                if *target == Target::Joined(through) {
                    slot.0.point = child.slots[0].point();
                }
            }
        }
        let folds = [
            self.folded(&outer, tracked[0])?
                || (tracked[0] == Some(through) && inner.folded(&child, Some(0))?),
            inner.folded(&child, tracked[1])?
                || (tracked[1] == Some(0) && self.folded(&outer, Some(through))?),
        ];
        let pair = match (self.pair, inner.pair) {
            (Pair::Free, Pair::Free) if t <= 1. => None,
            (Pair::Free, Pair::Free) => {
                use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
                static NEXT: AtomicUsize = AtomicUsize::new(0);
                Some(
                    NEXT.try_update(Relaxed, Relaxed, |v| v.checked_add(1))
                        .map_err(|_| Error::Capacity)?,
                )
            }
            (Pair::Outer(key, at), Pair::Inner(other)) if key == other && at == through => {
                (t > 1.).then_some(key)
            }
            _ => return Err(Error::Unrelated),
        };
        let packet = build(outer.slots, child.slots)?;
        self.pair = pair.map_or(Pair::Free, |key| Pair::Outer(key, through));
        inner.pair = pair.map_or(Pair::Free, Pair::Inner);
        self.accept(&outer);
        inner.accept(&child);
        Ok((packet, folds))
    }

    /// As [`Self::present`], also reporting whether the tracked slot folded
    /// at a crossed stop or at the new pose. Only inspect intervening stops
    /// when a slot is tracked. No intermediate drawings are needed.
    ///
    /// # Errors
    /// An invalid slot, invalid progress or a rejected drawing leaves the
    /// playhead unchanged.
    pub fn present_tracking<R>(
        &mut self,
        progress: f64,
        tracked: Option<usize>,
        build: impl for<'pose> FnOnce([Slot<'pose>; N]) -> Result<R, Error>,
    ) -> Result<(R, bool), Error> {
        if !matches!(self.pair, Pair::Free) {
            return Err(Error::Unrelated);
        }
        let sample = self.sample(progress)?;
        let folded = self.folded(&sample, tracked)?;
        let result = build(sample.slots)?;
        self.accept(&sample);
        Ok((result, folded))
    }

    fn accept(&mut self, sample: &Sample<'_, N>) {
        let Some(leg) = &mut self.legs[sample.index] else {
            unreachable!("the sampled leg is retained until acceptance")
        };
        leg.shown = Some(sample.local);
        self.current = sample.index;
    }

    fn folded(&self, sample: &Sample<'_, N>, tracked: Option<usize>) -> Result<bool, Error> {
        let Some(i) = tracked else { return Ok(false) };
        let slot = sample.slots.get(i).ok_or(Error::Capacity)?;
        let crossed = sample.index.min(self.current)..sample.index.max(self.current);
        Ok(slot.separation() == 0.
            || self.legs[crossed]
                .iter()
                .flatten()
                .any(|leg| matches!(leg.to[i], Target::Joined(_))))
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "The nearest join of a unit fraction over a u16 number of legs fits u16."
    )]
    fn sample<'pose>(&self, progress: f64) -> Result<Sample<'pose, N>, Error> {
        let count = f64::from(self.count);
        let position = unit(progress)? * count;
        let nearest = position.round();
        let index = nearest as u16;
        // Multiplying i/count back by count can miss i, or round a
        // neighbour onto i. Only the address i/count is the actual join.
        let joint = nearest / count;
        let delta = if progress.to_bits() == joint.to_bits() {
            0.
        } else if position.to_bits() == nearest.to_bits() {
            (progress - joint) * count
        } else {
            position - nearest
        };
        let (index, local) = if delta < 0. || index == self.count {
            (index - 1, 1. + delta)
        } else {
            (index, delta)
        };
        let index = usize::from(index);
        let leg = self.legs[index].as_ref().ok_or(Error::Capacity)?;
        Ok(Sample {
            index,
            local,
            slots: leg.sample(local)?.map(Slot),
        })
    }
}
