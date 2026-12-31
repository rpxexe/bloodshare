//! The signs: solid shapes of bone with a few engraved cuts, all of the same weight. They are read
//! at 16 points and still hold at 72.

use rune::{Color, El, Icon};

use crate::drawn::drawn;

macro_rules! signs {
    ($($name:ident $outline:literal)*) => {
        /// What a sign means. Two that would be mistaken for each other are never drawn alike.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Sign {
            $($name,)*
        }

        impl Sign {
            pub const ALL: &[Self] = &[$(Self::$name),*];

            /// The drawing, for whatever takes one of Rune's icons.
            pub const fn icon(self) -> &'static Icon {
                match self {
                    $(Self::$name => {
                        static DRAWN: Icon = Icon {
                            name: concat!("bloodlust/", stringify!($name)),
                            view: 24.0,
                            body: concat!(
                                r#"<path fill="currentColor" fill-rule="evenodd" d=""#,
                                $outline,
                                r#""/>"#,
                            ),
                        };
                        &DRAWN
                    })*
                }
            }
        }
    };
}
drawn!(signs);

/// A sign, `size` points high and wide.
pub fn sign(sign: Sign, size: f32, color: Color) -> El {
    rune::icon(sign.icon(), size).color(color).a11y_hidden()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn no_two_signs_look_the_same() {
        let drawings: HashSet<_> = Sign::ALL.iter().map(|sign| sign.icon().body).collect();
        assert_eq!(drawings.len(), Sign::ALL.len());
    }

    #[test]
    fn every_sign_stays_on_its_grid() {
        for sign in Sign::ALL {
            let mut paths = sign.icon().body.split("d=\"").skip(1).peekable();
            assert!(paths.peek().is_some(), "{sign:?} is empty");
            for path in paths {
                let path = rune::Path::from_svg(path.split('"').next().unwrap());
                let [left, top, right, bottom] = path.bounds().unwrap();
                let inside = left >= 0.0 && top >= 0.0 && right <= 24.0 && bottom <= 24.0;
                assert!(inside, "{sign:?}: {left} {top} {right} {bottom}");
            }
        }
    }
}
