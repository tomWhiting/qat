//! One installed program per filter. Count bytes of completed compact
//! objects, even across records. Install on demand at the next object.
//! A refusal or four consecutive exits permanently retires this candidate.
use super::{flat, keys::Keys, native::Element};
use lodestone_jq::Plan;
use std::cell::RefCell;

// Sweep this against predicted remaining work before adopting a policy.
pub const TRIAL_BYTES: usize = 16 * 1024;

enum Phase<'p> {
    Learning(usize),
    Installed { code: Element<'p>, misses: u8 },
    Retired,
}
pub struct Tier<'p> {
    plan: &'p Plan<'p>,
    phase: RefCell<Phase<'p>>,
    #[cfg(test)]
    pub counts: std::cell::Cell<[usize; 3]>,
}

impl<'p> Tier<'p> {
    pub fn new(plan: &'p Plan<'p>, bytes: usize) -> Self {
        Self {
            plan,
            phase: RefCell::new(Phase::Learning(bytes)),
            #[cfg(test)]
            counts: Default::default(),
        }
    }
    #[cfg(test)]
    fn count(&self, index: usize) {
        let mut n = self.counts.get();
        n[index] += 1;
        self.counts.set(n);
    }
}

impl Keys for Tier<'_> {
    fn element(&self, bytes: &[u8], plan: &Plan<'_>) -> u64 {
        if bytes.first() != Some(&b'{') {
            return 0;
        }
        if !super::native::agrees(self.plan, plan) {
            return 0;
        }
        let mut phase = self.phase.borrow_mut();
        if matches!(*phase, Phase::Learning(0)) {
            #[cfg(test)]
            self.count(0);
            *phase = match Element::new(self.plan) {
                Some(code) => Phase::Installed { code, misses: 0 },
                None => Phase::Retired,
            };
        }
        match &mut *phase {
            Phase::Learning(left) => {
                let word = flat::probe(bytes, plan);
                *left = left.saturating_sub(word as u16 as usize);
                word
            }
            Phase::Installed { code, misses } => {
                let word = code.probe(bytes);
                if word == 0 {
                    #[cfg(test)]
                    self.count(2);
                    *misses += 1;
                    if *misses == 4 {
                        *phase = Phase::Retired;
                    }
                } else {
                    #[cfg(test)]
                    self.count(1);
                    *misses = 0;
                }
                word
            }
            Phase::Retired => flat::probe(bytes, plan),
        }
    }
}
