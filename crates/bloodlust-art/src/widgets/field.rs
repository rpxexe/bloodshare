//! Something to type into.

use rune::{El, SecretInput, TextEdit, Transition, Tx};

use super::held::{WELL, plated};
use super::{Button, CONTROL, beside};
use crate::outline::{over_all, shown};
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;

/// A field on its way to being an element.
#[must_use = "it is no element yet"]
pub struct Field<'a> {
    look: &'a Look,
    key: String,
    input: El,
    empty: bool,
    label: String,
    placeholder: String,
    sign: Option<Sign>,
    trailing: Option<El>,
    invalid: bool,
    secret: bool,
    /// Lines that are seen at once.
    lines: u16,
}

impl<'a> Field<'a> {
    /// A field of one line. `label` is what a screen reader calls it.
    pub fn new(
        look: &'a Look,
        key: impl Into<String>,
        edit: &TextEdit,
        label: impl Into<String>,
    ) -> Self {
        Self {
            look,
            key: key.into(),
            input: rune::text_input(edit, type_::BODY),
            empty: edit.text.is_empty(),
            label: label.into(),
            placeholder: String::new(),
            sign: None,
            trailing: None,
            invalid: false,
            secret: false,
            lines: 1,
        }
    }

    /// A field for a password, which is wiped from memory. Hang `on_secret_edit` on it.
    pub fn hidden(
        look: &'a Look,
        key: impl Into<String>,
        secret: &SecretInput,
        label: impl Into<String>,
    ) -> Self {
        Self {
            input: rune::secret_input(secret, type_::BODY),
            empty: secret.expose_secret(str::is_empty),
            ..Self::new(look, key, &TextEdit::default(), label)
        }
    }

    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    pub fn sign(mut self, sign: Sign) -> Self {
        self.sign = Some(sign);
        self
    }

    /// Something at its end, as a button that chooses a folder.
    pub fn trailing(mut self, el: El) -> Self {
        self.trailing = Some(el);
        self
    }

    /// A cross that empties it, there while something is in it.
    pub fn clear<S: 'static>(self, clear: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        if self.empty {
            return self;
        }
        let key = format!("{}/clear", self.key);
        let cross = Button::sign(self.look, key, Sign::Close, "Clear")
            .on_iron()
            .on_press(clear);
        self.trailing(cross)
    }

    /// What is in it cannot be taken. Say why below it.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Nobody can read what is typed.
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    /// A field of many lines that shows this many of them.
    pub fn lines(mut self, lines: u16) -> Self {
        self.lines = lines.max(1);
        self
    }

    /// The field. `hang` gets the input itself, to hang `on_edit`, `on_submit` and others on it.
    pub fn el(self, hang: impl FnOnce(El) -> El) -> El {
        let look = self.look;
        let theme = &look.theme;
        let many = self.lines > 1;
        let [ink, soft, faint] = theme.bone();
        let font = type_::BODY;
        let input = self
            .input
            .key(self.key.clone())
            .grow(1.0)
            .min_w(0.0)
            .label(self.label)
            .invalid(self.invalid)
            .placeholder(self.placeholder, faint)
            .color(ink)
            .caret_color(theme.blood_bright)
            .selection_color(theme.blood.alpha(0.45))
            .no_focus_ring();
        let input = match (many, self.secret) {
            (true, _) => input.return_inserts_newline(true),
            (false, true) => input.single_line().secure(),
            (false, false) => input.single_line(),
        };
        let input = hang(input);
        let input = if many {
            // What does not fit is scrolled to, not drawn over what is below.
            let high = f32::from(self.lines) * font.line_height;
            rune::col()
                .grow(1.0)
                .min_w(0.0)
                .h(high)
                .scroll(rune::ScrollSpec::default())
                .child(input.min_h(high))
        } else {
            // All of the field answers to a press, not only the line of its text.
            input.h(CONTROL).py((CONTROL - font.line_height) * 0.5)
        };
        // Another one takes its place when it gets more lines or fewer, with the same words in it.
        let input = input.transition(Transition::none());
        let ring = if self.invalid {
            theme.wound
        } else {
            theme.blood_bright
        };
        let wrong = over_all(rune::el())
            .inert()
            .radius(5.0)
            .border(1.5, theme.wound);
        let row = plated(look, beside(9.0).hover_group(), WELL)
            .child(shown(wrong, self.invalid))
            .key(format!("{}/field", self.key))
            .min_w(0.0)
            .pl(12.0)
            .pr(if self.trailing.is_some() { 1.0 } else { 12.0 })
            .focus_within_ring(1.5, 0.5, ring)
            .focus_ring_radius(6.0)
            .children(self.sign.map(|own| sign(own, 17.0, soft)))
            .child(input)
            .children(self.trailing);
        if many {
            row.py(9.0).items_start()
        } else {
            row.h(CONTROL)
        }
    }
}
