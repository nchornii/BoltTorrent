//! The details of a file from a link (issue #46), in both looks: how much of it is here, where it
//! lies and where it comes from. It has no peers, trackers or pieces, so of the tabs it keeps only
//! those that say something of it.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::{
    DetailsView,
    facts::{self, Fact},
    panel::{added_words, ib, line, mono, row, rows, sec},
};
use crate::theme::Words as _;
use crate::{
    api::{DirectRow, StateName, Torrent},
    format::{ago, bytes, percent, speed},
    i18n::L,
    model::{DetailsTab, PaneTab, unix_now},
    present::{engine_text, how_much},
    theme::{self, Palette},
    views::{list::sort::have_of, tablo::meters},
};

/// The tabs of the panel and the drawer.
pub(super) const TABS: [DetailsTab; 2] = [DetailsTab::Overview, DetailsTab::Options];

/// The tabs of Classic's pane that say something of it.
pub(crate) fn has_tab(tab: PaneTab) -> bool {
    matches!(tab, PaneTab::General | PaneTab::Speed | PaneTab::Options)
}

/// What a pause does to it, where it does not simply go on later.
fn resuming(t: &Torrent, d: &DirectRow) -> Option<&'static str> {
    (!t.finished && !d.resumes && t.progress_bytes > 0).then(|| {
        L(
            "this server can't: after a pause it starts over",
            "сервер не умеет: после паузы начнётся заново",
        )
    })
}

impl DetailsView {
    pub(super) fn file_overview(
        &mut self,
        t: &Torrent,
        d: &DirectRow,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = div().px(px(16.)).pt(px(14.)).pb(px(18.)).col();
        let mut top = 0.;
        if let Some(said) = self.file_trouble(t, d, p) {
            body = body.child(said.mb(px(14.)));
        }
        body = body.child(self.panel_where(t, p, top, cx));
        top = 22.;
        if self.has_chart(t, t.state == StateName::Downloading) {
            body = body.child(self.panel_chart(t, p, top, window, cx));
        }
        let now = unix_now();
        let (h, tight) = (t.info_hash.clone(), self.tight());
        let copy = ib(
            "panel-link".into(),
            if self.magnet_copied { "check" } else { "copy" },
            L("Copy link", "Скопировать ссылку"),
            p,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.copy_magnet(h.clone(), cx)))
        .into_any_element();
        let mut items = vec![
            line(L("From", "Откуда"), mono("panel-host", d.host.clone(), p), vec![copy], tight, p),
        ];
        if let Some(said) = resuming(t, d) {
            items.push(row(L("Resuming", "Докачка"), said, p).into_any_element());
        }
        items.push(row(L("Added", "Добавлен"), added_words(t.added_unix, now), p).into_any_element());
        if let Some(at) = t.finished_unix {
            items.push(row(L("Downloaded", "Скачан"), ago(at, now), p).into_any_element());
        }
        body.child(sec(L("Link", "Ссылка"), None, top, p).child(rows(items, p))).into_any_element()
    }

    /// Why it stands or asks again, in a plate.
    fn file_trouble(&self, t: &Torrent, d: &DirectRow, p: &Palette) -> Option<gpui_kit::Div> {
        // When it is asked again stands in the state's line over it.
        let (ink, title) = match (&t.error, &d.retry) {
            (Some(e), _) => (p.red, engine_text(e)),
            (None, Some(r)) => (p.amber, engine_text(&r.why)),
            _ => return None,
        };
        Some(
            div()
                .debug_selector(|| "file-trouble".into())
                .py(px(9.))
                .px(px(12.))
                .rounded(theme::r(10.))
                .bg(ink.opacity(0.1))
                .text(12.5, 17.)
                .text_color(ink)
                .child(title),
        )
    }

    /// «Общее» of Classic's pane.
    pub(super) fn file_general(
        &mut self,
        t: &Torrent,
        d: &DirectRow,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = unix_now();
        let dash = || "—".to_owned();
        let share = if crate::present::share_unknown(t) { dash() } else { percent(have_of(t)) };
        let running = t.state == StateName::Downloading && t.down_bps > 0;
        let h = t.info_hash.clone();
        let tags = if t.tags.is_empty() { dash() } else { t.tags.join(", ") };
        let of_file = L("Open folder", "Открыть папку").to_owned();
        let folder = t.folder.clone();
        let mut link = vec![
            Fact::new("pane-from", L("From", "Откуда"), d.host.clone())
                .tip(Some(L("Copy link", "Скопировать ссылку").to_owned()))
                .press(move |this, cx| this.copy_magnet(h.clone(), cx)),
        ];
        if let Some(said) = resuming(t, d) {
            link.push(Fact::new("pane-resumes", L("Resuming", "Докачка"), said.to_owned()));
        }
        link.push(Fact::new("pane-added", L("Added", "Добавлен"), ago(t.added_unix, now)));
        if let Some(at) = t.finished_unix {
            link.push(Fact::new("pane-finished", L("Downloaded", "Скачан"), ago(at, now)));
        }
        let left = match &d.retry {
            Some(r) => crate::present::asked_again(r),
            None => t.eta_secs.filter(|_| running).map_or_else(dash, crate::format::eta),
        };
        let groups = vec![
            vec![
                Fact::new("pane-done", L("Downloaded", "Скачано"), if t.finished { bytes(t.total_bytes) } else { how_much(t, d) }),
                Fact::new("pane-left", L("Time left", "Осталось"), left),
                Fact::new("pane-speed", L("Speed", "Скорость"), if running { speed(t.down_bps) } else { dash() }),
            ],
            link,
            vec![
                Fact::new("pane-folder", L("Folder", "Папка"), folder.clone())
                    .tip(Some(format!("{folder}\n{of_file}")))
                    .press(move |this, cx| {
                        let f = folder.clone();
                        this.fire(L("Couldn't open the folder", "Не удалось открыть папку"), move |b| b.reveal(&f), cx);
                    }),
                Fact::new("pane-category", L("Category", "Категория"), t.category.clone().unwrap_or_else(dash)),
                Fact::new("pane-tags", L("Tags", "Метки"), tags),
            ],
        ];
        let w = self.pane_width(window, cx);
        let cols = facts::columns(w, super::pane::text_scale());
        let label = facts::label_w(&groups, window);
        let bar = div()
            .flex()
            .items_center()
            .gap(px(facts::GAP))
            .child(div().w(px(label)).flex_shrink_0().text_color(p.text_3).child(L("Progress", "Прогресс")))
            .child(div().rest().child(
                meters::meter(have_of(t) as f32, 6., if t.finished { p.green } else { p.blue }, p.piece_miss).w_full(),
            ))
            .child(div().flex_shrink_0().font_features(theme::tnum()).child(share));
        div()
            .px(px(16.))
            .pt(px(12.))
            .col()
            .gap(px(12.))
            .children(self.file_trouble(t, d, p))
            .child(bar)
            .child(facts::grid(groups, cols, label, w, p, window, cx))
            .into_any_element()
    }

    /// A tab that is only for torrents.
    pub(super) fn no_tab_of_a_file(p: &Palette) -> AnyElement {
        div()
            .p(px(16.))
            .text_color(p.text_3)
            .child(L(
                "This file came from a link. It has no trackers, peers or pieces.",
                "Этот файл скачан по ссылке. У него нет трекеров, пиров и кусков.",
            ))
            .into_any_element()
    }
}
