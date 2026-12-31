//! The look of BloodLust (`crates/bloodlust-art`) as this window wears it, and the few parts that
//! several pages share. The mouse pointer stays that of the system.

use crate::State;
use crate::store::Looks;
use bloodlust_art::widgets::{self, Button, Kind, backed, help_look};
use bloodlust_art::{Around, Heart, Look, Sign, TOP, Tide, heart};
use rune::{Color, Cx, El, IntoPressHandler, Live, TextStyle, col};
use std::cell::RefCell;

pub(crate) use bloodlust_art::type_::{BODY, FAMILIES, FONTS, HEADING, META, NAME, SECOND};

/// For an ID or an address.
pub(crate) const NUMBER: TextStyle = TextStyle {
    size: 44.0,
    line_height: 48.0,
    ..bloodlust_art::type_::NUMBER
};

/// What every part of a window draws itself with. It is set before each view, so that no part has
/// to hand it on. A window has one thread.
struct Hall {
    looks: Looks,
    look: Option<Look>,
    /// Whether blood flows by itself in the main window.
    flows: bool,
    tide: Tide,
    level: Live<f32>,
    pace: Live<f32>,
    /// When the blood was let flow on.
    flowed: Option<f64>,
}

thread_local! {
    static HALL: RefCell<Hall> = RefCell::new(Hall {
        looks: Looks::default(),
        look: None,
        flows: false,
        tide: Tide::default(),
        level: Live::new(0.0),
        pace: Live::new(0.0),
        flowed: None,
    });
}

/// How this view is drawn.
pub(crate) fn look() -> Look {
    HALL.with_borrow(|h| h.look.clone())
        .expect("every view sets it first")
}

/// Reads how things are to look now. A window that is no page of the main one has the same looks.
pub(crate) fn set<S: 'static>(cx: &mut Cx<S>, looks: Option<&Looks>) -> f32 {
    HALL.with_borrow_mut(|h| {
        if let Some(looks) = looks {
            h.looks.clone_from(looks);
        }
        let zoom = f32::from(h.looks.size) / 100.0;
        cx.zoom(zoom);
        let look = Look::new(&h.looks.theme, &h.looks.motion, &Around::of(cx));
        cx.reduced_motion(look.motion.is_reduced());
        cx.focus_ring(2.0, 2.0, look.theme.blood_bright);
        cx.help_look(help_look(&look));
        if looks.is_some() {
            h.flows = look.flows;
        }
        h.look = Some(look);
        zoom
    })
}

/// The beam in place of the title bar. The iron itself is drawn over the whole window.
pub(crate) fn handle(cx: &mut Cx<State>, zoom: f32) -> El {
    cx.titlebar_height(TOP * zoom);
    cx.caption_color(soft());
    rune::row()
        .key("beam")
        .w_full()
        .h(TOP)
        .shrink_by(0.0)
        .window_drag()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Light {
    /// Nobody can call this computer by its ID.
    Dark,
    Ready,
    /// Somebody asks to come in.
    Stirs,
    /// Somebody is in.
    Lit,
}

/// Lets the blood stand as high as `light` says, and flow while somebody looks on. When to do so
/// again.
pub(crate) fn flow(now: f64, light: Light, moving: bool) -> Option<f64> {
    HALL.with_borrow_mut(|h| {
        let (level, pace) = match light {
            Light::Dark => (0.14, 0.0),
            Light::Ready => (0.42, 0.12),
            Light::Stirs => (0.64, 0.6),
            Light::Lit => (0.86, 1.0),
        };
        if h.level.get() != level {
            h.level.set(level);
            h.pace.set(pace);
        }
        if !moving || !h.flows {
            h.flowed = None;
            return None;
        }
        let step = 1.0 / f64::from(Tide::RATE);
        let since = now - *h.flowed.get_or_insert(now);
        // A clock that wakes a little too early would else double the wait.
        if since >= step * 0.9 {
            h.tide.pass(since.min(1.0) as f32);
            h.flowed = Some(now);
        }
        h.flowed.map(|flowed| flowed + step)
    })
}

/// This computer: an orb of blood that rises when somebody comes.
pub(crate) fn orb(light: Light, size: f32) -> El {
    let look = look();
    HALL.with_borrow(|h| {
        let own = Heart {
            level: &h.level,
            pace: &h.pace,
            tide: &h.tide,
            alive: light != Light::Dark,
        };
        heart(&look, "heart", "Whether somebody is connected", own, size)
    })
}

pub(crate) fn tide() -> Tide {
    HALL.with_borrow(|h| h.tide.clone())
}

pub(crate) fn ink() -> Color {
    look().theme.ink
}

pub(crate) fn soft() -> Color {
    look().theme.ink_soft
}

/// A button with words.
pub(crate) fn button<M>(
    key: impl ToString,
    label: impl Into<String>,
    kind: Kind,
    act: impl IntoPressHandler<M>,
) -> El {
    Button::new(&look(), kind, key.to_string(), label).on_press(act)
}

/// A button for a row or a bar, with a sign before its words. `on` while what it does holds.
pub(crate) fn small<M>(
    key: impl ToString,
    sign: Sign,
    label: impl Into<String>,
    on: bool,
    act: impl IntoPressHandler<M>,
) -> El {
    Button::plain(&look(), key.to_string(), label)
        .with(sign)
        .small()
        .on(on)
        .on_press(act)
}

/// A sign alone. Its tooltip says `label`.
pub(crate) fn sign_button<M>(
    key: impl ToString,
    sign: Sign,
    label: impl Into<String>,
    act: impl IntoPressHandler<M>,
) -> El {
    Button::sign(&look(), key.to_string(), sign, label).on_press(act)
}

/// The heading of a card.
pub(crate) fn heading(words: impl AsRef<str>) -> El {
    widgets::heading(&look(), words.as_ref())
}

/// A panel of slate in a thin frame.
pub(crate) fn card() -> El {
    backed(&look(), col().padding(26.0).gap(14.0))
}

/// Something is going on, and nobody can say how long.
pub(crate) fn turning(words: String) -> El {
    let look = look();
    widgets::beside(12.0)
        .w_full()
        .child(widgets::spinner(&look, 18.0, look.theme.blood_ink))
        .child(crate::view::line(words).w(0.0).grow(1.0))
}
