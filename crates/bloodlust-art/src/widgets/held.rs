//! What the controls are made of: a holder of metal with two clasps, what lies in it, and the
//! light that the pointer brings.

use rune::{Color, El, Live};

use crate::forged::{Cut, Forged, forged};
use crate::outline::{glow, over_all};
use crate::theme::Look;

const HOLDER: Cut = cut(forged!("kit-holder", 140.0, 44.0), false);
const ENAMEL: Cut = cut(forged!("kit-enamel", 140.0, 44.0), true);
const LACQUER: Cut = cut(forged!("kit-lacquer", 140.0, 44.0), true);
const SLATE: Cut = cut(forged!("kit-slate", 140.0, 44.0), true);
/// What is typed into, and what opens a menu.
pub(super) const WELL: Cut = Cut {
    whole: forged!("kit-well", 80.0, 34.0),
    corner: [13.0, 13.0],
    filled: true,
};
/// A plate of stone in a thin rim.
pub(super) const STONE: Cut = Cut {
    whole: forged!("kit-button", 80.0, 34.0),
    corner: [13.0, 13.0],
    filled: true,
};

const fn cut(whole: Forged, filled: bool) -> Cut {
    Cut {
        whole,
        corner: [34.0, 22.0],
        filled,
    }
}

/// What lies in the holder of a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bed {
    /// Red enamel: the one main button.
    Enamel,
    /// Dark, with blood that glows up from its lower edge.
    Ember,
    /// Grey stone.
    Slate,
}

/// Light from the lower edge: `strength` of `color`, `high` times as high as the element.
fn from_below(color: Color, strength: f32, high: f32) -> El {
    glow(color, strength, [0.5, 1.05], [0.62, high])
}

thread_local! {
    /// How far the pointer is from the middle of the button that it is on. There is one pointer,
    /// so there is one place for its light.
    static POINTER: Live<[f32; 2]> = Live::new([0.0, 0.0]);
}

/// The light in the glass of the main button. It stands where the pointer is, and a thin streak
/// of it leaves the button at both sides. Where little shall move it stays in the middle.
fn followed(look: &Look, el: El, within: impl Fn(El) -> El) -> El {
    /// How wide the light is, and how far the streak goes beyond the button.
    const LIGHT: f32 = 150.0;
    const BEYOND: f32 = 44.0;
    let theme = &look.theme;
    let seen = |own: El| own.group_opacity(0.0, 1.0);
    let hot = theme.blood_bright.mix(theme.blood_ink, 0.28);
    let spot = rune::el()
        .size(LIGHT, 60.0)
        .shrink_by(0.0)
        .child(glow(theme.blood_bright, 0.95, [0.5, 0.5], [0.5, 0.5]))
        .child(glow(hot, 0.85, [0.5, 0.5], [0.24, 0.30]));
    let streak = rune::el()
        .pin(Some(-BEYOND), Some(0.0), Some(-BEYOND), Some(0.0))
        .inert()
        .child(glow(theme.blood_bright, 0.75, [0.5, 0.5], [0.5, 0.035]))
        .child(glow(theme.blood_bright, 0.20, [0.5, 0.5], [0.46, 0.30]));
    let follows = look.motion.is_alive();
    let spot = if follows {
        POINTER.with(|own| spot.live_offset(own))
    } else {
        spot
    };
    let room = over_all(rune::row()).center().clip_soft(0.0);
    let el = el.child(seen(streak)).child(seen(within(room.child(spot))));
    if !follows {
        return el;
    }
    el.on_pointer_move_any(|at, _| {
        POINTER.with(|own| own.set([at.x - at.w * 0.5, 0.0]));
    })
}

/// `el`, a button `high` points high, in its holder. It has to be a hover group: the light in it
/// climbs under the pointer.
pub(super) fn held(look: &Look, el: El, high: f32, bed: Bed, glows: bool) -> El {
    let scale = high / HOLDER.whole.size[1];
    let within = |own: El| {
        let [side, top] = [Some(9.0 * scale), Some(4.6 * scale)];
        rune::el().pin(side, top, side, top).inert().child(own)
    };
    let theme = &look.theme;
    let (own, rest, climbs) = match bed {
        Bed::Enamel => (ENAMEL, from_below(theme.blood_bright, 0.22, 0.9), None),
        Bed::Ember => (
            LACQUER,
            from_below(theme.blood_bright, 0.55, 0.62),
            Some(from_below(theme.blood_bright, 0.80, 1.2)),
        ),
        Bed::Slate => (
            SLATE,
            from_below(theme.blood_bright, if glows { 0.55 } else { 0.0 }, 0.62),
            Some(from_below(theme.metal[4], 0.20, 1.1)),
        ),
    };
    let el = el.child(own.around(look, scale)).child(within(rest));
    let el = match climbs {
        Some(climbs) => el.child(within(climbs.group_opacity(0.0, 1.0))),
        None => followed(look, el, within),
    };
    el.child(HOLDER.around(look, scale))
}

/// Red glass over all of what it is in, `high` points high: what fills a slot.
pub(super) fn glass(look: &Look, high: f32) -> El {
    // Without its holder the glass is a little smaller than its picture.
    let scale = high / 35.0;
    let [aside, above] = [Some(-8.0 * scale), Some(-4.4 * scale)];
    let own = rune::el().pin(aside, above, aside, above);
    over_all(rune::el())
        .inert()
        .clip_soft(0.0)
        .child(own.child(ENAMEL.around(look, scale)))
}

/// A plate of red enamel over all of a row `high` points high, for the line under the pointer.
pub(super) fn red(look: &Look, high: f32) -> El {
    glass(look, high).child(from_below(look.theme.blood_bright, 0.3, 1.1))
}

/// `el` on a plate that fits it, with a little light under the pointer. It has to be a hover
/// group for that.
pub(super) fn plated(look: &Look, el: El, own: Cut) -> El {
    let light = from_below(look.theme.metal[4], 0.10, 1.4);
    el.child(own.around(look, 1.0))
        .child(light.group_opacity(0.0, 1.0))
}

/// A streak of light behind what is chosen. It comes from the left edge and is gone at the right.
pub(super) fn streak(look: &Look) -> El {
    let theme = &look.theme;
    // Dark words stand on it where the ground is light, and have to be read there.
    let share = if theme.is_dark() { 1.0 } else { 0.85 };
    let ray = |high: f32, wide: f32, color: Color, strength: f32| {
        glow(color, strength * share, [0.0, 0.5], [wide, high])
    };
    over_all(rune::el())
        .inert()
        .a11y_hidden()
        .child(ray(0.62, 1.0, theme.blood, 0.80))
        .child(ray(0.13, 0.85, theme.blood_bright, 0.75))
}
