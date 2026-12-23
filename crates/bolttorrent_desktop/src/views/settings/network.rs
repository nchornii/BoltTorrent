//! «Сеть» (Network), one page of «Группы»: the regular network (Intake's session: its port and
//! adapter) and how it finds peers (DHT, UPnP / NAT-PMP with the router's answer, LSD, uTP,
//! encryption), its trackers, embedded tracker and announces (`netx`) and I2P (`i2p`). Last,
//! «Раздача через VPN»: the switch of Air and, once it is on, its adapter, the port for incoming
//! peers, whether peers reach it, and how it finds peers. Only then do the groups say whose they
//! are («↑ Эфир», «↓ Обычная сеть»).
//!
//! The engine calls here (`set_network`, `set_encryption`, `set_ports`, `set_air_adapter`,
//! `set_intake_adapter`) go through `change_engine`, each with the call that puts the old value
//! back.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, AsyncApp, Context, Div, FocusHandle, Focusable as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div,
    prelude::FluentBuilder as _,
};

use super::{Key, SettingsView, advice::advices, defaults, help::Term, ui};
use crate::theme::Words as _;
use crate::{
    api::{AppSettings, Encryption, EngineSettings, IntakeLink, Kind, Link, NetworkSettings, Snapshot},
    i18n::{L, Lf},
    model::{SettingsSection, ToastAction, ToastTone},
    theme::{Palette},
    views::dialogs::{OnPick, select},
};

const ENC: [Encryption; 4] = [
    Encryption::Prefer,
    Encryption::Require,
    Encryption::Allow,
    Encryption::Off,
];

fn enc_label(e: Encryption) -> &'static str {
    match e {
        Encryption::Prefer => L("Prefer encryption", "Предпочитать шифрование"),
        Encryption::Require => L("Encrypted only", "Только с\u{a0}шифрованием"),
        Encryption::Allow => L("Plain unless the peer asks", "Без шифрования, если пир не просит"),
        Encryption::Off => L("Never encrypt", "Не шифровать"),
    }
}

/// The switches of one session's network.
fn net_of(s: &EngineSettings, kind: Kind) -> NetworkSettings {
    if kind == Kind::Air {
        NetworkSettings {
            dht: s.dht,
            utp: s.utp,
            lsd: false,
            upnp: false,
        }
    } else {
        NetworkSettings {
            dht: s.intake_dht,
            utp: s.intake_utp,
            lsd: s.intake_lsd,
            upnp: s.intake_upnp,
        }
    }
}

fn couldnt_change_air() -> &'static str {
    L(
        "Couldn't change the VPN adapter",
        "Не удалось сменить адаптер VPN",
    )
}

fn now_unix() -> u64 {
    crate::clock::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// A state as a row's control: quiet words where a switch would be.
fn state_word(text: &str, p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .text(12.5, 17.)
        .text_color(p.text_3)
        .child(text.to_owned())
}

/// The row of a port that config.toml sets (`key`): what it is and where to change it.
fn fixed_port(row: ui::Row, port: u16, key: &str, p: &Palette) -> ui::Row {
    row.hint(Lf!(
        "Set in config.toml ({key}), so it can't be changed here. Change it there and restart BoltTorrent, or put 0 there to set it here.",
        "Задан в\u{a0}config.toml ({key}), поэтому здесь не меняется. Смените его там и перезапустите BoltTorrent или впишите туда 0, чтобы задавать порт здесь",
    ))
    .control(state_word(&port.to_string(), p))
}

impl SettingsView {
    pub(super) fn load_adapters(&mut self, cx: &mut Context<Self>) {
        let gen_ = self.load_gen;
        let call = self.model.read(cx).backend().adapters();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = call.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                if this.load_gen == gen_ {
                    this.adapters = Some(got);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// What the settings search needs of Network, Privacy and Access before their rows can be
    /// found (they load it when they open).
    pub(super) fn load_net_for_search(&mut self, cx: &mut Context<Self>) {
        if self.adapters.is_none() {
            self.load_adapters(cx);
        }
        if self.net.form.view.is_none() {
            self.load_net_extras(cx);
        }
        if self.i2p.view.is_none() {
            self.load_i2p(cx);
        }
        if self.web.form.view.is_none() {
            self.load_webui(cx);
        }
    }

    /// A row that says the page's settings couldn't be read, with «Повторить».
    pub(super) fn retry_row(
        &self,
        id: &'static str,
        what: &str,
        p: &Palette,
        cx: &mut Context<Self>,
        again: fn(&mut Self, &mut Context<Self>),
    ) -> ui::Row {
        ui::Row::new(id, what.to_owned())
            .error(Some(L(
                "BoltTorrent didn't get them from the engine. Try again in a moment.",
                "Движок их не отдал. Попробуйте ещё раз чуть позже.",
            )))
            .control(
                ui::button(
                    format!("{id}-again"),
                    Some("refresh-cw"),
                    L("Try again", "Повторить"),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| again(this, cx))),
            )
    }

    /// The row of a page whose settings are on their way.
    pub(super) fn loading_row(id: &'static str) -> ui::Row {
        ui::Row::new(id, L("Loading…", "Загрузка…"))
    }

    // ---- the engine's calls, with «Отменить» ---------------------------------------------

    /// Changes the switches of one session's network; «Отменить» puts back the ones that
    /// changed. Built on the switches as they are when it is pressed, not as they were drawn.
    pub(super) fn edit_net(
        &mut self,
        kind: Kind,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut NetworkSettings),
    ) {
        let Some(s) = self.engine(cx) else { return };
        let old = net_of(&s, kind);
        let mut next = old;
        edit(&mut next);
        self.set_net(kind, next, old, cx);
    }

    fn set_net(
        &mut self,
        kind: Kind,
        next: NetworkSettings,
        old: NetworkSettings,
        cx: &mut Context<Self>,
    ) {
        if next == old {
            return;
        }
        let what = if kind == Kind::Air {
            L(
                "Couldn't change the network of VPN seeding",
                "Не удалось изменить сеть раздачи через VPN",
            )
        } else {
            L(
                "Couldn't change the network settings",
                "Не удалось изменить настройки сети",
            )
        };
        self.change_engine(
            what,
            cx,
            move |s| {
                if kind == Kind::Air {
                    (s.dht, s.utp) = (next.dht, next.utp);
                } else {
                    (s.intake_dht, s.intake_utp) = (next.dht, next.utp);
                    (s.intake_lsd, s.intake_upnp) = (next.lsd, next.upnp);
                }
            },
            move |b| b.set_network(kind, next),
            move |this, cx| {
                let Some(s) = this.engine(cx) else { return };
                let now = net_of(&s, kind);
                let back = |now, next, old| if next == old { now } else { old };
                let was = NetworkSettings {
                    dht: back(now.dht, next.dht, old.dht),
                    utp: back(now.utp, next.utp, old.utp),
                    lsd: back(now.lsd, next.lsd, old.lsd),
                    upnp: back(now.upnp, next.upnp, old.upnp),
                };
                this.set_net(kind, was, now, cx)
            },
        );
    }

    /// One session's encryption; «Отменить» puts `old` back.
    pub(super) fn set_enc(&mut self, kind: Kind, mode: Encryption, old: Encryption, cx: &mut Context<Self>) {
        if mode == old {
            return;
        }
        self.change_engine(
            L(
                "Couldn't change encryption",
                "Не удалось сменить шифрование",
            ),
            cx,
            move |s| {
                if kind == Kind::Air {
                    s.air_encryption = mode;
                } else {
                    s.intake_encryption = mode;
                }
            },
            move |b| b.set_encryption(kind, mode),
            move |this, cx| this.set_enc(kind, old, mode, cx),
        );
    }

    /// Air's adapter (None: the one config.toml names); «Отменить» puts `old` back.
    fn set_air_adapter(
        &mut self,
        next: Option<String>,
        old: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if next == old {
            return;
        }
        let (n, shown) = (next.clone(), next.clone());
        self.change_engine(
            couldnt_change_air(),
            cx,
            move |s| s.air_adapter = shown.clone(),
            move |b| b.set_air_adapter(n),
            move |this, cx| this.set_air_adapter(old, next, cx),
        );
    }

    /// An adapter that does not look like a VPN was picked for Air: nothing changes before the
    /// toast's button says so, because Air would announce from the user's own address at once.
    fn ask_plain_adapter(&mut self, name: String, cx: &mut Context<Self>) {
        let text = Lf!(
            "{name} doesn't look like a VPN: through it, peers and trackers would see your ordinary address.",
            "{name} не похож на VPN: через него пиры и\u{a0}трекеры увидят ваш обычный адрес.",
        );
        let use_it = ToastAction::new(L("Use it anyway", "Всё равно выбрать"), move |m, cx| {
            let call = m.backend().set_air_adapter(Some(name.clone()));
            m.act(couldnt_change_air(), call, cx).detach();
        });
        self.model.update(cx, |m, cx| {
            m.toast(text, ToastTone::Error, Some(15), Some(use_it), cx);
        });
    }

    /// The list of adapters for Air: the VPNs first, then the rest, connected ones before the
    /// others. One that is not connected can be picked: Air waits for it.
    fn air_adapter_list(
        &mut self,
        es: &EngineSettings,
        app: &AppSettings,
        unset: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = es.air_adapter.clone();
        let name = now.clone().unwrap_or_else(|| app.interface.clone());
        let mut adapters: Vec<_> = self.adapters.clone().unwrap_or_default();
        // Not Intake's own, and not this computer's loopback: nothing leaves through it.
        adapters.retain(|a| {
            a.air
                || (Some(&a.name) != es.intake_adapter.as_ref()
                    && !a.ipv4.as_ref().is_some_and(|ip| ip.starts_with("127.")))
        });
        adapters.sort_by_key(|a| (!a.vpn, !a.up || a.ipv4.is_none()));
        let mut rows: Vec<(String, Option<(String, bool)>)> = adapters
            .iter()
            .map(|a| {
                let address = match &a.ipv4 {
                    Some(ip) if a.up => format!(" · {ip}"),
                    _ => L(" · not connected", " · не\u{a0}подключён").to_owned(),
                };
                let vpn = if a.vpn { " · VPN" } else { "" };
                (format!("{}{address}{vpn}", a.name), Some((a.name.clone(), a.vpn)))
            })
            .collect();
        let chosen = adapters
            .iter()
            .position(|a| a.air || a.name.eq_ignore_ascii_case(name.trim()))
            .unwrap_or_else(|| {
                // Not among them now: a VPN that takes its adapter away when it is off, or no
                // choice made yet.
                let label = if unset || name.trim().is_empty() {
                    L("Choose an adapter", "Выберите адаптер").to_owned()
                } else {
                    Lf!("{name} · not found", "{name} · не\u{a0}найден")
                };
                rows.insert(0, (label, None));
                0
            });
        let (choices, picks): (Vec<String>, Vec<_>) = rows.into_iter().unzip();
        let pick: OnPick<Self> = Rc::new(move |this: &mut Self, i, _, cx| {
            let Some(Some((name, vpn))) = picks.get(i).cloned() else {
                return;
            };
            if i == chosen {
                return;
            }
            if vpn {
                this.set_air_adapter(Some(name), now.clone(), cx);
            } else {
                this.ask_plain_adapter(name, cx);
            }
        });
        let open = self.menus.open == Some("set-air-adapter-list");
        select(
            "set-air-adapter-list",
            &choices,
            chosen,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            pick,
            open,
        )
    }

    /// The regular network's adapter (None: as Windows routes); «Отменить» puts `old` back.
    pub(super) fn set_adapter(&mut self, next: Option<String>, old: Option<String>, cx: &mut Context<Self>) {
        if next == old {
            return;
        }
        let (n, shown) = (next.clone(), next.clone());
        self.change_engine(
            L(
                "Couldn't change the network adapter",
                "Не удалось сменить сетевой адаптер",
            ),
            cx,
            move |s| s.intake_adapter = shown.clone(),
            move |b| b.set_intake_adapter(n),
            move |this, cx| this.set_adapter(old, next, cx),
        );
    }

    /// Air's port (None: chosen when Air starts); «Отменить» puts `old` back.
    pub(super) fn set_air(&mut self, next: Option<u16>, old: Option<u16>, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        if next == old {
            return;
        }
        let intake = s.intake_port;
        self.change_engine(
            L("Couldn't change the port", "Не удалось сменить порт"),
            cx,
            move |s| s.air_port = next,
            move |b| b.set_ports(next, intake),
            move |this, cx| this.set_air(old, next, cx),
        );
    }

    /// The regular network's port (None: chosen when it starts); «Отменить» puts `old` back. Air's stays.
    pub(super) fn set_intake(&mut self, next: Option<u16>, old: Option<u16>, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        if next == old {
            return;
        }
        let air = s.air_port;
        self.change_engine(
            L("Couldn't change the port", "Не удалось сменить порт"),
            cx,
            move |s| s.intake_port = next,
            move |b| b.set_ports(air, next),
            move |this, cx| this.set_intake(old, next, cx),
        );
    }

    // ---- rows ------------------------------------------------------------------------------

    /// The encryption of one session as a row: its list, the changed mark against the real
    /// default (encrypted first).
    fn enc_row(
        &mut self,
        kind: Kind,
        now: Encryption,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let (id, row_id, hint, default) = if kind == Kind::Air {
            (
                "set-enc-air",
                "set-enc-air-row",
                L(
                    "Makes torrent traffic harder for your provider to spot. “Encrypted only” means fewer peers. Air restarts.",
                    "Мешает провайдеру распознать торрент-трафик. С\u{a0}«Только с\u{a0}шифрованием» пиров меньше. Эфир перезапустится",
                ),
                Encryption::from(defaults::engine().air_encryption),
            )
        } else {
            (
                "set-enc-intake",
                "set-enc-intake-row",
                L(
                    "Makes torrent traffic harder for your provider to spot. “Encrypted only” means fewer peers. Connections start anew.",
                    "Мешает провайдеру распознать торрент-трафик. С\u{a0}«Только с\u{a0}шифрованием» пиров меньше. Соединения начнутся заново",
                ),
                Encryption::from(defaults::engine().intake_encryption),
            )
        };
        let choices: Vec<String> = ENC.iter().map(|e| enc_label(*e).to_owned()).collect();
        let chosen = ENC.iter().position(|e| *e == now).unwrap_or(0);
        let pick: OnPick<Self> = Rc::new(move |this: &mut Self, i, _, cx| {
            if let Some(mode) = ENC.get(i).copied() {
                this.set_enc(kind, mode, now, cx);
            }
        });
        let open = self.menus.open == Some(id);
        let list = select(
            id,
            &choices,
            chosen,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            pick,
            open,
        );
        ui::Row::new(row_id, L("Connection encryption", "Шифрование соединений"))
            .hint(hint)
            .help(Term::Encryption)
            .keywords("mse pe encryption encrypted шифрование")
            .control(list)
            .changed(
                now != default,
                cx.listener(move |this, _, _, cx| this.set_enc(kind, default, now, cx)),
            )
    }

    /// «Раздача через VPN», the last of the page: the switch that turns Air on
    /// (`AppModel::air_on`) and, once it is on, everything Air has to set. Off, the switch is all
    /// there is. While torrents are seeded there it can't be turned off: they have nowhere to go.
    fn air_groups(
        &mut self,
        app: &AppSettings,
        snap: &Snapshot,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Group> {
        let (on, held) = {
            let m = self.model.read(cx);
            (m.air_on(), m.air_torrents())
        };
        let title = L("Seed through a VPN", "Раздавать через VPN");
        let switch = if held > 0 {
            ui::Row::new(crate::model::AIR_ROW, title)
                .hint(Lf!(
                    "Torrents seeded through the VPN: {held}. Remove them first, then this can be turned off.",
                    "Раздач через VPN: {held}. Чтобы выключить, сначала уберите их из\u{a0}списка",
                ))
                .control(div().opacity(0.5).child(ui::switch_at(
                    crate::model::AIR_ROW,
                    true,
                    p,
                    window,
                    cx,
                )))
        } else {
            ui::switch_row(crate::model::AIR_ROW, on, title, p, window, cx)
                .hint(L(
                    "A separate network for your own torrents, “Air”. It uses only the VPN's adapter: if the adapter goes, seeding stops and nothing leaves around the VPN.",
                    "Отдельная сеть для своих раздач, «Эфир»: только через адаптер VPN. Если адаптер пропал, раздача встаёт и мимо VPN ничего не уходит",
                ))
                .on_click(cx.listener(move |this, _, _, cx| this.turn_air(!on, cx)))
                .changed(
                    on != defaults::AIR,
                    cx.listener(|this, _, _, cx| this.turn_air(defaults::AIR, cx)),
                )
        }
        .keywords("air vpn kill switch seed эфир впн раздача свои релизы");
        let group = ui::Group::new(L("Seeding through a VPN", "Раздача через VPN"))
            .icon("radio-tower")
            .about(L(
                "An extra for those who publish torrents of their own",
                "Дополнение для тех, кто выкладывает свои торренты",
            ))
            .row(switch);
        if !on {
            return vec![group];
        }

        let unset = self.model.read(cx).needs_adapter();
        let hint = L(
            "Air seeds only through it and stops when it goes. Air restarts on the one you pick.",
            "Эфир раздаёт только через него, а\u{a0}без него останавливается. После выбора Эфир перезапустится",
        );
        // Bound to an ordinary adapter: say it as long as it lasts.
        let plain = self
            .adapters
            .iter()
            .flatten()
            .find(|a| a.air && a.up && !a.vpn)
            .map(|a| {
                Lf!(
                    "{name} doesn't look like a VPN: peers and trackers see your ordinary address.",
                    "{name} не похож на VPN: пиры и\u{a0}трекеры видят ваш обычный адрес",
                    name = a.name,
                )
            });
        let mut adapter = ui::Row::new(crate::model::ADAPTER_ROW, L("VPN adapter", "Адаптер VPN"))
            .keywords("vpn adapter interface kill switch адаптер впн")
            .help(Term::Adapter);
        adapter = match &snap.link {
            // A first start: say what to do rather than that something went missing.
            Link::Waiting { .. } if unset => adapter.hint(hint).error(Some(
                L(
                    "No adapter chosen: Air won't seed. Turn your VPN on and pick its adapter in the list.",
                    "Адаптер не выбран: Эфир не раздаёт. Включите VPN и\u{a0}выберите его адаптер в\u{a0}списке.",
                )
                .to_owned(),
            )),
            Link::Up { .. } => adapter.hint(hint).warn(plain),
            Link::Waiting { .. } if let Some(q) = &snap.air_question => {
                let vpn = q.now.clone();
                let yes = ui::button("set-air-vpn-yes", Some("check"), crate::health::it_is_mine(), p).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.allow_air_vpn(vpn.clone(), cx));
                    }),
                );
                adapter.hint(hint).error(Some(crate::health::whose_vpn(q))).below(yes)
            }
            Link::Waiting { .. } => adapter.hint(hint).error(Some(
                L(
                    "The adapter is not there: Air stopped. Turn the VPN on or pick another adapter.",
                    "Адаптера нет: Эфир остановлен. Включите VPN или выберите другой адаптер.",
                )
                .to_owned(),
            )),
            Link::Starting { .. } => {
                adapter.hint(L("Looking for the adapter…", "Ищем адаптер…"))
            }
        };
        let list = self.air_adapter_list(s, app, unset, p, window, cx);
        adapter = adapter.control(list);
        let config = app.config_path.clone();
        let more = ui::Row::new(
            "set-config-row",
            L("The rest is in config.toml", "Остальное в config.toml"),
        )
        .hint(L(
            "Air's DNS servers, the port told to trackers, connection timeouts. Applies after BoltTorrent restarts.",
            "DNS-серверы Эфира, порт для трекеров, тайм-ауты соединений. Действует после перезапуска BoltTorrent",
        ))
        .keywords("config.toml dns timeout announce port тайм-аут")
        .control(
            ui::button("set-config", Some("file-text"), L("Show file", "Показать файл"), p).on_click(cx.listener(
                move |this, _, _, cx| {
                    let path = config.clone();
                    this.call(
                        L(
                            "Couldn't open config.toml",
                            "Не удалось открыть config.toml",
                        ),
                        cx,
                        move |b| b.reveal(&path),
                    );
                },
            )),
        );

        let title = L("Port for incoming connections", "Порт для входящих подключений");
        let row = ui::Row::new("set-air-port-row", title)
            .keywords("port forward forwarding incoming порт проброс входящие")
            .help(Term::Port);
        let port = if let Some(n) = s.air_port_fixed {
            fixed_port(row, n, "listen_port", p)
        } else {
            let set = Self::set_air_port;
            let (control, error, focus) =
                self.port_box(Key::AirPort, s.air_port, "51413", "set-air-port", title, set, p, window, cx);
            row.hint(L(
                "Chosen when Air starts, then kept. If your VPN forwards a port to you, enter that one.",
                "Выбирается при старте Эфира и\u{a0}дальше не меняется. Если VPN пробрасывает вам порт, впишите его",
            ))
            .error(error)
            .focus_on_label(focus)
            .control(control)
        };

        let reach = &snap.air_reach;
        let link_up = snap.link.is_up();
        let up_for = reach
            .up_since_unix
            .map(|t| now_unix().saturating_sub(t))
            .unwrap_or(0);
        let (reach_text, reach_bad) = if !link_up {
            (
                L(
                    "Air isn't running: the adapter is not there.",
                    "Эфир не работает: адаптера нет",
                )
                .to_owned(),
                false,
            )
        } else if up_for <= 600 {
            (
                L(
                    "Checking: Air started less than 10 minutes ago.",
                    "Проверяем: Эфир запущен меньше 10\u{a0}минут назад",
                )
                .to_owned(),
                false,
            )
        } else if reach.incoming > 0 {
            (
                Lf!(
                    "Yes: {incoming} incoming connections since Air started.",
                    "Да: {incoming} входящих подключений с\u{a0}запуска Эфира",
                    incoming = reach.incoming,
                ),
                false,
            )
        } else if reach.private_address {
            (
                L(
                    "No one has connected in. The adapter has a private address and nothing forwards a port to it, so peers can't reach you; you can only reach peers whose port is open. Seeding to a tracker needs a VPN that forwards a port to this computer.",
                    "Входящих подключений не было. У адаптера частный адрес, и порт на него никто не пробрасывает: пиры до вас не достучатся, а вы\u{a0}— только до тех, у кого порт открыт. Для раздачи на трекере нужен VPN с пробросом порта на этот компьютер.",
                )
                .to_owned(),
                true,
            )
        } else {
            (
                L(
                    "No one has connected in yet. Check that the port is open on the VPN's side.",
                    "Входящих подключений пока не было. Проверьте, открыт ли порт на стороне VPN",
                )
                .to_owned(),
                true,
            )
        };
        let reach_row = ui::Row::new(
            "set-air-reach",
            L("Can peers reach Air?", "Достучатся ли пиры до Эфира?"),
        )
        .keywords("incoming reachable connectable входящие доступен")
        .help(Term::Reach)
        .map(|r| {
            if reach_bad {
                r.hint(L(
                    "Incoming connections since Air started.",
                    "Входящие подключения с\u{a0}запуска Эфира",
                ))
                .warn(Some(reach_text))
            } else {
                r.hint(reach_text)
            }
        });
        let group = group
            .row(adapter)
            .row(port)
            .row(reach_row)
            .rows([more]);

        // ---- Air · peers -------------------------------------------------------------------
        // Their defaults come from config.toml: no changed mark; the hints say where they come
        // from instead.
        let air_dht = ui::switch_row(
            "set-air-dht",
            s.dht,
            L("Find peers without a tracker (DHT)", "Поиск пиров без трекера (DHT)"),
            p,
            window,
            cx,
        )
        .hint(L(
            "Peers find each other without a tracker. Private torrents don't use it. Air restarts. Until you switch it here, config.toml's value (dht) holds.",
            "Пиры находят друг друга сами, без трекера. Раздачи закрытых трекеров его не используют. Эфир перезапустится. Пока DHT не переключали здесь, действует значение из\u{a0}config.toml (dht)",
        ))
        .help(Term::Dht)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.edit_net(Kind::Air, cx, |n| n.dht = !n.dht)
        }));
        let air_utp = ui::switch_row(
            "set-air-utp",
            s.utp,
            L("UDP connections (uTP)", "Соединения по UDP (uTP)"),
            p,
            window,
            cx,
        )
        .hint(L(
            "In addition to ordinary TCP connections: more peers can connect. Air restarts. Until you switch it here, config.toml's value (utp) holds.",
            "Вдобавок к\u{a0}обычным TCP-соединениям: так подключается больше пиров. Эфир перезапустится. Пока uTP не переключали здесь, действует значение из\u{a0}config.toml (utp)",
        ))
        .help(Term::Utp)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.edit_net(Kind::Air, cx, |n| n.utp = !n.utp)
        }));
        let air_enc = self.enc_row(Kind::Air, s.air_encryption, p, window, cx);
        let air_local = ui::Row::new(
            "set-air-local",
            L("Home network and router (LSD, UPnP)", "Домашняя сеть и роутер (LSD, UPnP)"),
        )
        .hint(L(
            "Air never looks for peers on your home network and never asks the router to open a port: neither would go through the adapter.",
            "Эфир не ищет пиров в\u{a0}домашней сети и не просит роутер открыть порт: ни то, ни другое не пошло бы через адаптер",
        ))
        .keywords("lsd upnp nat-pmp natpmp router роутер проброс")
        .help(Term::Lsd)
        .help(Term::Upnp)
        .control(state_word(L("Never", "Никогда"), p));
        let air_peers = ui::Group::new(L("Finding peers", "Поиск пиров"))
            .air()
            .icon("user-search")
            .about(L(
                "How Air finds the others in a torrent. Any change here restarts Air",
                "Как Эфир находит других участников раздачи. Любое изменение здесь перезапускает Эфир",
            ))
            .rows([air_dht, air_utp, air_enc, air_local]);
        vec![group, air_peers]
    }

    /// Turns seeding through a VPN on or off; «Отменить» puts it back.
    fn turn_air(&mut self, on: bool, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.set_air(on, cx));
        self.saved(move |this, cx| this.turn_air(!on, cx), cx);
    }

    pub(super) fn network(
        &mut self,
        app: &AppSettings,
        snap: &Snapshot,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let d = defaults::engine();
        let air = self.air_on(cx);

        // ---- connection ------------------------------------------------------------------
        let session = ui::Row::new("set-in-session", L("Status", "Состояние"))
            .keywords("session port restart сессия порт перезапуск")
            .when(air, |r| r.help(Term::Networks))
            .map(|r| match &snap.intake_link {
                IntakeLink::Up { .. } => r.hint(L("Running", "Работает")),
                IntakeLink::Error { reason } => r.error(Some(Lf!(
                    "Not working: {reason}",
                    "Не работает: {reason}",
                ))),
                IntakeLink::Starting { .. } => {
                    r.hint(L("Starting…", "Запускается…"))
                }
            });

        let adapters = self.adapters.clone().unwrap_or_default();
        let windows_default = adapters.iter().find(|a| a.default_route).cloned();
        let chosen_vpn = s
            .intake_adapter
            .as_ref()
            .and_then(|n| adapters.iter().find(|a| &a.name == n))
            .is_some_and(|a| a.vpn);
        let on_vpn = s.intake_adapter.is_none() && windows_default.as_ref().is_some_and(|a| a.vpn);
        let adapter_text = match (&s.intake_adapter, &windows_default) {
            (Some(name), _) => Lf!("Traffic goes through {name} only.", "Трафик идёт только через {name}."),
            (None, Some(w)) if w.vpn => crate::i18n::here(Lf!(
                "Windows sends traffic through {name}, a VPN. Pick your Wi-Fi or Ethernet to keep downloads off the VPN.",
                "Windows отправляет трафик через {name}, а это VPN. Выберите Wi-Fi или Ethernet, чтобы загрузки шли мимо VPN.",
                name = w.name,
            )),
            (None, Some(w)) => crate::i18n::here(Lf!(
                "Windows sends traffic through {name}.",
                "Windows отправляет трафик через {name}.",
                name = w.name,
            )),
            (None, None) => L(
                "Windows decides where the traffic goes.",
                "Куда идёт трафик, решает Windows.",
            )
            .to_owned(),
        };
        let adapter_text = if chosen_vpn && s.intake_adapter.is_some() {
            Lf!(
                "{adapter_text} It is a VPN: downloads go through the VPN.",
                "{adapter_text} Это VPN: загрузки идут через VPN.",
            )
        } else {
            adapter_text
        };
        // The list of adapters: Windows' choice first, then each one but Air's own; one without
        // an address can't be picked.
        let mut choices = vec![L("Follow Windows", "Как решит Windows").to_owned()];
        let mut names: Vec<Option<String>> = vec![None];
        for a in adapters
            .iter()
            .filter(|a| !a.air && !a.ipv4.as_ref().is_some_and(|ip| ip.starts_with("127.")))
         {
            let addr = match &a.ipv4 {
                Some(ip) => format!(" · {ip}"),
                None => L(" · not connected", " · не подключён").to_owned(),
            };
            let vpn = if a.vpn { " · VPN" } else { "" };
            choices.push(format!("{}{addr}{vpn}", a.name));
            names.push((a.up && a.ipv4.is_some()).then(|| a.name.clone()));
        }
        let chosen = match &s.intake_adapter {
            None => 0,
            Some(n) => match names.iter().position(|x| x.as_ref() == Some(n)) {
                Some(i) => i,
                None => {
                    choices.push(n.clone());
                    names.push(Some(n.clone()));
                    choices.len() - 1
                }
            },
        };
        let current = s.intake_adapter.clone();
        let picked_names = choices.clone();
        let cur = current.clone();
        let pick: OnPick<Self> = Rc::new(move |this: &mut Self, i, _, cx| {
            let Some(next) = names.get(i) else { return };
            if i > 0 && next.is_none() {
                // An adapter without an address can't carry traffic: say so instead of a pick
                // that silently does nothing.
                let name = picked_names
                    .get(i)
                    .and_then(|c| c.split(" · ").next())
                    .unwrap_or_default()
                    .to_owned();
                let text = Lf!(
                    "{name} isn't connected: it can be picked once it has an address.",
                    "{name} не подключён: его можно выбрать, когда у него появится адрес.",
                );
                this.toast_info(&text, cx);
                return;
            }
            this.set_adapter(next.clone(), cur.clone(), cx);
        });
        let adapter_open = self.menus.open == Some("set-intake-adapter");
        let adapter_select = select(
            "set-intake-adapter",
            &choices,
            chosen,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            pick,
            adapter_open,
        );
        // With Air on, the regular network is there to go around the VPN; without it, a VPN is
        // the user's own business.
        let vpn_warn = air && (on_vpn || chosen_vpn);
        let intake_adapter =
            ui::Row::new("set-in-adapter", L("Network adapter", "Сетевой адаптер"))
                .hint(adapter_text.clone())
                .warn(vpn_warn.then_some(adapter_text))
                .keywords("vpn adapter interface wi-fi ethernet адаптер впн")
                .control(adapter_select)
                .changed(
                    current.is_some(),
                    cx.listener(move |this, _, _, cx| this.set_adapter(None, current.clone(), cx)),
                );
        // The port: the same row as Air's (a box and «Задать»).
        let title = L("Port for incoming peers", "Порт для входящих");
        let row = ui::Row::new("set-in-port-row", title)
            .keywords("port forward forwarding incoming порт проброс входящие");
        let intake_port = if let Some(n) = s.intake_port_fixed {
            fixed_port(row, n, "intake_listen_port", p)
        } else {
            let set = Self::set_intake_port;
            let (control, error, focus) =
                self.port_box(Key::IntakePort, s.intake_port, "6881", "set-in-port", title, set, p, window, cx);
            row.hint(L(
                "Others connect to you through it. Change it only if your router has another port open.",
                "Через него к\u{a0}вам подключаются другие. Меняйте, только если на роутере открыт другой порт",
            ))
            .error(error)
            .focus_on_label(focus)
            .control(control)
        }
        .below_all(advices(self.moved_port(snap, p, cx).into_iter().collect(), p));
        let reach = self.reach_row(s, snap, on_vpn || chosen_vpn, p, cx);
        let intake_link = ui::Group::new(L("Connection", "Подключение"))
            .intake(air)
            .icon("cable")
            .about(if air {
                L(
                    "The regular network goes around the VPN and works without its adapter",
                    "Обычная сеть идёт мимо VPN и работает без его адаптера",
                )
            } else {
                L(
                    "How BoltTorrent gets online. A change here restarts all connections",
                    "Как BoltTorrent выходит в\u{a0}интернет. После изменений все соединения устанавливаются заново",
                )
            })
            .row(session)
            .row(intake_port)
            .rows(reach)
            .row(intake_adapter);

        // ---- peers --------------------------------------------------------------------------
        let net = net_of(s, Kind::Intake);
        let dn = NetworkSettings {
            dht: d.intake_dht,
            utp: d.intake_utp,
            lsd: d.intake_lsd,
            upnp: d.intake_upnp,
        };
        // While a proxy is set, these are off whatever the switch says: told once, over them.
        let proxied = s.intake_proxy.is_some().then(|| {
            ui::Row::new("set-in-proxied", L("A proxy is set", "Задан прокси"))
                .hint(L(
                    "While it is set, DHT, the port on the router, local peers and UDP are off.",
                    "Пока он задан, поиск без трекера, порт на роутере, домашняя сеть и\u{a0}UDP выключены",
                ))
                .control(
                    ui::button("set-in-proxied-go", None, L("Open the proxy", "Открыть прокси"), p).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.lead_to(SettingsSection::Privacy, "set-proxy", window, cx)
                        }),
                    ),
                )
        });
        let switch =
            |id: &'static str,
             title: &str,
             hint: &str,
             on: bool,
             default: bool,
             flip: fn(&mut NetworkSettings),
             reset: fn(&mut NetworkSettings, &NetworkSettings),
             window: &mut Window,
             cx: &mut Context<Self>| {
                ui::switch_row(id, on, title.to_owned(), p, window, cx)
                    .hint(hint.to_owned())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_net(Kind::Intake, cx, flip)
                    }))
                    .changed(
                        on != default,
                        cx.listener(move |this, _, _, cx| {
                            this.edit_net(Kind::Intake, cx, |n| reset(n, &dn))
                        }),
                    )
            };
        let in_dht = switch(
            "set-in-dht",
            L("Find peers without a tracker (DHT, PEX)", "Поиск пиров без трекера (DHT, PEX)"),
            L(
                "More peers, and magnet links work without a tracker. Peers also tell each other about more peers.",
                "Больше пиров, magnet-ссылки работают без трекера. Пиры ещё и рассказывают друг другу о\u{a0}других пирах",
            ),
            net.dht,
            dn.dht,
            |n| n.dht = !n.dht,
            |n, d| n.dht = d.dht,
            window,
            cx,
        )
        .keywords("pex dht")
        .help(Term::Dht)
        .help(Term::Pex);
        let (more, dm) = (s.rules.search_when_slow, d.rules.search_when_slow);
        let in_more = ui::switch_row(
            "set-in-more-peers",
            more,
            L("Look for more peers when a download is slow", "Искать ещё пиров, когда загрузка идёт медленно"),
            p,
            window,
            cx,
        )
        .hint(L(
            "When there is room in the channel and a download gets less than its share of it. It asks a tracker no sooner than that allows.",
            "Когда в\u{a0}канале есть место, а загрузке достаётся меньше её доли. Трекер спрашивает не раньше, чем тот разрешает",
        ))
        .flips(more, dm, cx, |this, cx, to| this.save_rules(cx, |r| to(&mut r.search_when_slow)));
        let in_upnp = switch(
            "set-in-upnp",
            L(
                "Open the port on the router (UPnP)",
                "Открывать порт на роутере (UPnP)",
            ),
            L(
                "Asks your router to open the port, so more peers can connect to you.",
                "Просит роутер открыть порт, чтобы к\u{a0}вам подключалось больше пиров",
            ),
            net.upnp,
            dn.upnp,
            |n| n.upnp = !n.upnp,
            |n, d| n.upnp = d.upnp,
            window,
            cx,
        )
        .keywords("router роутер natpmp")
        .help(Term::Upnp);
        let router = self.router_row(s);
        let in_lsd = switch(
            "set-in-lsd",
            L(
                "Peers on your home network (LSD)",
                "Пиры в\u{a0}домашней сети (LSD)",
            ),
            L(
                "Finds computers on your local network that have the same torrent.",
                "Находит компьютеры в\u{a0}вашей сети с\u{a0}той же раздачей",
            ),
            net.lsd,
            dn.lsd,
            |n| n.lsd = !n.lsd,
            |n, d| n.lsd = d.lsd,
            window,
            cx,
        )
        .keywords("local lan локальная")
        .help(Term::Lsd);
        let in_utp = switch(
            "set-in-utp",
            L("UDP connections (uTP)", "Соединения по UDP (uTP)"),
            L(
                "In addition to ordinary TCP connections: more peers can connect.",
                "Вдобавок к\u{a0}обычным TCP-соединениям: так подключается больше пиров",
            ),
            net.utp,
            dn.utp,
            |n| n.utp = !n.utp,
            |n, d| n.utp = d.utp,
            window,
            cx,
        )
        .help(Term::Utp);
        let in_enc = self.enc_row(Kind::Intake, s.intake_encryption, p, window, cx);
        let intake_peers = ui::Group::new(L("Finding peers", "Поиск пиров"))
            .intake(air)
            .icon("user-search")
            .about(L(
                "How the others in a torrent are found",
                "Как находятся другие участники раздачи",
            ))
            .rows(proxied)
            .row(in_dht)
            .row(in_more)
            .row(in_upnp)
            .rows(router)
            .row(in_enc)
            .rows([in_lsd, in_utp]);

        // ---- trackers, I2P, and the VPN last --------------------------------------------------
        let peers = self.peers_group(app, s, p, window, cx);
        let trackers = self.net_groups(p, window, cx);
        let i2p = [self.i2p_group(p, window, cx)];
        let vpn = self.air_groups(app, snap, s, p, window, cx);

        let mut page = div()
            .col()
            .child(intake_link.build(p))
            .child(intake_peers.build(p))
            .child(peers.build(p));
        for g in trackers.into_iter().chain(i2p).chain(vpn) {
            page = page.child(g.build(p));
        }
        page
    }

    /// The box of a port with the one in use in it, and «Задать», which lights up when another is
    /// typed (`set`, as Enter in the box does): a port is not saved by leaving its box, because
    /// the connections start anew. What is wrong with it, and the box's focus.
    #[allow(clippy::too_many_arguments)]
    fn port_box(
        &mut self,
        key: Key,
        now: Option<u16>,
        example: &str,
        id: &'static str,
        title: &'static str,
        set: fn(&mut Self, &mut Window, &mut Context<Self>),
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, Option<String>, FocusHandle) {
        let value = now.map(|n| n.to_string()).unwrap_or_default();
        let state = self.field(key, Some(value.clone()), example, window, cx);
        let focus = state.read(cx).focus_handle(cx);
        let error = self.fields.get(&key).and_then(|f| f.error.clone());
        let typed = self.text_of(key, cx);
        let other = !typed.trim().is_empty() && typed.trim() != value;
        let button = ui::button_if(id, None, L("Set", "Задать"), other, p).when(other, |b| {
            b.on_click(cx.listener(move |this, _, window, cx| {
                ui::touch(title.into());
                set(this, window, cx)
            }))
        });
        let boxed =
            ui::text_box(&state, focus.clone(), focus.is_focused(window), error.is_some(), Some(96.), p);
        let control = div().row(6.).child(boxed).child(button);
        (control, error, focus)
    }

    /// «Задать» (or Enter in the box): fixes Air's port; one out of range stays in the box with
    /// the error under the row.
    pub(super) fn set_air_port(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        let text = self.text_of(Key::AirPort, cx);
        if text.trim().is_empty() {
            return;
        }
        let Some(n) = super::air_port(&text) else {
            let e = L("A port from 1 to 65535.", "Порт от 1 до 65535.");
            self.set_error(Key::AirPort, Some(e.to_owned()), cx);
            return;
        };
        self.set_error(Key::AirPort, None, cx);
        self.set_air(Some(n), s.air_port, cx);
        cx.notify();
    }

    /// «Задать» of the regular network's port: the number typed, checked.
    pub(super) fn set_intake_port(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        let text = self.text_of(Key::IntakePort, cx);
        if text.trim().is_empty() {
            return;
        }
        let Some(n) = super::air_port(&text) else {
            let e = L("A port from 1 to 65535.", "Порт от 1 до 65535.");
            self.set_error(Key::IntakePort, Some(e.to_owned()), cx);
            return;
        };
        if Some(n) == s.air_port {
            let e = L(
                "Seeding through the VPN uses this port.",
                "Этот порт занят раздачей через VPN.",
            );
            self.set_error(Key::IntakePort, Some(e.to_owned()), cx);
            return;
        }
        self.set_error(Key::IntakePort, None, cx);
        self.set_intake(Some(n), s.intake_port, cx);
        cx.notify();
    }
}
