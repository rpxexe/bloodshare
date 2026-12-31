//! The night dial: a day of 24 hours with its moon and its sun, and the part of it in which a
//! queue may run.

use std::f32::consts::TAU;
use std::rc::Rc;

use rune::{Color, Drag, El, Phase, Shape, Tx};

use crate::forged::{Forged, forged};
use crate::outline::{over_all, ring};
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;
use crate::widgets::{focus, uncut};

/// Minutes of a day, and the step of a hand.
pub const DAY: u16 = 1440;
const STEP: u16 = 5;

/// The angle of a minute, clockwise from the top. Midnight is at the top.
fn angle(minute: u16) -> f32 {
    f32::from(minute % DAY) / f32::from(DAY) * TAU
}

/// The minute at an angle, on the step of a hand.
fn minute(angle: f32) -> u16 {
    let steps = f32::from(DAY / STEP);
    let turn = (angle / TAU).rem_euclid(1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "from 0 to the steps of a day"
    )]
    let step = (turn * steps).round() as u16;
    (step * STEP) % DAY
}

const RING: Forged = forged!("dial-ring", 240.0, 240.0);
/// What each hand is: a dome of glass in a ring, with a sign on it.
const HAND: Forged = forged!("kit-day", 40.0, 40.0);

/// Where the stones lie, and where the hours are written, in shares of half the dial.
const STONES: [f32; 2] = [88.0 / 120.0, 108.0 / 120.0];
const HOURS: f32 = 70.0 / 120.0;

/// The dial, `size` points high and wide: a ring with a stone for each half hour, midnight at the
/// top. Between the two hands the stones are lit; the moon begins and the sun ends. `change` gets
/// the minutes it begins and ends at, and whether the hand was let go. With `None` it is off: all
/// stones are dark, and nothing can be turned.
pub fn dial<S: 'static>(
    look: &Look,
    key: &str,
    label: &str,
    hands: impl Into<Option<[u16; 2]>>,
    size: f32,
    change: impl Fn(&mut S, [u16; 2], bool, &mut Tx) + 'static,
) -> El {
    let hands = hands.into();
    let middle = size * 0.5;
    let whole = rune::el()
        .key(key.to_owned())
        .size(size, size)
        .shrink_by(0.0)
        .child(light(look, hands))
        .child(RING.el(look, size).absolute(0.0, 0.0))
        .children([0_u16, 6, 12, 18].map(|hour| written(look, hour, middle)));
    let Some([from, until]) = hands else {
        return whole.role("img").label(label.to_owned());
    };
    let change = Rc::new(change);
    let hands = [
        Hand {
            at: from,
            ends: false,
        },
        Hand {
            at: until,
            ends: true,
        },
    ];
    let next = move |ends: bool, now: u16| if ends { [from, now] } else { [now, until] };
    let turned = Rc::clone(&change);
    whole
        .role("group")
        .label(label.to_owned())
        .on_drag(move |state: &mut S, drag, tx| {
            let start = [drag.x - middle, drag.y - middle];
            let (ends, now) = turn(drag, start, || nearer(hands, start));
            turned(state, next(ends, now), drag.phase == Phase::Up, tx);
        })
        .children(hands.map(|own| {
            let (turned, stepped) = (Rc::clone(&change), Rc::clone(&change));
            own.el(look, key, label, middle)
                .on_drag(move |state: &mut S, drag, tx| {
                    // It is held where it was taken, and does not jump under the pointer.
                    let (ends, now) = turn(drag, own.place(middle), || own);
                    turned(state, next(ends, now), drag.phase == Phase::Up, tx);
                })
                .touch_drags_at_once()
                .on_step(move |state: &mut S, steps, tx| {
                    let at = i32::from(own.at) + steps * i32::from(STEP);
                    let now = u16::try_from(at.rem_euclid(i32::from(DAY))).unwrap_or(0);
                    stepped(state, next(own.ends, now), true, tx);
                })
        }))
}

/// Which hand a drag turns, and to which minute. `start` is where the way of the pointer begins,
/// seen from the middle, and `held` the hand it takes; both count only when it goes down. A drag
/// that is broken off brings the hand back.
fn turn(drag: &mut Drag, start: [f32; 2], held: impl FnOnce() -> Hand) -> (bool, u16) {
    if drag.phase == Phase::Down {
        let held = held();
        let which = if held.ends { 1.0 } else { 0.0 };
        drag.data_rect = [start[0], start[1], which, f32::from(held.at)];
    }
    let [x, y, which, before] = drag.data_rect;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a minute of the day, put there above"
    )]
    let before = before as u16;
    let now = minute((x + drag.dx).atan2(-(y + drag.dy)));
    // A time that was written can lie between two steps. A hand that is only touched keeps it.
    let now = if drag.cancelled || now == minute(angle(before)) {
        before
    } else {
        now
    };
    (which > 0.5, now)
}

/// The hand that lies nearer to a place, seen from the middle.
fn nearer([one, other]: [Hand; 2], [x, y]: [f32; 2]) -> Hand {
    let at = x.atan2(-y);
    let far = |hand: Hand| {
        let turn = (angle(hand.at) - at).rem_euclid(TAU);
        turn.min(TAU - turn)
    };
    if far(one) <= far(other) { one } else { other }
}

/// What shines through the stones: blood in the part of the day between the hands.
fn light(look: &Look, hands: Option<[u16; 2]>) -> El {
    let theme = &look.theme;
    let dead = Color::BLACK.mix(theme.metal[1], 0.34);
    let lit = theme.blood_bright;
    over_all(rune::el())
        .inert()
        .shape_with(move |[wide, _], _| {
            let middle = wide * 0.5;
            let stones = STONES.map(|far| far * middle);
            let band = |shape: Shape, from: f32, until: f32, color: Color| {
                shape.fill_path(&ring(middle, stones, from, until), color)
            };
            let shape = band(Shape::new(), 0.0, TAU, dead);
            match hands {
                Some([from, until]) => {
                    let end = angle(from) + f32::from(length([from, until])) / f32::from(DAY) * TAU;
                    band(shape, angle(from), end, lit)
                }
                None => shape,
            }
        })
}

/// How many minutes lie between the hands. Two hands at the same place mean all of the day.
fn length([from, until]: [u16; 2]) -> u16 {
    match (until % DAY + DAY - from % DAY) % DAY {
        0 => DAY,
        some => some,
    }
}

/// An hour, written inside the ring.
fn written(look: &Look, hour: u16, middle: f32) -> El {
    const ROOM: f32 = 24.0;
    let (sin, cos) = angle(hour * 60).sin_cos();
    let far = middle * HOURS;
    rune::row()
        .absolute(
            middle + sin * far - ROOM * 0.5,
            middle - cos * far - ROOM * 0.5,
        )
        .size(ROOM, ROOM)
        .center()
        .inert()
        .a11y_hidden()
        .child(uncut(hour.to_string(), type_::META, look.theme.ink_faint))
}

/// One of the two hands.
#[derive(Clone, Copy, Debug)]
struct Hand {
    at: u16,
    ends: bool,
}

impl Hand {
    /// Where it stands, seen from the middle of a dial.
    fn place(self, middle: f32) -> [f32; 2] {
        let (sin, cos) = angle(self.at).sin_cos();
        let far = middle * (STONES[0] + STONES[1]) * 0.5;
        [sin * far, -cos * far]
    }

    fn el(self, look: &Look, key: &str, label: &str, middle: f32) -> El {
        const WIDE: f32 = 32.0;
        let [x, y] = self.place(middle);
        let (own, name, which) = if self.ends {
            (Sign::Sun, "ends", "until")
        } else {
            (Sign::Moon, "begins", "from")
        };
        let hand = rune::row()
            .key(format!("{key}/{which}"))
            .absolute(middle + x - WIDE * 0.5, middle + y - WIDE * 0.5)
            .size(WIDE, WIDE)
            .center()
            .radius(WIDE * 0.5);
        focus(look, hand)
            .focus_ring_radius(WIDE * 0.5 + 2.0)
            .role("slider")
            .label(format!("{label}, {name}"))
            .range_value(f64::from(self.at), 0.0, f64::from(DAY - STEP))
            .range_step(f64::from(STEP))
            .a11y_value(format!("{:02}:{:02}", self.at / 60, self.at % 60))
            .child(HAND.el(look, WIDE).absolute(0.0, 0.0))
            .child(sign(own, WIDE * 0.5, look.theme.on_blood))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_is_found_again_at_its_angle() {
        for step in 0..DAY / STEP {
            let own = step * STEP;
            assert_eq!(minute(angle(own)), own);
            assert_eq!(minute(angle(own) - TAU), own);
        }
    }

    #[test]
    fn the_nearer_hand_is_taken_also_over_midnight() {
        let hands = [(1380, false), (420, true)].map(|(at, ends)| Hand { at, ends });
        for own in hands {
            assert_eq!(nearer(hands, own.place(100.0)).at, own.at);
        }
        let past_midnight = Hand { at: 60, ends: true };
        assert_eq!(nearer(hands, past_midnight.place(100.0)).at, 1380);
    }

    #[test]
    fn two_hands_at_one_place_mean_all_of_the_day() {
        assert_eq!(length([600, 600]), DAY);
        assert_eq!(length([1380, 420]), 480);
        for from in (0..DAY).step_by(35) {
            for until in (0..DAY).step_by(55) {
                let own = length([from, until]);
                assert!(own > 0 && own <= DAY);
                assert_eq!((from + own) % DAY, until);
            }
        }
    }
}
