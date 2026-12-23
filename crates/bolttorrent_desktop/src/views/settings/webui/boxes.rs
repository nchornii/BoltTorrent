//! The text boxes of the Web UI: what each holds, how it is checked and saved.

use super::*;

/// The one-line boxes of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::views::settings) enum WebBox {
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

/// What the Web UI would refuse in `s` because a switch needs a field below it, in the
/// reader's words (the service says it in English, as an error).
pub(super) fn web_precheck(s: &WebUiSettings) -> Option<String> {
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
        if !std::path::Path::new(dir).is_dir() {
            return Some(Lf!("Folder not found: {dir}", "Папка не найдена: {dir}"));
        }
    }
    None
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

impl Record for WebBox {
    type Settings = WebUiSettings;
    type View = WebUiView;
    const ID: &'static str = "set-web-";

    fn form(v: &SettingsView) -> &Form<Self> {
        &v.web.form
    }
    fn form_mut(v: &mut SettingsView) -> &mut Form<Self> {
        &mut v.web.form
    }
    fn settings(view: &mut WebUiView) -> &mut WebUiSettings {
        &mut view.settings
    }
    fn installed() -> WebUiSettings {
        WebUiSettings::default()
    }
    fn read(b: &dyn Backend) -> Call<WebUiView> {
        b.webui()
    }
    fn write(b: &dyn Backend, s: WebUiSettings, password: Option<String>) -> Call<()> {
        b.set_webui(s, password)
    }
    fn not_saved() -> &'static str {
        L("Couldn't save the Web UI settings", "Не удалось сохранить настройки веб-интерфейса")
    }

    fn value(self, s: &WebUiSettings) -> String {
        match self {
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

    fn apply(self, t: &str, s: &mut WebUiSettings) -> Result<(), String> {
        let t = t.trim();
        match self {
            WebBox::Port => s.port = number(t, 1024, 65535)?,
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

    fn masked(self) -> bool {
        matches!(self, WebBox::Pass | WebBox::DynPass)
    }
    fn taken(
        self,
        v: &mut SettingsView,
        t: &str,
        next: &WebUiSettings,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> bool {
        // What a refused switch asked for may be here now.
        if matches!(self, WebBox::Cert | WebBox::Key) {
            v.web.refused = None;
        }
        if !self.masked() {
            return false;
        }
        // Written only: an empty box keeps the saved password. Spaces alone are no password to sign in
        // with (the check trims them too).
        let empty = if self == WebBox::Pass { t.trim().is_empty() } else { t.is_empty() };
        if empty {
            return true;
        }
        if let Some(state) = v.web.form.boxes.get(&self) {
            state.update(cx, |s, cx| s.set_value("", window, cx));
        }
        if self == WebBox::Pass {
            v.save_web(cx, Some(t.to_owned()), |_| {});
        } else {
            v.web.form.errors.remove(&self);
            let next = next.clone();
            v.save_web(cx, None, move |s| *s = next);
        }
        true
    }
    /// The DynDNS password alone has nothing to put back.
    fn undoable(old: &WebUiSettings, new: &WebUiSettings) -> bool {
        let mut probe = old.clone();
        probe.dyndns_password = new.dyndns_password.clone();
        probe != *new
    }
}

impl SettingsView {
    pub(in crate::views::settings) fn load_webui(&mut self, cx: &mut Context<Self>) {
        self.load::<WebBox>(cx);
    }

    /// Saves the Web UI's settings with one change, and a new password.
    pub(in crate::views::settings) fn save_web(
        &mut self,
        cx: &mut Context<Self>,
        password: Option<String>,
        edit: impl FnOnce(&mut WebUiSettings),
    ) {
        self.save::<WebBox>(cx, password, edit);
    }

    pub(super) fn web_headers(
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
            self.web._headers_sub = Some(cx.subscribe_in(
                &state,
                window,
                |this, _, ev: &InputEvent, _, cx| match ev {
                    InputEvent::Blur => {
                        ui::box_left(Some(L("Headers", "Заголовки").into()), || this.commit_web_headers(cx));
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

    /// Brings a box of the page into sight and puts the caret in it.
    pub(super) fn web_focus(&mut self, b: WebBox, window: &mut Window, cx: &mut Context<Self>) {
        self.jump_next = Some(format!("set-web-{b:?}").into());
        if let Some(state) = self.web.form.boxes.get(&b).cloned() {
            state.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }
}
