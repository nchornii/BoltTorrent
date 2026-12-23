//! The text boxes of the pages: made once, given the saved value, checked and saved when they are left.

use super::*;

/// The text boxes of the sections, each with its own way of saving.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::views) enum Key {
    Up,
    Down,
    SchFrom,
    SchTo,
    SchUp,
    SchDown,
    PeersGlobal,
    PeersDefault,
    Seeds,
    SeedTime,
    /// Downloads at once (1–10).
    Downloads,
    AirPort,
    /// The regular network's port (Intake's), set with its «Задать» like Air's.
    IntakePort,
    Blocklist,
    Proxy,
    RunOnDone,
    ApiPort,
    DiskGuardMinGb,
    CatName,
    /// The new name of the category whose pencil was pressed.
    CatRename,
    /// The name the user gives a tab of the title bar (Layout).
    TabName(TabId),
    // qBittorrent parity (limits.rs): Quiet mode limits, share limits, queue, slots.
    AltUp,
    AltDown,
    Inactive,
    MaxActive,
    SlowDown,
    SlowUp,
    SlowSecs,
    Slots,
    SlotsTorrent,
    PeerRequests,
    /// Issue #51: how many useful peers a torrent remembers.
    Remembered,
    /// Issue #37: minutes between two looks at which seeds are needed most, and the least one
    /// seeds for.
    RotationInterval,
    RotationMinActive,
    // Behaviour and Advanced (behaviour.rs): timeouts, refresh, quitting, the log file.
    ConnTimeout,
    RwTimeout,
    RefreshMs,
    ShutdownSecs,
    LogBackupKib,
    LogKeep,
    /// Downloads whose files are checked at once.
    MaxChecking,
    /// The read cache for uploading (issue #37): its RAM in MiB, and the longest read.
    ReadCacheMib,
    LongestReadKib,
    /// The first DHT nodes (text).
    DhtNodes,
    /// The lock's new password (Enter saves its hash).
    LockPw,
    /// A box of the category whose options are open (`category_rules`).
    Cat(category_rules::CatBox),
    /// The ending of unfinished files (disk.rs).
    IncompleteSuffix,
}

/// A text box and what it last showed of the saved value (React's `useEffect(…, [value])`: a
/// new saved value replaces the text and clears the error).
pub(super) struct Field {
    pub(super) state: Entity<InputState>,
    pub(super) error: Option<String>,
    pub(super) synced: Option<String>,
    pub(super) placeholder: Option<(Lang, String)>,
}

/// A number setting, for `SettingsView::num_row`: its box (`Key`, saved by `save_number`), title
/// and saved value; then `.hint(..)`, `.unit(..)` (inside the box), `.empty(..)` (what an empty
/// box means, shown in it: «без предела» unless said otherwise), `.sub(parent_on)` (a dependent
/// row) and `.default(d)` (its REAL default: the changed mark and «Вернуть как было»).
pub(in crate::views) struct Num {
    pub(super) key: Key,
    pub(super) title: SharedString,
    pub(super) value: Option<u32>,
    pub(super) hint: Option<SharedString>,
    pub(super) unit: SharedString,
    pub(super) empty: SharedString,
    pub(super) parent: Option<bool>,
    pub(super) default: Option<Option<u32>>,
}

impl Num {
    pub(in crate::views) fn new(key: Key, title: impl Into<SharedString>, value: Option<u32>) -> Self {
        Num {
            key,
            title: title.into(),
            value,
            hint: None,
            unit: SharedString::default(),
            empty: L("no limit", "без предела").into(),
            parent: None,
            default: None,
        }
    }

    pub(in crate::views) fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub(in crate::views) fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = unit.into();
        self
    }

    pub(in crate::views) fn empty(mut self, empty: impl Into<SharedString>) -> Self {
        self.empty = empty.into();
        self
    }

    pub(in crate::views) fn sub(mut self, parent_on: bool) -> Self {
        self.parent = Some(parent_on);
        self
    }

    pub(in crate::views) fn default(mut self, default: Option<u32>) -> Self {
        self.default = Some(default);
        self
    }
}

/// The saved value behind a number box.
fn number_value(key: Key, s: &EngineSettings, app: &AppSettings) -> Option<u32> {
    match key {
        Key::Up => s.normal_limits().0,
        Key::Down => s.normal_limits().1,
        Key::SchUp => app.schedule.up_kib,
        Key::SchDown => app.schedule.down_kib,
        Key::DiskGuardMinGb => Some(app.disk_guard_min_gb),
        Key::PeersGlobal => s.peer_limit_global,
        Key::PeersDefault => s.peer_limit_default,
        Key::Seeds => s.max_active_seeds,
        Key::SeedTime => s.default_seed_time_mins,
        Key::Downloads => Some(s.max_active_downloads),
        key if limits::owns(key) => limits::value(key, s),
        key if behaviour::owns(key) => behaviour::value(key, s, app),
        _ => None,
    }
}

/// The range of a number box and what to say outside it.
fn number_spec(key: Key) -> (u32, u32, String) {
    let whole = |max: u32| Lf!(
        "Enter a whole number from 1 to {max}, or leave it empty for no limit.",
        "Целое число от 1 до {max}. Пусто: без предела",
        max = fmt_num(max as u64),
    );
    match key {
        Key::DiskGuardMinGb => (
            1,
            u32::MAX,
            L(
                "Enter a positive whole number of GB.",
                "Введите целое число ГБ больше нуля.",
            )
            .to_owned(),
        ),
        Key::PeersGlobal | Key::PeersDefault => (1, 100_000, whole(100_000)),
        Key::Downloads => (
            1,
            10,
            L(
                "Enter a whole number from 1 to 10.",
                "Целое число от 1 до 10.",
            )
            .to_owned(),
        ),
        Key::Seeds => (1, 10_000, whole(10_000)),
        key if limits::owns(key) => limits::spec(key),
        key if behaviour::owns(key) => behaviour::spec(key),
        Key::SeedTime => (
            1,
            525_600,
            Lf!(
                "Enter whole minutes from 1 to {max} (a year), or leave it empty.",
                "Целое число минут от 1 до {max} (год), или пусто.",
                max = fmt_num(525_600),
            ),
        ),
        _ => (
            16,
            10_000_000,
            L(
                "Enter a whole number of KB/s from 16 up, or leave it empty for no limit.",
                "Целое число КБ/с от 16. Пусто: без предела",
            )
            .to_owned(),
        ),
    }
}

/// «1440 мин это 1 дн», for a box whose number is too big to be read at a glance: from two of the
/// next unit on. `secs`: how long one of the box's is.
pub(in crate::views) fn comes_to(n: u32, secs: u64) -> Option<String> {
    let all = u64::from(n) * secs;
    let much = crate::format::duration(all);
    (all >= secs * 60 * 2 || (secs == 1 && all >= 120)).then(|| match secs {
        1 => Lf!("{n} s is {much}", "{n}\u{a0}с это {much}"),
        _ => Lf!("{n} min is {much}", "{n}\u{a0}мин это {much}"),
    })
}

/// `n.toLocaleString()`: 100,000 in English, 100 000 in Russian.
/// What a number box's text means: none (empty), a number in range, or what is wrong.
fn number_check(key: Key, t: &str) -> Result<Option<u32>, String> {
    let (min, max, bad) = number_spec(key);
    let t = t.trim();
    if t.is_empty() {
        // The queue always has a size; the rest read empty as "no limit".
        return if key == Key::Downloads {
            Err(bad)
        } else {
            Ok(None)
        };
    }
    match t.parse::<i64>() {
        Ok(n) if n >= min as i64 && n <= max as i64 => Ok(Some(n as u32)),
        _ => Err(bad),
    }
}

/// A time of day, "H:MM" or "HH:MM" (00:00–23:59), as "HH:MM".
pub(super) fn parse_hhmm(t: &str) -> Option<String> {
    let (h, m) = t.split_once(':')?;
    let digits = |s: &str, n: std::ops::RangeInclusive<usize>| {
        n.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
    };
    if !digits(h, 1..=2) || !digits(m, 2..=2) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// The local API's port (1024–65535).
pub(super) fn api_port(t: &str) -> Option<u16> {
    t.parse::<u16>().ok().filter(|n| *n >= 1024)
}

/// Air's port (1–65535).
pub(super) fn air_port(t: &str) -> Option<u16> {
    t.trim().parse::<u16>().ok().filter(|n| *n > 0)
}

/// The DHT nodes box: `host:port` separated by commas, spaces, semicolons or lines; or what
/// is wrong with the first one that isn't.
pub(super) fn dht_nodes(text: &str) -> Result<Vec<String>, String> {
    let nodes: Vec<String> = text
        .split([',', ';', ' ', '\n'])
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .collect();
    match nodes
        .iter()
        .find(|n| bolttorrent_core::behaviour::check_node(n).is_err())
    {
        Some(bad) => Err(Lf!(
            "“{bad}” is not host:port, such as router.bittorrent.com:6881.",
            "«{bad}» не похоже на хост:порт. Пример: router.bittorrent.com:6881",
        )),
        None => Ok(nodes),
    }
}

/// `^https?://\S+$` (any case)
pub(super) fn is_http_url(t: &str) -> bool {
    let lower = t.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"));
    matches!(rest, Some(r) if !r.is_empty() && !r.chars().any(char::is_whitespace))
}

/// `listCheck`: an http(s) address or a full path (`C:\`, `\\server`, `/`).
pub(super) fn list_check(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let drive =
        b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    if is_http_url(t) || drive || t.starts_with("\\\\") || t.starts_with('/') {
        None
    } else {
        Some(
            L(
                "Enter an http(s):// address or the full path to a file, such as C:\\Lists\\blocklist.p2p.",
                "Нужен адрес http(s):// или полный путь к файлу, например C:\\Lists\\blocklist.p2p.",
            )
            .to_owned(),
        )
    }
}

/// SOCKS5 / SOCKS5h URL with host and port 1–65535.
pub(super) fn is_socks5(t: &str) -> bool {
    bolttorrent_core::validate_proxy(t).is_ok()
}

fn proxy_check(t: &str) -> Option<String> {
    (!is_socks5(t)).then(|| {
        L(
            "Write it as socks5://host:port or socks5h://host:port, with user:password@ before the host if the proxy asks for a login.",
            "Формат: socks5://хост:порт или socks5h://хост:порт. Если прокси просит вход, перед хостом впишите логин:пароль@",
        )
        .to_owned()
    })
}

impl SettingsView {
    /// The box of `key`: made the first time, given `value` when the saved value changed
    /// (None: the box keeps its own text) and the placeholder of the current language.
    pub(super) fn field(
        &mut self,
        key: Key,
        value: Option<String>,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if !self.fields.contains_key(&key) {
            let state = cx.new(|cx| InputState::new(window, cx));
            self.subs.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::Change => {
                        this.recheck(key, cx);
                        cx.notify();
                    }
                    InputEvent::Blur => this.commit(key, false, window, cx),
                    InputEvent::PressEnter { .. } => this.commit(key, true, window, cx),
                    InputEvent::Focus => {}
                },
            ));
            self.fields.insert(
                key,
                Field {
                    state,
                    error: None,
                    synced: None,
                    placeholder: None,
                },
            );
        }
        let Some(f) = self.fields.get_mut(&key) else {
            unreachable!("the field was just made")
        };
        if let Some(v) = value
            && f.synced.as_deref() != Some(v.as_str())
        {
            f.state
                .update(cx, |s, cx| s.set_value(v.clone(), window, cx));
            f.synced = Some(v);
            f.error = None;
        }
        let want = (lang(), placeholder.to_owned());
        if f.placeholder.as_ref() != Some(&want) {
            f.state
                .update(cx, |s, cx| s.set_placeholder(want.1.clone(), window, cx));
            f.placeholder = Some(want);
        }
        f.state.clone()
    }

    pub(super) fn text_of(&self, key: Key, cx: &Context<Self>) -> String {
        self.fields
            .get(&key)
            .map(|f| f.state.read(cx).value().to_string())
            .unwrap_or_default()
    }

    pub(super) fn set_error(&mut self, key: Key, error: Option<String>, cx: &mut Context<Self>) {
        if let Some(f) = self.fields.get_mut(&key)
            && f.error != error
        {
            f.error = error;
            cx.notify();
        }
    }

    /// Puts the saved value back in the box.
    pub(super) fn reset(&mut self, key: Key, value: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.fields.get_mut(&key) {
            f.state
                .update(cx, |s, cx| s.set_value(value.clone(), window, cx));
            f.synced = Some(value);
            f.error = None;
        }
        cx.notify();
    }

    /// A box that shows an error is checked again as it is typed in, and the error goes the
    /// moment the text is right (it is saved when the box is left, as before). A box without
    /// one is not judged before it is left.
    pub(super) fn recheck(&mut self, key: Key, cx: &mut Context<Self>) {
        // The new category's error is the card's, not the box's.
        if key == Key::CatName && self.cat_error.is_some() {
            let t = self.text_of(key, cx);
            let t = t.trim().to_lowercase();
            let taken = self
                .engine(cx)
                .is_some_and(|s| s.categories.iter().any(|c| c.name.to_lowercase() == t));
            if !t.is_empty() && !taken {
                self.cat_error = None;
                cx.notify();
            }
            return;
        }
        if key == Key::CatRename {
            if let Some((_, error)) = &mut self.cat_rename
                && error.take().is_some()
            {
                cx.notify();
            }
            return;
        }
        if self.fields.get(&key).is_none_or(|f| f.error.is_none()) {
            return;
        }
        let raw = self.text_of(key, cx);
        let t = raw.trim();
        let still = match key {
            Key::Blocklist => !t.is_empty() && list_check(t).is_some(),
            Key::Proxy => !t.is_empty() && proxy_check(t).is_some(),
            Key::SchFrom | Key::SchTo => parse_hhmm(t).is_none(),
            Key::ApiPort => api_port(t).is_none(),
            Key::AirPort | Key::IntakePort => air_port(t).is_none(),
            Key::LockPw => raw.chars().count() < 4,
            Key::DhtNodes => dht_nodes(t).is_err(),
            Key::RunOnDone => bolttorrent_services::check_program(t).is_err(),
            Key::IncompleteSuffix => bolttorrent_core::disk::validate_incomplete_suffix(t).is_err(),
            Key::CatName | Key::CatRename | Key::TabName(_) => false,
            Key::Cat(b) => category_rules::check(b, t).is_err(),
            _ => number_check(key, t).is_err(),
        };
        if !still {
            self.set_error(key, None, cx);
        }
    }

    /// A box lost the focus (`enter`: or Enter was pressed in it): check and save. The toast is
    /// named after the box's row; the row pressed to leave the box keeps its name for its own
    /// change.
    fn commit(&mut self, key: Key, enter: bool, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.titles.get(&key).cloned();
        ui::box_left(title, || self.commit_box(key, enter, window, cx));
        // Left by closing Settings: nobody sees the error under the box.
        if !self.model.read(cx).settings_open {
            self.tell_refused(cx);
        }
    }

    /// The boxes whose value was refused go back to the saved one, as Settings closes or
    /// another page opens; a toast says what was not saved and why.
    pub(super) fn tell_refused(&mut self, cx: &mut Context<Self>) {
        let mut told = None;
        for (key, f) in &mut self.fields {
            if let Some(why) = f.error.take() {
                f.synced = None;
                told = Some((self.titles.get(key).cloned(), why));
            }
        }
        let Some((title, why)) = told else { return };
        let text = match title {
            Some(t) => Lf!("Not saved: {t}. {why}", "Не сохранено: {t}. {why}"),
            None => Lf!("Not saved. {why}", "Не сохранено. {why}"),
        };
        self.model
            .update(cx, |m, cx| m.say(text, ToastTone::Error, cx));
    }

    fn commit_box(&mut self, key: Key, enter: bool, window: &mut Window, cx: &mut Context<Self>) {
        match key {
            Key::CatName => {
                if enter {
                    self.add_category(window, cx);
                }
            }
            // As a file's name: Enter renames, a click elsewhere keeps the old name.
            Key::CatRename => {
                if enter {
                    self.rename_typed(cx);
                } else {
                    self.cat_rename = None;
                    cx.notify();
                }
            }
            // Enter in Air's port box is its «Set»; leaving it keeps the text for the button.
            Key::AirPort => {
                if enter {
                    self.set_air_port(window, cx);
                }
            }
            Key::IntakePort => {
                if enter {
                    self.set_intake_port(window, cx);
                }
            }
            Key::SchFrom | Key::SchTo => self.commit_time(key, window, cx),
            Key::ApiPort => self.commit_api_port(cx),
            Key::Blocklist | Key::Proxy | Key::RunOnDone => self.commit_text(key, cx),
            Key::TabName(t) => self.commit_tab_name(t, cx),
            Key::DhtNodes => self.commit_dht_nodes(cx),
            Key::Cat(b) => self.commit_cat_box(b, cx),
            Key::IncompleteSuffix => self.commit_suffix(cx),
            Key::LockPw => {
                if enter {
                    self.commit_lock_password(window, cx);
                }
            }
            _ => self.commit_number(key, cx),
        }
    }

    /// A tab's name box: its text becomes the tab's name; empty, the tab's own.
    fn commit_tab_name(&mut self, t: TabId, cx: &mut Context<Self>) {
        let text = self.text_of(Key::TabName(t), cx);
        self.model
            .update(cx, |m, cx| m.edit_tabs(|tabs| tabs.set_name(t, &text), cx));
    }

    /// `NumberSetting.save`: empty means none; else a whole number in range.
    fn commit_number(&mut self, key: Key, cx: &mut Context<Self>) {
        let (Some(s), Some(app)) = (self.engine(cx), self.app(cx)) else {
            return;
        };
        let value = number_value(key, &s, &app);
        match number_check(key, &self.text_of(key, cx)) {
            Err(bad) => self.set_error(key, Some(bad), cx),
            Ok(n) => {
                self.set_error(key, None, cx);
                if n != value {
                    self.save_number(key, n, cx);
                }
            }
        }
    }

    pub(super) fn save_number(&mut self, key: Key, v: Option<u32>, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        match key {
            Key::Up | Key::Down => {
                let (old_up, old_down) = s.normal_limits();
                let (up, down, old, what) = if key == Key::Up {
                    (
                        v,
                        old_down,
                        old_up,
                        L(
                            "Couldn't change the upload limit",
                            "Не удалось сменить предел отдачи",
                        ),
                    )
                } else {
                    (
                        old_up,
                        v,
                        old_down,
                        L(
                            "Couldn't change the download limit",
                            "Не удалось сменить предел приёма",
                        ),
                    )
                };
                self.change_engine(
                    what,
                    cx,
                    move |s| s.set_normal_limits(up, down),
                    move |b| b.set_normal_limits(up, down),
                    move |this, cx| this.save_number(key, old, cx),
                );
            }
            Key::SchUp => self.edit_app(cx, |a| a.schedule.up_kib = v),
            Key::SchDown => self.edit_app(cx, |a| a.schedule.down_kib = v),
            Key::DiskGuardMinGb => self.edit_app(cx, |a| {
                a.disk_guard_min_gb = v.unwrap_or(bolttorrent_services::DEFAULT_DISK_GUARD_MIN_GB);
            }),
            Key::PeersGlobal => self.save_engine(
                L(
                    "Couldn't change the peer limit",
                    "Не удалось сменить предел пиров",
                ),
                cx,
                |o| o.peer_limit_global = v,
            ),
            Key::PeersDefault => self.save_engine(
                L(
                    "Couldn't change the peer limit",
                    "Не удалось сменить предел пиров",
                ),
                cx,
                |o| o.peer_limit_default = v,
            ),
            Key::Seeds => self.save_engine(
                L(
                    "Couldn't change how many seed at once",
                    "Не удалось сменить число раздач",
                ),
                cx,
                |o| o.max_active_seeds = v,
            ),
            Key::SeedTime => {
                let Some(next) = self.share_try(cx, |t| t.seed_time_mins = v) else {
                    return;
                };
                self.ask_removals(next, cx, move |this, cx| {
                    this.save_engine(
                        L(
                            "Couldn't change the seed time limit",
                            "Не удалось сменить предел времени раздачи",
                        ),
                        cx,
                        |o| o.default_seed_time_mins = v,
                    )
                })
            }
            Key::Downloads => {
                if let Some(n) = v {
                    let old = s.max_active_downloads;
                    self.change_engine(
                        L("Couldn't change the queue", "Не удалось изменить очередь"),
                        cx,
                        move |s| s.max_active_downloads = n,
                        move |b| b.set_max_active(n),
                        move |this, cx| this.save_number(Key::Downloads, Some(old), cx),
                    );
                }
            }
            key if limits::owns(key) => self.save_limit_number(key, v, cx),
            key if behaviour::owns(key) => self.save_behaviour_number(key, v, cx),
            _ => {}
        }
    }

    /// `TextSetting.save`: empty means off; a non-empty value is checked first.
    fn commit_text(&mut self, key: Key, cx: &mut Context<Self>) {
        let (Some(s), Some(app)) = (self.engine(cx), self.app(cx)) else {
            return;
        };
        let t = self.text_of(key, cx);
        let t = t.trim();
        let error = if t.is_empty() {
            None
        } else {
            match key {
                Key::Blocklist => list_check(t),
                Key::Proxy => proxy_check(t),
                // A program the app would refuse: the reason here, not a toast later.
                Key::RunOnDone => bolttorrent_services::check_program(t).err(),
                _ => None,
            }
        };
        let bad = error.is_some();
        self.set_error(key, error, cx);
        if bad {
            return;
        }
        let next = (!t.is_empty()).then(|| t.to_owned());
        match key {
            Key::Blocklist if next != s.blocklist => self.save_engine(
                L(
                    "Couldn't change the blocklist",
                    "Не удалось сменить чёрный список",
                ),
                cx,
                |o| o.blocklist = next,
            ),
            Key::Proxy if next != s.intake_proxy => self.save_engine(
                L("Couldn't change the proxy", "Не удалось сменить прокси"),
                cx,
                |o| o.intake_proxy = next,
            ),
            Key::RunOnDone if next != app.run_on_done => {
                self.edit_app(cx, |a| a.run_on_done = next)
            }
            _ => {}
        }
    }

    /// `TimeField`: a time of day (7:30 or 07:30) is saved as "HH:MM"; anything else stays in
    /// the box with the error under the row, until it is right.
    fn commit_time(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(app) = self.app(cx) else { return };
        let saved = if key == Key::SchFrom {
            app.schedule.from.clone()
        } else {
            app.schedule.to.clone()
        };
        let typed = self.text_of(key, cx);
        let Some(t) = parse_hhmm(typed.trim()) else {
            let e = L(
                "A time of day from 00:00 to 23:59, such as 07:30.",
                "Время суток от 00:00 до 23:59, например 07:30.",
            );
            self.set_error(key, Some(e.to_owned()), cx);
            return;
        };
        self.set_error(key, None, cx);
        if t != typed {
            // "7:30" reads as "07:30".
            self.reset(key, t.clone(), window, cx);
        }
        if t != saved {
            self.edit_app(cx, move |a| {
                if key == Key::SchFrom {
                    a.schedule.from = t;
                } else {
                    a.schedule.to = t;
                }
            });
        }
    }

    /// The local API's port: 1024–65535, else the error under the row until it is right.
    fn commit_api_port(&mut self, cx: &mut Context<Self>) {
        let Some(app) = self.app(cx) else { return };
        match api_port(self.text_of(Key::ApiPort, cx).trim()) {
            Some(n) => {
                self.set_error(Key::ApiPort, None, cx);
                if n != app.api_port {
                    self.edit_app(cx, move |a| a.api_port = n);
                }
            }
            None => {
                let e = L(
                    "A port from 1024 to 65535.",
                    "Порт от 1024 до 65535.",
                );
                self.set_error(Key::ApiPort, Some(e.to_owned()), cx);
            }
        }
    }

    /// Brings the box of `key` into sight (its row is `row`) and puts the caret in it.
    pub(in crate::views) fn focus_field(
        &mut self,
        key: Key,
        row: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.jump_next = Some(row.into());
        if let Some(f) = self.fields.get(&key) {
            f.state.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    /// A number setting as a row (`ui::num_box`): what empty means and the unit sit inside the
    /// box; the error of a refused value replaces the hint, in red, and goes as soon as the
    /// value is right; a press on the title puts the caret in the box; the box is saved when it
    /// is left or Enter is pressed (`commit`), and the toast names this row.
    pub(in crate::views) fn num_row(
        &mut self,
        n: Num,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let Num {
            key,
            title,
            value,
            hint,
            unit,
            empty,
            parent,
            default,
        } = n;
        let text = value.map(|v| v.to_string()).unwrap_or_default();
        let state = self.field(key, Some(text), &empty, window, cx);
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let error = self.fields.get(&key).and_then(|f| f.error.clone());
        self.titles.insert(key, title.clone());
        // Many minutes are read in hours and days first.
        let in_mins = matches!(
            key,
            Key::SeedTime | Key::Inactive | Key::RotationInterval | Key::RotationMinActive
        );
        let hint = match value.filter(|_| in_mins).and_then(|v| comes_to(v, 60)) {
            Some(much) => Some(hint.map_or(much.clone(), |h| format!("{much}{stop}{h}", stop = crate::i18n::stop())).into()),
            None => hint,
        };
        let inert = parent == Some(false);
        let boxed = ui::num_box_saying(
            &state,
            focus.clone(),
            focused,
            error.is_some(),
            &unit,
            &empty,
            inert,
            p,
        );
        ui::Row::new(SharedString::from(format!("set-num-{key:?}")), title)
            .control(boxed)
            .error(error)
            .focus_on_label(focus)
            .when_some(hint, |r, h| r.hint(h))
            .when_some(parent, |r, on| r.sub(on))
            .when_some(default, |r, d| {
                r.changed(
                    value != d,
                    cx.listener(move |this, _, _, cx| this.save_number(key, d, cx)),
                )
            })
    }
}

/// `samePath`: the same folder, whatever the case and a trailing slash.
pub(super) fn same_path(a: &str, b: &str) -> bool {
    a.trim_end_matches(['\\', '/']).to_lowercase() == b.trim_end_matches(['\\', '/']).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_of_typed_values() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        assert_eq!(comes_to(3600, 1).as_deref(), Some("3600 s is 1\u{a0}h"));
        assert_eq!(comes_to(1440, 60).as_deref(), Some("1440 min is 1\u{a0}d"));
        assert_eq!((comes_to(60, 1), comes_to(90, 60)), (None, None), "read at a glance");
        assert_eq!(parse_hhmm("07:30").as_deref(), Some("07:30"));
        assert_eq!(parse_hhmm("7:30").as_deref(), Some("07:30"));
        assert_eq!(parse_hhmm("23:59").as_deref(), Some("23:59"));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("12:60"), None);
        assert_eq!(parse_hhmm("99:99"), None);
        assert_eq!(parse_hhmm("07-30"), None);
        assert_eq!(parse_hhmm("7:5"), None);
        assert_eq!(parse_hhmm("+7:30"), None);
        assert_eq!(api_port("8080"), Some(8080));
        assert_eq!(api_port("80"), None);
        assert_eq!(air_port(" 51413 "), Some(51413));
        assert_eq!(air_port("0"), None);
        assert_eq!(air_port("70000"), None);
        assert!(dht_nodes("router.bittorrent.com:6881, dht.example.org:6881").is_ok());
        assert!(dht_nodes("").is_ok_and(|n| n.is_empty()));
        assert!(dht_nodes("router.bittorrent.com").is_err());
        assert!(list_check("https://example.org/list.p2p").is_none());
        assert!(list_check("C:\\Lists\\blocklist.p2p").is_none());
        assert!(list_check("\\\\nas\\lists\\a.p2p").is_none());
        assert!(list_check("/home/a.p2p").is_none());
        assert!(list_check("lists\\a.p2p").is_some());
        assert!(list_check("ftp://x").is_some());
        assert!(is_socks5("socks5h://127.0.0.1:1080"));
        assert!(is_socks5("SOCKS5://user:pw@proxy.lan:1080/"));
        assert!(is_socks5("socks5://[::1]:9050"));
        assert!(!is_socks5("socks5://127.0.0.1"));
        assert!(!is_socks5("socks5://127.0.0.1:0"));
        assert!(!is_socks5("socks5://127.0.0.1:70000"));
        assert!(!is_socks5("http://127.0.0.1:1080"));
        assert!(!is_socks5("socks5://a b:1080"));
        assert_eq!(fmt_num(525_600), "525,600");
        assert_eq!(fmt_num(16), "16");
        crate::i18n::set_lang(Lang::Ru);
        assert_eq!(fmt_num(100_000), "100\u{a0}000");
        crate::i18n::set_lang(Lang::En);
        assert!(same_path("D:\\Torrents\\", "d:\\torrents"));
    }
}
