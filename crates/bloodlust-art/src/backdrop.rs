//! What lies under everything: black marble with soft veins and one weak pool of light, or
//! parchment in the light theme. It is a picture that stands still.

use std::sync::{Mutex, PoisonError};

use rune::{El, Pixels, SurfaceFit};

use crate::forged::{Forged, forged};
use crate::outline::over_all;
use crate::theme::{Look, Palette};

const MARBLE: Forged = forged!("ground-marble", 1200.0, 800.0);
const PARCHMENT: Forged = forged!("ground-parchment", 1200.0, 800.0);

/// The ground at the size of the window, and what it is made of.
static FITTED: Mutex<Option<((&str, Palette), Pixels)>> = Mutex::new(None);

/// A little of the same ground, for a piece `width` points wide that shows a theme.
pub(crate) fn sample(look: &Look, width: f32) -> El {
    let theme = &look.theme;
    let ground = if theme.is_dark() { MARBLE } else { PARCHMENT };
    let tile = [width * 3.0, width * 3.0 * ground.size[1] / ground.size[0]];
    let picture = ground.little_ground(look, theme.marble, tile[0]);
    over_all(rune::el())
        .fill(theme.ground)
        .pixels_tile(&picture, tile)
}

/// The ground of a window. Put it first, under everything.
pub fn backdrop(look: &Look) -> El {
    let theme = &look.theme;
    let ground = if theme.is_dark() { MARBLE } else { PARCHMENT };
    let picture = if look.liquid {
        // A graphics card stretches it for nothing.
        *FITTED.lock().unwrap_or_else(PoisonError::into_inner) = None;
        ground.ground(look, theme.marble)
    } else {
        fitted(look, ground)
    };
    over_all(rune::el())
        .fill(theme.ground)
        .pixels_fit(&picture, SurfaceFit::Fill)
        .inert()
        .a11y_hidden()
}

/// A ground with the pixels of the window, which are copied and not mixed anew under everything
/// that moves. There is one, and while somebody pulls at the window it is stretched.
fn fitted(look: &Look, ground: Forged) -> Pixels {
    let size = look.window();
    let key = (ground.name, look.theme.palette);
    let mut kept = FITTED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((own, picture)) = kept.as_ref()
        && *own == key
        && (!look.settled || picture.size() == (size[0], size[1]))
    {
        return picture.clone();
    }
    let picture = ground.covering(look.theme.marble, size).unwrap_or_default();
    *kept = Some((key, picture.clone()));
    picture
}
