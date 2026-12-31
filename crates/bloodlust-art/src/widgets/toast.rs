//! A word about what just happened, that goes by itself.

use rune::{El, LiveRegion};

use super::frames::plaque;
use super::{beside, words};
use crate::outline::glow;
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;

/// What kind of word it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Good,
    Bad,
}

/// The toast, with something to press at its end.
pub fn toast(look: &Look, key: &str, tone: Tone, text: &str, action: Option<El>) -> El {
    let theme = &look.theme;
    let (own, ink) = match tone {
        Tone::Plain => (Sign::Info, theme.ink_soft),
        Tone::Good => (Sign::Check, theme.title),
        Tone::Bad => (Sign::Broken, theme.wound),
    };
    let light = rune::el()
        .pin(Some(4.0), Some(4.0), None, Some(4.0))
        .w(90.0)
        .inert()
        .child(glow(ink, 0.2, [0.25, 0.5], [0.75, 0.9]));
    let toast = plaque(look, beside(12.0))
        .key(key.to_owned())
        .min_h(48.0)
        .max_w(520.0)
        .pl(18.0)
        .pr(if action.is_some() { 10.0 } else { 20.0 })
        .py(8.0)
        .live_region(LiveRegion::Polite)
        .child(light)
        .child(sign(own, 20.0, ink))
        .child(words(text, type_::BODY, theme.ink).grow(1.0).shrink())
        .children(action);
    look.motion.slide(toast, 0.0, 16.0)
}
