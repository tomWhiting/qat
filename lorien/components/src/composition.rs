//! Retain a small composition across movement, reordering and input.
use lorien::{Error, Journey, Point, Slot, Target};

/// One mounted composition. Ids name subjects, array positions name stable
/// slots, and each accepted drawing supplies the next set of hit positions.
pub struct Composition<Id, const N: usize, const LEGS: usize> {
    journey: Journey<N, LEGS>,
    ids: [Id; N],
    shown: Option<[(Point, f64); N]>,
    held: Option<usize>,
}

fn distinct<Id: Eq>(ids: &[Id]) -> Result<(), Error> {
    for (i, id) in ids.iter().enumerate() {
        if ids[..i].contains(id) {
            return Err(Error::Unrelated);
        }
    }
    Ok(())
}

impl<Id: Copy + Eq, const N: usize, const LEGS: usize> Composition<Id, N, LEGS> {
    /// Start at a point with all other parts folded into the first.
    /// Nothing can be picked before the first accepted drawing.
    ///
    /// # Errors
    /// Reject duplicate subjects, empty storage or an invalid source.
    pub fn new(source: Point, ids: [Id; N]) -> Result<Self, Error> {
        distinct(&ids)?;
        Ok(Self {
            journey: Journey::new(source)?,
            ids,
            shown: None,
            held: None,
        })
    }

    /// Redirect the composition. A folded slot can receive a fresh subject.
    /// Use a different id for a replacement even if its label is unchanged.
    ///
    /// # Errors
    /// Reject duplicate ids, replacing visible subjects and invalid journeys.
    /// On error, retain the old plan, hit positions and held subject.
    pub fn plan(&mut self, ids: [Id; N], stops: &[[Target; N]]) -> Result<(), Error> {
        if ids != self.ids {
            distinct(&ids)?;
            for (i, id) in ids.iter().enumerate() {
                if *id != self.ids[i] && self.shown.as_ref().map_or(i == 0, |frame| frame[i].1 > 0.)
                {
                    return Err(Error::Unrelated);
                }
            }
        }
        self.journey.plan(stops)?;
        self.ids = ids;
        Ok(())
    }

    /// Publish the drawing and pick positions together. Build into scratch
    /// and return the finished packet. External writes cannot be rolled back.
    ///
    /// # Errors
    /// Invalid progress or a failed build leaves the previous drawing active.
    pub fn present<R>(
        &mut self,
        progress: f64,
        build: impl for<'pose> FnOnce([(Id, Slot<'pose>); N]) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let ((packet, shown), folded) =
            self.journey
                .present_tracking(progress, self.held, |slots| {
                    let parts = std::array::from_fn(|i| (self.ids[i], slots[i]));
                    let result = build(parts)?;
                    Ok((result, slots.map(|s| (s.point(), s.separation()))))
                })?;
        self.accept(shown, folded);
        Ok(packet)
    }

    /// Enter the part named by the inner composition's root. At half
    /// progress the outer journey is complete and the inner one begins.
    /// Draw the shared mark once. Both compositions pick in outer coordinates.
    ///
    /// ```
    /// use lorien::{Point, Target::At};
    /// use lorien_components::Composition;
    ///
    /// let dot = Point::default();
    /// let mut map = Composition::<_, 2, 1>::new(dot, ["map", "sound"])?;
    /// map.plan(["map", "sound"], &[[At(dot), At(Point::new(40., 20.))]])?;
    ///
    /// // Sound only knows its own coordinates.
    /// let mut sound = Composition::<_, 2, 1>::new(dot, ["sound", "level"])?;
    /// sound.plan(["sound", "level"], &[[At(dot), At(Point::new(0., 12.))]])?;
    ///
    /// let mut draw = |t| map.unfold(t, &mut sound, |_, [_, (_, level)]| Ok(level.point()));
    /// assert_eq!(draw(0.5)?, Point::new(40., 20.));
    /// assert_eq!(draw(0.75)?, Point::new(40., 26.));
    /// assert_eq!(draw(0.)?, dot);
    /// # Ok::<(), lorien::Error>(())
    /// ```
    ///
    /// # Errors
    /// Reject an unrelated root, invalid placement or failed build.
    /// Both drawings and both presses survive a refusal.
    pub fn unfold<const M: usize, const STEPS: usize, R>(
        &mut self,
        progress: f64,
        inner: &mut Composition<Id, M, STEPS>,
        build: impl for<'pose> FnOnce(
            [(Id, Slot<'pose>); N],
            [(Id, Slot<'pose>); M],
        ) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let through = self
            .ids
            .iter()
            .position(|id| *id == inner.ids[0])
            .ok_or(Error::Unrelated)?;
        let ((packet, outside, inside), [folded, inner_folded]) = self.journey.unfold(
            progress,
            through,
            &mut inner.journey,
            [self.held, inner.held],
            |outer, local| {
                let packet = build(
                    std::array::from_fn(|i| (self.ids[i], outer[i])),
                    std::array::from_fn(|i| (inner.ids[i], local[i])),
                )?;
                Ok((
                    packet,
                    outer.map(|s| (s.point(), s.separation())),
                    local.map(|s| (s.point(), s.separation())),
                ))
            },
        )?;
        self.accept(outside, folded);
        inner.accept(inside, inner_folded);
        Ok(packet)
    }

    const fn accept(&mut self, shown: [(Point, f64); N], folded: bool) {
        self.shown = Some(shown);
        if folded {
            self.held = None;
        }
    }

    /// Capture the first matching visible part, in slot order. The hit
    /// test receives the same id, point and separation as the accepted drawing.
    /// A new press supersedes any previous one, including on a miss.
    pub fn press(&mut self, mut hit: impl FnMut(Id, Point, f64) -> bool) -> Option<Id> {
        self.held = self
            .shown
            .as_ref()?
            .iter()
            .enumerate()
            .position(|(i, &(p, size))| size > 0. && hit(self.ids[i], p, size));
        self.held.map(|i| self.ids[i])
    }

    /// Consume the captured subject once. A folded subject cancels the
    /// press. The caller still checks whether the action is available.
    pub fn release(&mut self) -> Option<Id> {
        self.held.take().map(|i| self.ids[i])
    }

    /// Abandon a gesture without activating the held subject.
    pub const fn cancel(&mut self) {
        self.held = None;
    }
}
