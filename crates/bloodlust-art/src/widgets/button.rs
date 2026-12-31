//! Buttons. All with words lie in the same holder of metal: the one main button of a page is red
//! enamel, what matters less is dark with blood glowing in it, and the others are grey stone.

use rune::{Color, El, IntoPressHandler};

use super::held::{Bed, STONE, held, plated};
use super::{CONTROL, MAIN, beside, focus, show, uncut};
use crate::forged::{Forged, forged};
use crate::outline::{glow, shown};
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;

/// The room at both sides of the words of a quiet button, which has no edge of its own.
const QUIET: f32 = 12.0;

/// A dome of dark glass in a ring, for a button that is only a sign.
const ROUND: Forged = forged!("kit-round", 36.0, 36.0);

/// How much a button asks for attention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The one thing to do.
    Main,
    /// What answers a question when it is not the main thing.
    Second,
    Plain,
    /// Nothing but words until the pointer is on it.
    Quiet,
    /// Something is lost by it.
    Danger,
}

/// A button on its way to being an element.
#[must_use = "it is no element yet"]
#[derive(Clone, Debug)]
pub struct Button<'a> {
    look: &'a Look,
    key: String,
    label: String,
    kind: Kind,
    sign: Option<Sign>,
    /// The keys that do the same, for the tooltip.
    keys: String,
    /// Only the sign is seen.
    bare: bool,
    on_iron: bool,
    on: bool,
    disabled: bool,
    busy: bool,
    small: bool,
}

impl<'a> Button<'a> {
    pub fn new(
        look: &'a Look,
        kind: Kind,
        key: impl Into<String>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            look,
            key: key.into(),
            label: label.into(),
            kind,
            sign: None,
            keys: String::new(),
            bare: false,
            on_iron: false,
            on: false,
            disabled: false,
            busy: false,
            small: false,
        }
    }

    pub fn main(look: &'a Look, key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(look, Kind::Main, key, label)
    }

    pub fn second(look: &'a Look, key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(look, Kind::Second, key, label)
    }

    pub fn plain(look: &'a Look, key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(look, Kind::Plain, key, label)
    }

    pub fn quiet(look: &'a Look, key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(look, Kind::Quiet, key, label)
    }

    pub fn danger(look: &'a Look, key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(look, Kind::Danger, key, label)
    }

    /// A sign alone. `label` is what its tooltip and a screen reader say.
    pub fn sign(
        look: &'a Look,
        key: impl Into<String>,
        sign: Sign,
        label: impl Into<String>,
    ) -> Self {
        Self {
            sign: Some(sign),
            bare: true,
            ..Self::new(look, Kind::Quiet, key, label)
        }
    }

    /// For a sign in a well, on iron or on stone, which are dark in every theme.
    pub fn on_iron(mut self) -> Self {
        self.on_iron = true;
        self
    }

    /// A sign before the words.
    pub fn with(mut self, sign: Sign) -> Self {
        self.sign = Some(sign);
        self
    }

    /// The keys that do the same, as `Ctrl V`.
    pub fn keys(mut self, keys: impl Into<String>) -> Self {
        self.keys = keys.into();
        self
    }

    /// For a row or a line of the settings: a plate without a holder.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// It holds, or what it opens is open.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Its work is being done: it turns, and does not answer.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// The colour of its words.
    fn ink(&self) -> Color {
        let theme = &self.look.theme;
        match self.kind {
            // Enamel, lacquer and stone are dark in every theme.
            Kind::Main | Kind::Second | Kind::Plain | Kind::Danger => theme.on_blood,
            Kind::Quiet if self.bare && self.on => theme.on_blood,
            Kind::Quiet if self.bare && (self.on_iron || theme.is_dark()) => theme.metal[3],
            Kind::Quiet if self.on => theme.title,
            Kind::Quiet => theme.ink_soft,
        }
    }

    /// `el` with what it is made of behind its words.
    fn made(&self, el: El, high: f32) -> El {
        let look = self.look;
        let theme = &look.theme;
        let red = theme.blood_bright;
        let bed = match self.kind {
            Kind::Main if self.disabled => Bed::Slate,
            Kind::Main => Bed::Enamel,
            Kind::Second | Kind::Danger => Bed::Ember,
            Kind::Plain => Bed::Slate,
            Kind::Quiet if self.bare => {
                let dull = if self.on { 1.0 } else { 0.0 };
                let dome = ROUND.el(look, high).absolute(0.0, 0.0);
                return el
                    .child(dome.group_opacity(dull, 1.0))
                    .child(shown(glow(red, 0.8, [0.5, 0.62], [0.36, 0.36]), self.on));
            }
            Kind::Quiet => {
                let light = glow(red, 0.4, [0.5, 0.5], [0.55, 0.6]);
                let rest = if self.on { 0.8 } else { 0.0 };
                return el.child(light.group_opacity(rest, 1.0));
            }
        };
        if !self.small {
            return held(look, el, high, bed, self.on);
        }
        let el = plated(look, el, STONE);
        let strength = match bed {
            Bed::Enamel => 1.0,
            Bed::Ember => 0.6,
            Bed::Slate if self.on => 0.6,
            Bed::Slate => return el,
        };
        el.child(glow(theme.blood, strength, [0.5, 0.8], [0.9, 1.4]))
    }

    /// The button, and what a press of it does. One that is disabled or busy does nothing.
    pub fn on_press<M>(self, press: impl IntoPressHandler<M>) -> El {
        let still = self.disabled || self.busy;
        let el = self.el();
        if still { el } else { el.on_press(press) }
    }

    /// The button, for whoever hangs on something else than a press.
    pub fn el(self) -> El {
        let look = self.look;
        let still = self.disabled || self.busy;
        let ink = self.ink();
        let high = if self.kind == Kind::Main && !self.small {
            MAIN
        } else {
            CONTROL
        };
        let side = if self.bare { 16.0 } else { 18.0 };
        let mark = if self.busy {
            Some(show::spinner(look, side, ink))
        } else {
            self.sign
                .map(|own| sign(own, side, ink).group_color(look.theme.on_blood))
        };
        let mut button = self.made(rune::row().h(high).center().shrink_by(0.0), high);
        if !still {
            button = focus(look, button)
                .hover_group()
                .press_offset(0.0, 1.0)
                .press_brightness(0.72);
        }
        let mut inside = beside(8.0);
        if self.bare {
            button = button.w(high).help(&*self.label);
            if !self.keys.is_empty() {
                button = button.help_keys(self.keys.split(' ').map(str::to_owned));
            }
            inside = inside.children(mark);
        } else {
            let font = type_::LABEL;
            let pad = match self.kind {
                Kind::Quiet => QUIET,
                _ if self.small => 14.0,
                Kind::Main => 34.0,
                Kind::Second | Kind::Plain | Kind::Danger => 27.0,
            };
            // Two clasps need this much room.
            let least = if self.kind == Kind::Quiet || self.small {
                0.0
            } else {
                high * 1.6
            };
            button = button.px(pad).min_w(least);
            inside = inside.children(mark).child(uncut(&*self.label, font, ink));
        }
        if self.disabled {
            button = button.layer_opacity(0.5);
        }
        if self.on {
            button = button.checked(true);
        }
        button
            .key(self.key)
            .role("button")
            .label(self.label)
            .busy(self.busy)
            .disabled(still)
            .motion(look.motion.touch)
            .child(inside)
    }
}
