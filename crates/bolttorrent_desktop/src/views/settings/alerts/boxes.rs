//! Their rows: text boxes, ticks and switches, and the program that runs when a download is done.

use super::*;
use crate::theme::Words as _;

impl SettingsView {
    fn a_box(
        &mut self,
        b: ABox,
        value: String,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if !self.alerts.boxes.contains_key(&b) {
            let state = cx.new(|cx| InputState::new(window, cx).masked(b == ABox::Password));
            self.alerts.subs.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, ev: &InputEvent, _, cx| match ev {
                    // Saved under the name of the box's row; the row pressed to leave the box
                    // keeps its name for its own change.
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        let title = this.alerts.titles.get(&b).cloned();
                        ui::box_left(title, || this.commit_a(b, cx));
                    }
                    // The error goes once the text is right (a program's, once it is allowed).
                    InputEvent::Change => {
                        let keep = b == ABox::OnAdded
                            && bolttorrent_services::check_program(this.a_text(b, cx).trim()).is_err();
                        if !keep && this.alerts.errors.remove(&b).is_some() {
                            cx.notify();
                        }
                    }
                    InputEvent::Focus => {}
                },
            ));
            self.alerts.boxes.insert(b, state);
        }
        let state = self.alerts.boxes[&b].clone();
        // The placeholder of the current language, and of the password's state.
        let want = (crate::i18n::lang(), placeholder.to_owned());
        if self.alerts.placeholders.get(&b) != Some(&want) {
            state.update(cx, |s, cx| s.set_placeholder(want.1.clone(), window, cx));
            self.alerts.placeholders.insert(b, want);
        }
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        if !focused && self.alerts.synced.get(&b) != Some(&value) {
            state.update(cx, |s, cx| s.set_value(value.clone(), window, cx));
            self.alerts.synced.insert(b, value);
            self.alerts.errors.remove(&b);
        }
        // A refused program picked with «Обзор…»: in the box, with its reason.
        if let Some(t) = self.alerts.pending.remove(&b) {
            state.update(cx, |s, cx| s.set_value(t, window, cx));
        }
        state
    }

    pub(super) fn a_text(&self, b: ABox, cx: &Context<Self>) -> String {
        self.alerts
            .boxes
            .get(&b)
            .map(|s| s.read(cx).value().to_string())
            .unwrap_or_default()
    }

    /// A box was left (or Enter pressed): check and save.
    fn commit_a(&mut self, b: ABox, cx: &mut Context<Self>) {
        let t = self.a_text(b, cx).trim().to_owned();
        let bad = |this: &mut Self, e: &str, cx: &mut Context<Self>| {
            this.alerts.errors.insert(b, e.to_owned());
            cx.notify();
        };
        match b {
            ABox::OnAdded => {
                // A program the app would refuse stays in the box with the reason, instead of
                // a toast and the old command back.
                if let Err(e) = bolttorrent_services::check_program(&t) {
                    return bad(self, &e, cx);
                }
                let next = (!t.is_empty()).then_some(t);
                self.save_alerts(cx, None, |a| a.run_on_added = next);
            }
            ABox::From => {
                if !t.is_empty() && !addresses_ok(&t, false) {
                    return bad(
                        self,
                        L(
                            "One address, like bolttorrent@example.org",
                            "Один адрес, например bolttorrent@example.org",
                        ),
                        cx,
                    );
                }
                self.save_alerts(cx, None, |a| a.mail.from = t);
            }
            ABox::To => {
                if !t.is_empty() && !addresses_ok(&t, true) {
                    return bad(
                        self,
                        L(
                            "Addresses separated by commas, like me@example.org, family@example.org",
                            "Адреса через запятую, например me@example.org, family@example.org",
                        ),
                        cx,
                    );
                }
                self.save_alerts(cx, None, |a| a.mail.to = t);
            }
            ABox::Server => {
                let port_ok = match t.rsplit_once(':') {
                    Some((h, p)) if !h.contains(':') || h.ends_with(']') => {
                        p.parse::<u16>().is_ok_and(|p| p > 0)
                    }
                    _ => true,
                };
                if t.contains(char::is_whitespace) || !port_ok {
                    return bad(
                        self,
                        L(
                            "A server like smtp.example.org, or smtp.example.org:587",
                            "Сервер вроде smtp.example.org или smtp.example.org:587",
                        ),
                        cx,
                    );
                }
                self.save_alerts(cx, None, |a| a.mail.server = t);
            }
            ABox::User => self.save_alerts(cx, None, |a| a.mail.username = t),
            ABox::Password => {
                // an empty box keeps the saved password; the cross button removes it
                let typed = self.a_text(b, cx);
                if !typed.is_empty() {
                    self.alerts.typed_pw = Some(typed.clone());
                    self.save_alerts(cx, Some(typed), |_| {});
                    // the next frame empties the box (it is no longer focused then)
                    self.alerts.synced.remove(&b);
                }
            }
            ABox::RssMins => match t.parse::<u32>() {
                Ok(n) if (1..=10_080).contains(&n) => {
                    self.edit_app(cx, move |a| a.rss_refresh_mins = n);
                }
                _ => bad(
                    self,
                    L(
                        "Minutes, from 1 to 10080 (a week)",
                        "Минуты, от 1 до 10080 (неделя)",
                    ),
                    cx,
                ),
            },
            ABox::MaxArticles => match t.parse::<u32>() {
                Ok(n) if n <= bolttorrent_services::MAX_MAX_ARTICLES => {
                    self.save_rss(cx, move |r| r.max_articles = n);
                }
                _ => bad(
                    self,
                    &Lf!(
                        "A whole number from 0 to {max_max_articles}",
                        "Целое число от 0 до {max_max_articles}",
                        max_max_articles = bolttorrent_services::MAX_MAX_ARTICLES,
                    ),
                    cx,
                ),
            },
        }
    }

    /// The box `b` as a row's control (`unit`: a number box with its unit inside, else a text
    /// box `width` px wide or as wide as the row lets it); its error and focus. `inert`: its
    /// row is a dependent one whose switch is off, so the box takes no text.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn a_input(
        &mut self,
        b: ABox,
        title: &str,
        value: String,
        placeholder: &str,
        width: Option<f32>,
        unit: Option<&str>,
        inert: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, Option<String>, FocusHandle) {
        let state = self.a_box(b, value, placeholder, window, cx);
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let error = self.alerts.errors.get(&b).cloned();
        self.alerts.titles.insert(b, title.to_owned().into());
        let bad = error.is_some();
        let control = match unit {
            Some(u) => ui::num_box(&state, focus.clone(), focused, bad, u, inert, p),
            None => ui::text_box_inert(&state, focus.clone(), focused, bad, width, inert, p),
        };
        (control, error, focus)
    }

    /// A row with the box `b` on the right, its hint (or error) under the title; `parent`: a
    /// dependent row, inert while it is false.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn a_row(
        &mut self,
        b: ABox,
        id: &'static str,
        title: &str,
        hint: String,
        placeholder: &str,
        width: Option<f32>,
        unit: Option<&str>,
        parent: Option<bool>,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let (a, r, app) = (
            self.alerts.alerts.clone().unwrap_or_default(),
            self.alerts.rss.clone().unwrap_or_default(),
            self.app(cx),
        );
        let value = app.map_or_else(String::new, |app| box_value(b, &a, &r, &app));
        let (control, error, focus) = self.a_input(
            b,
            title,
            value,
            placeholder,
            width,
            unit,
            parent == Some(false),
            p,
            window,
            cx,
        );
        ui::Row::new(id, title.to_owned())
            .hint(hint)
            .error(error)
            .control(control)
            .focus_on_label(focus)
            .when_some(parent, |r, on| r.sub(on))
    }

    /// An item of «Уведомления Windows» kept in `alerts.json`: a square tick box, inert while
    /// «Показывать уведомления» is off.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn alert_check(
        &mut self,
        id: &'static str,
        title: &str,
        hint: &str,
        a: &Alerts,
        flag: fn(&mut Alerts) -> &mut bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let on = *flag(&mut a.clone());
        let default = *flag(&mut Alerts::default());
        ui::check_row(id, on, title.to_owned(), p)
            .hint(hint.to_owned())
            .sub(a.show)
            .flips(on, default, cx, move |this, cx, to| this.save_alerts(cx, None, |a| to(flag(a))))
    }

    /// An item of «Уведомления Windows» kept in the window's settings (`window.json`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn app_check(
        &mut self,
        id: &'static str,
        title: &str,
        hint: &str,
        app: &AppSettings,
        show: bool,
        flag: fn(&mut AppSettings) -> &mut bool,
        default: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let on = *flag(&mut app.clone());
        ui::check_row(id, on, title.to_owned(), p)
            .hint(hint.to_owned())
            .sub(show)
            .flips(on, default, cx, move |this, cx, to| this.edit_app(cx, |a| to(flag(a))))
    }

    /// A switch of `alerts.json`, with its changed mark (`parent`: a dependent row).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn alert_switch(
        &mut self,
        id: &'static str,
        title: &str,
        hint: &str,
        a: &Alerts,
        flag: fn(&mut Alerts) -> &mut bool,
        parent: Option<bool>,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let on = *flag(&mut a.clone());
        let default = *flag(&mut Alerts::default());
        ui::switch_row(id, on, title.to_owned(), p, window, cx)
            .hint(hint.to_owned())
            .when_some(parent, |r, on| r.sub(on))
            .flips(on, default, cx, move |this, cx, to| this.save_alerts(cx, None, |a| to(flag(a))))
    }

    /// A switch of the RSS options, with its changed mark.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rss_switch(
        &mut self,
        id: &'static str,
        title: &str,
        hint: &str,
        r: &RssOptions,
        flag: fn(&mut RssOptions) -> &mut bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let on = *flag(&mut r.clone());
        let default = *flag(&mut RssOptions::default());
        ui::switch_row(id, on, title.to_owned(), p, window, cx)
            .hint(hint.to_owned())
            .flips(on, default, cx, move |this, cx, to| this.save_rss(cx, |r| to(flag(r))))
    }

    /// A program started on an event: its command line the whole width, «Обзор…» to pick the
    /// program (its arguments stay), the reason when the app refuses it and a warning about
    /// what it may not get.
    pub(super) fn program_row(
        &mut self,
        prog: Prog,
        saved: Option<String>,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let (id, pick_id, title, hint, placeholder) = match prog {
            Prog::Added => (
                "set-al-on-added",
                "set-al-on-added-pick",
                L("When a torrent is added", "При добавлении раздачи"),
                L(
                    "A program and its parameters, such as C:\\Tools\\notify.exe \"%N\". Empty: off.",
                    "Программа и её параметры, например C:\\Tools\\notify.exe \"%N\". Пусто: выключено",
                ),
                "\"C:\\Tools\\added.exe\" \"%N\" \"%L\"",
            ),
            Prog::Done => (
                "set-al-on-done",
                "set-al-on-done-pick",
                L("When a download finishes", "При завершении загрузки"),
                L(
                    "Such as C:\\Tools\\unpack.cmd \"%F\", where %F is the file or the torrent's folder. Empty: off.",
                    "Например, C:\\Tools\\unpack.cmd \"%F\", где %F это файл или папка раздачи. Пусто: выключено",
                ),
                "\"C:\\Tools\\done.exe\" \"%N\" \"%F\"",
            ),
        };
        let value = saved.clone().unwrap_or_default();
        let (control, error, focus) = match prog {
            Prog::Added => {
                self.a_input(ABox::OnAdded, title, value, placeholder, None, None, false, p, window, cx)
            }
            Prog::Done => {
                let state = self.field(Key::RunOnDone, Some(value), placeholder, window, cx);
                self.titles.insert(Key::RunOnDone, title.into());
                if let Some(t) = self.alerts.pending_done.take() {
                    state.update(cx, |s, cx| s.set_value(t, window, cx));
                }
                let focus = state.read(cx).focus_handle(cx);
                let error = self.fields.get(&Key::RunOnDone).and_then(|f| f.error.clone());
                let boxed = ui::text_box(&state, focus.clone(), focus.is_focused(window), error.is_some(), None, p);
                (boxed, error, focus)
            }
        };
        let browse = ui::button(pick_id, None, L("Choose file…", "Выбрать файл…"), p)
            .on_click(cx.listener(move |this, _, _, cx| this.pick_program(prog, cx)));
        // A program that is gone comes first: what it does with its arguments can wait.
        let gone = saved.as_deref().and_then(|c| self.program_gone(c, cx));
        let caution = saved.as_deref().and_then(bolttorrent_services::program_warning);
        let warning = gone.or_else(|| caution.map(str::to_owned));
        ui::Row::new(id, title)
            .hint(hint)
            .error(error)
            .wide()
            .focus_on_label(focus)
            .control(
                div()
                    .w_full()
                    .row(6.)
                    .child(control)
                    .child(browse),
            )
            .warn(warning)
            .changed(
                saved.is_some(),
                cx.listener(move |this, _, _, cx| this.clear_program(prog, cx)),
            )
    }

    /// «Обзор…» of a program: the program picked replaces the one in its box.
    fn pick_program(&mut self, prog: Prog, cx: &mut Context<Self>) {
        self.pick_path(false, cx, move |this, exe, cx| this.program_picked(prog, exe, cx));
    }

    /// The program `exe` was picked: with the arguments typed in its box, saved, or left in the
    /// box with the reason the app refuses it.
    fn program_picked(&mut self, prog: Prog, exe: String, cx: &mut Context<Self>) {
        let typed = match prog {
            Prog::Added => self.a_text(ABox::OnAdded, cx),
            Prog::Done => self.text_of(Key::RunOnDone, cx),
        };
        let cmd = with_program(&typed, &exe);
        match (prog, bolttorrent_services::check_program(&cmd)) {
            (Prog::Added, Ok(())) => {
                self.alerts.errors.remove(&ABox::OnAdded);
                self.save_alerts(cx, None, move |a| a.run_on_added = Some(cmd));
            }
            (Prog::Done, Ok(())) => {
                self.set_error(Key::RunOnDone, None, cx);
                self.edit_app(cx, move |a| a.run_on_done = Some(cmd));
            }
            (Prog::Added, Err(e)) => {
                self.alerts.errors.insert(ABox::OnAdded, e);
                self.alerts.pending.insert(ABox::OnAdded, cmd);
                cx.notify();
            }
            (Prog::Done, Err(e)) => {
                self.set_error(Key::RunOnDone, Some(e), cx);
                self.alerts.pending_done = Some(cmd);
                cx.notify();
            }
        }
    }

    /// «Вернуть как было» of a program: none is started.
    fn clear_program(&mut self, prog: Prog, cx: &mut Context<Self>) {
        match prog {
            Prog::Added => {
                self.alerts.errors.remove(&ABox::OnAdded);
                self.save_alerts(cx, None, |a| a.run_on_added = None);
            }
            Prog::Done => {
                self.set_error(Key::RunOnDone, None, cx);
                self.edit_app(cx, |a| a.run_on_done = None);
            }
        }
    }

    /// The parameters of the command lines, with what each stands for.
    pub(super) fn params_row(&self, p: &Palette) -> ui::Row {
        // Two columns that fill the row.
        let mut grid = div().w_full().flex().flex_wrap().gap_y(px(3.));
        for (k, v) in parameters() {
            grid = grid.child(
                div()
                    .w(gpui_kit::relative(0.5))
                    .pr(px(12.))
                    .flex()
                    .gap(px(8.))
                    .text(12., 17.)
                    .child(
                        div()
                            .w(px(26.))
                            .flex_shrink_0()
                            .font_family(theme::font_mono())
                            .text_color(p.text)
                            .child(k),
                    )
                    .child(div().rest().text_color(p.text_2).child(v)),
            );
        }
        let note = div()
            // As readable a line as a hint's, a little longer.
            .max_w(px(48. * f32::from(theme::fs(12.5))))
            .text(12.5, 18.)
            .text_color(p.text_2)
            .child(ui::said(L(
                "The values also come as BOLTTORRENT_NAME, BOLTTORRENT_FOLDER, BOLTTORRENT_HASH, BOLTTORRENT_CONTENT, BOLTTORRENT_CATEGORY and BOLTTORRENT_TAGS. cmd.exe, PowerShell and other shells are refused as the program: point it at your own .exe, .cmd or .bat. Script hosts (python, wscript, bash, node…) get names and paths only in these variables, never in their arguments, because they can run an argument as code.",
                "Значения приходят и в\u{a0}переменных BOLTTORRENT_NAME, BOLTTORRENT_FOLDER, BOLTTORRENT_HASH, BOLTTORRENT_CONTENT, BOLTTORRENT_CATEGORY и BOLTTORRENT_TAGS. cmd.exe, PowerShell и другие оболочки программой не принимаются: укажите свой .exe, .cmd или .bat. Интерпретаторы скриптов (python, wscript, bash, node…) получают названия и пути только в\u{a0}этих переменных, не в\u{a0}аргументах: аргумент они могут выполнить как код",
            )));
        ui::Row::new(
            "set-al-params",
            L("Parameters", "Параметры"),
        )
        .hint(L(
            "Case sensitive. Each value stays one argument, even with spaces; quotes around a parameter (\"%N\") work too.",
            "С\u{a0}учётом регистра. Каждое значение остаётся одним аргументом, даже с\u{a0}пробелами; кавычки вокруг параметра, например \"%N\", тоже работают",
        ))
        .keywords("%N %L %G %F %R %D %C %Z %T %I %J %K %H BOLTTORRENT_NAME BOLTTORRENT_FOLDER")
        .wide()
        .control(div().w_full().col().gap(px(10.)).child(grid).child(note))
    }
}
