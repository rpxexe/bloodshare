//! The rose window: a whole file as a window of stained glass. Every pane is a slice of it, and
//! fills with red as the lanes drink.

use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};

use rune::{El, LiveRev, Shape};

use crate::forged::{Forged, forged};
use crate::outline::{over_all, ring};
use crate::theme::Look;

/// What happens to a slice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SliceState {
    #[default]
    Idle,
    Connecting,
    Flowing,
    Done,
}

/// A part of a file: from `from` to `at` is there, from `at` to `until` is not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slice {
    pub from: u64,
    pub at: u64,
    pub until: u64,
    pub state: SliceState,
}

/// The slices of a file, shared by whoever hears of them and the window that shows them. Setting
/// them draws the panes again and runs no view.
#[derive(Clone, Default)]
pub struct Slices {
    now: Arc<Mutex<Vec<Slice>>>,
    changed: LiveRev,
}

impl std::fmt::Debug for Slices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Slices").finish_non_exhaustive()
    }
}

impl Slices {
    /// Sorted, without gaps, from 0 to the end of the file.
    pub fn set(&self, slices: &[Slice]) {
        let mut now = self
            .now
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *now != slices {
            now.clear();
            now.extend_from_slice(slices);
            drop(now);
            self.changed.bump();
        }
    }

    fn read<T>(&self, read: impl FnOnce(&[Slice]) -> T) -> T {
        read(
            &self
                .now
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }
}

const TRACERY: Forged = forged!("rose-tracery", 340.0, 340.0);
const STONES: Forged = forged!("rose-stones", 300.0, 300.0);

/// The panes lie between the eye and the rim. Both are shares of half the window's width, whose
/// thorns reach to 1.
const EYE: f32 = 48.0 / 170.0;
const RIM: f32 = 133.0 / 170.0;

/// What a wedge of the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Light {
    Dark,
    Lit,
    /// The part of a pane that blood runs into at this moment.
    Warm,
    /// The front of that blood.
    Front,
}

/// How many long panes the tracery has.
const PANES: f32 = 24.0;

/// The wedges of a window: from where to where on the circle, in shares of it, and what they
/// show. They come in order, and each begins where the last ended.
fn wedges(slices: &[Slice]) -> Vec<(f32, f32, Light)> {
    /// A front is never thinner than this, or nobody would see it.
    const FRONT: f32 = 0.0035;
    let end = slices.last().map_or(0, |slice| slice.until);
    if end == 0 {
        return vec![(0.0, 1.0, Light::Dark)];
    }
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "a place on a circle"
    )]
    let share = |place: u64| (place as f64 / end as f64) as f32;
    let mut out: Vec<(f32, f32, Light)> = Vec::with_capacity(slices.len() * 4);
    for slice in slices {
        let [from, at, until] = [slice.from, slice.at, slice.until].map(share);
        let flows = matches!(slice.state, SliceState::Flowing | SliceState::Connecting);
        let front = if flows {
            at.min(until - FRONT).max(from)
        } else {
            at
        };
        let ends = if flows {
            (front + FRONT).min(until)
        } else {
            front
        };
        let warm = if flows {
            ((front * PANES).floor() / PANES).clamp(from, front)
        } else {
            front
        };
        for (from, until, light) in [
            (from, warm, Light::Lit),
            (warm, front, Light::Warm),
            (front, ends, Light::Front),
            (ends, until, Light::Dark),
        ] {
            if until <= from {
                continue;
            }
            match out.last_mut() {
                // What looks the same is one wedge, so no seam shows between two slices.
                Some(last) if last.2 == light => last.1 = until,
                _ => out.push((from, until, light)),
            }
        }
    }
    out
}

/// The window, `size` points high and wide with its thorns: panes of cut stone in a tracery of
/// iron, filled around the circle from the top. A file without a size has no slices, and its
/// window stays dark. The eye in the middle is free for a number.
pub fn rose(look: &Look, key: &str, label: &str, slices: &Slices, size: f32) -> El {
    let theme = &look.theme;
    let colors = [
        theme.blood_deep.mix(theme.well, 0.86),
        theme.blood.mix(theme.blood_bright, 0.6),
        theme.blood_bright.mix(theme.blood_ink, 0.6),
        theme.omen.mix(theme.title, 0.35),
    ];
    let shown = slices.clone();
    let light = over_all(rune::el()).shape_with_live(
        &slices.changed,
        move |[wide, _], _, mut shape: Shape| {
            let middle = wide * 0.5;
            let panes = [middle * EYE, middle * RIM];
            for (from, until, light) in shown.read(wedges) {
                let [dark, lit, warm, front] = colors;
                let color = match light {
                    Light::Dark => dark,
                    Light::Lit => lit,
                    Light::Warm => warm,
                    Light::Front => front,
                };
                let wedge = ring(middle, panes, from * TAU, until * TAU);
                shape = std::mem::take(&mut shape).fill_path(&wedge, color);
            }
            shape
        },
    );
    let panes = size * STONES.size[0] / TRACERY.size[0];
    let edge = (size - panes) * 0.5;
    rune::el()
        .key(key.to_owned())
        .size(size, size)
        .shrink_by(0.0)
        .role("img")
        .label(label.to_owned())
        .child(light)
        .child(STONES.el(look, panes).absolute(edge, edge))
        .child(TRACERY.el(look, size).absolute(0.0, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slices of all sizes, as a file is parted: every one begins where the last ended.
    fn parted(count: u64, seed: u64) -> Vec<Slice> {
        let mut number = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |most: u64| {
            number ^= number << 13;
            number ^= number >> 7;
            number ^= number << 17;
            number % most
        };
        let mut from = 0;
        (0..count)
            .map(|_| {
                let until = from + 1 + next(1 << 34);
                let at = from + next(until - from + 1);
                let state = match next(4) {
                    0 => SliceState::Idle,
                    1 => SliceState::Connecting,
                    2 => SliceState::Flowing,
                    _ => SliceState::Done,
                };
                let own = Slice {
                    from,
                    at,
                    until,
                    state,
                };
                from = until;
                own
            })
            .collect()
    }

    #[test]
    fn wedges_fill_the_circle_in_order_for_any_number_of_slices() {
        for count in 0..70 {
            for seed in 1..20 {
                let all = wedges(&parted(count, seed));
                let mut place = 0.0;
                for (from, until, _) in &all {
                    assert_eq!(*from, place, "{count} slices, seed {seed}");
                    assert!(until > from);
                    place = *until;
                }
                assert_eq!(place, 1.0, "{count} slices, seed {seed}");
                assert!(
                    all.windows(2).all(|two| two[0].2 != two[1].2),
                    "two alike side by side"
                );
            }
        }
    }

    #[test]
    fn as_much_is_lit_as_is_there() {
        let half = Slice {
            from: 0,
            at: 500,
            until: 1000,
            state: SliceState::Idle,
        };
        assert_eq!(
            wedges(&[half]),
            [(0.0, 0.5, Light::Lit), (0.5, 1.0, Light::Dark)]
        );
        let whole = Slice {
            at: 1000,
            state: SliceState::Done,
            ..half
        };
        assert_eq!(wedges(&[whole]), [(0.0, 1.0, Light::Lit)]);
        assert_eq!(wedges(&[]), [(0.0, 1.0, Light::Dark)]);
    }

    #[test]
    fn a_running_slice_shows_its_front_even_when_it_is_nearly_done() {
        for at in [0, 1, 500, 999, 1000] {
            let own = Slice {
                from: 0,
                at,
                until: 1000,
                state: SliceState::Flowing,
            };
            assert!(
                wedges(&[own]).iter().any(|wedge| wedge.2 == Light::Front),
                "at {at}"
            );
        }
    }
}
