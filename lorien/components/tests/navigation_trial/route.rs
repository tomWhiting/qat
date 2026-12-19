//! A private route for one reader. D names a versioned destination (and
//! relationship when relevant), P is a small bookmark in the host. Neither
//! the order on screen nor the draft itself belongs in the route.
use lorien_components::margin::Tuck;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Home,
    Full,
    Stale,
    Unavailable,
}

#[derive(Clone, Copy)]
pub enum Step<D, P> {
    Enter { to: D, leaving: P },
    Back,
}

/// The current destination plus at most 31 previous visits. A loop can
/// visit the same destination with different bookmarks. No lookup by name.
pub struct Route<D, P> {
    here: D,
    history: [Option<(D, Option<P>)>; 31],
    depth: usize,
    last: u64,
    landed: u64,
    pending: Option<Step<D, P>>,
    landing: Tuck<P>,
}

impl<D: Copy, P: Copy> Route<D, P> {
    pub const fn new(home: D) -> Self {
        Self {
            here: home,
            history: [None; 31],
            depth: 0,
            last: 0,
            landed: 0,
            pending: None,
            landing: Tuck::new(),
        }
    }

    pub const fn here(&self) -> D {
        self.here
    }

    /// Each deliberate push gets a strictly increasing positive number.
    /// Its tail and any deferred callbacks carry the original number.
    pub fn begin(&mut self, intent: u64, step: Step<D, P>) -> Result<D, Refusal> {
        if intent <= self.last {
            return Err(Refusal::Stale);
        }
        // Supersede the preview, but keep the last arrival's bookmark
        // until a successful move or a deliberate change of focus.
        self.pending = None;
        self.last = intent;
        let target = match step {
            Step::Enter { .. } if self.depth == self.history.len() => return Err(Refusal::Full),
            Step::Enter { to, .. } => to,
            Step::Back => self.previous()?.0,
        };
        self.pending = Some(step);
        Ok(target)
    }

    fn previous(&self) -> Result<(D, Option<P>), Refusal> {
        let i = self.depth.checked_sub(1).ok_or(Refusal::Home)?;
        self.history[i].ok_or(Refusal::Home)
    }

    /// Reversing a preview leaves the last successful arrival intact.
    pub const fn cancel(&mut self, intent: u64) {
        if intent == self.last {
            self.pending = None;
        }
    }

    /// Synchronous host notification of a newer edit or focus choice.
    pub const fn intervene(&mut self) {
        // Unlike a reversal, intervening while returning supersedes
        // that visit's bookmark even if the user retries Back later.
        if matches!(self.pending, Some(Step::Back))
            && let Some((_, place)) = &mut self.history[self.depth - 1]
        {
            *place = None;
        }
        self.pending = None;
        self.landing.take_return();
    }

    /// Only the participant's current, unambiguous resolution may commit
    /// this step. A failed return keeps the bookmark available for a retry.
    pub fn arrive(&mut self, intent: u64, available: impl FnOnce(D) -> bool) -> Result<D, Refusal> {
        if intent != self.last {
            return Err(Refusal::Stale);
        }
        let step = self.pending.take().ok_or(Refusal::Stale)?;
        let (to, place) = match step {
            Step::Enter { to, leaving } => (to, Some(leaving)),
            Step::Back => self.previous()?,
        };
        if !available(to) {
            return Err(Refusal::Unavailable);
        }
        self.landing.take_return();
        match step {
            Step::Enter { .. } => {
                self.history[self.depth] = Some((self.here, place));
                self.depth += 1;
            }
            Step::Back => {
                self.depth -= 1;
                self.history[self.depth] = None;
                if let Some(place) = place {
                    self.landing.park(place);
                    self.landing.reveal();
                }
            }
        }
        self.here = to;
        self.landed = intent;
        Ok(to)
    }

    /// Call only when the editor is ready. A late callback cannot consume
    /// the bookmark for a later return, even on another visit to this place.
    pub const fn restore(&mut self, intent: u64) -> Option<P> {
        if intent == self.landed && self.pending.is_none() {
            self.landing.take_return()
        } else {
            None
        }
    }
}
