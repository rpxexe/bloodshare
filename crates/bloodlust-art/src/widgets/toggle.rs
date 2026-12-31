//! On or off.

use rune::{Color, El};

use super::{CONTROL, beside, focus, line};
use crate::forged::{Forged, forged};
use crate::outline::{Edge, Plate, glow, shown};
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;

/// The rim of a switch, and the stud that slides in it: off, a blind stone, and on, a garnet.
const SLOT: Forged = forged!("kit-slot", 56.0, 28.0);
const LIT: Forged = forged!("kit-slot-lit", 56.0, 28.0);
const OFF: Forged = forged!("kit-knob", 30.0, 30.0);
const ON: Forged = forged!("kit-knob-on", 30.0, 30.0);
const BOX: Forged = forged!("kit-check", 24.0, 24.0);
const FULL: Forged = forged!("kit-check-on", 24.0, 24.0);

/// A switch that a screen reader calls `label`. Blood runs into the slot when it is on.
pub fn switch(look: &Look, key: &str, label: &str, on: bool) -> El {
    /// How large the slot and the stud are.
    const WIDE: f32 = 50.0;
    const STUD: f32 = 27.0;
    let theme = &look.theme;
    let high = WIDE * SLOT.size[1] / SLOT.size[0];
    let left = if on { WIDE - STUD + 1.0 } else { -1.0 };
    let dark = theme.metal[0].mix(Color::BLACK, 0.6);
    let bed = Plate::new(Edge::Pointed(9.0), dark, dark.alpha(0.0)).under(
        look,
        rune::el().pin(Some(2.0), Some(4.0), Some(2.0), Some(4.0)),
    );
    let lit = LIT.el(look, WIDE).absolute(0.0, 0.0);
    let stone = |own: Forged, there| shown(own.el(look, STUD).absolute(0.0, 0.0), there);
    let stud = rune::el()
        .absolute(left, (high - STUD) * 0.5)
        .size(STUD, STUD)
        .frame_motion(look.motion.shift)
        .child(stone(OFF, !on))
        .child(stone(ON, on));
    let face = rune::el()
        .size(WIDE, high)
        .motion(look.motion.shift)
        .child(bed)
        .child(shown(lit, on))
        .child(SLOT.el(look, WIDE).absolute(0.0, 0.0))
        .child(stud);
    let light = glow(theme.blood_bright, 0.34, [0.5, 0.5], [0.52, 0.62]);
    let whole = rune::row()
        .key(key.to_owned())
        .size(WIDE + 4.0, CONTROL)
        .center()
        .shrink_by(0.0);
    focus(look, whole)
        .role("switch")
        .label(label.to_owned())
        .checked(on)
        .hover_group()
        .child(light.group_opacity(0.0, 1.0))
        .child(face)
}

/// The box of something that can be chosen, as [`checkbox`] has it. It only shows.
fn check(look: &Look, on: Option<bool>) -> El {
    let (own, mark) = match on {
        Some(false) => (BOX, None),
        Some(true) => (FULL, Some(Sign::Check)),
        None => (FULL, Some(Sign::Minus)),
    };
    rune::row()
        .size(20.0, 20.0)
        .center()
        .shrink_by(0.0)
        .a11y_hidden()
        .child(own.el(look, 22.0).absolute(-1.0, -1.0))
        .children(mark.map(|mark| sign(mark, 13.0, look.theme.on_blood)))
}

/// A box with words beside it. Both answer. It is on, off, or, with `None`, some of what is below
/// it.
pub fn checkbox(look: &Look, key: &str, label: &str, on: impl Into<Option<bool>>) -> El {
    const OUT: Option<f32> = Some(-8.0);
    let on = on.into();
    let light = rune::el()
        .pin(OUT, OUT, OUT, OUT)
        .inert()
        .child(glow(look.theme.blood_bright, 0.8, [0.5, 0.5], [0.5, 0.5]))
        .group_opacity(0.0, 1.0);
    let mark = rune::row()
        .shrink_by(0.0)
        .child(light)
        .child(check(look, on));
    let row = beside(10.0).key(key.to_owned()).min_h(CONTROL).min_w(0.0);
    let row = focus(look, row).role("checkbox").label(label.to_owned());
    let row = match on {
        Some(on) => row.checked(on),
        None => row.checked_mixed(),
    };
    row.hover_group()
        .child(mark)
        .child(line(label, type_::BODY, look.theme.ink))
}
