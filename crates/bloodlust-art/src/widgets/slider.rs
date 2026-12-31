//! A value on a line.

use std::rc::Rc;

use rune::{Color, El, GridTrack, Phase, Tx};

use super::held::glass;
use super::{CONTROL, focus};
use crate::forged::{Forged, forged};
use crate::outline::{Edge, Plate, glow, shown};
use crate::theme::Look;

/// The band it is held by, and what the rail ends in.
const THUMB: Forged = forged!("kit-thumb", 20.0, 30.0);
const END: Forged = forged!("kit-end", 16.0, 18.0);
const STONE: f32 = 20.0;
const TRACK: f32 = 8.0;

/// Where a value lies on the line, and what value lies at a place.
#[derive(Clone, Copy, Debug)]
struct Line {
    range: [f64; 2],
    step: f64,
    /// Small values have more room than large ones, as for a speed.
    steep: bool,
}

impl Line {
    fn share(self, value: f64) -> f64 {
        let [least, most] = self.range;
        let share = ((value - least) / (most - least)).clamp(0.0, 1.0);
        if self.steep { share.cbrt() } else { share }
    }

    fn value(self, share: f64) -> f64 {
        let [least, most] = self.range;
        let share = share.clamp(0.0, 1.0);
        let share = if self.steep { share.powi(3) } else { share };
        let value = least + share * (most - least);
        ((value / self.step).round() * self.step).clamp(least, most)
    }
}

/// A slider on its way to being an element.
#[must_use = "it is no element yet"]
#[derive(Clone, Debug)]
pub struct Slider<'a> {
    look: &'a Look,
    key: String,
    label: String,
    value: f64,
    line: Line,
    drained: bool,
}

impl<'a> Slider<'a> {
    pub fn new(
        look: &'a Look,
        key: impl Into<String>,
        label: impl Into<String>,
        value: f64,
        range: [f64; 2],
    ) -> Self {
        let line = Line {
            range,
            step: 1.0,
            steep: false,
        };
        Self {
            look,
            key: key.into(),
            label: label.into(),
            value,
            line,
            drained: false,
        }
    }

    /// Values lie this far apart.
    pub fn step(mut self, step: f64) -> Self {
        self.line.step = step;
        self
    }

    /// Small values get more room than large ones: for limits of speed.
    pub fn steep(mut self) -> Self {
        self.line.steep = true;
        self
    }

    /// Its value does not hold now: there is no blood in the rail. It can still be moved.
    pub fn drained(mut self, drained: bool) -> Self {
        self.drained = drained;
        self
    }

    /// The slider over all the width it is given. `change` gets the value and whether the stone was
    /// let go.
    pub fn on_change<S: 'static>(
        self,
        change: impl Fn(&mut S, f64, bool, &mut Tx) + 'static,
    ) -> El {
        let look = self.look;
        let theme = &look.theme;
        let change = Rc::new(change);
        #[expect(clippy::cast_possible_truncation, reason = "a share of a line")]
        let share = self.line.share(self.value) as f32;
        let (line, value) = (self.line, self.value);
        let Line { range, step, .. } = line;
        let top = (CONTROL - TRACK) * 0.5;
        // As dark as a well, in every theme.
        let bed = theme.metal[0].mix(Color::BLACK, 0.7);
        let track = Plate::new(Edge::Cut(2.0), bed, theme.line);
        let end = |left: Option<f32>, right: Option<f32>, turn: f32| {
            let top = Some((CONTROL - END.size[1]) * 0.5);
            END.whole(look).pin(left, top, right, None).rotate(turn)
        };
        let slider = rune::el()
            .key(self.key.clone())
            .w_full()
            .min_w(80.0)
            .h(CONTROL)
            .shrink()
            .grid_columns(&[
                GridTrack::new(0.0, share * 2.0),
                GridTrack::fixed(STONE),
                GridTrack::new(0.0, (1.0 - share) * 2.0),
            ])
            .child(track.under(
                look,
                rune::el().grid_place(0, 3, 0, 1).h(TRACK).mt(top).mx(8.0),
            ))
            .child({
                let own = rune::el()
                    .grid_place(0, 2, 0, 1)
                    .h(TRACK - 2.0)
                    .mt(top + 1.0);
                let light = glow(theme.blood_bright, 0.8, [0.5, 1.1], [0.7, 1.0]);
                let own = own.ml(9.0).mr(STONE * 0.5);
                shown(
                    own.child(glass(look, TRACK - 2.0).child(light)),
                    !self.drained,
                )
            })
            .child(end(Some(0.0), None, 0.0))
            .child(end(None, Some(0.0), std::f32::consts::PI))
            .child(
                THUMB
                    .whole(look)
                    .grid_place(1, 1, 0, 1)
                    .mt((CONTROL - THUMB.size[1]) * 0.5)
                    .brightness(if self.drained { 0.6 } else { 1.0 }),
            );
        let (dragged, stepped, told) = (Rc::clone(&change), Rc::clone(&change), change);
        focus(look, slider)
            .role("slider")
            .label(self.label)
            .range_value(value, range[0], range[1])
            .range_step(step)
            .hover_brightness(1.12)
            .on_drag(move |state: &mut S, drag, tx| {
                let room = (drag.w - STONE).max(1.0);
                let share = f64::from((drag.x - STONE * 0.5) / room);
                dragged(state, line.value(share), drag.phase == Phase::Up, tx);
            })
            .on_step(move |state: &mut S, steps, tx| {
                let next = (value + f64::from(steps) * step).clamp(range[0], range[1]);
                stepped(state, next, true, tx);
            })
            .on_set_value(move |state: &mut S, value, tx| {
                told(state, value.clamp(range[0], range[1]), true, tx);
            })
    }
}
