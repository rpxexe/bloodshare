//! The letters: a blackletter for titles, a serif for headings, and a sans of the same family for
//! everything that is read while one works. All are bundled; other scripts come from the system.

use rune::{Family, TextStyle};

/// The files to give to `AppSpec::fonts`.
pub const FONTS: [&[u8]; 6] = [
    include_bytes!("../../../assets/fonts/AlegreyaSans-Regular.ttf"),
    include_bytes!("../../../assets/fonts/AlegreyaSans-Medium.ttf"),
    include_bytes!("../../../assets/fonts/AlegreyaSans-Bold.ttf"),
    include_bytes!("../../../assets/fonts/AlegreyaSans-Italic.ttf"),
    include_bytes!("../../../assets/fonts/Alegreya-wght.ttf"),
    include_bytes!("../../../assets/fonts/GrenzeGotisch-wght.ttf"),
];

/// What to give to `AppSpec::families`.
pub const FAMILIES: (&str, &str) = ("Alegreya Sans", "ui-monospace");

const SERIF: Family = Family::Named("Alegreya");
const BLACK: Family = Family::Named("Grenze Gotisch");

/// Figures as high as capitals and each as wide as the others, so that numbers stand below each
/// other and stay in their place while they change.
const FIGURES: &str = "'tnum' 1, 'lnum' 1";
/// Small capitals, for words that name a group.
const SMALL_CAPS: &str = "'smcp' 1, 'c2sc' 1, 'lnum' 1";

const fn sans(size: f32, weight: f32, line: f32) -> TextStyle {
    TextStyle::new(size, weight).lh(line).features(FIGURES)
}

/// The name of the app and of a dialog that matters. Blackletter is never smaller than 20 points.
pub const DISPLAY: TextStyle = TextStyle::new(34.0, 500.0).lh(38.0).family(BLACK);
/// The title of a page.
pub const TITLE: TextStyle = TextStyle::new(26.0, 500.0).lh(30.0).family(BLACK);
/// The name on the frame of the window.
pub(crate) const PLATE: TextStyle = TextStyle::new(20.0, 500.0).lh(20.0).family(BLACK);
/// The title of a dialog, of a panel and of an empty page.
pub const HEADING: TextStyle = TextStyle::new(20.0, 600.0)
    .lh(26.0)
    .family(SERIF)
    .features(FIGURES);
/// The name of what a row or a card is about.
pub const NAME: TextStyle = TextStyle::new(16.0, 600.0)
    .lh(20.0)
    .family(SERIF)
    .features(FIGURES);
/// The name of a group, in small capitals with air between them.
pub const SECTION: TextStyle = TextStyle::new(14.5, 700.0)
    .lh(20.0)
    .tracking(1.1)
    .features(SMALL_CAPS);
pub const BODY: TextStyle = sans(15.0, 400.0, 20.0);
/// Words on a control.
pub const LABEL: TextStyle = sans(15.0, 500.0, 20.0);
/// The quieter second line.
pub const SECOND: TextStyle = sans(14.0, 400.0, 18.0);
/// What only has to be found: a hint, a time, a key.
pub const META: TextStyle = sans(13.0, 500.0, 16.0);
/// A number that is the thing itself, as the speed in the heart.
pub const NUMBER: TextStyle = TextStyle::new(28.0, 500.0)
    .lh(32.0)
    .family(SERIF)
    .features(FIGURES);
