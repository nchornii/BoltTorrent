//! The cells of a file's line: how much of it is there, what a check found, its size.

use super::*;

/// What a compact line says at its end ([`progress_cell`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Progress {
    /// Unticked: it is not downloaded.
    Skipped,
    /// "Delete from disk…" took it (issue #34), and it is not ticked again.
    Deleted,
    /// The engine said nothing (or the file is empty).
    Unknown,
    /// All here: a faint tick, no bar.
    Done,
    /// Something is left: a short bar and the percent.
    Part(f64),
    /// The check of the files has not come to it yet (issue #9).
    Waiting,
    /// The check reads it: how much of it so far (a quick check reads a few pieces: None).
    Checking(Option<f64>),
    /// The check could not read it.
    Unreadable,
    /// What a check of this very file found (issue #42): whole, and so many bytes follow.
    Longer(u64),
    /// All that can be confirmed is whole; the rest hangs on another file.
    Unsure,
    /// Something that was here is damaged.
    Damaged,
    /// It is not on the disk.
    Missing,
}

pub(super) fn progress_of(share: Option<f64>, on: bool) -> Progress {
    match share {
        _ if !on => Progress::Skipped,
        None => Progress::Unknown,
        Some(s) if s >= 1. => Progress::Done,
        Some(s) => Progress::Part(s),
    }
}

/// What a file's line ends with: while the files are checked, where the check is with it (once
/// past it, what it found, as any time); else how far it is.
pub(super) fn file_progress(f: Option<&FileRow>, on: bool) -> Progress {
    let check = f.and_then(|f| f.check);
    if check.is_none()
        && let Some(found) = f.and_then(|f| f.found.as_ref())
    {
        return match found.verdict() {
            FileVerdict::Whole => Progress::Done,
            FileVerdict::Longer { extra } => Progress::Longer(extra),
            FileVerdict::Unsure => Progress::Unsure,
            FileVerdict::Damaged => Progress::Damaged,
            FileVerdict::Part => progress_of(file_share(f), true),
            FileVerdict::Missing => Progress::Missing,
            FileVerdict::Unreadable => Progress::Unreadable,
        };
    }
    match check {
        _ if !on && f.is_some_and(|f| f.deleted) => Progress::Deleted,
        Some(_) if !on => Progress::Skipped,
        Some(FileCheck::Waiting) => Progress::Waiting,
        Some(FileCheck::Reading { checked }) => Progress::Checking(
            checked.and_then(|n| f.filter(|f| f.length > 0).map(|f| n as f64 / f.length as f64)),
        ),
        Some(FileCheck::Checked { unreadable: true }) => Progress::Unreadable,
        Some(FileCheck::Checked { .. }) | None => progress_of(file_share(f), on),
    }
}

/// What a check of this very file found, for its line's hint (issue #42).
pub(super) fn found_hint(f: &FileRow) -> Option<String> {
    f.found.as_ref().map(crate::views::check_files::found_words)
}

/// A result of such a check in a word, and whether it is something wrong.
fn found_word(progress: Progress) -> Option<(String, bool)> {
    Some(match progress {
        Progress::Longer(extra) => (format!("+{}", bytes(extra)), false),
        Progress::Unsure => (L("unclear", "неясно").to_owned(), false),
        Progress::Damaged => (L("damaged", "повреждён").to_owned(), true),
        Progress::Missing => (L("not there", "нет файла").to_owned(), true),
        _ => return None,
    })
}

/// What «deleted» at the end of a file's line means.
pub(super) fn deleted_words() -> &'static str {
    L(
        "Deleted from the disk. Tick it to download it again",
        "Удалён с\u{a0}диска. Отметьте файл, чтобы скачать его снова",
    )
}

/// The check has not told yet how much of the file is here: nothing is said of what is left.
pub(super) fn unknown_yet(check: Option<FileCheck>) -> bool {
    matches!(check, Some(FileCheck::Waiting | FileCheck::Reading { .. }))
}

/// A file's place in the check in words, for its tooltip.
pub(super) fn check_words(c: FileCheck, f: &FileRow) -> String {
    match c {
        FileCheck::Waiting => L(
            "Waiting: the check of the files has not come to it yet",
            "Ждёт: проверка файлов до него ещё не дошла",
        )
        .to_owned(),
        FileCheck::Reading { checked: Some(n) } => {
            let (a, b) = (bytes(n), bytes(f.length));
            Lf!("Being checked: {a} of {b} read", "Проверяется: прочитано {a} из {b}")
        }
        FileCheck::Reading { checked: None } => L(
            "Quick check: a few of its pieces are read against the progress saved last time",
            "Быстрая проверка: несколько его кусков сверяются с сохранённым прогрессом",
        )
        .to_owned(),
        FileCheck::Checked { unreadable: true } => L(
            "Checked: it could not be read",
            "Проверен: прочитать не удалось",
        )
        .to_owned(),
        FileCheck::Checked { .. } => match file_share(Some(f)) {
            Some(s) if s >= 1. => {
                L("Checked: all of it is here", "Проверен: есть целиком").to_owned()
            }
            Some(s) if s > 0. => {
                let s = percent(s);
                Lf!("Checked: {s} of it is whole", "Проверен: цел на {s}")
            }
            _ => L("Checked: none of it is here", "Проверен: его нет").to_owned(),
        },
    }
}

/// Issue #9: the mark of the file the check of the files reads now, beside its name in Classic and
/// at the end of its line in Tablo (`reading_cell`).
pub(super) fn checking_tag(idx: u32, p: &Palette) -> gpui_kit::Stateful<Div> {
    div()
        .id(SharedString::from(format!("ft-now-{idx}")))
        .debug_selector(move || format!("ft-checking-{idx}"))
        .flex_shrink_0()
        .px(px(5.))
        .rounded(crate::theme::r(3.))
        .bg(p.amber.opacity(0.14))
        .text_color(p.amber)
        .text_size(crate::theme::fs(11.))
        .line_height(crate::theme::fs(16.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(L("checking", "проверяется"))
        .tooltip(ui::tip(L(
            "The check of the files reads it now",
            "Проверка файлов читает его сейчас",
        )))
}

/// Classic's cell of how far a file is, while the files are checked: «waiting», an amber bar of
/// what the check read of it, or once past it what it found (a red word if it could not read it).
pub(super) fn check_cell(idx: u32, c: FileCheck, f: &FileRow, p: &Palette) -> gpui_kit::Stateful<Div> {
    classic_cell(format!("ft-p-{idx}"), file_progress(Some(f), true), p)
        .tooltip(ui::tip(check_words(c, f)))
}

/// Classic's cell of how far a file or a folder is, in a check of the files ([`check_cell`]).
pub(super) fn classic_cell(id: String, progress: Progress, p: &Palette) -> gpui_kit::Stateful<Div> {
    let cell = div()
        .id(SharedString::from(id))
        .flex_shrink_0()
        .w(px(done_w()))
        .py(px(4.))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_size(crate::theme::fs(11.5))
        .font_weight(FontWeight::NORMAL);
    let bar = |s: f64, fill| {
        crate::views::tablo::meters::meter(s as f32, 4., fill, p.piece_miss).w_full()
    };
    match progress {
        Progress::Waiting => cell.text_color(p.text_3).child(L("waiting", "ждёт")),
        Progress::Checking(Some(s)) => cell.child(bar(s, p.amber)),
        Progress::Checking(None) => cell.text_color(p.amber).child(L("checking", "проверка")),
        Progress::Unreadable => cell.text_color(p.red).child(L("unreadable", "не читается")),
        Progress::Done => cell.child(bar(1., p.k)),
        Progress::Part(s) => cell.child(bar(s, p.text)),
        Progress::Deleted => cell.text_color(p.text_3).child(L("deleted", "удалён")),
        Progress::Skipped | Progress::Unknown => cell,
        Progress::Longer(_) | Progress::Unsure | Progress::Damaged | Progress::Missing => {
            let (word, wrong) = found_word(progress).unwrap_or_default();
            cell.text_color(if wrong { p.red } else { p.text_2 }).child(word)
        }
    }
}

/// The end of a compact line, one width in every line so the sizes stand in one column: a
/// 34 px bar and the percent only where something is left to download, a faint tick once all
/// is here, «не качаем» for what is unticked. While the files are checked: «ждёт», an amber bar
/// and percent of what the check read, «не читается». `tip` says it in words.
pub(super) fn progress_cell(
    id: String,
    progress: Progress,
    tip: Option<String>,
    p: &Palette,
) -> gpui_kit::Stateful<Div> {
    let pct_w = 38. * scale();
    let cell = div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .flex_shrink_0()
        .w(px(34. + 8. + pct_w))
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.))
        .whitespace_nowrap()
        .text_size(crate::theme::fs(12.))
        .font_weight(FontWeight::NORMAL)
        .font_features(crate::theme::tnum())
        .text_color(p.text_2);
    let bar_and_pct = |cell: gpui_kit::Stateful<Div>, s: f64, fill| {
        cell.child(
            div().w(px(34.)).flex_shrink_0().child(
                crate::views::tablo::meters::meter(s as f32, 3., fill, p.piece_miss).w_full(),
            ),
        )
        .child(
            div()
                .w(px(pct_w))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child(percent(s)),
        )
    };
    let (cell, said) = match progress {
        Progress::Skipped => (cell.text_color(p.text_3).child(L("skipped", "не качаем")), None),
        Progress::Deleted => (
            cell.text_color(p.text_3).child(L("deleted", "удалён")),
            Some(deleted_words().to_owned()),
        ),
        Progress::Unknown => (cell, None),
        Progress::Done => (
            cell.text_color(p.text_3).child(icon(glyph::CHECK, 12.)),
            Some(L("All here", "Есть целиком").to_owned()),
        ),
        Progress::Part(s) => (bar_and_pct(cell, s, p.text), Some(percent(s))),
        Progress::Waiting => (cell.text_color(p.text_3).child(L("waiting", "ждёт")), None),
        Progress::Checking(Some(s)) => (
            bar_and_pct(cell.text_color(p.amber), s, p.amber),
            Some(percent(s)),
        ),
        Progress::Checking(None) => (
            cell.text_color(p.amber).child(L("checking", "проверка")),
            None,
        ),
        Progress::Unreadable => (
            cell.text_color(p.red).child(L("unreadable", "не читается")),
            None,
        ),
        Progress::Longer(_) | Progress::Unsure | Progress::Damaged | Progress::Missing => {
            let (word, wrong) = found_word(progress).unwrap_or_default();
            // Whole, and more than that.
            let tick = matches!(progress, Progress::Longer(_))
                .then(|| div().text_color(p.text_3).child(icon(glyph::CHECK, 12.)));
            let cell = cell.text_color(if wrong { p.red } else { p.text_2 }).gap(px(6.));
            (cell.children(tick).child(word), None)
        }
    };
    match tip.or(said) {
        Some(t) => cell.tooltip(ui::tip(t)),
        None => cell,
    }
}

/// Issue #9, the end of Tablo's line of the file the check reads now: the «checking» mark and the
/// share of it read (a quick check says none), right-aligned in the room of the size and the bar,
/// so the percents and the sizes of the other lines stay in their columns.
pub(super) fn reading_cell(
    idx: u32,
    read: Option<f64>,
    tip: Option<String>,
    p: &Palette,
) -> gpui_kit::Stateful<Div> {
    let pct_w = 38. * scale();
    let cell = div()
        .id(SharedString::from(format!("ft-p-{idx}")))
        .debug_selector(move || format!("ft-reading-{idx}"))
        .flex_shrink_0()
        .min_w(px(56. * scale() + 8. + 34. + 8. + pct_w))
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.))
        .whitespace_nowrap()
        .text_size(crate::theme::fs(12.))
        .font_weight(FontWeight::NORMAL)
        .font_features(crate::theme::tnum())
        .text_color(p.amber)
        .child(checking_tag(idx, p))
        .children(read.map(|s| {
            div()
                .w(px(pct_w))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child(percent(s))
        }));
    match tip {
        Some(t) => cell.tooltip(ui::tip(t)),
        None => cell,
    }
}

/// The mark of a file of high priority, before how far it is.
pub(super) fn high_mark(idx: u32, p: &Palette) -> gpui_kit::Stateful<Div> {
    div()
        .id(SharedString::from(format!("ft-hi-{idx}")))
        .flex_shrink_0()
        .text_color(p.text_2)
        .child(icon(glyph::UP, 12.))
        .tooltip(ui::tip(L("High priority", "Высокий приоритет")))
}

/// A control in a line of two ([`LINE_OVERHANG`]).
pub(super) fn overhang(control: AnyElement) -> AnyElement {
    div()
        .flex_shrink_0()
        .my(px(-LINE_OVERHANG))
        .child(control)
        .into_any_element()
}

/// `.ft-sz`: a size at the end of a row.
pub(super) fn size_cell(text: String, p: &Palette) -> Div {
    div()
        .ml_auto()
        .flex_shrink_0()
        .flex()
        .justify_end()
        .whitespace_nowrap()
        .text_size(crate::theme::fs(12.))
        .font_weight(FontWeight::NORMAL)
        .font_features(crate::theme::tnum())
        .text_color(p.text_3)
        .child(text)
}
