//! The frames of what floats over a page: heavy iron around cracked stone for a dialog, the same
//! in small for a menu.

use rune::{El, SurfaceFit};

use crate::forged::{Cut, Forged, forged};
use crate::outline::over_all;
use crate::theme::Look;

const FRAME: Cut = Cut {
    whole: forged!("dialog-frame", 200.0, 200.0),
    corner: [36.0, 36.0],
    filled: false,
};
const POINT: Forged = forged!("dialog-point", 80.0, 20.0);
/// Red glass in black lead.
pub(super) const GLASS: Forged = forged!("dialog-glass", 240.0, 48.0, Across);
const CREST: Forged = forged!("dialog-crest", 120.0, 58.0);
/// The crest and the foot of the tall panel.
const HEAD: Forged = forged!("shrine-head", 300.0, 120.0);
const BASE: Forged = forged!("shrine-foot", 200.0, 64.0);
const CRACKED: Forged = forged!("ground-cracked", 1200.0, 800.0);
const PARCHMENT: Forged = forged!("ground-parchment", 1200.0, 800.0);

/// `el` in the heavy frame of a dialog, on stone that something red shines through. A `glazed` one
/// has red glass in black lead and a crest along its top.
pub(super) fn framed(look: &Look, el: El, glazed: bool) -> El {
    /// The frame is this thick inside it.
    const IN: f32 = 13.0;
    let theme = &look.theme;
    let stone = stone(look).shadow(18.0, 56.0, theme.shadow);
    let frame = around(look);
    let point = POINT.whole(look);
    let foot = middle(None, Some(-9.0), point.clone().rotate(std::f32::consts::PI));
    let el = el.child(stone);
    if !glazed {
        return el
            .child(frame)
            .child(middle(Some(-9.0), None, point))
            .child(foot);
    }
    el.child(glass(look, IN, 1.0))
        .child(frame)
        .child(foot)
        .child(middle(Some(IN - 9.0), None, CREST.whole(look)))
}

/// The heavy frame, which stands a little out of what it goes around.
fn around(look: &Look) -> El {
    const OUT: Option<f32> = Some(-6.0);
    rune::el()
        .pin(OUT, OUT, OUT, OUT)
        .inert()
        .child(FRAME.around(look, 1.0))
}

/// `own` in the middle of the upper or the lower edge.
fn middle(top: Option<f32>, below: Option<f32>, own: El) -> El {
    rune::row()
        .pin(Some(0.0), top, Some(0.0), below)
        .justify_center()
        .inert()
        .child(own)
}

/// `inside` in the one tall panel that a person sees first: a heavy crest, a foot, and plain sides
/// between them. In a low window it goes without them, so that there is room for what it says.
pub fn shrine(look: &Look, inside: El) -> El {
    /// The least height of a window with a crest, and how far crest and foot stand out.
    const TALL: f32 = 700.0;
    const OVER: f32 = 105.0;
    const UNDER: f32 = 45.0;
    if look.height < TALL {
        return framed(look, rune::col(), false).child(inside);
    }
    let theme = &look.theme;
    let panel = rune::col()
        .child(stone(look).shadow(18.0, 56.0, theme.shadow))
        .child(around(look))
        .child(middle(Some(-OVER), None, HEAD.whole(look)))
        .child(middle(None, Some(-UNDER), BASE.whole(look)))
        .child(inside);
    rune::col().pt(OVER).pb(UNDER).child(panel)
}

/// The ground of what floats: stone that something red shines through, or parchment.
fn stone(look: &Look) -> El {
    let theme = &look.theme;
    let ground = if theme.is_dark() { CRACKED } else { PARCHMENT };
    over_all(rune::el())
        .inert()
        .fill(theme.ledge)
        .pixels_fit(&ground.ground(look, theme.stone), SurfaceFit::Fill)
}

/// The band of red glass at the top of a frame, `inside` its edge and `scale` times its size.
fn glass(look: &Look, inside: f32, scale: f32) -> El {
    // Both halves begin in the middle, so that the lead is even about it.
    let half = || {
        let own = rune::el().grow(1.0).flex_basis(0.0).h_full();
        own.child(GLASS.tiled_at(look, scale))
    };
    let edge = rune::el()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(2.0)
        .fill(look.theme.metal[1]);
    rune::row()
        .pin(Some(inside), Some(inside), Some(inside), None)
        .h(GLASS.size[1] * scale)
        .inert()
        // Where the halves meet on part of a pixel, this is what is seen.
        .fill(look.theme.metal[0])
        .child(half().scale_xy(-1.0, 1.0))
        .child(half())
        .child(edge)
}

/// The iron of a frame alone, `scale` times its size, around all of what it is in.
pub(super) fn iron(look: &Look, scale: f32) -> El {
    over_all(rune::el())
        .inert()
        .child(FRAME.around(look, scale))
}

/// How much room the frame of a menu takes at its top, and at its other sides.
pub(super) const MENU: [f32; 2] = [28.0, 11.0];

/// `el`, a menu, on the same stone in a thin iron frame with a little glass on top.
pub(super) fn menu_frame(look: &Look, el: El) -> El {
    thin(look, el.child(under(look)).child(glass(look, 7.0, 0.36)))
}

/// `el`, a line or two, on that stone in that frame, without the glass.
pub fn plaque(look: &Look, el: El) -> El {
    thin(look, el.child(under(look)))
}

fn under(look: &Look) -> El {
    stone(look).shadow(10.0, 32.0, look.theme.shadow)
}

fn thin(look: &Look, el: El) -> El {
    /// How much smaller its frame is than that of a dialog.
    const SMALL: f32 = 0.55;
    const OUT: Option<f32> = Some(-3.0);
    let iron = rune::el().pin(OUT, OUT, OUT, OUT).inert();
    el.child(iron.child(FRAME.around(look, SMALL)))
}
