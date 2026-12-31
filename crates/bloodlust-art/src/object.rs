//! The large signs: things of old silver and red enamel, one for each kind of file. They stand
//! where a sign is 32 points high or more. Below that the drawn [`Sign`](crate::Sign)s are clearer.

use rune::El;

use crate::forged::{Forged, forged};
use crate::theme::Look;

/// What there is a large sign of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    /// A camera with bellows, for pictures.
    Camera,
    /// A reel, for films.
    Reel,
    /// A hunting horn, for sound.
    Horn,
    /// A book with a clasp, for documents.
    Book,
    /// A chest, for archives.
    Chest,
    /// A disc on two feet, for images of discs.
    Disc,
    /// A press, for programs.
    Press,
    /// A sealed phial, for all that nobody can name.
    Phial,
}

impl Thing {
    pub const ALL: [Self; 8] = [
        Self::Camera,
        Self::Reel,
        Self::Horn,
        Self::Book,
        Self::Chest,
        Self::Disc,
        Self::Press,
        Self::Phial,
    ];

    fn forged(self) -> Forged {
        match self {
            Self::Camera => forged!("object-picture", 96.0, 96.0),
            Self::Reel => forged!("object-film", 96.0, 96.0),
            Self::Horn => forged!("object-music", 96.0, 96.0),
            Self::Book => forged!("object-document", 96.0, 96.0),
            Self::Chest => forged!("object-archive", 96.0, 96.0),
            Self::Disc => forged!("object-image", 96.0, 96.0),
            Self::Press => forged!("object-program", 96.0, 96.0),
            Self::Phial => forged!("object-other", 96.0, 96.0),
        }
    }
}

/// The thing, `size` points high and wide. It says nothing that the words beside it do not say.
pub fn object(look: &Look, thing: Thing, size: f32) -> El {
    thing.forged().el(look, size)
}
