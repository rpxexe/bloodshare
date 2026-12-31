//! Large pictures for a page that says only one thing.

use rune::El;

use crate::forged::{Forged, forged};
use crate::theme::Look;

const EMPTY: Forged = forged!("chalice", 152.0, 200.0);
const FULL: Forged = forged!("chalice-full", 152.0, 200.0);
const CRACKED: Forged = forged!("heart", 166.7, 200.0);

/// Silver and ruby glass, `size` points high: empty and dark, or full and lit when all is done.
pub fn chalice(look: &Look, size: f32, full: bool) -> El {
    standing(look, if full { FULL } else { EMPTY }, size)
}

/// A heart of glass in thorned iron, `size` points high. It is cracked, and half of it is dark.
pub fn cracked_heart(look: &Look, size: f32) -> El {
    standing(look, CRACKED, size)
}

/// It says nothing that the words beside it do not say.
fn standing(look: &Look, own: Forged, size: f32) -> El {
    own.el(look, size * own.size[0] / own.size[1])
        .shrink_by(0.0)
        .inert()
        .a11y_hidden()
}
