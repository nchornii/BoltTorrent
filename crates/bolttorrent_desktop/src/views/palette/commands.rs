//! The commands of the palette: what each does, the key it is kept by, and which of them there are now.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    /// The last commands run.
    Recent,
    /// For what is selected, called by its name.
    Here,
    /// The common commands.
    Main,
    Actions,
    Torrents,
    Settings,
    /// Looking for it elsewhere.
    Web,
}

impl Group {
    /// `here`: what is selected.
    pub(super) fn label(self, here: &str) -> String {
        match self {
            Group::Recent => L("Recent", "Недавнее"),
            Group::Here => here,
            Group::Main => L("Common", "Главное"),
            Group::Actions => L("Commands", "Команды"),
            Group::Torrents => L("Torrents", "Раздачи"),
            Group::Settings => L("Settings", "Настройки"),
            Group::Web => L("Search", "Поиск"),
        }
        .to_owned()
    }
}

#[derive(Clone, Debug)]
pub(super) enum PaletteAction {
    Mode(Kind),
    /// The one list, from Statistics.
    List,
    /// Air and Intake into one tab, or back into two.
    ToggleMerge,
    /// Settings → Network at the switch of seeding through a VPN.
    AirSetting,
    Stats,
    /// Statistics of everything, or of one direction alone.
    StatsFlow(Flow),
    Achievements,
    /// The list «Что починить» (`views::fixes`).
    Fixes,
    /// The same list with its hidden part unfolded.
    HiddenFixes,
    AddTorrent,
    CreateTorrent,
    ToggleQuiet,
    CycleTheme,
    FreeSpace,
    /// Another language of the window.
    Speak(Lang),
    ToggleHero,
    /// The speed tile's chart shows this much time.
    Chart(ChartSpan),
    ToggleMini,
    ToggleView,
    OpenSearch,
    OpenSearchPlugins,
    OpenRss,
    /// «Remote qBittorrent» (`views::remote`).
    OpenRemote,
    OpenLogs,
    OpenSettings(Option<SettingsSection>),
    /// A row of Settings, by its id.
    OpenSetting(SettingsSection, SharedString),
    /// The open tab's torrents; all of them in the one list.
    PauseAll(Option<Kind>),
    ResumeAll(Option<Kind>),
    OpenTorrent(Kind, String),
    SetLook(Look),
    /// A panel into a window of its own, or back (`views::popout`).
    Detach(crate::layout::Panel),
    /// A change of the arrangement (`layout.rs`).
    Arrange(fn(&mut crate::layout::Layout)),
    /// The files picked in the Files tab are checked (issue #42), or that is stopped.
    CheckFiles,
    StopCheckFiles,
    /// A torrent command on the picked rows or the selected one.
    Row(RowAct),
    Events,
    Health,
    /// Looks for a newer version, or shows the news of the one that was found.
    Updates,
    /// The news of the version that runs.
    WhatsNew,
    AfterDone(AfterDone),
    /// Pauses (true) or resumes the open tab's session (`views::session_ctl`).
    Session(bool),
    Lock,
    /// Brings the torrents just removed back (`AppModel::bring_last_back`).
    BringBack,
    /// The search for torrents with these words.
    SearchFor(String),
    /// The shortcuts that work now (F1).
    Keys,
}

impl PaletteAction {
    /// What the action is called in the list of the last ones run, over restarts; None for one
    /// that is not a command (a torrent, a row of Settings), or is over once it was run.
    pub(super) fn key(&self) -> Option<String> {
        match self {
            PaletteAction::Arrange(_)
            | PaletteAction::OpenTorrent(..)
            | PaletteAction::OpenSetting(..)
            | PaletteAction::BringBack
            | PaletteAction::SearchFor(_) => None,
            a => Some(format!("{a:?}")),
        }
    }
}

#[derive(Clone)]
pub(super) struct PaletteItem {
    pub(super) group: Group,
    pub(super) svg: Option<&'static str>,
    pub(super) glyph: Option<char>,
    pub(super) accent: Option<Hsla>,
    pub(super) title: String,
    pub(super) subtitle: Option<String>,
    pub(super) shortcut: Option<&'static str>,
    pub(super) action: PaletteAction,
    /// What it is also known by, in both languages.
    pub(super) keywords: String,
}

pub(super) type Command<A> = (&'static str, String, &'static str, Option<&'static str>, A);

/// Commands that are not about one torrent: several links, the journal, after-done. `air`:
/// seeding through a VPN is on, so it has a health to look at. `say`: what there is to say of a
/// newer version.
fn more_actions(after: AfterDone, air: bool, say: &Say) -> Vec<Command<PaletteAction>> {
    let mut out: Vec<Command<PaletteAction>> = vec![
        (
            "history",
            L("Open the event log", "Открыть журнал событий").to_owned(),
            "events journal log history adapter tracker события журнал история",
            Some("Ctrl+Shift+E"),
            PaletteAction::Events,
        ),
        (
            "radio-tower",
            L("Seed through a VPN…", "Раздача через VPN…").to_owned(),
            "vpn seed air adapter kill switch settings раздача эфир адаптер впн настройки",
            None,
            PaletteAction::AirSetting,
        ),
        (
            "keyboard",
            L("Shortcuts that work here", "Клавиши, которые работают здесь").to_owned(),
            "keys keyboard shortcuts hotkeys help клавиатура клавиши сочетания горячие справка",
            Some("F1"),
            PaletteAction::Keys,
        ),
        (
            "package",
            say.menu(),
            "check update upgrade new version release проверить обновление обновления обновить новая версия",
            None,
            PaletteAction::Updates,
        ),
        (
            "newspaper",
            L("What's new in BoltTorrent", "Что нового в BoltTorrent").to_owned(),
            "news changelog changes release версия новости изменения список что изменилось",
            None,
            PaletteAction::WhatsNew,
        ),
        (
            "circle-stop",
            L("Pause the session", "Приостановить сессию").to_owned(),
            "session pause stop everything сессия пауза остановить всё",
            None,
            PaletteAction::Session(true),
        ),
        (
            "circle-play",
            L("Resume the session", "Продолжить сессию").to_owned(),
            "session resume start сессия продолжить",
            None,
            PaletteAction::Session(false),
        ),
        (
            "lock",
            L("Lock BoltTorrent", "Заблокировать BoltTorrent").to_owned(),
            "lock password блокировка пароль закрыть",
            Some("Ctrl+Alt+L"),
            PaletteAction::Lock,
        ),
    ];
    if air {
        out.push((
            "heart-pulse",
            L("Health of Air (VPN seeding)", "Здоровье Эфира (раздачи через VPN)").to_owned(),
            "health why not seeding adapter port incoming trackers vpn здоровье почему не раздаёт адаптер порт входящие трекеры",
            None,
            PaletteAction::Health,
        ));
    }
    for (v, title) in [
        (
            AfterDone::Nothing,
            L(
                "When downloads finish: do nothing",
                "Когда всё скачается: ничего не делать",
            ),
        ),
        (
            AfterDone::Sleep,
            L(
                "When downloads finish: sleep",
                "Когда всё скачается: перевести в сон",
            ),
        ),
        (
            AfterDone::Shutdown,
            L(
                "When downloads finish: shut down",
                "Когда всё скачается: выключить компьютер",
            ),
        ),
        (
            AfterDone::Quit,
            L(
                "When downloads finish: quit BoltTorrent",
                "Когда всё скачается: выйти из BoltTorrent",
            ),
        ),
    ] {
        if v != after {
            out.push((
                "power",
                title.to_owned(),
                "after done finish sleep shutdown power quit exit сон выключить после выйти выход",
                None,
                PaletteAction::AfterDone(v),
            ));
        }
    }
    out
}

impl PaletteView {
    pub(super) fn execute(&mut self, action: PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        if let Some(key) = action.key() {
            self.model.update(cx, |m, cx| m.palette_ran(key, RECENT_KEPT, cx));
        }
        match action {
            PaletteAction::Row(act) => return row_actions::run(&self.model, act, None, cx),
            PaletteAction::AfterDone(v) => return row_actions::set_after_done(&self.model, v, cx),
            _ => {}
        }
        self.model.update(cx, |m, cx| match action {
            PaletteAction::Row(_) | PaletteAction::AfterDone(_) => {}
            PaletteAction::CheckFiles => {
                if let Some((hash, files)) = m.files_picked.clone() {
                    crate::views::check_files::start(m, hash, files, cx);
                }
            }
            PaletteAction::StopCheckFiles => {
                if let Some(h) = m.selected_torrent().map(|t| t.info_hash.clone()) {
                    let what = L("Couldn't stop the check", "Не удалось остановить проверку");
                    let call = m.backend().stop_file_check(&h);
                    m.act(what, call, cx).detach();
                }
            }
            PaletteAction::BringBack => {
                m.bring_last_back(cx);
            }
            PaletteAction::SearchFor(words) => m.search_for(words, cx),
            PaletteAction::Keys => m.open_keys(true, cx),
            PaletteAction::Events => m.open_events(cx),
            PaletteAction::Health => m.open_health(true, cx),
            PaletteAction::Updates => m.look_for_updates(cx),
            PaletteAction::WhatsNew => m.open_whats_new(cx),
            PaletteAction::Mode(k) => m.set_mode(k, cx),
            PaletteAction::List => m.close_stats(cx),
            PaletteAction::AirSetting => m.open_air_setting(cx),
            PaletteAction::ToggleMerge => m.edit_tabs(|t| t.merged = !t.merged, cx),
            PaletteAction::Stats => m.open_stats(cx),
            PaletteAction::StatsFlow(flow) => {
                m.edit_stats(|s| s.flow = flow, cx);
                m.open_stats(cx);
            }
            PaletteAction::Achievements => m.open_achievements(true, None, cx),
            PaletteAction::Fixes => m.open_fixes(true, cx),
            PaletteAction::HiddenFixes => m.open_hidden_fixes(cx),
            PaletteAction::AddTorrent => m.open_gate(
                Some(Gate {
                    kind: m.mode,
                    source: None,
                }),
                cx,
            ),
            PaletteAction::CreateTorrent => m.open_create(true, cx),
            PaletteAction::ToggleQuiet => m.toggle_quiet(cx),
            PaletteAction::CycleTheme => m.cycle_theme(cx),
            PaletteAction::FreeSpace => m.open_space(None, cx),
            PaletteAction::Speak(l) => m.set_lang(l, cx),
            PaletteAction::ToggleHero => m.toggle_hero_compact(cx),
            PaletteAction::Chart(s) => m.set_chart(ChartAt::Tile, Some(s), cx),
            PaletteAction::ToggleMini => cx.defer(super::super::mini::toggle),
            PaletteAction::ToggleView => {
                let next = match m.view {
                    ViewMode::Rows => ViewMode::Table,
                    ViewMode::Table => ViewMode::Rows,
                };
                m.set_view(next, cx);
            }
            PaletteAction::OpenSearch => m.open_search(true, cx),
            PaletteAction::OpenSearchPlugins => m.open_plugins(true, cx),
            PaletteAction::OpenRss => m.open_rss(true, cx),
            PaletteAction::OpenRemote => m.open_remote(true, cx),
            PaletteAction::OpenLogs => m.open_logs(true, cx),
            PaletteAction::Session(paused) => super::super::session_ctl::pause_in(m, paused, cx),
            PaletteAction::Lock => super::super::session_ctl::lock_in(m, cx),
            PaletteAction::OpenSettings(sec) => m.open_settings(true, sec, cx),
            PaletteAction::OpenSetting(sec, id) => m.open_settings_at(sec, &id, cx),
            PaletteAction::PauseAll(k) | PaletteAction::ResumeAll(k) => {
                let pause = matches!(action, PaletteAction::PauseAll(_));
                let what = row_actions::pause_what(pause);
                row_actions::batch_in(m, what, |b| b.pause_all(k, pause), None, cx);
            }
            PaletteAction::OpenTorrent(k, hash) => {
                m.set_mode(k, cx);
                *m.selected.get_mut(k) = Some(hash.clone());
                m.open_details(Some(hash), None, cx);
            }
            PaletteAction::SetLook(l) => m.set_look(l, cx),
            PaletteAction::Detach(p) => cx.defer(move |cx| super::super::popout::toggle(cx, p)),
            PaletteAction::Arrange(edit) => m.edit_layout(edit, cx),
        });
    }

    /// Every command there is now, on the selection too, known by its name in the other language
    /// as well.
    pub(super) fn commands(&self, cx: &App) -> Vec<PaletteItem> {
        let mut items = self.commands_as_said(cx);
        let others = in_other(|| self.commands_as_said(cx));
        for (item, other) in items.iter_mut().zip(others) {
            item.keywords.push(' ');
            item.keywords.push_str(&other.title);
        }
        items
    }

    fn commands_as_said(&self, cx: &App) -> Vec<PaletteItem> {
        let m = self.model.read(cx);
        let after = m.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done);
        let more = more_actions(after, m.air_on(), &m.update_say());
        let mut items = window_commands(m, cx);
        items.extend(other_languages());
        items.extend(chart_spans(m));
        items.extend(more.into_iter().map(|(svg, title, words, key, act)| command(svg, title, words, key, act)));
        items.extend(bring_back(m, cx));
        items.extend(picked_files(m));
        items.extend(on_the_selection(m));
        items
    }
}

/// A line that does something: its icon, its name, what else it is found by, its key.
fn command(
    svg: &'static str,
    title: impl Into<String>,
    words: impl Into<String>,
    shortcut: Option<&'static str>,
    action: PaletteAction,
) -> PaletteItem {
    PaletteItem {
        group: Group::Actions,
        svg: Some(svg),
        glyph: None,
        accent: None,
        title: title.into(),
        subtitle: None,
        shortcut,
        action,
        keywords: words.into(),
    }
}

impl PaletteItem {
    /// What it is about, beside its name.
    fn about(mut self, of: impl Into<String>) -> Self {
        self.subtitle = Some(of.into());
        self
    }
}

/// The commands of the window itself: where to go, what to open, how it looks.
fn window_commands(m: &AppModel, cx: &App) -> Vec<PaletteItem> {
    use PaletteAction::*;
    let quiet_on = m
        .snap
        .as_deref()
        .is_some_and(|s| s.settings.speed_mode == SpeedMode::Quiet);
    let compact = m.hero_compact();
    let arrangement = &m.prefs.layout;
    let table = m.view == ViewMode::Table;

    // The tabs by the names the user gave them, with the key of their place in the bar.
    let tabs = m.tabs();
    let key_of = |t: TabId| -> Option<&'static str> {
        let shown = tabs.shown_as(t)?;
        ["Ctrl+1", "Ctrl+2", "Ctrl+3"]
            .get(tabs.index(shown)?)
            .copied()
    };
    let air_on = m.air_on();
    let go = |t: TabId| Lf!("Switch to {name}", "Перейти: {name}", name = tabs.name(t));
    let vpn = L("VPN seeding", "раздача через VPN");
    let go_all = go(TabId::All);
    // In the one list the two networks have no tab: the choice is what the tiles tell of.
    let (go_air, go_intake) = if tabs.merged {
        let tiles = L("Tiles", "Плитки");
        (
            format!("{tiles}{colon}{} ({vpn})", tabs.name(TabId::Air), colon = crate::i18n::colon()),
            format!("{tiles}{colon}{}", tabs.name(TabId::Intake), colon = crate::i18n::colon()),
        )
    } else {
        (format!("{} ({vpn})", go(TabId::Air)), go(TabId::Intake))
    };
    let go_stats = Lf!("Open {name}", "Открыть: {name}", name = tabs.name(TabId::Stats));
    let (air_name, intake_name) = (tabs.name(TabId::Air), tabs.name(TabId::Intake));
    let merge = if tabs.merged {
        Lf!(
            "Split into «{air_name}» and «{intake_name}»",
            "Разделить на «{air_name}» и «{intake_name}»",
        )
    } else {
        Lf!(
            "Merge «{air_name}» and «{intake_name}» into one tab",
            "Объединить «{air_name}» и «{intake_name}» в одну вкладку",
        )
    };
    let air_hay = format!("air seed upload эфир отдача {}", air_name.to_lowercase());
    let intake_hay = format!("download загрузки {}", intake_name.to_lowercase());

    let (fixes_n, _) = super::super::fixes::tally(m);
    let fixes_label = Lf!(
        "What to fix: {problems}",
        "Что починить: {problems}",
        problems = super::super::fixes::count_text(fixes_n),
    );
    let pause_all = match m.scope() {
        None => L("Pause all", "Приостановить все").to_owned(),
        Some(k) => Lf!("Pause all: {network}", "Приостановить все: {network}", network = m.kind_name(k)),
    };
    let resume_all = match m.scope() {
        None => L("Resume all", "Продолжить все").to_owned(),
        Some(k) => Lf!("Resume all: {network}", "Продолжить все: {network}", network = m.kind_name(k)),
    };
    // A tab a network has its key; what the tiles tell of has none.
    let net_key = |t: TabId| if tabs.merged { None } else { key_of(t) };
    let mut items = vec![
        command(
            TabId::All.icon(), go_all,
            "list torrents downloads seeds список торренты загрузки раздачи", key_of(TabId::All), List,
        ),
        command("radio-tower", go_air, air_hay, net_key(TabId::Air), Mode(Kind::Air)),
        command("inbox", go_intake, intake_hay, net_key(TabId::Intake), Mode(Kind::Intake)),
        command(
            "chart-column", go_stats,
            "stats statistics traffic статистика трафик", key_of(TabId::Stats), Stats,
        ),
        command(
            "chart-column", L("Statistics: only what was sent", "Статистика: только отдача"),
            "stats statistics sent upload only статистика отдача отдано раздача только",
            None, StatsFlow(Flow::Up),
        ),
        command(
            "chart-column", L("Statistics: only what was received", "Статистика: только загрузка"),
            "stats statistics received download only статистика загрузка скачано только",
            None, StatsFlow(Flow::Down),
        ),
        command(
            "chart-column", L("Statistics: sent and received", "Статистика: отдача и загрузка вместе"),
            "stats statistics all both everything статистика всё вместе отдача загрузка",
            None, StatsFlow(Flow::All),
        ),
        command(
            "columns-3", merge,
            "merge split tabs together объединить разделить вкладки вместе", None, ToggleMerge,
        ),
        command(
            "trophy", L("Open awards", "Открыть награды"),
            "awards achievements badges trophies награды достижения значки", None, Achievements,
        ),
        command(
            "plus", L("Add torrent or link…", "Добавить торрент или ссылку…"),
            "add torrent magnet open file links several paste скачать файл магнет magnet несколько вставить",
            Some("Ctrl+O"), AddTorrent,
        ),
        command(
            "file-plus", L("Share a folder or file…", "Поделиться папкой или файлом…"),
            "share send friend create make new torrent поделиться отправить другу раздать создать сделать торрент",
            Some("Ctrl+Shift+N"), CreateTorrent,
        ),
        command(
            if quiet_on { "rocket" } else { "feather" }, if quiet_on {
                L("Turn off Quiet mode", "Выключить тихий режим")
            } else {
                L("Turn on Quiet mode", "Включить тихий режим")
            },
            "quiet full speed cap тихий полная скорость",
            Some("Ctrl+Shift+Q"), ToggleQuiet,
        ),
        command(
            "sun-moon", L("Cycle theme (System / Dark / Light)", "Сменить тему (Система / Тёмная / Светлая)"),
            "theme dark light system тема тёмная светлая", Some("Ctrl+Shift+T"), CycleTheme,
        ),
        command(
            "hard-drive", L("Free up space…", "Освободить место…"),
            "disk full space free delete finished диск место свободно удалить скачанное", None, FreeSpace,
        ),
        command(
            "picture-in-picture-2", L("Mini window", "Мини-окно"),
            "mini window мини-окно", Some("Ctrl+Shift+M"), ToggleMini,
        ),
        command(
            "external-link", if super::super::popout::is_open(cx, crate::layout::Panel::Stats) {
                L(
                    "Statistics back into the main window",
                    "Вернуть статистику в главное окно",
                )
            } else {
                L(
                    "Statistics in a separate window",
                    "Статистика в отдельном окне",
                )
            },
            "window detach pop out separate stats окно отдельное открепить статистика",
            None, Detach(crate::layout::Panel::Stats),
        ),
        command(
            "external-link", if super::super::popout::is_open(cx, crate::layout::Panel::Details) {
                L(
                    "Details back into the main window",
                    "Вернуть подробности в главное окно",
                )
            } else {
                L(
                    "Details in a separate window",
                    "Подробности в отдельном окне",
                )
            },
            "window detach pop out separate details окно отдельное открепить подробности",
            None, Detach(crate::layout::Panel::Details),
        ),
        if arrangement.classic.pane == crate::layout::PaneDock::Right {
            command(
                "panel-bottom", L("Classic: details pane under the table", "Классика: подробности под таблицей"),
                "layout pane dock bottom раскладка панель снизу",
                None, Arrange(|l| l.classic.pane = crate::layout::PaneDock::Bottom),
            )
        } else {
            command(
                "panel-right", L("Classic: details pane beside the table", "Классика: подробности справа от таблицы"),
                "layout pane dock right раскладка панель справа",
                None, Arrange(|l| l.classic.pane = crate::layout::PaneDock::Right),
            )
        },
        if arrangement.tablo.inspector == crate::layout::InspectorDock::Left {
            command(
                "panel-right", L("Tablo: inspector on the right", "Табло: инспектор справа"),
                "layout inspector side right раскладка инспектор справа",
                None, Arrange(|l| {
                    l.tablo.inspector = crate::layout::InspectorDock::Right
                }),
            )
        } else {
            command(
                "panel-left", L("Tablo: inspector on the left", "Табло: инспектор слева"),
                "layout inspector side left раскладка инспектор слева",
                None, Arrange(|l| {
                    l.tablo.inspector = crate::layout::InspectorDock::Left
                }),
            )
        },
        command(
            "layout-dashboard", if arrangement.tablo.hero {
                L("Tablo: hide the row of tiles", "Табло: скрыть ряд плиток")
            } else {
                L("Tablo: show the row of tiles", "Табло: показать ряд плиток")
            },
            "layout tiles hero row раскладка плитки ряд",
            None, Arrange(|l| l.tablo.hero = !l.tablo.hero),
        ),
        command(
            "layout-grid", L("Look: Tablo", "Вид: Табло"),
            "look layout tablo dashboard вид раскладка табло", None, SetLook(Look::Tablo),
        ),
        command(
            "table-2", L("Look: Classic", "Вид: Классика"),
            "look layout classic table qbittorrent вид раскладка классика таблица", None, SetLook(Look::Classic),
        ),
        command(
            if compact {
                "chevrons-down"
            } else {
                "chevrons-up"
            }, if compact {
                L("Unfold the tiles", "Развернуть плитки")
            } else {
                L("Fold the tiles into one line", "Свернуть плитки в одну строку")
            },
            "chart hero tiles collapse expand compact график плитки свернуть развернуть компактно",
            Some("Ctrl+H"), ToggleHero,
        ),
        command(
            if table { "rows" } else { "table-2" }, if table {
                L(
                    "Switch list to Card rows view",
                    "Переключить список в карточки",
                )
            } else {
                L("Switch list to Table view", "Переключить список в таблицу")
            },
            "view rows table list вид таблица строки карточки",
            None, ToggleView,
        ),
        command(
            "telescope", L("Find torrents…", "Найти торрент…"),
            "search for torrents tracker indexer plugin поиск торрентов трекер плагин индексатор",
            Some("Ctrl+K"), OpenSearch,
        ),
        command(
            "puzzle", L("Where to search…", "Где искать…"),
            "search plugins python nova engines install update sources jackett prowlarr поиск плагины питон установить обновить источники сайты",
            None, OpenSearchPlugins,
        ),
        command(
            "rss", L("Open RSS feeds & auto-rules", "Открыть RSS-ленты и правила"),
            "rss feed auto rule лента", Some("Ctrl+R"), OpenRss,
        ),
        command(
            "satellite-dish", L("Remote qBittorrent: a server, NAS or seedbox…", "Удалённый qBittorrent: сервер, NAS или сидбокс…"),
            "remote qbittorrent server nas seedbox web ui connect удалённый сервер сидбокс подключиться",
            None, OpenRemote,
        ),
        command(
            "scroll-text", L("Open the technical log", "Открыть технический журнал"),
            "app program log debug errors журнал программы лог", Some("Ctrl+L"), OpenLogs,
        ),
        command(
            "settings", L("Open Settings", "Открыть настройки"),
            "settings preferences options настройки параметры", Some("Ctrl+,"), OpenSettings(None),
        ),
        command(
            "pause", pause_all,
            "pause stop all пауза поставить на паузу всё остановить", Some("Ctrl+Alt+P"), PauseAll(m.scope()),
        ),
        command(
            "play", resume_all,
            "resume start all продолжить возобновить запустить всё", Some("Ctrl+Alt+R"), ResumeAll(m.scope()),
        ),
    ];

    // Only while there is something to mend, and then first.
    if fixes_n > 0 {
        let words = "errors problems fix trouble ошибки проблемы починить неполадки";
        items.insert(0, command("triangle-alert", fixes_label, words, None, Fixes));
    }
    let hidden_n = super::super::fixes::hidden(m).len();
    if hidden_n > 0 {
        let label = super::super::fixes::hidden_text(hidden_n);
        let words = "hidden errors problems show скрытые ошибки проблемы неполадки показать вернуть";
        items.push(command("eye-off", label, words, None, HiddenFixes));
    }
    let classic = m.look() == Look::Classic;
    items.retain(|item| match item.action {
        // The tiles and the rows are Tablo's: in Classic these would do nothing.
        ToggleHero | ToggleView => !classic,
        // One network has nothing to choose, to split or to join; the one list has no tab of each
        // network, and its tiles are Tablo's.
        List => tabs.merged,
        Mode(_) => air_on && !(classic && tabs.merged),
        ToggleMerge => air_on,
        _ => true,
    });
    items
}

/// The language's name is beside the command, not in it: «port» asks for a setting before «Português».
fn other_languages() -> impl Iterator<Item = PaletteItem> {
    Lang::all().into_iter().filter(|l| *l != lang()).map(|l| {
        let words = format!("{} {} translation перевод", l.name(), l.as_str());
        let title = L("Switch language", "Переключить язык");
        command("languages", title, words, None, PaletteAction::Speak(l)).about(l.name())
    })
}

/// The spans of the speed tile's chart, where the tile is drawn; six more lines only for who looks for them.
fn chart_spans(m: &AppModel) -> Vec<PaletteItem> {
    let tablo = &m.prefs.layout.tablo;
    let drawn = m.look() != Look::Classic
        && !m.hero_compact()
        && tablo.hero
        && tablo.tiles_of(m.mode).contains(&Tile::Speed);
    let words = "speed chart graph time range period span history график скорость история \
                 время период отрезок 30 минут 3 часа 12 часов 24 сутки день неделя месяц";
    let line = |span| {
        let item = command("chart-column", AppModel::chart_command(span), words, None, PaletteAction::Chart(span));
        if span == m.chart_span() { item.about(L("shown now", "показан сейчас")) } else { item }
    };
    ChartSpan::ALL.into_iter().filter(|_| drawn).map(line).collect()
}

/// «Вернуть убранную раздачу», while it can come back.
fn bring_back(m: &AppModel, cx: &App) -> Option<PaletteItem> {
    let names: Vec<String> = m.last_gone(cx)?.of.iter().map(|(_, n)| n.clone()).collect();
    let (title, of) = match names.as_slice() {
        [one] => (L("Bring back the removed torrent", "Вернуть убранную раздачу"), one.clone()),
        many => (L("Bring back the removed torrents", "Вернуть убранные раздачи"), torrents(many.len())),
    };
    let words = "undo remove restore bring back removed torrents отменить удаление \
                 вернуть восстановить убранную убранные раздачи";
    Some(command("undo-2", title, words, Some("Ctrl+Z"), PaletteAction::BringBack).about(of))
}

/// Files picked in the Files tab, and a check of them under way.
fn picked_files(m: &AppModel) -> Vec<PaletteItem> {
    use crate::views::check_files::{can_check, label, stop_label};
    let Some(t) = m.selected_torrent() else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let picked = m.files_picked.as_ref().filter(|(h, _)| *h == t.info_hash && !h.is_empty());
    if let Some((_, files)) = picked.filter(|_| can_check(t)) {
        let (title, of) = match files.as_slice() {
            [(_, name)] => (label(1, false), name),
            many => (label(many.len(), false), &t.name),
        };
        let words = "check chosen picked files verify hash проверить выбранные файлы хеш";
        items.push(command("scan-search", title, words, None, PaletteAction::CheckFiles).about(of));
    }
    if t.file_check.is_some() {
        let words = "stop check files остановить проверку файлов";
        let stop = command("scan-search", stop_label(), words, None, PaletteAction::StopCheckFiles);
        items.push(stop.about(&t.name));
    }
    items
}

/// Commands on the selection, named after it.
fn on_the_selection(m: &AppModel) -> Vec<PaletteItem> {
    let targets = row_actions::targets(m, None);
    let Some(first) = targets.first() else {
        return Vec::new();
    };
    let of = if targets.len() == 1 { first.name.clone() } else { torrents(targets.len()) };
    selection_commands(first, targets.len() > 1)
        .into_iter()
        .map(|(svg, title, words, key, act)| {
            command(svg, title, words, key, PaletteAction::Row(act)).about(&of)
        })
        .collect()
}
