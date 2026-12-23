//! What helps a torrent in trouble: the buttons of its details and the plate of what a look for its files found.

use super::*;
use crate::theme::Words as _;

/// The way out of an error is the folder of the files: they went missing or changed (Air's
/// errors all are), so the torrent is pointed at where they are now. Another error of a
/// download (a full disk) moves its files.
fn files_astray(t: &Torrent) -> bool {
    t.kind == Kind::Air || t.error.as_deref().is_some_and(crate::present::files_missing)
}

/// What mends a torrent in error: "Use existing folder…" when its files are not where the list
/// has them (checked there by reading, nothing moved), else a download's files are moved.
pub fn mend_label(t: &Torrent) -> &'static str {
    if t.direct.is_some() {
        L("Try again", "Попробовать ещё раз")
    } else if files_astray(t) {
        crate::views::dialogs::use_folder::label()
    } else {
        L("Move files…", "Перенести файлы…")
    }
}

/// The same in fewer words, for the column at its narrowest.
pub(super) fn mend_short(t: &Torrent) -> &'static str {
    if t.direct.is_some() {
        L("Try again", "Ещё раз")
    } else if files_astray(t) {
        crate::views::dialogs::use_folder::short_label()
    } else {
        L("Move…", "Перенести…")
    }
}

/// Asks for the folder and does what `mend_label` says.
pub fn mend<V: 'static>(model: &Entity<AppModel>, t: &Torrent, cx: &mut Context<V>) {
    let (model, h) = (model.clone(), t.info_hash.clone());
    if t.direct.is_some() {
        // Its server is asked again (issue #46).
        crate::views::list::actions::set_paused(&model, vec![h], false, cx);
    } else if files_astray(t) {
        crate::views::dialogs::use_folder::use_folder_dialog(model, vec![h], cx);
    } else {
        crate::views::dialogs::move_storage_dialog(model, h, |_: &mut V, _, _| {}, cx);
    }
}

impl DetailsView {
    pub(super) fn mend_label(t: &Torrent) -> &'static str {
        mend_label(t)
    }

    pub(super) fn mend(&self, t: &Torrent, cx: &mut Context<Self>) {
        mend(&self.model, t, cx);
    }

    /// The ways out of an error, under its words: the folder (`folder`: where no wide button says
    /// it), checking the files again (after they were put back by hand), and for ones that are
    /// gone, downloading them again.
    pub(super) fn mend_buttons(
        &self,
        t: &Torrent,
        folder: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (t1, h) = (t.clone(), t.info_hash.clone());
        let tight = self.tight();
        let label = Self::mend_label(t);
        let again = t.error.as_deref().is_some_and(crate::present::files_gone).then(|| h.clone());
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .when(folder, |d| d.child(
                button(
                    SharedString::from(format!("mend-folder-{h}")),
                    Variant::Ghost,
                    true,
                    Some(glyph::FOLDER_OPEN),
                    if tight { mend_short(t) } else { label },
                    false,
                    p,
                )
                .when(tight, |d| d.tooltip(ui::tip(label)))
                .debug_selector(|| "mend-folder".into())
                .on_click(cx.listener(move |this, _, _, cx| this.mend(&t1, cx)))
            ))
            .child(
                button(
                    SharedString::from(format!("mend-check-{h}")),
                    Variant::Ghost,
                    true,
                    Some(glyph::RECHECK),
                    L("Check again", "Проверить снова"),
                    false,
                    p,
                )
                .debug_selector(|| "mend-check".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(
                        L("Couldn't start the check", "Не удалось начать проверку"),
                        move |b| b.recheck(&h),
                        cx,
                    );
                })),
            )
            .children(again.map(|h| {
                button(
                    SharedString::from(format!("mend-again-{h}")),
                    Variant::Ghost,
                    true,
                    Some(glyph::DOWNLOAD),
                    crate::views::dialogs::again::label(),
                    false,
                    p,
                )
                .debug_selector(|| "mend-again".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.model.update(cx, |m, cx| crate::views::dialogs::again::ask(m, h, cx));
                }))
            }))
            .into_any_element()
    }

    /// A download pointed at a folder that holds a part of its files (issue #14): what its check
    /// found there, and the ways on: another folder, and (`rest`: where no wide button says it)
    /// downloading the rest into that one.
    pub(super) fn found_plate(
        &self,
        t: &Torrent,
        rest: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use crate::views::dialogs::use_folder;
        let found = t.found_part.as_ref()?;
        let tight = self.tight();
        let (h1, h2) = (t.info_hash.clone(), t.info_hash.clone());
        let words = Lf!(
            "{found}. The rest is not downloaded until you say so.",
            "{found}. Недостающее не качается, пока вы не скажете.",
            found = use_folder::found_words(found),
        );
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .when(rest, |d| d.child(
                button(
                    SharedString::from(format!("found-rest-{h1}")),
                    Variant::Primary,
                    true,
                    Some(glyph::DOWNLOAD),
                    if tight { use_folder::short_rest_label() } else { use_folder::rest_label() },
                    false,
                    p,
                )
                .when(tight, |d| d.tooltip(ui::tip(use_folder::rest_label())))
                .debug_selector(|| "found-rest".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h1.clone();
                    this.model.update(cx, |m, cx| use_folder::download_rest(m, h, cx));
                })),
            ))
            .child(
                button(
                    SharedString::from(format!("found-other-{h2}")),
                    Variant::Ghost,
                    true,
                    Some(glyph::FOLDER_OPEN),
                    if tight { use_folder::short_label() } else { use_folder::label() },
                    false,
                    p,
                )
                .when(tight, |d| d.tooltip(ui::tip(use_folder::label())))
                .debug_selector(|| "found-other".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let model = this.model.clone();
                    use_folder::use_folder_dialog(model, vec![h2.clone()], cx);
                })),
            );
        Some(
            div()
                .id("found-part")
                .py(px(9.))
                .px(px(12.))
                .rounded(theme::r(10.))
                .bg(p.k.opacity(0.1))
                .col()
                .gap(px(9.))
                .child(
                    div()
                        .text(12.5, 17.)
                        .text_color(p.text)
                        .child(words),
                )
                .child(buttons)
                .into_any_element(),
        )
    }
}
