//! A lancet window: one download as panes of broken red glass in iron, which light up from below
//! as it comes in.

use rune::{Color, El, Live, Path, Shape};

use crate::blade::BladeState;
use crate::forged::{Forged, forged};
use crate::outline::{over_all, shown};
use crate::panes::PANES;
use crate::theme::Look;

/// What a window shows. Its share is live: a new one raises the light and runs no view.
#[derive(Clone, Copy, Debug)]
pub struct Lancet<'a> {
    pub state: BladeState,
    /// How much is there, from 0 to 1.
    pub share: &'a Live<f32>,
    /// Whether it is known how much there will be. If not, all panes glow a little.
    pub measured: bool,
    /// Another number has another light in its panes. All windows are the same picture.
    pub seed: u64,
}

const WINDOW: Forged = forged!("lancet", 84.0, 176.0);
/// Where its opening is.
const OPEN: [f32; 4] = [11.0, 19.0, 62.0, 146.0];

/// How wide a window `height` points high is.
fn lancet_width(height: f32) -> f32 {
    height * WINDOW.size[0] / WINDOW.size[1]
}

/// The window, `height` points high.
pub fn lancet(look: &Look, key: &str, label: &str, own: Lancet<'_>, height: f32) -> El {
    /// The light is this much brighter along its upper edge, in points of the picture.
    const FRONT: f32 = 3.0;
    let theme = &look.theme;
    let scale = height / WINDOW.size[1];
    let dead = theme.well.mix(theme.blood_deep, 0.16);
    let runs = matches!(own.state, BladeState::Running | BladeState::Finishing);
    // How much of its light a window has that does not run.
    let [low, high] = match own.state {
        BladeState::Running | BladeState::Finishing | BladeState::Finished => {
            [theme.blood.mix(theme.blood_deep, 0.35), theme.blood_bright]
        }
        BladeState::Failed => [dead, theme.blood_deep.mix(theme.metal[2], 0.25)],
        _ => [theme.blood_deep, theme.blood],
    };
    let seed = own.seed;
    let place = OPEN.map(|side| side * scale);
    let glass = rune::el()
        .absolute(place[0], place[1])
        .size(place[2], place[3])
        .child(panes(scale, move |index| {
            dead.mix(low, 0.22 * light(seed, index))
        }));
    // It begins at the foot, and what is in it stays where it is.
    let level = |less: f32, inside: El| {
        rune::el()
            .pin(Some(0.0), Some(less * scale), Some(0.0), Some(0.0))
            .origin(0.5, 1.0)
            .live_h_frac(own.share.smooth_with(look.motion.liquid))
            .clip_soft(0.0)
            .child(
                rune::el()
                    .pin(Some(0.0), Some(-less * scale), Some(0.0), Some(0.0))
                    .child(inside),
            )
    };
    let lit = panes(scale, move |index| low.mix(high, light(seed, index)));
    let glass = if own.measured {
        let front = theme.blood_bright.mix(theme.title, 0.45);
        glass
            .child(shown(level(0.0, panes(scale, move |_| front)), runs))
            .child(level(if runs { FRONT } else { 0.0 }, lit))
    } else {
        glass.child(lit.opacity(0.4))
    };
    rune::el()
        .key(key.to_owned())
        .size(lancet_width(height), height)
        .shrink_by(0.0)
        .role("progressbar")
        .label(label.to_owned())
        .range_value(f64::from(own.share.get()), 0.0, 1.0)
        .live_range_value(own.share)
        .inert()
        .child(glass)
        .child(WINDOW.el(look, lancet_width(height)).absolute(0.0, 0.0))
}

/// All panes in the colours that `color` has for them, seen from the corner of the opening.
fn panes(scale: f32, color: impl Fn(usize) -> Color + 'static) -> El {
    over_all(rune::el()).shape_with(move |_, _| {
        let mut shape = Shape::new();
        for (index, pane) in PANES.iter().enumerate() {
            let points = pane
                .iter()
                .map(|[x, y]| [(x - OPEN[0]) * scale, (y - OPEN[1]) * scale])
                .collect::<Vec<_>>();
            shape = shape.fill_path(&Path::new().polygon(points), color(index));
        }
        shape
    })
}

/// How much light a pane lets through, from 0 to 1: few are very bright.
fn light(seed: u64, pane: usize) -> f32 {
    let mut number = seed.wrapping_add(pane as u64 + 1);
    number = number.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    number = (number ^ (number >> 31)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    #[expect(clippy::cast_precision_loss, reason = "a part of 1024")]
    let share = ((number >> 40) % 1024) as f32 / 1023.0;
    share.powf(1.4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panes_lie_in_the_opening_and_leave_little_of_it_dark() {
        let [left, top, wide, high] = OPEN;
        let mut covered = 0.0;
        for pane in PANES {
            for [x, y] in *pane {
                assert!((left - 0.6..=left + wide + 0.6).contains(x), "{x}");
                assert!((top - 0.6..=top + high + 0.6).contains(y), "{y}");
            }
            let next = pane.iter().cycle().skip(1);
            let twice: f32 = pane
                .iter()
                .zip(next)
                .map(|(one, other)| one[0] * other[1] - other[0] * one[1])
                .sum();
            covered += twice.abs() / 2.0;
        }
        assert!(covered > 0.75 * wide * high, "{covered}");
    }

    #[test]
    fn no_two_windows_have_the_same_light() {
        let of = |seed| -> Vec<f32> { (0..PANES.len()).map(|pane| light(seed, pane)).collect() };
        for seed in 0..50 {
            assert_ne!(of(seed), of(seed + 1));
            assert!(of(seed).iter().all(|own| (0.0..=1.0).contains(own)));
        }
    }
}
