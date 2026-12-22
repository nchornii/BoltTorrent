//! The title bar (components/TitleBar.tsx): the window has no OS frame, so this 48 px bar is its
//! caption. The name with the bolt for its T (rand), the screen switch, the network pill, Settings and the window
//! buttons. Empty parts of the bar drag the window; the window buttons are Windows' own caption
//! buttons (snap layouts included) through GPUI's window control areas.

use crate::theme::KeyStop as _;
use std::{cell::Cell, rc::Rc};

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, ClickEvent, Context, DismissEvent, DragMoveEvent,
    Entity, Focusable as _, FontWeight, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, WindowControlArea,
    anchored, canvas, deferred, div, prelude::FluentBuilder as _, px, relative,
};

use crate::{
    api::{IntakeLink, Kind, Link, SpeedMode, StartupStep, ThemePref},
    app::CloseTop,
    brand, chrome,
    i18n::{L, Lang, lang},
    model::{AppModel, SettingsSection},
    motion,
    present::{engine_text, startup_details, startup_part, startup_short, startup_text},
    tabs::TabId,
    theme::{self, Palette, glyph, size},
    views::{
        drag, fixes,
        speed_menu::{self, SpeedMenu},
        tablo::{
            anim::{self, hit_area, pressed},
            figures_width,
        },
    },
};

/// The capital letters of the name in the title bar, px, and the bolt that stands for
/// it when the window is narrow.
const NAME_CAP: f32 = 12.5;
const SIGN: f32 = 18.;

pub struct TitleBarView {
    model: Entity<AppModel>,
    /// Where the screen switch and its three tabs were laid out last frame, in window pixels:
    /// the highlight stands under the open one.
    switch_at: Rc<Cell<Bounds<Pixels>>>,
    tabs_at: Rc<[Cell<Bounds<Pixels>>; 3]>,
    /// The tab being renamed in place, its field and the field's events.
    rename: Option<(TabId, Entity<InputState>, Subscription)>,
    /// A tab's menu at the pointer, and the one on its way out.
    menu: Option<(Entity<PopupMenu>, Point<Pixels>, Subscription)>,
    menu_gone: Option<(Entity<PopupMenu>, Point<Pixels>)>,
    /// Where a dragged tab would land: beside which tab, after it or before.
    tab_drop: Option<(TabId, bool)>,
    /// The speed menu under the rocket.
    speed: SpeedMenu,
}

/// A tab being dragged to another place.
#[derive(Clone)]
struct TabMove(TabId);

impl TitleBarView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            switch_at: Rc::default(),
            tabs_at: Rc::default(),
            rename: None,
            menu: None,
            menu_gone: None,
            tab_drop: None,
            speed: SpeedMenu::default(),
        }
    }

    // ---- the tabs: rename in place, the menu, moves ------------------------------------------

    /// A field over the tab's name: Enter or a click elsewhere keeps it, Esc drops it.
    fn start_rename(&mut self, t: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.model.read(cx).tab_name(t);
        let st = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let sub = cx.subscribe_in(&st, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.finish_rename(true, cx);
            }
        });
        st.update(cx, |s, cx| {
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        self.rename = Some((t, st, sub));
        cx.notify();
    }

    fn finish_rename(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some((t, st, _)) = self.rename.take() else {
            return;
        };
        if keep {
            let name = st.read(cx).value().to_string();
            self.model
                .update(cx, |m, cx| m.edit_tabs(|tabs| tabs.set_name(t, &name), cx));
        }
        cx.notify();
    }

    /// The tab's menu: rename, move, merge or split the lists, hide Statistics.
    fn tab_menu(
        &mut self,
        t: TabId,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model = self.model.clone();
        let view = cx.entity().downgrade();
        let tabs = self.model.read(cx).tabs();
        let air_on = self.model.read(cx).air_on();
        let shown = tabs.shown();
        let i = shown.iter().position(|x| *x == t).unwrap_or(0);
        let (air, intake) = (tabs.name(TabId::Air), tabs.name(TabId::Intake));
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            let edit = |f: fn(&mut crate::tabs::Tabs, TabId)| {
                let model = model.clone();
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    model.update(cx, |m, cx| m.edit_tabs(|tabs| f(tabs, t), cx))
                }
            };
            let rename = {
                let view = view.clone();
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    // After the menu has gone and given the focus back.
                    let view = view.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = view.update(cx, |this, cx| this.start_rename(t, window, cx));
                    });
                }
            };
            let mut menu = menu
                .label(tabs.name(t))
                .item(PopupMenuItem::new(L("Rename…", "Переименовать…")).on_click(rename))
                .item(
                    PopupMenuItem::new(L("Move left", "Сдвинуть влево"))
                        .disabled(i == 0)
                        .on_click(edit(|tabs, t| tabs.step(t, true))),
                )
                .item(
                    PopupMenuItem::new(L("Move right", "Сдвинуть вправо"))
                        .disabled(i + 1 >= shown.len())
                        .on_click(edit(|tabs, t| tabs.step(t, false))),
                )
                .separator();
            // One network has nothing to split.
            if t != TabId::Stats && air_on {
                let label = if tabs.merged {
                    match lang() {
                        Lang::En => format!("Split into «{air}» and «{intake}»"),
                        Lang::Ru => format!("Разделить на «{air}» и «{intake}»"),
                    }
                } else {
                    match lang() {
                        Lang::En => format!("Merge «{air}» and «{intake}» into one tab"),
                        Lang::Ru => format!("Объединить «{air}» и «{intake}» в одну вкладку"),
                    }
                };
                menu = menu.item(
                    PopupMenuItem::new(label).on_click(edit(|tabs, _| tabs.merged = !tabs.merged)),
                );
            }
            if t == TabId::Stats {
                menu = menu.item(
                    PopupMenuItem::new(L("Hide this tab", "Скрыть вкладку"))
                        .on_click(edit(|tabs, _| tabs.stats_hidden = true)),
                );
            } else if tabs.stats_hidden {
                let label = match lang() {
                    Lang::En => format!("Show «{}»", tabs.name(TabId::Stats)),
                    Lang::Ru => format!("Показать «{}»", tabs.name(TabId::Stats)),
                };
                menu = menu.item(
                    PopupMenuItem::new(label).on_click(edit(|tabs, _| tabs.stats_hidden = false)),
                );
            }
            if tabs.renamed(t) {
                let label = match lang() {
                    Lang::En => format!("Back to «{}»", t.default_name()),
                    Lang::Ru => format!("Вернуть название «{}»", t.default_name()),
                };
                menu = menu
                    .item(PopupMenuItem::new(label).on_click(edit(|tabs, t| tabs.set_name(t, ""))));
            }
            let open = model.clone();
            menu.separator()
                .item(
                    PopupMenuItem::new(L("Tab settings…", "Настроить вкладки…")).on_click(
                        move |_, _, cx| {
                            open.update(cx, |m, cx| {
                                m.open_settings(true, Some(SettingsSection::Layout), cx)
                            })
                        },
                    ),
                )
                .min_w(px(240.))
        });
        let sub = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, _, cx| {
            // It leaves as it was drawn; the subscription goes with it.
            this.menu_gone = this.menu.take().map(|(menu, at, _)| (menu, at));
            cx.notify();
        });
        let fh = menu.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
        self.menu_gone = None;
        self.menu = Some((menu, at, sub));
        cx.notify();
    }

    fn tab_drag_over(&mut self, t: TabId, ev: &DragMoveEvent<TabMove>, cx: &mut Context<Self>) {
        let b = ev.bounds;
        let at = ev.event.position;
        if !b.contains(&at) {
            return;
        }
        let after = at.x > b.center().x;
        if self.tab_drop != Some((t, after)) {
            self.tab_drop = Some((t, after));
            cx.notify();
        }
    }

    fn drop_tab(&mut self, moved: TabId, cx: &mut Context<Self>) {
        if let Some((target, after)) = self.tab_drop.take()
            && target != moved
        {
            self.model.update(cx, |m, cx| {
                m.edit_tabs(|tabs| tabs.move_to(moved, target, after), cx)
            });
        }
        cx.notify();
    }
}

/// A tool of the bar: `face` looks and lays out as it is drawn, while clicks land on a box
/// 4 px taller above and below and 3 px wider each side (40 px high for the 32 px squares).
/// Hover lights the face; a press takes it one shade further.
fn tool(
    id: &'static str,
    face: gpui_kit::Div,
    hover_bg: Hsla,
    hover_fg: Hsla,
    hover_line: Option<Hsla>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let group = SharedString::from(format!("{id}-hit"));
    let press = pressed(hover_bg, hover_fg);
    let face = face
        .id(SharedString::from(format!("{id}-face")))
        .group_hover(group.clone(), move |s| {
            let s = s.bg(hover_bg).text_color(hover_fg);
            match hover_line {
                Some(line) => s.border_color(line),
                None => s,
            }
        })
        .group_active(group.clone(), move |s| s.bg(press).text_color(hover_fg));
    hit_area(SharedString::from(id), group, 3., 4.)
        .occlude()
        .child(face)
}

/// A zero-cost element that writes where its parent was laid out into `cell`, and draws the
/// view once more when that moved (the highlight is placed from last frame's layout).
fn measure(
    cell: Rc<[Cell<Bounds<Pixels>>; 3]>,
    at: Option<usize>,
    switch: Rc<Cell<Bounds<Pixels>>>,
    view: gpui_kit::WeakEntity<TitleBarView>,
) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let slot: &Cell<Bounds<Pixels>> = match at {
                Some(i) => &cell[i],
                None => &switch,
            };
            if slot.get() != bounds {
                slot.set(bounds);
                window.on_next_frame(move |_, cx| {
                    let _ = view.update(cx, |_, cx| cx.notify());
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui_kit::AnyView {
    let text: SharedString = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// What the pill says about the network of the open tab: colours (text, background, border),
/// glyph, label, the label short (for a narrow bar), tooltip.
struct Pill {
    color: Hsla,
    bg: Hsla,
    border: Hsla,
    spin: bool,
    glyph: char,
    label: String,
    short: String,
    /// The short label is a name of the user's (his adapter's), which may be cut with "…"; words
    /// of the app's own are shown whole or not at all.
    name: bool,
    tip: String,
    /// How far a start got, 0..=1: a bar along the pill's foot.
    progress: Option<f32>,
}

/// What the state of the network says: its words and its tooltip.
#[cfg(test)]
pub fn pill_words(m: &AppModel) -> [String; 2] {
    let p = pill(&Palette::new(true, Kind::Intake, false, crate::prefs::Look::Tablo), m);
    [p.label, p.tip]
}

fn pill(p: &Palette, m: &AppModel) -> Pill {
    let snap = m.snap.as_deref();
    let tinted =
        |c: Hsla, bg: f32, border: f32, glyph, label: String, short: &str, tip: String| Pill {
            color: c,
            bg: c.opacity(bg),
            border: c.opacity(border),
            spin: false,
            glyph,
            label,
            short: short.to_owned(),
            name: false,
            tip,
            progress: None,
        };
    let wait = |label: &str, short: &str, tip: String| Pill {
        color: p.text_2,
        bg: p.raise_2,
        border: p.line,
        spin: true,
        glyph: glyph::UNPLUG,
        label: label.to_owned(),
        short: short.to_owned(),
        name: false,
        tip,
        progress: None,
    };
    let port = |n: Option<u16>| match (n, lang()) {
        (Some(n), Lang::En) => format!(", port {n}"),
        (Some(n), Lang::Ru) => format!(", порт {n}"),
        (None, _) => String::new(),
    };
    if m.mode == Kind::Intake {
        // A start with a long list takes minutes: its step and how far it got, in the pill
        // itself, also once the session is up and the list still goes in (issue #12).
        if let Some(s) = snap.and_then(|s| s.startup.as_ref()) {
            return Pill {
                progress: (s.step != StartupStep::Opening).then(|| startup_part(s)),
                ..wait(&startup_text(s), &startup_short(s), startup_details(s))
            };
        }
        return match snap.map(|s| &s.intake_link) {
            None | Some(IntakeLink::Starting { .. }) => {
                let reason = match snap.map(|s| &s.intake_link) {
                    Some(IntakeLink::Starting { reason }) => engine_text(reason),
                    _ => String::new(),
                };
                wait(
                    L("Starting downloads…", "Запускаем загрузки…"),
                    L("Starting…", "Запуск…"),
                    reason,
                )
            }
            Some(IntakeLink::Error { reason }) => tinted(
                p.red,
                0.14,
                0.40,
                glyph::WARNING,
                L(
                    "Downloads stopped · see the log",
                    "Загрузки остановлены · см. журнал",
                )
                .to_owned(),
                L("Downloads stopped", "Загрузки остановлены"),
                engine_text(reason),
            ),
            Some(IntakeLink::Up { listen_port }) => {
                let s = &snap.expect("an up link has a snapshot").settings;
                let extras: Vec<&str> = [
                    (s.intake_dht, "DHT"),
                    (s.intake_upnp, "UPnP"),
                    (s.intake_lsd, "LSD"),
                ]
                .into_iter()
                .filter_map(|(on, name)| on.then_some(name))
                .collect();
                // Only beside Air is there a network to tell from another.
                let air = m.air_on();
                let short = if air {
                    L("Regular network", "Обычная сеть")
                } else {
                    L("Connected", "Подключено")
                };
                // How peers are found is for the tooltip: nobody acts on «DHT · UPnP · LSD».
                let on = (!extras.is_empty()).then(|| {
                    let list = extras.join(", ");
                    match lang() {
                        Lang::En => format!(" Also on: {list}."),
                        Lang::Ru => format!(" Включены {list}."),
                    }
                });
                let label = short.to_owned();
                let tip = match (lang(), air, listen_port) {
                    (Lang::En, true, n) => format!(
                        "Everything except VPN seeding uses your regular internet connection{}. It keeps going when the VPN adapter is gone.",
                        port(*n)
                    ),
                    (Lang::Ru, true, n) => format!(
                        "Всё, кроме раздачи через VPN, идёт через обычный интернет{}. Без адаптера VPN это не останавливается.",
                        port(*n)
                    ),
                    (Lang::En, false, Some(n)) => format!(
                        "BoltTorrent takes connections on port {n}. Click for the network settings."
                    ),
                    (Lang::Ru, false, Some(n)) => format!(
                        "BoltTorrent принимает подключения на порту {n}. Щёлкните, чтобы открыть настройки сети."
                    ),
                    (_, false, None) => L(
                        "Click for the network settings.",
                        "Щёлкните, чтобы открыть настройки сети.",
                    )
                    .to_owned(),
                } + &on.unwrap_or_default();
                tinted(p.blue, 0.11, 0.32, glyph::GLOBE, label, short, tip)
            }
        };
    }
    // The adapter config.toml names: "TorrentVPN" for one person, "WireGuard" for another.
    let name = m.adapter_name();
    match snap.map(|s| &s.link) {
        None | Some(Link::Starting { .. }) => wait(
            &match (lang(), &name) {
                (Lang::En, Some(n)) => format!("Checking {n}…"),
                (Lang::Ru, Some(n)) => format!("Проверяем {n}…"),
                (Lang::En, None) => "Checking the adapter…".to_owned(),
                (Lang::Ru, None) => "Проверяем адаптер…".to_owned(),
            },
            L("Checking…", "Проверка…"),
            L(
                "BoltTorrent is looking for the adapter",
                "BoltTorrent ищет адаптер",
            )
            .to_owned(),
        ),
        // A first start: no adapter was ever chosen, so none is missing.
        Some(Link::Waiting { .. }) if m.needs_adapter() => tinted(
            p.red,
            0.14,
            0.40,
            glyph::WARNING,
            L(
                "No adapter chosen · Air won't seed",
                "Адаптер не выбран · Эфир не раздаёт",
            )
            .to_owned(),
            L("No adapter chosen", "Адаптер не выбран"),
            L(
                "Air is seeding through a VPN adapter only. Click to choose the adapter: Settings → Network",
                "Эфир — это раздача только через адаптер VPN. Щёлкните, чтобы выбрать адаптер: Настройки → Сеть",
            )
            .to_owned(),
        ),
        Some(Link::Waiting { reason, .. }) => tinted(
            p.red,
            0.14,
            0.40,
            glyph::WARNING,
            L(
                "No adapter · Air stopped",
                "Нет адаптера · Эфир стоит",
            )
            .to_owned(),
            L("No adapter", "Нет адаптера"),
            // Where to choose another one, if it does not come back by itself.
            format!(
                "{}. {}",
                engine_text(reason).trim_end_matches('.'),
                // «Здоровье Эфира» has the way to choose another one too.
                L(
                    "Click to see what is wrong and choose another",
                    "Щёлкните, чтобы посмотреть, что не так, и выбрать другой",
                )
            ),
        ),
        Some(Link::Up {
            adapter,
            address,
            listen_port,
        }) => {
            let where_ = format!("{address}{}", port(*listen_port));
            let (label, tip) = match lang() {
                Lang::En => (
                    format!("Only {adapter} · kill switch"),
                    format!(
                        "Air, seeding through the VPN, goes only through {adapter} ({where_}). If the adapter disappears, Air stops at once; everything else keeps going. Click for Air's health."
                    ),
                ),
                Lang::Ru => (
                    format!("Только через {adapter}"),
                    format!(
                        "Эфир, раздача через VPN, идёт только через {adapter} ({where_}). Если адаптер пропадёт, Эфир сразу остановится, а остальное продолжит работать. Щёлкните, чтобы открыть «Здоровье Эфира»."
                    ),
                ),
            };
            // The light theme tints the pill a little less (`:root.light .pill-ok`).
            Pill {
                name: true,
                ..tinted(
                    p.green,
                    if p.dark { 0.11 } else { 0.07 },
                    0.32,
                    glyph::SHIELD,
                    label,
                    adapter,
                    tip,
                )
            }
        }
    }
}

/// The air between the parts of the bar, and the room the empty stretch keeps at the least.
const GAP: f32 = 12.;
const GAP_LEAST: f32 = 8.;
const SPACER: f32 = 8.;
/// The network pill at its narrowest with some of a name left in it; below this it keeps its dot.
const NET_MIN: f32 = 96.;
/// The speed button with its sign alone while something holds the speeds: the padding and the sign.
const SPEED_HELD: f32 = 9. * 2. + 16.;
/// A tab's name is never cut below this.
const TAB_MIN: f32 = 48.;
/// A tab's name at its longest (a name of the user's).
const TAB_MAX: f32 = 180.;

/// How wide the parts of the bar are at full size, in the user's font and text size.
#[derive(Clone, Debug, Default)]
struct Widths {
    /// The drag area's room for its parts (the window less its padding and the window buttons).
    room: f32,
    /// The mark with the demo badge, and the name beside them with its gap.
    brand: f32,
    name: f32,
    /// The switch's frame and every tab's padding and icon; each tab's name and its count.
    tabs_frame: f32,
    tabs: Vec<(f32, f32)>,
    /// The command box without its word and shortcut, and each of those with its gap.
    palette: f32,
    word: f32,
    kbd: f32,
    /// The network pill with its whole label, its short label, and its dot alone.
    net_full: f32,
    net_short: f32,
    net_dot: f32,
    /// The short label may be cut (`Pill::name`).
    net_name: bool,
    /// The speed, the theme and Settings (the gaps between them are among the bar's seven).
    tools: f32,
    /// What the speed button says beside its sign, with the gap: the limits or «Тихо».
    limits: f32,
    /// The badge of what needs mending with its gap; 0 while there is nothing.
    fixes: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Net {
    Full,
    Short,
    Dot,
}

/// What the bar keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    net: Net,
    kbd: bool,
    word: bool,
    limits: bool,
    name: bool,
    counts: bool,
    /// Between the parts of the bar.
    gap: f32,
    /// The widest a tab's name may be.
    tab_max: f32,
}

/// A narrow window or big text: the bar gives way in a planned order. The network status
/// shortens (an adapter's name is cut with "…" at the last; for words of ours the command box
/// gives its shortcut first), then keeps only its dot; the command box drops
/// its shortcut, then its word; the speed button its limits (it stays amber); the name beside the
/// mark goes; the tabs drop their counts, the parts stand closer, and
/// at last the tabs' names are cut short. The tabs, the badge «Что починить» and the window buttons
/// always stay.
fn fit(w: &Widths) -> Fit {
    let mut f = Fit {
        net: Net::Full,
        kbd: true,
        word: true,
        limits: true,
        name: true,
        counts: true,
        gap: GAP,
        tab_max: TAB_MAX,
    };
    let tabs = |f: &Fit| -> f32 {
        w.tabs_frame
            + w.tabs
                .iter()
                .map(|(label, count)| label.min(f.tab_max) + if f.counts { *count } else { 0. })
                .sum::<f32>()
    };
    let rest = |f: &Fit| -> f32 {
        w.brand
            + if f.name { w.name } else { 0. }
            + tabs(f)
            + w.palette
            + if f.word { w.word } else { 0. }
            + if f.kbd { w.kbd } else { 0. }
            + w.tools
            + if f.limits { w.limits } else { 0. }
            + w.fixes
            + SPACER
            + f.gap * 7.
    };
    if w.room <= 0. {
        return f;
    }
    let left = w.room - rest(&f);
    if left >= w.net_full {
        return f;
    }
    if left >= if w.net_name { w.net_short.min(NET_MIN) } else { w.net_short } {
        f.net = Net::Short;
        return f;
    }
    if !w.net_name && left + w.kbd >= w.net_short {
        (f.net, f.kbd) = (Net::Short, false);
        return f;
    }
    f.net = Net::Dot;
    let fits = |f: &Fit| rest(f) + w.net_dot <= w.room;
    let steps: [fn(&mut Fit); 6] = [
        |f| f.kbd = false,
        |f| f.word = false,
        |f| f.limits = false,
        |f| f.name = false,
        |f| f.counts = false,
        |f| f.gap = GAP_LEAST,
    ];
    for drop in steps {
        if fits(&f) {
            return f;
        }
        drop(&mut f);
    }
    while !fits(&f) && f.tab_max > TAB_MIN {
        f.tab_max = (f.tab_max - 4.).max(TAB_MIN);
    }
    f
}

impl Render for TitleBarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("title_bar");
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let demo = m.is_demo();
        // As the first chip under the tab counts («Отдают», «Качаются», «Активные»), so the
        // number on the tab is one the list explains.
        let busy = [m.active_count(Kind::Air), m.active_count(Kind::Intake)];
        // What holds the speeds now, with a change that is still on its way.
        let engine = m.engine_now();
        let quiet_on = engine.as_ref().is_some_and(|s| s.speed_mode == SpeedMode::Quiet);
        let limits = engine.as_ref().and_then(speed_menu::limits_text);
        let held = if quiet_on {
            Some(L("Quiet", "Тихо").to_owned())
        } else {
            limits.clone()
        };
        let theme_pref = m.prefs.theme;
        let settings_open = m.settings_open;
        let remote_saved = m.remote_saved;
        let pill = pill(&p, m);
        let (fixes_n, fixes_red) = fixes::tally(m);
        let fixes_probe = fixes::badge_probe(m);
        let maximized = window.is_maximized();
        let tabs = m.tabs();
        let shown = tabs.shown();
        let count_of = |t: TabId| match t {
            TabId::Air => busy[0],
            TabId::Intake => busy[1],
            TabId::All => busy[0] + busy[1],
            TabId::Stats => 0,
        };

        // What still fits (`fit`), from the widths of the parts as they are drawn below.
        let renaming_tab = self.rename.as_ref().map(|(t, _, _)| *t);
        let fit = {
            let tw = |window: &mut Window, s: &str, size: f32, weight: FontWeight| {
                figures_width(window, s, theme::fs(size), weight)
            };
            let n = shown.len().min(3) as f32;
            let dot = if pill.spin { 12. } else { 6. };
            let held_w = held
                .as_deref()
                .map_or(0., |s| 5. + tw(window, s, 12., FontWeight::SEMIBOLD));
            let mut tab_widths = Vec::new();
            for &t in shown.iter().take(3) {
                let label = if renaming_tab == Some(t) {
                    150.
                } else {
                    tw(window, &tabs.name(t), 13., FontWeight::MEDIUM)
                };
                let c = count_of(t);
                let count = if c > 0 {
                    8. + tw(window, &c.to_string(), 11., FontWeight::MEDIUM)
                } else {
                    0.
                };
                tab_widths.push((label, count));
            }
            fit(&Widths {
                // A few pixels of slack for the rounding of the layout.
                room: window.viewport_size().width.as_f32()
                    - chrome::lead(16., window)
                    - GAP
                    - chrome::captions()
                    - chrome::tail()
                    - 4.,
                brand: SIGN
                    + if demo {
                        10. + 12. + tw(window, L("DEMO", "ДЕМО"), 10., FontWeight::BOLD)
                    } else {
                        0.
                    },
                name: brand::name_width(NAME_CAP) - SIGN,
                tabs_frame: 8. + 2. + 6. + 2. * (n - 1.).max(0.) + n * (10. + 12. + 16. + 8.),
                tabs: tab_widths,
                palette: 34.,
                word: 8. + tw(window, L("Commands", "Команды"), 12., FontWeight::NORMAL),
                kbd: 8. + 12. + 7. + tw(window, &crate::keys::shown("Ctrl+P"), 10.5, FontWeight::MEDIUM),
                net_full: 16. + dot + 8. + tw(window, &pill.label, 11.5, FontWeight::MEDIUM),
                net_short: 16. + dot + 8. + tw(window, &pill.short, 11.5, FontWeight::MEDIUM),
                net_dot: 16. + dot,
                net_name: pill.name,
                tools: if held.is_some() { SPEED_HELD } else { 34. }
                    + 2. * 34.
                    + if remote_saved { GAP + 34. } else { 0. },
                limits: held_w,
                fixes: if fixes_n > 0 {
                    let n = tw(window, &fixes_n.to_string(), 12., FontWeight::SEMIBOLD);
                    GAP + 2. + 20. + 12. + 6. + n
                } else {
                    0.
                },
            })
        };

        let brand = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(10.))
            .child(if fit.name {
                brand::name(NAME_CAP, p.text, p.k).into_any_element()
            } else {
                brand::sign(SIGN, p.k).into_any_element()
            })
            .when(demo, |this| {
                this.child(
                    div()
                        .id("tb-demo")
                        .occlude()
                        .text_size(theme::fs(10.))
                        .line_height(theme::fs(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.amber)
                        .border_1()
                        .border_color(p.amber.opacity(0.45))
                        .rounded(theme::r(4.))
                        .px(px(5.))
                        .py(px(3.))
                        .child(L("DEMO", "ДЕМО"))
                        .tooltip(tip(L(
                            "The window runs on demo data",
                            "Окно работает на демонстрационных данных",
                        ))),
                )
            });

        // The screen switch: the tabs in the user's order and names; the highlight under the
        // open one slides to the one clicked (and moves at once for a key), the labels' colours
        // follow it. A hidden Statistics, open, lights none.
        if !cx.has_active_drag() {
            self.tab_drop = None;
        }
        let active = shown.iter().position(|t| *t == m.active_tab());
        let switch_at = self.switch_at.get();
        let tab_at = active.map(|i| self.tabs_at[i].get());
        // Until the tabs have been laid out once the highlight sits in its tab. It never slides
        // and the labels' colours change at once: tabs are switched all day long, and a glide
        // after every switch only got in the way (the owner, 2026-12-11).
        let placed = switch_at.size.width > px(0.) && tab_at.is_some_and(|b| b.size.width > px(0.));
        let tab_at = tab_at.unwrap_or_default();
        let pill_x = (tab_at.left() - switch_at.left()).as_f32();
        let pill_w = tab_at.size.width.as_f32();
        let lit: Vec<f32> = (0..shown.len())
            .map(|i| if Some(i) == active { 1. } else { 0. })
            .collect();
        let pill_shadow = vec![
            gpui_kit::BoxShadow {
                color: p.line_2,
                offset: gpui_kit::point(px(0.), px(1.)),
                blur_radius: px(0.),
                spread_radius: px(0.),
                inset: true,
            },
            gpui_kit::BoxShadow {
                color: gpui_kit::black().opacity(if p.dark { 0.25 } else { 0.08 }),
                offset: gpui_kit::point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            },
        ];
        let weak = cx.entity().downgrade();
        let (tabs_at, switch_cell) = (self.tabs_at.clone(), self.switch_at.clone());
        let renaming = self.rename.as_ref().map(|(t, st, _)| (*t, st.clone()));
        let menu_open = self.menu.is_some();
        let drop_at = self.tab_drop;

        let mut tab_buttons: Vec<AnyElement> = Vec::new();
        for (slot, &t) in shown.iter().enumerate().take(3) {
            let on = Some(slot) == active;
            let name = tabs.name(t);
            let count = count_of(t);
            let what = match t {
                TabId::Air => L("Seed your own files", "Раздача своих файлов"),
                TabId::Intake => L("Downloads", "Загрузки"),
                TabId::Stats => L("Statistics", "Статистика"),
                TabId::All => L("Seeds and downloads together", "Раздачи и загрузки вместе"),
            };
            // What the number counts, in the words of the chip that shows the same.
            let counted = match (t, lang()) {
                (TabId::Air, Lang::En) => format!(" · {count} seeding"),
                (TabId::Air, Lang::Ru) => format!(
                    " · {count} {}",
                    crate::i18n::plural(count as u64, ["", ""], ["отдаёт", "отдают", "отдают"])
                ),
                (TabId::Intake, Lang::En) => format!(" · {count} downloading"),
                (TabId::Intake, Lang::Ru) => format!(
                    " · {count} {}",
                    crate::i18n::plural(count as u64, ["", ""], ["качается", "качаются", "качаются"])
                ),
                (TabId::All, Lang::En) => format!(" · {count} active"),
                (TabId::All, Lang::Ru) => format!(
                    " · {count} {}",
                    crate::i18n::plural(count as u64, ["", ""], ["активна", "активны", "активны"])
                ),
                (TabId::Stats, _) => String::new(),
            };
            let hint = match lang() {
                Lang::En => format!(
                    "{what}{counted} (Ctrl+{}) · double-click to rename, right-click for more",
                    slot + 1
                ),
                Lang::Ru => format!(
                    "{what}{counted} (Ctrl+{}) · двойной щелчок — переименовать, правый — ещё",
                    slot + 1
                ),
            };
            let hint = crate::i18n::here(hint);
            // The label lights up as the highlight arrives under it (same weight, only colour).
            let color = theme::mix(p.text, p.text_2, lit[slot]);
            let (hover, press) = (p.text, p.raise_2);
            // The open tab's icon is filled.
            let icon = if t == TabId::Stats {
                theme::svg_icon_inherit_as(t.icon(), 16., on).into_any_element()
            } else {
                theme::svg_icon_as(
                    t.icon(),
                    16.,
                    if count > 0 {
                        theme::mix(p.k, color, lit[slot])
                    } else {
                        color
                    },
                    on,
                )
                .into_any_element()
            };
            let label: AnyElement = match &renaming {
                Some((rt, st)) if *rt == t => div()
                    .w(px(150.))
                    .text_size(theme::fs(13.))
                    .child(
                        Input::new(st)
                            .appearance(false)
                            .bordered(false)
                            .h(px(22.))
                            .px_0()
                            .text_size(theme::fs(13.)),
                    )
                    .into_any_element(),
                _ => div()
                    .max_w(px(fit.tab_max))
                    .truncate()
                    .child(name.clone())
                    .into_any_element(),
            };
            let marker = match drop_at {
                Some((target, after)) if target == t => Some(drag::marker(true, p.k).map(|d| {
                    if after {
                        d.right(px(-2.))
                    } else {
                        d.left(px(-2.))
                    }
                })),
                _ => None,
            };
            let ghost_name = name.clone();
            let icon_name = t.icon();
            tab_buttons.push(
                div()
                    .id(SharedString::from(format!("tab-{t:?}")))
                    .debug_selector(move || format!("tab-{t:?}"))
                    .occlude()
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(10.))
                    .pr(px(12.))
                    .py(px(4.))
                    .rounded(theme::r(8.))
                    .text_size(theme::fs(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color)
                    .cursor_pointer()
                    .key_stop()
                    .child(measure(
                        tabs_at.clone(),
                        Some(slot),
                        switch_cell.clone(),
                        weak.clone(),
                    ))
                    // Before the tabs are measured the open one carries the highlight itself.
                    .when(on && !placed, |this| {
                        this.bg(p.menu).shadow(pill_shadow.clone())
                    })
                    // The open tab keeps its hover and press styles too (they change nothing on
                    // it): GPUI tracks the pointer only for an element that has them, so a tab
                    // left while open would otherwise come back lit as if still under it.
                    .hover(move |s| s.text_color(hover))
                    .active(move |s| {
                        let s = s.text_color(hover);
                        if on { s } else { s.bg(press) }
                    })
                    .child(icon)
                    .child(label)
                    .when(count > 0 && fit.counts, |this| {
                        this.child(
                            div()
                                .text_size(theme::fs(11.))
                                .font_features(theme::tnum())
                                .text_color(p.text_3)
                                .child(count.to_string()),
                        )
                    })
                    .children(marker)
                    .when(!menu_open && renaming.is_none(), |d| d.tooltip(tip(hint)))
                    .on_drag(TabMove(t), move |_, at, _, cx| {
                        drag::Ghost::new(ghost_name.clone(), Some(icon_name), at, cx)
                    })
                    .on_drag_move(
                        cx.listener(move |this, ev: &DragMoveEvent<TabMove>, _, cx| {
                            this.tab_drag_over(t, ev, cx)
                        }),
                    )
                    // The tabs lie over the switch and take the pointer from it (`occlude`):
                    // a drop is told to the tab under it, not to the switch.
                    .on_drop(cx.listener(|this, m: &TabMove, _, cx| this.drop_tab(m.0, cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.tab_menu(t, ev.position, window, cx);
                            window.prevent_default();
                        }),
                    )
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        if this.rename.as_ref().is_some_and(|(rt, _, _)| *rt == t) {
                            return;
                        }
                        if ev.click_count() >= 2 {
                            this.start_rename(t, window, cx);
                            return;
                        }
                        // The open tab stays as it is: opening it again would empty its search
                        // and picks, and the first click of a double click (renaming) lands here.
                        if on {
                            return;
                        }
                        this.model.update(cx, |m, cx| m.open_tab(t, cx));
                    }))
                    .into_any_element(),
            );
        }

        // The highlight is its own box under the labels, so it can travel between them.
        let highlight = (placed && active.is_some()).then(|| {
            div()
                .absolute()
                .top(px(3.))
                .bottom(px(3.))
                .left(px(pill_x))
                .w(px(pill_w))
                .rounded(theme::r(8.))
                .bg(p.menu)
                .shadow(pill_shadow.clone())
        });
        let switch = div()
            .ml(px(8.))
            .flex_shrink_0()
            .relative()
            .flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(theme::r(11.))
            .bg(p.bg_2)
            .border_1()
            .border_color(p.line)
            .child(measure(
                tabs_at.clone(),
                None,
                switch_cell.clone(),
                weak.clone(),
            ))
            .children(highlight)
            .children(tab_buttons)
            .on_drop(cx.listener(|this, m: &TabMove, _, cx| this.drop_tab(m.0, cx)));

        let _ = (pill.bg, pill.border, pill.glyph);
        let ok = pill.color != p.red && !pill.spin;
        let net_fg = if pill.color == p.red { p.red } else { p.text_2 };
        // Short of room the pill says less; the tooltip then starts with what it would say.
        let (net_label, net_tip) = match fit.net {
            Net::Full => (Some(pill.label), pill.tip),
            Net::Short | Net::Dot => {
                let tip = if pill.tip.is_empty() {
                    pill.label
                } else {
                    format!("{}. {}", pill.label, pill.tip)
                };
                ((fit.net == Net::Short).then_some(pill.short), tip)
            }
        };
        let net = div()
            .id("tb-pill")
            .debug_selector(|| "tb-pill".into())
            .occlude()
            .h(theme::ctl(28.))
            .px(px(8.))
            .rounded(theme::r(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(theme::fs(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(net_fg)
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.text_color(p.text))
            .active(move |s| s.text_color(p.text).bg(p.raise_2))
            .child(div().flex_shrink_0().child(if pill.spin {
                motion::spinner_in("tb-pill-spin", 12., p.text_2, cx.reduce_motion())
            } else {
                motion::status_dot(6., if ok { p.k } else { p.red }, ok).into_any_element()
            }))
            // At the last the label is cut with "…" rather than by the button beside it.
            .children(net_label.map(|l| div().min_w_0().truncate().child(l)))
            // A start: how far its step got, along the foot of the pill (issue #12).
            .when_some(pill.progress, |d, part| {
                d.relative().child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .right(px(8.))
                        .bottom(px(3.))
                        .h(px(2.))
                        .rounded_full()
                        .bg(p.line)
                        .child(div().h_full().rounded_full().w(relative(part)).bg(p.k)),
                )
            })
            .when(!net_tip.is_empty(), |this| this.tooltip(tip(net_tip)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| m.open_net_state(cx));
            }));

        // «Что починить»: how many troubles there are, in both networks, on every tab; gone
        // when there are none.
        let fixes_badge = (fixes_n > 0).then(|| {
            let (c, ground, edge) = fixes::badge_colors(fixes_red, &p);
            let (hover, press) = (c.opacity(0.22), c.opacity(0.30));
            div()
                .id("fix-badge")
                .debug_selector(|| "fix-badge".into())
                .occlude()
                .relative()
                .flex_shrink_0()
                .h(theme::ctl(28.))
                .px(px(10.))
                .rounded(theme::r(8.))
                .border_1()
                .border_color(edge)
                .bg(ground)
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(theme::fs(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(theme::tnum())
                .text_color(c)
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(press))
                .child(fixes_probe)
                .child(theme::svg_icon_inherit_as("triangle-alert", 12., true))
                .child(fixes_n.to_string())
                .tooltip(tip(fixes::badge_tip(fixes_n)))
                .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                    this.model.update(cx, |m, cx| fixes::press_badge(m, e, cx));
                }))
        });

        let (tool_hover_bg, tool_hover_fg) = (p.raise_2, p.text);
        // Short of room it drops its shortcut, then its word: a square with the magnifier.
        let palette_face = div()
            .flex_shrink_0()
            .h(theme::ctl(28.))
            .map(|d| {
                if fit.word {
                    d.pl(px(10.)).pr(px(8.))
                } else {
                    d.w(px(34.)).justify_center()
                }
            })
            .rounded(theme::r(8.))
            .border_1()
            .border_color(p.line)
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(theme::fs(12.))
            .text_color(p.text_3)
            .child(theme::svg_icon_inherit("command", 16.))
            .when(fit.word, |d| d.child(L("Commands", "Команды")))
            .when(fit.word && fit.kbd, |d| {
                d.child(
                    div()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(theme::r(4.))
                        .border_1()
                        .border_color(p.line_2)
                        .text_size(theme::fs(10.5))
                        .line_height(theme::fs(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_2)
                        .child(crate::keys::shown("Ctrl+P")),
                )
            });
        let palette_btn = tool(
            "tb-palette",
            palette_face,
            p.raise_3,
            tool_hover_fg,
            Some(p.line_2),
        )
        .tooltip(tip(L(
            "Command palette — search actions, torrents & settings (Ctrl+P)",
            "Палитра команд — быстрый поиск действий, торрентов и настроек (Ctrl+P)",
        )))
        .on_click(cx.listener(|this, _, _, cx| {
            this.model.update(cx, |m, cx| m.toggle_palette(cx));
        }));

        // The speed: a rocket while nothing holds it; amber, with what does, when a limit or
        // Quiet mode is on. A press opens its menu, Ctrl+Shift+Q is Quiet at once.
        let speed_open = self.speed.is_open();
        let (speed_bg, speed_hover, speed_fg, speed_hover_fg) = if held.is_some() {
            let on = p.amber.opacity(0.24);
            let ground = if speed_open { on } else { p.amber.opacity(0.16) };
            (ground, on, p.amber, p.amber)
        } else if speed_open {
            (tool_hover_bg, tool_hover_bg, tool_hover_fg, tool_hover_fg)
        } else {
            (gpui_kit::transparent_black(), tool_hover_bg, p.text_2, tool_hover_fg)
        };
        let speed_tip = match (&limits, quiet_on, lang()) {
            (None, _, Lang::En) => "No speed limits. Click to set one\nCtrl+Shift+Q: Quiet mode at once".to_owned(),
            (None, _, Lang::Ru) => "Скорость без пределов. Щёлкните, чтобы задать предел\nCtrl+Shift+Q — сразу тихий режим".to_owned(),
            (Some(l), true, Lang::En) => format!("Quiet mode: {l}. Click to change the limits\nCtrl+Shift+Q: back to full speed"),
            (Some(l), true, Lang::Ru) => format!("Тихий режим: {l}. Щёлкните, чтобы сменить пределы\nCtrl+Shift+Q — вернуть полную скорость"),
            (Some(l), false, Lang::En) => format!("Speed limits: {l}. Click to change them\nCtrl+Shift+Q: Quiet mode at once"),
            (Some(l), false, Lang::Ru) => format!("Пределы скорости: {l}. Щёлкните, чтобы сменить\nCtrl+Shift+Q — сразу тихий режим"),
        };
        let speed_face = div()
            .relative()
            .flex_shrink_0()
            .map(|d| {
                if held.is_some() {
                    d.h(theme::ctl(28.))
                        .px(px(9.))
                        .rounded(theme::r(7.))
                        .gap(px(5.))
                        .text_size(theme::fs(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(theme::tnum())
                        .whitespace_nowrap()
                } else {
                    d.w(px(34.)).h(theme::ctl(32.)).rounded(theme::r(6.))
                }
            })
            .flex()
            .items_center()
            .justify_center()
            .bg(speed_bg)
            .text_color(speed_fg)
            .child(self.speed.probe())
            // What is on is filled.
            .child(theme::svg_icon_inherit_as(
                match (quiet_on, held.is_some()) {
                    (true, _) => "feather",
                    (_, true) => "gauge",
                    _ => "rocket",
                },
                16.,
                held.is_some(),
            ))
            .children(held.filter(|_| fit.limits));
        let speed_btn = tool("tb-speed", speed_face, speed_hover, speed_hover_fg, None)
            .debug_selector(|| "tb-speed".into())
            .when(!speed_open, |d| d.tooltip(tip(speed_tip)))
            // On the press, so that a second one puts the menu away.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    window.prevent_default();
                    let model = this.model.clone();
                    SpeedMenu::press(this, |v| &mut v.speed, &model, false, window, cx);
                }),
            )
            .on_click(cx.listener(|this, e: &ClickEvent, window, cx| {
                if matches!(e, ClickEvent::Keyboard(_)) {
                    let model = this.model.clone();
                    SpeedMenu::press(this, |v| &mut v.speed, &model, false, window, cx);
                }
            }));
        let speed_menu = self.speed.draw("tb-speed-menu", false, window, cx);

        let (theme_icon, theme_tip) = match theme_pref {
            ThemePref::Dark => (
                "moon",
                L(
                    "Theme: Dark — click to switch (Ctrl+Shift+T)",
                    "Тема: тёмная — переключить (Ctrl+Shift+T)",
                ),
            ),
            ThemePref::Light => (
                "sun",
                L(
                    "Theme: Light — click to switch (Ctrl+Shift+T)",
                    "Тема: светлая — переключить (Ctrl+Shift+T)",
                ),
            ),
            ThemePref::System => (
                "monitor",
                L(
                    "Theme: Match Windows — click to switch (Ctrl+Shift+T)",
                    "Тема: как в Windows — переключить (Ctrl+Shift+T)",
                ),
            ),
        };
        let square = || {
            div()
                .flex_shrink_0()
                .w(px(34.))
                .h(theme::ctl(32.))
                .rounded(theme::r(6.))
                .flex()
                .items_center()
                .justify_center()
        };
        let theme_btn = tool(
            "tb-theme",
            square()
                .text_color(p.text_2)
                .child(theme::svg_icon_inherit(theme_icon, 16.)),
            tool_hover_bg,
            tool_hover_fg,
            None,
        )
        .tooltip(tip(theme_tip))
        .on_click(cx.listener(|this, _, _, cx| {
            this.model.update(cx, |m, cx| m.cycle_theme(cx));
        }));

        // Only for who has one: the page of a qBittorrent on another computer.
        let remote = remote_saved.then(|| {
            tool(
                "tb-remote",
                square()
                    .text_color(p.text_2)
                    .child(theme::svg_icon_inherit("satellite-dish", 16.)),
                tool_hover_bg,
                tool_hover_fg,
                None,
            )
            .debug_selector(|| "tb-remote".into())
            .tooltip(tip(L(
                "qBittorrent on another computer",
                "qBittorrent на другом компьютере",
            )))
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| m.open_remote(true, cx));
            }))
        });
        let settings = tool(
            "tb-settings",
            square()
                .when(settings_open, |this| this.bg(tool_hover_bg))
                .text_color(if settings_open { p.text } else { p.text_2 })
                .child(theme::svg_icon_inherit_as("settings", 16., settings_open)),
            tool_hover_bg,
            tool_hover_fg,
            None,
        )
        .tooltip(tip(L("Settings (Ctrl+,)", "Настройки (Ctrl+,)")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.model
                .update(cx, |m, cx| m.open_settings(true, None, cx));
        }));

        let cap = |id: &'static str, g: char, area: WindowControlArea, close: bool| {
            let (hover_bg, hover_fg): (Hsla, Hsla) = if close {
                // Windows' own red of the close button (`.cap-x:hover`).
                (gpui_kit::rgb(0xc42b1c).into(), gpui_kit::white())
            } else {
                (p.raise_2, p.text)
            };
            div()
                .id(id)
                .w(px(size::CAPTION_BUTTON))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.text_2)
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .window_control_area(area)
                .child(theme::caption_icon(g, 10.))
        };
        let caps = div()
            .flex()
            .flex_shrink_0()
            .h_full()
            .child(cap(
                "cap-min",
                glyph::MINIMIZE,
                WindowControlArea::Min,
                false,
            ))
            .child(cap(
                "cap-max",
                if maximized {
                    glyph::RESTORE
                } else {
                    glyph::MAXIMIZE
                },
                WindowControlArea::Max,
                false,
            ))
            .child(cap(
                "cap-close",
                glyph::CLOSE,
                WindowControlArea::Close,
                true,
            ));

        // A tab's menu drops in at the pointer and leaves the same way.
        let menu_v = anim::pop(window, cx, "tb-tab-menu", self.menu.is_some());
        if menu_v.is_none() {
            self.menu_gone = None;
        }
        let live = self
            .menu
            .as_ref()
            .map(|(menu, at, _)| (menu.clone(), *at, true));
        let gone = self.menu_gone.clone().map(|(menu, at)| (menu, at, false));
        let menu_el = menu_v.zip(live.or(gone)).map(|(v, (menu, at, live))| {
            let card = div().relative().child(menu).when(!live, |d| {
                d.child(
                    div()
                        .id("tb-menu-gone")
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .occlude(),
                )
            });
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(anim::popped(card, v, false)),
            )
            .with_priority(2)
        });

        // Cached by the window (`app.rs`), the bar is laid out on its own in the box it was
        // given: it fills that box, rather than taking the width of its content.
        div()
            .size_full()
            .id("title-bar")
            .on_action(cx.listener(|this, _: &CloseTop, _, cx| {
                if this.rename.is_some() {
                    this.finish_rename(false, cx);
                } else if let Some((menu, _, _)) = &this.menu {
                    let menu = menu.clone();
                    menu.update(cx, |_, cx| cx.emit(DismissEvent));
                } else if this.speed.close(cx) {
                } else {
                    cx.propagate();
                }
            }))
            .h(px(size::title_bar()))
            .flex_shrink_0()
            .border_b_1()
            .border_color(p.line)
            .flex()
            .items_center()
            .gap_3()
            // No background of its own: the window's (`--bg`, or Mica through it) shows.
            .child(
                // Everything but the window buttons; its empty parts move the window.
                div()
                    .id("tb-drag")
                    .flex_1()
                    .min_w_0()
                    // `fit` keeps the parts within it; should a few pixels still be short,
                    // they are cut here and never run over the window buttons.
                    .overflow_hidden()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(fit.gap))
                    .pl(px(chrome::lead(16., window)))
                    .pr(px(chrome::tail()))
                    .map(|d| chrome::drag(d, window, cx))
                    .child(brand)
                    .child(switch)
                    .child(palette_btn)
                    .child(div().flex_1().min_w(px(SPACER)))
                    .children(fixes_badge)
                    .child(net)
                    .children(remote)
                    .child(speed_btn)
                    .child(theme_btn)
                    .child(settings),
            )
            .children((chrome::captions() > 0.).then_some(caps))
            .children(menu_el)
            .children(speed_menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(room: f32) -> Widths {
        Widths {
            room,
            brand: 60.,
            name: 70.,
            tabs_frame: 150.,
            tabs: vec![(40., 16.), (70., 16.), (80., 0.)],
            palette: 34.,
            word: 60.,
            kbd: 50.,
            net_full: 220.,
            net_short: 110.,
            net_dot: 22.,
            net_name: true,
            tools: 126.,
            limits: 0.,
            fixes: 0.,
        }
    }

    /// Everything but the network pill: 60 + 70 + 150 + 190 + 32 + 34 + 60 + 50 + 126 + 92.
    const REST: f32 = 864.;

    /// The badge takes its room from the others and never goes itself.
    #[test]
    fn the_badge_takes_its_room_from_the_others() {
        let with = |room: f32| {
            fit(&Widths {
                fixes: 60.,
                ..widths(room)
            })
        };
        assert_eq!(with(REST + 60. + 220.), fit(&widths(REST + 220.)));
        assert_eq!(with(REST + 220.).net, Net::Short);
        assert_eq!(with(REST + 22.), fit(&widths(REST + 22. - 60.)));
    }

    /// The words of the speed button go after those of the command box, before the name.
    #[test]
    fn the_limits_give_way_after_the_commands() {
        let with = |room: f32| {
            fit(&Widths {
                limits: 80.,
                ..widths(room)
            })
        };
        assert!(with(REST + 80. + 220.).limits);
        let f = with(REST + 80. + 22. - 110.);
        assert!(!f.word && f.limits && f.name);
        let f = with(REST + 80. + 22. - 111.);
        assert!(!f.limits && f.name);
    }

    #[test]
    fn the_bar_gives_way_in_its_order() {
        let all = fit(&widths(REST + 220.));
        assert_eq!(all.net, Net::Full);
        assert!(all.kbd && all.word && all.name && all.counts);
        // The status shortens, then is cut down to its narrowest, then keeps its dot.
        assert_eq!(fit(&widths(REST + 219.)).net, Net::Short);
        assert_eq!(fit(&widths(REST + NET_MIN)).net, Net::Short);
        let dot = fit(&widths(REST + NET_MIN - 1.));
        assert_eq!((dot.net, dot.kbd), (Net::Dot, true));
        // Words are never cut: the command box's shortcut goes for them, then they do.
        let words = |room: f32| fit(&Widths { net_name: false, ..widths(room) });
        assert_eq!((words(REST + 110.).net, words(REST + 110.).kbd), (Net::Short, true));
        assert_eq!((words(REST + 60.).net, words(REST + 60.).kbd), (Net::Short, false));
        assert_eq!((words(REST + 59.).net, words(REST + 59.).kbd), (Net::Dot, true));
        // Then the shortcut, the word, the name and the counts go, in that order.
        let f = fit(&widths(REST + 22. - 50.));
        assert_eq!((f.kbd, f.word, f.name), (false, true, true));
        let f = fit(&widths(REST + 22. - 110.));
        assert_eq!((f.word, f.name), (false, true));
        let f = fit(&widths(REST + 22. - 180.));
        assert_eq!((f.name, f.counts), (false, true));
        let f = fit(&widths(REST + 22. - 212.));
        assert_eq!((f.counts, f.tab_max), (false, TAB_MAX));
        // The parts stand closer before a name is cut.
        let f = fit(&widths(REST + 22. - 232.));
        assert_eq!((f.gap, f.tab_max), (GAP_LEAST, TAB_MAX));
        // At the last the names are cut, never below their least.
        let f = fit(&widths(REST + 22. - 260.));
        assert!(f.tab_max < 80. && f.tab_max >= TAB_MIN, "{}", f.tab_max);
        assert_eq!(fit(&widths(100.)).tab_max, TAB_MIN);
    }
}
