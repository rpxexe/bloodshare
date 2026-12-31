//! The places of the app, at the side of the window or at its foot.

use rune::El;

use super::held::streak;
use super::{beside, focus, line, lit, uncut};
use crate::outline::{Edge, Plate, shown};
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;

/// A place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    pub sign: Sign,
    pub name: &'a str,
    /// The plain word for it, or empty.
    pub plain: &'a str,
    /// How many there are, or empty.
    pub count: &'a str,
    pub on: bool,
}

/// A place in the rail at the side: with its names when `open`, else its sign and a tooltip.
pub fn rail_item(look: &Look, key: &str, item: Item<'_>, open: bool) -> El {
    let theme = &look.theme;
    // The red light is strongest behind the sign and goes over into the ground behind the names: on
    // dark ground only the brightest inks can be read there, on light ground only the darkest.
    let (ink, quiet) = match (item.on, theme.is_dark()) {
        (true, true) => (theme.on_blood, theme.on_blood.alpha(0.86)),
        (true, false) => (theme.title, theme.ink),
        (false, _) => (theme.ink_soft, theme.ink_faint),
    };
    let clear = theme.ink.alpha(0.0);
    let bright = lit(
        look,
        Plate::new(Edge::Cut(3.0), theme.ink.alpha(0.05), clear),
    );
    let own = sign(item.sign, 24.0, ink).group_color(if item.on { ink } else { theme.title });
    let row = beside(12.0)
        .key(key.to_owned())
        .h(48.0)
        .child(shown(streak(look), item.on));
    let row = focus(look, row)
        .role("tab")
        .label(
            format!("{} {} {}", item.name, item.plain, item.count)
                .trim_end()
                .to_owned(),
        )
        .checked(item.on)
        .hover_group()
        .press_brightness(0.85)
        .child(bright);
    if !open {
        return row
            .w(52.0)
            .justify_center()
            .child(own)
            .help(format!("{} {}", item.name, item.plain));
    }
    let names = rune::col()
        .grow(1.0)
        .min_w(0.0)
        .child(line(item.name, type_::NAME, ink))
        .children((!item.plain.is_empty()).then(|| line(item.plain, type_::META, quiet)));
    row.w_full()
        .px(18.0)
        .child(own)
        .child(names)
        .children((!item.count.is_empty()).then(|| uncut(item.count, type_::META, quiet)))
}

/// A place in the bar at the foot of a narrow window.
pub fn foot_item(look: &Look, key: &str, item: Item<'_>) -> El {
    let theme = &look.theme;
    let ink = if item.on {
        theme.blood_ink
    } else {
        theme.ink_soft
    };
    let words = if item.plain.is_empty() {
        item.name
    } else {
        item.plain
    };
    focus(
        look,
        rune::col()
            .key(key.to_owned())
            .h(54.0)
            .grow(1.0)
            .min_w(0.0)
            .center()
            .gap(2.0),
    )
    .role("tab")
    .label(
        format!("{} {} {}", item.name, item.plain, item.count)
            .trim_end()
            .to_owned(),
    )
    .checked(item.on)
    .press_brightness(0.85)
    .child(sign(item.sign, 24.0, ink))
    .child(line(
        words,
        type_::META,
        if item.on { theme.title } else { theme.ink_soft },
    ))
}
