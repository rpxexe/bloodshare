//! What is only looked at.

use std::sync::Arc;

use rune::{El, HelpLook, LoopSpec};

use super::frames::iron;
use super::{beside, focus, uncut};
use crate::backdrop::sample;
use crate::forged::{Forged, forged};
use crate::outline::{Edge, Plate, glow};
use crate::sign::{Sign, sign};
use crate::theme::{Look, Palette};
use crate::tide::Tide;
use crate::type_;

/// The caps of some keys: `Ctrl V` is two.
pub fn keycap(look: &Look, keys: &str) -> El {
    let theme = &look.theme;
    let cap = |key: &str| {
        Plate::new(Edge::Cut(3.0), theme.well, theme.line)
            .under(look, rune::row())
            .h(20.0)
            .min_w(20.0)
            .px(6.0)
            .center()
            .child(uncut(key, type_::META, theme.ink_soft))
    };
    beside(3.0)
        .children(keys.split(' ').filter(|key| !key.is_empty()).map(cap))
        .shrink_by(0.0)
}

/// Something is going on, and nobody can say how long.
pub fn spinner(look: &Look, size: f32, ink: rune::Color) -> El {
    let turning = sign(Sign::Retry, size, ink);
    if look.flows {
        turning.looping(LoopSpec::rotation(1.4).fps(Tide::RATE))
    } else if look.motion.is_alive() {
        // Like the hand of a clock, twelve steps for a turn.
        turning.looping(LoopSpec::rotation(3.0).fps(4.0))
    } else {
        turning
    }
}

/// A drop of glass, without its colour.
const DROP: Forged = forged!("kit-drop", 34.0, 34.0);

/// A theme as a small window of its own stone, iron and blood. The chosen one stands in light.
pub fn swatch(look: &Look, key: &str, palette: Palette, on: bool) -> El {
    const SIZE: [f32; 2] = [96.0, 116.0];
    let own = Look {
        theme: Arc::new(palette.theme()),
        ..look.clone()
    };
    let theme = &own.theme;
    let blood = theme.blood_bright;
    let drop = rune::el()
        .size(42.0, 42.0)
        .child(sign(Sign::Drop, 42.0, blood).absolute(0.0, 0.0))
        .child(DROP.el(&own, 42.0).absolute(0.0, 0.0));
    // All of it ends under the iron, or it would show as a hairline outside.
    let inside = || rune::el().pin(Some(5.0), Some(5.0), Some(5.0), Some(5.0));
    let mut card = rune::col()
        .size(SIZE[0], SIZE[1])
        .center()
        .gap(6.0)
        .child(inside().child(sample(&own, SIZE[0])));
    if on {
        // Blood along the inner edge of the iron.
        let edge = inside().border(2.0, theme.blood);
        card = card
            .shadow(0.0, 22.0, look.theme.blood_bright.alpha(0.7))
            .child(inside().child(glow(blood, 0.5, [0.5, 1.0], [0.9, 0.7])))
            .child(edge);
    } else {
        let light = inside().child(glow(blood, 0.3, [0.5, 1.0], [0.9, 0.7]));
        card = card.child(light.group_opacity(0.0, 1.0));
    }
    let card = card
        .child(iron(&own, 0.42))
        .child(drop)
        .child(uncut("Aa", type_::HEADING, theme.title).a11y_hidden());
    let ink = if on {
        look.theme.title
    } else {
        look.theme.ink_soft
    };
    focus(
        look,
        rune::col().key(key.to_owned()).items_center().gap(8.0),
    )
    .role("radio")
    .label(palette.name().to_owned())
    .checked(on)
    .hover_group()
    .child(card)
    .child(uncut(palette.name(), type_::META, ink))
}

/// How the tooltips of a window look: give it to `Cx::help_look`.
pub fn help_look(look: &Look) -> HelpLook {
    let theme = &look.theme;
    HelpLook {
        fill: theme.ledge,
        ink: theme.ink,
        ring: Some((1.0, theme.silver())),
        radius: 2.0,
        padding: [11.0, 6.0],
        font: type_::SECOND,
        ..HelpLook::system(theme.is_dark())
    }
}

/// `el` as a place that scrolls, with its ends fading out.
pub fn scrolling(el: El) -> El {
    el.min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .scroll_edge_fade(16.0)
}
