//! What opens at a control or at the pointer, to choose one line from.

use std::rc::Rc;

use rune::{Align, El, Side, Tx};

use super::frames::{MENU, menu_frame};
use super::held::red;
use super::{beside, focus, line, show};
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;

/// A line of a menu.
#[must_use = "it is in no menu yet"]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    sign: Option<Sign>,
    words: String,
    detail: String,
    keys: String,
    /// `Some` for a line that holds or does not.
    checked: Option<bool>,
    danger: bool,
    disabled: bool,
    part: Part,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Part {
    #[default]
    Choice,
    /// The name of the lines under it.
    Head,
    Rule,
}

impl Line {
    pub fn new(words: impl Into<String>) -> Self {
        Self {
            words: words.into(),
            ..Self::default()
        }
    }

    /// The name of the lines that follow.
    pub fn head(words: impl Into<String>) -> Self {
        Self {
            part: Part::Head,
            ..Self::new(words)
        }
    }

    /// A rule between two groups.
    pub fn rule() -> Self {
        Self {
            part: Part::Rule,
            ..Self::default()
        }
    }

    pub fn sign(mut self, sign: Sign) -> Self {
        self.sign = Some(sign);
        self
    }

    /// Quiet words under the line.
    pub fn detail(mut self, words: impl Into<String>) -> Self {
        self.detail = words.into();
        self
    }

    /// The keys that do the same, as `Ctrl C`.
    pub fn keys(mut self, keys: impl Into<String>) -> Self {
        self.keys = keys.into();
        self
    }

    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }

    /// Something is lost by it.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Where a menu opens.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// Under the control with this key, or over it where there is more room.
    Key(String, Align),
    /// At the pointer.
    Point([f32; 2]),
}

/// A menu on its way to being an element.
#[must_use = "it is no element yet"]
pub struct Menu<'a> {
    look: &'a Look,
    key: String,
    place: Place,
    lines: Vec<Line>,
    least: f32,
}

impl<'a> Menu<'a> {
    pub fn new(look: &'a Look, key: impl Into<String>, place: Place) -> Self {
        Self {
            look,
            key: key.into(),
            place,
            lines: Vec::new(),
            least: 200.0,
        }
    }

    pub fn lines(mut self, lines: impl IntoIterator<Item = Line>) -> Self {
        self.lines.extend(lines);
        self
    }

    /// At least this wide, as the control it opens under.
    pub fn least(mut self, width: f32) -> Self {
        self.least = width;
        self
    }

    /// The menu. `choose` gets the number of the line, counted with heads and rules, and `close` is
    /// what a press beside it and Escape do. Whoever chooses closes it too.
    pub fn el<S: 'static>(
        self,
        choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
        close: impl Fn(&mut S, &mut Tx) + 'static,
    ) -> El {
        let look = self.look;
        let signs = self
            .lines
            .iter()
            .any(|line| line.sign.is_some() || line.checked.is_some());
        let choose = Rc::new(choose);
        let lines = self.lines.into_iter().enumerate().map(|(index, line)| {
            let key = format!("{}/{index}", self.key);
            let choose = Rc::clone(&choose);
            drawn(look, line, key, signs, move |state: &mut S, tx: &mut Tx| {
                choose(state, index, tx);
            })
        });
        let list = rune::col()
            .w_full()
            .min_h(0.0)
            .shrink()
            .scroll(rune::ScrollSpec::default())
            .children(lines);
        let [top, side] = MENU;
        let panel = menu_frame(look, rune::col())
            .key(self.key.clone())
            .min_w(self.least)
            .max_w(420.0)
            .max_h(look.height - 16.0)
            .padding(side)
            .pt(top)
            .raise()
            .role("menu")
            .focus_group()
            .modal_tx(true, close)
            .child(list);
        let panel = look.motion.menu(panel);
        match self.place {
            Place::Key(key, align) => panel.anchored_fit(key, Side::Bottom, align, 4.0),
            Place::Point([x, y]) => panel
                // Beside the pointer it can go up as far as it has to, and keeps all its lines.
                .anchored_rect([x, y, 1.0, 1.0], Side::Right, Align::Start, 2.0),
        }
    }
}

fn drawn<S: 'static>(
    look: &Look,
    own: Line,
    key: String,
    signs: bool,
    press: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let theme = &look.theme;
    match own.part {
        Part::Rule => {
            return rune::el()
                .key(key)
                .h(9.0)
                .py(4.0)
                .child(rune::el().w_full().h(1.0).fill(theme.hair));
        }
        Part::Head => {
            return rune::row()
                .key(key)
                .h(28.0)
                .px(10.0)
                .items_center()
                .child(line(own.words, type_::SECTION, theme.ink_faint));
        }
        Part::Choice => {}
    }
    let ink = if own.danger { theme.wound } else { theme.ink };
    let mark = match (own.checked, own.sign) {
        (Some(true), _) => Some(sign(Sign::Check, 16.0, theme.blood_ink)),
        (Some(false) | None, None) => None,
        (_, Some(own)) => Some(sign(
            own,
            17.0,
            if theme.wound == ink {
                ink
            } else {
                theme.ink_soft
            },
        )),
    };
    let both = rune::col()
        .min_w(0.0)
        .shrink()
        .child(line(&*own.words, type_::BODY, ink))
        .children(
            (!own.detail.is_empty()).then(|| line(&*own.detail, type_::META, theme.ink_faint)),
        );
    let high = if own.detail.is_empty() { 32.0 } else { 46.0 };
    let lit = if own.disabled { 0.0 } else { 1.0 };
    let plate = red(look, high).group_opacity(0.0, lit);
    let row = beside(11.0)
        .child(plate)
        .key(key)
        .w_full()
        .h(high)
        .px(10.0)
        .children(signs.then(|| rune::row().size(18.0, 18.0).center().children(mark)))
        .child(both)
        .child(rune::el().grow(1.0))
        .children((!own.keys.is_empty()).then(|| show::keycap(look, &own.keys).a11y_hidden()));
    let row = if own.keys.is_empty() {
        row
    } else {
        row.shortcut_hint(own.keys.replace(' ', "+"))
    };
    let row = match own.checked {
        Some(on) => row.role("menuitemradio").checked(on).focus_selected(on),
        None => row.role("menuitem"),
    };
    let row = row.label(own.words).disabled(own.disabled);
    if own.disabled {
        return row.layer_opacity(0.45);
    }
    focus(look, row)
        .focus_ring(1.5, -1.5, theme.blood_bright)
        .hover_group()
        .press_brightness(0.8)
        .on_press(press)
}
