//! How the pages of notifications and RSS are read and saved.

use super::*;
use crate::views::after::After as _;

impl SettingsView {
    /// Reads the notification and RSS settings (when either section opens, a search starts,
    /// after a change).
    pub(in crate::views::settings) fn load_alerts(&mut self, cx: &mut Context<Self>) {
        self.alerts.gen_ += 1;
        let gen_ = self.alerts.gen_;
        let b = self.model.read(cx).backend();
        let call: crate::api::Call<(Alerts, RssOptions)> =
            Box::pin(futures::future::try_join(b.alerts(), b.rss_options()));
        cx.after(call, move |this, got, cx| {
            if this.alerts.gen_ == gen_ {
                match got {
                    Ok((a, r)) => {
                        this.alerts.alerts = Some(a);
                        this.alerts.rss = Some(r);
                        this.alerts.failed = false;
                    }
                    Err(_) => {
                        this.alerts.failed =
                            this.alerts.alerts.is_none() || this.alerts.rss.is_none();
                    }
                }
                cx.notify();
            }
        });
    }

    /// «Loading…», or what failed and «Try again».
    pub(super) fn alerts_waiting(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        if self.alerts.failed {
            return div().child(self.read_failed(
                "set-alerts-retry",
                L(
                    "Couldn't read the notification and RSS settings.",
                    "Не удалось прочитать настройки уведомлений и RSS.",
                ),
                p,
                cx,
                |this, cx| this.load_alerts(cx),
            ));
        }
        div().child(ui::cs(L("Loading…", "Загрузка…"), false, p))
    }

    /// Saves the notification settings with one change (`password`: a new SMTP password).
    pub(in crate::views::settings) fn save_alerts(
        &mut self,
        cx: &mut Context<Self>,
        password: Option<String>,
        edit: impl FnOnce(&mut Alerts),
    ) {
        let Some(cur) = self.alerts.alerts.clone() else {
            return;
        };
        let mut next = cur.clone();
        edit(&mut next);
        if next == cur && password.is_none() {
            return;
        }
        self.alerts_changed(cur, next, password, cx);
    }

    /// Sends `next` over `cur`: one save at a time, the newest last (a new password waiting is
    /// kept), and a reading on its way would show the old value. «Отменить» puts the fields
    /// that changed back; a password cannot be put back, so its save shows no toast.
    fn alerts_changed(
        &mut self,
        cur: Alerts,
        mut next: Alerts,
        password: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let undoable = password.is_none();
        if let Some(pw) = &password {
            next.mail.password = (!pw.is_empty()).then(String::new);
        }
        self.alerts.alerts = Some(next.clone());
        self.alerts.gen_ += 1;
        let merge = |(_, old_pw): (Alerts, Option<String>), (new, new_pw): (Alerts, Option<String>)| {
            (new, new_pw.or(old_pw))
        };
        if let Some(job) = self.alerts.turns.ask((next.clone(), password), merge) {
            self.send_alerts(job, cx);
        }
        if undoable {
            let a = self.announce_later(Box::new(move |this: &mut Self, cx: &mut Context<Self>| {
                this.save_alerts(cx, None, move |a| *a = carry(a, &next, &cur))
            }));
            self.alerts.turns.announce(a);
        }
        cx.notify();
    }

    fn send_alerts(&mut self, (next, password): (Alerts, Option<String>), cx: &mut Context<Self>) {
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().set_alerts(next, password);
            m.act(
                L(
                    "Couldn't save the notification settings",
                    "Не удалось сохранить настройки уведомлений",
                ),
                call,
                cx,
            )
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let ok = task.await.is_some();
            let _ = this.update(cx, |this, cx| {
                let (next, said) = this.alerts.turns.done(ok);
                this.say(said, cx);
                match next {
                    Some(job) => this.send_alerts(job, cx),
                    None if !this.alerts.rss_turns.busy() => this.load_alerts(cx),
                    None => {}
                }
            });
        })
        .detach();
    }

    /// Saves the RSS options with one change.
    pub(in crate::views::settings) fn save_rss(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut RssOptions)) {
        let Some(cur) = self.alerts.rss.clone() else {
            return;
        };
        let mut next = cur.clone();
        edit(&mut next);
        if next == cur {
            return;
        }
        self.rss_changed(cur, next, cx);
    }

    /// Sends `next` over `cur`, one save at a time; «Отменить» puts the fields that changed
    /// back.
    fn rss_changed(&mut self, cur: RssOptions, next: RssOptions, cx: &mut Context<Self>) {
        self.alerts.rss = Some(next.clone());
        self.alerts.gen_ += 1;
        if let Some(job) = self.alerts.rss_turns.ask(next.clone(), newest) {
            self.send_rss(job, cx);
        }
        let a = self.announce_later(Box::new(move |this: &mut Self, cx: &mut Context<Self>| {
            this.save_rss(cx, move |r| *r = carry(r, &next, &cur))
        }));
        self.alerts.rss_turns.announce(a);
        cx.notify();
    }

    fn send_rss(&mut self, next: RssOptions, cx: &mut Context<Self>) {
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().set_rss_options(next);
            m.act(
                L(
                    "Couldn't save the RSS settings",
                    "Не удалось сохранить настройки RSS",
                ),
                call,
                cx,
            )
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let ok = task.await.is_some();
            let _ = this.update(cx, |this, cx| {
                let (next, said) = this.alerts.rss_turns.done(ok);
                this.say(said, cx);
                match next {
                    Some(next) => this.send_rss(next, cx),
                    None if !this.alerts.turns.busy() => this.load_alerts(cx),
                    None => {}
                }
            });
        })
        .detach();
    }
}
