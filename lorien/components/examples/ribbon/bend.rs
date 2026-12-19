//! The composition owns the edit. Each host owns its presentation, including
//! an unfinished drag and the clock used to approach a new destination.

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Bend {
    pub value: f64,
    pub remembered: f64,
}

#[derive(Clone, Copy)]
pub enum Action {
    Set(f64),
    Increase,
    Decrease,
    FineIncrease,
    FineDecrease,
    Minimum,
    Maximum,
    Straighten,
    Restore,
}

impl Bend {
    pub const INITIAL: Self = Self {
        value: 0.72,
        remembered: 0.72,
    };

    pub const fn primary(value: f64) -> Action {
        if value == 0. {
            Action::Restore
        } else {
            Action::Straighten
        }
    }

    // A host can ask what would happen without performing the action.
    // An outdated action must never acquire the opposite effect.
    pub fn after(self, action: Action) -> Option<Self> {
        if !(-1.0..=1.).contains(&self.remembered)
            || self.remembered == 0.
            || (self.value != 0. && self.value.to_bits() != self.remembered.to_bits())
        {
            return None;
        }
        let step = |amount| {
            let moved: f64 = self.value + amount;
            // Repeated decimal steps through zero can leave a floating residue.
            if moved.abs() < 8. * f64::EPSILON {
                0.
            } else {
                moved.clamp(-1., 1.)
            }
        };
        let value = match action {
            Action::Set(v) => v,
            Action::Increase => step(0.05),
            Action::Decrease => step(-0.05),
            Action::FineIncrease => step(0.01),
            Action::FineDecrease => step(-0.01),
            Action::Minimum => -1.,
            Action::Maximum => 1.,
            Action::Straighten => 0.,
            Action::Restore if self.value == 0. => self.remembered,
            Action::Restore => return None,
        };
        if !(-1.0..=1.).contains(&value) || self.value.to_bits() == value.to_bits() {
            return None;
        }
        Some(Self {
            value,
            remembered: if value == 0. { self.remembered } else { value },
        })
    }
}
