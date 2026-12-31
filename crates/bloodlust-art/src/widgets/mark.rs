//! What sets one thing apart from others: a rim of light on what is chosen, and rules.

use std::f32::consts::{FRAC_PI_2, PI};

use rune::{El, Transition};

use super::{lit, uncut};
use crate::forged::{Cut, Forged, forged};
use crate::outline::{Edge, Plate, glow, over_all};
use crate::theme::Look;
use crate::type_;

/// The rim of what is chosen.
const RIM: Cut = Cut {
    whole: forged!("kit-chosen", 100.0, 60.0),
    corner: [24.0, 24.0],
    filled: false,
};
/// A barbed arrowhead at the end of a line, and the garnet between scrolls in its middle.
const HEAD: Forged = forged!("line-end", 34.0, 14.0);
const MIDDLE: Forged = forged!("line-middle", 150.0, 40.0);

/// A card that can be chosen. Chosen, it has a rim of silver and is barely warmer than its
/// ground. The pointer brings a little light to it. The rim lies over whatever is in `el` already.
pub fn chosen(look: &Look, el: El, on: bool) -> El {
    let theme = &look.theme;
    let clear = theme.ink.alpha(0.0);
    let el = el.hover_group();
    if on {
        let warm = theme.blood_deep.alpha(0.14);
        // Painted by the element itself, so that it lies under whatever is in it.
        Plate::new(Edge::Cut(9.0), warm, clear)
            .under(look, el)
            .child(RIM.around(look, 0.8))
    } else {
        el.child(lit(
            look,
            Plate::new(Edge::Cut(9.0), theme.ink.alpha(0.035), clear),
        ))
    }
}

/// A row that others pass on the way to their places, while it is `on`. It hides what lies under
/// it, or their words would be read through one another. The stone behind a list is so even that
/// nobody sees this ground come and go.
pub fn passed(look: &Look, el: El, on: bool) -> El {
    // How light the stone is where it has no veins, between its deepest place and its lightest.
    let even = if look.theme.is_dark() { 0.23 } else { 0.83 };
    let [deep, light] = look.theme.marble;
    el.children(on.then(|| {
        over_all(rune::el())
            .key("ground")
            .inert()
            .paint_order(-1)
            .fill(deep.mix(light, even))
            .transition(Transition::none())
    }))
}

/// A low row in a long list that can be chosen. Chosen, it has an arrowhead at both ends and light
/// along its lower edge.
pub fn chosen_line(look: &Look, el: El, on: bool) -> El {
    let theme = &look.theme;
    let clear = theme.ink.alpha(0.0);
    let el = el.hover_group();
    if !on {
        return el.child(lit(
            look,
            Plate::new(Edge::Cut(3.0), theme.ink.alpha(0.05), clear),
        ));
    }
    let light = glow(theme.metal[3], 0.34, [0.5, 1.0], [0.6, 0.8]);
    let edge = rune::el()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(look.hairline());
    let head = |left: Option<f32>, right: Option<f32>, turn: f32| {
        rune::col()
            .pin(left, Some(0.0), right, Some(0.0))
            .justify_center()
            .inert()
            .child(HEAD.el(look, 20.0).rotate(turn))
    };
    // One child, as when it is not chosen: what is in the row keeps its place among them.
    el.child(
        over_all(rune::el())
            .inert()
            .child(light)
            .child(tapered(look, edge))
            .child(head(Some(-10.0), None, 0.0))
            .child(head(None, Some(-10.0), PI)),
    )
}

/// `line` in old gold that is brightest in its middle and gone at both ends.
fn tapered(look: &Look, line: El) -> El {
    let gold = look.theme.metal[3];
    line.inert().a11y_hidden().linear_gradient(
        FRAC_PI_2,
        [
            (0.0, gold.alpha(0.0)),
            (0.5, gold.alpha(0.7)),
            (1.0, gold.alpha(0.0)),
        ],
    )
}

/// The rule between two rows: as thin as the screen can, and gone at both ends.
pub fn between(look: &Look) -> El {
    let line = rune::el().w_full().h(look.hairline()).shrink_by(0.0);
    tapered(look, line).opacity(0.55)
}

/// The rule under the head of a page: old gold with a garnet in its middle.
pub(super) fn rule(look: &Look) -> El {
    /// How much smaller than it was drawn.
    const SIZE: f32 = 0.55;
    let line = |turn: f32| {
        let gold = look.theme.metal[2].alpha(0.8);
        let head = HEAD.el(look, HEAD.size[0] * 0.7).rotate(turn);
        let line = rune::el().grow(1.0).h(1.0).fill(gold);
        let row = rune::row().grow(1.0).items_center();
        if turn > 0.0 {
            row.child(head).child(line)
        } else {
            row.child(line).child(head)
        }
    };
    rune::row()
        .w_full()
        .h(MIDDLE.size[1] * SIZE)
        .shrink_by(0.0)
        .items_center()
        .inert()
        .a11y_hidden()
        .child(line(PI))
        .child(MIDDLE.el(look, MIDDLE.size[0] * SIZE))
        .child(line(0.0))
}

/// The name of a part between two rules with an arrowhead that points to it.
pub fn heading(look: &Look, words: &str) -> El {
    let theme = &look.theme;
    let rule = |left: bool| {
        let gold = theme.metal[2];
        let head = HEAD.el(look, 27.0);
        let [from, to] = if left { [0.0, 0.9] } else { [0.9, 0.0] };
        let line = rune::el()
            .grow(1.0)
            .h(1.0)
            .linear_gradient(FRAC_PI_2, [(0.0, gold.alpha(from)), (1.0, gold.alpha(to))]);
        let row = rune::row()
            .grow(1.0)
            .min_w(27.0)
            .items_center()
            .a11y_hidden();
        if left {
            row.child(line).child(head)
        } else {
            row.child(head.rotate(PI)).child(line)
        }
    };
    rune::row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(rule(true))
        .child(
            uncut(words, type_::SECTION, theme.ink_soft)
                .role("heading")
                .level(2),
        )
        .child(rule(false))
}
