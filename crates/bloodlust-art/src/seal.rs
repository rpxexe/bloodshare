//! The seal on what is finished: a crescent and a red stone in an openwork ring of silver.

use rune::{Beat, Easing, El, LoopSpec, Sequence};

use crate::bats::bats;
use crate::forged::{Forged, forged};
use crate::outline::{glow, over_all};
use crate::theme::Look;

const SEAL: Forged = forged!("seal", 120.0, 120.0);
/// How wide the dark enamel behind the openwork is, as a share of it: nothing shows through.
const BED: f32 = 0.88;

/// It comes down with a little turn, gives, and lies still.
static PRESS: [Beat; 3] = [
    Beat::new(0.0).opacity(0.0).scale(1.7).rotate(-0.3),
    Beat::new(0.2)
        .scale(0.92)
        .rotate(0.03)
        .easing(Easing::EASE_IN),
    Beat::new(0.42).easing(Easing::EASE_OUT),
];

/// The seal, `size` points high and wide. With `fresh` it is pressed down as it appears, once for
/// each key, and a few bats scatter from it. With a calm motion it is only there.
pub fn seal(look: &Look, key: &str, size: f32, fresh: bool) -> El {
    let theme = &look.theme;
    let enamel = rune::el()
        .size(size * BED, size * BED)
        .radius(size)
        .clip_rounded(size)
        .fill(theme.metal[0].mix(theme.blood_deep, 0.3))
        .child(glow(theme.blood, 0.7, [0.62, 0.7], [0.6, 0.6]));
    let own = rune::el()
        .size(size, size)
        .child(over_all(rune::row()).center().child(enamel))
        .child(SEAL.el(look, size).absolute(0.0, 0.0));
    let whole = rune::el().key(key.to_owned()).size(size, size).inert();
    if fresh && look.motion.is_alive() {
        let press = LoopSpec::sequence(Sequence::new(&PRESS));
        whole.child(bats(look)).child(own.looping(press))
    } else {
        whole.child(own)
    }
}
