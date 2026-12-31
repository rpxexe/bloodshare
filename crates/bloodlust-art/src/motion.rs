//! How things move. A thing answers a press at once, comes quickly and leaves faster, and never
//! swings past its place by more than an eye forgives.

use rune::{Anim, Curve, Easing, El, GrowthSpec, Spring, SpringPair, Transition};

/// How much moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    #[default]
    Full,
    /// Things fade and do not travel, and liquids stand still.
    Calm,
    /// Everything is where it goes to at once.
    None,
}

impl Pace {
    /// The pace that the settings call `name`. A system that asks for less motion gets it.
    pub fn named(name: &str, reduced: bool) -> Self {
        match name {
            "none" => Self::None,
            "calm" => Self::Calm,
            _ if reduced => Self::Calm,
            _ => Self::Full,
        }
    }
}

/// The springs of a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub pace: Pace,
    /// A press and a hover: the answer of a control.
    pub touch: Spring,
    /// A handle, a chosen mark that wanders, a row that finds its place.
    pub shift: Spring,
    /// Dialogs, panels and toasts.
    pub come: Spring,
    /// Menus, which are small and come often.
    pub menu: Spring,
    /// The dark behind a dialog.
    pub dark: SpringPair,
    /// One page after another.
    pub page: SpringPair,
    /// The level of a liquid. It is at rest before the next number comes, four times a second: a
    /// spring would still move by less than anybody sees, in every frame.
    pub liquid: Anim,
}

impl Motion {
    pub const fn new(pace: Pace) -> Self {
        // A spring that is only short becomes a fade in a system that wants rest.
        const AT_ONCE: Spring = Spring::NONE;
        const BOTH: SpringPair = SpringPair::new(AT_ONCE, AT_ONCE);
        match pace {
            Pace::None => Self {
                pace,
                touch: AT_ONCE,
                shift: AT_ONCE,
                come: AT_ONCE,
                menu: AT_ONCE,
                dark: BOTH,
                page: BOTH,
                liquid: Anim::INSTANT,
            },
            Pace::Full | Pace::Calm => Self {
                pace,
                touch: Spring::new(0.08, 0.0),
                shift: Spring::new(0.24, 0.08),
                come: Spring::new(0.18, 0.0),
                menu: Spring::new(0.12, 0.0),
                dark: SpringPair::new(Spring::new(0.15, 0.0), Spring::new(0.11, 0.0)),
                // Two that only fade would be read through each other, so there the old one just goes.
                page: SpringPair::new(
                    Spring::new(0.22, 0.0),
                    if matches!(pace, Pace::Calm) {
                        AT_ONCE
                    } else {
                        Spring::new(0.14, 0.0)
                    },
                ),
                liquid: Anim::new(Curve::tween(0.2, Easing::EASE_OUT)),
            },
        }
    }

    /// Nothing travels. Tell it to `Cx::reduced_motion`.
    pub fn is_reduced(self) -> bool {
        self.pace != Pace::Full
    }

    /// Liquids run and hearts beat.
    pub fn is_alive(self) -> bool {
        self.pace == Pace::Full
    }

    /// A menu, which comes down from what opened it.
    pub fn menu(self, element: El) -> El {
        self.whole(element, 0.0, -6.0, self.menu)
    }

    /// A dialog, which rises to its place.
    pub fn dialog(self, element: El) -> El {
        self.slide(element, 0.0, 12.0)
    }

    /// Something that comes in from an edge, `x` and `y` points away.
    pub fn slide(self, element: El, x: f32, y: f32) -> El {
        self.whole(element, x, y, self.come)
    }

    /// Something that comes over words is whole from its first frame, and gone in one: nobody reads
    /// the words through it. With less motion it does not travel, and what it holds would fade in by
    /// itself.
    fn whole(self, element: El, x: f32, y: f32, spring: Spring) -> El {
        if self.is_reduced() {
            return element.transition(Transition::none()).instant_entrances();
        }
        let springs = SpringPair::new(spring, Spring::NONE);
        element.transition(Transition::offset(x, y).springs(springs))
    }

    /// Something without words that only appears.
    pub fn fade(self) -> Transition {
        Transition::opacity().springs(self.dark)
    }

    /// The rows of a list closing up where one leaves, and making room where one comes. Rows that
    /// all change their order at once would run through one another: such a list is a new
    /// [`Self::page`].
    pub fn rows(self) -> GrowthSpec {
        GrowthSpec {
            spring: self.come,
            ..GrowthSpec::default()
        }
    }

    /// One of these rows. When it goes, the others follow at once: without a glide of its own they
    /// would wait for 0.15 s. When it comes, it shows itself only where they have made room.
    pub fn row(self, element: El) -> El {
        let mut there = Transition::opacity().springs(SpringPair::new(self.come, self.page.exit));
        there.insertion.opacity_window = (0.4, 1.0);
        there.removal.opacity_window = (0.5, 1.0);
        element.fold_glide(self.come).transition(there)
    }

    /// A cell of a grid. The next one has its place at once, so it goes at once.
    pub fn cell(self, element: El) -> El {
        let springs = SpringPair::new(self.come, Spring::NONE);
        element.transition(Transition::opacity().springs(springs))
    }

    /// A page that takes the place of another.
    pub fn page(self, element: El) -> El {
        let there = if self.pace == Pace::Full {
            Transition::offset(0.0, 10.0)
        } else {
            Transition::opacity()
        };
        let mut there = there.springs(self.page);
        // The old page is gone before the new one can be read: no words over words.
        there.insertion.opacity = 0.0;
        there.insertion.opacity_window = (0.4, 1.0);
        there.removal.opacity_window = (0.5, 1.0);
        element.transition(there)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_that_wants_rest_gets_it() {
        assert_eq!(Pace::named("full", true), Pace::Calm);
        assert_eq!(Pace::named("full", false), Pace::Full);
        assert_eq!(Pace::named("none", false), Pace::None);
        assert!(Motion::new(Pace::Calm).is_reduced());
        assert!(!Motion::new(Pace::Calm).is_alive());
    }

    #[test]
    fn nothing_swings_past_its_place_by_more_than_four_in_a_hundred() {
        let motion = Motion::new(Pace::Full);
        let springs = [
            motion.touch,
            motion.shift,
            motion.come,
            motion.menu,
            motion.dark.enter,
            motion.page.enter,
        ];
        for spring in springs {
            let highest = (0..4000_u16)
                .map(|step| spring.sample(0.0, 0.0, 1.0, f32::from(step) / 1000.0).0)
                .fold(0.0, f32::max);
            assert!(highest <= 1.04, "{spring:?} goes to {highest}");
        }
    }

    #[test]
    fn what_leaves_is_faster_than_what_comes() {
        let motion = Motion::new(Pace::Full);
        for pair in [motion.dark, motion.page] {
            assert!(pair.exit.duration < pair.enter.duration);
        }
    }
}
