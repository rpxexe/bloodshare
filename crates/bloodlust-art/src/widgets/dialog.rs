//! A dialog over a darkened page. In a narrow window it is a sheet that takes all of it.

use rune::{El, Transition, Tx};

use super::frames::{GLASS, framed};
use super::{Button, below, beside, line, scrolling};
use crate::outline::{over_all, shown};
use crate::sign::Sign;
use crate::theme::{Breadth, Look};
use crate::type_;

/// How wide a question is.
const SMALL: f32 = 460.0;

/// A dialog on its way to being an element.
#[must_use = "it is no element yet"]
pub struct Dialog<'a> {
    look: &'a Look,
    key: String,
    title: String,
    wide: f32,
    body: El,
    foot: Option<El>,
}

impl<'a> Dialog<'a> {
    pub fn new(look: &'a Look, key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            look,
            key: key.into(),
            title: title.into(),
            wide: SMALL,
            body: rune::el(),
            foot: None,
        }
    }

    /// Room for a list or a form.
    pub fn wide(mut self) -> Self {
        self.wide = 720.0;
        self
    }

    /// What it is about. It scrolls when the window is too low for it.
    pub fn body(mut self, body: El) -> Self {
        self.body = body;
        self
    }

    /// The buttons, the main one last.
    pub fn foot(mut self, buttons: impl IntoIterator<Item = El>) -> Self {
        self.foot = Some(
            beside(10.0)
                .w_full()
                .justify_end()
                .flex_wrap()
                .children(buttons),
        );
        self
    }

    /// The dialog, for which the window lays a [`dark`] over the page. `close` is what a press
    /// beside it, Escape and the cross do.
    pub fn el<S: 'static>(self, close: impl Fn(&mut S, &mut Tx) + Clone + 'static) -> El {
        let look = self.look;
        let theme = &look.theme;
        let whole = look.breadth() == Breadth::Narrow;
        let cross = Button::sign(look, format!("{}/close", self.key), Sign::Close, "Close")
            .keys("Esc")
            .on_press(close.clone());
        let head = beside(12.0)
            .w_full()
            .child(line(&*self.title, type_::HEADING, theme.title).grow(1.0))
            .child(cross);
        let body = scrolling(below(14.0).child(self.body)).shrink();
        // A large one has a band of glass over its head.
        let glazed = self.wide > SMALL && !whole;
        let panel = framed(look, rune::col(), glazed)
            .key(self.key.clone())
            .padding(28.0)
            .pt(if glazed { GLASS.size[1] + 28.0 } else { 26.0 })
            .gap(18.0)
            .role("dialog")
            .label(self.title)
            .modal_tx(true, close)
            .child(head)
            .child(body)
            .children(self.foot);
        let panel = if whole {
            panel.w(look.width).h(look.height)
        } else {
            panel
                .w(self.wide.min(look.width - 48.0))
                .max_h(look.height - 48.0)
        };
        afloat(format!("{}/over", self.key), look.motion.dialog(panel)).center()
    }
}

/// `panel` over everything else. It comes and goes by itself, without the [`dark`] behind it.
pub fn afloat(key: impl Into<String>, panel: El) -> El {
    over_all(rune::row())
        .key(key.into())
        .transition(Transition::none())
        .child(panel)
}

/// The dark behind what is [`afloat`], fading in and out. It is always there: one dialog after
/// another does not make it flicker, and it goes on fading when the dialog has gone.
pub fn dark(look: &Look, key: impl Into<String>, on: bool) -> El {
    let there = look.motion.dark;
    shown(over_all(rune::el()), on)
        .key(key.into())
        .opacity_motion(if on { there.enter } else { there.exit })
        .inert()
        .a11y_hidden()
        .fill(look.theme.scrim)
}
