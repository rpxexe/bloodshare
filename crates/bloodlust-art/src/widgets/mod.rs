//! Controls in one hand. Each takes the [`Look`] and a `key` of its own in the window, and gives
//! an element. None knows what the app is about, nor its state: what a press does is hung on by
//! whoever asks for it.

mod button;
mod choice;
mod days;
mod dialog;
mod field;
mod frames;
mod held;
mod mark;
mod menu;
mod page;
mod rail;
mod rod;
mod show;
mod slider;
mod stepper;
mod table;
mod toast;
mod toggle;

pub use button::{Button, Kind};
pub use choice::{Segment, segments, select, side_tabs, tabs};
pub use days::days;
pub use dialog::{Dialog, afloat, dark};
pub use field::Field;
pub use frames::{plaque, shrine};
pub use mark::{between, chosen, chosen_line, heading, passed};
pub use menu::{Line, Menu, Place};
pub use page::{Picture, backed, crested, empty, fact_of, page_head, section, setting};
pub use rail::{Item, foot_item, rail_item};
pub use rod::{pennant, rod};
pub use show::{help_look, keycap, scrolling, spinner, swatch};
pub use slider::Slider;
pub use stepper::stepper;
pub use table::{Column, column};
pub use toast::{Tone, toast};
pub use toggle::{checkbox, switch};

use rune::{Color, El, TextStyle};

use crate::outline::Plate;
use crate::theme::Look;

/// The height of a control. Nothing that is pressed is lower than 32 points.
pub const CONTROL: f32 = 34.0;
/// The height of the one main button of a page or a dialog.
pub const MAIN: f32 = 40.0;

/// Things beside each other, `gap` points apart.
pub fn beside(gap: f32) -> El {
    rune::row().gap(gap).items_center()
}

/// Things below each other over the whole width, `gap` points apart.
pub fn below(gap: f32) -> El {
    rune::col().w_full().gap(gap)
}

/// Text in one line, cut with an ellipsis where there is no room.
pub fn line(words: impl Into<String>, font: TextStyle, color: Color) -> El {
    rune::text(words.into()).font(font).color(color).truncate()
}

/// Text in one line that is never cut.
pub fn uncut(words: impl Into<String>, font: TextStyle, color: Color) -> El {
    let words = rune::text(words.into()).font(font).color(color);
    words.nowrap().shrink_by(0.0)
}

/// Text that takes as many lines as it needs.
pub fn words(words: impl Into<String>, font: TextStyle, color: Color) -> El {
    rune::text(words.into())
        .font(font)
        .color(color)
        .wrap()
        .min_w(0.0)
}

/// `el` as something that can be pressed: a ring while the keyboard is on it, and a quick answer to
/// the pointer.
pub(crate) fn focus(look: &Look, el: El) -> El {
    let motion = look.motion.touch;
    el.focusable(true)
        .hover_motion(motion, motion)
        .focus_ring(2.0, 2.0, look.theme.blood_bright)
        .focus_ring_radius(3.0)
}

/// The light that the pointer brings to `plate`: put it in first, under the words. The element it
/// is in has to be a hover group.
pub(crate) fn lit(look: &Look, plate: Plate) -> El {
    plate.over(look).group_opacity(0.0, 1.0).a11y_hidden()
}
