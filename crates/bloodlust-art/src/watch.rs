//! The watch that counts down before the machine is sent to sleep: an open case, a dial of red
//! glass, and one hand that runs with the seconds.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rune::{Color, El, LiveRev, Path, Shape};

use crate::forged::{Forged, forged};
use crate::outline::over_all;
use crate::theme::Look;

/// Where the hand is, shared by who counts and the watch. Moving it draws the hand and runs no
/// view.
#[derive(Clone, Default)]
pub struct Hand {
    turn: Arc<AtomicU32>,
    changed: LiveRev,
}

impl std::fmt::Debug for Hand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Hand").field(&self.turn()).finish()
    }
}

impl Hand {
    /// Turns it to a share of the way around, clockwise from the top.
    pub fn set(&self, turn: f32) {
        if self.turn.swap(turn.to_bits(), Ordering::Relaxed) != turn.to_bits() {
            self.changed.bump();
        }
    }

    fn turn(&self) -> f32 {
        f32::from_bits(self.turn.load(Ordering::Relaxed))
    }
}

const WATCH: Forged = forged!("watch", 108.0, 170.0);
/// The middle of its dial.
const MIDDLE: [f32; 2] = [54.0, 86.0];

/// The watch, `height` points high. What it counts is said by the words beside it.
pub fn watch(look: &Look, key: &str, hand: &Hand, height: f32) -> El {
    let theme = &look.theme;
    let scale = height / WATCH.size[1];
    let [ink, shade] = [theme.on_blood, Color::BLACK.alpha(0.5)];
    let shown = hand.clone();
    let hand =
        over_all(rune::el())
            .inert()
            .shape_with_live(&hand.changed, move |_, _, shape: Shape| {
                let turn = shown.turn();
                shape
                    .fill_path(&pointer(turn, scale, [0.9, 1.4]), shade)
                    .fill_path(&pointer(turn, scale, [0.0, 0.0]), ink)
            });
    WATCH
        .el(look, height * WATCH.size[0] / WATCH.size[1])
        .key(key.to_owned())
        .child(hand)
}

/// The hand: long and thin, with a short broad tail, and a round boss that it turns about.
fn pointer(turn: f32, scale: f32, off: [f32; 2]) -> Path {
    /// How far along the hand, and how far to its side.
    const HALF: [[f32; 2]; 6] = [
        [36.5, 0.2],
        [2.6, 0.75],
        [1.5, 1.5],
        [-1.5, 1.5],
        [-2.6, 0.7],
        [-10.5, 1.15],
    ];
    let (sin, cos) = (turn * TAU).sin_cos();
    let place = |[along, aside]: [f32; 2]| {
        [
            (MIDDLE[0] + off[0] + along * sin + aside * cos) * scale,
            (MIDDLE[1] + off[1] - along * cos + aside * sin) * scale,
        ]
    };
    let back = HALF.iter().rev().map(|[along, aside]| [*along, -*aside]);
    Path::new().polygon(
        HALF.iter()
            .copied()
            .chain(back)
            .map(place)
            .collect::<Vec<_>>(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_that_does_not_move_draws_nothing() {
        let hand = Hand::default();
        let before = hand.changed.get();
        hand.set(0.0);
        assert_eq!(hand.changed.get(), before);
        hand.set(0.25);
        assert_ne!(hand.changed.get(), before);
        assert!((hand.turn() - 0.25).abs() < f32::EPSILON);
    }
}
