//! One of several.

use std::rc::Rc;

use rune::{El, Tx};

use super::held::{STONE, WELL, plated, streak};
use super::{CONTROL, beside, focus, line};
use crate::forged::{Cut, Forged, forged};
use crate::outline::{glow, over_all};
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;

/// One of a few things beside each other: a sign, words, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Segment<'a> {
    pub sign: Option<Sign>,
    pub words: &'a str,
    /// Only the sign is seen, and the words are its tooltip.
    pub bare: bool,
}

impl<'a> Segment<'a> {
    pub const fn words(words: &'a str) -> Self {
        Self {
            sign: None,
            words,
            bare: false,
        }
    }

    pub const fn sign(sign: Sign, words: &'a str) -> Self {
        Self {
            sign: Some(sign),
            words,
            bare: true,
        }
    }
}

/// Two to five things in one slot, one of which holds. A stone moves to the one that does.
pub fn segments<S: 'static>(
    look: &Look,
    key: &str,
    label: &str,
    items: &[Segment<'_>],
    selected: usize,
    choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
) -> El {
    let theme = &look.theme;
    let choose = Rc::new(choose);
    let group = key.to_owned();
    let items = items.iter().enumerate().map(|(index, item)| {
        let on = index == selected;
        let ink = if on { theme.on_blood } else { theme.metal[3] };
        let stone = on.then(|| {
            over_all(rune::el())
                .inert()
                .child(STONE.around(look, 0.86))
                .matched(format!("{group}/stone"))
                .matched_motion(look.motion.shift)
        });
        let choose = Rc::clone(&choose);
        let part = beside(7.0)
            .key(format!("{key}/{index}"))
            .h(CONTROL - 2.0)
            .px(if item.bare { 8.0 } else { 13.0 })
            .min_w(0.0)
            .justify_center();
        let part = focus(look, part)
            .role("radio")
            .label(item.words.to_owned())
            .checked(on)
            .focus_selected(on)
            .hover_group()
            .on_press(move |state: &mut S, tx: &mut Tx| choose(state, index, tx))
            .children(stone);
        let part = if on {
            part
        } else {
            let light = glow(theme.metal[4], 0.16, [0.5, 1.0], [0.6, 1.1]);
            part.child(light.group_opacity(0.0, 1.0))
        };
        let part = part.children(item.sign.map(|own| sign(own, 18.0, ink)));
        if item.bare {
            part.help(item.words)
        } else {
            part.child(line(item.words, type_::LABEL, ink))
        }
    });
    plated(look, rune::row(), WELL)
        .key(key.to_owned())
        .h(CONTROL)
        .padding(1.0)
        .min_w(0.0)
        .role("radiogroup")
        .label(label.to_owned())
        .focus_group()
        .children(items)
}

/// Words beside each other over a rule, one of which holds. For the parts of a page.
pub fn tabs<S: 'static>(
    look: &Look,
    key: &str,
    label: &str,
    items: &[Segment<'_>],
    selected: usize,
    choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
) -> El {
    let theme = &look.theme;
    let choose = Rc::new(choose);
    let items = items.iter().enumerate().map(|(index, item)| {
        let on = index == selected;
        let ink = if on { theme.title } else { theme.ink_soft };
        let mark = on.then(|| {
            rune::el()
                .pin(Some(0.0), None, Some(0.0), Some(0.0))
                .h(2.0)
                .fill(theme.blood_bright)
                .matched(format!("{key}/mark"))
                .matched_motion(look.motion.shift)
        });
        let choose = Rc::clone(&choose);
        focus(
            look,
            beside(7.0)
                .key(format!("{key}/{index}"))
                .h(CONTROL + 2.0)
                .min_w(32.0)
                .justify_center()
                .px(4.0),
        )
        .role("tab")
        .label(item.words.to_owned())
        .checked(on)
        .focus_selected(on)
        .hover_group()
        .on_press(move |state: &mut S, tx: &mut Tx| choose(state, index, tx))
        .children(
            item.sign
                .map(|own| sign(own, 18.0, ink).group_color(theme.title)),
        )
        // A number in the words can come and go, and has its room at once.
        .child(
            line(item.words, type_::LABEL, ink)
                .group_color(theme.title)
                .instant_changes(),
        )
        .children(mark)
    });
    rune::row()
        .key(key.to_owned())
        .gap(20.0)
        .min_w(0.0)
        .shrink()
        .scroll_x()
        .scroll_edge_fade(16.0)
        .role("tablist")
        .label(label.to_owned())
        .focus_group()
        .children(items)
}

/// A plate of iron.
const TAB: Cut = Cut {
    whole: forged!("panel-tab", 120.0, 44.0),
    corner: [16.0, 22.0],
    filled: true,
};

/// Plates of iron below each other at the side of a page, one of which holds: the parts of the
/// settings. Those of a [`Segment`] that is bare are signs with tooltips.
pub fn side_tabs<S: 'static>(
    look: &Look,
    key: &str,
    label: &str,
    items: &[Segment<'_>],
    selected: usize,
    choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
) -> El {
    let theme = &look.theme;
    let choose = Rc::new(choose);
    let items = items.iter().enumerate().map(|(index, item)| {
        let on = index == selected;
        // Iron is dark in every theme.
        let ink = if on { theme.on_blood } else { theme.metal[3] };
        let choose = Rc::clone(&choose);
        let tab = beside(10.0)
            .key(format!("{key}/{index}"))
            .h(44.0)
            .child(TAB.around(look, 1.0));
        let light = {
            const IN: Option<f32> = Some(3.0);
            rune::el().pin(IN, IN, IN, IN).inert().child(streak(look))
        };
        let light = if on {
            light
        } else {
            light.group_opacity(0.0, 0.45)
        };
        let tab = focus(look, tab)
            .role("tab")
            .label(item.words.to_owned())
            .checked(on)
            .focus_selected(on)
            .hover_group()
            .press_brightness(0.8)
            .on_press(move |state: &mut S, tx: &mut Tx| choose(state, index, tx))
            .child(light)
            .children(item.sign.map(|own| sign(own, 20.0, ink)));
        if item.bare {
            tab.w(44.0).justify_center().help(item.words)
        } else {
            tab.w_full()
                .px(14.0)
                .child(line(item.words, type_::LABEL, ink))
        }
    });
    rune::col()
        .key(key.to_owned())
        .gap(4.0)
        .role("tablist")
        .label(label.to_owned())
        .focus_group()
        .children(items)
}

/// The small red stone at the end of a slot that opens.
const PRESS: Forged = forged!("kit-check-on", 24.0, 24.0);

/// A slot that shows what holds, and opens a [`super::Menu`] to choose another. `shown` is what
/// holds.
pub fn select(look: &Look, key: &str, label: &str, shown: &str, open: bool) -> El {
    let theme = &look.theme;
    let slot = plated(look, beside(8.0), WELL)
        .key(key.to_owned())
        .h(CONTROL)
        .min_w(0.0)
        .pl(13.0)
        .pr(6.0);
    focus(look, slot)
        .role("combobox")
        .label(format!("{label}: {shown}"))
        .expanded(open)
        .hover_group()
        .press_brightness(0.85)
        .child(line(shown, type_::LABEL, theme.bone()[0]).grow(1.0))
        .child(
            rune::row()
                .size(22.0, 22.0)
                .center()
                .shrink_by(0.0)
                .child(PRESS.el(look, 24.0).absolute(-1.0, -1.0))
                .child(
                    sign(Sign::Down, 12.0, theme.on_blood)
                        .icon_rotation(if open { std::f32::consts::PI } else { 0.0 })
                        .motion(look.motion.shift),
                ),
        )
}
