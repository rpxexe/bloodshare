//! A small number with a button on both of its sides.

use std::rc::Rc;

use rune::{El, Tx};

use super::held::{WELL, plated};
use super::{Button, CONTROL, uncut};
use crate::sign::Sign;
use crate::theme::Look;
use crate::type_;

/// A number from `range[0]` to `range[1]`. `shown` is how it is written.
pub fn stepper<S: 'static>(
    look: &Look,
    key: &str,
    label: &str,
    value: u32,
    shown: &str,
    range: [u32; 2],
    change: impl Fn(&mut S, u32, &mut Tx) + 'static,
) -> El {
    let theme = &look.theme;
    let [least, most] = range;
    let change = Rc::new(change);
    let button = |end: &str, sign: Sign, words: &str, next: Option<u32>| {
        let change = Rc::clone(&change);
        let next = next.filter(|next| (least..=most).contains(next));
        Button::sign(
            look,
            format!("{key}/{end}"),
            sign,
            format!("{label}: {words}"),
        )
        .on_iron()
        .disabled(next.is_none())
        .on_press(move |state: &mut S, tx: &mut Tx| {
            if let Some(next) = next {
                change(state, next, tx);
            }
        })
    };
    let less = button("less", Sign::Minus, "less", value.checked_sub(1));
    let more = button("more", Sign::Plus, "more", value.checked_add(1));
    plated(look, rune::row(), WELL)
        .key(key.to_owned())
        .h(CONTROL)
        .w_fit()
        .items_center()
        .shrink_by(0.0)
        .role("group")
        .label(format!("{label}: {shown}"))
        .child(less)
        .child(rune::row().min_w(38.0).px(4.0).center().child(uncut(
            shown,
            type_::LABEL,
            theme.bone()[0],
        )))
        .child(more)
}
