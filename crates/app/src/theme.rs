//! The look of `docs/PLAN.md`: worked bronze and red glass in a hall of dark stone. The pictures
//! are made by `art/make.py`; everything that has to follow a size or a state is drawn here.

use crate::view::{ink, panel, red, soft, sunk};
use crate::{Place, State};
use bloodshare_host::load_png;
use rune::{Color, Current, Cx, El, Family, LineCap, Pixels, Shape, TextStyle, col, el, row, text};
use std::sync::LazyLock;

/// All three families are under the SIL Open Font License, which lies beside them.
pub(crate) const FONTS: &[&[u8]] = &[
    include_bytes!("../fonts/AlegreyaSans-Regular.ttf"),
    include_bytes!("../fonts/AlegreyaSans-Bold.ttf"),
    include_bytes!("../fonts/Alegreya.ttf"),
    include_bytes!("../fonts/GrenzeGotisch.ttf"),
];
pub(crate) const FAMILIES: (&str, &str) = ("Alegreya Sans", "ui-monospace");
const SERIF: Family = Family::Named("Alegreya");

const NAME: TextStyle = TextStyle::new(25.0, 600.0).family(Family::Named("Grenze Gotisch"));
pub(crate) const TITLE: TextStyle = TextStyle::new(30.0, 700.0).family(SERIF);
/// Figures of one height: IDs and keys have to be read out without mistakes.
const FIGURES: &str = "'lnum' 1";
/// For an ID or an address.
pub(crate) const NUMBER: TextStyle = TextStyle::new(38.0, 700.0).features(FIGURES);
pub(crate) const HEAD: TextStyle = TextStyle::new(19.0, 700.0).family(SERIF);
pub(crate) const BODY: TextStyle = TextStyle::new(16.0, 400.0).features(FIGURES);
const SMALL: TextStyle = TextStyle::new(14.0, 400.0);

/// How high the beam across the top of the window is.
pub(crate) const BEAM: f32 = 44.0;

pub(crate) fn bronze() -> Color {
    Color::srgb(0x8A663C)
}
fn dim_bronze() -> Color {
    Color::srgb(0x5E432A)
}
pub(crate) fn gold() -> Color {
    Color::srgb(0xDDBB84)
}

macro_rules! pictures {
    ($($name:literal)*) => {
        [$(($name, include_bytes!(concat!("../art/", $name, ".png")).as_slice())),*]
    };
}

type Pictures = Vec<(&'static str, Pixels)>;

/// Read once, on a thread of its own, as reading them sets up COM in another way than windows need.
static PICTURES: LazyLock<Pictures> = LazyLock::new(|| {
    let read = || -> Pictures {
        let all = pictures!("ground" "beam" "plate" "mirror" "glass-dark" "glass-stir" "glass-lit"
            "red-left" "red-middle" "red-right" "dark-left" "dark-middle" "dark-right"
            "corner-nw" "corner-ne" "corner-sw" "corner-se" "seal" "thorn-left" "thorn-right");
        all.into_iter()
            .map(|(name, png)| {
                let (w, h, rgba) = load_png(png).expect("the pictures are part of the program");
                (name, Pixels::from_rgba(w, h, rgba))
            })
            .collect()
    };
    std::thread::spawn(read)
        .join()
        .expect("the pictures are read")
});

fn picture(name: &str) -> &'static Pixels {
    let found = PICTURES.iter().find(|p| p.0 == name);
    &found.expect("every name is in the list").1
}

/// A picture at its own size: two pixels to a point.
fn shown(name: &str) -> El {
    let pixels = picture(name);
    let (w, h) = pixels.size();
    el().size(w as f32 / 2.0, h as f32 / 2.0)
        .pixels(pixels)
        .a11y_hidden()
}

/// The dark stone behind everything.
pub(crate) fn stone(all: El) -> El {
    all.pixels_tile(picture("ground"), [512.0, 512.0])
}

/// The beam that takes the place of the window's title bar. Windows adds its buttons.
pub(crate) fn beam() -> El {
    el().key("beam")
        .w_full()
        .h(BEAM)
        .pixels_tile(picture("beam"), [8.0, 44.0])
        .window_drag()
}

/// The name in the middle of the beam. It hangs a little below it.
pub(crate) fn plate(width: f32) -> El {
    let (w, h) = (372.0, 62.0);
    shown("plate")
        .absolute(((width - w) / 2.0).round(), -6.0)
        .inert()
        .child(
            row()
                .absolute(0.0, 13.0)
                .size(w, h - 26.0)
                .center()
                .child(text("Bloodshare").font(NAME).color(ink())),
        )
}

/// Three slices, of which the middle one is stretched.
pub(crate) fn enamel(button: El, lit: bool) -> El {
    let kind = if lit { "red" } else { "dark" };
    let part = |side: &str| {
        el().pixels(picture(&format!("{kind}-{side}")))
            .a11y_hidden()
    };
    let (edge, end) = (Some(0.0), 20.0);
    button
        .child(part("left").w(end).pin(edge, edge, None, edge))
        .child(part("middle").pin(Some(end), edge, Some(end), edge))
        .child(part("right").w(end).pin(None, edge, edge, edge))
}

/// A dark pane in a bronze frame.
pub(crate) fn frame(pane: El) -> El {
    // Laid from the inside of the border, and out over it.
    let (out, none) = (Some(-2.0), None);
    pane.radius(7.0)
        .fill(panel().alpha(0.86))
        .border_gradient(1.0, bronze(), dim_bronze())
        .child(shown("corner-nw").pin(out, out, none, none))
        .child(shown("corner-ne").pin(none, out, out, none))
        .child(shown("corner-sw").pin(out, none, none, out))
        .child(shown("corner-se").pin(none, none, out, out))
}

pub(crate) fn seal() -> El {
    // The screen of a computer.
    let screen = Shape::new()
        .stroke_svg("M15.5 17.5 H32.5 V28.5 H15.5 Z", 2.0, LineCap::Butt, ink())
        .stroke_svg("M24 28.5 V32 M19.5 32.5 H28.5", 2.0, LineCap::Butt, ink());
    shown("seal").child(el().absolute(0.0, 0.0).size(48.0, 48.0).shape(screen))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Light {
    Dark,
    /// Somebody asks to come in.
    Stirs,
    /// Somebody is in.
    Lit,
}

/// This computer: a mirror in which the red light wakes when a guest is there.
pub(crate) fn mirror(light: Light) -> El {
    let glass = match light {
        Light::Dark => "glass-dark",
        Light::Stirs => "glass-stir",
        Light::Lit => "glass-lit",
    };
    // Each glass is an element of its own, so the change fades, and briefly under reduced motion.
    el().size(200.0, 200.0)
        .a11y_hidden()
        .child(shown(glass).key(glass).absolute(41.0, 47.0))
        .child(shown("mirror").absolute(0.0, 0.0))
}

/// The heading of a card.
pub(crate) fn heading(words: impl Into<String>) -> El {
    text(words.into()).font(HEAD).color(ink())
}

/// Where one can go in this window: its names, and the lines of its sign on 24 by 24 points.
const PLACES: [(Place, &str, &str, &str); 3] = [
    (
        Place::Gate,
        "The Gate",
        "Connect",
        "M4 21 V12 C4 7 8 4 12 2 C16 4 20 7 20 12 V21 Z M8.5 21 V14 C8.5 11.5 10 10 12 8.5 \
         C14 10 15.5 11.5 15.5 14 V21",
    ),
    (
        Place::Wards,
        "The Wards",
        "Who may come in",
        "M12 2.5 L20 5.5 V11 C20 16 17 19.5 12 21.8 C7 19.5 4 16 4 11 V5.5 Z M12 8 V12.5 M12 15 V16.6",
    ),
    (
        Place::Keep,
        "The Keep",
        "Server and setup",
        "M4 21.5 V3 H7.5 V6 H10.3 V3 H13.7 V6 H16.5 V3 H20 V21.5 Z M4 11 H20 M9.5 21.5 V17 \
         C9.5 15.5 10.8 14.6 12 13.8 C13.2 14.6 14.5 15.5 14.5 17 V21.5",
    ),
];

/// The way through the window, and at its foot whether others can reach this computer.
pub(crate) fn side(s: &State, narrow: bool) -> El {
    let mut all = col()
        .key("ways")
        .w(if narrow { 64.0 } else { 216.0 })
        .h_full()
        .pt(20.0)
        .pb(16.0)
        .gap(6.0);
    for (place, name, about, sign) in PLACES {
        let here = s.page.place == place;
        let color = if here { ink() } else { soft() };
        let sign = Shape::new().stroke_svg(sign, 1.8, LineCap::Round, color);
        let glow = [
            (0.0, red()),
            (0.45, red().alpha(0.55)),
            (1.0, red().alpha(0.0)),
        ];
        let way = row()
            .key(name)
            .role("button")
            .label(format!("{name}: {about}"))
            .focusable(true)
            // Inside, as the window ends beside it.
            .focus_ring(2.0, -2.0, gold())
            .w_full()
            .h(50.0)
            .pl(20.0)
            .gap(14.0)
            .center_y()
            .hover(Color::WHITE.alpha(0.05))
            .child(el().size(24.0, 24.0).shape(sign))
            .children((!narrow).then(|| {
                col()
                    .child(text(name).font(HEAD.lh(21.0)).color(ink()))
                    .child(text(about).font(SMALL.lh(16.0)).color(color))
            }))
            .on_press(move |s: &mut State| s.go(place));
        all = all.child(if here {
            way.current(Current::Page)
                .linear_gradient(std::f32::consts::FRAC_PI_2, glow)
        } else {
            way
        });
    }
    if narrow {
        return all;
    }
    let (state, about) = match &s.server {
        None => ("No server", "Reached in this network only"),
        Some(server) if server.id.is_ok() => ("Connected", server.address.host.as_str()),
        Some(server) => ("Not connected", server.address.host.as_str()),
    };
    all.child(el().grow(1.0))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center()
                .child(shown("thorn-left"))
                .child(
                    text("SERVER")
                        .font(TextStyle::new(12.0, 700.0).tracking(1.5))
                        .color(soft()),
                )
                .child(shown("thorn-right")),
        )
        .child(
            col()
                .w_full()
                .px(20.0)
                .child(text(state).font(HEAD).color(ink()))
                .child(
                    text(about.to_owned())
                        .font(SMALL)
                        .color(soft())
                        .max_lines(1),
                ),
        )
}

/// What holds for the whole window.
pub(crate) fn set(cx: &mut Cx<State>) {
    cx.focus_ring(2.0, 2.0, gold());
    cx.caption_color(ink());
}

/// A field to write in.
pub(crate) fn well(field: El) -> El {
    field
        .radius(6.0)
        .fill(sunk())
        .border_gradient(1.0, dim_bronze(), bronze())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_can_be_read() {
        assert_eq!(picture("mirror").size(), (400, 400));
        assert_eq!(picture("ground").size(), (1024, 1024));
    }

    /// WCAG 2 AA asks for 4.5.
    #[test]
    fn text_can_be_read_on_every_ground() {
        let light = |c: Color| {
            let [r, g, b, _] = c.premul(1.0);
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        for (words, ground) in [
            (ink(), red()),
            (ink(), sunk()),
            (soft(), panel()),
            (soft(), sunk()),
        ] {
            let ratio = (light(words) + 0.05) / (light(ground) + 0.05);
            assert!(ratio >= 4.5, "{words:?} on {ground:?}: {ratio}");
        }
    }
}
