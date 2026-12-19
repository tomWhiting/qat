//! One policy per view. Override a direction with a struct update.
//! The application resolves permitted links, versions and the way out.
use lorien::Error;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Freedom {
    Free,
    Guided,
    Disabled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Navigation {
    pub across: Freedom,
    pub depth: Freedom,
    pub time: Freedom,
}

impl Navigation {
    /// Check the declarations for one space. Pass one destination per atom
    /// and the explicit way out, root last. The host checks each link for
    /// reachability and permission. No traversal happens here.
    ///
    /// # Errors
    /// Refuse a missing destination, disabled entry with declared atoms or
    /// an exit from a non-root space whose final address is not the root.
    pub fn check_routes<Id: Copy + Eq>(
        self,
        root: Id,
        here: Id,
        way_out: &[Id],
        destinations: &[Option<Id>],
    ) -> Result<(), Error> {
        if (here != root && way_out.last() != Some(&root))
            || (!destinations.is_empty() && !self.depth.allows(true))
            || destinations.iter().any(Option::is_none)
        {
            return Err(Error::Unrelated);
        }
        Ok(())
    }
}

impl Freedom {
    /// Explicit exit is independent of these choices.
    #[must_use]
    pub const fn allows(self, via_link: bool) -> bool {
        match self {
            Self::Free => true,
            Self::Guided => via_link,
            Self::Disabled => false,
        }
    }
}

/// Resistance at one resting place, in the caller's distance units.
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    dead_zone: f64,
    hold: f64,
}

impl Stop {
    /// # Errors
    /// Reject negative or nonfinite distances and holds outside 0..=1.
    pub fn new(dead_zone: f64, hold: f64) -> Result<Self, Error> {
        if !dead_zone.is_finite() || dead_zone < 0. {
            return Err(Error::Coordinate);
        }
        if !(0.0..=1.).contains(&hold) {
            return Err(Error::Fraction);
        }
        Ok(Self { dead_zone, hold })
    }

    /// Total signed displacement from rest, never a per-event delta.
    /// At full hold only a link or explicit exit can move the view.
    /// # Errors
    /// Reject nonfinite displacements.
    pub fn drag(self, distance: f64) -> Result<f64, Error> {
        if !distance.is_finite() {
            return Err(Error::Coordinate);
        }
        Ok((distance.abs() - self.dead_zone).max(0.).copysign(distance) * (1. - self.hold))
    }

    /// Begin observing a flick at the crossing. Use its signed peak in
    /// logical pixels and the timestamp of the last event in milliseconds.
    /// # Errors
    /// Reject a missing direction, invalid peak or invalid time.
    pub fn land(self, peak: f64, now: f64, cancelled: bool) -> Result<Landing, Error> {
        if !now.is_finite() || peak == 0. || !peak.is_finite() {
            return Err(Error::Coordinate);
        }
        let size = peak.abs();
        Ok(Landing {
            stop: self,
            sign: peak.signum(),
            last: now,
            start: now,
            peak: size,
            reference: size,
            mean: size,
            trend: size,
            low: size,
            count: 0,
            reverse: 0.,
            cancelled,
        })
    }
}

/// One landing per independent input stream. Discard on the first admitted turn.
#[derive(Debug)]
pub struct Landing {
    stop: Stop,
    sign: f64,
    last: f64,
    start: f64,
    peak: f64,
    reference: f64,
    mean: f64,
    trend: f64,
    low: f64,
    count: u8,
    reverse: f64,
    cancelled: bool,
}

impl Landing {
    /// Observe the flight without storing distance for replay. A distinct new
    /// push bypasses the coast buffer. A sustained push spends it after arrival.
    /// # Errors
    /// Nonfinite samples and regressing times leave the landing unchanged.
    pub fn roll(&mut self, delta: f64, now: f64, moving: bool) -> Result<f64, Error> {
        if !delta.is_finite() || !now.is_finite() || now < self.last {
            return Err(Error::Coordinate);
        }
        if delta == 0. || self.stop.hold >= 1. {
            return Ok(0.);
        }
        let gap = now - self.last;
        self.last = now;
        let size = delta.abs();
        let turn = delta * (1. - self.stop.hold);
        if delta * self.sign < 0. {
            self.reverse += size;
            return Ok(if self.reverse >= 5. || gap >= 200. {
                turn
            } else {
                0.
            });
        }
        self.reverse = 0.;
        if gap >= 200. {
            self.peak = size;
            self.mean = size;
            self.trend = size;
            self.low = size;
            self.count = 0;
            self.start = now;
            self.reference = size;
            self.stop.dead_zone = 0.;
            return Ok(if moving { 0. } else { turn });
        }
        if !moving
            && ((self.cancelled && size >= 40_f64.max(1.5 * self.peak))
                || (self.low < self.peak * 0.6 && size > 12_f64.max(3. * self.low)))
        {
            return Ok(turn);
        }
        // Smooth jitter over 40 ms. Measure sustained effort from the last
        // substantial rise, including acceleration after the crossing.
        self.mean = (size - self.mean).mul_add(1. - (-gap / 40.).exp(), self.mean);
        if self.mean >= self.peak {
            self.peak = self.mean;
            self.low = self.mean;
        }
        if self.peak > self.reference * 1.08 {
            self.start = now;
            self.reference = self.peak;
        }
        // The crossing peak still identifies a fresh push. For sustained
        // travel compare the current pace with a slower moving average.
        self.trend = (self.mean - self.trend)
            .mul_add(1. - (-gap / 400.).exp(), self.trend)
            .max(self.mean);
        self.low = self.low.min(self.mean);
        self.count = self.count.saturating_add(1);
        if moving {
            return Ok(0.);
        }
        let absorbed = size.min(self.stop.dead_zone);
        self.stop.dead_zone -= absorbed;
        if now - self.start < 260. || self.count < 4 || self.mean < self.trend * 0.92 {
            return Ok(0.);
        }
        Ok(self.sign * (size - absorbed) * (1. - self.stop.hold))
    }
}
