//! Timers for `setTimeout`, `setInterval` and `setImmediate`.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::time::{Duration, Instant};

/// Longest delay kept. JavaScript cannot tell this from any longer one.
const MAX_DELAY_MS: f64 = 1e12;

#[derive(Debug, Default)]
pub(crate) struct Timers {
    /// Due time, then order of creation, so equal times fire first come first
    /// served.
    queue: BinaryHeap<Reverse<(Instant, u64, u32)>>,
    /// Which queue entry is current for each timer, and its interval if it
    /// repeats. Entries in `queue` without a match here were cancelled.
    active: HashMap<u32, (u64, Option<Duration>)>,
    sequence: u64,
}

impl Timers {
    pub fn set(&mut self, now: Instant, id: u32, delay_ms: f64, repeats: bool) {
        let ms = if delay_ms.is_nan() { 0.0 } else { delay_ms.clamp(0.0, MAX_DELAY_MS) };
        let delay = Duration::from_secs_f64(ms / 1000.0);
        // Browsers and Node also refuse to spin on `setInterval(f, 0)`.
        let interval = repeats.then(|| delay.max(Duration::from_millis(1)));
        self.schedule(now + interval.unwrap_or(delay), id, interval);
    }

    fn schedule(&mut self, due: Instant, id: u32, interval: Option<Duration>) {
        self.sequence += 1;
        self.queue.push(Reverse((due, self.sequence, id)));
        self.active.insert(id, (self.sequence, interval));
    }

    pub fn clear(&mut self, id: u32) {
        self.active.remove(&id);
    }

    /// When the next timer fires.
    pub fn next_due(&mut self) -> Option<Instant> {
        while let Some(Reverse((due, sequence, id))) = self.queue.peek() {
            if self.active.get(id).is_some_and(|(current, _)| current == sequence) {
                return Some(*due);
            }
            self.queue.pop();
        }
        None
    }

    /// Takes one timer that is due.
    pub fn pop_due(&mut self, now: Instant) -> Option<u32> {
        if self.next_due()? > now {
            return None;
        }
        let Reverse((_, _, id)) = self.queue.pop()?;
        match self.active.remove(&id) {
            // Counted from now, so a slow app does not get a burst of ticks.
            Some((_, Some(interval))) => self.schedule(now + interval, id, Some(interval)),
            _ => {}
        }
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_in_order_of_time_then_creation() {
        let now = Instant::now();
        let mut timers = Timers::default();
        timers.set(now, 1, 10.0, false);
        timers.set(now, 2, 5.0, false);
        timers.set(now, 3, 5.0, false);
        assert_eq!(timers.pop_due(now), None);
        let later = now + Duration::from_millis(10);
        let fired: Vec<_> = std::iter::from_fn(|| timers.pop_due(later)).collect();
        assert_eq!(fired, [2, 3, 1]);
    }

    #[test]
    fn cancelled_and_replaced_timers_do_not_fire() {
        let now = Instant::now();
        let mut timers = Timers::default();
        timers.set(now, 1, 0.0, false);
        timers.set(now, 2, 0.0, false);
        timers.clear(1);
        timers.set(now, 2, 1000.0, false);
        assert_eq!(timers.pop_due(now), None);
        assert_eq!(timers.next_due(), Some(now + Duration::from_secs(1)));
    }

    #[test]
    fn intervals_repeat_until_cleared() {
        let mut now = Instant::now();
        let mut timers = Timers::default();
        timers.set(now, 1, 0.0, true);
        for _ in 0..3 {
            now += Duration::from_millis(1);
            assert_eq!(timers.pop_due(now), Some(1));
            assert_eq!(timers.pop_due(now), None);
        }
        timers.clear(1);
        assert_eq!(timers.next_due(), None);
    }

    #[test]
    fn strange_delays_are_harmless() {
        let now = Instant::now();
        let mut timers = Timers::default();
        for (id, delay) in [(1, f64::NAN), (2, -5.0), (3, f64::NEG_INFINITY)] {
            timers.set(now, id, delay, false);
            assert_eq!(timers.pop_due(now), Some(id));
        }
        timers.set(now, 4, f64::INFINITY, false);
        assert_eq!(timers.pop_due(now), None);
    }
}
