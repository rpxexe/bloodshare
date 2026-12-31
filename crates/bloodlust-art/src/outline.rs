//! The silhouettes of everything that has an edge. None is a rounded rectangle: corners are
//! scooped out as on a reliquary, cut as on a gem, or drawn out to a point as on a blade.

use rune::{Color, El, LineCap, Path, Shape, ShapeGradient};

use crate::theme::Look;

/// `[x, y, width, height]` in points.
pub(crate) type Rect = [f32; 4];

/// The edge of a plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    /// Corners scooped out by a circle of this radius, with a small step on both of its sides.
    Scooped(f32),
    /// Corners cut off, this far from where they would be.
    Cut(f32),
    /// Both ends drawn out to a point, this long.
    Pointed(f32),
    /// The top is a pointed arch, this high.
    Lancet(f32),
}

impl Edge {
    /// The outline in `rect`, clockwise.
    pub(crate) fn path(self, rect: Rect) -> Path {
        let [x, y, wide, high] = rect;
        let (right, bottom) = (x + wide, y + high);
        let least = wide.min(high) * 0.5;
        match self {
            Self::Scooped(radius) => scooped(rect, radius.min(least)),
            Self::Cut(cut) => {
                let cut = cut.min(least);
                Path::new().polygon([
                    [x + cut, y],
                    [right - cut, y],
                    [right, y + cut],
                    [right, bottom - cut],
                    [right - cut, bottom],
                    [x + cut, bottom],
                    [x, bottom - cut],
                    [x, y + cut],
                ])
            }
            Self::Pointed(point) => {
                let point = point.min(wide * 0.5);
                let middle = y + high * 0.5;
                Path::new().polygon([
                    [x + point, y],
                    [right - point, y],
                    [right, middle],
                    [right - point, bottom],
                    [x + point, bottom],
                    [x, middle],
                ])
            }
            Self::Lancet(rise) => {
                let rise = rise.min(high);
                let (middle, spring) = (x + wide * 0.5, y + rise);
                Path::new()
                    .move_to([x, bottom])
                    .line_to([x, spring])
                    .cubic_to(
                        [x, y + rise * 0.45],
                        [x + wide * 0.24, y + rise * 0.16],
                        [middle, y],
                    )
                    .cubic_to(
                        [right - wide * 0.24, y + rise * 0.16],
                        [right, y + rise * 0.45],
                        [right, spring],
                    )
                    .line_to([right, bottom])
                    .close()
            }
        }
    }

    /// The same edge `by` points further in, so that both run side by side.
    pub(crate) fn inside(self, rect: Rect, by: f32) -> Path {
        let [x, y, wide, high] = rect;
        let inner = [
            x + by,
            y + by,
            (wide - 2.0 * by).max(0.0),
            (high - 2.0 * by).max(0.0),
        ];
        let edge = match self {
            // A circle around the same corner of the outer rectangle.
            Self::Scooped(radius) => Self::Scooped(radius),
            Self::Cut(cut) => Self::Cut((cut - by * 0.586).max(0.0)),
            Self::Pointed(point) => Self::Pointed(point - by * 0.5),
            Self::Lancet(rise) => Self::Lancet(rise),
        };
        edge.path(inner)
    }
}

fn scooped([x, y, wide, high]: Rect, radius: f32) -> Path {
    /// What a circle needs from a cubic curve.
    const ROUND: f32 = 0.552_3;
    let step = (radius * 0.22).min(2.0);
    let (right, bottom) = (x + wide, y + high);
    let bow = radius * ROUND;
    let corner = |path: Path, [cx, cy]: [f32; 2], [ax, ay]: [f32; 2], [bx, by]: [f32; 2]| {
        // From the edge along `a` into the corner, around it, and out along `b`.
        path.line_to([cx + ax * (radius + step), cy + ay * (radius + step)])
            .line_to([
                cx + ax * (radius + step) + bx * step,
                cy + ay * (radius + step) + by * step,
            ])
            .line_to([cx + ax * radius + bx * step, cy + ay * radius + by * step])
            .cubic_to(
                [cx + ax * radius + bx * bow, cy + ay * radius + by * bow],
                [cx + bx * radius + ax * bow, cy + by * radius + ay * bow],
                [cx + bx * radius + ax * step, cy + by * radius + ay * step],
            )
            .line_to([
                cx + bx * (radius + step) + ax * step,
                cy + by * (radius + step) + ay * step,
            ])
            .line_to([cx + bx * (radius + step), cy + by * (radius + step)])
    };
    let path = Path::new().move_to([x + radius + step, y]);
    let path = corner(path, [right, y], [-1.0, 0.0], [0.0, 1.0]);
    let path = corner(path, [right, bottom], [0.0, -1.0], [-1.0, 0.0]);
    let path = corner(path, [x, bottom], [1.0, 0.0], [0.0, -1.0]);
    corner(path, [x, y], [0.0, 1.0], [1.0, 0.0]).close()
}

/// What a plate is made of.
#[must_use = "it is no element yet"]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    pub edge: Edge,
    pub fill: Color,
    /// The line at its edge and how thick it is.
    pub line: Color,
    pub weight: f32,
    /// A finer line inside the first, and how far.
    pub inner: Option<(Color, f32)>,
}

impl Plate {
    pub fn new(edge: Edge, fill: Color, line: Color) -> Self {
        Self {
            edge,
            fill,
            line,
            weight: 1.0,
            inner: None,
        }
    }

    pub fn weight(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }

    pub fn inner(mut self, line: Color, by: f32) -> Self {
        self.inner = Some((line, by));
        self
    }

    fn draw(self, [wide, high]: [f32; 2], fine: f32) -> Shape {
        // A line is drawn around its middle, and has to stay in the element.
        let half = self.weight * 0.5;
        let rect = [half, half, wide - self.weight, high - self.weight];
        let edge = self.edge.path(rect);
        let mut shape = Shape::new();
        if self.fill.a > 0.0 {
            shape = shape.fill_path(&edge, self.fill);
        }
        if self.line.a > 0.0 && self.weight > 0.0 {
            shape = shape.stroke_path(&edge, self.weight, LineCap::Round, self.line);
        }
        match self.inner {
            Some((line, by)) => {
                shape.stroke_path(&self.edge.inside(rect, by), fine, LineCap::Round, line)
            }
            None => shape,
        }
    }

    /// `el` with this plate as its ground.
    pub fn under(self, look: &Look, el: El) -> El {
        let fine = look.hairline();
        el.shape_with(move |size, _| self.draw(size, fine))
    }

    /// The plate alone, over all of what it is put in, and not in the way of a pointer.
    pub fn over(self, look: &Look) -> El {
        self.under(look, over_all(rune::el())).inert()
    }
}

/// A part of a ring around `middle` between two radii, from one angle to another, clockwise from
/// the top. It is filled: a line as wide as this would show gaps where its pieces meet.
pub(crate) fn ring(middle: f32, [inner, outer]: [f32; 2], from: f32, until: f32) -> Path {
    /// An angle so small that nobody sees the corners.
    const STEP: f32 = 0.035;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "from 1 to a few hundred"
    )]
    let steps = ((until - from).abs() / STEP).ceil().max(1.0) as u16;
    let side = |far: f32| {
        (0..=steps).map(move |step| {
            let (sin, cos) = (from + (until - from) * f32::from(step) / f32::from(steps)).sin_cos();
            [middle + sin * far, middle - cos * far]
        })
    };
    let back: Vec<_> = side(inner).collect();
    let points: Vec<_> = side(outer).chain(back.into_iter().rev()).collect();
    Path::new().polygon(points)
}

/// `el` lies over all of what it is in.
pub(crate) fn over_all(el: El) -> El {
    el.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
}

/// `el`, seen only while `there`. What comes and goes in front of others in a row or on a plate is
/// always in it and only fades: elements without a key are told apart by their place, and those
/// behind it would slide to where the one before them was.
pub(crate) fn shown(el: El, there: bool) -> El {
    el.opacity(if there { 1.0 } else { 0.0 })
}

/// Light over all of what it is in: `strength` of `color` in `center`, gone at `radius`. Both are
/// shares of its width and height.
pub(crate) fn glow(color: Color, strength: f32, center: [f32; 2], radius: [f32; 2]) -> El {
    over_all(rune::el())
        .inert()
        .a11y_hidden()
        .shape_with(move |[wide, high], _| {
            let light = ShapeGradient::radial(
                [center[0] * wide, center[1] * high],
                [(radius[0] * wide).max(1.0), (radius[1] * high).max(1.0)],
                [
                    (0.0, color.alpha(strength)),
                    (0.45, color.alpha(strength * 0.42)),
                    (1.0, color.alpha(0.0)),
                ],
            );
            Shape::new().fill_gradient([[0.0, 0.0], [wide, 0.0], [wide, high], [0.0, high]], light)
        })
}
