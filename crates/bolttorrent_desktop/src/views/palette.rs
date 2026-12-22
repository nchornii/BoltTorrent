//! Command Palette (`Ctrl+P`): instant keyboard-first launcher for actions, torrents, and
//! settings, modeled after Raycast / Linear / Zed. What is typed is looked for at the starts of
//! words, as Settings' own search does; a setting found opens with its row in sight.

use gpui_kit::component::input::{Input, InputEvent, InputState};

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, point, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{AfterDone, ChartSpan, Kind, SpeedMode, StateName, Torrent},
    format::{bytes, speed},
    i18n::{L, Lang, count, lang},
    layout::Tile,
    model::{AppModel, Gate, SettingsSection, ViewMode},
    model_chart::ChartAt,
    prefs::{Flow, Look},
    present::{content_glyph, state_word},
    tabs::TabId,
    theme::{self, Palette, glyph, size as sz},
    views::{
        list::{
            dht_search::can_search_dht,
            actions as row_actions,
            menu::{RowAct, can_force, can_super_seed, force_label, playable, super_seed_label},
        },
        settings::{self, SettingsView, found::Found, ui::word_at},
        smoke,
    },
};

/// The most rows of Settings listed for what was typed.
const ROWS_MAX: usize = 8;

/// Whether each of `words` (lowercase) starts a word in one of `texts`.
fn said(words: &[&str], texts: &[&str]) -> bool {
    words
        .iter()
        .all(|w| texts.iter().any(|t| word_at(t, w).is_some()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Actions,
    Torrents,
    Settings,
}

impl Group {
    fn label(self) -> &'static str {
        match self {
            Group::Actions => L("Actions", "Действия"),
            Group::Torrents => L("Torrents", "Торренты"),
            Group::Settings => L("Settings", "Настройки"),
        }
    }
}

#[derive(Clone)]
enum PaletteAction {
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
    ToggleLang,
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
    /// A torrent command on the picked rows or the selected one.
    Row(RowAct),
    AddLinks,
    Events,
    Health,
    /// Settings → General → «Обновления», looking for a new version.
    Updates,
    AfterDone(AfterDone),
    /// Pauses (true) or resumes the open tab's session (`views::session_ctl`).
    Session(bool),
    Lock,
}

struct PaletteItem {
    group: Group,
    svg: Option<&'static str>,
    glyph: Option<char>,
    accent: Option<Hsla>,
    title: String,
    subtitle: Option<String>,
    shortcut: Option<&'static str>,
    action: PaletteAction,
}

type Command<A> = (&'static str, String, &'static str, Option<&'static str>, A);

/// Commands that are not about one torrent: several links, the journal, after-done. `air`:
/// seeding through a VPN is on, so it has a health to look at.
fn more_actions(after: AfterDone, air: bool) -> Vec<Command<PaletteAction>> {
    let mut out: Vec<Command<PaletteAction>> = vec![
        (
            "list-plus",
            L("Add several links…", "Добавить несколько ссылок…").to_owned(),
            "links magnets many bulk paste ссылки магнеты несколько",
            Some("Ctrl+Shift+O"),
            PaletteAction::AddLinks,
        ),
        (
            "history",
            L("Open the event journal", "Открыть журнал событий").to_owned(),
            "events journal history adapter tracker события журнал история",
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
            "package",
            L("Check for updates", "Проверить обновления").to_owned(),
            "update upgrade new version release обновление обновить новая версия",
            None,
            PaletteAction::Updates,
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

/// The torrent commands the palette offers for the selection; `t` is its first torrent, `many`:
/// there are more.
fn selection_commands(t: &Torrent, many: bool) -> Vec<Command<RowAct>> {
    let intake = t.kind == Kind::Intake;
    let mut out: Vec<Command<RowAct>> = vec![
        (
            "square-pen",
            L("Category, tags, limits…", "Категория, метки, пределы…").to_owned(),
            "category tags limits edit speed options категория метки пределы скорость параметры опции",
            Some("Alt+Enter"),
            RowAct::Edit,
        ),
        (
            "pencil",
            L("Rename the torrent…", "Переименовать раздачу…").to_owned(),
            "rename name title переименовать название имя",
            Some("F2"),
            RowAct::Rename,
        ),
        (
            "file-check",
            L("Check files", "Проверить файлы").to_owned(),
            "check recheck verify hash проверить",
            Some("Ctrl+Shift+R"),
            RowAct::Check,
        ),
        (
            "megaphone",
            L("Announce now", "Обновить трекеры").to_owned(),
            "announce reannounce trackers peers трекеры анонс",
            Some("Ctrl+Shift+U"),
            RowAct::Announce,
        ),
        (
            "folder-open",
            L("Open folder", "Открыть папку").to_owned(),
            "open folder explorer reveal папка",
            Some("Ctrl+E"),
            RowAct::OpenFolder,
        ),
        (
            "copy",
            L("Copy name", "Скопировать название").to_owned(),
            "copy name скопировать название",
            Some("Ctrl+C"),
            RowAct::CopyName,
        ),
        (
            "magnet",
            L("Copy magnet link", "Скопировать magnet-ссылку").to_owned(),
            "copy magnet link скопировать ссылку",
            Some("Ctrl+Shift+C"),
            RowAct::CopyMagnet,
        ),
        (
            "hash",
            L("Copy info hash", "Скопировать хеш").to_owned(),
            "copy info hash скопировать хеш",
            None,
            RowAct::CopyHash,
        ),
        (
            "message-square",
            L("Copy comment", "Скопировать комментарий").to_owned(),
            "copy comment скопировать комментарий",
            None,
            RowAct::CopyComment,
        ),
        (
            "signpost",
            L("Copy content path", "Скопировать путь к содержимому").to_owned(),
            "copy content path folder скопировать путь папка",
            None,
            RowAct::CopyPath,
        ),
        (
            "save",
            L("Save .torrent…", "Сохранить .torrent…").to_owned(),
            "save export torrent file сохранить экспорт",
            Some("Ctrl+S"),
            RowAct::SaveTorrent,
        ),
        (
            "folder-search",
            crate::views::dialogs::use_folder::label().to_owned(),
            "use existing folder files found location relocate point указать папку с файлами место найти",
            None,
            RowAct::UseFolder,
        ),
        (
            "user-plus",
            L("Add peers…", "Добавить пиров…").to_owned(),
            "add peers ip connect пиры добавить",
            None,
            RowAct::AddPeers,
        ),
        (
            "replace",
            crate::views::dialogs::replace_trackers::label().to_owned(),
            "replace tracker address http https passkey announce заменить адрес трекера",
            None,
            RowAct::ReplaceTrackers,
        ),
    ];
    if can_search_dht(t) {
        out.push((
            "atom",
            L("Search DHT now", "Искать в DHT").to_owned(),
            "search dht find peers nodes поиск пиры искать узлы",
            None,
            RowAct::SearchDht,
        ));
    }
    if intake {
        out.push((
            "folder-input",
            L("Move files…", "Перенести файлы…").to_owned(),
            "move location folder relocate перенести место папка",
            // No key of its own (Ctrl+Alt+R resumes every torrent of the tab).
            None,
            RowAct::MoveFiles,
        ));
    }
    if intake && t.found_part.is_some() {
        out.push((
            "download",
            crate::views::dialogs::use_folder::rest_label().to_owned(),
            "download rest missing found part докачать недостающее часть",
            None,
            RowAct::DownloadRest,
        ));
    }
    // As under "More" in the row menu (issue #29).
    if crate::views::list::menu::can_mark_complete(t) {
        out.push((
            "file-check",
            crate::views::mark_complete::label().to_owned(),
            "mark complete skip check hash done finished seed отметить завершённой без проверки готово раздавать",
            None,
            RowAct::MarkComplete,
        ));
    }
    // Only while it waits for its check, as in the row menu (issue #10).
    if t.in_check_line() {
        out.push((
            "scan-search",
            L("Check first", "Проверить первым").to_owned(),
            "check first queue waiting priority проверить первым очередь ждёт",
            None,
            RowAct::CheckFirst,
        ));
    }
    // For one the first command opens them.
    if many {
        out.push((
            "settings-2",
            L("Torrent options", "Параметры раздачи").to_owned(),
            "options settings torrent параметры раздачи",
            None,
            RowAct::Options,
        ));
    }
    if t.info_hash_v2.is_some() {
        out.push((
            "hash",
            L("Copy info hash v2", "Скопировать хеш v2").to_owned(),
            "copy info hash v2 bep52 скопировать хеш",
            None,
            RowAct::CopyHashV2,
        ));
    }
    if can_force(t) {
        out.push((
            "fast-forward",
            force_label(t).to_owned(),
            "force start queue вне очереди принудительно",
            Some("Ctrl+Shift+F"),
            RowAct::Force,
        ));
    }
    if can_super_seed(t) {
        out.push((
            "sprout",
            super_seed_label(t).to_owned(),
            "super seeding superseed суперсид",
            None,
            RowAct::SuperSeed,
        ));
    }
    if playable(t) {
        out.push((
            "clapperboard",
            L("Play in your player", "Смотреть в плеере").to_owned(),
            "play watch player video смотреть плеер",
            // No key of its own (Ctrl+Alt+P pauses every torrent of the tab).
            None,
            RowAct::Play,
        ));
    }
    if intake && t.queue_pos.is_some() && !t.finished {
        out.push((
            "arrow-up-to-line",
            L("Top of the queue", "Первой в очереди").to_owned(),
            "queue top first очередь первой",
            Some("Alt+Home"),
            RowAct::QueueTop,
        ));
        out.push((
            "arrow-down-to-line",
            L("Bottom of the queue", "Последней в очереди").to_owned(),
            "queue bottom last очередь последней",
            Some("Alt+End"),
            RowAct::QueueBottom,
        ));
    }
    out
}

fn section_keywords(s: SettingsSection) -> &'static str {
    match s {
        SettingsSection::General => {
            "update version release обновление версия language folder data eta seconds tray startup launch awake lock password confirm remove exit recheck title session paused mark of the web motw smartscreen default apps magnet associations язык папка секунды трей автозапуск блокировка пароль подтверждение удаление выход заголовок"
        }
        SettingsSection::Appearance => {
            "theme colors accent font size density dark light corners mica motion smooth scroll тема цвет шрифт размер оформление тёмная светлая углы анимация прокрутка"
        }
        SettingsSection::Layout => {
            "tabs panels columns dock tiles move status bar вкладки панели колонки плитки раскладка строка состояния"
        }
        SettingsSection::Notifications => super::settings::ALERTS_KEYWORDS,
        SettingsSection::Downloads => {
            "add dialog paused stopped stop condition queue top duplicate merge trackers content layout subfolder excluded names extension tmm category watch folders move incomplete unfinished .!qb one by one preallocate disk space guard recycle bin delete qbittorrent import migrate импорт переход добавление папки категории автопапки перенос недокачанные по одному место корзина"
        }
        SettingsSection::Speed => {
            "limit upload download quiet bandwidth schedule hours days weekdays weekends utp lan overhead скорость лимит тихо расписание часы дни будни выходные"
        }
        SettingsSection::Connections => {
            "peers slots ratio queue slow inactive idle share action super seeding requests country geoip host dns очередь пиры порты предел слоты страна хост"
        }
        SettingsSection::Network => {
            "vpn adapter kill switch dht utp encryption port upnp nat-pmp lsd tracker announce tier embedded i2p sam b32 mixed tunnels pex адаптер сеть шифрование порт роутер трекер туннели"
        }
        SettingsSection::Privacy => {
            "blocklist proxy socks system http_proxy https_proxy anonymous ban cidr range прокси системный приватность блокировка диапазон анонимный"
        }
        SettingsSection::Search => "torznab jackett prowlarr indexers plugins python tabs индексаторы поиск плагины",
        SettingsSection::Rss => super::settings::RSS_KEYWORDS,
        SettingsSection::Access => {
            "http api localhost loopback port webui web ui qbittorrent vuetorrent sonarr radarr remote https dyndns доступ порт веб-интерфейс"
        }
        SettingsSection::Advanced => {
            "log level file backup rotate diagnostics debug trace timeout connect read write dht bootstrap refresh interval shutdown quit журнал файл копия таймаут узлы обновление выход"
        }
        SettingsSection::Keys => "hotkeys keyboard shortcuts клавиши команды",
    }
}

pub struct PaletteView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    back: Option<FocusHandle>,
    input: Option<Entity<InputState>>,
    query: String,
    _sub: Option<Subscription>,
    was_open: bool,
    selected: usize,
    scroll: ScrollHandle,
    /// The language of the box's placeholder.
    input_lang: Option<Lang>,
    /// Settings, whose pages are searched for rows.
    settings: Option<Entity<SettingsView>>,
    /// The rows found for `found_for` (the query and the language): looked for again when it
    /// changes, and when Settings or the engine's state does.
    found: Vec<Found>,
    found_for: Option<(String, Lang)>,
    _settings_sub: Option<Subscription>,
}

impl PaletteView {
    /// The settings it finds the rows of.
    pub fn with_settings(mut self, of: Entity<SettingsView>, cx: &mut Context<Self>) -> Self {
        self._settings_sub = Some(cx.observe(&of, |this, _, cx| {
            if this.was_open && this.found_for.take().is_some() {
                cx.notify();
            }
        }));
        self.settings = Some(of);
        self
    }

    /// Looks for the rows of Settings that answer the query, while a frame is drawn.
    fn find_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.query.trim().to_lowercase();
        let key = Some((q.clone(), lang()));
        if self.found_for == key {
            return;
        }
        self.found_for = key;
        self.found = match &self.settings {
            Some(s) if !q.is_empty() => s.update(cx, |s, cx| s.find_rows(&q, window, cx)),
            _ => Vec::new(),
        };
    }

    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: cx.focus_handle(),
            back: None,
            input: None,
            query: String::new(),
            _sub: None,
            was_open: false,
            selected: 0,
            scroll: ScrollHandle::new(),
            input_lang: None,
            settings: None,
            found: Vec::new(),
            found_for: None,
            _settings_sub: None,
        }
    }

    fn ensure_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let ph = L(
            "Type a command, setting, or torrent…",
            "Введите команду, настройку или торрент…",
        );
        let relabel = self.input_lang.replace(lang()) != Some(lang());
        if let Some(inp) = &self.input {
            if relabel {
                inp.update(cx, |s, cx| s.set_placeholder(ph, window, cx));
            }
            return inp.clone();
        }
        let inp = cx.new(|cx| InputState::new(window, cx).placeholder(ph));
        let sub = cx.subscribe_in(&inp, window, |this, state, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                let was = std::mem::replace(&mut this.query, state.read(cx).value().to_string());
                if was.is_empty()
                    && !this.query.is_empty()
                    && let Some(s) = &this.settings
                {
                    s.update(cx, |s, cx| s.ready_for_palette(cx));
                }
                this.selected = 0;
                this.scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            }
        });
        self._sub = Some(sub);
        self.input = Some(inp.clone());
        inp
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_palette(false, cx));
        if let Some(back) = self.back.take() {
            window.focus(&back, cx);
        }
    }

    fn execute(&mut self, action: PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        match action {
            PaletteAction::Row(act) => return row_actions::run(&self.model, act, None, cx),
            PaletteAction::AfterDone(v) => return row_actions::set_after_done(&self.model, v, cx),
            _ => {}
        }
        self.model.update(cx, |m, cx| match action {
            PaletteAction::Row(_) | PaletteAction::AfterDone(_) => {}
            PaletteAction::AddLinks => m.open_links(Some(String::new()), cx),
            PaletteAction::Events => m.open_events(cx),
            PaletteAction::Health => m.open_health(true, cx),
            PaletteAction::Updates => m.look_for_updates(cx),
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
            PaletteAction::ToggleLang => {
                let next = match lang() {
                    Lang::En => Lang::Ru,
                    Lang::Ru => Lang::En,
                };
                m.set_lang(next, cx);
            }
            PaletteAction::ToggleHero => m.toggle_hero_compact(cx),
            PaletteAction::Chart(s) => m.set_chart(ChartAt::Tile, Some(s), cx),
            PaletteAction::ToggleMini => cx.defer(super::mini::toggle),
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
            PaletteAction::Session(paused) => super::session_ctl::pause_in(m, paused, cx),
            PaletteAction::Lock => super::session_ctl::lock_in(m, cx),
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
            PaletteAction::Detach(p) => cx.defer(move |cx| super::popout::toggle(cx, p)),
            PaletteAction::Arrange(edit) => m.edit_layout(edit, cx),
        });
    }

    #[cfg(test)]
    pub fn look_for(&mut self, q: &str) {
        self.query = q.to_owned();
    }

    /// Every command and torrent as it reads, for the tests of what the window says.
    #[cfg(test)]
    pub fn words(&self, cx: &App) -> Vec<String> {
        self.build_items(&crate::theme::colors(cx), cx)
            .into_iter()
            .map(|i| format!("{} · {}", i.title, i.subtitle.unwrap_or_default()))
            .collect()
    }

    fn build_items(&self, p: &Palette, cx: &App) -> Vec<PaletteItem> {
        let m = self.model.read(cx);
        let q = self.query.trim().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        let quiet_on = m
            .snap
            .as_deref()
            .is_some_and(|s| s.settings.speed_mode == SpeedMode::Quiet);
        let compact = m.hero_compact();
        let table = m.view == ViewMode::Table;
        let mode = m.mode;
        let arrangement = &m.prefs.layout;

        let mut items = Vec::new();

        // The tabs by the names the user gave them, with the key of their place in the bar.
        let tabs = m.tabs();
        let key_of = |t: TabId| -> Option<&'static str> {
            let shown = tabs.shown_as(t)?;
            ["Ctrl+1", "Ctrl+2", "Ctrl+3"]
                .get(tabs.index(shown)?)
                .copied()
        };
        let air_on = m.air_on();
        let go = |t: TabId| match lang() {
            Lang::En => format!("Switch to {}", tabs.name(t)),
            Lang::Ru => format!("Перейти: {}", tabs.name(t)),
        };
        let vpn = L("VPN seeding", "раздача через VPN");
        let go_all = go(TabId::All);
        // In the one list the two networks have no tab: the choice is what the tiles tell of.
        let (go_air, go_intake) = if tabs.merged {
            let tiles = L("Tiles", "Плитки");
            (
                format!("{tiles}: {} ({vpn})", tabs.name(TabId::Air)),
                format!("{tiles}: {}", tabs.name(TabId::Intake)),
            )
        } else {
            (format!("{} ({vpn})", go(TabId::Air)), go(TabId::Intake))
        };
        let go_stats = match lang() {
            Lang::En => format!("Open {}", tabs.name(TabId::Stats)),
            Lang::Ru => format!("Открыть: {}", tabs.name(TabId::Stats)),
        };
        let (air_name, intake_name) = (tabs.name(TabId::Air), tabs.name(TabId::Intake));
        let merge = if tabs.merged {
            match lang() {
                Lang::En => format!("Split into «{air_name}» and «{intake_name}»"),
                Lang::Ru => format!("Разделить на «{air_name}» и «{intake_name}»"),
            }
        } else {
            match lang() {
                Lang::En => format!("Merge «{air_name}» and «{intake_name}» into one tab"),
                Lang::Ru => format!("Объединить «{air_name}» и «{intake_name}» в одну вкладку"),
            }
        };
        let air_hay = format!("air seed upload эфир отдача {}", air_name.to_lowercase());
        let intake_hay = format!("download загрузки {}", intake_name.to_lowercase());

        // 1. Actions
        let (fixes_n, _) = super::fixes::tally(m);
        let fixes_label = match lang() {
            Lang::En => format!("What to fix: {}", super::fixes::count_text(fixes_n)),
            Lang::Ru => format!("Что починить: {}", super::fixes::count_text(fixes_n)),
        };
        let pause_all = match m.scope() {
            None => L("Pause all", "Поставить всё на паузу").to_owned(),
            Some(k) => format!(
                "{}: {}",
                L("Pause all", "Поставить всё на паузу"),
                m.kind_name(k)
            ),
        };
        let resume_all = match m.scope() {
            None => L("Resume all", "Возобновить всё").to_owned(),
            Some(k) => format!("{}: {}", L("Resume all", "Возобновить всё"), m.kind_name(k)),
        };
        // A tab a network has its key; what the tiles tell of has none.
        let net_key = |t: TabId| if tabs.merged { None } else { key_of(t) };
        let mut action_defs: Vec<(&str, &str, &str, Option<&'static str>, PaletteAction)> = vec![
            (
                TabId::All.icon(),
                &go_all,
                "list torrents downloads seeds список торренты загрузки раздачи",
                key_of(TabId::All),
                PaletteAction::List,
            ),
            (
                "radio-tower",
                &go_air,
                &air_hay,
                net_key(TabId::Air),
                PaletteAction::Mode(Kind::Air),
            ),
            (
                "inbox",
                &go_intake,
                &intake_hay,
                net_key(TabId::Intake),
                PaletteAction::Mode(Kind::Intake),
            ),
            (
                "chart-column",
                &go_stats,
                "stats statistics traffic статистика трафик",
                key_of(TabId::Stats),
                PaletteAction::Stats,
            ),
            (
                "chart-column",
                L(
                    "Statistics: only what was sent",
                    "Статистика: только отдача",
                ),
                "stats statistics sent upload only статистика отдача отдано раздача только",
                None,
                PaletteAction::StatsFlow(Flow::Up),
            ),
            (
                "chart-column",
                L(
                    "Statistics: only what was received",
                    "Статистика: только загрузка",
                ),
                "stats statistics received download only статистика загрузка скачано только",
                None,
                PaletteAction::StatsFlow(Flow::Down),
            ),
            (
                "chart-column",
                L(
                    "Statistics: sent and received",
                    "Статистика: отдача и загрузка вместе",
                ),
                "stats statistics all both everything статистика всё вместе отдача загрузка",
                None,
                PaletteAction::StatsFlow(Flow::All),
            ),
            (
                "columns-3",
                &merge,
                "merge split tabs together объединить разделить вкладки вместе",
                None,
                PaletteAction::ToggleMerge,
            ),
            (
                "trophy",
                L("Open awards", "Открыть награды"),
                "awards achievements badges trophies награды достижения значки",
                None,
                PaletteAction::Achievements,
            ),
            (
                "plus",
                L(
                    "Add torrent or magnet link…",
                    "Добавить торрент или magnet-ссылку…",
                ),
                "add torrent magnet open файл ссылка",
                Some("Ctrl+O"),
                PaletteAction::AddTorrent,
            ),
            (
                "file-plus",
                L("Create .torrent from folder…", "Создать .torrent из папки…"),
                "create make torrent создать торрент",
                Some("Ctrl+Shift+N"),
                PaletteAction::CreateTorrent,
            ),
            (
                if quiet_on { "rocket" } else { "feather" },
                if quiet_on {
                    L(
                        "Disable Quiet speed mode (Full speed)",
                        "Выключить тихий режим (полная скорость)",
                    )
                } else {
                    L("Enable Quiet speed mode", "Включить тихий режим скорости")
                },
                "quiet full speed cap тихий полная скорость",
                Some("Ctrl+Shift+Q"),
                PaletteAction::ToggleQuiet,
            ),
            (
                "sun-moon",
                L(
                    "Cycle theme (System / Dark / Light)",
                    "Сменить тему (Система / Тёмная / Светлая)",
                ),
                "theme dark light system тема тёмная светлая",
                Some("Ctrl+Shift+T"),
                PaletteAction::CycleTheme,
            ),
            (
                "picture-in-picture-2",
                L("Mini window", "Мини-окно"),
                "mini window мини-окно",
                Some("Ctrl+Shift+M"),
                PaletteAction::ToggleMini,
            ),
            (
                "external-link",
                if super::popout::is_open(cx, crate::layout::Panel::Stats) {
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
                None,
                PaletteAction::Detach(crate::layout::Panel::Stats),
            ),
            (
                "external-link",
                if super::popout::is_open(cx, crate::layout::Panel::Details) {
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
                None,
                PaletteAction::Detach(crate::layout::Panel::Details),
            ),
            if arrangement.classic.pane == crate::layout::PaneDock::Right {
                (
                    "panel-bottom",
                    L(
                        "Classic: details pane under the table",
                        "Классика: подробности под таблицей",
                    ),
                    "layout pane dock bottom раскладка панель снизу",
                    None,
                    PaletteAction::Arrange(|l| l.classic.pane = crate::layout::PaneDock::Bottom),
                )
            } else {
                (
                    "panel-right",
                    L(
                        "Classic: details pane beside the table",
                        "Классика: подробности справа от таблицы",
                    ),
                    "layout pane dock right раскладка панель справа",
                    None,
                    PaletteAction::Arrange(|l| l.classic.pane = crate::layout::PaneDock::Right),
                )
            },
            if arrangement.tablo.inspector == crate::layout::InspectorDock::Left {
                (
                    "panel-right",
                    L("Tablo: inspector on the right", "Табло: инспектор справа"),
                    "layout inspector side right раскладка инспектор справа",
                    None,
                    PaletteAction::Arrange(|l| {
                        l.tablo.inspector = crate::layout::InspectorDock::Right
                    }),
                )
            } else {
                (
                    "panel-left",
                    L("Tablo: inspector on the left", "Табло: инспектор слева"),
                    "layout inspector side left раскладка инспектор слева",
                    None,
                    PaletteAction::Arrange(|l| {
                        l.tablo.inspector = crate::layout::InspectorDock::Left
                    }),
                )
            },
            (
                "layout-dashboard",
                if arrangement.tablo.hero {
                    L("Tablo: hide the row of tiles", "Табло: скрыть ряд плиток")
                } else {
                    L("Tablo: show the row of tiles", "Табло: показать ряд плиток")
                },
                "layout tiles hero row раскладка плитки ряд",
                None,
                PaletteAction::Arrange(|l| l.tablo.hero = !l.tablo.hero),
            ),
            (
                "layout-grid",
                L("Look: Tablo", "Вид: Табло"),
                "look layout tablo dashboard вид раскладка табло",
                None,
                PaletteAction::SetLook(Look::Tablo),
            ),
            (
                "table-2",
                L("Look: Classic", "Вид: Классика"),
                "look layout classic table qbittorrent вид раскладка классика таблица",
                None,
                PaletteAction::SetLook(Look::Classic),
            ),
            (
                "languages",
                match lang() {
                    Lang::En => "Switch language to Русский",
                    Lang::Ru => "Переключить язык на English",
                },
                "language english russian язык русский английский",
                None,
                PaletteAction::ToggleLang,
            ),
            (
                if compact {
                    "chevrons-down"
                } else {
                    "chevrons-up"
                },
                if compact {
                    L("Expand speed chart", "Развернуть график скорости")
                } else {
                    L(
                        "Collapse speed chart (Compact mode)",
                        "Свернуть график скорости (компактно)",
                    )
                },
                "chart hero collapse expand compact график свернуть развернуть",
                Some("Ctrl+H"),
                PaletteAction::ToggleHero,
            ),
            (
                if table { "rows" } else { "table-2" },
                if table {
                    L(
                        "Switch list to Card rows view",
                        "Переключить список в карточки",
                    )
                } else {
                    L("Switch list to Table view", "Переключить список в таблицу")
                },
                "view rows table list вид таблица строки карточки",
                None,
                PaletteAction::ToggleView,
            ),
            (
                "telescope",
                L("Search for torrents…", "Найти торрент…"),
                "search tracker indexer plugin поиск трекер плагин",
                Some("Ctrl+K"),
                PaletteAction::OpenSearch,
            ),
            (
                "puzzle",
                L("Search plugins…", "Поисковые плагины…"),
                "search plugins python nova engines install update поиск плагины питон установить обновить",
                None,
                PaletteAction::OpenSearchPlugins,
            ),
            (
                "rss",
                L("Open RSS feeds & auto-rules", "Открыть RSS-ленты и правила"),
                "rss feed auto rule лента",
                Some("Ctrl+R"),
                PaletteAction::OpenRss,
            ),
            (
                "satellite-dish",
                L(
                    "Remote qBittorrent: a server, NAS or seedbox…",
                    "Удалённый qBittorrent: сервер, NAS или сидбокс…",
                ),
                "remote qbittorrent server nas seedbox web ui connect удалённый сервер сидбокс подключиться",
                None,
                PaletteAction::OpenRemote,
            ),
            (
                "scroll-text",
                L("Open App Log", "Открыть журнал программы"),
                "log debug errors журнал лог",
                Some("Ctrl+L"),
                PaletteAction::OpenLogs,
            ),
            (
                "settings",
                L("Open Settings", "Открыть настройки"),
                "settings preferences options настройки параметры",
                Some("Ctrl+,"),
                PaletteAction::OpenSettings(None),
            ),
            (
                "pause",
                &pause_all,
                "pause stop all пауза все",
                Some("Ctrl+Alt+P"),
                PaletteAction::PauseAll(m.scope()),
            ),
            (
                "play",
                &resume_all,
                "resume start all продолжить возобновить",
                Some("Ctrl+Alt+R"),
                PaletteAction::ResumeAll(m.scope()),
            ),
        ];
        // A page has one window.
        if cfg!(target_family = "wasm") {
            action_defs.retain(|a| !matches!(a.4, PaletteAction::ToggleMini | PaletteAction::Detach(_) | PaletteAction::OpenRemote));
        }

        // Only while there is something to mend, and then first.
        if fixes_n > 0 {
            action_defs.insert(
                0,
                (
                    "triangle-alert",
                    &fixes_label,
                    "errors problems fix trouble ошибки проблемы починить неполадки",
                    None,
                    PaletteAction::Fixes,
                ),
            );
        }
        let hidden_n = super::fixes::hidden(m).len();
        let hidden_label = super::fixes::hidden_text(hidden_n);
        if hidden_n > 0 {
            action_defs.push((
                "eye-off",
                &hidden_label,
                "hidden errors problems show скрытые ошибки проблемы неполадки показать вернуть",
                None,
                PaletteAction::HiddenFixes,
            ));
        }
        // The tiles and the rows are Tablo's: in Classic these would do nothing.
        let classic = m.look() == Look::Classic;
        for (svg, title, kw, sc, action) in action_defs {
            let tablo_only =
                matches!(action, PaletteAction::ToggleHero | PaletteAction::ToggleView);
            if classic && tablo_only {
                continue;
            }
            // One network has nothing to choose, to split or to join; the one list has no tab
            // of each network, and its tiles are Tablo's.
            let there = match action {
                PaletteAction::List => tabs.merged,
                PaletteAction::Mode(_) => air_on && !(classic && tabs.merged),
                PaletteAction::ToggleMerge => air_on,
                _ => true,
            };
            if !there {
                continue;
            }
            if said(&words, &[title, kw]) {
                items.push(PaletteItem {
                    group: Group::Actions,
                    svg: Some(svg),
                    glyph: None,
                    accent: None,
                    title: title.to_owned(),
                    subtitle: None,
                    shortcut: sc,
                    action,
                });
            }
        }
        // The spans of the speed tile's chart, where the tile is drawn; six more lines only for
        // who looks for them.
        let chart = !classic
            && !compact
            && arrangement.tablo.hero
            && arrangement.tablo.tiles_of(mode).contains(&Tile::Speed);
        for span in ChartSpan::ALL.into_iter().filter(|_| chart && !q.is_empty()) {
            let title = AppModel::chart_command(span);
            let kw = "speed chart graph time range period span history график скорость история \
                      время период отрезок 30 минут 3 часа 12 часов 24 сутки день неделя месяц";
            if said(&words, &[&title, kw]) {
                items.push(PaletteItem {
                    group: Group::Actions,
                    svg: Some("chart-column"),
                    glyph: None,
                    accent: None,
                    title,
                    subtitle: (span == m.chart_span())
                        .then(|| L("shown now", "показан сейчас").to_owned()),
                    shortcut: None,
                    action: PaletteAction::Chart(span),
                });
            }
        }
        let after = m.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done);
        for (svg, title, kw, sc, action) in more_actions(after, air_on) {
            if said(&words, &[&title, kw]) {
                items.push(PaletteItem {
                    group: Group::Actions,
                    svg: Some(svg),
                    glyph: None,
                    accent: None,
                    title,
                    subtitle: None,
                    shortcut: sc,
                    action,
                });
            }
        }

        // Commands on the selection, named after it. Without a query only the first few show,
        // so the list stays short; a word finds the rest.
        let targets = row_actions::targets(m, None);
        if let Some(first) = targets.first() {
            let subtitle = if targets.len() == 1 {
                first.name.clone()
            } else {
                count(
                    targets.len() as u64,
                    ["torrent", "torrents"],
                    ["раздача", "раздачи", "раздач"],
                )
            };
            let cap = if q.is_empty() { 3 } else { usize::MAX };
            for (svg, title, _, sc, act) in selection_commands(first, targets.len() > 1)
                .into_iter()
                .filter(|c| said(&words, &[&c.1, c.2]))
                .take(cap)
            {
                items.push(PaletteItem {
                    group: Group::Actions,
                    svg: Some(svg),
                    glyph: None,
                    accent: None,
                    title,
                    subtitle: Some(subtitle.clone()),
                    shortcut: sc,
                    action: PaletteAction::Row(act),
                });
            }
        }
        // What is called so comes before what is only about it.
        if !q.is_empty() {
            items.sort_by_key(|i| !said(&words, &[&i.title]));
        }

        // 2. Torrents
        if let Some(snap) = m.snap.as_deref() {
            let mut torrents: Vec<&Torrent> = snap.torrents.iter().collect();
            torrents.sort_by_key(|t| {
                let active = (t.up_bps + t.down_bps) > 0 || t.state == StateName::Downloading;
                (!active, t.kind != mode, t.name.to_lowercase())
            });
            let cap = if q.is_empty() { 4 } else { 8 };
            let by_word = |t: &&&Torrent| {
                said(&words, &[&t.name]) || t.tags.iter().any(|tag| said(&words, &[tag]))
            };
            // Names are often glued of words ("BigBuckBunny"): with none that starts so, a part
            // of one will do.
            let any = torrents.iter().any(|t| by_word(&t));
            for t in torrents
                .iter()
                .filter(|t| if any { by_word(t) } else { t.name.to_lowercase().contains(&q) })
                .take(cap)
            {
                let (k_color, _) = p.accent(t.kind);
                let through = match t.kind {
                    Kind::Air => format!("{vpn} · "),
                    Kind::Intake => String::new(),
                };
                let sp = if t.down_bps > 0 {
                    format!("↓ {}", speed(t.down_bps))
                } else if t.up_bps > 0 {
                    format!("↑ {}", speed(t.up_bps))
                } else {
                    state_word(t).to_owned()
                };
                items.push(PaletteItem {
                    group: Group::Torrents,
                    svg: None,
                    glyph: Some(content_glyph(t.content)),
                    accent: Some(k_color),
                    title: t.name.clone(),
                    subtitle: Some(format!("{through}{} · {sp}", bytes(t.total_bytes))),
                    shortcut: None,
                    action: PaletteAction::OpenTorrent(t.kind, t.info_hash.clone()),
                });
            }
        }

        // 3. Settings: the sections called so, the rows, then the sections about it without a
        // row of theirs.
        let place = |s: SettingsSection| format!("{} → {}", L("Settings", "Настройки"), s.label());
        let page = |s: SettingsSection| PaletteItem {
            group: Group::Settings,
            svg: Some(settings::section_svg(s)),
            glyph: None,
            accent: None,
            title: place(s),
            subtitle: None,
            shortcut: None,
            action: PaletteAction::OpenSettings(Some(s)),
        };
        let (called, others): (Vec<_>, Vec<_>) = SettingsSection::ALL
            .into_iter()
            .partition(|s| said(&words, &[s.label()]));
        let called = called.into_iter().map(page);
        items.extend(called.take(if q.is_empty() { 4 } else { usize::MAX }));
        for f in self.found.iter().take(ROWS_MAX) {
            items.push(PaletteItem {
                group: Group::Settings,
                svg: Some(settings::section_svg(f.section)),
                glyph: None,
                accent: None,
                title: f.title.to_string(),
                subtitle: Some(place(f.section)),
                shortcut: None,
                action: PaletteAction::OpenSetting(f.section, f.id.clone()),
            });
        }
        let rows_of = |s: SettingsSection| self.found.iter().any(|f| f.section == s);
        let about = others
            .into_iter()
            .filter(|s| !rows_of(*s) && said(&words, &[s.label(), section_keywords(*s)]));
        items.extend(about.map(page));

        // A group with something called so goes before one that is only about it: «порт» is
        // first of all the setting, not what the health of Air looks at.
        if !q.is_empty() {
            let named = |g: Group| {
                items
                    .iter()
                    .any(|i| i.group == g && said(&words, &[&i.title]))
            };
            let groups = [Group::Actions, Group::Torrents, Group::Settings];
            let after: Vec<Group> = groups.into_iter().filter(|g| !named(*g)).collect();
            items.sort_by_key(|i| after.contains(&i.group));
        }

        items
    }
}

impl gpui_kit::Render for PaletteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.read(cx).palette_open;
        let inp = self.ensure_input(window, cx);
        if open && !self.was_open {
            self.back = window.focused(cx);
            self.query.clear();
            self.selected = 0;
            self.scroll.set_offset(point(px(0.), px(0.)));
            inp.update(cx, |s, cx| s.set_value("", window, cx));
            let fh = inp.focus_handle(cx);
            window.focus(&fh, cx);
        } else if !open
            && self.was_open
            && let Some(back) = self.back.take()
        {
            window.focus(&back, cx);
        }
        self.was_open = open;

        if !open {
            return div().into_any_element();
        }

        let p = theme::colors(cx);
        self.find_rows(window, cx);
        let items = self.build_items(&p, cx);
        let found = items.len();
        if found > 0 && self.selected >= found {
            self.selected = found - 1;
        }
        let actions_for_keys: Vec<PaletteAction> = items.iter().map(|i| i.action.clone()).collect();
        let selected_idx = self.selected;

        let search_row = div()
            .px(px(16.))
            .py(px(12.))
            .border_b_1()
            .border_color(p.line)
            .flex()
            .items_center()
            .gap(px(10.))
            .child(theme::svg_icon("search", 16., p.k))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&inp)
                        .appearance(false)
                        .bordered(false)
                        .h(px(28.))
                        .px_0()
                        .text_size(theme::fs(15.)),
                ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(theme::r(5.))
                    .bg(p.raise_2)
                    .border_1()
                    .border_color(p.line)
                    .font_family(theme::font_mono())
                    .text_size(theme::fs(10.))
                    .text_color(p.text_3)
                    .child("Esc"),
            );

        let mut list = div()
            .id("palette-list")
            .track_scroll(&self.scroll)
            // The box stands 80 px from the top; its head and foot take some 100 more.
            .max_h((window.viewport_size().height - px(80. + 100. + 16.)).min(px(390.)))
            .overflow_y_scroll()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(2.));

        // Where each item sits among the list's children (group titles come between them), for
        // the arrow keys to scroll the right row into view.
        let mut child_ix: Vec<usize> = Vec::with_capacity(found);
        if items.is_empty() {
            list = list.child(
                div()
                    .py(px(36.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .text_color(p.text_3)
                    .child(theme::svg_icon("search", 20., p.text_3))
                    .child(
                        div()
                            .text_size(theme::fs(13.))
                            .text_color(p.text_2)
                            .child(L("Nothing matches that search", "Ничего не найдено")),
                    )
                    .child(div().text_size(theme::fs(12.)).child(L(
                        "Commands, settings and torrents are found by their names.",
                        "Ищутся команды, настройки и раздачи по названию.",
                    ))),
            );
        } else {
            let mut last_group: Option<Group> = None;
            let hover_bg = p.raise_2;
            let press_bg = p.raise_3;
            let mut children = 0;
            for (idx, item) in items.into_iter().enumerate() {
                if last_group != Some(item.group) {
                    last_group = Some(item.group);
                    children += 1;
                    list = list.child(
                        div()
                            .mt(px(if idx == 0 { 2. } else { 8. }))
                            .mb(px(3.))
                            .px(px(10.))
                            .font_family(theme::font_mono())
                            .text_size(theme::fs(10.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_3)
                            .child(item.group.label().to_uppercase()),
                    );
                }
                child_ix.push(children);
                children += 1;
                let active = idx == selected_idx;
                let action = item.action;
                let icon_el = if let Some(svg) = item.svg {
                    // The chosen line's icon is solid.
                    theme::svg_icon_as(
                        svg,
                        16.,
                        if active {
                            item.accent.unwrap_or(p.k)
                        } else {
                            p.text_2
                        },
                        active,
                    )
                } else {
                    theme::icon_as(
                        item.glyph.unwrap_or(glyph::DOCUMENT),
                        16.,
                        item.accent.unwrap_or(p.text_2),
                        active,
                    )
                };

                list = list.child(
                    div()
                        .id(SharedString::from(format!("pal-item-{idx}")))
                        .relative()
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(theme::r(8.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .cursor_pointer()
                        .border_1()
                        .map(|this| {
                            if active {
                                this.bg(if p.dark { p.raise_2 } else { p.menu })
                                    .border_color(p.line_2)
                            } else {
                                this.border_color(gpui_kit::transparent_black())
                                    .hover(move |s| s.bg(hover_bg))
                                    .active(move |s| s.bg(press_bg))
                            }
                        })
                        .when(active, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .left(px(3.))
                                    .top(px(8.))
                                    .bottom(px(8.))
                                    .w(px(2.5))
                                    .rounded_full()
                                    .bg(p.k),
                            )
                        })
                        .child(
                            div()
                                .flex_shrink_0()
                                .size(px(28.))
                                .rounded(theme::r(7.))
                                .bg(if active { p.k.opacity(0.16) } else { p.raise_2 })
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon_el),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                // One weight for every row: the highlight is the row's colour,
                                // so the title never reflows as it moves.
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(theme::fs(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text)
                                        .child(item.title),
                                )
                                .when_some(item.subtitle, |this, sub| {
                                    this.child(
                                        div()
                                            .truncate()
                                            .text_size(theme::fs(11.5))
                                            .text_color(p.text_3)
                                            .child(sub),
                                    )
                                }),
                        )
                        .when_some(item.shortcut, |this, sc| {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(theme::r(5.))
                                    .bg(p.raise_2)
                                    .border_1()
                                    .border_color(p.line)
                                    .font_family(theme::font_mono())
                                    .text_size(theme::fs(10.5))
                                    .text_color(p.text_2)
                                    .child(crate::keys::shown(sc)),
                            )
                        })
                        .when(active && item.shortcut.is_none(), |this| {
                            this.child(theme::svg_icon("arrow-right", 16., p.k))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.execute(action.clone(), window, cx);
                        })),
                );
            }
        }

        if self.scroll.bounds().size.height <= px(0.) {
            window.request_animation_frame();
        }
        let list = div()
            .relative()
            .flex()
            .flex_col()
            .child(list)
            .children(crate::views::dialogs::scroll_thumb(&self.scroll, p.line_2));

        let footer = div()
            .px(px(14.))
            .py(px(8.))
            .bg(p.bg_2)
            .rounded_b(theme::r_in(14., 1.))
            .border_t_1()
            .border_color(p.line)
            .flex()
            .items_center()
            .justify_between()
            .text_size(theme::fs(11.5))
            .text_color(p.text_3)
            .child(L(
                "↑↓ Navigate · ↵ Run · Esc Close",
                "↑↓ Выбор · ↵ Выполнить · Esc Закрыть",
            ))
            .child(div().child(count(
                found as u64,
                ["result", "results"],
                ["результат", "результата", "результатов"],
            )));

        let card = div()
            .id("palette-dlg")
            .track_focus(&self.focus)
            .occlude()
            .w(px(580.))
            .max_w(window.viewport_size().width - px(48.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(14.))
            .shadow(p.shadow())
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_action(
                cx.listener(|this, _: &crate::app::CloseTop, window, cx| this.close(window, cx)),
            )
            // The highlight moves at once: keyboard moves never animate.
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, window, cx| {
                let k = e.keystroke.key.as_str();
                let row = |i: usize| child_ix.get(i).copied().unwrap_or(i);
                match k {
                    "down" if !actions_for_keys.is_empty() => {
                        this.selected = (this.selected + 1) % actions_for_keys.len();
                        this.scroll.scroll_to_item(row(this.selected));
                        cx.notify();
                        cx.stop_propagation();
                    }
                    "up" if !actions_for_keys.is_empty() => {
                        this.selected = if this.selected == 0 {
                            actions_for_keys.len() - 1
                        } else {
                            this.selected - 1
                        };
                        this.scroll.scroll_to_item(row(this.selected));
                        cx.notify();
                        cx.stop_propagation();
                    }
                    "enter" => {
                        if let Some(act) = actions_for_keys.get(this.selected).cloned() {
                            this.execute(act, window, cx);
                            cx.stop_propagation();
                        }
                    }
                    _ => {}
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(search_row)
            .child(list)
            .child(footer);

        let caps = crate::chrome::captions();
        // A command menu is opened many times a day: it opens and closes at once, with no
        // motion to wait for (the `emil-animations` rule for things used a hundred times a day).
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                smoke("palette", &p)
                    .child(
                        div()
                            .id("palette-out-bar")
                            .absolute()
                            .top_0()
                            .left_0()
                            .right(px(caps))
                            .h(px(sz::title_bar()))
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    )
                    .child(
                        div()
                            .id("palette-out")
                            .absolute()
                            .top(px(sz::title_bar()))
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_start()
                    .justify_center()
                    .pt(px(80.))
                    .px(px(24.))
                    // Tab stays in the box: nothing of the window under the palette takes it.
                    .child(gpui_kit::base::FocusTrapElement::focus_trap(
                        card,
                        "palette-dlg",
                        &self.focus,
                    )),
            )
            .into_any_element()
    }
}
