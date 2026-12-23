//! «Уведомления» (Notifications) and «RSS» in Settings: qBittorrent 5.3's notification
//! switches, "Run external program" on torrent added and finished with its parameters, e-mail
//! on download completion with a test e-mail, and the RSS options (fetching, the interval,
//! articles per feed, auto-download, the smart episode filter). The values come from
//! `Backend::alerts` / `rss_options` when the section opens (or a search starts) and go back
//! whole with each change; the toast's «Отменить» puts the fields that changed back. Both pages
//! are groups of rows (`ui`, «Группы»).
//!
//! In `alerts/`: `loads` (reading and saving), `boxes` (the rows).

mod loads;
mod boxes;

use std::collections::HashMap;

use gpui_kit::component::input::{InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::{
    AppContext as _, AsyncApp, Context, Div, Entity, FocusHandle, Focusable as _,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use super::{Key, SettingsView, Turns, carry, defaults, help::Term, newest, ui};
use crate::views::after::After as _;
use crate::theme::Words as _;
use crate::{
    api::{Alerts, AppSettings, MailSecurity, RssOptions},
    i18n::{L, Lf},
    theme::{self, Palette},
    views::dialogs::spinner,
};

/// What the settings search finds Notifications by.
pub const ALERTS_KEYWORDS: &str = "notifications notify added finished complete error tracker io e-mail email mail smtp ssl tls starttls password test external program run console parameters уведомления добавлена готова ошибка трекер почта письмо пароль проверка программа запуск консоль параметры";
/// What the settings search finds RSS by.
pub const RSS_KEYWORDS: &str = "rss feeds articles refresh interval auto download smart episode filter repack proper ленты статьи обновление автозагрузка умный фильтр эпизодов";

/// The one-line boxes of the two pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ABox {
    OnAdded,
    From,
    To,
    Server,
    User,
    Password,
    RssMins,
    MaxArticles,
}

/// The two programs started on events: «При добавлении» (`alerts.json`) and «При завершении»
/// (the window's settings, `Key::RunOnDone`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Prog {
    Added,
    Done,
}

/// What the pages keep between frames.
#[derive(Default)]
pub(super) struct AlertsPage {
    alerts: Option<Alerts>,
    rss: Option<RssOptions>,
    /// The settings couldn't be read (else «Loading…» would stay for good).
    failed: bool,
    gen_: u64,
    boxes: HashMap<ABox, Entity<InputState>>,
    synced: HashMap<ABox, String>,
    errors: HashMap<ABox, String>,
    /// The title of each box's row: the toast «Сохранено: …» names it when the box is left.
    titles: HashMap<ABox, SharedString>,
    /// A program picked with «Обзор…» that the app refuses: it goes into its box on the next
    /// frame, with the reason under the row (the box needs the window).
    pending: HashMap<ABox, String>,
    pending_done: Option<String>,
    subs: Vec<Subscription>,
    filters: Option<Entity<TextareaState>>,
    filters_synced: Option<String>,
    filters_error: Option<String>,
    /// A test e-mail under way, then its answer: Ok(to whom) or Err(why).
    testing: bool,
    test_result: Option<Result<String, String>>,
    /// The placeholder each box shows, in its language (the password's changes once one is
    /// saved).
    placeholders: HashMap<ABox, (crate::i18n::Lang, String)>,
    /// The SMTP password typed last in this session: the box empties once it is saved, and a
    /// test e-mail sent right after must still use it.
    typed_pw: Option<String>,
    turns: Turns<(Alerts, Option<String>)>,
    rss_turns: Turns<RssOptions>,
}

impl AlertsPage {
    /// The engine answered, one way or the other: the page has the rows it will have.
    pub(super) fn settled(&self) -> bool {
        self.failed || (self.alerts.is_some() && self.rss.is_some())
    }

    /// The section opens again: the boxes show the saved values again, without errors.
    pub(super) fn forget(&mut self) {
        self.synced.clear();
        self.errors.clear();
        self.pending.clear();
        self.pending_done = None;
        self.filters_synced = None;
        self.filters_error = None;
        if !self.testing {
            self.test_result = None;
        }
    }
}

/// The saved value a box shows.
fn box_value(b: ABox, a: &Alerts, r: &RssOptions, app: &AppSettings) -> String {
    match b {
        ABox::OnAdded => a.run_on_added.clone().unwrap_or_default(),
        ABox::From => a.mail.from.clone(),
        ABox::To => a.mail.to.clone(),
        ABox::Server => a.mail.server.clone(),
        ABox::User => a.mail.username.clone(),
        ABox::Password => String::new(),
        ABox::RssMins => app.rss_refresh_mins.to_string(),
        ABox::MaxArticles => r.max_articles.to_string(),
    }
}

/// An address box: something@something, or several separated by commas.
fn addresses_ok(t: &str, many: bool) -> bool {
    let parts: Vec<&str> = t
        .split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    !parts.is_empty()
        && (many || parts.len() == 1)
        && parts.iter().all(|p| {
            let addr = p
                .rsplit_once('<')
                .map_or(*p, |(_, a)| a.trim_end_matches('>'));
            addr.split_once('@')
                .is_some_and(|(u, d)| !u.is_empty() && d.contains('.') && !d.ends_with('.'))
        })
}

/// The command line `cmd` with its program replaced by `exe` (in quotes); its arguments stay.
fn with_program(cmd: &str, exe: &str) -> String {
    let cmd = cmd.trim();
    let args = match cmd.strip_prefix('"') {
        Some(rest) => rest.find('"').map_or("", |i| &rest[i + 1..]),
        None => cmd.find(char::is_whitespace).map_or("", |i| &cmd[i..]),
    }
    .trim();
    if args.is_empty() {
        format!("\"{exe}\"")
    } else {
        format!("\"{exe}\" {args}")
    }
}

/// The parameters qBittorrent's "Run external program" offers, with their meaning.
pub fn parameters() -> [(&'static str, &'static str); 13] {
    [
        ("%N", L("torrent name", "название раздачи")),
        ("%L", L("category", "категория")),
        (
            "%G",
            L("tags (separated by commas)", "метки (через запятую)"),
        ),
        (
            "%F",
            L(
                "content path (the file, or the torrent's folder)",
                "путь к содержимому (файл или папка раздачи)",
            ),
        ),
        (
            "%R",
            L(
                "root path (the torrent's own folder)",
                "корневой путь (своя папка раздачи)",
            ),
        ),
        ("%D", L("save path", "папка сохранения")),
        ("%C", L("number of files", "число файлов")),
        ("%Z", L("torrent size (bytes)", "размер раздачи (байты)")),
        ("%T", L("current tracker", "текущий трекер")),
        ("%I", L("info hash v1", "инфо-хеш v1")),
        (
            "%J",
            L(
                "info hash v2 (\u{201c}-\u{201d} when none)",
                "инфо-хеш v2 («-», если нет)",
            ),
        ),
        ("%K", L("torrent ID", "ID раздачи")),
        ("%H", L("info hash", "инфо-хеш")),
    ]
}

impl SettingsView {
    fn send_test(&mut self, cx: &mut Context<Self>) {
        let Some(a) = self.alerts.alerts.clone() else {
            return;
        };
        // The box, or what was typed in it last (it empties once the password is saved, and
        // the press on this button is what made it save).
        let typed = self.a_text(ABox::Password, cx);
        let password = (!typed.is_empty())
            .then_some(typed)
            .or_else(|| self.alerts.typed_pw.clone());
        self.alerts.testing = true;
        self.alerts.test_result = None;
        let call = self
            .model
            .read(cx)
            .backend()
            .send_test_mail(a.mail, password);
        cx.after(call, move |this, r, cx| {
            this.alerts.testing = false;
            this.alerts.test_result = Some(r.map_err(|e| format!("{e:#}")));
            cx.notify();
        });
        cx.notify();
    }

    /// «Уведомления»: Windows notifications, the programs, the e-mail.
    pub(super) fn notifications(
        &mut self,
        app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(a) = self.alerts.alerts.clone() else {
            return self.alerts_waiting(p, cx);
        };
        let da = Alerts::default();
        let dw = defaults::window();

        // ---- Windows notifications ----------------------------------------------------------
        let show = self.alert_switch(
            "set-al-show",
            L("Show notifications", "Показывать уведомления"),
            "",
            &a,
            |a| &mut a.show,
            None,
            p,
            window,
            cx,
        );
        // A Mac asks about sounds in System Settings.
        let sound = (!cfg!(target_os = "macos")).then(|| {
            self.alert_switch(
                "set-al-sound",
                L("With a sound", "Со\u{a0}звуком"),
                "",
                &a,
                |a| &mut a.sound,
                Some(a.show),
                p,
                window,
                cx,
            )
        });
        let added = self.alert_check(
            "set-al-added",
            L("Torrent added", "Раздача добавлена"),
            L(
                "From RSS and watch folders too.",
                "И\u{a0}из RSS, и\u{a0}из папок слежения",
            ),
            &a,
            |a| &mut a.added,
            p,
            cx,
        );
        let done = self.app_check(
            "set-notify-done",
            L("Download finished", "Загрузка завершена"),
            L(
                "With a button that opens its folder.",
                "С\u{a0}кнопкой «Открыть папку»",
            ),
            app,
            a.show,
            |a| &mut a.notify_done,
            dw.notify_done,
            p,
            cx,
        );
        let adapter = self.app_check(
            "set-notify-adapter",
            L("Seeding through the VPN stopped", "Раздача через VPN остановилась"),
            L(
                "When the VPN's adapter disappears.",
                "Когда пропал адаптер VPN",
            ),
            app,
            a.show,
            |a| &mut a.notify_adapter,
            dw.notify_adapter,
            p,
            cx,
        );
        let io = self.alert_check(
            "set-al-io",
            L("Torrent errors", "Ошибки раздач"),
            L(
                "When one stops because its files are missing or the disk can't be read or written.",
                "Когда раздача встала: пропали файлы или диск не\u{a0}даёт читать и\u{a0}писать",
            ),
            &a,
            |a| &mut a.io_errors,
            p,
            cx,
        );
        let tracker = self.alert_check(
            "set-al-tracker",
            L("Tracker errors", "Ошибки трекеров"),
            L(
                "At most once an hour for a torrent.",
                "Не\u{a0}чаще раза в\u{a0}час для одной раздачи",
            ),
            &a,
            |a| &mut a.tracker_errors,
            p,
            cx,
        );
        let ranks = self.alert_check(
            "set-al-ranks",
            L("A torrent has grown", "Раздача подросла"),
            L(
                "A note in BoltTorrent's own window when a torrent reaches 1, 10, 100, 1000 or 10,000 copies.",
                "Записка в\u{a0}окне BoltTorrent, когда раздача отдала 1, 10, 100, 1000 или 10\u{a0}000 копий",
            ),
            &a,
            |a| &mut a.ranks,
            p,
            cx,
        );
        let windows = ui::Group::new(L("Windows notifications", "Уведомления Windows"))
            .icon("bell-ring")
            .about(L(
                "What BoltTorrent tells you about in a pop-up",
                "О чём BoltTorrent сообщает всплывающим окном",
            ))
            .row(show)
            .rows(sound)
            .row(added)
            .row(done)
            .rows(self.air_on(cx).then_some(adapter))
            .row(io)
            .row(tracker)
            .row(ranks);

        // ---- programs -----------------------------------------------------------------------
        let on_added = self.program_row(Prog::Added, a.run_on_added.clone(), p, window, cx);
        let on_done = self.program_row(Prog::Done, app.run_on_done.clone(), p, window, cx);
        let console = self.alert_switch(
            "set-al-console",
            L("Show console window", "Показывать окно консоли"),
            L(
                "For a .cmd, .bat or another console program. Off: it runs without a window.",
                "Для .cmd, .bat и других консольных программ. Выключено: они работают без окна",
            ),
            &a,
            |a| &mut a.console,
            None,
            p,
            window,
            cx,
        );
        let programs = ui::Group::new(L("Run a program", "Запуск программы"))
            .icon("square-terminal")
            .about(L(
                "A program or script of yours, run after a torrent is added or finished",
                "Своя программа или скрипт после добавления или завершения загрузки",
            ))
            .row(on_done)
            .row(on_added)
            .row(self.params_row(p))
            // Nothing on Linux has a console window of its own.
            .rows((!cfg!(target_os = "linux")).then_some(console));

        // ---- e-mail -------------------------------------------------------------------------
        let mail_on = a.mail.enabled;
        let auth_on = mail_on && a.mail.auth;
        let mail = self.alert_switch(
            "set-al-mail",
            L(
                "Send an e-mail when a download finishes",
                "Присылать письмо, когда загрузка готова",
            ),
            &ui::and_air(
                self.air_on(cx),
                L(
                    "Name, size, folder and how long it took.",
                    "Название, размер, папка и сколько качалось",
                ),
                L(
                    "Never sent through the VPN's adapter.",
                    "Через адаптер VPN письмо не уходит",
                ),
            ),
            &a,
            |a| &mut a.mail.enabled,
            None,
            p,
            window,
            cx,
        );
        let from = self.a_row(
            ABox::From,
            "set-al-from",
            L("From", "От кого"),
            L("The sender's address.", "Адрес отправителя").to_owned(),
            "bolttorrent@example.org",
            Some(320.),
            None,
            Some(mail_on),
            p,
            window,
            cx,
        );
        let to = self.a_row(
            ABox::To,
            "set-al-to",
            L("To", "Кому"),
            L(
                "One or more addresses, separated by commas.",
                "Один или несколько адресов через запятую",
            )
            .to_owned(),
            "me@example.org, family@example.org",
            Some(320.),
            None,
            Some(mail_on),
            p,
            window,
            cx,
        );
        let port = a.mail.security.default_port();
        let server = self.a_row(
            ABox::Server,
            "set-al-server",
            L("SMTP server", "SMTP-сервер"),
            Lf!("Without a port it is {port}.", "Если порт не указан, берётся {port}"),
            "smtp.example.org:587",
            Some(320.),
            None,
            Some(mail_on),
            p,
            window,
            cx,
        )
        .help(Term::Smtp);
        let security = ui::Row::new(
            "set-al-sec-row",
            L("Secure connection", "Защищённое соединение"),
        )
        .help(Term::Tls)
        .hint(L(
            "STARTTLS: port 587 or 25. SSL/TLS: port 465. None only for a server on this computer or your own network.",
            "STARTTLS: порт 587 или 25. SSL/TLS: порт 465. «Нет»: только для сервера на этом компьютере или в своей сети.",
        ))
        .control(ui::choice(
            "set-al-sec",
            &[
                (MailSecurity::None, L("None", "Нет")),
                (MailSecurity::StartTls, "STARTTLS"),
                (MailSecurity::Tls, "SSL/TLS"),
            ],
            a.mail.security,
            p,
            |v| {
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.save_alerts(cx, None, move |a| a.mail.security = v)
                }))
            },
        ))
        .sub(mail_on)
        .changed(
            a.mail.security != da.mail.security,
            cx.listener(|this, _, _, cx| {
                this.save_alerts(cx, None, |a| a.mail.security = MailSecurity::default())
            }),
        );
        let auth = self.alert_switch(
            "set-al-auth",
            L("Sign in to the server", "Вход на сервер"),
            L(
                "With the name and password below. The password is kept encrypted for your Windows user (DPAPI), never as plain text.",
                "С\u{a0}именем и паролем ниже. Пароль хранится зашифрованным для вашей учётной записи Windows (DPAPI), а не открытым текстом",
            ),
            &a,
            |a| &mut a.mail.auth,
            Some(mail_on),
            p,
            window,
            cx,
        );
        let user = self.a_row(
            ABox::User,
            "set-al-user",
            L("Username", "Имя пользователя"),
            L("Often the whole address.", "Часто это весь адрес").to_owned(),
            "me@example.org",
            Some(320.),
            None,
            Some(auth_on),
            p,
            window,
            cx,
        );
        let pw_saved = a.mail.password.is_some();
        let pw_title = L("Password", "Пароль");
        let (pw_box, pw_error, pw_focus) = self.a_input(
            ABox::Password,
            pw_title,
            String::new(),
            if pw_saved { "••••••••" } else { "" },
            Some(320.),
            None,
            !auth_on,
            p,
            window,
            cx,
        );
        let forget = pw_saved.then(|| {
            ui::field_btn(
                "set-al-pw-x",
                "x",
                L("Forget the password", "Забыть пароль"),
                p,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.alerts.typed_pw = None;
                this.save_alerts(cx, Some(String::new()), |_| {})
            }))
        });
        let password = ui::Row::new("set-al-pw", pw_title)
            .hint(if pw_saved {
                L(
                    "Saved. Type a new one to replace it.",
                    "Сохранён. Введите новый, чтобы сменить",
                )
            } else {
                L(
                    "Not saved yet. Saved when you leave the box.",
                    "Пока не сохранён. Сохраняется, когда уходите из поля",
                )
            })
            .error(pw_error)
            .focus_on_label(pw_focus)
            .control(ui::with_btn(pw_box, forget))
            .sub(auth_on);
        let test = self.test_row(mail_on, p, cx);
        let email = ui::Group::new(L("E-mail when a download finishes", "Письмо о\u{a0}готовой загрузке"))
            .icon("mail")
            .about(L(
                "A letter to your mailbox when a download is ready, sent through your mail service",
                "Письмо на почту, когда загрузка готова; уходит через ваш почтовый сервис",
            ))
            .row(mail)
            .rows([from, to, server, security, auth, user, password, test]);

        div()
            .col()
            .child(windows.build(p))
            .child(programs.build(p))
            .child(email.build(p))
    }

    /// «Проверочное письмо»: sends one now with the settings above; the answer under the title.
    fn test_row(&mut self, mail_on: bool, p: &Palette, cx: &mut Context<Self>) -> ui::Row {
        let testing = self.alerts.testing;
        let (hint, error, sent) = match &self.alerts.test_result {
            Some(Ok(to)) => (
                Lf!("Sent to {to}.", "Отправлено: {to}."),
                None,
                true,
            ),
            Some(Err(e)) => (
                String::new(),
                Some(Lf!("Not sent: {e}", "Не отправлено: {e}")),
                false,
            ),
            None => (
                L(
                    "Sends one now with the settings above, the password typed included.",
                    "Отправляет письмо сейчас с\u{a0}настройками выше, включая только что введённый пароль",
                )
                .to_owned(),
                None,
                false,
            ),
        };
        let button = ui::button("set-al-test", Some("send"), L("Send", "Отправить"), p)
        .when(testing, |b| b.opacity(0.5).cursor_default())
        .when(!testing, |b| {
            b.on_click(cx.listener(|this, _, _, cx| this.send_test(cx)))
        });
        ui::Row::new("set-al-test-row", L("Test e-mail", "Проверочное письмо"))
            .hint(hint)
            .error(error)
            .control(
                div()
                    .row(8.)
                    .when(testing, |d| d.child(spinner("set-al-testing", 16., p)))
                    .when(sent, |d| d.child(theme::svg_icon("check", 16., p.green)))
                    .child(button),
            )
            .sub(mail_on)
    }

    /// The smart filter's expressions, one a line; saved when the box is left.
    fn filters_box(
        &mut self,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if self.alerts.filters.is_none() {
            let state = cx.new(|cx| TextareaState::new(window, cx).rows(4).soft_wrap(false));
            self.alerts.subs.push(cx.subscribe_in(
                &state,
                window,
                |this, s, ev: &InputEvent, _, cx| match ev {
                    InputEvent::Blur => {
                        let text = s.read(cx).value().to_string();
                        let list: Vec<String> = text
                            .lines()
                            .map(|l| l.trim().to_owned())
                            .filter(|l| !l.is_empty())
                            .collect();
                        match bolttorrent_services::validate_smart_filters(&list) {
                            Ok(()) => {
                                this.alerts.filters_error = None;
                                ui::touch(
                                    L("Smart episode filter", "Умный фильтр эпизодов").into(),
                                );
                                this.save_rss(cx, move |r| r.smart_filters = list);
                                ui::untouch();
                            }
                            Err(e) => {
                                this.alerts.filters_error = Some(e.to_string());
                                cx.notify();
                            }
                        }
                    }
                    InputEvent::Change if this.alerts.filters_error.take().is_some() => {
                        cx.notify();
                    }
                    _ => {}
                },
            ));
            self.alerts.filters = Some(state);
        }
        let Some(state) = self.alerts.filters.clone() else {
            unreachable!("the box was just made")
        };
        let focused = state.read(cx).focus_handle(cx).contains_focused(window, cx);
        if !focused && self.alerts.filters_synced.as_deref() != Some(value) {
            state.update(cx, |s, cx| s.set_value(value.to_owned(), window, cx));
            self.alerts.filters_synced = Some(value.to_owned());
        }
        state
    }

    /// «RSS»: the RSS window, fetching, the interval, articles per feed, auto-download, the
    /// smart filter.
    pub(super) fn rss_settings(
        &mut self,
        app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(r) = self.alerts.rss.clone().filter(|_| self.alerts.alerts.is_some()) else {
            return self.alerts_waiting(p, cx);
        };
        let dr = RssOptions::default();
        let d_mins = defaults::window().rss_refresh_mins;

        // ---- reading feeds ------------------------------------------------------------------
        let open = ui::Row::new("set-rss-open-row", L("RSS feeds and rules", "RSS-ленты и правила"))
            .hint(L(
                "The feeds, their folders and the auto-download rules are in the RSS window (Ctrl+R).",
                "Ленты, их папки и правила автозагрузки находятся в окне RSS (Ctrl+R)",
            ))
            .control(
                ui::button("set-rss-open", Some("rss"), L("Open…", "Открыть…"), p).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| {
                            m.open_settings(false, None, cx);
                            m.open_rss(true, cx);
                        })
                    }),
                ),
            );
        let fetch = self.rss_switch(
            "set-rss-fetch",
            L("Check feeds automatically", "Проверять ленты автоматически"),
            L(
                "Off: feeds are checked only when you press Refresh in the RSS window.",
                "Выключено: ленты проверяются, только когда вы нажмёте «Обновить» в\u{a0}окне RSS",
            ),
            &r,
            |r| &mut r.fetching,
            p,
            window,
            cx,
        );
        let mins = self
            .a_row(
                ABox::RssMins,
                "set-rss-mins",
                L("Check every", "Проверять каждые"),
                L(
                    "A feed that keeps failing waits twice as long each time, at most a day.",
                    "Лента, которая не открывается, ждёт каждый раз вдвое дольше, но не больше суток",
                )
                .to_owned(),
                "30",
                None,
                Some(L("min", "мин")),
                Some(r.fetching),
                p,
                window,
                cx,
            )
            .keywords("refresh interval интервал обновления")
            .changed(
                app.rss_refresh_mins != d_mins,
                cx.listener(move |this, _, _, cx| {
                    this.edit_app(cx, move |a| a.rss_refresh_mins = d_mins)
                }),
            );
        let max = self
            .a_row(
                ABox::MaxArticles,
                "set-rss-max",
                L("Articles kept per feed", "Записей хранить в\u{a0}ленте"),
                L(
                    "The newest are kept. 0 keeps none.",
                    "Хранятся самые новые. 0: не хранить",
                )
                .to_owned(),
                "300",
                None,
                Some(""),
                None,
                p,
                window,
                cx,
            )
            .changed(
                r.max_articles != dr.max_articles,
                cx.listener(move |this, _, _, cx| {
                    this.save_rss(cx, move |r| r.max_articles = dr.max_articles)
                }),
            );
        let reading = ui::Group::new(L("Reading feeds", "Чтение лент"))
            .icon("newspaper")
            .about(L(
                "How often feeds are checked and how many items they keep",
                "Как часто проверять ленты и сколько записей хранить",
            ))
            .row(open)
            .row(fetch)
            .row(mins)
            .row(max);

        // ---- auto-download ------------------------------------------------------------------
        let auto = self.rss_switch(
            "set-rss-auto",
            L("Download by the RSS rules", "Скачивать по правилам RSS"),
            "",
            &r,
            |r| &mut r.auto_download,
            p,
            window,
            cx,
        )
        .help(Term::RssRules);
        let repacks = self.rss_switch(
            "set-rss-repack",
            L(
                "Download REPACK/PROPER episodes",
                "Скачивать эпизоды REPACK/PROPER",
            ),
            L(
                "The smart filter takes a corrected release of an episode it already took.",
                "Умный фильтр возьмёт исправленный выпуск уже скачанного эпизода",
            ),
            &r,
            |r| &mut r.download_repacks,
            p,
            window,
            cx,
        )
        .help(Term::Repack);
        let filters = self.filters_box(&r.smart_filters.join("\n"), window, cx);
        let focused = filters.focus_handle(cx).contains_focused(window, cx);
        let err = self.alerts.filters_error.clone();
        let is_default = r.smart_filters == dr.smart_filters;
        let filters_row = ui::Row::new(
            "set-rss-filters",
            L("Smart episode filter", "Умный фильтр эпизодов"),
        )
        .hint(L(
            "Regular expressions, one a line, that find the episode in a title: S01E02, 1x02, a date like 2026.12.11. A rule with the smart filter takes each episode once. Saved when you leave the box.",
            "Регулярные выражения по одному в строке: по ним в названии находится эпизод (S01E02, 1x02, дата вроде 2026.12.11). Правило с умным фильтром берёт каждый эпизод один раз. Сохраняется, когда уходите из поля.",
        ))
        .error(err.clone())
        .keywords("regex regular expressions регулярные выражения")
        .help(Term::EpisodeFilter)
        .wide()
        .control(
            ui::text_area(focused, err.is_some(), p).child(
                Textarea::new(&filters)
                    .appearance(false)
                    .bordered(false)
                    .font_family(theme::font_mono())
                    .text(12., 18.)
                    .h(px(4. * f32::from(theme::fs(18.)) + 8.)),
            ),
        )
        .changed(
            !is_default,
            cx.listener(|this, _, _, cx| {
                // The defaults are right: an error about the old text goes.
                this.alerts.filters_error = None;
                this.save_rss(cx, |r| r.smart_filters = RssOptions::default().smart_filters)
            }),
        );
        let downloading = ui::Group::new(L("Auto-download", "Автозагрузка"))
            .intake(self.air_on(cx))
            .icon("bot")
            .about(L(
                "New items that match your rules download by themselves",
                "Новые записи, которые подходят под ваши правила, качаются сами",
            ))
            .row(auto)
            .rows([repacks, filters_row]);

        div()
            .col()
            .child(reading.build(p))
            .child(downloading.build(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_boxes() {
        assert!(addresses_ok("me@example.org", false));
        assert!(addresses_ok("BoltTorrent <sb@example.org>", false));
        assert!(!addresses_ok("a@example.org, b@example.org", false));
        assert!(addresses_ok("a@example.org; b@example.org", true));
        assert!(!addresses_ok("me@localhost", true));
        assert!(!addresses_ok("not an address", true));
        assert!(!addresses_ok("", true));
    }

    #[test]
    fn every_parameter_is_explained() {
        let keys: Vec<&str> = parameters().iter().map(|(k, _)| *k).collect();
        for k in [
            "%N", "%L", "%G", "%F", "%R", "%D", "%C", "%Z", "%T", "%I", "%J", "%K",
        ] {
            assert!(keys.contains(&k), "{k}");
        }
    }

    #[test]
    fn a_picked_program_keeps_the_arguments() {
        let exe = "C:\\Tools\\new.exe";
        assert_eq!(with_program("", exe), "\"C:\\Tools\\new.exe\"");
        assert_eq!(
            with_program("\"C:\\Old Tools\\a.exe\" \"%N\" \"%F\"", exe),
            "\"C:\\Tools\\new.exe\" \"%N\" \"%F\""
        );
        assert_eq!(
            with_program("C:\\old.exe %N", exe),
            "\"C:\\Tools\\new.exe\" %N"
        );
        assert_eq!(with_program("  C:\\old.exe  ", exe), "\"C:\\Tools\\new.exe\"");
    }
}
