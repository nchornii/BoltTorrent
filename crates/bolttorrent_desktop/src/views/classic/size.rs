//! The heights of Classic's rows at the user's density. «Обычно» and «Просторно» are the design's
//! row times their factor. «Плотно» is made of the text instead: a line of it with two pixels over
//! and under, about as low as the rows of other torrent programs, and the header, the sidebar and
//! everything inside a row follow it.

use crate::theme;

use super::table::{head_height, row_height};

/// «Плотно» is on.
pub fn tight() -> bool {
    theme::density() < 1.
}

/// The lowest row that still holds a line of the table's text at the user's text size.
fn line() -> f32 {
    (theme::fs(12.5).as_f32() * 1.3 + 4.).round()
}

/// A row of the table and a heading of a group, with the line under it.
pub fn row() -> f32 {
    let design = theme::row_h(row_height());
    if tight() { line().min(design) } else { design }
}

/// The table's header.
pub fn head() -> f32 {
    let design = head_height();
    if tight() { (row() + 4.).min(design) } else { design }
}

/// An item of the sidebar and the step between two.
pub fn side_item() -> f32 {
    let design = theme::grow(theme::fit().side_item);
    if tight() { (row() + 2.).min(design) } else { design }
}
pub fn side_pitch() -> f32 {
    if tight() { side_item() + 1. } else { theme::grow(theme::fit().side_pitch) }
}

/// What a row holds, `usual` px high in a row of the design, in one of «Плотно».
pub fn part(usual: f32, tight_px: f32) -> f32 {
    if tight() { tight_px } else { usual }
}
