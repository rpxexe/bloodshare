//! The head of a table.

use rune::El;

use super::{beside, focus, line};
use crate::sign::{Sign, sign};
use crate::theme::Look;
use crate::type_;

/// The head of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column<'a> {
    pub words: &'a str,
    /// The rows go by it, upwards or downwards.
    pub sorted: Option<bool>,
    /// Numbers stand at the end of their column.
    pub at_end: bool,
}

/// The head, as wide as it is let.
pub fn column(look: &Look, key: &str, column: Column<'_>) -> El {
    let theme = &look.theme;
    let ink = if column.sorted.is_some() {
        theme.title
    } else {
        theme.ink_soft
    };
    let mark = column.sorted.map(|up| {
        sign(
            if up { Sign::Up } else { Sign::Down },
            12.0,
            theme.blood_ink,
        )
    });
    let head = beside(6.0).key(key.to_owned()).h(32.0).min_w(0.0);
    let head = if column.at_end {
        head.justify_end()
    } else {
        head
    };
    focus(look, head)
        .role("columnheader")
        .label(column.words.to_owned())
        .sorted(column.sorted)
        .hover_group()
        .child(line(column.words, type_::SECTION, ink).group_color(theme.title))
        .children(mark)
}
