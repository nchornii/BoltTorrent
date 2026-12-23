//! The side column (components/Side.tsx, `.rcol` of app.css), 384 px wide (300 in a narrow
//! window) unless the user drags its edge; on the right or the left as the layout has it; in
//! the table view it opens on demand. With a torrent selected the column holds its details
//! instead (`views::details`, the panel).
//!
//! Air: the upload heatmap (its own view), the Full / Quiet upload speed and the journal of the
//! tab's events. Intake: the latest finished downloads (a click opens the folder), what happened,
//! and in one line the rules of the queue, which leads to them in Settings. What to do when
//! everything is downloaded stands here only while no tile over the list has that choice.
//!
//! The small controls of ui.tsx (`Card`, `Segmented`) are drawn here for now; other regions have
//! their own until they move into a shared module.

use crate::theme::Words as _;
use crate::theme::KeyStop as _;
use std::time::UNIX_EPOCH;

use gpui_kit::{
    AnyElement, App, AppContext as _, BoxShadow, Context, Div, Entity, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledText, Window, div, point, prelude::FluentBuilder as _, px, rgba,
};

use crate::{
    api::{AfterDone, ContentHint, Kind, SpeedMode, StateName},
    format::{ago, bytes, journal_time, ratio, speed},
    i18n::{L, Lf},
    model::{AppModel, SettingsSection},
    present::{content_glyph, event_for, event_text},
    theme::{self, Palette, glyph},
    views::{dialogs::logs::event_sign, heatmap::HeatmapView, tablo::anim},
};

/// The journal shows the latest this many events.
const JOURNAL_MAX: usize = 30;
/// «Готово» names this many of the latest finished downloads.
const LATEST: usize = 3;

pub struct SideView {
    model: Entity<AppModel>,
    heatmap: Entity<HeatmapView>,
    journal_scroll: ScrollHandle,
    side_scroll: ScrollHandle,
}

impl SideView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let heatmap = cx.new(|cx| HeatmapView::new(model.clone(), cx));
        Self {
            model,
            heatmap,
            journal_scroll: ScrollHandle::new(),
            side_scroll: ScrollHandle::new(),
        }
    }
}

// ---- small controls (ui.tsx) -------------------------------------------------------------------

use crate::views::tip::tip;

fn shadow(color: u32, y: f32, blur: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: rgba(color).into(),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }]
}

/// `.card`: a raised box with a title, an optional icon, and an optional note on the right.
fn card(title: &str, svg: Option<&'static str>, aside: Option<String>, p: &Palette) -> Div {
    div()
        .col()
        .flex_shrink_0()
        .bg(p.bg_2)
        .border_1()
        .border_color(p.line)
        .rounded(theme::r(16.))
        .pt(px(12.))
        .px(px(14.))
        .pb(px(13.))
        .child(
            div()
                .flex()
                // The note goes under a title it has no room beside (big text).
                .flex_wrap()
                .items_baseline()
                .justify_between()
                .gap_x_2()
                .mb(px(8.))
                .child(
                    div()
                        .row(7.)
                        .when_some(svg, |this, name| {
                            this.child(theme::svg_icon(name, 16., p.text_3))
                        })
                        .child(
                            div()
                                .text_size(theme::fs(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text)
                                .child(title.to_owned()),
                        ),
                )
                .when_some(aside, |this, a| {
                    this.child(
                        div()
                            .flex_shrink_0()
                            .text_size(theme::fs(12.))
                            .font_features(theme::tnum())
                            .text_color(p.text_3)
                            .whitespace_nowrap()
                            .child(a),
                    )
                }),
        )
}

/// `.cs`: the quiet explanation under a control.
fn note(text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .mt(px(6.))
        .text(11.5, 16.)
        .text_color(p.text_3)
        .child(text.into())
}

struct Seg<T> {
    value: T,
    glyph: Option<char>,
    label: &'static str,
    hint: Option<&'static str>,
}

/// `Segmented` of ui.tsx (`.seg`): one choice of a few; a click on another one calls `pick`
/// on the model.
fn segmented<T: Copy + PartialEq + 'static>(
    id: &'static str,
    value: Option<T>,
    options: Vec<Seg<T>>,
    p: &Palette,
    model: &Entity<AppModel>,
    pick: fn(&mut AppModel, T, &mut Context<AppModel>),
) -> Div {
    // Words that do not fit in one line of the column go on to a second one.
    let mut row = div()
        .flex()
        .flex_wrap()
        .gap(px(2.))
        .p(px(3.))
        .rounded(theme::r(11.))
        .bg(p.bg)
        .border_1()
        .border_color(p.line);
    for (i, o) in options.into_iter().enumerate() {
        let on = value == Some(o.value);
        let (hover, press) = (p.text, p.raise_2);
        let model = model.clone();
        let v = o.value;
        let button = div()
            .id(SharedString::from(format!("{id}-{i}")))
            .flex_auto()
            .middle()
            .gap(px(6.))
            .px(px(5.))
            .py(px(5.))
            .rounded(theme::r(6.))
            .text(13., 18.)
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .text_color(if on { p.text } else { p.text_2 })
            .cursor_pointer()
            .key_stop()
            .when(on, |this| {
                if p.dark {
                    this.bg(p.menu).shadow(shadow(0x00000040, 1., 3.))
                } else {
                    this.bg(gpui_kit::white())
                        .shadow(shadow(0x1a170f1f, 1., 2.))
                }
            })
            // On the chosen one hover and press change nothing, but they keep GPUI tracking the
            // pointer over it, so it does not come back lit when another one is chosen. On the
            // others a press shows the chosen one's surface, faintly.
            .hover(move |s| s.text_color(hover))
            .active(move |s| {
                let s = s.text_color(hover);
                if on { s } else { s.bg(press) }
            })
            .when_some(o.glyph, |this, g| this.child(theme::icon_inherit_as(g, 12., on)))
            .child(o.label)
            .when_some(o.hint, |this, h| this.tooltip(tip(h)))
            .on_click(move |_, _, cx: &mut App| {
                if !on {
                    model.update(cx, |m, cx| pick(m, v, cx));
                }
            });
        row = row.child(button);
    }
    row
}

/// The queue's rules in one line: how many run at once and how long the finished ones seed.
fn rules_line(at_once: u32, limit: Option<f32>) -> String {
    match limit {
        None => Lf!(
            "{at_once} at once · seed without a limit",
            "Качать по {at_once} · раздавать без\u{a0}предела",
        ),
        Some(0.) => Lf!(
            "{at_once} at once · don't seed",
            "Качать по {at_once} · не\u{a0}раздавать",
        ),
        Some(r) => Lf!(
            "{at_once} at once · seed up to {ratio}",
            "Качать по {at_once} · раздавать до\u{a0}{ratio}",
            ratio = ratio(f64::from(r)),
        ),
    }
}

fn now_unix() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

// ---- the journal ---------------------------------------------------------------------------

struct JournalRow {
    at_unix: u64,
    sign: (Hsla, &'static str),
    name: Option<String>,
    text: String,
    /// The engine's own words, for the tooltip.
    raw: String,
    /// The torrent to select on click: only one that is in this tab.
    hash: Option<String>,
}

impl SideView {
    fn journal(&self, mode: Kind, p: &Palette, cx: &mut Context<Self>) -> Div {
        let m = self.model.read(cx);
        let rows: Vec<JournalRow> = m
            .events
            .iter()
            // Not the rows the user cleared (`EngineEvent::hidden`).
            .filter(|e| !e.hidden && event_for(e, mode, |h| m.kind_of(h)))
            .take(JOURNAL_MAX)
            .map(|e| JournalRow {
                at_unix: e.at_unix,
                sign: event_sign(e, p),
                name: e.name.clone(),
                text: event_text(e),
                raw: e.text.clone(),
                hash: e.info_hash.clone().filter(|h| m.kind_of(h) == Some(mode)),
            })
            .collect();
        let aside = rows.first().map(|r| ago(r.at_unix, now_unix()));
        let body: AnyElement = if rows.is_empty() {
            note(
                if mode == Kind::Air {
                    L(
                        "VPN adapter drops, tracker errors and copies sent will show up here.",
                        "Здесь появятся пропажи адаптера VPN, ошибки трекеров и отданные копии.",
                    )
                } else {
                    L(
                        "What was downloaded and shared shows up here.",
                        "Здесь появится, что скачано и что роздано.",
                    )
                },
                p,
            )
            .mt_0()
            .into_any_element()
        } else {
            let mut list = div()
                .id("journal")
                .track_scroll(&self.journal_scroll)
                .key_scroll(&self.journal_scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .mx(px(-6.))
                .col();
            for (i, r) in rows.into_iter().enumerate() {
                list = list.child(self.journal_row(i, r, p, cx));
            }
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .col()
                .child(list)
                .children(crate::views::dialogs::scroll_thumb(
                    &self.journal_scroll,
                    p.line_2,
                ))
                .into_any_element()
        };
        card(L("Log", "Журнал"), Some("history"), aside, p)
            .flex_1()
            .flex_shrink(1.)
            .min_h_0()
            .overflow_hidden()
            .child(body)
    }

    fn journal_row(
        &self,
        i: usize,
        r: JournalRow,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (dot, dot_svg) = r.sign;
        // The name, bold, and what happened, wrapping as one paragraph.
        let mut line = String::new();
        let mut highlights = Vec::new();
        if let Some(n) = &r.name {
            line.push_str(n);
            highlights.push((
                0..n.len(),
                HighlightStyle {
                    color: Some(p.text),
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..Default::default()
                },
            ));
            line.push_str(" \u{a0}");
        }
        line.push_str(&r.text);
        let text = StyledText::new(line).with_highlights(highlights);
        let hover = p.raise_2;
        div()
            .id(SharedString::from(format!("j-{i}")))
            .flex()
            .items_start()
            .gap_2()
            .px(px(6.))
            .py(px(4.))
            .rounded(theme::r(6.))
            .text(12., 17.)
            .text_color(p.text_2)
            .child(
                div()
                    .w(px(12.))
                    .h(px(17.))
                    .flex_shrink_0()
                    .middle()
                    .child(theme::svg_icon(dot_svg, 12., dot)),
            )
            .child(
                div()
                    .w(theme::fs(16.) * 2.5 * crate::format::day_wide())
                    .flex_shrink_0()
                    .text_color(p.text_3)
                    .whitespace_nowrap()
                    .child(journal_time(r.at_unix, now_unix())),
            )
            .child(div().rest().child(text))
            .map(|this| match r.hash {
                Some(hash) => this
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(anim::pressed(hover, gpui_kit::white())))
                    .tooltip(tip(L("Show in the list", "Показать в списке")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let hash = hash.clone();
                        this.model.update(cx, |m, cx| m.show_in_list(hash, cx));
                    })),
                None => this.tooltip(tip(r.raw)),
            })
    }

    // ---- Air -------------------------------------------------------------------------------

    fn air(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let settings = m.snap.as_deref().map(|s| &s.settings);
        let mode = settings.map_or(SpeedMode::Full, |s| s.speed_mode);
        let quiet = speed(settings.map_or(0, |s| u64::from(s.quiet_up_kib()) * 1024));
        let explain = match mode {
            SpeedMode::Full => L(
                "Sending as fast as the adapter allows.",
                "Отдаём сколько пропускает адаптер.",
            )
            .to_owned(),
            SpeedMode::Quiet => Lf!(
                "At most {quiet} in total, so the network stays free for games and calls.",
                "Не больше {quiet} на всё — сеть остаётся свободной для игр и звонков.",
            ),
        };
        let speed_seg = segmented(
            "speed",
            Some(mode),
            vec![
                Seg {
                    value: SpeedMode::Full,
                    glyph: Some(glyph::SPEED_HIGH),
                    label: L("Full", "Полная"),
                    hint: None,
                },
                Seg {
                    value: SpeedMode::Quiet,
                    glyph: Some(glyph::SPEED_LOW),
                    label: L("Quiet", "Тихо"),
                    hint: None,
                },
            ],
            p,
            &self.model,
            |m, v, cx| {
                let call = m.backend().set_speed_mode(v);
                m.act(
                    L("Couldn't change the speed", "Не удалось сменить скорость"),
                    call,
                    cx,
                )
                .detach();
            },
        );
        div()
            .flex_1()
            .min_h_0()
            .col()
            .gap(px(8.))
            .child(
                card(
                    L("Upload by day", "Отдача по дням"),
                    Some("calendar-days"),
                    Some(L("16 weeks", "16 недель").to_owned()),
                    p,
                )
                .child(
                    div()
                        .min_h(px(108.))
                        .col()
                        .child(self.heatmap.clone()),
                ),
            )
            .child(
                card(L("Upload speed", "Скорость отдачи"), Some("gauge"), None, p)
                    .child(speed_seg)
                    .child(note(explain, p)),
            )
            .child(self.journal(Kind::Air, p, cx))
            .into_any_element()
    }

    // ---- Intake ----------------------------------------------------------------------------

    /// `list_w`: how wide the list beside the column is, and the tiles over it.
    fn intake(&self, p: &Palette, list_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        // The queue's tile over the list has the choice of what comes then: a second one here would
        // only repeat it. A narrow row of tiles may have let that tile go.
        let in_tile = crate::views::hero::queue_in_sight(m, list_w);
        let list = m.torrents_of(Kind::Intake);
        let waiting = list
            .iter()
            .filter(|t| {
                matches!(
                    t.state,
                    StateName::Downloading | StateName::Queued | StateName::Checking
                ) || (t.state == StateName::Moving && !t.finished)
            })
            .count();
        let mut done: Vec<_> = list.iter().filter(|t| t.finished).collect();
        let done_count = done.len();
        let done_bytes: u64 = done.iter().map(|t| t.selected_bytes).sum();
        done.sort_by_key(|t| std::cmp::Reverse(t.finished_unix.unwrap_or(0)));
        let tiles: Vec<Finished> = done
            .into_iter()
            .take(LATEST)
            .map(|t| Finished {
                hash: t.info_hash.clone(),
                name: t.name.clone(),
                folder: t.folder.clone(),
                content: t.content,
                size: t.selected_bytes,
                finished: t.finished_unix,
            })
            .collect();
        let settings = m.snap.as_deref().map(|s| &s.settings);
        let n = settings.map_or(3, |s| s.max_active_downloads);
        let limit = settings.and_then(|s| s.default_ratio_limit);
        let after = m.app.as_ref().map(|a| a.after_done);

        let stands = list
            .iter()
            .filter(|t| t.state == StateName::Paused && !t.finished)
            .count();
        let when_aside = if waiting == 0 && stands > 0 {
            Lf!("{stands} paused", "на паузе {stands}")
        } else if waiting > 0 {
            Lf!("{waiting} to go", "ждём ещё {waiting}")
        } else {
            L("all downloaded", "всё скачано").to_owned()
        };
        let when_note = match after {
            Some(AfterDone::Sleep) => L(
                "When the whole queue is downloaded, the computer goes to sleep. You get a minute's notice to cancel.",
                "Когда всё в очереди скачается, компьютер уснёт. За минуту до этого покажем, чтобы можно было отменить.",
            ),
            Some(AfterDone::Shutdown) => L(
                "When the whole queue is downloaded, the computer shuts down. You get a minute's notice to cancel.",
                "Когда всё в очереди скачается, компьютер выключится. За минуту до этого покажем, чтобы можно было отменить.",
            ),
            Some(AfterDone::Quit) => L(
                "When the whole queue is downloaded, BoltTorrent quits and the computer stays on. You get a minute's notice to cancel.",
                "Когда всё в очереди скачается, BoltTorrent закроется, а компьютер останется включённым. За минуту до этого покажем, чтобы можно было отменить.",
            ),
            _ => L(
                "When everything is downloaded, BoltTorrent keeps seeding up to the ratio limit.",
                "Когда всё скачается, BoltTorrent продолжит раздавать до предела.",
            ),
        };
        // Four words without icons: with them the row would not fit the panel's 300 px.
        let after_seg = segmented(
            "after",
            Some(after.unwrap_or(AfterDone::Nothing)),
            vec![
                Seg {
                    value: AfterDone::Nothing,
                    glyph: None,
                    label: L("Nothing", "Ничего"),
                    hint: Some(L(
                        "Leave the computer as it is",
                        "Оставить компьютер как есть",
                    )),
                },
                Seg {
                    value: AfterDone::Sleep,
                    glyph: None,
                    label: L("Sleep", "Сон"),
                    hint: Some(L("Put the computer to sleep", "Перевести компьютер в сон")),
                },
                Seg {
                    value: AfterDone::Shutdown,
                    glyph: None,
                    label: L("Shut down", "Выключить"),
                    hint: Some(L("Shut the computer down", "Выключить компьютер")),
                },
                Seg {
                    value: AfterDone::Quit,
                    glyph: None,
                    label: L("Quit", "Выйти"),
                    hint: Some(L(
                        "Quit BoltTorrent and leave the computer on",
                        "Выйти из BoltTorrent, компьютер останется включённым",
                    )),
                },
            ],
            p,
            &self.model,
            |m, v, cx| m.set_after_done(v, cx),
        );

        let done_aside = (done_count > 0).then(|| format!("{done_count} · {}", bytes(done_bytes)));

        // The column scrolls when the window is too short for all three cards.
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .col()
            .child(
                div()
                    .id("side")
                    .track_scroll(&self.side_scroll)
                    .key_scroll(&self.side_scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .min_h_full()
                            .col()
                            .gap(px(8.))
                            .when(!in_tile, |d| {
                                d.child(
                                    card(
                                        L("When done", "После завершения"),
                                        Some("power"),
                                        Some(when_aside),
                                        p,
                                    )
                                    .child(div().debug_selector(|| "side-after".into()).child(after_seg))
                                    .child(note(when_note, p)),
                                )
                            })
                            .when(!tiles.is_empty(), |d| {
                                d.child(
                                    card(
                                        L("Done", "Готово"),
                                        Some("circle-check"),
                                        done_aside,
                                        p,
                                    )
                                    .child(self.library(tiles, p, cx)),
                                )
                            })
                            // What has been happening fills the rest of the column.
                            .child(self.journal(Kind::Intake, p, cx).min_h(px(200.)))
                            .child(self.rules(n, limit, p, cx)),
                    ),
            )
            .children(crate::views::dialogs::scroll_thumb(
                &self.side_scroll,
                p.line_2,
            ))
            .into_any_element()
    }

    /// The line of the queue's rules; it leads to them in Settings.
    fn rules(&self, at_once: u32, limit: Option<f32>, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let (hover, press) = (p.text, p.raise_2);
        div()
            .named("side-rules")
            .flex_shrink_0()
            .px(px(14.))
            .py(px(6.))
            .rounded(theme::r(8.))
            .row(7.)
            .text(12., 17.)
            .text_color(p.text_3)
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.text_color(hover))
            .active(move |s| s.bg(press))
            .child(theme::svg_icon_inherit("list-ordered", 16.))
            .child(div().rest().child(rules_line(at_once, limit)))
            .child(theme::svg_icon_inherit("chevron-right", 12.))
            .tooltip(tip(L(
                "The rules for new downloads. Click to change them",
                "Правила для новых загрузок. Щёлкните, чтобы изменить",
            )))
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| {
                    m.open_settings_at(SettingsSection::Connections, "set-num-Downloads", cx)
                });
            }))
            .into_any_element()
    }

    /// The latest finished downloads, a line each: a click opens the folder, a right click the
    /// details.
    fn library(&self, list: Vec<Finished>, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let now = now_unix();
        let hover = p.raise_2;
        let press = anim::pressed(hover, p.text);
        let mut rows = div().mx(px(-6.)).col();
        for (i, t) in list.into_iter().enumerate() {
            let when = t.finished.map(|f| ago(f, now)).unwrap_or_default();
            let hint = format!("{}\n{when}\n{}", t.name, L("Open folder", "Открыть папку"));
            let (folder, hash) = (t.folder.clone(), t.hash.clone());
            rows = rows.child(
                div()
                    .id(SharedString::from(format!("done-{}", t.hash)))
                    .debug_selector(move || format!("side-done-{i}"))
                    .px(px(6.))
                    .py(px(5.))
                    .rounded(theme::r(6.))
                    .row(8.)
                    .text(13., 18.)
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
                    .child(theme::icon(content_glyph(t.content), 16., p.text_3))
                    .child(
                        div()
                            .rest()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text)
                            .child(t.name.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_size(theme::fs(12.))
                            .font_features(theme::tnum())
                            .text_color(p.text_3)
                            .child(bytes(t.size)),
                    )
                    .tooltip(tip(hint))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let folder = folder.clone();
                        this.model.update(cx, |m, cx| {
                            let call = m.backend().reveal(&folder);
                            m.act(
                                L("Couldn't open the folder", "Не удалось открыть папку"),
                                call,
                                cx,
                            )
                            .detach();
                        });
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            let hash = hash.clone();
                            this.model
                                .update(cx, |m, cx| m.open_details(Some(hash), None, cx));
                        }),
                    ),
            );
        }
        rows.into_any_element()
    }
}

struct Finished {
    hash: String,
    name: String,
    folder: String,
    content: ContentHint,
    size: u64,
    finished: Option<u64>,
}

impl Render for SideView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("side");
        let p = theme::colors(cx);
        // 384 px (300 under 1120 px), or the width the user dragged it to (layout.rs).
        let width = self.model.read(cx).prefs.layout.tablo.inspector_width(
            crate::chrome::room(window).width.as_f32(),
            crate::layout::LIST_MIN,
        );
        let mode = self.model.read(cx).mode;
        let body = match mode {
            Kind::Air => self.air(&p, cx),
            Kind::Intake => {
                let window_w = crate::chrome::room(window).width.as_f32();
                let list_w = self.model.read(cx).list_width(window_w);
                self.intake(&p, list_w, cx)
            }
        };
        let body = div().flex_1().min_h_0().col().child(body);
        div()
            .debug_selector(|| "side-column".into())
            .w(px(width))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .col()
            .child(body)
    }
}
