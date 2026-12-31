//! The distances and sizes of every page, in points. A page has no number of its own.

/// Between lines that are one thing.
pub const HAIR: f32 = 2.0;
/// Between a sign and its count, or a name and its hint.
pub const TIGHT: f32 = 4.0;
/// Between a sign and its words.
pub const SNUG: f32 = 8.0;
/// Between controls beside each other.
pub const GAP: f32 = 12.0;
/// Between groups of controls.
pub const WIDE: f32 = 16.0;
/// Between parts of a page, and from a page to the edge of its window.
pub const ROOM: f32 = 24.0;
/// Between a page's head and what it is about.
pub const HALL: f32 = 32.0;

/// From the frame of a panel to what is in it.
pub const PANEL: f32 = 24.0;

/// The rail of a wide window, and the one that shows only its signs.
pub const RAIL: f32 = 224.0;
pub const RAIL_SLIM: f32 = 72.0;
/// What stands beside a list and tells more of one of its rows.
pub const DETAIL: f32 = 360.0;
/// The widest a page of words and settings gets: longer lines are hard to read.
pub const COLUMN: f32 = 760.0;

/// A row of the list of blades, and the hilt in it.
pub const ROW: f32 = 80.0;
pub const HILT: f32 = 64.0;
/// A row of a table.
pub const LINE: f32 = 36.0;
/// The heart as the hero of a page, with its thorns, and as a small companion.
pub const HEART: f32 = 190.0;
pub const FAMILIAR: f32 = 120.0;
/// The rose window beside a list.
pub const ROSE: f32 = 300.0;
