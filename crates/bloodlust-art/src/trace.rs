//! The trace: the speed of the last minutes as a line of a heartbeat, engraved.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use rune::{El, LineCap, LiveRev, Shape};

use crate::theme::Look;

/// The last speeds, shared by whoever measures them and the line that shows them. A new one draws
/// the line again and runs no view.
#[derive(Clone)]
pub struct Samples {
    now: Arc<Mutex<VecDeque<f32>>>,
    most: usize,
    changed: LiveRev,
}

impl std::fmt::Debug for Samples {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Samples")
            .field("most", &self.most)
            .finish_non_exhaustive()
    }
}

impl Samples {
    /// Room for the last `most` samples.
    pub fn new(most: usize) -> Self {
        Self {
            now: Arc::new(Mutex::new(VecDeque::with_capacity(most))),
            most,
            changed: LiveRev::default(),
        }
    }

    /// A new sample, in whatever unit: the line is as high as the highest it shows.
    pub fn push(&self, sample: f32) {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        // A line at rest stays as it is.
        if sample <= 0.0 && now.iter().all(|old| *old <= 0.0) {
            return;
        }
        if now.len() >= self.most {
            now.pop_front();
        }
        now.push_back(sample.max(0.0));
        drop(now);
        self.changed.bump();
    }
}

/// The line over all the room it is given.
pub fn trace(look: &Look, key: &str, samples: &Samples) -> El {
    let ink = look.theme.blood_bright;
    let shown = samples.clone();
    rune::el()
        .key(key.to_owned())
        .w_full()
        .h_full()
        .a11y_hidden()
        .shape_with_live(&samples.changed, move |[wide, high], _, shape: Shape| {
            let now = shown.now.lock().unwrap_or_else(PoisonError::into_inner);
            let highest = now.iter().copied().fold(1.0, f32::max);
            #[expect(clippy::cast_precision_loss, reason = "a few hundred samples")]
            let step = wide / (shown.most.max(2) - 1) as f32;
            let points: Vec<[f32; 2]> = now
                .iter()
                .rev()
                .scan(wide, |x, sample| {
                    let here = *x;
                    *x -= step;
                    Some([here, high - 1.0 - sample / highest * (high - 2.0)])
                })
                .collect();
            if points.len() < 2 {
                shape
            } else {
                shape.stroke_with(points, false, 1.5, LineCap::Round, ink)
            }
        })
}
