//! A few bats that scatter when something is finished.

use rune::{Beat, Easing, El, LoopSpec, Sequence};

use crate::outline::over_all;
use crate::sign::{Sign, sign};
use crate::theme::Look;

/// How long the seal is on its way down before they fly.
const AFTER: f64 = 0.2;

/// How large each of them is in points, and how it flies. The last is gone within a second. None
/// goes further to the right than a row has room for before its name begins.
static FLIGHTS: [(f32, [Beat; 4]); 4] = [
    (15.0, flight([-30.0, -34.0], [-74.0, -58.0], 0.66)),
    (18.0, flight([-8.0, -46.0], [-22.0, -92.0], 0.76)),
    (13.0, flight([14.0, -44.0], [30.0, -84.0], 0.70)),
    (16.0, flight([30.0, -28.0], [40.0, -62.0], 0.62)),
];

/// A way from the middle over `by` to `end`, points to the right and down, that takes `time`
/// seconds. It leans into its turn, and is gone at its end.
const fn flight(by: [f32; 2], end: [f32; 2], time: f64) -> [Beat; 4] {
    let lean = if end[0] < 0.0 { -0.3 } else { 0.3 };
    [
        Beat::new(0.0).opacity(0.0).scale(0.3),
        Beat::new(time * 0.18)
            .scale(0.8)
            .translate(by[0] * 0.5, by[1] * 0.6)
            .rotate(lean)
            .easing(Easing::EASE_OUT),
        Beat::new(time * 0.5)
            .translate(by[0], by[1])
            .rotate(-lean * 0.6)
            .easing(Easing::LINEAR),
        Beat::new(time)
            .opacity(0.0)
            .scale(0.7)
            .translate(end[0], end[1])
            .rotate(lean)
            .easing(Easing::EASE_OUT),
    ]
}

/// Bats that fly up from the middle of what they are put in, once, and are gone.
pub(crate) fn bats(look: &Look) -> El {
    let ink = look.theme.metal[3];
    let bats = FLIGHTS.iter().map(|(size, way)| {
        let flight = LoopSpec::sequence(Sequence::new(way).delay(AFTER));
        let bat = rune::el().size(*size, *size).looping(flight);
        over_all(rune::row())
            .center()
            .child(bat.child(sign(Sign::Bat, *size, ink)))
    });
    over_all(rune::el()).inert().a11y_hidden().children(bats)
}
