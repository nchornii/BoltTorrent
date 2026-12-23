//! «Очередь и раздача» (`SettingsSection::Connections`): Intake's download queue, when finished
//! downloads stop seeding and which of them seed; and `peers_group`, the peers of «Сеть». The rows
//! are in `limits.rs` (`slot_rows`, `queue_extras`, `share_rows`), `rotation.rs` and `peerlist.rs`.

use gpui_kit::{
    Context, Div, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Window, div,
};

use super::{
    Key, Num, SettingsView,
    advice::{Advice, advices},
    defaults,
    help::Term,
    ui,
};
use crate::theme::Words as _;
use crate::{
    api::{AppSettings, EngineSettings, ShareAction},
    i18n::L,
    theme::Palette,
};

/// The ratios of «Раздавать до»; 0 stops a download as soon as it is here, None never stops it.
const RATIOS: [Option<f32>; 6] = [Some(0.0), Some(1.0), Some(1.5), Some(2.0), Some(3.0), None];

/// Which of `RATIOS` a limit is (a limit set elsewhere to another value is none of them).
fn ratio_index(limit: Option<f32>) -> Option<usize> {
    RATIOS.iter().position(|r| match (r, limit) {
        (Some(a), Some(b)) => (a - b).abs() < 0.01,
        (None, None) => true,
        _ => false,
    })
}

impl SettingsView {
    pub(super) fn connections(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let d = defaults::engine();

        let air = self.air_on(cx);
        let queue = ui::Group::new(L("Download queue", "Очередь загрузок"))
            .intake(air)
            .icon("list-ordered")
            .about(L(
                "How many downloads run at once; the rest wait their turn",
                "Сколько загрузок идёт сразу; остальные ждут своей очереди",
            ))
            .row(self.num_row(
                Num::new(
                    Key::Downloads,
                    L("Downloads at once", "Качать одновременно"),
                    Some(s.max_active_downloads),
                )
                .hint(L(
                    "The rest wait in the queue. A forced torrent does not count.",
                    "Остальные ждут в\u{a0}очереди. Запущенные вне очереди не считаются",
                ))
                .empty("3")
                .default(Some(d.max_active_downloads)),
                p,
                window,
                cx,
            ))
            .rows(self.queue_extras(s, p, window, cx));

        let seeds = self.num_row(
            Num::new(
                Key::Seeds,
                L("Seed at once", "Раздавать одновременно"),
                s.max_active_seeds,
            )
            .hint(ui::and_air(
                air,
                L(
                    "Finished downloads over this number wait their turn.",
                    "Готовые загрузки сверх этого числа ждут своей очереди",
                ),
                L(
                    "Seeding through the VPN has no queue.",
                    "У\u{a0}раздачи через VPN очереди нет",
                ),
            ))
            .default(d.max_active_seeds),
            p,
            window,
            cx,
        );
        let ratio = self.ratio_row(s.default_ratio_limit, s.share.action, p, cx);
        let seed_time = self.num_row(
            Num::new(
                Key::SeedTime,
                L("Stop seeding after", "Остановить раздачу через"),
                s.default_seed_time_mins,
            )
            .hint(L(
                "Whichever comes first: the time or the ratio. A torrent's own limit wins.",
                "Сработает то, что раньше: время или рейтинг. Свой предел у\u{a0}раздачи важнее",
            ))
            .unit(L("min", "мин"))
            .empty(L("off", "выключено"))
            .default(d.default_seed_time_mins),
            p,
            window,
            cx,
        )
        .help(Term::SeedTime);
        // The limits and what happens at them; then who seeds while there are too many.
        let (share, out): (Vec<_>, Vec<_>) =
            self.share_rows(s, p, window, cx).into_iter().partition(|r| r.id() != "set-seed-out");
        let stopping = ui::Group::new(L("When to stop seeding", "Когда прекращать раздачу"))
            .intake(air)
            .icon("hourglass")
            .about(ui::and_air(
                air,
                L(
                    "How long a finished download is given to others",
                    "Сколько готовая загрузка раздаётся другим",
                ),
                L(
                    "Seeding through the VPN is not bound by these",
                    "Раздачи через VPN эти правила не касаются",
                ),
            ))
            .row(ratio)
            .row(seed_time)
            .rows(share);
        let seeding = ui::Group::new(L("Seeding queue", "Очередь раздач"))
            .intake(air)
            .icon("upload")
            .about(L(
                "How many finished downloads seed at once and which go first",
                "Сколько готовых загрузок раздаётся сразу и какие идут первыми",
            ))
            .row(seeds)
            .rows(self.rotation_rows(s, p, window, cx))
            .rows(out);

        div()
            .col()
            .child(queue.build(p))
            .child(stopping.build(p))
            .child(seeding.build(p))
    }

    /// Network's «Пиры»: how many, how many are uploaded to, and what the peer tables say of them.
    pub(super) fn peers_group(
        &mut self,
        app: &AppSettings,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let d = defaults::engine();
        ui::Group::new(L("Peers", "Пиры"))
            .icon("handshake")
            .about(L(
                "Peers are other computers with the same torrent. The more of them, the faster it goes and the harder the router works",
                "Пиры: другие компьютеры с той же раздачей. Чем их больше, тем быстрее, но и роутеру тяжелее",
            ))
            .row(self.num_row(
                Num::new(
                    Key::PeersGlobal,
                    L("Peers in total", "Пиров всего"),
                    s.peer_limit_global,
                )
                .hint(L(
                    "Connections to peers across all torrents.",
                    "Соединения с\u{a0}пирами всех раздач вместе",
                ))
                .default(d.peer_limit_global),
                p,
                window,
                cx,
            ).help(Term::Peer))
            .row(self.num_row(
                Num::new(
                    Key::PeersDefault,
                    L("Peers per torrent", "Пиров на раздачу"),
                    s.peer_limit_default,
                )
                .hint(L(
                    "For torrents without a limit of their own; set one in a torrent's details.",
                    "Для раздач без своего предела; свой задаётся в\u{a0}подробностях раздачи",
                ))
                .default(d.peer_limit_default),
                p,
                window,
                cx,
            ))
            .rows(self.slot_rows(s, p, window, cx))
            .rows(self.peer_list(app, p, window, cx))
    }

    /// «Раздавать до»: the ratio new downloads seed to (Tablo's side panel sets the same).
    fn ratio_row(
        &mut self,
        limit: Option<f32>,
        action: ShareAction,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let labels = [
            L("Don't seed", "Не раздавать"),
            L("1.0×", "1,0×"),
            L("1.5×", "1,5×"),
            L("2.0×", "2,0×"),
            L("3.0×", "3,0×"),
            "∞",
        ];
        let now = ratio_index(limit);
        // A limit set elsewhere (the Web UI, the API: 1.2×) is none of these: it shows as a
        // chosen segment of its own, in its place by size, so the row says what is set.
        let mut own = limit.filter(|_| now.is_none());
        let mut control = ui::segmented(p);
        for (i, label) in labels.into_iter().enumerate() {
            if let Some(r) = own
                && RATIOS[i].is_none_or(|v| r < v)
            {
                control = control.child(
                    ui::segment("set-ratio-own", crate::format::ratio(f64::from(r)), true, p)
                        .debug_selector(|| "set-ratio-own".into()),
                );
                own = None;
            }
            let on = now == Some(i);
            let item = ui::segment(SharedString::from(format!("set-ratio-{i}")), label, on, p);
            control = control.child(if on {
                item
            } else {
                item.on_click(cx.listener(move |this, _, _, cx| this.set_ratio(RATIOS[i], cx)))
            });
        }
        let mut advice = Vec::new();
        if limit == Some(0.) {
            // With «Удалить с файлами» a download would be erased the moment it is here.
            if action == ShareAction::RemoveWithFiles {
                advice.push(
                    Advice::warn(L(
                        "“Delete with files” is chosen below: what you download will be erased as soon as it is finished",
                        "Ниже выбрано «Удалить с\u{a0}файлами»: скачанное сотрётся сразу, как только загрузка будет готова",
                    ))
                    .act(
                        ui::button("set-ratio-only-stop", None, L("Only stop", "Только останавливать"), p)
                            .on_click(cx.listener(|this, _, _, cx| {
                                ui::touch(L("When a limit is reached", "Когда предел достигнут").into());
                                this.save_share(cx, |x| x.action = ShareAction::Stop)
                            })),
                    ),
                );
            }
            advice.push(Advice::calm(L(
                "Private trackers count what you give back and may limit those who give nothing",
                "Закрытые трекеры считают отданное и\u{a0}могут ограничить тех, кто ничего не\u{a0}отдаёт",
            )));
        }
        let d = defaults::engine().default_ratio_limit;
        ui::Row::new("set-ratio-row", L("Seed up to ratio", "Раздавать до рейтинга"))
            .keywords("ratio share limit seeding рейтинг ратио предел раздача")
            .hint(if limit == Some(0.) {
                L(
                    "A finished download stops at once: those who still download get nothing more from you.",
                    "Готовая загрузка сразу останавливается: тем, кто ещё качает, вы больше ничего не\u{a0}отдаёте.",
                )
            } else {
                L(
                    "Ratio is uploaded ÷ size: 1.5× sends one and a half times the size. ∞ never stops. A torrent's own limit is in its details.",
                    "Рейтинг показывает, сколько отдано относительно размера: при 1,5× раздача отдаст в полтора раза больше. ∞: не останавливать. Свой предел задаётся в подробностях раздачи.",
                )
            })
            .below_all(advices(advice, p))
            .control(control)
            .help(Term::Ratio)
            .changed(
                ratio_index(limit) != ratio_index(d),
                cx.listener(move |this, _, _, cx| this.set_ratio(d, cx)),
            )
    }

    /// Sets the ratio new downloads seed to («Отменить» puts the old one back).
    pub(super) fn set_ratio(&mut self, r: Option<f32>, cx: &mut Context<Self>) {
        let Some(old) = self.engine(cx).map(|s| s.default_ratio_limit) else {
            return;
        };
        let Some(next) = self.share_try(cx, |t| t.ratio = r) else {
            return;
        };
        self.ask_removals(next, cx, move |this, cx| {
            this.change_engine(
                L(
                    "Couldn't change the ratio limit",
                    "Не удалось сменить предел раздачи",
                ),
                cx,
                move |s| s.default_ratio_limit = r,
                move |b| b.set_default_ratio(r),
                move |this, cx| this.set_ratio(old, cx),
            )
        });
    }
}
