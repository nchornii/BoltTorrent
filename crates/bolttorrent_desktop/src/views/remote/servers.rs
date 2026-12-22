//! The saved servers and the form of one: address, name, how to sign in. What did not work is
//! said here with what to do, and a certificate this computer cannot confirm is shown for the
//! person to decide about: nothing is sent to the server before that.

use chrono::Datelike as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{RemoteAuth, RemoteCert, RemoteEdit, RemoteFault, RemoteServer, RemoteWay, remote_url,
        remote_way},
    format,
    i18n::{L, Lang, lang},
    model::ToastTone,
    motion,
    prefs::Look,
    theme::{self, KeyStop as _, Palette},
    views::{
        classic::ui::quoted,
        details::ui as dt,
        dialogs::{Btn, Size, btn, check, field, focus_later, input_frame, svg_btn},
        session_ctl::{Confirm, ask},
    },
};

use super::{
    RemoteScreen, panel,
    words::{self, said},
};

/// The form of a server: what the text boxes do not hold.
#[derive(Default)]
pub struct Form {
    /// The saved one it is of; None: a new one.
    pub id: Option<String>,
    auth: RemoteAuth,
    remember: bool,
    /// As it was saved: its password may stay unasked while address and name are the same.
    saved: Option<RemoteServer>,
    /// The certificate the person is asked about.
    pub cert: Option<Box<RemoteCert>>,
    fault: Option<RemoteFault>,
    /// The boxes as they were when the words above were said; other text makes them stale.
    seen: [String; 4],
    /// To be done once a window is at hand: another server's form (None: an empty one), the
    /// typed password taken out, the search box emptied, the focus moved to the form.
    pub wants: Option<Option<RemoteServer>>,
    clear_secret: bool,
    pub clear_query: bool,
    focus: bool,
    /// Enter in the form of the open server: back to its torrents.
    wants_list: bool,
}

impl Form {
    /// Takes back what was said about the last try.
    pub fn forget_words(&mut self) {
        self.fault = None;
        self.cert = None;
    }

    /// The server let us in as the form says.
    pub fn entered(&mut self, s: &RemoteServer) {
        self.forget_words();
        self.id = Some(s.id.clone());
        self.saved = Some(s.clone());
        self.clear_secret = true;
    }

    pub fn failed(&mut self, f: RemoteFault) {
        self.focus = true;
        match f {
            RemoteFault::Certificate(c) => {
                self.cert = Some(c);
                self.fault = None;
            }
            f => {
                // The wrong password is taken out of the way of the right one.
                self.clear_secret = matches!(f, RemoteFault::WrongLogin | RemoteFault::WrongKey);
                self.fault = Some(f);
            }
        }
    }
}

/// An address as typed, with the scheme it needs: a home address answers over http, one in the
/// internet is tried over https.
pub fn complete(typed: &str) -> String {
    let t = typed.trim();
    if t.is_empty() || t.contains("://") {
        return t.to_owned();
    }
    let plain = format!("http://{t}");
    if remote_url(&plain).is_err() {
        return t.to_owned();
    }
    match remote_way(&plain) {
        RemoteWay::PlainInternet => format!("https://{t}"),
        RemoteWay::PlainLocal | RemoteWay::Safe => plain,
    }
}

/// The name the person gave a server; empty for one called after its address, so that it goes on
/// being called so when the address is changed.
fn given_name(s: &RemoteServer) -> String {
    let host = remote_url(&s.url).ok().and_then(|u| u.host_str().map(str::to_owned));
    if host.as_ref() == Some(&s.name) { String::new() } else { s.name.clone() }
}

impl RemoteScreen {
    /// What the form could not do without a window.
    pub(super) fn form_wishes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(of) = self.form.wants.take() {
            let (cert, fault, focus) = (self.form.cert.take(), self.form.fault.take(), self.form.focus);
            self.load_form(of.as_ref(), window, cx);
            (self.form.cert, self.form.fault, self.form.focus) = (cert, fault, focus);
        }
        if std::mem::take(&mut self.form.wants_list) {
            self.show_torrents(window, cx);
        }
        let Some(b) = &self.boxes else { return };
        let (secret, query) = (b.secret.clone(), b.query.clone());
        if std::mem::take(&mut self.form.clear_secret) {
            secret.update(cx, |s, cx| s.set_value("", window, cx));
            self.form.seen = self.typed(cx);
        }
        if std::mem::take(&mut self.form.clear_query) {
            query.update(cx, |s, cx| s.set_value("", window, cx));
        }
        if std::mem::take(&mut self.form.focus) && self.place == super::Place::Servers {
            self.focus_form(window, cx);
        }
    }

    fn typed(&self, cx: &App) -> [String; 4] {
        self.boxes
            .as_ref()
            .map(|b| [&b.url, &b.name, &b.user, &b.secret].map(|s| s.read(cx).value().to_string()))
            .unwrap_or_default()
    }

    /// A box of the form changed: what was said about the last try is about other words.
    pub(super) fn form_changed(&mut self, cx: &mut Context<Self>) {
        let now = self.typed(cx);
        if now != self.form.seen {
            self.form.seen = now;
            if self.connecting.is_none() {
                self.form.forget_words();
            }
            cx.notify();
        }
    }

    /// Fills the form with a saved server, or empties it for a new one.
    pub(super) fn load_form(&mut self, s: Option<&RemoteServer>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &self.boxes else { return };
        let name = s.map(given_name).unwrap_or_default();
        let set = |state: &Entity<InputState>, text: String, window: &mut Window, cx: &mut Context<Self>| {
            state.update(cx, |st, cx| st.set_value(text, window, cx));
        };
        let (url, user) = s.map(|s| (s.url.clone(), s.username.clone())).unwrap_or_default();
        set(&b.url, url, window, cx);
        set(&b.name, name, window, cx);
        set(&b.user, user, window, cx);
        set(&b.secret, String::new(), window, cx);
        self.form = Form {
            id: s.map(|s| s.id.clone()),
            auth: s.map(|s| s.auth).unwrap_or_default(),
            remember: s.is_none_or(|s| s.has_secret),
            saved: s.cloned(),
            seen: self.typed(cx),
            clear_query: self.form.clear_query,
            ..Default::default()
        };
        cx.notify();
    }

    /// The focus goes to the first box that is still to be filled.
    pub(super) fn focus_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &self.boxes else { return };
        if self.form.cert.is_some() {
            return focus_later(self.focus.handle.clone(), window, cx);
        }
        let empty = |s: &Entity<InputState>| s.read(cx).value().is_empty();
        // The password that is saved is the one that did not fit.
        let wrong = matches!(
            self.form.fault,
            Some(RemoteFault::WrongLogin | RemoteFault::WrongKey | RemoteFault::SavedSecret)
        );
        let to = if empty(&b.url) {
            &b.url
        } else if wrong {
            &b.secret
        } else if self.form.auth == RemoteAuth::Password && empty(&b.user) && !self.secret_saved(cx) {
            &b.user
        } else if !self.secret_saved(cx) {
            &b.secret
        } else {
            &b.url
        };
        let h = to.read(cx).focus_handle(cx);
        focus_later(h, window, cx);
    }

    /// The saved password serves what is in the boxes.
    fn secret_saved(&self, cx: &App) -> bool {
        let Some(b) = &self.boxes else { return false };
        self.form.saved.as_ref().is_some_and(|s| {
            s.has_secret
                && s.auth == self.form.auth
                && s.url == b.url.read(cx).value().trim()
                && s.username == b.user.read(cx).value().trim()
        })
    }

    /// The form is of the server we are signed in to, with nothing changed in it.
    fn form_is_open(&self, cx: &App) -> bool {
        let (Some(b), Some(s)) = (&self.boxes, &self.form.saved) else { return false };
        self.view.is_some()
            && self.api.connected().is_some_and(|o| o.id == s.id)
            && self.form.id.as_ref() == Some(&s.id)
            && self.form.auth == s.auth
            && self.form.remember == s.has_secret
            && b.url.read(cx).value().trim() == s.url
            && b.name.read(cx).value().trim() == given_name(s)
            && b.user.read(cx).value().trim() == s.username
            && b.secret.read(cx).value().is_empty()
    }

    fn form_edit(&self, cx: &App) -> Option<RemoteEdit> {
        let b = self.boxes.as_ref()?;
        let text = |s: &Entity<InputState>| s.read(cx).value().to_string();
        let secret = text(&b.secret);
        let key = self.form.auth == RemoteAuth::Key;
        Some(RemoteEdit {
            id: self.form.id.clone(),
            name: text(&b.name).trim().to_owned(),
            url: complete(&text(&b.url)),
            username: if key { String::new() } else { text(&b.user).trim().to_owned() },
            auth: self.form.auth,
            // A key is often copied with a space or a line end.
            secret: Some(if key { secret.trim().to_owned() } else { secret }).filter(|s| !s.is_empty()),
            remember: self.form.remember,
        })
    }

    /// «Connect», Enter in a box, or the person's yes to a certificate.
    pub(super) fn submit_form(&mut self, accept: Option<String>, cx: &mut Context<Self>) {
        if self.connecting.is_some() || (self.form.cert.is_some() && accept.is_none()) {
            return;
        }
        if accept.is_none() && self.form_is_open(cx) {
            self.form.wants_list = true;
            return cx.notify();
        }
        if let Some(edit) = self.form_edit(cx) {
            self.connect(edit, accept, true, cx);
        }
    }

    /// «Save»: the server is kept as it is typed, without a try to connect.
    fn save_form(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.form_edit(cx) else { return };
        let call = self.api.save(edit);
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let got = call.await;
            let _ = this.update(cx, |this, cx| {
                match got {
                    Ok(s) => {
                        this.read_servers(cx);
                        this.held.remove(&s.id);
                        let text = match lang() {
                            Lang::En => format!("{} is saved", quoted(&s.name)),
                            Lang::Ru => format!("{} сохранён", quoted(&s.name)),
                        };
                        this.toast(text, ToastTone::Ok, cx);
                        this.form.wants = Some(Some(s));
                        this.form.forget_words();
                    }
                    Err(f) => {
                        this.form.failed(f);
                        // It may be saved without its password: the list tells.
                        this.read_servers(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks, then takes the server off the list; nothing changes on the server itself.
    pub(super) fn ask_forget(&mut self, s: RemoteServer, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let (id, name) = (s.id, quoted(&s.name));
        let c = Confirm {
            title: L("Remove the server?", "Убрать сервер?").to_owned(),
            text: match lang() {
                Lang::En => format!("{name} goes from this list, and its saved password with it. Nothing changes on the server."),
                Lang::Ru => format!("{name} исчезнет из этого списка вместе с сохранённым паролем. На самом сервере ничего не изменится."),
            },
            ok: L("Remove", "Убрать").to_owned(),
            danger: false,
            run: std::rc::Rc::new(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.forget(id.clone(), cx));
            }),
            other: None,
        };
        self.model.update(cx, |m, cx| ask(m, c, cx));
    }

    fn forget(&mut self, id: String, cx: &mut Context<Self>) {
        let open = self.server().is_some_and(|s| s.id == id);
        let call = self.api.forget(id);
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let got = call.await;
            let _ = this.update(cx, |this, cx| {
                match got {
                    Ok(()) => {
                        this.read_servers(cx);
                        if open && this.api.connected().is_none() {
                            this.run += 1;
                            this.reset_list();
                        }
                        this.form.wants = Some(this.servers.first().cloned());
                    }
                    Err(f) => this.failed(f, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---- drawing -----------------------------------------------------------------------------

    /// «Connecting to Seedbox…», when the page itself signs in.
    pub(super) fn render_connecting(&self, name: &str, p: &Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .debug_selector(|| "rq-connecting".into())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(theme::fs(14.))
                    .text_color(p.text)
                    .child(motion::spinner_in("rq-spin", 20., p.k, cx.reduce_motion()))
                    .child(match lang() {
                        Lang::En => format!("Connecting to {}…", quoted(name)),
                        Lang::Ru => format!("Подключаемся к {}…", quoted(name)),
                    }),
            )
            .child(
                btn("rq-connect-cancel", Btn::Ghost, Size::Sm, None, L("Cancel", "Отмена"), false, p)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_connect(cx))),
            )
    }

    pub(super) fn render_servers(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let lone = self.servers.is_empty();
        let head = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .font_family(theme::font_display())
                    .text_size(theme::fs(22.))
                    .line_height(theme::fs(28.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(L("qBittorrent on another computer", "qBittorrent на другом компьютере")),
            )
            .child(
                div()
                    .text_size(theme::fs(13.))
                    .line_height(theme::fs(19.))
                    .text_color(p.text_2)
                    .child(L(
                        "Its torrents open on this page and stay apart from the ones on this computer. Turn on the Web UI there first: qBittorrent's settings, the Web UI section.",
                        "Его торренты откроются на этой странице, отдельно от раздач этого компьютера. Сначала включите там веб-интерфейс: настройки qBittorrent, раздел «Веб-интерфейс».",
                    )),
            );
        let form = self.render_form(p, window, cx);
        let body = div()
            .w_full()
            .flex()
            .items_start()
            .gap(px(16.))
            .when(!lone, |d| d.child(self.render_saved(p, cx)))
            .child(form.flex_1().min_w_0());
        div().flex_1().min_h_0().flex().flex_col().child(
            div()
                .id("rq-servers")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .px(px(24.))
                .py(px(28.))
                .child(
                    div()
                        .w_full()
                        .max_w(px(if lone { 560. } else { 880. }))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap(px(20.))
                        .child(head)
                        .child(body),
                ),
        )
    }

    /// The saved servers, one below the other.
    fn render_saved(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let open = self.api.connected().map(|s| s.id);
        let mut col = div().w(px(260.)).flex_shrink_0().flex().flex_col().gap(px(4.));
        for (i, s) in self.servers.iter().enumerate() {
            let on = self.form.id.as_ref() == Some(&s.id);
            let live = open.as_ref() == Some(&s.id);
            let (load, go) = (s.clone(), s.clone());
            col = col.child(
                line(SharedString::from(format!("rq-saved-{i}")), on, p)
                    .debug_selector(move || format!("rq-saved-{i}"))
                    .child(theme::svg_icon("server", 16., if live { p.k } else { p.text_2 }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(theme::fs(13.))
                                    .line_height(theme::fs(18.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text)
                                    .child(s.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(theme::fs(12.))
                                    .line_height(theme::fs(16.))
                                    .text_color(p.text_3)
                                    .child(if live {
                                        L("Connected", "Подключено").to_owned()
                                    } else {
                                        words::host(&s.url).to_owned()
                                    }),
                            ),
                    )
                    .when(live, |d| d.child(motion::status_dot(8., p.green, true)))
                    .on_click(cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                        if this.connecting.is_some() {
                            return;
                        }
                        // Twice: signs in at once.
                        if ev.click_count() == 2 {
                            return this.go_to(go.clone(), window, cx);
                        }
                        this.load_form(Some(&load), window, cx);
                        this.focus_form(window, cx);
                    })),
            );
        }
        let on = self.form.id.is_none();
        col.child(
            line("rq-new".into(), on, p)
                .debug_selector(|| "rq-new".into())
                .text_size(theme::fs(13.))
                .text_color(if on { p.text } else { p.text_2 })
                .child(theme::svg_icon("plus", 16., p.text_2))
                .child(L("Add a server", "Добавить сервер"))
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.connecting.is_none() {
                        this.load_form(None, window, cx);
                        this.focus_form(window, cx);
                    }
                })),
        )
    }

    /// Opens a saved server: its torrents if it is the open one, else signs in.
    pub(super) fn go_to(&mut self, s: RemoteServer, window: &mut Window, cx: &mut Context<Self>) {
        if self.api.connected().is_some_and(|o| o.id == s.id) && self.view.is_some() {
            return self.show_torrents(window, cx);
        }
        self.load_form(Some(&s), window, cx);
        if s.has_secret {
            self.connect(RemoteEdit::from(&s), None, false, cx);
        } else {
            self.show_servers(Some(s), window, cx);
        }
    }

    fn render_form(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let card = panel(Look::Tablo, p).px(px(20.)).pt(px(8.)).pb(px(20.));
        if let Some(c) = self.form.cert.clone() {
            return card.child(self.render_cert(&c, p, cx));
        }
        let Some(b) = &self.boxes else { return card };
        let (url, name, user, secret) = (b.url.clone(), b.name.clone(), b.user.clone(), b.secret.clone());
        let key = self.form.auth == RemoteAuth::Key;
        let busy = self.connecting.is_some();
        let kept = self.secret_saved(cx);
        let hint: SharedString = match (kept, key) {
            (true, _) => L("Saved", "Сохранён").into(),
            (false, true) => "qbt_…".into(),
            (false, false) => "".into(),
        };
        if *secret.read(cx).presentation().placeholder() != hint {
            secret.update(cx, |s, cx| s.set_placeholder(hint, window, cx));
        }
        let typed = complete(&url.read(cx).value());
        let warn = words::way_note(remote_way(&typed));
        let bad_url = matches!(
            self.form.fault,
            Some(RemoteFault::BadUrl | RemoteFault::CredentialsInUrl)
        );
        let bad_secret = matches!(
            self.form.fault,
            Some(RemoteFault::WrongLogin | RemoteFault::WrongKey | RemoteFault::NoSecret)
        );
        let way = |id: &'static str, label: &str, to: RemoteAuth| {
            dt::seg_button(id, label, self.form.auth == to, p)
                .debug_selector(move || id.into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.form.auth != to && this.connecting.is_none() {
                        this.form.auth = to;
                        this.form.forget_words();
                        cx.notify();
                    }
                }))
        };
        let half = || div().flex_1().min_w(px(180.));
        let mut form = div()
            .flex()
            .flex_col()
            .child(field(
                L("Address", "Адрес"),
                text_box(&url, bad_url, false, window, cx, p).debug_selector(|| "rq-url".into()),
                p,
            ))
            .children(warn.map(|(loud, text)| {
                div()
                    .debug_selector(|| "rq-plain".into())
                    .mt(px(8.))
                    .flex()
                    .items_start()
                    .gap(px(7.))
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(17.))
                    .text_color(if loud { p.text } else { p.text_3 })
                    .child(
                        theme::svg_icon(
                            if loud { "triangle-alert" } else { "info" },
                            16.,
                            if loud { p.amber } else { p.text_3 },
                        )
                        .mt(px(1.5)),
                    )
                    .child(div().flex_1().min_w_0().child(text))
            }))
            .child(field(
                L("Name in this list", "Название в этом списке"),
                text_box(&name, false, false, window, cx, p),
                p,
            ))
            .child(field(
                L("Sign in with", "Вход"),
                dt::seg(p)
                    .child(way("rq-by-password", L("Name and password", "Имя и пароль"), RemoteAuth::Password))
                    .child(way("rq-by-key", L("API key", "API-ключ"), RemoteAuth::Key)),
                p,
            ));
        form = if key {
            form.child(field(
                L("Key", "Ключ"),
                text_box(&secret, bad_secret, true, window, cx, p).debug_selector(|| "rq-secret".into()),
                p,
            ))
            .child(quiet(
                L(
                    "qBittorrent 5.2 and later makes one in its Web UI settings.",
                    "qBittorrent начиная с 5.2 создаёт его в настройках веб-интерфейса.",
                ),
                p,
            ))
        } else {
            form.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(12.))
                    .child(half().child(field(
                        L("User name", "Имя пользователя"),
                        text_box(&user, bad_secret, false, window, cx, p),
                        p,
                    )))
                    .child(half().child(field(
                        L("Password", "Пароль"),
                        text_box(&secret, bad_secret, true, window, cx, p)
                            .debug_selector(|| "rq-secret".into()),
                        p,
                    ))),
            )
        };
        let remember = check(
            "rq-remember",
            self.form.remember,
            false,
            if key {
                L("Remember the key", "Запомнить ключ")
            } else {
                L("Remember the password", "Запомнить пароль")
            },
            p,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.form.remember = !this.form.remember;
            cx.notify();
        }));
        form = form.child(div().mt(px(14.)).flex().child(remember)).child(quiet(
            if self.form.remember {
                L(
                    "It is kept encrypted, for you on this computer only.",
                    "Хранится зашифрованным, только для вас на этом компьютере.",
                )
            } else {
                L(
                    "BoltTorrent will ask for it at every connection.",
                    "BoltTorrent будет спрашивать его при каждом подключении.",
                )
            },
            p,
        ));
        if let Some(f) = self.form.fault.clone() {
            form = form.child(self.render_fault(&f, p, cx));
        }
        let saved = self.form.saved.clone().filter(|s| self.form.id.as_ref() == Some(&s.id));
        let blank = url.read(cx).value().trim().is_empty();
        let connect = if busy {
            btn("rq-connect-cancel", Btn::Ghost, Size::Md, None, L("Cancel", "Отмена"), false, p)
                .on_click(cx.listener(|this, _, _, cx| this.cancel_connect(cx)))
        } else if self.form_is_open(cx) {
            svg_btn("rq-show-list", Btn::Primary, Size::Md, "satellite-dish", L("Show its torrents", "К его торрентам"), false, p)
                .on_click(cx.listener(|this, _, window, cx| this.show_torrents(window, cx)))
        } else {
            svg_btn("rq-connect", Btn::Primary, Size::Md, "plug", L("Connect", "Подключиться"), blank, p)
                .when(!blank, |d| {
                    d.on_click(cx.listener(|this, _, _, cx| this.submit_form(None, cx)))
                })
        };
        let foot = div()
            .mt(px(20.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .child(connect)
            .when(busy, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(theme::fs(13.))
                        .text_color(p.text_2)
                        .child(motion::spinner_in("rq-form-spin", 16., p.k, cx.reduce_motion()))
                        .child(L("Connecting…", "Подключаемся…")),
                )
            })
            .when(!busy, |d| {
                d.child(
                    btn("rq-save", Btn::Ghost, Size::Md, None, L("Save", "Сохранить"), blank, p)
                        .when(!blank, |d| d.on_click(cx.listener(|this, _, _, cx| this.save_form(cx)))),
                )
                .children(saved.map(|s| {
                    div().flex_1().flex().justify_end().child(
                        svg_btn("rq-forget", Btn::Quiet, Size::Md, "trash", L("Remove", "Убрать"), false, p)
                            .on_click(cx.listener(move |this, _, _, cx| this.ask_forget(s.clone(), cx))),
                    )
                }))
            });
        card.child(form).child(foot)
    }

    /// Why the last try did not work, with what to do.
    fn render_fault(&self, f: &RemoteFault, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = said(f, self.form.auth);
        let to = match f {
            RemoteFault::Redirected(to) => Some(to.clone()),
            _ => None,
        };
        div()
            .debug_selector(|| "rq-fault".into())
            .mt(px(16.))
            .flex()
            .items_start()
            .gap(px(10.))
            .px(px(12.))
            .py(px(10.))
            .rounded(theme::r(10.))
            .bg(p.red.opacity(0.1))
            .border_1()
            .border_color(p.red.opacity(0.35))
            .text_size(theme::fs(13.))
            .line_height(theme::fs(19.))
            .child(theme::svg_icon("circle-alert", 16., p.red).mt(px(1.5)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_color(p.text).font_weight(FontWeight::MEDIUM).child(s.head))
                    .when(!s.todo.is_empty(), |d| d.child(div().text_color(p.text_2).child(s.todo)))
                    .when(!s.detail.is_empty(), |d| {
                        d.child(div().text_size(theme::fs(12.)).text_color(p.text_3).child(s.detail))
                    })
                    .children(to.map(|to| {
                        div().mt(px(8.)).flex().child(
                            btn("rq-take-address", Btn::Ghost, Size::Sm, None, L("Use this address", "Взять этот адрес"), false, p)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Some(b) = &this.boxes {
                                        b.url.clone().update(cx, |s, cx| s.set_value(to.clone(), window, cx));
                                    }
                                    this.form.forget_words();
                                    this.form.seen = this.typed(cx);
                                    this.focus_form(window, cx);
                                    cx.notify();
                                })),
                        )
                    })),
            )
            .into_any_element()
    }

    /// The certificate this computer cannot confirm, and the person's yes or no.
    fn render_cert(&self, c: &RemoteCert, p: &Palette, cx: &mut Context<Self>) -> Div {
        // With the year: a certificate of one's own often lives for ten.
        let day = |t: i64| {
            let d = format::local(u64::try_from(t).ok().filter(|t| *t > 0)?).date_naive();
            Some(format!("{} {} {}", d.day(), format::month_short(d), d.year()))
        };
        let mut rows: Vec<(String, AnyElement)> = Vec::new();
        let mut row = |k: &str, v: String| {
            if !v.is_empty() {
                rows.push((k.to_owned(), div().child(v).into_any_element()));
            }
        };
        row(L("Server", "Сервер"), words::host(&self.typed(cx)[0]).to_owned());
        row(L("Issued to", "Кому выдан"), c.subject.clone());
        row(L("Issued by", "Кем выдан"), c.issuer.clone());
        row(L("For addresses", "Для адресов"), c.names.join(", "));
        row(
            L("Valid", "Действует"),
            match (day(c.from), day(c.until)) {
                (Some(a), Some(b)) => format!("{a} – {b}"),
                _ => String::new(),
            },
        );
        // Two lines of the same length: easier to compare than one that breaks anywhere.
        let print = c.fingerprint_shown();
        let (a, b) = print.split_at_checked(48).unwrap_or((&print, ""));
        rows.push((
            L("Fingerprint, SHA-256", "Отпечаток, SHA-256").to_owned(),
            div()
                .flex()
                .flex_col()
                .font_family(theme::font_mono())
                .text_size(theme::fs(12.))
                .child(a.trim_end_matches(':').to_owned())
                .child(b.to_owned())
                .into_any_element(),
        ));
        let (title, text) = if c.changed {
            (
                L("The server's certificate has changed", "Сертификат сервера сменился"),
                L(
                    "You agreed to a different one before. If neither you nor the server's owner replaced it, somebody may be standing between you and the server: do not connect.",
                    "Раньше вы согласились с другим. Если ни вы, ни хозяин сервера его не меняли, между вами и сервером может стоять кто-то чужой: не продолжайте.",
                )
                .to_owned(),
            )
        } else {
            (
                L("Is this your server's certificate?", "Это сертификат вашего сервера?"),
                words::cert_trouble(c),
            )
        };
        let print = c.fingerprint.clone();
        div()
            .debug_selector(|| "rq-cert".into())
            .flex()
            .flex_col()
            .pt(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(theme::svg_icon("lock-keyhole", 20., if c.changed { p.red } else { p.amber }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(theme::fs(16.))
                            .line_height(theme::fs(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(title),
                    ),
            )
            .child(
                div()
                    .mt(px(8.))
                    .text_size(theme::fs(13.))
                    .line_height(theme::fs(19.))
                    .text_color(p.text_2)
                    .child(text),
            )
            .when(c.changed, |d| {
                d.child(
                    div()
                        .mt(px(4.))
                        .text_size(theme::fs(13.))
                        .line_height(theme::fs(19.))
                        .text_color(p.text_2)
                        .child(words::cert_trouble(c)),
                )
            })
            .child(dt::kv_list(rows, p))
            .when(c.may_accept(), |d| {
                d.child(div().h(px(6.))).child(quiet(
                    L(
                        "Nothing has been sent yet. Compare the fingerprint with the one of the certificate on the server. If you agree, BoltTorrent will accept this certificate only, and ask again if it changes.",
                        "Пока ничего не отправлено. Сравните отпечаток с отпечатком сертификата на сервере. Если согласитесь, BoltTorrent примет только этот сертификат, а при его смене спросит снова.",
                    ),
                    p,
                ))
            })
            .child(
                div()
                    .mt(px(20.))
                    .flex()
                    .flex_wrap()
                    .gap(px(10.))
                    .when(c.may_accept(), |d| {
                        d.child(
                            btn(
                                "rq-cert-yes",
                                if c.changed { Btn::Caution } else { Btn::Primary },
                                Size::Md,
                                None,
                                L("Trust it and connect", "Доверять и подключиться"),
                                false,
                                p,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let print = print.clone();
                                this.form.cert = None;
                                this.submit_form(Some(print), cx);
                            })),
                        )
                    })
                    .child(
                        btn("rq-cert-no", Btn::Ghost, Size::Md, None, L("Do not connect", "Не подключаться"), false, p)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.form.cert = None;
                                this.focus_form(window, cx);
                                cx.notify();
                            })),
                    ),
            )
    }
}

/// A line of the servers' list.
fn line(id: SharedString, on: bool, p: &Palette) -> Stateful<Div> {
    let hover = p.raise_2;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .py(px(8.))
        .rounded(theme::r(10.))
        .cursor_pointer()
        .key_stop()
        .map(|d| if on { d.bg(p.k.opacity(0.14)) } else { d.hover(move |s| s.bg(hover)) })
}

/// A quiet line under a control.
pub(super) fn quiet(text: &'static str, p: &Palette) -> Div {
    div()
        .mt(px(6.))
        .text_size(theme::fs(12.))
        .line_height(theme::fs(17.))
        .text_color(p.text_3)
        .child(text)
}

/// A text box in the app's frame. `hidden`: a password, with the eye that shows it.
pub(super) fn text_box(
    state: &Entity<InputState>,
    bad: bool,
    hidden: bool,
    window: &Window,
    cx: &App,
    p: &Palette,
) -> Div {
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    input_frame(focused, bad, p).w_full().min_w_0().child(
        Input::new(state)
            .appearance(false)
            .bordered(false)
            .when(hidden, |i| i.mask_toggle())
            .h(px(32.))
            .text_size(theme::fs(13.)),
    )
}

#[cfg(test)]
mod tests {
    use super::complete;

    #[test]
    fn remote_address_gets_the_scheme_it_needs() {
        assert_eq!(complete(" 192.168.1.20:8080 "), "http://192.168.1.20:8080");
        assert_eq!(complete("localhost:8080"), "http://localhost:8080");
        assert_eq!(complete("seedbox.example/qbittorrent"), "https://seedbox.example/qbittorrent");
        assert_eq!(complete("http://seedbox.example"), "http://seedbox.example");
        assert_eq!(complete(""), "");
    }
}
