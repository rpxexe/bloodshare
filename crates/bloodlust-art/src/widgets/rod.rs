//! What a row of queues hangs from: a rod of twisted iron, and a pennant with a stone at its foot
//! for each of them.

use rune::El;

use crate::forged::{Forged, forged};
use crate::sign::{Sign, sign};
use crate::theme::Look;

const MIDDLE: Forged = forged!("rod", 60.0, 24.0);
const END: Forged = forged!("rod-end", 34.0, 24.0);
const DARK: Forged = forged!("pennant", 48.0, 64.0);
const LIT: Forged = forged!("pennant-lit", 48.0, 64.0);

/// `hung`, a row that begins with pennants, on a rod as wide as there is room.
pub fn rod(look: &Look, hung: El) -> El {
    let [wide, high] = END.size;
    let iron = rune::row()
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(high)
        .inert()
        .child(END.whole(look).scale_xy(-1.0, 1.0))
        .child(rune::el().grow(1.0).h(high).child(MIDDLE.tiled(look)))
        .child(END.whole(look));
    // The hooks of the pennants go around the rod.
    rune::col()
        .w_full()
        .child(iron)
        .child(hung.px(wide).pt(high * 0.5 - 3.0))
}

/// A pennant of dark cloth with a sign on it, 48 points wide and 64 high. Its stone is lit while
/// what it stands for runs.
pub fn pennant(look: &Look, own: Sign, lit: bool) -> El {
    let theme = &look.theme;
    let ink = if lit { theme.on_blood } else { theme.metal[3] };
    let cloth = if lit { LIT } else { DARK };
    cloth
        .whole(look)
        .child(sign(own, 24.0, ink).absolute(12.0, 13.0))
}
