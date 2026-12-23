//! Tablo's panel while several rows are picked: what they come to together, what they have in
//! common, their names, and the commands for all of them. Classic's pane has the same in its own
//! shape (`views/classic/many.rs`), whose sums these are.

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, Snapshot, StateName, Torrent},
    format::{bytes, percent, ratio, speed},
    i18n::{L, Lf},
    model::{AppModel, UiEvent},
    present::{self, state_word},
    theme::{self, KeyStop as _, Words as _, Palette, glyph},
    views::{
        classic::many::Sum,
        list::{actions as row_actions, menu::RowAct, sort::starts},
        speed_menu::kib,
        tablo::{figure::split_sign, meters, torrent_icon},
    },
};

use super::{
    DetailsView,
    panel::{MainAct, head_figures, ib, main_button, round, row, rows, sec},
    ui::{self, text_width},
};

/// How many of the picked are named; the rest are counted.
const NAMED: usize = 8;

/// Whether Tablo's panel speaks of all the picked rows now, with the commands for them: the list
/// needs no bar of its own then.
pub(crate) fn panel_speaks_of_many(m: &AppModel) -> bool {
    m.picked.len() > 1 && !m.stats_open && m.tablo_panel() && m.selected_torrent().is_some()
}

/// The places in the snapshot of the torrents picked in the open list. Thousands may be: they are
/// read where they lie, not copied for each frame.
fn picked(m: &AppModel, s: &Snapshot) -> Vec<usize> {
    let of: HashSet<&String> = m.picked.iter().collect();
    let scope = m.scope();
    let ours = |t: &Torrent| scope.is_none_or(|k| t.kind == k) && of.contains(&t.info_hash);
    s.torrents.iter().enumerate().filter(|(_, t)| ours(t)).map(|(i, _)| i).collect()
}

/// What all of them have, if it is the same.
fn common<'a, T: PartialEq>(list: &[&'a Torrent], of: impl Fn(&'a Torrent) -> T) -> Option<T> {
    let mut all = list.iter().map(|t| of(t));
    let first = all.next()?;
    all.all(|x| x == first).then_some(first)
}

fn various() -> String {
    L("various", "разные").to_owned()
}

/// A share limit in words: 0 is no seeding at all.
pub(super) fn seed_to(limit: Option<f32>) -> String {
    match limit {
        None => L("no limit", "без предела").to_owned(),
        Some(r) if r <= 0. => L("don't seed", "не раздавать").to_owned(),
        Some(r) => ratio(f64::from(r)),
    }
}

/// What they have in common: the category, the tags, the limits.
fn in_common(list: &[&Torrent]) -> Vec<(&'static str, String)> {
    let mut out = vec![(
        L("Category", "Категория"),
        common(list, |t| t.category.as_deref())
            .map_or_else(various, |c| c.unwrap_or(L("none", "нет")).to_owned()),
    )];
    let tags = common(list, |t| &t.tags);
    if tags.as_ref().is_none_or(|t| !t.is_empty()) {
        out.push((L("Tags", "Метки"), tags.map_or_else(various, |t| t.join(", "))));
    }
    let limits = common(list, |t| (t.down_limit_kib, t.up_limit_kib));
    if limits != Some((None, None)) {
        let said = limits.map_or_else(various, |(down, up)| {
            [("↓", down), ("↑", up)]
                .into_iter()
                .filter_map(|(sign, k)| Some(format!("{sign} {}", kib(k?))))
                .collect::<Vec<_>>()
                .join(" · ")
        });
        out.push((L("Speed limits", "Пределы"), said));
    }
    let downloads: Vec<&Torrent> =
        list.iter().copied().filter(|t| t.kind == Kind::Intake).collect();
    if !downloads.is_empty() {
        let to = common(&downloads, |t| t.ratio_limit).map_or_else(various, seed_to);
        out.push((L("Seed up to", "Раздавать до"), to));
    }
    out
}

/// Their states with the counts, the commonest first: "downloading 3 · queued 1".
fn states(list: &[&Torrent]) -> String {
    let mut all: Vec<(&'static str, usize)> = Vec::new();
    for t in list {
        let word = state_word(t);
        match all.iter_mut().find(|x| x.0 == word) {
            Some(x) => x.1 += 1,
            None => all.push((word, 1)),
        }
    }
    all.sort_by_key(|x| std::cmp::Reverse(x.1));
    all.iter().map(|(w, n)| format!("{w} {n}")).collect::<Vec<_>>().join(" · ")
}

/// A press that does `what` to all the picked.
fn run(
    what: RowAct,
) -> impl Fn(&mut DetailsView, &ClickEvent, &mut Window, &mut Context<DetailsView>) + 'static {
    move |this, _, _, cx| row_actions::run(&this.model, what, None, cx)
}

/// How long all of them still take; None while one of them stands and nobody but its person or a
/// peer moves it.
fn all_done_in(list: &[&Torrent]) -> Option<u64> {
    let comes = |t: &Torrent| match t.state {
        StateName::Downloading => t.down_bps > 0 && t.eta_secs.is_some(),
        state => state == StateName::Queued,
    };
    let mut left = list.iter().filter(|t| t.kind == Kind::Intake && !t.finished);
    left.all(|t| comes(t)).then(|| present::all_done_in(list.iter().copied())).flatten()
}

impl DetailsView {
    pub(super) fn render_many(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // The one torrent's loads stop; it starts afresh when the panel is its own again.
        self.save_boxes(cx);
        self.poll = None;
        self.info_task = None;
        self.hash = None;
        self.popup = None;
        let Some(snap) = self.model.read(cx).snap.clone() else {
            return div().size_full().into_any_element();
        };
        let list: Vec<&Torrent> =
            picked(self.model.read(cx), &snap).into_iter().map(|i| &snap.torrents[i]).collect();
        let mut p = theme::colors(cx);
        if let Some(kind) = common(&list, |t| t.kind) {
            (p.k, p.k_ink) = p.accent(kind);
        }
        self.measure_room(window, cx);
        let s = Sum::of(&list);

        let top = div()
            .flex_shrink_0()
            .pt(px(15.))
            .px(px(16.))
            .pb(px(12.))
            .border_b_1()
            .border_color(p.line)
            .col()
            .gap(px(8.))
            .child(
                div()
                    .row(2.)
                    .child(
                        div()
                            .rest()
                            .truncate()
                            .text_size(theme::fs(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_3)
                            .child(L("DETAILS", "ПОДРОБНЕЕ")),
                    )
                    .child(
                        ib(
                            "many-clear".into(),
                            "x",
                            L("Clear selection (Esc)", "Снять выделение (Esc)"),
                            &p,
                        )
                        .debug_selector(|| "many-clear".into())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| m.set_picked(Vec::new(), cx));
                        })),
                    ),
            )
            .child(
                div()
                    .text(17., 21.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(Lf!("{n} torrents selected", "Выбрано раздач: {n}", n = s.n)),
            )
            .child(
                div()
                    .text(12.5, 16.)
                    .text_color(p.text_2)
                    .font_features(theme::tnum())
                    .child(states(&list)),
            )
            .child(self.many_figures(&s, &p, window, cx));

        let now = |v: u64| if v > 0 { speed(v) } else { "—".to_owned() };
        let mut facts = vec![
            row(L("Download", "Приём"), now(s.down), &p).into_any_element(),
            row(L("Upload", "Отдача"), now(s.up), &p).into_any_element(),
        ];
        if let Some(secs) = all_done_in(&list) {
            facts.push(
                row(L("Done in", "Готово через"), crate::format::eta(secs), &p)
                    .into_any_element(),
            );
        }
        facts.push(row(L("Sent", "Отдано"), bytes(s.sent), &p).into_any_element());

        let edit = ui::button(
            "many-edit",
            ui::Variant::Ghost,
            true,
            Some(glyph::EDIT),
            L("Change…", "Изменить…"),
            false,
            &p,
        )
        .debug_selector(|| "many-edit".into())
        .on_click(cx.listener(run(RowAct::Edit)))
        .into_any_element();
        let common_rows = in_common(&list)
            .into_iter()
            .map(|(name, value)| row(name, value, &p).into_any_element())
            .collect();

        let mut names: Vec<AnyElement> =
            list.iter().take(NAMED).map(|t| self.many_name(t, &p, cx)).collect();
        if list.len() > NAMED {
            let more = list.len() - NAMED;
            names.push(
                div()
                    .py(px(7.))
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(Lf!("and {more} more", "и ещё {more}"))
                    .into_any_element(),
            );
        }

        let body = div()
            .px(px(16.))
            .pt(px(6.))
            .pb(px(18.))
            .col()
            // The head's own line stands right above: no second one.
            .child(rows(facts, &p).border_t_0())
            .child(sec(L("In common", "Общее"), Some(edit), 20., &p).child(rows(common_rows, &p)))
            .child(sec(L("Torrents", "Раздачи"), None, 20., &p).child(rows(names, &p)));

        let foot = self.many_foot(&list, &s, &p, window, cx);
        self.panel_frame(&p, cx)
            .debug_selector(|| "panel-many".into())
            .child(top)
            .child(self.panel_scroll(body, &p, cx))
            .child(foot)
            .into_any_element()
    }

    /// The share of all of them that is here while something is missing, else the copies given
    /// away; what is left, the size and the peers beside it.
    fn many_figures(
        &self,
        s: &Sum,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let share = if s.size == 0 { 0. } else { s.here as f64 / s.size as f64 };
        let (digits, unit) =
            split_sign(&if s.left > 0 { percent(share) } else { ratio(s.ratio()) });
        let mut facts = Vec::new();
        if s.left > 0 {
            facts.push((bytes(s.left), L("left", "осталось").to_owned()));
        }
        facts.push((bytes(s.size), L("size", "размер").to_owned()));
        let peers = crate::i18n::plural(s.peers, ["peer", "peers"], ["пир", "пира", "пиров"]);
        facts.push((s.peers.to_string(), peers.to_owned()));
        let fig = head_figures(digits, unit, p.text, facts, self.room, p, window, cx);
        div()
            .mt(px(4.))
            .col()
            .gap(px(10.))
            .child(fig)
            .when(s.left > 0, |d| {
                d.child(meters::meter(share as f32, 6., p.text, p.piece_miss).w_full())
            })
            .into_any_element()
    }

    /// One of them by name; a press turns the panel to it alone.
    fn many_name(&self, t: &Torrent, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let hash = t.info_hash.clone();
        let (hover, press) = (p.raise_2, p.raise_3);
        let part = if t.kind == Kind::Air || t.finished {
            percent(1.)
        } else if crate::present::share_unknown(t) {
            "—".to_owned()
        } else {
            percent(t.progress_bytes as f64 / t.selected_bytes.max(1) as f64)
        };
        div()
            .id(SharedString::from(format!("many-{hash}")))
            .debug_selector({
                let hash = hash.clone();
                move || format!("many-{hash}")
            })
            .mx(px(-8.))
            .px(px(8.))
            .h(theme::fs(30.))
            .rounded(theme::r(6.))
            .row(8.)
            .text_size(theme::fs(12.5))
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(press))
            .child(div().flex_shrink_0().child(torrent_icon(
                t,
                16.,
                if t.error.is_some() { p.red } else { p.text_2 },
            )))
            .child(div().rest().truncate().text_color(p.text).child(t.name.clone()))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(p.text_3)
                    .font_features(theme::tnum())
                    .child(part),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let hash = hash.clone();
                this.model.update(cx, |m, cx| {
                    m.set_picked(Vec::new(), cx);
                    m.select(Some(hash), cx);
                });
            }))
            .into_any_element()
    }

    /// The foot, as one torrent's: round buttons, the wide one, «⋯» with the rest for all of them.
    fn many_foot(
        &self,
        list: &[&Torrent],
        s: &Sum,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stand = list.iter().filter(|t| starts(t)).count();
        let act = if stand < list.len() { MainAct::Pause } else { MainAct::Resume };
        let label = if act == MainAct::Pause { L("Pause", "Пауза") } else { L("Resume", "Продолжить") };
        // What goes first where the column is narrow stands first; «⋯» has them all.
        let mut rounds = vec![
            round("many-check".into(), glyph::RECHECK, p)
                .tooltip(ui::tip(L("Check the files", "Проверить файлы")))
                .on_click(cx.listener(run(RowAct::Check))),
        ];
        // Some run and some stand: the wide button pauses, this one starts the others.
        if act == MainAct::Pause && stand > 0 {
            rounds.push(
                round("many-resume".into(), glyph::PLAY, p)
                    .debug_selector(|| "many-resume".into())
                    .tooltip(ui::tip(L("Resume the stopped ones", "Продолжить остановленные")))
                    .on_click(cx.listener(run(RowAct::Resume))),
            );
        }
        rounds.push(
            round("many-remove".into(), glyph::DELETE, p)
                .debug_selector(|| "many-remove".into())
                .tooltip(ui::tip(L("Remove…", "Убрать…")))
                .on_click(cx.listener(run(RowAct::Remove))),
        );
        let words = text_width(window, label, theme::fs(13.), FontWeight::BOLD)
            + super::panel::PLAYER_FACE;
        let room = self.room.unwrap_or(f32::MAX);
        while rounds.len() > 1 && words > room - 46. * (rounds.len() + 1) as f32 {
            rounds.remove(0);
        }
        let (bps, sign) = if s.down > 0 { (s.down, "↓") } else { (s.up, "↑") };
        let tail = (act == MainAct::Pause && bps > 0)
            .then(|| format!("{sign} {}", speed(bps)))
            .filter(|t| {
                let w = crate::views::tablo::figures_width(
                    window,
                    t,
                    theme::fs(12.),
                    FontWeight::MEDIUM,
                ) + 12.;
                words + w <= room - 46. * (rounds.len() + 1) as f32
            });
        let what = if act == MainAct::Pause { RowAct::Pause } else { RowAct::Resume };
        let first = list.first().map(|t| t.info_hash.clone()).unwrap_or_default();
        let key = first.clone();
        div()
            .flex_shrink_0()
            .pt(px(10.))
            .pb(px(14.))
            .px(px(16.))
            .row(6.)
            .border_t_1()
            .border_color(p.line)
            .children(rounds)
            .child(
                main_button("many-main".into(), act, label, tail, p)
                    .debug_selector(|| "many-main".into())
                    .on_click(cx.listener(run(what))),
            )
            .child(
                round("many-more".into(), glyph::MORE, p)
                    .tooltip(ui::tip(L("More", "Ещё")))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let (h, at) = (first.clone(), ev.position);
                            this.model.update(cx, |_, cx| cx.emit(UiEvent::RowMenu(h, at)));
                        }),
                    )
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        if matches!(ev, ClickEvent::Keyboard(_)) {
                            let (h, at) = (key.clone(), ev.position());
                            this.model.update(cx, |_, cx| cx.emit(UiEvent::RowMenu(h, at)));
                        }
                    })),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{Lang, TEST_LOCK, set_lang},
        views::list::sort::tests::torrent,
    };

    #[test]
    fn what_they_share_is_named_and_the_rest_is_various() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut a = torrent("a", Kind::Intake, StateName::Downloading);
        let mut b = torrent("b", Kind::Intake, StateName::Queued);
        for t in [&mut a, &mut b] {
            t.category = Some("Films".into());
            t.ratio_limit = Some(0.);
            t.tags = Vec::new();
        }
        assert_eq!(
            in_common(&[&a, &b]),
            [("Category", "Films".to_owned()), ("Seed up to", "don't seed".to_owned())],
            "no tags and no limits of their own: nothing to say of them"
        );
        a.category = None;
        a.down_limit_kib = Some(500);
        a.tags = vec!["x".into()];
        a.ratio_limit = None;
        let said: Vec<String> = in_common(&[&a, &b]).into_iter().map(|x| x.1).collect();
        assert_eq!(said, ["various"; 4]);
        assert_eq!(in_common(&[&a])[2], ("Speed limits", "↓ 500\u{a0}KB/s".to_owned()));
        assert_eq!(states(&[&a, &b]), "downloading 1 · queued 1");
    }

    #[test]
    fn the_last_of_them_tells_when_all_are_done() {
        let of = |eta: Option<u64>, down| {
            let mut t = torrent("a", Kind::Intake, StateName::Downloading);
            (t.eta_secs, t.down_bps) = (eta, down);
            (t.selected_bytes, t.progress_bytes) = (300, 0);
            t
        };
        assert_eq!(all_done_in(&[&of(Some(60), 5), &of(Some(4000), 5)]), Some(4000));
        assert_eq!(all_done_in(&[&of(Some(60), 5), &of(None, 0)]), None, "one stands");
        let mut done = of(None, 0);
        done.finished = true;
        assert_eq!(all_done_in(&[&of(Some(60), 5), &done]), Some(60));
        assert_eq!(all_done_in(&[&done]), None);
        let mut waits = of(None, 0);
        waits.state = StateName::Queued;
        assert_eq!(all_done_in(&[&of(Some(60), 5), &waits]), Some(120), "its turn comes after");
        // The queue's tile, of the same ones, says the same.
        let queue = crate::views::tablo::glance::Queue::of([&of(Some(60), 5), &waits]);
        assert_eq!(queue.eta, Some(120));
        waits.state = StateName::Paused;
        assert_eq!(all_done_in(&[&of(Some(60), 5), &waits]), None, "a paused one never ends");
    }
}
