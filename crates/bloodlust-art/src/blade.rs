//! The blade of a download: a ring that holds the sign of the file, bound to a bar with a gilded
//! point. The bar fills from the ring to the point.
//!
//! What fills it and what is still empty is the same stone, lit and unlit, with a hard edge
//! between them, so a glance along a list tells how far each one is. What a download is doing
//! changes the stuff in the bar and its form, never only its colour.

use rune::{Color, Easing, El, Live, LoopSpec};

use crate::forged::{Forged, forged};
use crate::outline::{over_all, shown};
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::tide::{Tide, WAY};

/// Three hilts of one mould whose patina lies elsewhere, so that a list does not look stamped.
const HILTS: [Forged; 3] = [
    forged!("blade-hilt-0", 96.0, 64.0),
    forged!("blade-hilt-1", 96.0, 64.0),
    forged!("blade-hilt-2", 96.0, 64.0),
];
/// How high a hilt is drawn.
const HIGH: f32 = 64.0;
const GLASS: Forged = forged!("blade-glass", 32.0, 32.0);
const WAX: Forged = forged!("blade-wax", 40.0, 40.0);
const TIP: Forged = forged!("blade-tip", 52.0, 28.0);
const RAIL: Forged = forged!("blade-rail", 200.0, 15.0, Across);
const CLASP: Forged = forged!("blade-clasp", 8.0, 22.0);
const SNAP_LEFT: Forged = forged!("blade-snap-left", 34.0, 22.0);
const SNAP_RIGHT: Forged = forged!("blade-snap-right", 66.0, 22.0);
const BLOOD: Forged = forged!("blade-blood", 400.0, 11.0);
const EMPTY: Forged = forged!("blade-empty", 400.0, 11.0);
const CLOT: Forged = forged!("blade-clot", 400.0, 11.0);
const STEEL: Forged = forged!("blade-steel", 400.0, 11.0);
const VEINS: Forged = forged!("blade-veins", 400.0, 11.0);

/// The middle of the ring, from the left of the hilt.
const RING: f32 = 33.0;
/// Where the bar comes out of the strap, and where it begins under it.
const MOUTH: f32 = 77.0;
const ROOT: f32 = 52.0;
/// How much of the tip lies beyond the bar.
const POINT: f32 = 46.0;
/// How large the sign in the ring is.
const SIGN: f32 = 19.0;
/// How far the point of a broken blade has dropped, and how wide the break is.
const DROP: f32 = 5.0;
const GAP: f32 = 11.0;
/// How far the front of the blood leans, and how far the glow behind it reaches.
const LEAN: f32 = 7.0;
const GLOW: f32 = 26.0;
/// How much of its light blood has whose end nobody knows.
const DIM: f32 = 0.42;

/// What the download of a blade is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BladeState {
    #[default]
    Resting,
    Waiting,
    Running,
    Retrying,
    Paused,
    Finishing,
    Finished,
    Failed,
}

/// A blade. Its numbers are live: a new one moves the blood and runs no view.
#[derive(Clone, Copy, Debug)]
pub struct Blade<'a> {
    pub state: BladeState,
    /// How much is there, from 0 to 1.
    pub share: &'a Live<f32>,
    pub tide: &'a Tide,
    /// Somebody knows how long it is. If nobody does, blood runs through and says no share.
    pub measured: bool,
    /// It is the row that is looked at: its metal catches more light.
    pub chosen: bool,
    /// In the ring. Without one the blade is only a bar with a point, for a dense row.
    pub sign: Option<Sign>,
}

/// Where the bar comes out of a hilt this high: what is told over and under the blade begins
/// there.
pub fn mouth(height: f32) -> f32 {
    height * MOUTH / HIGH
}

/// The blade, `height` points high and as wide as it is let.
pub fn blade(look: &Look, key: &str, label: &str, blade: Blade<'_>, height: f32) -> El {
    let made = Made::new(look, blade, height);
    let broken = blade.state == BladeState::Failed;
    // Their parts are not the same, so none of one may turn into one of the other.
    let bar = if broken {
        made.broken().key(format!("{key}/broken"))
    } else {
        made.whole().key(format!("{key}/whole"))
    };
    let light = if blade.chosen { 1.45 } else { 1.0 };
    rune::el()
        .key(key.to_owned())
        .w_full()
        .h(height)
        .role("progressbar")
        .label(label.to_owned())
        .range_value(f64::from(blade.share.get()), 0.0, 1.0)
        .live_range_value(blade.share)
        .child(bar)
        .children(blade.sign.map(|own| made.hilt(own, key)))
        .brightness(light)
        .inert()
}

/// A blade at the size it is wanted.
struct Made<'a> {
    look: &'a Look,
    blade: Blade<'a>,
    height: f32,
    /// Times the size that the pieces are drawn at.
    scale: f32,
    /// Where the bar begins, and where it ends, from the left and from the right.
    start: f32,
    end: f32,
}

impl<'a> Made<'a> {
    fn new(look: &'a Look, blade: Blade<'a>, height: f32) -> Self {
        let held = blade.sign.is_some();
        let scale = height / if held { HIGH } else { TIP.size[1] };
        let start = if held { MOUTH * scale } else { 0.0 };
        Self {
            look,
            blade,
            height,
            scale,
            start,
            end: POINT * scale,
        }
    }

    /// A piece at its size. It has no place yet.
    fn piece(&self, own: Forged) -> El {
        own.el(self.look, own.size[0] * self.scale)
    }

    /// Where a piece stands that is centred on the bar.
    fn top(&self, own: Forged) -> f32 {
        (self.height - own.size[1] * self.scale) * 0.5
    }

    /// The place of the bar, as high as `own` is.
    fn along(&self, own: Forged) -> El {
        rune::row()
            .pin(Some(self.start), Some(self.top(own)), Some(self.end), None)
            .h(own.size[1] * self.scale)
    }

    fn whole(&self) -> El {
        let rail = rune::el()
            .pin(
                Some(self.start.min(ROOT * self.scale)),
                Some(self.top(RAIL)),
                Some(self.end),
                None,
            )
            .h(RAIL.size[1] * self.scale)
            .child(RAIL.tiled_at(self.look, self.scale));
        let quarter = |_| {
            let half = CLASP.size[0] * self.scale * -0.5;
            rune::el().grow(1.0).h_full().child(self.piece(CLASP).pin(
                None,
                Some(0.0),
                Some(half),
                None,
            ))
        };
        let marks = self
            .along(CLASP)
            .children((0..3).map(quarter))
            .child(rune::el().grow(1.0));
        over_all(rune::el())
            .children(self.blade.sign.is_some().then(|| self.stub()))
            .child(self.along(EMPTY).clip_soft(0.0).child(self.bed()))
            .child(rail)
            .children(self.blade.measured.then_some(marks))
            // The marks before it come as soon as the size is known.
            .child(
                self.piece(TIP)
                    .key("tip")
                    .pin(None, Some(self.top(TIP)), Some(0.0), None),
            )
    }

    /// The bar between the ring and the strap. What stands still at its beginning is empty there.
    fn stub(&self) -> El {
        let still = matches!(self.blade.state, BladeState::Resting | BladeState::Waiting);
        let dry = self.blade.measured && self.blade.share.get() <= 0.0;
        let own = if still || dry {
            EMPTY
        } else {
            stuff(self.blade.state)
        };
        rune::el()
            .absolute(ROOT * self.scale, self.top(EMPTY))
            .size((MOUTH - ROOT) * self.scale, EMPTY.size[1] * self.scale)
            .child(own.tiled_at(self.look, self.scale))
            .opacity(if self.blade.measured { 1.0 } else { DIM })
    }

    /// A bar that snapped where it stopped: there is a gap in it, and its far half hangs lower.
    fn broken(&self) -> El {
        // The ends of the break need their room.
        let share = self.blade.share.get().clamp(0.1, 0.8);
        let [left, right] = [SNAP_LEFT, SNAP_RIGHT].map(|own| own.size[0] * self.scale);
        // The last points of an end are clear, and its splinters reach over them.
        let half = |own: El, fill: Forged, from: f32, to: f32, drop: f32| {
            let part = |of: Forged| {
                rune::el()
                    .pin(Some(from), Some(self.top(of) + drop), Some(to), None)
                    .h(of.size[1] * self.scale)
                    .child(of.tiled_at(self.look, self.scale))
            };
            own.h_full().child(part(fill)).child(part(RAIL))
        };
        let [lap, splinter, gap, drop] = [5.0, 4.0, GAP, DROP].map(|own| own * self.scale);
        let near = half(
            rune::el().grow(share),
            stuff(self.blade.state),
            0.0,
            left - splinter - lap,
            0.0,
        )
        .child(self.piece(SNAP_LEFT).pin(
            None,
            Some(self.top(SNAP_LEFT)),
            Some(-splinter),
            None,
        ));
        let far = half(
            rune::el().grow(1.0 - share),
            EMPTY,
            right + gap - splinter - lap,
            0.0,
            drop,
        )
        .child(
            self.piece(SNAP_RIGHT)
                .absolute(gap - splinter, self.top(SNAP_RIGHT) + drop),
        );
        let bar = rune::row()
            .pin(Some(self.start), Some(0.0), Some(self.end), Some(0.0))
            .child(near)
            .child(far);
        over_all(rune::el())
            .children(self.blade.sign.is_some().then(|| self.stub()))
            .child(bar)
            .child(
                self.piece(TIP)
                    .pin(None, Some(self.top(TIP) + drop), Some(0.0), None),
            )
    }

    /// The ring with the sign in it: under glass, or on the wax of a seal.
    fn hilt(&self, own: Sign, key: &str) -> El {
        let theme = &self.look.theme;
        let color = match self.blade.state {
            BladeState::Failed => theme.wound,
            BladeState::Finished | BladeState::Running | BladeState::Finishing => theme.on_blood,
            _ => theme.bone()[1],
        };
        let middle = |own: El, wide: f32| {
            let size = wide * self.scale;
            own.absolute(RING * self.scale - size * 0.5, (self.height - size) * 0.5)
        };
        let sealed = self.blade.state == BladeState::Finished;
        let number = key.bytes().fold(0_usize, |sum, own| sum + usize::from(own)) % HILTS.len();
        let ring = HILTS
            .get(number)
            .map(|own| self.piece(*own).absolute(0.0, 0.0));
        over_all(rune::el())
            .child(shown(middle(self.piece(GLASS), GLASS.size[0]), !sealed))
            .children(ring)
            .child(shown(middle(self.piece(WAX), WAX.size[0]), sealed))
            .child(middle(sign(own, SIGN * self.scale, color), SIGN))
    }

    /// What lies in the opening of the bar.
    fn bed(&self) -> El {
        let Self {
            look, blade, scale, ..
        } = *self;
        let own = stuff(blade.state);
        let bed = over_all(rune::el()).child(EMPTY.tiled_at(look, scale));
        let runs = matches!(blade.state, BladeState::Running | BladeState::Finishing);
        if !blade.measured && runs {
            return bed.child(self.passing(own));
        }
        // Three layers that all end at the front: a bright line, the glow behind it, and the blood
        // itself, which grows clear towards the front and lets the glow through. The first two
        // lean about the place that the share says. Blood is also clear at its beginning, so that
        // lies further left.
        let [line, light] = self.front(runs);
        let level = |left: f32, right: f32| {
            rune::el()
                .pin(Some(-left), Some(0.0), Some(right), Some(0.0))
                .origin(0.0, 0.5)
                .live_w_frac(blade.share.smooth_with(look.motion.liquid))
        };
        let [lean, reach, thick] = [LEAN, GLOW, 1.5].map(|own| own * scale);
        let leaning = (LEAN / EMPTY.size[1]).atan();
        let inside = level(reach, lean * 0.5)
            .clip_fade_x(reach)
            .child(own.tiled_at(look, scale))
            .children(runs.then(|| self.veins()));
        let full = over_all(rune::el())
            .child(level(0.0, lean * -0.5).fill(line).slant(leaning))
            .child(level(0.0, thick - lean * 0.5).fill(light).slant(leaning))
            .child(inside);
        let full = if blade.state == BladeState::Retrying && look.flows {
            full.looping(LoopSpec::opacity(1.8, 0.0, 0.45, 1.0).fps(Tide::RATE))
        } else {
            full
        };
        bed.child(full)
    }

    /// The colours of the front of the blood: of the line along it, and of the glow behind. That of
    /// a clot is a dull crust.
    fn front(&self, runs: bool) -> [Color; 2] {
        let theme = &self.look.theme;
        match self.blade.state {
            BladeState::Finished => [theme.title, theme.metal[3]],
            _ if runs => [theme.blood_bright.mix(theme.title, 0.7), theme.blood_bright],
            BladeState::Retrying => [theme.blood_bright.mix(theme.title, 0.35), theme.blood],
            _ => [
                theme.blood_deep.mix(theme.metal[2], 0.45),
                theme.blood_deep.mix(theme.blood, 0.3),
            ],
        }
    }

    /// Blood without an end: a dim stream over the whole bar, and a slow wave of light in it that
    /// has no edge. Where nothing moves, the wave stands in the middle.
    fn passing(&self, own: Forged) -> El {
        const PART: f32 = 0.45;
        let way = LoopSpec::slide(5.2, [-1.0, 0.0], [1.0 / PART, 0.0]).easing(Easing::LINEAR);
        let wave = rune::el()
            .grow(PART)
            .h_full()
            .clip_fade_x(90.0 * self.scale)
            .child(own.tiled_at(self.look, self.scale));
        let wave = if self.look.flows {
            wave.looping(way.fps(Tide::RATE))
        } else {
            wave
        };
        let waves = over_all(rune::row())
            .child(wave)
            .child(rune::el().grow(1.0 - PART));
        over_all(rune::el())
            .child(own.tiled_at(self.look, self.scale).opacity(DIM))
            .child(waves)
    }

    /// Fine veins that drift through the blood.
    fn veins(&self) -> El {
        rune::el()
            .pin(Some(0.0), Some(0.0), None, Some(0.0))
            .w(self.look.width + WAY)
            .child(VEINS.tiled_at(self.look, self.scale))
            .live_offset(&self.blade.tide.drift)
    }
}

/// What the full part of the bar is made of.
fn stuff(state: BladeState) -> Forged {
    match state {
        BladeState::Finished => STEEL,
        BladeState::Running | BladeState::Finishing | BladeState::Retrying => BLOOD,
        BladeState::Resting | BladeState::Waiting | BladeState::Paused | BladeState::Failed => CLOT,
    }
}
