//! The metal of the small window: the orb in its setting, a horn that sweeps over it with a tick
//! for every part of what is there, and a curved plate with places for three buttons and a number.
//! It has no ground, so that the desktop is seen beside it, and brings its own shadow.

use rune::{El, LineCap, Live, Shape};

use crate::forged::{Forged, forged};
use crate::heart::{Heart, ball};
use crate::outline::{Rect, over_all};
use crate::theme::Look;

/// How large all of it is.
pub const SIZE: (f32, f32) = (240.0, 168.0);
/// The glass of the orb: x, y, width and height, like all places here.
pub const ORB: Rect = [22.0, 41.0, 112.0, 112.0];
/// The small round glass for a number, which is dark in every look: write on it in `on_blood`.
pub const COUNT: Rect = [159.5, 127.5, 32.0, 32.0];
/// The beds of three buttons, from above to below.
pub const BUTTONS: [Rect; 3] = [
    [164.3, 14.6, 32.0, 32.0],
    [180.4, 51.5, 32.0, 32.0],
    [183.5, 91.6, 32.0, 32.0],
];
const METAL: Forged = forged!("familiar", 240.0, 168.0);
/// The middle of the orb, how far out the ticks are, and where they begin and end, in degrees
/// from the right.
const MIDDLE: [f32; 2] = [78.0, 97.0];
const TICKS: f32 = 79.25;
const FROM: f32 = 114.0;
const UNTIL: f32 = 6.0;

/// The window without its buttons and words. `share` lights the ticks: it begins at 0 and ends at
/// how much is there, from 0 to 1.
pub fn familiar(look: &Look, key: &str, heart: Heart<'_>, share: &Live<[f32; 2]>) -> El {
    let theme = &look.theme;
    let arc = |color| {
        over_all(rune::el()).shape_with(move |_, _| {
            Shape::new().stroke_with(arc(), false, 11.0, LineCap::Butt, color)
        })
    };
    let [x, y, orb, _] = ORB;
    let [left, top, wide, high] = COUNT;
    rune::el()
        .key(key.to_owned())
        .size(SIZE.0, SIZE.1)
        .shrink_by(0.0)
        .child(arc(theme.metal[0]))
        .child(arc(theme.on_blood).live_trim(share.smooth_with(look.motion.liquid)))
        .child(ball(look, heart, orb).absolute(x, y))
        .child(
            rune::el()
                .absolute(left, top)
                .size(wide, high)
                .radius(wide * 0.5)
                .radial_gradient(
                    [0.5, 0.4],
                    wide * 0.6,
                    [(0.0, theme.blood_deep), (1.0, theme.metal[0])],
                ),
        )
        .child(METAL.whole(look).absolute(0.0, 0.0))
}

/// The way that the ticks take, from the left to the right.
fn arc() -> Vec<[f32; 2]> {
    const PARTS: u8 = 48;
    (0..=PARTS)
        .map(|part| {
            let angle = FROM + (UNTIL - FROM) * f32::from(part) / f32::from(PARTS);
            let (sin, cos) = angle.to_radians().sin_cos();
            [MIDDLE[0] + TICKS * cos, MIDDLE[1] - TICKS * sin]
        })
        .collect()
}
