//! How blood moves on. Nothing here asks for a frame: whoever holds the numbers lets the time
//! pass, often while somebody looks on, and with each new number else.

use rune::Live;
use rune::live::LiveValue;

/// How far fine veins drift in a second, and how far they go before they come back, in points.
const DRIFT: f32 = 6.0;
pub(crate) const WAY: f32 = 1600.0;

/// The time that all blood of a window has moved for.
#[derive(Clone, Debug)]
pub struct Tide {
    pub(crate) time: Live<f32>,
    pub(crate) drift: Live<[f32; 2]>,
}

impl Default for Tide {
    fn default() -> Self {
        Self {
            time: Live::new(0.0),
            drift: Live::new([-WAY, 0.0]),
        }
    }
}

impl Tide {
    /// How many pictures a second are enough for all that moves by itself.
    pub const RATE: f32 = 24.0;

    /// Lets the blood move on by so much time.
    pub fn pass(&self, seconds: f32) {
        let time = self.time.get() + seconds;
        self.time.set(time);
        let gone = (time * DRIFT).rem_euclid(WAY * 2.0);
        self.drift.set([-(gone - WAY).abs(), 0.0]);
    }
}

/// Brings a level to `to`, which is `step` pixels of the display away. Nobody sees less than two
/// of them move, so it goes there at once: that is the usual step of a large file, and a spring
/// for each number would ask for every frame of the display. A level that is on its way there goes on.
pub fn pour<T: LiveValue + PartialEq>(level: &Live<T>, to: T, step: f32) {
    if level.get() == to {
        return;
    }
    if step.abs() < 2.0 {
        level.snap(to);
    } else {
        level.set(to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn veins_drift_there_and_back_and_never_jump() {
        let tide = Tide::default();
        let mut last = tide.drift.get()[0];
        for _ in 0..4000 {
            tide.pass(0.25);
            let now = tide.drift.get()[0];
            assert!((-WAY..=0.0).contains(&now), "{now}");
            assert!((now - last).abs() <= DRIFT * 0.25 + 0.01, "{last} to {now}");
            last = now;
        }
    }

    #[test]
    fn a_step_that_nobody_sees_asks_for_no_frames() {
        let level = Live::new(0.5);
        for (to, step) in [(0.501, 1.9), (0.4, -30.0)] {
            pour(&level, to, step);
            assert!((level.get() - to).abs() < f32::EPSILON);
        }
    }
}
