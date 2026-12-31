//! The days of a week, each on or off.

use std::rc::Rc;

use rune::{El, Tx};

use super::{beside, focus, uncut};
use crate::forged::{Forged, forged};
use crate::theme::Look;
use crate::type_;

/// A stone in a ring, lit and unlit.
const ON: Forged = forged!("kit-day-on", 40.0, 40.0);
const OFF: Forged = forged!("kit-day", 40.0, 40.0);
const DAY: f32 = 40.0;

/// Seven days. `names` are the short and the whole name of each, in the order they are shown.
pub fn days<S: 'static>(
    look: &Look,
    key: &str,
    names: [(&str, &str); 7],
    on: [bool; 7],
    toggle: impl Fn(&mut S, usize, &mut Tx) + 'static,
) -> El {
    let theme = &look.theme;
    let toggle = Rc::new(toggle);
    let days = names
        .into_iter()
        .zip(on)
        .enumerate()
        .map(|(index, ((short, name), on))| {
            let (own, ink) = if on {
                (ON, theme.on_blood)
            } else {
                (OFF, theme.metal[3])
            };
            let toggle = Rc::clone(&toggle);
            let day = rune::row()
                .size(DAY, DAY)
                .center()
                .child(own.el(look, DAY).absolute(0.0, 0.0));
            focus(look, day)
                .key(format!("{key}/{index}"))
                .role("checkbox")
                .label(name.to_owned())
                .checked(on)
                .hover_brightness(1.3)
                .press_brightness(0.8)
                .on_press(move |state: &mut S, tx: &mut Tx| toggle(state, index, tx))
                .child(uncut(short, type_::META, ink).a11y_hidden())
        });
    beside(2.0).key(key.to_owned()).children(days)
}
