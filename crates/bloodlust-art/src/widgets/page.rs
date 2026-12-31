//! The parts of a page.

use rune::{El, Shape, ShapeGradient};

use super::mark::rule;
use super::{CONTROL, below, beside, line, uncut, words};
use crate::forged::{Cut, Forged, between, forged, painted};
use crate::outline::over_all;
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;

const SIDE: Cut = Cut {
    whole: forged!("panel-side", 200.0, 200.0),
    corner: [46.0, 46.0],
    filled: false,
};
const CREST: Forged = forged!("panel-crest", 80.0, 36.0);
/// How high the red band under the name of a part is.
const BAND: f32 = 28.0;
/// Where its name begins. The band is whole from there on.
const NAME: f32 = 34.0;

/// The head of a page: its name, the plain word for it, and what is at its end.
pub fn page_head(
    look: &Look,
    title: &str,
    plain: &str,
    trailing: impl IntoIterator<Item = El>,
) -> El {
    let theme = &look.theme;
    let plain = (!plain.is_empty()).then(|| uncut(plain, type_::SECTION, theme.ink_soft).mt(6.0));
    let head = beside(12.0)
        .w_full()
        .min_h(44.0)
        .child(
            beside(12.0)
                .grow(1.0)
                .min_w(0.0)
                .child(
                    line(title, type_::TITLE, theme.title)
                        .role("heading")
                        .level(1),
                )
                .children(plain),
        )
        .children(trailing);
    below(4.0).child(head).child(rule(look))
}

/// The name of a part of a page on a red band between two lines of metal. It rises out of the ground
/// before the name, and sinks back into it at the other end.
pub fn section(look: &Look, words: &str, trailing: Option<El>) -> El {
    let name = line(words, type_::SECTION, look.theme.on_blood)
        .role("heading")
        .level(2);
    beside(12.0)
        .w_full()
        .min_w(NAME * 2.0)
        .h(CONTROL)
        .shrink_by(0.0)
        .px(NAME)
        .child(band(look))
        .child(name.grow(1.0))
        .children(trailing)
}

/// Two pictures that are painted here: a gradient that runs down and fades along needs a mask, and
/// the painter of the first frames, before the graphics card is ready, knows none.
fn band(look: &Look) -> El {
    /// How many pixels the second part is wide. It is drawn as wide as its place.
    const LONG: f32 = 256.0;
    let theme = &look.theme;
    let lit = |much: f32| theme.blood_deep.mix(theme.blood_bright, much);
    // Lit along its edges, like glass.
    let glass = [
        (0.0, 0.5),
        (0.05, 0.62),
        (0.16, 0.3),
        (0.42, 0.0),
        (0.7, 0.04),
        (0.88, 0.2),
        (0.96, 0.44),
        (1.0, 0.3),
    ];
    let high = (BAND * look.pixels).round();
    let part = |name, wide: f32, solid: &[(f32, f32)]| {
        painted(name, look, [wide, high], |[along, down]| {
            let row = down * high;
            let color = if row < 1.0 || row > high - 1.0 {
                theme.metal[2]
            } else {
                lit(between(&glass, down))
            };
            color.alpha(between(solid, along))
        })
    };
    let rising = [(0.0, 0.0), (0.5, 0.45), (0.9, 1.0)];
    let sinking = [(0.5, 1.0), (0.78, 0.45), (1.0, 0.0)];
    let place = |left, right| {
        let top = Some((CONTROL - BAND) * 0.5);
        rune::el().pin(Some(left), top, right, None).h(BAND)
    };
    let rising = part("band-rising", NAME * look.pixels, &rising);
    let sinking = part("band-sinking", LONG, &sinking);
    // The second part begins a little before the first one ends: both are solid there.
    over_all(rune::el())
        .inert()
        .child(place(0.0, None).w(NAME).pixels(&rising))
        .child(place(NAME - 1.0, Some(0.0)).child(over_all(rune::el()).pixels(&sinking)))
}

/// A setting: what it is, a quiet line about it, and its control. Only a control that leaves no
/// room for the words goes below them.
pub fn setting(look: &Look, name: &str, hint: &str, control: El) -> El {
    let theme = &look.theme;
    let about = rune::col()
        .gap(2.0)
        .flex_basis(150.0)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(words(name, type_::LABEL, theme.ink))
        .children((!hint.is_empty()).then(|| words(hint, type_::SECOND, theme.ink_soft)));
    rune::row()
        .flex_wrap()
        .items_center()
        .gaps(6.0, 24.0)
        .w_full()
        .min_h(48.0)
        .py(6.0)
        .child(about)
        .child(control)
}

/// `el` on a panel of dark slate in a thin frame.
pub fn backed(look: &Look, el: El) -> El {
    /// The line of the frame stands this far inside the points of its corners.
    const IN: f32 = 8.0;
    let theme = &look.theme;
    let deep = theme.vault.alpha(if theme.is_dark() { 0.74 } else { 0.0 });
    let lifted = deep.mix(theme.slab, 0.6);
    // The slate is painted by the element itself, so that it lies under whatever is in it.
    el.shape_with(move |[wide, high], _| {
        let slate =
            ShapeGradient::linear([0.0, 0.0], [0.0, high * 0.6], [(0.0, lifted), (1.0, deep)]);
        let [right, low] = [wide - IN, high - IN];
        Shape::new().fill_gradient([[IN, IN], [right, IN], [right, low], [IN, low]], slate)
    })
    .child(SIDE.around(look, 0.75))
}

/// `el` on a panel with a small crest on its upper edge: the one that tells about what is chosen.
pub fn crested(look: &Look, el: El) -> El {
    let crest = over_all(rune::row())
        .inert()
        .justify_center()
        .items_start()
        .child(CREST.whole(look).mt(-15.0));
    backed(look, el).child(crest)
}

/// A row that tells one thing: its name at the left, its value at the right, a hairline under it.
pub fn fact_of(look: &Look, name: &str, value: El) -> El {
    let theme = &look.theme;
    let rule = rune::el()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(look.hairline())
        .inert()
        .fill(theme.hair);
    let value = rune::row().grow(1.0).min_w(0.0).justify_end().child(value);
    beside(16.0)
        .w_full()
        .min_h(30.0)
        .child(uncut(name, type_::BODY, theme.ink_soft))
        .child(value)
        .child(rule)
}

/// What stands over the words of an empty page: a sign, or a picture as large as it wants.
pub enum Picture {
    Sign(Sign),
    Piece(El),
}

impl From<Sign> for Picture {
    fn from(own: Sign) -> Self {
        Self::Sign(own)
    }
}

impl From<El> for Picture {
    fn from(own: El) -> Self {
        Self::Piece(own)
    }
}

/// A page with nothing in it: a picture, what it means, and what to do about it. In a low window
/// the picture goes first, and then the hint.
pub fn empty(
    look: &Look,
    picture: impl Into<Picture>,
    title: &str,
    hint: &str,
    action: Option<El>,
) -> El {
    const PICTURE_FROM: f32 = 480.0;
    const HINT_FROM: f32 = 380.0;
    let theme = &look.theme;
    let picture = (look.height >= PICTURE_FROM).then(|| match picture.into() {
        Picture::Sign(own) => sign(own, 72.0, theme.silver()),
        Picture::Piece(own) => own,
    });
    let hint = (look.height >= HINT_FROM).then(|| {
        words(hint, type_::BODY, theme.ink_soft)
            .align(rune::Align::Center)
            .max_w(420.0)
    });
    rune::col()
        .w_full()
        .grow(1.0)
        .center()
        .gap(10.0)
        .padding(24.0)
        .children(picture)
        .child(words(title, type_::HEADING, theme.title).align(rune::Align::Center))
        .children(hint)
        .children(action.map(|action| action.mt(8.0)))
}
