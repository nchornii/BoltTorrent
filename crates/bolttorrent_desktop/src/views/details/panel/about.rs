//! The rest of «Обзор»: how long to seed, the files, where they lie and what the torrent is.

use super::*;
use crate::theme::Words as _;

/// A value and a quieter tail: "41 GB · 3.4 copies".
/// When it was added: how long ago within a day, the date alone further back. Together they said
/// the day twice («вт, 22 дек · сегодня в 07:49»).
pub(in crate::views::details) fn added_words(at: u64, now: u64) -> String {
    if now.saturating_sub(at) < 86_400 {
        ago(at, now)
    } else {
        crate::format::day(local(at).date_naive())
    }
}

impl DetailsView {
    /// How far it is seeded after the download, changed right there.
    pub(super) fn seed_to_row(&self, t: &Torrent, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let steps = [(Some(1.), "1×"), (Some(2.), "2×"), (Some(3.), "3×"), (None, "∞")];
        let same = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < 1e-3,
            _ => false,
        };
        let mut seg = ui::seg(p);
        for (i, (to, label)) in steps.into_iter().enumerate() {
            let of = t.clone();
            let mut b = ui::seg_button(
                SharedString::from(format!("panel-ratio-{i}")),
                label,
                same(t.ratio_limit, to),
                p,
            )
            .debug_selector(move || format!("panel-ratio-{i}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_ratio(&of, to, cx);
            }));
            if to.is_none() {
                b = b.tooltip(ui::tip(L("no limit", "без предела")));
            }
            seg = seg.child(b);
        }
        // Another limit than these (its own, 0) is said in words over them.
        let own = (!steps.iter().any(|s| same(s.0, t.ratio_limit)))
            .then(|| super::super::many::seed_to(t.ratio_limit));
        let value = div()
            .debug_selector(|| "panel-seed-seg".into())
            .col()
            .gap(px(4.))
            .children(own)
            .child(seg.w_full());
        let label = div()
            .debug_selector(|| "panel-seed-label".into())
            .flex_shrink_0()
            .text_color(p.text_2)
            .child(L("Seed up to", "Раздавать до"));
        let row = div()
            .debug_selector(|| "panel-seed-to".into())
            .py(px(6.))
            .border_b_1()
            .border_color(p.line)
            .text_size(theme::fs(12.5));
        if self.tight() {
            row.col().gap(px(6.)).child(label).child(value).into_any_element()
        } else {
            row.row(12.)
                .child(label.w(px(label_w())))
                .child(value.rest())
                .into_any_element()
        }
    }

    /// How many files it has and how many of them are wanted; a press opens them.
    fn files_row(
        &self,
        t: &Torrent,
        files: &[crate::api::FileRow],
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (all, wanted) = (files.len(), files.iter().filter(|f| f.included).count());
        let mut said = if wanted == all {
            count(all as u64, ["file", "files"], ["файл", "файла", "файлов"])
        } else {
            Lf!("{wanted} of {all} chosen", "выбрано {wanted} из {all}")
        };
        if t.selected_bytes != t.total_bytes {
            let (a, b) = (bytes(t.selected_bytes), bytes(t.total_bytes));
            said += &Lf!(" · {a} of {b}", " · {a} из {b}");
        }
        let open = ib("panel-to-files".into(), "chevron-right", L("Show the files", "Показать файлы"), p)
            .debug_selector(|| "panel-to-files".into())
            .on_click(cx.listener(|this, _, _, cx| this.turn_to(DetailsTab::Files, cx)))
            .into_any_element();
        let value = div().text_color(p.text).font_features(theme::tnum()).child(said);
        line(L("Files", "Файлы"), value.into_any_element(), vec![open], self.tight(), p)
    }

    /// Where it lies: the folder, and its file, or how many there are.
    pub(in crate::views::details) fn panel_where(
        &self,
        t: &Torrent,
        p: &Palette,
        top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (f1, f2) = (t.folder.clone(), t.folder.clone());
        let tight = self.tight();
        let line = |label: &str, value, buttons| line(label, value, buttons, tight, p);
        let mut items = vec![line(
            L("Folder", "Папка"),
            mono("panel-folder-path", t.folder.clone(), p),
            vec![
                ib(
                    "panel-reveal".into(),
                    "folder-open",
                    L("Open folder", "Открыть папку"),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let f = f1.clone();
                    this.fire(
                        L("Couldn't open the folder", "Не удалось открыть папку"),
                        move |b| b.reveal(&f),
                        cx,
                    );
                }))
                .into_any_element(),
                ib(
                    "panel-copy-path".into(),
                    if self.path_copied { "check" } else { "copy" },
                    L("Copy the path", "Скопировать путь"),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(f2.clone()));
                    this.flash(|this, v| this.path_copied = v, cx);
                }))
                .into_any_element(),
            ],
        )];
        if let Some(f) = self
            .files
            .as_ref()
            .filter(|f| f.len() == 1)
            .and_then(|f| f.first())
        {
            let name = f.path.last().cloned().unwrap_or_default();
            items.push(line(
                L("File", "Файл"),
                div()
                    .id("panel-file")
                    .flex()
                    .gap(px(6.))
                    .child(div().min_w_0().truncate().child(name.clone()))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(p.text_3)
                            .font_features(theme::tnum())
                            .child(bytes(f.length)),
                    )
                    .tooltip(ui::tip(f.path.join(std::path::MAIN_SEPARATOR_STR)))
                    .into_any_element(),
                Vec::new(),
            ));
        }
        if let Some(files) = self.files.as_ref().filter(|f| f.len() > 1) {
            items.push(self.files_row(t, files, p, cx));
        }
        sec(L("Location", "Где лежит"), None, top, p)
            .child(rows(items, p))
            .into_any_element()
    }

    /// The technical rest: the hash, the links and the facts of the .torrent file.
    pub(super) fn panel_about(&self, t: &Torrent, p: &Palette, top: f32, cx: &mut Context<Self>) -> AnyElement {
        let (h1, h2, h3) = (t.info_hash.clone(), t.info_hash.clone(), t.info_hash.clone());
        let (folder, name) = (t.folder.clone(), t.name.clone());
        let tight = self.tight();
        let line = |label: &str, value, buttons| line(label, value, buttons, tight, p);
        let mut items: Vec<AnyElement> = Vec::new();
        items.push(line(
            L("Hash", "Хеш"),
            mono("panel-hash", t.info_hash.clone(), p),
            vec![
                ib(
                    "panel-copy-hash".into(),
                    if self.hash_copied { "check" } else { "copy" },
                    L("Copy hash", "Скопировать хеш"),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(h1.clone()));
                    this.flash(|this, v| this.hash_copied = v, cx);
                }))
                .into_any_element(),
            ],
        ));
        items.push(line(
            L("Link", "Ссылка"),
            div()
                .truncate()
                .text_color(p.text_2)
                .child("magnet, .torrent")
                .into_any_element(),
            vec![
                ib(
                    "panel-magnet".into(),
                    if self.magnet_copied {
                        "check"
                    } else {
                        "magnet"
                    },
                    L("Copy magnet link", "Скопировать magnet-ссылку"),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.copy_magnet(h2.clone(), cx)))
                .into_any_element(),
                ib(
                    "panel-save-torrent".into(),
                    "save",
                    L("Save .torrent…", "Сохранить .torrent…"),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.save_torrent(h3.clone(), &folder, &name, cx)
                }))
                .into_any_element(),
            ],
        ));
        let title = L("About the torrent", "О торренте");
        let Some(info) = &self.info else {
            return sec(title, None, top, p).child(rows(items, p)).into_any_element();
        };
        if let Some(at) = info.creation_unix {
            let d = local(at);
            items.push(
                row(
                    L("Created", "Создана"),
                    format!(
                        "{} {}",
                        crate::format::day(d.date_naive()),
                        chrono::Datelike::year(&d)
                    ),
                    p,
                )
                .into_any_element(),
            );
        }
        if let Some(by) = &info.created_by {
            items.push(row(L("Created with", "Чем создана"), by.clone(), p).into_any_element());
        }
        let pieces = count(
            u64::from(info.pieces),
            ["piece", "pieces"],
            ["кусок", "куска", "кусков"],
        );
        let len = bytes(info.piece_length);
        items.push(
            row(
                L("Pieces", "Куски"),
                Lf!("{pieces} of {len}", "{pieces} по {len}"),
                p,
            )
            .into_any_element(),
        );
        if t.web_seeds > 0 {
            items.push(
                row(
                    L("HTTP sources", "HTTP-источники"),
                    t.web_seeds.to_string(),
                    p,
                )
                .into_any_element(),
            );
        }
        if info.private {
            let what = L("yes: no DHT and no peer exchange", "да: без DHT и обмена пирами");
            items.push(row(L("Private", "Закрытая"), what, p).into_any_element());
        }
        for (k, v) in super::super::v2::v2_facts(&t.info_hash, info) {
            items.push(row(k, v, p).into_any_element());
        }
        // The comment under its label, the column's whole width: beside a 96 px label a link of
        // a tracker's forum would break into a letter or two a line.
        if let Some(c) = self.comment_text("pn-comment", p, cx) {
            items.push(
                div()
                    .col()
                    .gap(px(3.))
                    .py(px(6.))
                    .border_b_1()
                    .border_color(p.line)
                    .text(12.5, 17.)
                    .child(div().text_color(p.text_2).child(L("Comment", "Комментарий")))
                    .child(div().text_color(p.text).child(c))
                    .into_any_element(),
            );
        }
        sec(title, None, top, p).child(rows(items, p)).into_any_element()
    }
}
