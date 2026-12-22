//! qBittorrent 5.3 parity in Speed and Connections: the Quiet mode's own limits, what the rate
//! limits apply to, upload slots and requests per peer, the overall queue cap, slow torrents,
//! the inactive seeding time, what happens at the share limits and "match all". All as rows of
//! the «Группы» pages (`ui`).

use gpui_kit::{AsyncApp, Context, WeakEntity, Window};

use super::{Key, Num, SettingsView, carry, defaults, fmt_num, help::Term, tr, ui};
use crate::{
    api::{EngineSettings, PeerRules, ShareAction, ShareSettings, ShareTry},
    format::speed,
    i18n::{L, Lang, lang},
    theme::Palette,
    views::removals,
};

/// The number boxes of this module.
pub(super) fn owns(key: Key) -> bool {
    matches!(
        key,
        Key::AltUp
            | Key::AltDown
            | Key::Inactive
            | Key::MaxActive
            | Key::SlowDown
            | Key::SlowUp
            | Key::SlowSecs
            | Key::Slots
            | Key::SlotsTorrent
            | Key::PeerRequests
            | Key::RotationInterval
            | Key::RotationMinActive
    )
}

/// The saved value behind one of this module's boxes.
pub(super) fn value(key: Key, s: &EngineSettings) -> Option<u32> {
    match key {
        Key::AltUp => s.alt.up_kib,
        Key::AltDown => s.alt.down_kib,
        Key::Inactive => s.share.inactive_mins,
        Key::MaxActive => s.share.max_active_torrents,
        Key::SlowDown => Some(s.share.slow_down_kib),
        Key::SlowUp => Some(s.share.slow_up_kib),
        Key::SlowSecs => Some(s.share.slow_secs),
        Key::Slots => s.rules.upload_slots,
        Key::SlotsTorrent => s.rules.upload_slots_per_torrent,
        Key::PeerRequests => s.rules.max_peer_requests,
        Key::RotationInterval => Some(s.share.rotation.interval_mins),
        Key::RotationMinActive => Some(s.share.rotation.min_active_mins),
        _ => None,
    }
}

/// (min, max, what to say outside the range) of one of this module's boxes.
pub(super) fn spec(key: Key) -> (u32, u32, String) {
    let whole = |max: u32, empty: (&str, &str)| match lang() {
        Lang::En => format!(
            "Enter a whole number from 1 to {}, or leave it empty {}.",
            fmt_num(max as u64),
            empty.0
        ),
        Lang::Ru => format!(
            "Целое число от 1 до {}, или пусто\u{a0}— {}",
            fmt_num(max as u64),
            empty.1
        ),
    };
    let none = ("for no limit", "без предела");
    let default = ("for the default", "по умолчанию");
    match key {
        Key::Inactive => (
            1,
            525_600,
            match lang() {
                Lang::En => format!(
                    "Enter whole minutes from 1 to {} (a year), or leave it empty.",
                    fmt_num(525_600)
                ),
                Lang::Ru => format!(
                    "Целое число минут от 1 до {} (год), или пусто.",
                    fmt_num(525_600)
                ),
            },
        ),
        Key::MaxActive | Key::Slots | Key::SlotsTorrent => (1, 10_000, whole(10_000, none)),
        Key::PeerRequests => (1, 100_000, whole(100_000, none)),
        Key::SlowDown | Key::SlowUp => (1, 100_000, whole(100_000, default)),
        Key::SlowSecs => (1, 86_400, whole(86_400, default)),
        Key::RotationInterval | Key::RotationMinActive => super::rotation::spec(),
        // AltUp, AltDown: KB/s from 16, like every speed box.
        _ => (
            16,
            10_000_000,
            L(
                "Enter a whole number of KB/s from 16 up, or leave it empty.",
                "Целое число КБ/с от 16, или пусто.",
            )
            .to_owned(),
        ),
    }
}

impl SettingsView {
    /// Saves one of this module's boxes.
    pub(super) fn save_limit_number(&mut self, key: Key, v: Option<u32>, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        let defaults = ShareSettings::default();
        match key {
            Key::AltUp | Key::AltDown => {
                let (up, down) = if key == Key::AltUp {
                    (v, s.alt.down_kib)
                } else {
                    (s.alt.up_kib, v)
                };
                let old = if key == Key::AltUp { s.alt.up_kib } else { s.alt.down_kib };
                self.change_engine(
                    L(
                        "Couldn't change the Quiet mode's limits",
                        "Не удалось сменить пределы режима «Тихо»",
                    ),
                    cx,
                    move |s| {
                        s.alt.up_kib = up;
                        s.alt.down_kib = down;
                    },
                    move |b| b.set_alt_limits(up, down),
                    move |this, cx| this.save_limit_number(key, old, cx),
                );
            }
            Key::Inactive => self.save_share(cx, |x| x.inactive_mins = v),
            Key::MaxActive => self.save_share(cx, |x| x.max_active_torrents = v),
            Key::SlowDown => self.save_share(cx, |x| {
                x.slow_down_kib = v.unwrap_or(defaults.slow_down_kib)
            }),
            Key::SlowUp => {
                self.save_share(cx, |x| x.slow_up_kib = v.unwrap_or(defaults.slow_up_kib))
            }
            Key::SlowSecs => self.save_share(cx, |x| x.slow_secs = v.unwrap_or(defaults.slow_secs)),
            Key::Slots => self.save_rules(cx, |r| r.upload_slots = v),
            Key::SlotsTorrent => self.save_rules(cx, |r| r.upload_slots_per_torrent = v),
            Key::PeerRequests => self.save_rules(cx, |r| r.max_peer_requests = v),
            Key::RotationInterval | Key::RotationMinActive => self.save_rotation_number(key, v, cx),
            _ => {}
        }
    }

    /// The share settings as they are now, with some changed («Отменить» puts the fields that
    /// changed back).
    pub(super) fn save_share(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut ShareSettings),
    ) {
        let Some(s) = self.engine(cx) else { return };
        let mut share = s.share.clone();
        edit(&mut share);
        if share == s.share {
            return;
        }
        let Some(next) = self.share_try(cx, |t| t.share = share.clone()) else {
            return;
        };
        let old = s.share;
        self.ask_removals(next, cx, move |this, cx| {
            let Some(s) = this.engine(cx) else { return };
            let now = carry(&s.share, &old, &share);
            if now != s.share {
                this.send_share(s.share, now, cx);
            }
        });
    }

    /// The global share limits as they are now, with one changed.
    pub(super) fn share_try(
        &self,
        cx: &Context<Self>,
        edit: impl FnOnce(&mut ShareTry),
    ) -> Option<ShareTry> {
        let s = self.engine(cx)?;
        let mut t = ShareTry {
            share: s.share,
            ratio: s.default_ratio_limit,
            seed_time_mins: s.default_seed_time_mins,
            categories: None,
        };
        edit(&mut t);
        Some(t)
    }

    /// Saves global share limits (`save`), after asking about the downloads that `next` would
    /// remove at once (`views::removals`).
    pub(super) fn ask_removals(
        &mut self,
        next: ShareTry,
        cx: &mut Context<Self>,
        save: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        // «Отменить» goes back to limits that were in force a moment ago.
        if self.undoing || !removals::possible(self.model.read(cx), &next) {
            return save(self, cx);
        }
        let name = ui::take_touched();
        let quiet = self.bulk.is_some();
        let answer = self
            .model
            .update(cx, |m, cx| removals::ask(m, next, quiet, cx));
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let go = answer.await;
            let _ = this.update(cx, |this, cx| {
                if go {
                    if let Some(n) = name {
                        ui::touch(n);
                    }
                    save(this, cx);
                    ui::untouch();
                } else {
                    // The number typed goes: the box shows what holds.
                    for key in [Key::Inactive, Key::SeedTime] {
                        if let Some(f) = this.fields.get_mut(&key) {
                            f.synced = None;
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn send_share(&mut self, old: ShareSettings, new: ShareSettings, cx: &mut Context<Self>) {
        let (next, shown) = (new.clone(), new.clone());
        self.change_engine(
            L(
                "Couldn't change the share limits",
                "Не удалось сменить пределы раздачи",
            ),
            cx,
            move |s| s.share = shown.clone(),
            move |b| b.set_share_settings(next),
            move |this, cx| this.save_share(cx, move |x| *x = carry(x, &new, &old)),
        );
    }

    /// The peer rules as they are now, with some changed («Отменить» puts the fields that
    /// changed back).
    pub(super) fn save_rules(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut PeerRules)) {
        let Some(s) = self.engine(cx) else { return };
        let mut rules = s.rules.clone();
        edit(&mut rules);
        if rules == s.rules {
            return;
        }
        self.send_rules(s.rules, rules, cx);
    }

    fn send_rules(&mut self, old: PeerRules, new: PeerRules, cx: &mut Context<Self>) {
        let (next, shown) = (new.clone(), new.clone());
        self.change_engine(
            L(
                "Couldn't change the connection rules",
                "Не удалось сменить правила соединений",
            ),
            cx,
            move |s| s.rules = shown.clone(),
            move |b| b.set_peer_rules(next),
            move |this, cx| this.save_rules(cx, move |r| *r = carry(r, &new, &old)),
        );
    }

    // ---- Speed -------------------------------------------------------------------------------

    /// The Quiet mode's own upload and download limits (qBittorrent's alternative limits).
    pub(super) fn quiet_rows(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let d = &defaults::engine().alt;
        let file_value = speed(s.quiet_upload_bps);
        let up_empty = (s.quiet_upload_bps / 1024).to_string();
        let down_empty = s.download_limit_kib.map_or_else(
            || L("no limit", "без предела").to_owned(),
            |k| k.to_string(),
        );
        let up_hint = crate::i18n::here(tr(
            format!(
                "Switch it with the rocket button in the title bar (Classic: the feather in the toolbar) or Ctrl+Shift+Q. Empty: {file_value} from config.toml."
            ),
            format!(
                "Включается кнопкой с\u{a0}ракетой в\u{a0}заголовке окна (в\u{a0}Классике\u{a0}— с\u{a0}пером на панели кнопок) или Ctrl+Shift+Q. Пусто\u{a0}— {file_value} из config.toml"
            ),
        ));
        vec![
            self.num_row(
                Num::new(
                    Key::AltUp,
                    L("Upload in Quiet mode", "Отдача в\u{a0}тихом режиме"),
                    s.alt.up_kib,
                )
                .hint(up_hint)
                .unit(L("KB/s", "КБ/с"))
                .empty(up_empty)
                .default(d.up_kib),
                p,
                window,
                cx,
            )
            .help(Term::Quiet)
            .keywords(super::speed::LIMIT_WORDS),
            self.num_row(
                Num::new(
                    Key::AltDown,
                    L("Download in Quiet mode", "Загрузка в\u{a0}тихом режиме"),
                    s.alt.down_kib,
                )
                .hint(L(
                    "Empty: the same as at full speed.",
                    "Пусто\u{a0}— как на полной скорости",
                ))
                .unit(L("KB/s", "КБ/с"))
                .empty(down_empty)
                .default(d.down_kib),
                p,
                window,
                cx,
            )
            .keywords(super::speed::LIMIT_WORDS),
        ]
    }

    /// What the rate limits apply to (qBittorrent's "Rate Limits Settings").
    pub(super) fn rate_rules(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        type Flag = fn(&mut PeerRules) -> &mut bool;
        let air = self.air_on(cx);
        let rules: [(&'static str, &str, &str, Flag); 3] = [
            (
                "set-rule-utp",
                L("UDP connections (uTP)", "Соединения по UDP (uTP)"),
                L(
                    "Off: UDP connections are not limited.",
                    "Выключено: соединения по UDP не ограничиваются",
                ),
                |r| &mut r.limit_utp,
            ),
            (
                "set-rule-lan",
                L("Peers on your home network", "Пиры в\u{a0}домашней сети"),
                if air {
                    L(
                        "Off: peers with local addresses (192.168.x.x, 10.x.x.x and the like) are not limited. Seeding through the VPN is always limited: its peers can look local.",
                        "Выключено: пиры с\u{a0}адресами вроде 192.168.x.x и 10.x.x.x не ограничиваются. На раздачу через VPN пределы действуют всегда: её пиры могут выглядеть домашними",
                    )
                } else {
                    L(
                        "Off: peers with local addresses (192.168.x.x, 10.x.x.x and the like) are not limited.",
                        "Выключено: пиры с\u{a0}адресами вроде 192.168.x.x и 10.x.x.x не ограничиваются",
                    )
                },
                |r| &mut r.limit_lan,
            ),
            (
                "set-rule-overhead",
                L("Protocol overhead", "Служебные данные протокола"),
                L(
                    "On: protocol headers count against the limits too.",
                    "Включено: служебные заголовки тоже считаются в\u{a0}пределах скорости",
                ),
                |r| &mut r.limit_overhead,
            ),
        ];
        rules
            .into_iter()
            .map(|(id, title, hint, flag)| {
                let on = *flag(&mut s.rules.clone());
                let default = *flag(&mut defaults::engine().rules.clone());
                let term = match id {
                    "set-rule-utp" => Term::Utp,
                    "set-rule-lan" => Term::LanPeers,
                    _ => Term::Overhead,
                };
                ui::switch_row(id, on, title, p, window, cx)
                    .hint(hint)
                    .help(term)
                    .keywords(super::speed::LIMIT_WORDS)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.save_rules(cx, |r| {
                            let f = flag(r);
                            *f = !*f;
                        })
                    }))
                    .changed(
                        on != default,
                        cx.listener(move |this, _, _, cx| {
                            this.save_rules(cx, move |r| *flag(r) = default)
                        }),
                    )
            })
            .collect()
    }

    // ---- Connections -------------------------------------------------------------------------

    /// Upload slots and requests per peer: rows of «Пиры и слоты».
    pub(super) fn slot_rows(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let d = &defaults::engine().rules;
        vec![
            self.num_row(
                Num::new(
                    Key::Slots,
                    L("Upload to at once: peers in total", "Отдавать одновременно: пиров всего"),
                    s.rules.upload_slots,
                )
                .hint(L(
                    "The other peers wait their turn. Empty: everyone who asks.",
                    "Остальные пиры ждут своей очереди. Пусто\u{a0}— всем, кто просит",
                ))
                .default(d.upload_slots),
                p,
                window,
                cx,
            )
            .help(Term::Slot),
            self.num_row(
                Num::new(
                    Key::SlotsTorrent,
                    L("Upload to at once: peers per torrent", "Отдавать одновременно: пиров на раздачу"),
                    s.rules.upload_slots_per_torrent,
                )
                .default(d.upload_slots_per_torrent),
                p,
                window,
                cx,
            ),
            self.num_row(
                Num::new(
                    Key::PeerRequests,
                    L("Requests from one peer", "Запросов от одного пира"),
                    s.rules.max_peer_requests,
                )
                .hint(L(
                    "Blocks one peer may ask for at once; the rest are dropped. Usually left alone.",
                    "Сколько кусочков один пир может запросить разом; лишние запросы отбрасываются. Обычно не меняют",
                ))
                .default(d.max_peer_requests),
                p,
                window,
                cx,
            )
            .help(Term::Requests),
        ]
    }

    /// The overall queue cap and the slow-torrent exemption with its thresholds (after
    /// «Качать одновременно»).
    pub(super) fn queue_extras(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let share = s.share.clone();
        let d = defaults::engine().share.clone();
        let slow = share.skip_slow;
        vec![
            self.num_row(
                Num::new(
                    Key::MaxActive,
                    L("Torrents at once, in total", "Всего раздач одновременно"),
                    share.max_active_torrents,
                )
                .hint(L(
                    "Downloads and seeds together; the separate limits still apply.",
                    "Загрузки и раздачи вместе; отдельные пределы тоже действуют",
                ))
                .default(d.max_active_torrents),
                p,
                window,
                cx,
            ),
            ui::switch_row(
                "set-slow",
                slow,
                L("Slow torrents don't hold the queue", "Медленные не занимают очередь"),
                p,
                window,
                cx,
            )
            .hint(L(
                "A torrent slower than both rates below for longer than the time below makes room for the next one.",
                "Раздача медленнее обоих порогов ниже дольше заданного времени уступает место следующей",
            ))
            .help(Term::Slow)
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_share(cx, |x| x.skip_slow = !x.skip_slow)
            }))
            .changed(
                slow != d.skip_slow,
                cx.listener(move |this, _, _, cx| {
                    this.save_share(cx, move |x| x.skip_slow = d.skip_slow)
                }),
            ),
            self.num_row(
                Num::new(
                    Key::SlowDown,
                    L("Download slower than", "Загрузка медленнее"),
                    Some(share.slow_down_kib),
                )
                .unit(L("KB/s", "КБ/с"))
                .empty("2")
                .sub(slow)
                .default(Some(d.slow_down_kib)),
                p,
                window,
                cx,
            ),
            self.num_row(
                Num::new(
                    Key::SlowUp,
                    L("Upload slower than", "Отдача медленнее"),
                    Some(share.slow_up_kib),
                )
                .unit(L("KB/s", "КБ/с"))
                .empty("2")
                .sub(slow)
                .default(Some(d.slow_up_kib)),
                p,
                window,
                cx,
            ),
            self.num_row(
                Num::new(
                    Key::SlowSecs,
                    L("For longer than", "Дольше, чем"),
                    Some(share.slow_secs),
                )
                .unit(L("s", "с"))
                .empty("60")
                .sub(slow)
                .default(Some(d.slow_secs)),
                p,
                window,
                cx,
            ),
        ]
    }

    /// The idle time, the action at the limits, "match all" and whether finished downloads
    /// connect out: the last rows of «Раздача после загрузки».
    pub(super) fn share_rows(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let share = s.share.clone();
        let d = defaults::engine();
        let (ds, dr) = (d.share.clone(), d.rules.clone());
        let action = ui::choice(
            "set-share-action",
            &[
                (ShareAction::Stop, L("Stop", "Остановить")),
                (ShareAction::Remove, L("Remove from list", "Убрать из списка")),
                (ShareAction::RemoveWithFiles, L("Delete with files", "Удалить с\u{a0}файлами")),
                (ShareAction::SuperSeed, L("Super seed", "Суперсид")),
            ],
            share.action,
            p,
            |a| Box::new(cx.listener(move |this, _, _, cx| this.save_share(cx, move |x| x.action = a))),
        );
        let outgoing = s.rules.seeding_outgoing;
        vec![
            self.num_row(
                Num::new(
                    Key::Inactive,
                    L("Stop when idle for", "Остановить при простое"),
                    share.inactive_mins,
                )
                .hint(L(
                    "If nothing was uploaded for this many minutes. Whichever comes first: this or the limits above.",
                    "Если столько минут ничего не отдано. Сработает то, что раньше: простой или пределы выше",
                ))
                .unit(L("min", "мин"))
                .empty(L("off", "выключено"))
                .default(ds.inactive_mins),
                p,
                window,
                cx,
            ),
            ui::Row::new("set-share-action-row", L("When a limit is reached", "Когда предел достигнут"))
                .help(Term::SuperSeed)
                .hint(L(
                    "“Delete with files” erases what was downloaded. Super seed hands out one piece per peer so a new torrent spreads faster. A torrent can choose otherwise.",
                    "«Удалить с\u{a0}файлами» стирает скачанное. Суперсид отдаёт по кусочку разным пирам, чтобы новая раздача быстрее разошлась. У\u{a0}раздачи может быть своё действие.",
                ))
                .control(action)
                .changed(
                    share.action != ds.action,
                    cx.listener(move |this, _, _, cx| {
                        this.save_share(cx, move |x| x.action = ds.action)
                    }),
                ),
            ui::switch_row(
                "set-share-all",
                share.match_all,
                L("Only when every limit is reached", "Только когда достигнуты все пределы"),
                p,
                window,
                cx,
            )
            .hint(L(
                "Off: the first limit reached is enough. On: the ratio, the seeding time and the idle time that are set must all be reached.",
                "Выключено\u{a0}— хватает первого достигнутого предела. Включено\u{a0}— нужны все заданные: рейтинг, время раздачи и простой",
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_share(cx, |x| x.match_all = !x.match_all)
            }))
            .changed(
                share.match_all != d.share.match_all,
                cx.listener(move |this, _, _, cx| {
                    this.save_share(cx, |x| x.match_all = defaults::engine().share.match_all)
                }),
            ),
            ui::switch_row(
                "set-seed-out",
                outgoing,
                L("Finished downloads connect to peers", "Готовые загрузки сами подключаются к\u{a0}пирам"),
                p,
                window,
                cx,
            )
            .hint(ui::and_air(
                self.air_on(cx),
                L(
                    "Off: finished downloads only take incoming connections.",
                    "Выключено\u{a0}— готовые загрузки только принимают входящие соединения",
                ),
                L(
                    "Seeding through the VPN always connects: it would find almost no peers otherwise.",
                    "Раздача через VPN подключается всегда: иначе она почти не найдёт пиров",
                ),
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_rules(cx, |r| r.seeding_outgoing = !r.seeding_outgoing)
            }))
            .changed(
                outgoing != dr.seeding_outgoing,
                cx.listener(move |this, _, _, cx| {
                    this.save_rules(cx, move |r| r.seeding_outgoing = dr.seeding_outgoing)
                }),
            ),
        ]
    }
}
