//! The playback position. The reader only ever asks a clock where it is,
//! so a player, a wall clock and a test clock are interchangeable.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

/// Replaceable player. Positions are milliseconds of audio. A clock never
/// reports a position past the audio that exists (`set_limit_ms`).
pub trait PlaybackClock {
    fn name(&self) -> String;
    /// True when no audio device is involved.
    fn simulated(&self) -> bool;
    /// # Errors
    /// The player is gone. The reader stops claiming progress.
    fn position_ms(&mut self) -> Result<u64, String>;
    fn paused(&self) -> bool;
    /// # Errors
    /// The player is gone.
    fn set_paused(&mut self, paused: bool) -> Result<(), String>;
    /// # Errors
    /// The player is gone.
    fn seek_ms(&mut self, ms: u64) -> Result<(), String>;
    fn set_limit_ms(&mut self, ms: u64);
    /// Hand over newly generated audio. Simulated clocks ignore it.
    ///
    /// # Errors
    /// The player is gone.
    fn feed(&mut self, _header: Option<&[u8]>, _pcm: &[u8]) -> Result<(), String> {
        Ok(())
    }
    /// Stop any owned player. Called before the host exits.
    fn close(&mut self) {}
}

#[derive(Default)]
pub struct VirtualState {
    pub pos: u64,
    pub paused: bool,
    pub limit: u64,
    pub seeks: Vec<u64>,
    pub pause_calls: usize,
    pub fail: Option<String>,
}

/// A hand-driven clock for deterministic checks. Clones share one state.
#[derive(Clone, Default)]
pub struct VirtualClock(pub Rc<RefCell<VirtualState>>);

impl VirtualClock {
    /// Let time pass, as a player would while unpaused.
    pub fn advance(&self, ms: u64) {
        let mut s = self.0.borrow_mut();
        if !s.paused {
            s.pos = (s.pos + ms).min(s.limit);
        }
    }

    /// Hold the player at an absolute time without issuing a seek.
    pub fn hold_at(&self, ms: u64) {
        let mut s = self.0.borrow_mut();
        s.pos = ms.min(s.limit);
    }

    #[must_use]
    pub fn seeks(&self) -> Vec<u64> {
        self.0.borrow().seeks.clone()
    }

    pub fn disconnect(&self, reason: &str) {
        self.0.borrow_mut().fail = Some(reason.into());
    }
}

impl PlaybackClock for VirtualClock {
    fn name(&self) -> String {
        "virtual clock".into()
    }

    fn simulated(&self) -> bool {
        true
    }

    fn position_ms(&mut self) -> Result<u64, String> {
        let s = self.0.borrow();
        s.fail.clone().map_or(Ok(s.pos.min(s.limit)), Err)
    }

    fn paused(&self) -> bool {
        self.0.borrow().paused
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), String> {
        let mut s = self.0.borrow_mut();
        if let Some(e) = &s.fail {
            return Err(e.clone());
        }
        s.paused = paused;
        s.pause_calls += 1;
        Ok(())
    }

    fn seek_ms(&mut self, ms: u64) -> Result<(), String> {
        let mut s = self.0.borrow_mut();
        if let Some(e) = &s.fail {
            return Err(e.clone());
        }
        s.pos = ms.min(s.limit);
        s.seeks.push(ms);
        Ok(())
    }

    fn set_limit_ms(&mut self, ms: u64) {
        self.0.borrow_mut().limit = ms;
    }
}

/// Real time with no audio device: simulated playback.
pub struct WallClock {
    origin: Instant,
    base_ms: u64,
    paused: bool,
    limit: u64,
    /// Report a lost player once this much has been played. For exercising
    /// the failure path through the executable.
    pub fail_after_ms: Option<u64>,
}

impl WallClock {
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
            base_ms: 0,
            paused: false,
            limit: 0,
            fail_after_ms: None,
        }
    }

    fn now(&self) -> u64 {
        if self.paused {
            return self.base_ms.min(self.limit);
        }
        let elapsed = u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.base_ms.saturating_add(elapsed).min(self.limit)
    }

    fn settle(&mut self) {
        self.base_ms = self.now();
        self.origin = Instant::now();
    }
}

impl Default for WallClock {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackClock for WallClock {
    fn name(&self) -> String {
        "simulated playback (wall clock, no audio device)".into()
    }

    fn simulated(&self) -> bool {
        true
    }

    fn position_ms(&mut self) -> Result<u64, String> {
        let now = self.now();
        match self.fail_after_ms {
            Some(at) if now >= at => Err("forced player error".into()),
            _ => Ok(now),
        }
    }

    fn paused(&self) -> bool {
        self.paused
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), String> {
        self.settle();
        self.paused = paused;
        Ok(())
    }

    fn seek_ms(&mut self, ms: u64) -> Result<(), String> {
        self.base_ms = ms.min(self.limit);
        self.origin = Instant::now();
        Ok(())
    }

    fn set_limit_ms(&mut self, ms: u64) {
        // Waiting at the old limit must not count as time played.
        self.settle();
        self.limit = ms;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_clock_stops_at_available_audio_and_counts_seeks() {
        let handle = VirtualClock::default();
        let mut clock = handle.clone();
        clock.set_limit_ms(1000);
        handle.advance(700);
        assert_eq!(clock.position_ms(), Ok(700));
        handle.advance(700);
        assert_eq!(clock.position_ms(), Ok(1000));
        clock.set_paused(true).unwrap();
        handle.advance(10);
        clock.seek_ms(5000).unwrap();
        assert_eq!(clock.position_ms(), Ok(1000));
        assert_eq!(handle.seeks(), [5000]);
        handle.disconnect("gone");
        assert!(clock.position_ms().is_err());
    }
}
