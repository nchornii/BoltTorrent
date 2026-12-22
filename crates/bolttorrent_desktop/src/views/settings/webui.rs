//! Settings → Access → Web UI: the qBittorrent-compatible Web UI and WebAPI (qBittorrent 5.3's
//! Options → Web UI), as groups of «Группы» rows. The values come from `Backend::webui` when
//! Access opens and go back with `set_webui`; each save says `saved`, so the toast offers
//! «Отменить» (not for a password: it is write-only, kept by the app only as a PBKDF2 hash, or
//! encrypted for the DynDNS service, and there is nothing to put back).

use std::{collections::HashMap, rc::Rc};

use gpui_kit::component::input::{InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::{
    AppContext as _, AsyncApp, Context, Entity, Focusable as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{SettingsView, Turns, carry, help::Term, tr, ui};
use crate::{
    api::{DynDnsService, WebUiSettings, WebUiView},
    i18n::L,
    theme::{self, Palette},
    views::dialogs::{OnPick, select},
};

/// The one-line boxes of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum WebBox {
    Port,
    Cert,
    Key,
    User,
    Pass,
    Whitelist,
    MaxFail,
    BanSecs,
    Timeout,
    Sessions,
    Domains,
    Proxies,
    DynDomain,
    DynUser,
    DynPass,
}

#[derive(Default)]
pub(super) struct WebPage {
    view: Option<WebUiView>,
    gen_: u64,
    boxes: HashMap<WebBox, Entity<InputState>>,
    synced: HashMap<WebBox, String>,
    errors: HashMap<WebBox, String>,
    /// The title of each box's row: the toast names the box that was left.
    titles: HashMap<WebBox, SharedString>,
    headers: Option<Entity<TextareaState>>,
    headers_synced: Option<String>,
    headers_error: Option<String>,
    subs: Vec<Subscription>,
    /// The placeholder each box shows, in its language (the password's changes once one is
    /// set).
    placeholders: HashMap<WebBox, (crate::i18n::Lang, String)>,
    /// The settings to save and a new password with them.
    pub(super) turns: Turns<(WebUiSettings, Option<String>)>,
    /// A switch that was not flipped (its id) and what it needs first.
    refused: Option<(&'static str, String)>,
    /// A switch that was refused: the rows under it stay open to fill in, though it is off.
    opened: Option<&'static str>,
    /// The settings couldn't be read (else «Loading…» would stay for good).
    failed: bool,
}

/// What the Web UI would refuse in `s` because a switch needs a field below it, in the
/// reader's words (the service says it in English, as an error).
fn web_precheck(s: &WebUiSettings) -> Option<String> {
    if !s.enabled {
        return None;
    }
    if s.https && (s.cert_path.trim().is_empty() || s.key_path.trim().is_empty()) {
        return Some(
            L(
                "Fill in the certificate and the key below first.",
                "Сначала укажите сертификат и ключ ниже.",
            )
            .to_owned(),
        );
    }
    if s.alt_webui_enabled {
        let dir = s.alt_webui_path.trim();
        if dir.is_empty() {
            return Some(
                L(
                    "Choose the folder below first.",
                    "Сначала выберите папку ниже.",
                )
                .to_owned(),
            );
        }
        // In a browser the folder is not on this computer: the server says when it is not there.
        if !cfg!(target_family = "wasm") && !std::path::Path::new(dir).is_dir() {
            return Some(tr(
                format!("Folder not found: {dir}"),
                format!("Папка не найдена: {dir}"),
            ));
        }
    }
    None
}

impl WebPage {
    /// The section opens again: the boxes show the saved values again, without errors.
    pub(super) fn forget(&mut self) {
        self.synced.clear();
        self.errors.clear();
        self.headers_synced = None;
        self.headers_error = None;
        self.refused = None;
        self.opened = None;
    }

    /// The settings as last read, if they were.
    pub(super) fn view(&self) -> Option<&WebUiView> {
        self.view.as_ref()
    }
}

fn box_value(b: WebBox, s: &WebUiSettings) -> String {
    match b {
        WebBox::Port => s.port.to_string(),
        WebBox::Cert => s.cert_path.clone(),
        WebBox::Key => s.key_path.clone(),
        WebBox::User => s.username.clone(),
        WebBox::Pass => String::new(),
        WebBox::Whitelist => s.bypass_whitelist.clone(),
        WebBox::MaxFail => s.max_auth_fail.to_string(),
        WebBox::BanSecs => s.ban_secs.to_string(),
        WebBox::Timeout => s.session_timeout_secs.to_string(),
        WebBox::Sessions => s.max_sessions.to_string(),
        WebBox::Domains => s.domains.clone(),
        WebBox::Proxies => s.trusted_proxies.clone(),
        WebBox::DynDomain => s.dyndns_domain.clone(),
        WebBox::DynUser => s.dyndns_username.clone(),
        WebBox::DynPass => String::new(),
    }
}

/// Puts `from`'s value of box `b` into `to` («Вернуть как было»; never a password).
fn copy_box(b: WebBox, to: &mut WebUiSettings, from: &WebUiSettings) {
    match b {
        WebBox::Port => to.port = from.port,
        WebBox::Cert => to.cert_path = from.cert_path.clone(),
        WebBox::Key => to.key_path = from.key_path.clone(),
        WebBox::User => to.username = from.username.clone(),
        WebBox::Whitelist => to.bypass_whitelist = from.bypass_whitelist.clone(),
        WebBox::MaxFail => to.max_auth_fail = from.max_auth_fail,
        WebBox::BanSecs => to.ban_secs = from.ban_secs,
        WebBox::Timeout => to.session_timeout_secs = from.session_timeout_secs,
        WebBox::Sessions => to.max_sessions = from.max_sessions,
        WebBox::Domains => to.domains = from.domains.clone(),
        WebBox::Proxies => to.trusted_proxies = from.trusted_proxies.clone(),
        WebBox::DynDomain => to.dyndns_domain = from.dyndns_domain.clone(),
        WebBox::DynUser => to.dyndns_username = from.dyndns_username.clone(),
        WebBox::Pass | WebBox::DynPass => {}
    }
}

fn number(t: &str, lo: u32, hi: u32) -> Result<u32, String> {
    match t.trim().parse::<u32>() {
        Ok(n) if (lo..=hi).contains(&n) => Ok(n),
        _ => Err(tr(
            format!("A whole number from {lo} to {hi}"),
            format!("Нужно целое число от {lo} до {hi}"),
        )),
    }
}

fn subnets_ok(t: &str) -> Result<(), String> {
    let probe = WebUiSettings {
        bypass_whitelist_enabled: true,
        bypass_whitelist: t.to_owned(),
        ..WebUiSettings::default()
    };
    probe.validate().map_err(|_| {
        L(
            "Addresses or subnets such as 192.168.1.0/24, separated by commas",
            "Адреса или подсети вроде 192.168.1.0/24 через запятую",
        )
        .to_owned()
    })
}

fn apply_box(b: WebBox, t: &str, s: &mut WebUiSettings) -> Result<(), String> {
    let t = t.trim();
    match b {
        WebBox::Port => s.port = number(t, 1024, 65535)? as u16,
        WebBox::Cert => s.cert_path = t.to_owned(),
        WebBox::Key => s.key_path = t.to_owned(),
        WebBox::User => {
            if t.chars().count() < 3 {
                return Err(L("At least 3 characters", "Не короче 3 символов").to_owned());
            }
            s.username = t.to_owned();
        }
        WebBox::Pass => {
            if !t.is_empty() && t.chars().count() < 6 {
                return Err(L("At least 6 characters", "Не короче 6 символов").to_owned());
            }
        }
        WebBox::Whitelist => {
            subnets_ok(t)?;
            s.bypass_whitelist = t.to_owned();
        }
        WebBox::MaxFail => s.max_auth_fail = number(t, 0, 1000)?,
        WebBox::BanSecs => s.ban_secs = number(t, 1, 30 * 24 * 3600)?,
        WebBox::Timeout => s.session_timeout_secs = number(t, 0, 30 * 24 * 3600)?,
        WebBox::Sessions => s.max_sessions = number(t, 0, 10_000)?,
        WebBox::Domains => s.domains = t.to_owned(),
        WebBox::Proxies => {
            subnets_ok(t)?;
            s.trusted_proxies = t.to_owned();
        }
        WebBox::DynDomain => s.dyndns_domain = t.to_owned(),
        WebBox::DynUser => s.dyndns_username = t.to_owned(),
        WebBox::DynPass => s.dyndns_password = t.to_owned(),
    }
    Ok(())
}

/// How a box of the page looks: a number (with its unit), or a line of text `width` px wide.
enum Look {
    Num(&'static str),
    Text(f32),
}

/// An on/off field of the Web UI's settings.
type WebFlag = fn(&mut WebUiSettings) -> &mut bool;

impl SettingsView {
    /// Reads the Web UI's settings (when Access opens, and after a change).
    pub(super) fn load_webui(&mut self, cx: &mut Context<Self>) {
        self.web.gen_ += 1;
        let gen_ = self.web.gen_;
        let call = self.model.read(cx).backend().webui();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = call.await;
            let _ = this.update(cx, |this, cx| {
                if this.web.gen_ == gen_ {
                    match got {
                        Ok(v) => {
                            this.web.view = Some(v);
                            this.web.failed = false;
                        }
                        Err(_) => this.web.failed = this.web.view.is_none(),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn save_web(
        &mut self,
        cx: &mut Context<Self>,
        password: Option<String>,
        edit: impl FnOnce(&mut WebUiSettings),
    ) {
        let Some(view) = &self.web.view else { return };
        let old = view.settings.clone();
        let mut next = old.clone();
        edit(&mut next);
        if next == old && password.is_none() {
            return;
        }
        if let Some(v) = self.web.view.as_mut() {
            v.settings = next.clone();
        }
        // Saves go one after another (the password is hashed first, which takes a moment: a
        // switch flipped meanwhile must not be overwritten by the older settings), and a
        // reading on its way would show the old value.
        self.web.gen_ += 1;
        let merge = |(_, old_pw): (WebUiSettings, Option<String>),
                     (new, new_pw): (WebUiSettings, Option<String>)| {
            (new, new_pw.or(old_pw))
        };
        let secret = password.is_some();
        if let Some(job) = self.web.turns.ask((next.clone(), password), merge) {
            self.send_web(job, cx);
        }
        self.web_saved(old, next, secret);
        cx.notify();
    }

    /// The Web UI's settings were saved over `old`: «Отменить» puts back what changed. A new
    /// password (`secret`, or the DynDNS one alone) has nothing to put back: no toast.
    fn web_saved(
        &mut self,
        old: WebUiSettings,
        new: WebUiSettings,
        secret: bool,
    ) {
        let mut probe = old.clone();
        probe.dyndns_password = new.dyndns_password.clone();
        if secret || probe == new {
            return;
        }
        let a = self.announce_later(Box::new(move |this: &mut Self, cx: &mut Context<Self>| {
            this.save_web(cx, None, move |s| *s = carry(s, &new, &old))
        }));
        self.web.turns.announce(a);
    }

    fn send_web(
        &mut self,
        (next, password): (WebUiSettings, Option<String>),
        cx: &mut Context<Self>,
    ) {
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().set_webui(next, password);
            m.act(
                L(
                    "Couldn't save the Web UI settings",
                    "Не удалось сохранить настройки веб-интерфейса",
                ),
                call,
                cx,
            )
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let ok = task.await.is_some();
            let _ = this.update(cx, |this, cx| {
                let (next, said) = this.web.turns.done(ok);
                this.say(said, cx);
                match next {
                    Some(job) => this.send_web(job, cx),
                    None => this.load_webui(cx),
                }
            });
        })
        .detach();
    }

    fn web_box(
        &mut self,
        b: WebBox,
        value: String,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if !self.web.boxes.contains_key(&b) {
            let masked = matches!(b, WebBox::Pass | WebBox::DynPass);
            let state = cx.new(|cx| InputState::new(window, cx).masked(masked));
            self.web.subs.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        // The toast names this box's row; the row pressed to leave it keeps
                        // its name for its own change.
                        let pressed = ui::take_touched();
                        if let Some(t) = this.web.titles.get(&b).cloned() {
                            ui::touch(t);
                        }
                        this.commit_web(b, window, cx);
                        ui::untouch();
                        if let Some(t) = pressed {
                            ui::touch(t);
                        }
                    }
                    InputEvent::Change => {
                        if this.web.errors.contains_key(&b) {
                            let t = this.web_text(b, cx);
                            if apply_box(b, &t, &mut WebUiSettings::default()).is_ok() {
                                this.web.errors.remove(&b);
                            }
                        }
                        cx.notify();
                    }
                    InputEvent::Focus => {}
                },
            ));
            self.web.boxes.insert(b, state);
        }
        let state = self.web.boxes[&b].clone();
        // The placeholder of the current language, and of the password's state.
        let want = (crate::i18n::lang(), placeholder.to_owned());
        if self.web.placeholders.get(&b) != Some(&want) {
            state.update(cx, |s, cx| s.set_placeholder(want.1.clone(), window, cx));
            self.web.placeholders.insert(b, want);
        }
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        if !focused
            && b != WebBox::Pass
            && b != WebBox::DynPass
            && self.web.synced.get(&b) != Some(&value)
        {
            state.update(cx, |s, cx| s.set_value(value.clone(), window, cx));
            self.web.synced.insert(b, value);
            self.web.errors.remove(&b);
        }
        state
    }

    fn web_text(&self, b: WebBox, cx: &Context<Self>) -> String {
        self.web
            .boxes
            .get(&b)
            .map(|s| s.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn commit_web(&mut self, b: WebBox, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &self.web.view else { return };
        let t = self.web_text(b, cx);
        let mut next = view.settings.clone();
        match apply_box(b, &t, &mut next) {
            Err(e) => {
                self.web.errors.insert(b, e);
                cx.notify();
            }
            Ok(()) if b == WebBox::Pass => {
                // Spaces alone are no password (the check above trims them too).
                if t.trim().is_empty() {
                    return;
                }
                if let Some(state) = self.web.boxes.get(&WebBox::Pass) {
                    state.update(cx, |s, cx| s.set_value("", window, cx));
                }
                self.save_web(cx, Some(t), |_| {});
            }
            Ok(()) if b == WebBox::DynPass => {
                // write-only, like the sign-in password: an empty box keeps the saved one
                if t.is_empty() {
                    return;
                }
                if let Some(state) = self.web.boxes.get(&WebBox::DynPass) {
                    state.update(cx, |s, cx| s.set_value("", window, cx));
                }
                self.web.errors.remove(&b);
                self.save_web(cx, None, move |s| *s = next);
            }
            Ok(()) => {
                self.web.errors.remove(&b);
                // What a refused switch asked for may be here now.
                if matches!(b, WebBox::Cert | WebBox::Key) {
                    self.web.refused = None;
                }
                self.save_web(cx, None, move |s| *s = next);
            }
        }
    }

    fn web_headers(
        &mut self,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if self.web.headers.is_none() {
            let state = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(3)
                    .placeholder("X-Example: 1")
            });
            self.web.subs.push(cx.subscribe_in(
                &state,
                window,
                |this, _, ev: &InputEvent, _, cx| match ev {
                    InputEvent::Blur => {
                        let pressed = ui::take_touched();
                        ui::touch(L("Headers", "Заголовки").into());
                        this.commit_web_headers(cx);
                        ui::untouch();
                        if let Some(t) = pressed {
                            ui::touch(t);
                        }
                    }
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ));
            self.web.headers = Some(state);
        }
        let Some(state) = self.web.headers.clone() else {
            unreachable!("the box was just made")
        };
        let focused = state.read(cx).focus_handle(cx).contains_focused(window, cx);
        if !focused && self.web.headers_synced.as_deref() != Some(value) {
            state.update(cx, |s, cx| s.set_value(value.to_owned(), window, cx));
            self.web.headers_synced = Some(value.to_owned());
            self.web.headers_error = None;
        }
        state
    }

    fn commit_web_headers(&mut self, cx: &mut Context<Self>) {
        let t = self
            .web
            .headers
            .as_ref()
            .map(|s| s.read(cx).value().to_string())
            .unwrap_or_default();
        let probe = WebUiSettings {
            custom_headers_enabled: true,
            custom_headers: t.clone(),
            ..WebUiSettings::default()
        };
        if probe.validate().is_err() {
            self.web.headers_error = Some(
                L(
                    "One header a line, such as X-Name: value",
                    "По заголовку в строке, например X-Name: значение",
                )
                .to_owned(),
            );
            cx.notify();
            return;
        }
        self.web.headers_error = None;
        let text = t.trim_end().to_owned();
        self.save_web(cx, None, move |s| s.custom_headers = text);
    }

    /// A switch of the Web UI, with its changed mark against the real default. A switch the
    /// Web UI would refuse (HTTPS without its files, another web UI without its folder) stays
    /// as it is and says in red what is missing, instead of flipping back with an English
    /// toast; the rows under it open to be filled in.
    #[allow(clippy::too_many_arguments)]
    fn web_switch(
        &mut self,
        id: &'static str,
        flag: WebFlag,
        s: &WebUiSettings,
        title: &str,
        hint: &str,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let refused = self
            .web
            .refused
            .as_ref()
            .filter(|(at, _)| *at == id)
            .map(|(_, e)| e.clone());
        let on = *flag(&mut s.clone());
        let default = *flag(&mut WebUiSettings::default());
        ui::switch_row(id, on, title.to_owned(), p, window, cx)
            .hint(hint.to_owned())
            .error(refused)
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(view) = &this.web.view else { return };
                let mut next = view.settings.clone();
                let to = !*flag(&mut next);
                *flag(&mut next) = to;
                match web_precheck(&next) {
                    Some(e) => {
                        this.web.refused = Some((id, e));
                        this.web.opened = Some(id);
                    }
                    None => {
                        this.web.refused = None;
                        if this.web.opened == Some(id) {
                            this.web.opened = None;
                        }
                        this.save_web(cx, None, move |s| *flag(s) = to);
                    }
                }
                cx.notify();
            }))
            .changed(
                on != default,
                cx.listener(move |this, _, _, cx| {
                    this.web.refused = None;
                    this.save_web(cx, None, move |s| *flag(s) = default)
                }),
            )
    }

    /// A box of the Web UI as a row: its hint (or error), the changed mark against the real
    /// default (not for passwords), dimmed and inert under a switch that is off (`parent`).
    #[allow(clippy::too_many_arguments)]
    fn web_field(
        &mut self,
        b: WebBox,
        title: &str,
        hint: String,
        placeholder: &str,
        look: Look,
        parent: Option<bool>,
        s: &WebUiSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let state = self.web_box(b, box_value(b, s), placeholder, window, cx);
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let error = self.web.errors.get(&b).cloned();
        let title: SharedString = title.to_owned().into();
        self.web.titles.insert(b, title.clone());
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
        let d = WebUiSettings::default();
        let secret = matches!(b, WebBox::Pass | WebBox::DynPass);
        let changed = !secret && box_value(b, s) != box_value(b, &d);
        let row = ui::Row::new(SharedString::from(format!("set-web-{b:?}")), title)
            .when(!hint.is_empty(), |r| r.hint(hint))
            .error(error)
            .focus_on_label(focus)
            .control(control)
            .changed(
                changed,
                cx.listener(move |this, _, _, cx| {
                    let d = d.clone();
                    this.save_web(cx, None, move |s| copy_box(b, s, &d))
                }),
            );
        match parent {
            Some(on) => row.sub(on),
            None => row,
        }
    }

    /// Access → Web UI: the server, sign-in, security and dynamic DNS (four groups).
    pub(super) fn webui_groups(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Group> {
        let head = L("Web UI", "Веб-интерфейс");
        let Some(view) = self.web.view.clone() else {
            let row = if self.web.failed {
                self.retry_row(
                    "set-web-retry",
                    L(
                        "Couldn't read the Web UI settings",
                        "Не удалось прочитать настройки веб-интерфейса",
                    ),
                    p,
                    cx,
                    |this, cx| this.load_webui(cx),
                )
            } else {
                Self::loading_row("set-web-loading")
            };
            return vec![ui::Group::new(head).row(row)];
        };
        let s = &view.settings;
        let st = &view.status;
        let d = WebUiSettings::default();
        let air = self.air_on(cx);

        // ---- the server -------------------------------------------------------------------------
        let enable = self
            .web_switch(
                "set-web-on",
                |s| &mut s.enabled,
                s,
                L("Turn on the Web UI", "Включить веб-интерфейс"),
                &ui::and_air(
                    air,
                    L(
                        "The same page and WebAPI as qBittorrent's.",
                        "Та\u{a0}же страница и\u{a0}тот\u{a0}же WebAPI, что у\u{a0}qBittorrent",
                    ),
                    L(
                        "Torrents seeded through the VPN are listed too, and their rules still apply.",
                        "Раздачи через VPN тоже видны, и\u{a0}их правила действуют",
                    ),
                ),
                p,
                window,
                cx,
            )
            .keywords("webui web ui webapi qbittorrent vuetorrent sonarr radarr remote удалённый")
            .help(Term::WebUi);

        let (state_text, state_error) = if !s.enabled {
            (
                L(
                    "Off.",
                    "Выключен",
                )
                .to_owned(),
                None,
            )
        } else if let (Some(e), false) = (&st.error, st.listening.is_empty()) {
            let e = crate::present::engine_text(e);
            (
                L("Works with the old certificate.", "Работает со\u{a0}старым сертификатом.")
                    .to_owned(),
                Some(tr(
                    format!("The new one is not in use: {e}"),
                    format!("Новый не\u{a0}используется: {e}"),
                )),
            )
        } else if let Some(e) = &st.error {
            let e = crate::present::engine_text(e);
            (
                L("Not running.", "Не работает.").to_owned(),
                Some(tr(format!("Not running: {e}"), format!("Не работает: {e}"))),
            )
        } else if st.listening.is_empty() {
            (L("Starting…", "Запускается…").to_owned(), None)
        } else {
            let list = st
                .listening
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            (
                tr(
                    format!("Listening on {list}. Address: {}", view.url),
                    format!("Слушает {list}. Адрес: {}", view.url),
                ),
                None,
            )
        };
        let url = view.url.clone();
        // Nothing answers at the address while it is off or not listening yet.
        let can_open = s.enabled && !st.listening.is_empty();
        let mut open = ui::button_if(
            "set-web-open",
            Some("external-link"),
            L("Open Web UI", "Открыть веб-интерфейс"),
            can_open,
            p,
        );
        if can_open {
            open = open.on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)));
        }

        // What to watch out for, under the state.
        let air_pick = view
            .addresses
            .iter()
            .any(|a| a.air && a.address == s.address);
        let mut warnings: Vec<&str> = Vec::new();
        if view.plain_on_network {
            warnings.push(L(
                "It listens on the network without HTTPS: the password and the session cookie travel in plain text. Turn on HTTPS, or choose 127.0.0.1 to keep it on this computer.",
                "Он слушает сеть без HTTPS: пароль и cookie сеанса передаются открытым текстом. Включите HTTPS или выберите 127.0.0.1, чтобы он был доступен только с этого компьютера.",
            ));
        }
        if air_pick {
            warnings.push(L(
                "This is the VPN's adapter: the Web UI would answer through the VPN. Choose another address unless you really want this.",
                "Это адаптер VPN: веб-интерфейс будет отвечать через VPN. Выберите другой адрес, если это не нужно специально.",
            ));
        }
        if s.enabled && (s.bypass_local_auth || s.bypass_whitelist_enabled) {
            warnings.push(L(
                "Sign-in is skipped for some clients: every program there gets full control without a password. The skip works only when the address is an IP, localhost or a server domain written out in full (not a * pattern), so a web page cannot use it by pointing its own name at this computer.",
                "Для части клиентов вход не нужен: любая программа оттуда получает полный доступ без пароля. Обход действует, только если адрес\u{a0}— IP, localhost или домен сервера, записанный полностью (не шаблон с *), поэтому чужая веб-страница не сможет им воспользоваться, направив своё имя на этот компьютер.",
            ));
        }
        if s.enabled && !view.has_password && !s.bypass_local_auth && !s.bypass_whitelist_enabled {
            warnings.push(L(
                "No password yet: nobody can sign in until you set one below.",
                "Пароль не задан: войти никто не сможет, пока вы не зададите его ниже.",
            ));
        }
        let warn_color = ui::warn_color(p);
        let mut warn_list = div().flex().flex_col().gap(px(6.));
        for w in &warnings {
            warn_list = warn_list.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(7.))
                    .child(div().pt(px(2.)).child(theme::svg_icon(
                        "triangle-alert",
                        16.,
                        warn_color,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_w(px(36. * f32::from(theme::fs(12.))))
                            .text_size(theme::fs(12.))
                            .line_height(theme::fs(16.8))
                            .text_color(warn_color)
                            .child(w.to_string()),
                    ),
            );
        }
        let status = ui::Row::new("set-web-state", L("Status", "Состояние"))
            .hint(state_text)
            .error(state_error)
            .keywords("listening address url адрес")
            .control(open)
            .when(!warnings.is_empty(), |r| r.below(warn_list));

        let mut choices: Vec<String> = view
            .addresses
            .iter()
            .map(|a| {
                if a.address == "*" {
                    if air {
                        L("All addresses except the VPN's", "Все адреса, кроме VPN").to_owned()
                    } else {
                        L("All addresses", "Все адреса").to_owned()
                    }
                } else if a.air {
                    format!("{} · {} · VPN", a.address, a.adapter)
                } else if a.adapter.is_empty() {
                    a.address.clone()
                } else {
                    format!("{} · {}", a.address, a.adapter)
                }
            })
            .collect();
        let mut values: Vec<String> = view.addresses.iter().map(|a| a.address.clone()).collect();
        if !values.contains(&s.address) {
            values.push(s.address.clone());
            choices.push(s.address.clone());
        }
        let chosen = values.iter().position(|v| *v == s.address).unwrap_or(0);
        let pick: OnPick<Self> = Rc::new(move |this: &mut Self, i, _, cx| {
            let Some(v) = values.get(i).cloned() else {
                return;
            };
            this.save_web(cx, None, move |s| s.address = v);
        });
        let open_menu = self.menus.open == Some("set-web-addr");
        let address_list = select(
            "set-web-addr",
            &choices,
            chosen,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            pick,
            open_menu,
        );
        let d_addr = d.address.clone();
        let address = ui::Row::new("set-web-addr-row", L("Listen on", "Слушать адрес"))
            .hint(L(
                "127.0.0.1: this computer only.",
                "127.0.0.1\u{a0}— только этот компьютер",
            ))
            .keywords("address interface адрес интерфейс")
            .control(address_list)
            .changed(
                s.address != d.address,
                cx.listener(move |this, _, _, cx| {
                    let a = d_addr.clone();
                    this.save_web(cx, None, move |s| s.address = a)
                }),
            );
        let port = self.web_field(
            WebBox::Port,
            L("Web UI port", "Порт веб-интерфейса"),
            L(
                "From 1024 to 65535; 8080 in qBittorrent.",
                "От 1024 до 65535; в\u{a0}qBittorrent\u{a0}— 8080",
            )
            .to_owned(),
            "8080",
            Look::Num(""),
            None,
            s,
            p,
            window,
            cx,
        );
        let upnp = self.web_switch(
            "set-web-upnp",
            |s| &mut s.upnp,
            s,
            L(
                "Forward the port on the router",
                "Пробрасывать порт на роутере",
            ),
            &ui::and_air(
                air,
                L(
                    "UPnP / NAT-PMP, while port forwarding is on in Network.",
                    "UPnP / NAT-PMP, пока проброс портов включён в\u{a0}разделе «Сеть»",
                ),
                L("Never through the VPN's adapter.", "Никогда через адаптер VPN"),
            ),
            p,
            window,
            cx,
        )
        .help(Term::Upnp);
        let https = self
            .web_switch(
                "set-web-https",
                |s| &mut s.https,
                s,
                L("Use HTTPS", "Использовать HTTPS"),
                L(
                    "A certificate and its key in PEM files (for example from Let's Encrypt).",
                    "Сертификат и ключ в\u{a0}файлах PEM (например, от Let's Encrypt)",
                ),
                p,
                window,
                cx,
            )
            .keywords("https tls ssl certificate сертификат")
            .help(Term::Https);
        let https_open = s.https || self.web.opened == Some("set-web-https");
        let cert = self.web_field(
            WebBox::Cert,
            L("Certificate", "Сертификат"),
            L(
                "Path to the .pem or .crt file.",
                "Путь к\u{a0}файлу .pem или .crt",
            )
            .to_owned(),
            "C:\\certs\\fullchain.pem",
            Look::Text(300.),
            Some(https_open),
            s,
            p,
            window,
            cx,
        );
        let key = self.web_field(
            WebBox::Key,
            L("Key", "Ключ"),
            L(
                "Path to the private key file.",
                "Путь к\u{a0}файлу закрытого ключа",
            )
            .to_owned(),
            "C:\\certs\\privkey.pem",
            Look::Text(300.),
            Some(https_open),
            s,
            p,
            window,
            cx,
        );
        let server = ui::Group::new(head)
            .icon("globe")
            .about(L(
                "Control BoltTorrent from a browser, a phone or programs made for qBittorrent: VueTorrent, Sonarr, Radarr",
                "Управление BoltTorrent из браузера, с телефона и из программ для qBittorrent: VueTorrent, Sonarr, Radarr",
            ))
            .row(enable)
            .row(status)
            .row(address)
            .row(port)
            .rows([https, cert, key])
            .rows([upnp]);

        // ---- sign-in ------------------------------------------------------------------------------
        let user = self.web_field(
            WebBox::User,
            L("User name", "Имя пользователя"),
            L("At least 3 characters.", "Не короче 3 символов").to_owned(),
            "admin",
            Look::Text(180.),
            None,
            s,
            p,
            window,
            cx,
        );
        let pass = self.web_field(
            WebBox::Pass,
            L("Password", "Пароль"),
            if view.has_password {
                L(
                    "Set. Type a new one to change it; only its hash is kept.",
                    "Задан. Введите новый, чтобы сменить; хранится только его хеш",
                )
                .to_owned()
            } else {
                L(
                    "At least 6 characters; only its hash is kept.",
                    "Не короче 6 символов; хранится только его хеш",
                )
                .to_owned()
            },
            if view.has_password {
                "••••••"
            } else {
                ""
            },
            Look::Text(180.),
            None,
            s,
            p,
            window,
            cx,
        );
        let local = self.web_switch(
            "set-web-local",
            |s| &mut s.bypass_local_auth,
            s,
            L(
                "No sign-in for this computer",
                "Без входа с\u{a0}этого компьютера",
            ),
            L(
                "Requests from 127.0.0.1 skip the password. Any program on this computer gets full control.",
                "Запросы с\u{a0}127.0.0.1 обходятся без пароля. Полный доступ получит любая программа на этом компьютере",
            ),
            p,
            window,
            cx,
        );
        let wl = self.web_switch(
            "set-web-wl",
            |s| &mut s.bypass_whitelist_enabled,
            s,
            L(
                "No sign-in for these subnets",
                "Без входа из этих подсетей",
            ),
            L(
                "For example your home network. Behind a reverse proxy, only its trusted list decides who the client is.",
                "Например, домашняя сеть. За обратным прокси клиента определяет только список доверенных прокси",
            ),
            p,
            window,
            cx,
        );
        let wl_row = self.web_field(
            WebBox::Whitelist,
            L("Subnets", "Подсети"),
            L("Separated by commas.", "Через запятую").to_owned(),
            "192.168.1.0/24",
            Look::Text(240.),
            Some(s.bypass_whitelist_enabled),
            s,
            p,
            window,
            cx,
        );
        let fails = self.web_field(
            WebBox::MaxFail,
            L(
                "Ban after failed sign-ins",
                "Блокировать после неудачных входов",
            ),
            L(
                "How many wrong passwords in a row ban the address. 0: never.",
                "Сколько неверных паролей подряд блокируют адрес. 0\u{a0}— никогда",
            )
            .to_owned(),
            "5",
            Look::Num(""),
            None,
            s,
            p,
            window,
            cx,
        );
        let ban = self.web_field(
            WebBox::BanSecs,
            L("Ban for", "Блокировать на"),
            L("3600 s is an hour.", "3600 с\u{a0}— это час").to_owned(),
            "3600",
            Look::Num(L("s", "с")),
            Some(s.max_auth_fail > 0),
            s,
            p,
            window,
            cx,
        );
        let timeout = self.web_field(
            WebBox::Timeout,
            L("Session timeout", "Время сеанса"),
            L(
                "An idle session ends after this. 0: never.",
                "Неактивный сеанс завершится через это время. 0\u{a0}— никогда",
            )
            .to_owned(),
            "3600",
            Look::Num(L("s", "с")),
            None,
            s,
            p,
            window,
            cx,
        );
        let sessions = self.web_field(
            WebBox::Sessions,
            L("Sessions at most", "Сеансов не больше"),
            L(
                "The least recently used one ends first. 0: no limit.",
                "Первым завершается давно не использованный. 0\u{a0}— без предела",
            )
            .to_owned(),
            "15",
            Look::Num(""),
            None,
            s,
            p,
            window,
            cx,
        );
        let sign_in = ui::Group::new(L("Sign-in", "Вход"))
            .icon("key-round")
            .about(L(
                "Who signs in to the web UI and how",
                "Кто и как входит в веб-интерфейс",
            ))
            .row(user)
            .row(pass)
            .row(local)
            .rows([wl, wl_row, fails, ban, timeout, sessions]);

        // ---- security -------------------------------------------------------------------------------
        let click = self.web_switch(
            "set-web-click",
            |s| &mut s.clickjacking,
            s,
            L("Block framing by other sites", "Защита от встраивания в\u{a0}чужие сайты"),
            L(
                "Other sites can't show the Web UI in a frame.",
                "Другие сайты не смогут показать веб-интерфейс во фрейме",
            ),
            p,
            window,
            cx,
        )
        .help(Term::Clickjacking);
        let csrf = self.web_switch(
            "set-web-csrf",
            |s| &mut s.csrf,
            s,
            L(
                "Cross-site request protection (CSRF)",
                "Защита от межсайтовых запросов (CSRF)",
            ),
            L(
                "A page on another site can't send commands through your browser.",
                "Страница другого сайта не сможет отправлять команды через ваш браузер",
            ),
            p,
            window,
            cx,
        )
        .help(Term::Csrf);
        let secure = self.web_switch(
            "set-web-secure",
            |s| &mut s.secure_cookie,
            s,
            L("Secure cookie over HTTPS", "Защищённый cookie при HTTPS"),
            L(
                "The session cookie is never sent over plain HTTP.",
                "Cookie сеанса никогда не уходит по обычному HTTP",
            ),
            p,
            window,
            cx,
        );
        let host = self.web_switch(
            "set-web-host",
            |s| &mut s.host_validation,
            s,
            L("Check the Host header", "Проверять заголовок Host"),
            L(
                "Only this computer's address and the server domains below are answered.",
                "Ответ идёт только на адрес этого компьютера и на домены ниже",
            ),
            p,
            window,
            cx,
        )
        .help(Term::HostHeader);
        let domains = self.web_field(
            WebBox::Domains,
            L("Server domains", "Домены сервера"),
            L(
                "Separated by “;”, with * as a wildcard; the whole name must match.",
                "Через «;», *\u{a0}— любые символы; имя должно совпасть целиком",
            )
            .to_owned(),
            "*",
            Look::Text(240.),
            Some(s.host_validation),
            s,
            p,
            window,
            cx,
        );
        let headers_t = self.web_switch(
            "set-web-headers",
            |s| &mut s.custom_headers_enabled,
            s,
            L("Add HTTP headers", "Добавлять заголовки HTTP"),
            L("Sent with every answer.", "Отправляются с\u{a0}каждым ответом"),
            p,
            window,
            cx,
        );
        let headers_on = s.custom_headers_enabled;
        let headers_state = self.web_headers(&s.custom_headers, window, cx);
        let headers_focused = headers_state
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx);
        let headers = ui::Row::new("set-web-headers-list", L("Headers", "Заголовки"))
            .hint(L(
                "One Name: value a line. Saved when you leave the box.",
                "По «Имя: значение» в\u{a0}строке. Сохраняется, когда уходите из поля",
            ))
            .error(self.web.headers_error.clone())
            .keywords("http headers заголовки")
            .wide()
            .sub(headers_on)
            .control(
                ui::text_area(headers_focused, self.web.headers_error.is_some(), p).child(
                    Textarea::new(&headers_state)
                        .appearance(false)
                        .bordered(false)
                        .disabled(!headers_on)
                        .font_family(theme::font_mono())
                        .text_size(theme::fs(12.))
                        .line_height(theme::fs(18.))
                        .h(px(3. * f32::from(theme::fs(18.)) + 8.)),
                ),
            )
            .changed(
                s.custom_headers != d.custom_headers,
                cx.listener(|this, _, _, cx| this.save_web(cx, None, |s| s.custom_headers.clear())),
            );
        let proxy = self.web_switch(
            "set-web-proxy",
            |s| &mut s.reverse_proxy,
            s,
            L("Behind a reverse proxy", "За обратным прокси"),
            L(
                "The client's address is taken from X-Forwarded-For, but only from the proxies listed below.",
                "Адрес клиента берётся из X-Forwarded-For, но только от прокси из списка ниже",
            ),
            p,
            window,
            cx,
        )
        .keywords("reverse proxy nginx x-forwarded-for прокси")
        .help(Term::ReverseProxy);
        let proxies = self.web_field(
            WebBox::Proxies,
            L("Trusted proxies", "Доверенные прокси"),
            L(
                "Addresses or subnets, separated by commas.",
                "Адреса или подсети через запятую",
            )
            .to_owned(),
            "10.0.0.5",
            Look::Text(240.),
            Some(s.reverse_proxy),
            s,
            p,
            window,
            cx,
        );
        let alt = self
            .web_switch(
                "set-web-alt",
                |s| &mut s.alt_webui_enabled,
                s,
                L("Alternative Web UI", "Другой веб-интерфейс"),
                L(
                    "A folder with a qBittorrent web UI such as VueTorrent; it is served instead of BoltTorrent's own page.",
                    "Папка с\u{a0}веб-интерфейсом для qBittorrent, например VueTorrent; он открывается вместо страницы BoltTorrent",
                ),
                p,
                window,
                cx,
            )
            .keywords("vuetorrent alternative webui");
        let alt_open = s.alt_webui_enabled || self.web.opened == Some("set-web-alt");
        let alt_path = self
            .folder_row(
                "set-web-altpath",
                L("Folder", "Папка"),
                (!s.alt_webui_path.trim().is_empty()).then(|| s.alt_webui_path.clone()),
                L(
                    "The folder that holds public\\ (and private\\).",
                    "Папка, в\u{a0}которой лежит public\\ (и private\\)",
                ),
                None,
                Rc::new(|this, f, cx| {
                    // What a refused switch asked for may be here now.
                    this.web.refused = None;
                    this.save_web(cx, None, move |s| s.alt_webui_path = f.unwrap_or_default())
                }),
                p,
                cx,
            )
            .sub(alt_open);
        let security = ui::Group::new(L("Security", "Безопасность"))
            .icon("shield-half")
            .about(L(
                "Guards the web UI against other pages and requests. Usually left alone",
                "Защита веб-интерфейса от чужих страниц и запросов. Обычно не трогают",
            ))
            .rows([
                    click, csrf, secure, host, domains, headers_t, headers, proxy, proxies, alt,
                    alt_path,
                ]);

        // ---- dynamic DNS ------------------------------------------------------------------------------
        let dyn_on = s.dyndns_enabled;
        let dyn_t = self
            .web_switch(
                "set-web-dyn",
                |s| &mut s.dyndns_enabled,
                s,
                L("Update a dynamic DNS name", "Обновлять динамическое DNS-имя"),
                &ui::and_air(
                    air,
                    L(
                        "Every 30 minutes the public address is checked and sent when it changed.",
                        "Раз в\u{a0}30 минут проверяется внешний адрес и отправляется, если сменился",
                    ),
                    L("Never through the VPN's adapter.", "Никогда через адаптер VPN"),
                ),
                p,
                window,
                cx,
            )
            .keywords("dyndns no-ip ddns")
            .help(Term::DynDns);
        let services = vec!["DynDNS".to_owned(), "No-IP".to_owned()];
        let chosen_service = usize::from(s.dyndns_service == DynDnsService::NoIp);
        let pick_service: OnPick<Self> = Rc::new(|this: &mut Self, i, _, cx| {
            let svc = if i == 1 {
                DynDnsService::NoIp
            } else {
                DynDnsService::DynDns
            };
            this.save_web(cx, None, move |s| s.dyndns_service = svc);
        });
        let dyn_open = self.menus.open == Some("set-web-dynsvc");
        let service_list = select(
            "set-web-dynsvc",
            &services,
            chosen_service,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            pick_service,
            dyn_open,
        );
        let mut service = ui::Row::new("set-web-dynsvc-row", L("Service", "Сервис"))
            .keywords("dyndns no-ip")
            .sub(dyn_on)
            .control(service_list)
            .changed(
                s.dyndns_service != d.dyndns_service,
                cx.listener(move |this, _, _, cx| {
                    this.save_web(cx, None, move |s| {
                        s.dyndns_service = DynDnsService::default()
                    })
                }),
            );
        service = if let Some(e) = &st.dyndns_error {
            service
                .hint(L("Where the name is kept.", "Где хранится имя"))
                .error(Some(tr(
                    format!("Last update failed: {e}"),
                    format!("Последнее обновление не удалось: {e}"),
                )))
        } else if let Some(ip) = &st.dyndns_ip {
            service.hint(tr(
                format!("Points to {ip}."),
                format!("Указывает на {ip}."),
            ))
        } else {
            service.hint(L(
                "Updates while the Web UI is on.",
                "Обновляется, пока веб-интерфейс включён.",
            ))
        };
        let dyn_domain = self.web_field(
            WebBox::DynDomain,
            L("Domain name", "Доменное имя"),
            String::new(),
            "changeme.dyndns.org",
            Look::Text(240.),
            Some(dyn_on),
            s,
            p,
            window,
            cx,
        );
        let dyn_user = self.web_field(
            WebBox::DynUser,
            L("User name at the service", "Имя у\u{a0}сервиса"),
            String::new(),
            "",
            Look::Text(180.),
            Some(dyn_on),
            s,
            p,
            window,
            cx,
        );
        let dyn_pass = self.web_field(
            WebBox::DynPass,
            L("Password at the service", "Пароль у\u{a0}сервиса"),
            if view.has_dyndns_password {
                L(
                    "Set. Kept encrypted for your Windows user; type a new one to change it.",
                    "Задан. Хранится зашифрованным для вашей учётной записи Windows; введите новый, чтобы сменить",
                )
                .to_owned()
            } else {
                L(
                    "The service needs it as it is, so it is kept, encrypted for your Windows user.",
                    "Сервису он нужен как есть, поэтому он хранится\u{a0}— зашифрованным для вашей учётной записи Windows",
                )
                .to_owned()
            },
            if view.has_dyndns_password { "••••••" } else { "" },
            Look::Text(180.),
            Some(dyn_on),
            s,
            p,
            window,
            cx,
        );
        let dyndns = ui::Group::new(L("Dynamic DNS", "Динамический DNS"))
            .icon("at-sign")
            .about(L(
                "A name that stays when your home IP changes",
                "Постоянное имя для меняющегося домашнего IP",
            ))
            .row(dyn_t)
            .rows([service, dyn_domain, dyn_user, dyn_pass]);

        vec![server, sign_in, security, dyndns]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_that_needs_a_field_says_so() {
        let mut s = WebUiSettings {
            enabled: true,
            https: true,
            ..WebUiSettings::default()
        };
        assert!(web_precheck(&s).is_some(), "HTTPS without its files");
        s.cert_path = "C:\\c.pem".into();
        s.key_path = "C:\\k.pem".into();
        assert!(web_precheck(&s).is_none());
        s.alt_webui_enabled = true;
        assert!(
            web_precheck(&s).is_some(),
            "another web UI without its folder"
        );
        s.enabled = false;
        assert!(
            web_precheck(&s).is_none(),
            "nothing is checked while it is off"
        );
    }

    #[test]
    fn reset_puts_the_default_of_one_box_back_and_never_a_password() {
        let d = WebUiSettings::default();
        let mut s = WebUiSettings {
            port: 9090,
            max_sessions: 3,
            dyndns_password: "secret".into(),
            ..WebUiSettings::default()
        };
        copy_box(WebBox::Port, &mut s, &d);
        assert_eq!(s.port, d.port);
        assert_eq!(s.max_sessions, 3);
        copy_box(WebBox::DynPass, &mut s, &d);
        assert_eq!(s.dyndns_password, "secret");
    }
}
