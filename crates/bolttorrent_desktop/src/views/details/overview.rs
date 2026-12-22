//! The Overview tab (`Overview` and `TorrentInfoBlock` of Details.tsx / TorrentOptions.tsx):
//! the error, the story line, the piece map, the numbers, the ratio limit, the folder, the
//! info hash and the facts of the .torrent file with its magnet link.

use chrono::Datelike as _;
use gpui_kit::{
    AnyElement, AsyncApp, ClipboardItem, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, WeakEntity,
    Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, ShareAction, Torrent},
    format::{ago, bytes, count, day, local, percent, ratio, speed},
    i18n::L,
    present::{copies, line, state_word, tone},
    theme::{Palette, glyph},
    views::explain::{Explain, Term},
};

use super::{
    DetailsView, l2, pieces::piece_map, ui, ui::Variant, ui::button, ui::icon_button, unix_now,
};

/// The width of the share limit's buttons (1× 2× 3× ∞) beside their words, and the gap between.
const RATIO_SEG_W: f32 = 180.;
const RATIO_GAP: f32 = 12.;

/// `ratioLabel` of Side.tsx.
fn ratio_label(r: Option<f32>) -> String {
    match r {
        None => L("no limit", "без предела").to_owned(),
        Some(r) => ratio(r as f64),
    }
}

/// What happens at the ratio limit, by the action in effect. `every`: only once every limit
/// that is set is reached.
fn ratio_note(t: &Torrent, every: bool) -> String {
    let r = ratio_label(t.ratio_limit);
    let more = every && (t.seed_time_limit_mins.is_some() || t.inactive_limit_mins.is_some());
    let (then, en, ru) = match t.share_action {
        ShareAction::Stop => ("seeding stops", "by itself", "раздача остановится сама"),
        ShareAction::Remove => (
            "the torrent leaves the list",
            "by itself; its files stay",
            "раздача сама уйдёт из списка, файлы останутся",
        ),
        ShareAction::RemoveWithFiles => (
            "the torrent leaves the list",
            "by itself, together with its files",
            "раздача сама уйдёт из списка вместе с файлами",
        ),
        ShareAction::SuperSeed => (
            "super seeding switches on",
            "by itself",
            "суперсид включится сам",
        ),
    };
    let (when_en, when_ru) = if more {
        (
            "once this much is uploaded and the other limits are reached too",
            "когда отдадим столько и достигнем остальных пределов",
        )
    } else {
        ("once this much is uploaded", "когда отдадим столько")
    };
    l2(
        format!("Ratio limit {r}: {when_en}, {then} {en}."),
        format!("Предел {r}: {when_ru}, {ru}."),
    )
}

/// How much of a download is here, «1.2 GB · 41 %»; a dash while its files wait for a check (the
/// share it had would read as found, 0 % as lost).
fn downloaded(t: &Torrent) -> String {
    if crate::present::share_unknown(t) {
        return "—".to_owned();
    }
    let share = t.progress_bytes as f64 / t.selected_bytes.max(1) as f64;
    format!("{} · {}", bytes(t.progress_bytes), percent(share))
}

/// The rows of the numbers list, in Details.tsx's order.
pub fn kv_rows(t: &Torrent, now: u64) -> Vec<(String, String)> {
    let mut kv: Vec<(String, String)> = Vec::new();
    let size = if t.selected_bytes != t.total_bytes {
        let (a, b) = (bytes(t.selected_bytes), bytes(t.total_bytes));
        l2(format!("{a} of {b}"), format!("{a} из {b}"))
    } else {
        bytes(t.total_bytes)
    };
    kv.push((L("Size", "Размер").into(), size));
    if t.kind == Kind::Intake && !t.finished {
        kv.push((L("Downloaded", "Скачано").into(), downloaded(t)));
        kv.push((L("Download speed", "Приём").into(), speed(t.down_bps)));
        if let Some(eta) = t.eta_secs.filter(|_| t.down_bps > 0) {
            kv.push((L("Time left", "Осталось").into(), crate::format::eta(eta)));
        }
    }
    kv.push((
        L("Uploaded", "Отдано").into(),
        format!("{} · {}", bytes(t.uploaded_bytes), ratio(copies(t))),
    ));
    kv.push((L("Upload speed", "Отдача").into(), speed(t.up_bps)));
    let swarm = match t.seeders {
        Some(s) => {
            let l = t.leechers.unwrap_or(0);
            l2(
                format!("swarm: {s} seeding, {l} downloading"),
                format!("в рое {s} раздают, {l} качают"),
            )
        }
        None => L(
            "the tracker hasn't reported the swarm size yet",
            "трекер ещё не сказал, сколько в рое",
        )
        .to_owned(),
    };
    kv.push((
        L("Peers", "Пиры").into(),
        format!(
            "{} {} · {swarm}",
            t.peers_connected,
            L("connected", "подключено")
        ),
    ));
    kv.push((L("Added", "Добавлено").into(), ago(t.added_unix, now)));
    if let Some(at) = t.finished_unix {
        kv.push((L("Completed", "Скачано").into(), ago(at, now)));
    }
    if let Some(at) = t.first_copy_unix {
        kv.push((
            L("First copy uploaded", "Первая копия").into(),
            ago(at, now),
        ));
    }
    kv
}

/// `.dt-path` / `.dt-hash`: a grey bar with a text and a button at its end.
fn bar(text: AnyElement, action: AnyElement, p: &Palette) -> gpui_kit::Div {
    div()
        .mt(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .py(px(6.))
        .pl(px(12.))
        .pr(px(4.))
        .rounded(crate::theme::r(8.))
        .bg(p.raise_2)
        .text_size(crate::theme::fs(12.))
        .child(div().flex_1().min_w_0().truncate().child(text))
        .child(action)
}

impl DetailsView {
    /// The map of the pieces here; while the files wait for a check, the note that it comes
    /// after one (a count of the pieces found so far would read as all there is).
    pub(super) fn piece_map_of(&self, t: &Torrent, p: &Palette) -> AnyElement {
        if crate::present::share_unknown(t) {
            return piece_map(None, true, p.k, p);
        }
        piece_map(self.haves.as_ref(), self.haves_failed, p.k, p)
    }

    pub(super) fn render_overview(
        &mut self,
        t: &Torrent,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = unix_now();
        let mut body = div().pt(px(14.)).px(px(18.)).pb(px(20.)).flex().flex_col();
        if let Some(e) = &t.error {
            body = body.child(
                div()
                    .mb(px(10.))
                    .py(px(10.))
                    .px(px(12.))
                    .rounded(crate::theme::r(8.))
                    .bg(ui::mix_over(p.red, gpui_kit::transparent_black(), 0.12))
                    .text_color(p.red)
                    .text_size(crate::theme::fs(13.))
                    .child(crate::present::engine_text(e)),
            );
        }
        if let Some(note) = &t.note {
            // It does not stop the download: said like a warning, not an error.
            body = body.child(
                div()
                    .mb(px(10.))
                    .py(px(10.))
                    .px(px(12.))
                    .rounded(crate::theme::r(8.))
                    .bg(ui::mix_over(p.amber, gpui_kit::transparent_black(), 0.12))
                    .text_color(p.text)
                    .text_size(crate::theme::fs(13.))
                    .child(crate::present::engine_text(note)),
            );
        }
        body = body
            .child(
                div()
                    .text_size(crate::theme::fs(13.))
                    .line_height(crate::theme::fs(18.6))
                    .text_color(p.text_2)
                    .child(line(t, None)),
            )
            .child(
                ui::h4(L("Pieces", "Куски"), 14., p)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(Explain::new("ov-pieces", &[Term::Piece], p)),
            )            .child(self.piece_map_of(t, p))
            .children(self.availability_block(t, p));

        let size_val = if t.selected_bytes != t.total_bytes {
            let (a, b) = (bytes(t.selected_bytes), bytes(t.total_bytes));
            l2(format!("{a} / {b}"), format!("{a} / {b}"))
        } else {
            bytes(t.total_bytes)
        };
        let (io_label, io_val) = if t.kind == Kind::Intake && !t.finished {
            (L("Downloaded", "Скачано"), downloaded(t))
        } else {
            (
                L("Uploaded", "Отдано"),
                format!("{} · {}", bytes(t.uploaded_bytes), ratio(copies(t))),
            )
        };
        let (sp_label, sp_val) = if t.kind == Kind::Intake && !t.finished {
            (L("Download", "Приём"), speed(t.down_bps))
        } else {
            (L("Upload", "Отдача"), speed(t.up_bps))
        };
        let peers_val = match t.seeders {
            Some(s) => format!("{} ({s}↑)", t.peers_connected),
            None => t.peers_connected.to_string(),
        };
        let kpi_card = |label: &str,
                        val: String,
                        accent: Option<gpui_kit::Hsla>,
                        help: Option<Explain>| {
            div()
                .flex_1()
                .min_w_0()
                .px(px(14.))
                .py(px(10.))
                .rounded(crate::theme::r(14.))
                .bg(p.bg)
                .border_1()
                .border_color(p.line)
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(crate::theme::fs(11.))
                        .text_color(p.text_3)
                        .child(label.to_owned())
                        .children(help),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .when_some(accent, |d, c| {
                            d.child(div().size(px(6.)).rounded_full().bg(c))
                        })
                        .child(
                            div()
                                .truncate()
                                .font_family(crate::theme::font_display())
                                .text_size(crate::theme::fs(16.))
                                .line_height(crate::theme::fs(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text)
                                .child(val),
                        ),
                )
        };
        body = body.child(
            div()
                .mt(px(12.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(kpi_card(L("Size", "Размер"), size_val, None, None))
                        .child(kpi_card(io_label, io_val, None, None)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(kpi_card(
                            sp_label,
                            sp_val,
                            if t.up_bps > 0 || t.down_bps > 0 {
                                Some(p.k)
                            } else {
                                None
                            },
                            None,
                        ))
                        .child(kpi_card(
                            L("Peers", "Пиры"),
                            peers_val,
                            None,
                            Some(
                                Explain::new("ov-peers", &[Term::Peer, Term::Seed], p).note(L(
                                    "Connected now; in brackets, the seeds the tracker counts.",
                                    "Подключено сейчас; в скобках — сколько сидов насчитал трекер.",
                                )),
                            ),
                        )),
                ),
        );

        let mut rows: Vec<(String, AnyElement)> = vec![(
            L("Status", "Состояние").into(),
            div()
                .text_color(ui::tone_text(p, tone(t)))
                .child(state_word(t))
                .into_any_element(),
        )];
        rows.extend(
            kv_rows(t, now)
                .into_iter()
                .map(|(k, v)| (k, div().child(v).into_any_element())),
        );
        body = body.child(
            div()
                .mt(px(10.))
                .rounded(crate::theme::r(10.))
                .bg(p.raise)
                .border_1()
                .border_color(p.line)
                .px(px(12.))
                .py(px(4.))
                .child(ui::kv_list(rows, p).mt_0()),
        );

        if t.kind == Kind::Intake {
            body = body.child(self.render_ratio(t, p, window, cx));
        }

        let folder = t.folder.clone();
        body = body.child(bar(
            div()
                .id("dt-folder")
                .child(t.folder.clone())
                .tooltip(ui::tip(t.folder.clone()))
                .into_any_element(),
            icon_button(
                "dt-reveal",
                glyph::FOLDER_OPEN,
                false,
                L("Open folder", "Открыть папку"),
                p,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let f = folder.clone();
                this.fire(
                    L("Couldn't open the folder", "Не удалось открыть папку"),
                    move |b| b.reveal(&f),
                    cx,
                );
            }))
            .into_any_element(),
            p,
        ));
        let hash = t.info_hash.clone();
        body = body.child(bar(
            div()
                .font_family(crate::theme::font_mono())
                .text_size(crate::theme::fs(12.))
                .text_color(p.text_2)
                .child(t.info_hash.clone())
                .into_any_element(),
            icon_button(
                "dt-copy-hash",
                if self.hash_copied {
                    glyph::CHECK
                } else {
                    glyph::COPY
                },
                false,
                L("Copy hash", "Скопировать хеш"),
                p,
            )
            .when(self.hash_copied, |this| this.text_color(p.green))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(hash.clone()));
                this.flash(|this, v| this.hash_copied = v, cx);
            }))
            .into_any_element(),
            p,
        ));

        body = body.children(self.render_info(t, p, cx));

        if t.kind == Kind::Intake && t.finished && t.ratio_limit.is_some() {
            let every = self
                .model
                .read(cx)
                .snap
                .as_deref()
                .is_some_and(|s| s.settings.share.match_all);
            body = body.child(ui::note(ratio_note(t, every), p));
        }
        body.children(self.comment_menu_layer(window, p, cx))
            .into_any_element()
    }

    /// `.dt-ratio`: "After download, seed up to" and 1× 2× 3× ∞.
    pub(super) fn render_ratio(
        &self,
        t: &Torrent,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices: [(Option<f32>, &str); 4] = [
            (Some(1.), "1×"),
            (Some(2.), "2×"),
            (Some(3.), "3×"),
            (None, "∞"),
        ];
        let same = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < 1e-3,
            _ => false,
        };
        let label = L("After download, seed up to", "Раздавать после загрузки до");
        // Beside the buttons while the words fit there on one line; else on a line of their own
        // above them, rather than a word to a line or a word broken in two in a narrow panel.
        // Classic's pane has its padding on both sides of it.
        let room = self.room.unwrap_or_else(|| self.pane_width(window, cx) - 32.);
        let above = {
            let words = crate::views::tablo::text_width(
                window,
                label,
                crate::theme::fs(13.),
                FontWeight::NORMAL,
            );
            words + RATIO_GAP + RATIO_SEG_W > room
        };
        let mut seg = ui::seg(p)
            .map(|d| if above { d.w_full() } else { d.w(px(RATIO_SEG_W)) })
            .flex_shrink_0();
        for (i, (v, label)) in choices.into_iter().enumerate() {
            let h = t.info_hash.clone();
            let mut b = ui::seg_button(
                SharedString::from(format!("dt-ratio-{i}")),
                label,
                same(t.ratio_limit, v),
                p,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let h = h.clone();
                this.fire(
                    L(
                        "Couldn't change the ratio limit",
                        "Не удалось сменить предел раздачи",
                    ),
                    move |b| b.set_ratio(&h, v),
                    cx,
                );
            }));
            if v.is_none() {
                b = b.tooltip(ui::tip(L("no limit", "без предела")));
            }
            seg = seg.child(b);
        }
        let words = div()
            .debug_selector(|| "dt-ratio-label".to_owned())
            .min_w_0()
            .child(label);
        div()
            .mt(px(14.))
            .flex()
            .map(|d| {
                if above {
                    d.flex_col().gap(px(8.)).child(words)
                } else {
                    // The words wrap rather than push the buttons past the column's edge.
                    d.items_center()
                        .justify_between()
                        .gap(px(RATIO_GAP))
                        .child(words.flex_1())
                }
            })
            .text_size(crate::theme::fs(13.))
            .text_color(p.text_2)
            .child(seg.debug_selector(|| "dt-ratio-seg".to_owned()))
            .into_any_element()
    }

    /// "About the torrent": facts from the .torrent file and its magnet link.
    fn render_info(&self, t: &Torrent, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let info = self.info.as_ref()?;
        let mut rows: Vec<(String, AnyElement)> = Vec::new();
        let text = |s: String| div().child(s).into_any_element();
        if let Some(at) = info.creation_unix {
            let d = local(at);
            rows.push((
                L("Created", "Создан").into(),
                text(format!("{} {}", day(d.date_naive()), d.year())),
            ));
        }
        if let Some(by) = &info.created_by {
            rows.push((L("Created with", "Чем создан").into(), text(by.clone())));
        }
        let pieces = count(
            info.pieces as u64,
            ["piece", "pieces"],
            ["кусок", "куска", "кусков"],
        );
        let len = bytes(info.piece_length);
        rows.push((
            L("Pieces", "Куски").into(),
            text(l2(
                format!("{pieces} of {len}"),
                format!("{pieces} по {len}"),
            )),
        ));
        if t.web_seeds > 0 {
            // «1 HTTP-источник», «2 HTTP-источника», «5 HTTP-источников».
            let n = count(
                u64::from(t.web_seeds),
                ["HTTP source", "HTTP sources"],
                ["HTTP-источник", "HTTP-источника", "HTTP-источников"],
            );
            rows.push((
                L("Web seeds", "Веб-сиды").into(),
                text(l2(
                    format!("{n}, used while downloading"),
                    format!("{n}, качаем и с них"),
                )),
            ));
        }
        if info.private {
            rows.push((
                L("Private", "Закрытый").into(),
                text(
                    L(
                        "yes: no DHT and no peer exchange",
                        "да: без DHT и обмена пирами",
                    )
                    .into(),
                ),
            ));
        }
        if let Some(c) = self.comment_text("dt-comment", p, cx) {
            rows.push((L("Comment", "Комментарий").into(), c));
        }
        for (k, v) in super::v2::v2_facts(&t.info_hash, info) {
            rows.push((
                k.into(),
                div()
                    .font_family(crate::theme::font_mono())
                    .text_size(crate::theme::fs(12.))
                    .child(v)
                    .into_any_element(),
            ));
        }
        let h = t.info_hash.clone();
        let copied = self.magnet_copied;
        Some(
            div()
                .flex()
                .flex_col()
                .items_start()
                .child(ui::h4(L("About the torrent", "О торренте"), 14., p))
                .child(
                    div()
                        .mt(px(10.))
                        .rounded(crate::theme::r(10.))
                        .bg(p.raise)
                        .border_1()
                        .border_color(p.line)
                        .px(px(12.))
                        .py(px(4.))
                        .w_full()
                        .child(ui::kv_list(rows, p).mt_0()),
                )
                .child(
                    div().mt(px(8.)).child(
                        button(
                            "dt-magnet",
                            Variant::Ghost,
                            true,
                            Some(if copied { glyph::CHECK } else { glyph::MAGNET }),
                            if copied {
                                L("Copied", "Скопировано")
                            } else {
                                L("Copy magnet link", "Скопировать magnet-ссылку")
                            },
                            false,
                            p,
                        )
                        .when(copied, |this| this.text_color(p.green))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.copy_magnet(h.clone(), cx)),
                        ),
                    ),
                )
                .into_any_element(),
        )
    }

    /// Copies the torrent's magnet link; the button says "Copied" for a moment.
    pub(super) fn copy_magnet(&mut self, h: String, cx: &mut Context<Self>) {
        let task = self.call(
            L(
                "Couldn't make the magnet link",
                "Не удалось получить magnet-ссылку",
            ),
            move |b| b.magnet_link(&h),
            cx,
        );
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Some(link) = task.await {
                let _ = this.update(cx, |this, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(link));
                    this.flash(|this, v| this.magnet_copied = v, cx);
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{Backend, demo::DemoBackend},
        i18n::{Lang, TEST_LOCK, set_lang},
    };

    #[test]
    fn numbers_follow_the_react_order() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let demo = DemoBackend::without_clock(Default::default());
        let snap = futures::executor::block_on(demo.snapshot()).unwrap();
        let arch = snap
            .torrents
            .iter()
            .find(|t| t.name.starts_with("Arch"))
            .unwrap();
        let keys: Vec<String> = kv_rows(arch, unix_now()).into_iter().map(|r| r.0).collect();
        assert_eq!(&keys[..3], ["Size", "Downloaded", "Download speed"]);
        // "Time left" only while something comes in.
        let after = if arch.down_bps > 0 && arch.eta_secs.is_some() {
            4
        } else {
            3
        };
        assert_eq!(keys[after], "Uploaded");
        let blender = snap
            .torrents
            .iter()
            .find(|t| t.name.starts_with("Blender"))
            .unwrap();
        let rows = kv_rows(blender, unix_now());
        assert_eq!(rows[0].0, "Size");
        assert_eq!(rows[1].0, "Uploaded");
        assert!(
            rows.iter()
                .any(|r| r.0 == "Peers" && r.1.starts_with("5 connected · "))
        );
        assert_eq!(ratio_label(None), "no limit");
    }

    /// The note under a finished download names what its limit does to it.
    #[test]
    fn the_ratio_note_tells_of_a_removal() {
        use crate::{api::StateName, views::list::sort::tests::torrent};
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let mut t = torrent("t", Kind::Intake, StateName::Seeding);
        t.ratio_limit = Some(2.);
        (t.seed_time_limit_mins, t.inactive_limit_mins) = (Some(60), None);
        t.share_action = ShareAction::Stop;
        assert!(ratio_note(&t, false).contains("остановится"));
        t.share_action = ShareAction::RemoveWithFiles;
        let note = ratio_note(&t, false);
        assert!(note.contains("уйдёт из списка вместе с файлами"), "{note}");
        assert!(!note.contains("остальных"), "{note}");
        assert!(ratio_note(&t, true).contains("остальных пределов"));
        set_lang(Lang::En);
    }
}
