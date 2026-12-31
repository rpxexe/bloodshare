//! The frame of a window: a beam with a sunk red band for its name, corners, sides and a thin
//! foot, and the marble inside.

use rune::El;

use crate::forged::{Cut, Forged, forged};
use crate::outline::over_all;
use crate::theme::Look;
use crate::type_;

/// What the frame takes at the top of a window, in points: the page begins under it.
pub const TOP: f32 = 48.0;
/// What it takes at both sides.
pub const SIDE: f32 = 16.0;
/// What it takes at the foot.
pub const FOOT: f32 = 14.0;
/// The middle of the beam, from the top: what stands on it is centred there.
const BEAM: f32 = 28.0;

const CREST: Forged = forged!("frame-crest", 268.0, 52.0);
const BAR: Forged = forged!("frame-beam", 200.0, 30.0, Across);
const TOP_LEFT: Forged = forged!("frame-top-left", 74.0, 90.0);
const TOP_RIGHT: Forged = forged!("frame-top-right", 74.0, 90.0);
const PLAIN_LEFT: Forged = forged!("frame-plain-left", 40.0, 90.0);
const PLAIN_RIGHT: Forged = forged!("frame-plain-right", 40.0, 90.0);
const PLATE: Cut = Cut {
    whole: forged!("frame-plate", 100.0, 30.0),
    corner: [12.0, 15.0],
    filled: true,
};
const LEFT: Forged = forged!("frame-side-left", 10.0, 200.0, Down);
const RIGHT: Forged = forged!("frame-side-right", 10.0, 200.0, Down);
const LOW: Forged = forged!("frame-foot", 200.0, 6.0, Across);
const LOW_LEFT: Forged = forged!("frame-bottom-left", 50.0, 50.0);
const LOW_RIGHT: Forged = forged!("frame-bottom-right", 50.0, 50.0);

/// The frame around a whole window, over its page and not in the way of a pointer. `name` stands
/// in the red band. Without `sides` there is only the beam, for a window that fills the display or
/// is narrow. `buttons` is how much room the buttons of the window take at the left and at the
/// right end of the beam: where there are some, the corner is plain and a sunk plate carries them.
pub fn frame(look: &Look, name: &str, sides: bool, buttons: [f32; 2]) -> El {
    // The side stands this far from the edge of the window, and the foot this far from its own.
    const APART: f32 = 3.0;
    const UNDER: f32 = 5.0;
    // Its pattern is even about its middle, and so is the beam about the middle of the window.
    let period = BAR.size[0] * 2.0;
    let wide = (look.width / period * 0.5).ceil() * period * 2.0;
    let beam = rune::el()
        .absolute((look.width - wide) * 0.5, BEAM - BAR.size[1] * 0.5)
        .size(wide, BAR.size[1])
        .child(BAR.tiled(look));
    let side = |own: Forged, left: Option<f32>, right: Option<f32>| {
        rune::el()
            .pin(left, Some(BEAM), right, Some(FOOT))
            .w(own.size[0])
            .child(own.tiled(look))
    };
    let foot = rune::el()
        .pin(Some(FOOT), None, Some(FOOT), Some(UNDER))
        .h(LOW.size[1])
        .child(LOW.tiled(look));
    let words = rune::row()
        .pin(Some(0.0), Some(BEAM - 10.0), Some(0.0), None)
        .h(20.0)
        .center()
        .child(
            rune::text(name.to_owned())
                .font(type_::PLATE)
                .color(look.theme.on_blood),
        );
    let [left, right] = buttons;
    let corner = |own: Forged, plain: Forged, room: f32| {
        if room > 0.0 {
            plain.whole(look)
        } else {
            own.whole(look)
        }
    };
    let own = over_all(rune::el()).inert().clip_soft(0.0).child(beam);
    let own = if sides {
        own.child(side(LEFT, Some(APART), None))
            .child(side(RIGHT, None, Some(APART)))
            .child(foot)
            .child(corner(TOP_LEFT, PLAIN_LEFT, left).pin(Some(0.0), Some(0.0), None, None))
            .child(corner(TOP_RIGHT, PLAIN_RIGHT, right).pin(None, Some(0.0), Some(0.0), None))
            .child(LOW_LEFT.whole(look).pin(Some(0.0), None, None, Some(0.0)))
            .child(LOW_RIGHT.whole(look).pin(None, None, Some(0.0), Some(0.0)))
    } else {
        own
    };
    // The plate stands clear of the clasp at the corner.
    let edge = if sides { 14.0 } else { 2.0 };
    let plate = |room: f32| {
        (room > 0.0).then(|| {
            rune::el()
                .size(
                    (room - edge).max(PLATE.corner[0] * 2.0),
                    PLATE.whole.size[1],
                )
                .child(PLATE.around(look, 1.0))
        })
    };
    let top = Some(BEAM - PLATE.whole.size[1] * 0.5);
    let own = own
        .children(plate(left).map(|own| own.pin(Some(edge), top, None, None)))
        .children(plate(right).map(|own| own.pin(None, top, Some(edge), None)));
    let crest = over_all(rune::row())
        .justify_center()
        .items_start()
        .child(CREST.whole(look));
    own.child(crest).child(words)
}
