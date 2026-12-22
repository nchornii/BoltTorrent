//! Intake's network extras from qBittorrent 5.3 in Settings: trackers added to new downloads,
//! the embedded tracker, announcing to trackers and the router's NAT-PMP status (Network), and
//! anonymous mode, the system proxy and bans by range (Privacy). The values come from `Backend::net_extras`
//! when the section opens and go back with `set_net_extras`; each save says `saved`, so the
//! toast offers «Отменить».

use std::collections::HashMap;

use gpui_kit::component::input::{InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::{
    AppContext as _, AsyncApp, Context, Entity, Focusable as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div, px,
};

use super::{SettingsView, Turns, carry, defaults, help::Term, newest, tr, ui};
use crate::{
    api::{BanRule, NetExtras, NetExtrasView},
    i18n::{L, plural},
    theme::{self, Palette},
};

/// The one-line boxes of the extras.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum NetBox {
    Url,
    TrackerPort,
    AnnounceIp,
    AnnouncePort,
    MaxHttp,
    StopTimeout,
    Ban,
}

/// What the page keeps between frames.
#[derive(Default)]
pub(super) struct NetPage {
    view: Option<NetExtrasView>,
    gen_: u64,
    list: Option<Entity<TextareaState>>,
    list_synced: Option<String>,
    list_error: Option<String>,
    boxes: HashMap<NetBox, Entity<InputState>>,
    /// The saved value each box showed last: a new one replaces the text.
    synced: HashMap<NetBox, String>,
    errors: HashMap<NetBox, String>,
    /// The title of each box's row: the toast names the box that was left.
    titles: HashMap<NetBox, SharedString>,
    subs: Vec<Subscription>,
    pub(super) turns: Turns<NetExtras>,
    /// The settings couldn't be read (else «Loading…» would stay for good).
    failed: bool,
}

impl NetPage {
    /// The section opens again: the boxes show the saved values again, without errors.
    pub(super) fn forget(&mut self) {
        self.synced.clear();
        self.errors.clear();
        self.list_synced = None;
        self.list_error = None;
    }

    /// The extras as last read, if they were.
    pub(super) fn view(&self) -> Option<&NetExtrasView> {
        self.view.as_ref()
    }

    /// The engine answered, one way or the other: the groups have the rows they will have.
    pub(super) fn settled(&self) -> bool {
        self.view.is_some() || self.failed
    }
}

/// The saved value a box shows.
fn box_value(b: NetBox, s: &NetExtras) -> String {
    match b {
        NetBox::Url => s.add_trackers_url.clone(),
        NetBox::TrackerPort => s.tracker_port.to_string(),
        NetBox::AnnounceIp => s.announce_ip.clone(),
        NetBox::AnnouncePort => s.announce_port.to_string(),
        NetBox::MaxHttp => s.max_http_announces.to_string(),
        NetBox::StopTimeout => s.stop_tracker_timeout_secs.to_string(),
        NetBox::Ban => String::new(),
    }
}

/// Puts `from`'s value of box `b` into `to` («Вернуть как было»).
fn copy_box(b: NetBox, to: &mut NetExtras, from: &NetExtras) {
    match b {
        NetBox::Url => to.add_trackers_url = from.add_trackers_url.clone(),
        NetBox::TrackerPort => to.tracker_port = from.tracker_port,
        NetBox::AnnounceIp => to.announce_ip = from.announce_ip.clone(),
        NetBox::AnnouncePort => to.announce_port = from.announce_port,
        NetBox::MaxHttp => to.max_http_announces = from.max_http_announces,
        NetBox::StopTimeout => to.stop_tracker_timeout_secs = from.stop_tracker_timeout_secs,
        NetBox::Ban => {}
    }
}

/// A whole number from `lo` to `hi`, or the error in the reader's words.
fn number(t: &str, lo: u32, hi: u32) -> Result<u32, String> {
    match t.trim().parse::<u32>() {
        Ok(n) if (lo..=hi).contains(&n) => Ok(n),
        _ => Err(tr(
            format!("A whole number from {lo} to {hi}"),
            format!("Нужно целое число от {lo} до {hi}"),
        )),
    }
}

/// Checks a box's text and writes it into `s`.
fn apply_box(b: NetBox, t: &str, s: &mut NetExtras) -> Result<(), String> {
    let t = t.trim();
    match b {
        NetBox::Url => {
            if !t.is_empty() && !bolttorrent_core::netx::is_http_link(t) {
                return Err(L(
                    "An http:// or https:// link to a list of trackers",
                    "Нужна ссылка http:// или https:// на список трекеров",
                )
                .to_owned());
            }
            s.add_trackers_url = t.to_owned();
        }
        NetBox::TrackerPort => s.tracker_port = number(t, 1, 65535)? as u16,
        NetBox::AnnounceIp => {
            if !t.is_empty() && t.parse::<std::net::IpAddr>().is_err() {
                return Err(L(
                    "An IP address like 203.0.113.7, or empty",
                    "Нужен IP-адрес вроде 203.0.113.7 или пусто",
                )
                .to_owned());
            }
            s.announce_ip = t.to_owned();
        }
        NetBox::AnnouncePort => s.announce_port = number(t, 0, 65535)? as u16,
        NetBox::MaxHttp => s.max_http_announces = number(t, 1, 1000)?,
        NetBox::StopTimeout => s.stop_tracker_timeout_secs = number(t, 0, 60)?,
        NetBox::Ban => {}
    }
    Ok(())
}

/// The lines of the tracker list that are not tracker addresses, by number.
fn bad_lines(text: &str) -> Vec<usize> {
    bolttorrent_core::netx::bad_tracker_lines(text)
}

fn ago_text(unix: u64) -> String {
    let now = crate::clock::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mins = now.saturating_sub(unix) / 60;
    if mins < 1 {
        L("just now", "только что").to_owned()
    } else if mins < 60 {
        tr(format!("{mins} min ago"), format!("{mins} мин назад"))
    } else {
        let h = mins / 60;
        tr(format!("{h} h ago"), format!("{h} ч назад"))
    }
}

/// An on/off field of the extras.
type NetFlag = fn(&mut NetExtras) -> &mut bool;

/// How a box of the extras looks: a number with its unit, or a line of text `width` px wide.
enum Look {
    Num(&'static str),
    Text(f32),
}

impl SettingsView {
    /// Reads the extras from the engine (when Network or Privacy opens, and after a change).
    pub(super) fn load_net_extras(&mut self, cx: &mut Context<Self>) {
        self.net.gen_ += 1;
        let gen_ = self.net.gen_;
        let call = self.model.read(cx).backend().net_extras();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = call.await;
            let _ = this.update(cx, |this, cx| {
                if this.net.gen_ == gen_ {
                    match got {
                        Ok(v) => {
                            this.net.view = Some(v);
                            this.net.failed = false;
                        }
                        Err(_) => this.net.failed = this.net.view.is_none(),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Saves the extras with one change; the box errors stay until the text is right.
    /// «Отменить» puts the fields that changed back.
    pub(super) fn save_net(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut NetExtras)) {
        let Some(view) = &self.net.view else { return };
        let old = view.settings.clone();
        let mut next = old.clone();
        edit(&mut next);
        if next == old {
            return;
        }
        // Shown at once; the engine's answer follows. A reading on its way would show the old
        // value: it is dropped.
        if let Some(v) = self.net.view.as_mut() {
            v.settings = next.clone();
        }
        self.net.gen_ += 1;
        if let Some(job) = self.net.turns.ask(next.clone(), newest) {
            self.send_net(job, cx);
        }
        self.net_saved(old, next);
        cx.notify();
    }

    /// The extras were saved over `old`: «Отменить» puts back what changed. (Apart from
    /// `save_net`: a closure made in a generic fn would make the next call generic again.)
    fn net_saved(&mut self, old: NetExtras, new: NetExtras) {
        let a = self.announce_later(Box::new(move |this: &mut Self, cx: &mut Context<Self>| {
            this.save_net(cx, move |s| *s = carry(s, &new, &old))
        }));
        self.net.turns.announce(a);
    }

    /// One save of the extras; the next waiting one follows it, the last reads them back.
    fn send_net(&mut self, next: NetExtras, cx: &mut Context<Self>) {
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().set_net_extras(next);
            m.act(
                L(
                    "Couldn't save the network settings",
                    "Не удалось сохранить настройки сети",
                ),
                call,
                cx,
            )
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let ok = task.await.is_some();
            let _ = this.update(cx, |this, cx| {
                let (next, said) = this.net.turns.done(ok);
                this.say(said, cx);
                match next {
                    Some(next) => this.send_net(next, cx),
                    None => this.load_net_extras(cx),
                }
            });
        })
        .detach();
    }

    /// The box `b`, made the first time; it takes the saved value when that changed and the
    /// box is not being typed in.
    fn net_box(
        &mut self,
        b: NetBox,
        value: String,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if !self.net.boxes.contains_key(&b) {
            let placeholder = placeholder.to_owned();
            let state = cx.new(|cx| InputState::new(window, cx));
            state.update(cx, |s, cx| s.set_placeholder(placeholder, window, cx));
            self.net.subs.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, ev: &InputEvent, window, cx| match ev {
                    // Enter in the ban box is its «Ban».
                    InputEvent::PressEnter { .. } if b == NetBox::Ban => this.ban_typed(window, cx),
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        // The toast names this box's row; the row pressed to leave it keeps
                        // its name for its own change.
                        let pressed = ui::take_touched();
                        if let Some(t) = this.net.titles.get(&b).cloned() {
                            ui::touch(t);
                        }
                        this.commit_net(b, cx);
                        ui::untouch();
                        if let Some(t) = pressed {
                            ui::touch(t);
                        }
                    }
                    InputEvent::Change => {
                        if this.net.errors.contains_key(&b) {
                            let t = this.net_text(b, cx);
                            let mut probe = NetExtras::default();
                            let ok = if b == NetBox::Ban {
                                BanRule::parse(&t).is_ok()
                            } else {
                                apply_box(b, &t, &mut probe).is_ok()
                            };
                            if ok {
                                this.net.errors.remove(&b);
                            }
                        }
                        cx.notify();
                    }
                    InputEvent::Focus => {}
                },
            ));
            self.net.boxes.insert(b, state);
        }
        let state = self.net.boxes[&b].clone();
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        if !focused && b != NetBox::Ban && self.net.synced.get(&b) != Some(&value) {
            state.update(cx, |s, cx| s.set_value(value.clone(), window, cx));
            self.net.synced.insert(b, value);
            self.net.errors.remove(&b);
        }
        state
    }

    fn net_text(&self, b: NetBox, cx: &Context<Self>) -> String {
        self.net
            .boxes
            .get(&b)
            .map(|s| s.read(cx).value().to_string())
            .unwrap_or_default()
    }

    /// A box was left (or Enter pressed): check and save.
    fn commit_net(&mut self, b: NetBox, cx: &mut Context<Self>) {
        if b == NetBox::Ban {
            return;
        }
        let Some(view) = &self.net.view else { return };
        let t = self.net_text(b, cx);
        let mut next = view.settings.clone();
        match apply_box(b, &t, &mut next) {
            Err(e) => {
                self.net.errors.insert(b, e);
                cx.notify();
            }
            Ok(()) => {
                self.net.errors.remove(&b);
                self.save_net(cx, move |s| *s = next);
            }
        }
    }

    /// The tracker list box; saved when it is left.
    fn net_list(
        &mut self,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if self.net.list.is_none() {
            let state = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(4)
                    .placeholder("udp://tracker.example.org:1337/announce")
            });
            self.net.subs.push(cx.subscribe_in(
                &state,
                window,
                |this, _, ev: &InputEvent, _, cx| match ev {
                    InputEvent::Blur => {
                        let pressed = ui::take_touched();
                        ui::touch(L("Trackers to add", "Какие трекеры добавлять").into());
                        this.commit_net_list(cx);
                        ui::untouch();
                        if let Some(t) = pressed {
                            ui::touch(t);
                        }
                    }
                    InputEvent::Change => {
                        if this.net.list_error.is_some() {
                            let t = this.net_list_text(cx);
                            if bad_lines(&t).is_empty() {
                                this.net.list_error = None;
                            }
                        }
                        cx.notify();
                    }
                    _ => {}
                },
            ));
            self.net.list = Some(state);
        }
        let Some(state) = self.net.list.clone() else {
            unreachable!("the list was just made")
        };
        let focused = state.read(cx).focus_handle(cx).contains_focused(window, cx);
        if !focused && self.net.list_synced.as_deref() != Some(value) {
            state.update(cx, |s, cx| s.set_value(value.to_owned(), window, cx));
            self.net.list_synced = Some(value.to_owned());
            self.net.list_error = None;
        }
        state
    }

    fn net_list_text(&self, cx: &Context<Self>) -> String {
        self.net
            .list
            .as_ref()
            .map(|s| s.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn commit_net_list(&mut self, cx: &mut Context<Self>) {
        let t = self.net_list_text(cx);
        let bad = bad_lines(&t);
        if let Some(&first) = bad.first() {
            self.net.list_error = Some(tr(
                format!("Line {first} is not a tracker address: use http://, https:// or udp://"),
                format!("В строке {first} не адрес трекера: нужен http://, https:// или udp://"),
            ));
            cx.notify();
            return;
        }
        self.net.list_error = None;
        let text = t.trim_end().to_owned();
        self.save_net(cx, move |s| s.add_trackers = text);
    }

    /// A switch of the extras, with its changed mark against the real default.
    #[allow(clippy::too_many_arguments)]
    fn net_switch(
        &mut self,
        id: &'static str,
        flag: NetFlag,
        s: &NetExtras,
        title: &str,
        hint: &str,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let on = *flag(&mut s.clone());
        let default = *flag(&mut defaults::engine().net.clone());
        ui::switch_row(id, on, title.to_owned(), p, window, cx)
            .hint(hint.to_owned())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.save_net(cx, |s| {
                    let f = flag(s);
                    *f = !*f;
                })
            }))
            .changed(
                on != default,
                cx.listener(move |this, _, _, cx| this.save_net(cx, move |s| *flag(s) = default)),
            )
    }

    /// A box of the extras as a row: its hint (or error), the changed mark against the real
    /// default, dimmed and inert under a switch that is off (`parent`).
    #[allow(clippy::too_many_arguments)]
    fn net_field(
        &mut self,
        b: NetBox,
        title: &str,
        hint: String,
        placeholder: &str,
        look: Look,
        parent: Option<bool>,
        s: &NetExtras,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let state = self.net_box(b, box_value(b, s), placeholder, window, cx);
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let error = self.net.errors.get(&b).cloned();
        let title: SharedString = title.to_owned().into();
        self.net.titles.insert(b, title.clone());
        let inert = parent == Some(false);
        let control = match look {
            Look::Num(unit) => ui::num_box(
                &state,
                focus.clone(),
                focused,
                error.is_some(),
                unit,
                inert,
                p,
            ),
            Look::Text(w) => ui::text_box_inert(
                &state,
                focus.clone(),
                focused,
                error.is_some(),
                Some(w),
                inert,
                p,
            ),
        };
        let d = defaults::engine().net.clone();
        let changed = box_value(b, s) != box_value(b, &d);
        let id = SharedString::from(format!("set-net-{b:?}"));
        let row = ui::Row::new(id, title)
            .hint(hint)
            .error(error)
            .focus_on_label(focus)
            .control(control)
            .changed(
                changed,
                cx.listener(move |this, _, _, cx| {
                    let d = d.clone();
                    this.save_net(cx, move |s| copy_box(b, s, &d))
                }),
            );
        match parent {
            Some(on) => row.sub(on),
            None => row,
        }
    }

    /// Network, under UPnP / NAT-PMP: the router's answer (dimmed while UPnP is off).
    /// `direct`: there is no proxy (a proxy turns forwarding off).
    pub(super) fn net_router_row(&self, upnp: bool, direct: bool) -> Option<ui::Row> {
        let view = self.net.view.as_ref()?;
        let st = &view.status;
        let row = ui::Row::new(
            "set-net-router",
            L("Router's answer", "Ответ роутера"),
        )
        .keywords("nat-pmp natpmp upnp router external address роутер внешний адрес")
        .sub(upnp);
        Some(if !upnp {
            row.hint(L(
                "Shows what the router answered while UPnP / NAT-PMP is on.",
                "Покажет ответ роутера, пока UPnP / NAT-PMP включён",
            ))
        } else if !direct {
            row.hint(L(
                "Off while a proxy is set.",
                "Выключено, пока задан прокси",
            ))
        } else if let Some(e) = &st.natpmp_error {
            row.hint(L("The router's answer.", "Ответ роутера."))
                .warn(Some(tr(
                    format!("NAT-PMP: {e}. UPnP may still have opened the port."),
                    format!("NAT-PMP: {e}. Порт мог открыть UPnP."),
                )))
        } else if !st.natpmp_mapped.is_empty() {
            let ext = st
                .natpmp_external_ip
                .clone()
                .unwrap_or_else(|| "?".to_owned());
            let list = st.natpmp_mapped.join(", ");
            row.hint(tr(
                format!("NAT-PMP: the router forwards {list}; external address {ext}."),
                format!("NAT-PMP: роутер пробрасывает {list}; внешний адрес {ext}."),
            ))
        } else {
            row.hint(L(
                "Asking the router (NAT-PMP and UPnP)…",
                "Спрашиваем роутер (NAT-PMP и UPnP)…",
            ))
        })
    }

    /// Network: trackers added to new downloads, the embedded tracker, announcing to trackers
    /// (each a group of the regular network).
    pub(super) fn net_groups(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Group> {
        let air = self.air_on(cx);
        let title = L("Trackers for new downloads", "Трекеры для новых загрузок");
        let Some(view) = self.net.view.clone() else {
            let row = if self.net.failed {
                self.retry_row(
                    "set-net-retry",
                    L(
                        "Couldn't read the tracker settings",
                        "Не удалось прочитать настройки трекеров",
                    ),
                    p,
                    cx,
                    |this, cx| this.load_net_extras(cx),
                )
            } else {
                Self::loading_row("set-net-loading")
            };
            return vec![ui::Group::new(title).intake(air).row(row)];
        };
        let (s, st) = (&view.settings, &view.status);
        let d = defaults::engine().net.clone();

        // ---- trackers for new downloads -----------------------------------------------------
        let list_t = self.net_switch(
            "set-net-addtr",
            |s| &mut s.add_trackers_enabled,
            s,
            L(
                "Add these trackers to new downloads",
                "Добавлять эти трекеры к\u{a0}новым загрузкам",
            ),
            L(
                "Private torrents keep only their own trackers.",
                "Закрытые раздачи остаются только со своими трекерами",
            ),
            p,
            window,
            cx,
        )
        .help(Term::Tracker);
        let list_on = s.add_trackers_enabled;
        let list_state = self.net_list(&s.add_trackers, window, cx);
        let list_focused = list_state
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx);
        let list_row = ui::Row::new("set-net-list", L("Trackers to add", "Какие трекеры добавлять"))
            .hint(L(
                "One address a line. An empty line starts a backup group, asked when the one before doesn't answer. wss:// addresses are skipped. Saved when you leave the box.",
                "По адресу в\u{a0}строке. Пустая строка отделяет запасную группу: к\u{a0}ней обращаются, если не ответила предыдущая. Адреса wss:// пропускаются. Сохраняется, когда уходите из поля.",
            ))
            .error(self.net.list_error.clone())
            .keywords("tier webtorrent udp announce уровень")
            .wide()
            .sub(list_on)
            .control(
                ui::text_area(list_focused, self.net.list_error.is_some(), p).child(
                    Textarea::new(&list_state)
                        .appearance(false)
                        .bordered(false)
                        .disabled(!list_on)
                        .font_family(theme::font_mono())
                        .text_size(theme::fs(12.))
                        .line_height(theme::fs(18.))
                        .h(px(4. * f32::from(theme::fs(18.)) + 8.)),
                ),
            )
            .changed(
                s.add_trackers != d.add_trackers,
                cx.listener(|this, _, _, cx| this.save_net(cx, |s| s.add_trackers.clear())),
            );
        let url_t = self.net_switch(
            "set-net-urltr",
            |s| &mut s.add_trackers_url_enabled,
            s,
            L(
                "Add trackers from a list on the web",
                "Добавлять трекеры из списка по ссылке",
            ),
            L(
                "The list is downloaded again every 6 hours.",
                "Список скачивается заново раз в\u{a0}6 часов",
            ),
            p,
            window,
            cx,
        );
        let url_on = s.add_trackers_url_enabled;
        let mut url_warn = None;
        let url_hint = if !url_on {
            L(
                "A link to a text file with one tracker a line.",
                "Ссылка на текстовый файл с трекером в каждой строке.",
            )
            .to_owned()
        } else if let Some(e) = &st.url_error {
            url_warn = Some(tr(
                format!("Couldn't load it: {e}. Trying again in 10 minutes."),
                format!("Не удалось загрузить: {e}. Новая попытка через 10 минут."),
            ));
            L(
                "A link to a text file with one tracker a line.",
                "Ссылка на текстовый файл с трекером в каждой строке.",
            )
            .to_owned()
        } else if let Some(at) = st.url_fetched_unix {
            let n = st.url_trackers as u64;
            let word = plural(
                n,
                ["tracker", "trackers"],
                ["трекер", "трекера", "трекеров"],
            );
            tr(
                format!("Loaded {n} {word}, {}.", ago_text(at)),
                format!("Загружено: {n} {word}, {}.", ago_text(at)),
            )
        } else {
            L(
                "Loads once the network is up.",
                "Загрузится, когда появится сеть.",
            )
            .to_owned()
        };
        let url_row = self
            .net_field(
                NetBox::Url,
                L("List address", "Адрес списка"),
                url_hint,
                // Said as a text, so that the check of cut words knows its "…" for its own (a Mac has
                // another one that begins the same).
                L("https://…/trackers.txt", "https://…/trackers.txt"),
                Look::Text(300.),
                Some(url_on),
                s,
                p,
                window,
                cx,
            )
            .warn(url_warn);
        let trackers = ui::Group::new(title)
            .intake(air)
            .icon("satellite-dish")
            .about(L(
                "Your own list of trackers, added to every new download",
                "Свой список трекеров, который добавляется к каждой новой загрузке",
            ))
            .row(list_t)
            .row(list_row)
            .row(url_t)
            .row(url_row);

        // ---- embedded tracker -----------------------------------------------------------------
        let tracker_t = self.net_switch(
            "set-net-tracker",
            |s| &mut s.tracker_enabled,
            s,
            L("A tracker on this computer", "Свой трекер на этом компьютере"),
            &ui::and_air(
                air,
                L(
                    "A tracker on this computer for your own torrents: put http://your-address:port/announce in them.",
                    "Трекер на этом компьютере для ваших раздач: укажите в\u{a0}них http://ваш-адрес:порт/announce",
                ),
                L(
                    "It never answers on the VPN's adapter.",
                    "На адаптере VPN он не отвечает",
                ),
            ),
            p,
            window,
            cx,
        )
        .help(Term::EmbeddedTracker);
        let tracker_on = s.tracker_enabled;
        let mut tracker_warn = None;
        let tracker_hint = match (&st.tracker_error, st.tracker_listening) {
            (Some(e), _) if tracker_on => {
                tracker_warn = Some(tr(
                    format!("Not listening: {e}."),
                    format!("Не слушает: {e}"),
                ));
                L("The port it listens on.", "Порт, который он слушает").to_owned()
            }
            (_, Some(port)) => {
                let (t, n) = (st.tracker_torrents as u64, st.tracker_peers as u64);
                let tw = plural(t, ["torrent", "torrents"], ["раздача", "раздачи", "раздач"]);
                let pw = plural(n, ["peer", "peers"], ["пир", "пира", "пиров"]);
                tr(
                    format!("Listening on port {port}: {t} {tw}, {n} {pw}."),
                    format!("Слушает порт {port}: {t} {tw}, {n} {pw}"),
                )
            }
            _ => L(
                "Not listening while the tracker is off.",
                "Пока трекер выключен, порт не слушается",
            )
            .to_owned(),
        };
        let port_row = self
            .net_field(
                NetBox::TrackerPort,
                L("Tracker port", "Порт трекера"),
                tracker_hint,
                "9000",
                Look::Num(""),
                Some(tracker_on),
                s,
                p,
                window,
                cx,
            )
            .warn(tracker_warn);
        let forward_t = self
            .net_switch(
                "set-net-trfwd",
                |s| &mut s.tracker_port_forwarding,
                s,
                L(
                    "Forward the tracker's port on the router",
                    "Пробрасывать порт трекера на роутере",
                ),
                L(
                    "Through UPnP / NAT-PMP, while it is on.",
                    "Через UPnP / NAT-PMP, пока он включён",
                ),
                p,
                window,
                cx,
            )
            .sub(tracker_on);
        let tracker = ui::Group::new(L("Embedded tracker", "Встроенный трекер"))
            .intake(air)
            .icon("house")
            .about(L(
                "A tracker inside BoltTorrent, for your own torrents at home or among friends",
                "Трекер внутри BoltTorrent: для своих раздач дома или среди друзей",
            ))
            .rows([tracker_t, port_row, forward_t]);

        // ---- announcing to trackers -------------------------------------------------------------
        let tier_t = self.net_switch(
            "set-net-alltier",
            |s| &mut s.announce_all_in_tier,
            s,
            L(
                "Ask every tracker of a group at once",
                "Обращаться ко всем трекерам группы сразу",
            ),
            L(
                "Off: only the first that answers, the next when it goes quiet.",
                "Выключено: только к\u{a0}первому ответившему, к\u{a0}следующему\u{a0}— когда тот замолчит",
            ),
            p,
            window,
            cx,
        )
        .help(Term::Tiers);
        let tiers_t = self.net_switch(
            "set-net-alltiers",
            |s| &mut s.announce_all_tiers,
            s,
            L("Ask every group at once", "Обращаться ко всем группам сразу"),
            L(
                "Off: only the first group with a working tracker.",
                "Выключено: только к\u{a0}первой группе, где есть рабочий трекер",
            ),
            p,
            window,
            cx,
        )
        .help(Term::Tiers);
        let ip_row = self.net_field(
            NetBox::AnnounceIp,
            L("IP address trackers see", "IP-адрес, который видят трекеры"),
            L(
                "Empty: trackers see the address you connect from. Not sent in anonymous mode.",
                "Пусто\u{a0}— трекер видит адрес, с\u{a0}которого вы подключились. В\u{a0}анонимном режиме не отправляется",
            )
            .to_owned(),
            L("automatic", "автоматически"),
            Look::Text(180.),
            None,
            s,
            p,
            window,
            cx,
        )
        .help(Term::AnnounceAddr);
        let aport_row = self.net_field(
            NetBox::AnnouncePort,
            L("Port trackers see", "Порт, который видят трекеры"),
            L(
                "0: the port BoltTorrent listens on. Set another when the router forwards a different outside port.",
                "0\u{a0}— порт, который слушает BoltTorrent. Другой\u{a0}— если роутер пробрасывает иной внешний порт",
            )
            .to_owned(),
            "0",
            Look::Num(""),
            None,
            s,
            p,
            window,
            cx,
        );
        let http_row = self.net_field(
            NetBox::MaxHttp,
            L("Tracker requests at once", "Запросов к\u{a0}трекерам одновременно"),
            L(
                "From 1 to 1000; the others wait their turn.",
                "От 1 до 1000, остальные ждут своей очереди",
            )
            .to_owned(),
            "50",
            Look::Num(""),
            None,
            s,
            p,
            window,
            cx,
        );
        let stop_row = self.net_field(
            NetBox::StopTimeout,
            L("Wait for trackers on stop", "Ждать трекеры при остановке"),
            L(
                "How long a stopped download may take to tell its trackers it left, up to 60 s. 0: it doesn't tell them.",
                "До 60 с\u{a0}на то, чтобы остановленная загрузка сообщила трекерам, что ушла. 0\u{a0}— не сообщать",
            )
            .to_owned(),
            "5",
            Look::Num(L("s", "с")),
            None,
            s,
            p,
            window,
            cx,
        );
        let change_t = self.net_switch(
            "set-net-reann",
            |s| &mut s.reannounce_on_address_change,
            s,
            L(
                "Tell trackers a new IP or port",
                "Сообщать трекерам новый IP или порт",
            ),
            L(
                "Every running download tells its trackers the new address at once.",
                "Каждая запущенная загрузка сразу сообщит трекерам новый адрес",
            ),
            p,
            window,
            cx,
        )
        .help(Term::Announce);
        let tls_t = self.net_switch(
            "set-net-tls",
            |s| &mut s.validate_https_trackers,
            s,
            L(
                "Check HTTPS tracker certificates",
                "Проверять сертификаты HTTPS-трекеров",
            ),
            L(
                "Off accepts a tracker with a self-signed or expired certificate.",
                "Если выключить, подойдёт трекер с\u{a0}самоподписанным или просроченным сертификатом",
            ),
            p,
            window,
            cx,
        );
        let announce = ui::Group::new(L("Talking to trackers", "Связь с\u{a0}трекерами"))
            .intake(air)
            .icon("radio")
            .about(L(
                "How often and to whom downloads report themselves. Usually left alone",
                "Как часто и кому загрузки сообщают о себе. Обычно не трогают",
            ))
            .rows([tier_t, tiers_t, ip_row, aport_row, http_row, stop_row, change_t, tls_t]);

        vec![trackers, tracker, announce]
    }

    /// Privacy: anonymous mode (or why it can't be shown).
    pub(super) fn anon_row(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let Some(view) = self.net.view.clone() else {
            if self.net.failed {
                return self.retry_row(
                    "set-net-anon-retry",
                    L(
                        "Couldn't read anonymous mode",
                        "Не удалось прочитать анонимный режим",
                    ),
                    p,
                    cx,
                    |this, cx| this.load_net_extras(cx),
                );
            }
            return Self::loading_row("set-net-anon-loading");
        };
        self.net_switch(
            "set-net-anon",
            |s| &mut s.anonymous,
            &view.settings,
            L("Anonymous mode", "Анонимный режим"),
            L(
                "Trackers and peers aren't told the client's name, BoltTorrent doesn't look for peers at home and doesn't report its IP. Some private trackers refuse unknown clients. Connections start anew.",
                "Трекеры и пиры не узнают название клиента, BoltTorrent не ищет пиров в\u{a0}домашней сети и не сообщает трекерам свой IP. Некоторые закрытые трекеры не пускают неизвестные клиенты. Соединения начнутся заново.",
            ),
            p,
            window,
            cx,
        )
        .keywords("anonymous peer id client анонимность")
        .help(Term::Anonymous)
    }

    /// Privacy, under the SOCKS5 proxy: the proxy the environment gives every program
    /// (HTTP_PROXY, HTTPS_PROXY), which BoltTorrent leaves alone unless this is on.
    pub(super) fn system_proxy_row(
        &mut self,
        air: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let Some(view) = self.net.view.clone() else {
            if self.net.failed {
                return self.retry_row(
                    "set-net-sysproxy-retry",
                    L(
                        "Couldn't read the system proxy setting",
                        "Не удалось прочитать настройку системного прокси",
                    ),
                    p,
                    cx,
                    |this, cx| this.load_net_extras(cx),
                );
            }
            return Self::loading_row("set-net-sysproxy-loading");
        };
        // The first sentence is what the row shows (the «?» card says the rest), so it is the
        // one that says Air is left out.
        let first = if air {
            L(
                "Trackers, .torrent links, RSS, search and updates go through the proxy that the HTTP_PROXY and HTTPS_PROXY variables set for all programs; seeding through the VPN never does.",
                "Трекеры, ссылки на .torrent, RSS, поиск и обновления идут через прокси, который переменные HTTP_PROXY и HTTPS_PROXY задают всем программам; раздача через VPN\u{a0}— никогда.",
            )
        } else {
            L(
                "Trackers, .torrent links, RSS, search and updates go through the proxy that the HTTP_PROXY and HTTPS_PROXY variables set for all programs.",
                "Трекеры, ссылки на .torrent, RSS, поиск и обновления идут через прокси, который переменные HTTP_PROXY и HTTPS_PROXY задают всем программам.",
            )
        };
        let rest = L(
            "Off: straight out, like the peers. With a SOCKS5 proxy above, trackers and links go through that one.",
            "Выключено\u{a0}— напрямую, как и пиры. Если выше задан прокси SOCKS5, трекеры и ссылки идут через него.",
        );
        let hint = format!("{first} {rest}");
        self.net_switch(
            "set-net-sysproxy",
            |s| &mut s.system_proxy,
            &view.settings,
            L(
                "Use the system proxy (HTTP_PROXY, HTTPS_PROXY)",
                "Использовать системный прокси (HTTP_PROXY, HTTPS_PROXY)",
            ),
            &hint,
            p,
            window,
            cx,
        )
        .keywords("proxy system environment http_proxy https_proxy прокси системный переменные")
        .help(Term::SystemProxy)
    }

    /// Privacy, under the banned peers: a box to ban an address, a CIDR block or a range.
    pub(super) fn ban_row(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let state = self.net_box(
            NetBox::Ban,
            String::new(),
            L(
                "1.2.3.4, 10.0.0.0/8 or 1.2.3.4-1.2.3.200",
                "1.2.3.4, 10.0.0.0/8 или 1.2.3.4-1.2.3.200",
            ),
            window,
            cx,
        );
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let error = self.net.errors.get(&NetBox::Ban).cloned();
        let title = L(
            "Ban an address or a range",
            "Заблокировать адрес или диапазон",
        );
        let ban = ui::button("set-net-ban", Some("ban"), L("Ban", "Заблокировать"), p).on_click(
            cx.listener(move |this, _, window, cx| {
                ui::touch(title.into());
                this.ban_typed(window, cx)
            }),
        );
        ui::Row::new("set-net-ban-row", title)
            .hint(L(
                "One address, a subnet like 10.0.0.0/8 or a range from–to. Each refused peer goes to the log.",
                "Один адрес, подсеть вроде 10.0.0.0/8 или диапазон «от–до». Каждый отклонённый пир попадает в\u{a0}журнал",
            ))
            .error(error.clone())
            .keywords("ban block cidr range ip блокировка диапазон")
            .help(Term::Cidr)
            .focus_on_label(focus.clone())
            .wide()
            .control(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(ui::text_box(&state, focus, focused, error.is_some(), None, p))
                    .child(ban),
            )
    }

    /// «Заблокировать»: the typed rule goes to the engine; the box empties when it took it.
    /// «Отменить» unbans it.
    fn ban_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let t = self.net_text(NetBox::Ban, cx);
        let rule = match BanRule::parse(&t) {
            Ok(rule) => rule,
            Err(_) => {
                self.net.errors.insert(
                    NetBox::Ban,
                    L(
                        "Enter an IP address, a CIDR block like 10.0.0.0/8 or a range like 1.2.3.4-1.2.3.200",
                        "Нужен IP-адрес, блок CIDR вроде 10.0.0.0/8 или диапазон вроде 1.2.3.4-1.2.3.200",
                    )
                    .to_owned(),
                );
                cx.notify();
                return;
            }
        };
        self.net.errors.remove(&NetBox::Ban);
        self.ban(rule.to_text(), cx);
        if let Some(state) = self.net.boxes.get(&NetBox::Ban) {
            state.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    /// Bans an address or a range; «Отменить» unbans it.
    pub(super) fn ban(&mut self, text: String, cx: &mut Context<Self>) {
        let what = tr(
            format!("Couldn't ban {text}"),
            format!("Не удалось заблокировать {text}"),
        );
        let t = text.clone();
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().ban_peer(&t);
            m.act(what, call, cx)
        });
        self.saved_when(
            async move { task.await.is_some() },
            move |this, cx| this.unban(text, cx),
            cx,
        );
    }

    /// Unbans an address or a range; «Отменить» bans it again.
    pub(super) fn unban(&mut self, text: String, cx: &mut Context<Self>) {
        let what = tr(
            format!("Couldn't unban {text}"),
            format!("Не удалось разблокировать {text}"),
        );
        let t = text.clone();
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().unban_peer(&t);
            m.act(what, call, cx)
        });
        self.saved_when(
            async move { task.await.is_some() },
            move |this, cx| this.ban(text, cx),
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_check_what_is_typed() {
        let mut s = NetExtras::default();
        apply_box(NetBox::TrackerPort, " 9001 ", &mut s).unwrap();
        assert_eq!(s.tracker_port, 9001);
        assert!(apply_box(NetBox::TrackerPort, "0", &mut s).is_err());
        assert!(apply_box(NetBox::MaxHttp, "1001", &mut s).is_err());
        apply_box(NetBox::StopTimeout, "0", &mut s).unwrap();
        assert_eq!(s.stop_tracker_timeout_secs, 0);
        assert!(apply_box(NetBox::AnnounceIp, "1.2.3", &mut s).is_err());
        apply_box(NetBox::AnnounceIp, "", &mut s).unwrap();
        assert!(apply_box(NetBox::Url, "ftp://x/list", &mut s).is_err());
        apply_box(NetBox::Url, "https://x/list.txt", &mut s).unwrap();
        assert_eq!(bad_lines("udp://a:1/x\n\n# c\nnope\nhttp://b/"), vec![4]);
    }

    #[test]
    fn reset_puts_the_default_of_one_box_back() {
        let d = NetExtras::default();
        let mut s = NetExtras {
            tracker_port: 9100,
            max_http_announces: 7,
            ..NetExtras::default()
        };
        copy_box(NetBox::TrackerPort, &mut s, &d);
        assert_eq!(s.tracker_port, d.tracker_port);
        assert_eq!(s.max_http_announces, 7, "the other boxes keep their values");
    }
}
