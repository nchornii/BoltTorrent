//! I2P for Intake in Settings → Network (qBittorrent 5.3: Connection → I2P and the Advanced
//! I2P options): the switch, the SAM bridge, mixed mode, I2P PEX, the tunnels, and what the
//! SAM session is doing with our `.b32.i2p` address. The values come from `Backend::i2p` when
//! the section opens and go back with `set_i2p`; each save says `saved`, so the toast offers
//! «Отменить».

use gpui_kit::{ClipboardItem, Context, StatefulInteractiveElement as _, Window};

use super::{SettingsView, defaults, form::{Form, Look, Record, number}, help::Term, ui};
use crate::{
    api::{Backend, Call, I2pSettings, I2pView},
    i18n::{L, Lf},
    theme::Palette,
};

/// The boxes of the I2P block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum I2pBox {
    Host,
    Port,
    InQty,
    OutQty,
    InLen,
    OutLen,
    InVar,
    OutVar,
}

impl Record for I2pBox {
    type Settings = I2pSettings;
    type View = I2pView;
    const ID: &'static str = "set-i2p-";

    fn form(v: &SettingsView) -> &Form<Self> {
        &v.i2p
    }
    fn form_mut(v: &mut SettingsView) -> &mut Form<Self> {
        &mut v.i2p
    }
    fn settings(view: &mut I2pView) -> &mut I2pSettings {
        &mut view.settings
    }
    fn installed() -> I2pSettings {
        defaults::engine().i2p.clone()
    }
    fn read(b: &dyn Backend) -> Call<I2pView> {
        b.i2p()
    }
    fn write(b: &dyn Backend, s: I2pSettings, _: Option<String>) -> Call<()> {
        b.set_i2p(s)
    }
    fn not_saved() -> &'static str {
        L("Couldn't save the I2P settings", "Не удалось сохранить настройки I2P")
    }

    fn value(self, s: &I2pSettings) -> String {
        match self {
            I2pBox::Host => s.sam_host.clone(),
            I2pBox::Port => s.sam_port.to_string(),
            I2pBox::InQty => s.inbound_quantity.to_string(),
            I2pBox::OutQty => s.outbound_quantity.to_string(),
            I2pBox::InLen => s.inbound_length.to_string(),
            I2pBox::OutLen => s.outbound_length.to_string(),
            I2pBox::InVar => s.inbound_length_variance.to_string(),
            I2pBox::OutVar => s.outbound_length_variance.to_string(),
        }
    }

    fn apply(self, t: &str, s: &mut I2pSettings) -> Result<(), String> {
        use bolttorrent_core::i2p::{LENGTH, QUANTITY, VARIANCE};
        let t = t.trim();
        let q = || number::<u8>(t, QUANTITY.0.into(), QUANTITY.1.into());
        let l = || number::<u8>(t, LENGTH.0.into(), LENGTH.1.into());
        let v = || number::<i8>(t, VARIANCE.0.into(), VARIANCE.1.into());
        match self {
            I2pBox::Host => {
                if t.is_empty() || t.contains(char::is_whitespace) || t.contains(['/', '?', '#']) {
                    return Err(L(
                        "An address or a computer name, like 127.0.0.1",
                        "Нужен адрес или имя компьютера, например 127.0.0.1",
                    )
                    .to_owned());
                }
                s.sam_host = t.to_owned();
            }
            I2pBox::Port => s.sam_port = number(t, 1, 65535)?,
            I2pBox::InQty => s.inbound_quantity = q()?,
            I2pBox::OutQty => s.outbound_quantity = q()?,
            I2pBox::InLen => s.inbound_length = l()?,
            I2pBox::OutLen => s.outbound_length = l()?,
            I2pBox::InVar => s.inbound_length_variance = v()?,
            I2pBox::OutVar => s.outbound_length_variance = v()?,
        }
        Ok(())
    }
}

/// What the block keeps between frames.
pub(super) type I2pPage = Form<I2pBox>;

impl SettingsView {
    pub(super) fn load_i2p(&mut self, cx: &mut Context<Self>) {
        self.load::<I2pBox>(cx);
    }

    /// Network: I2P with its tunnels.
    pub(super) fn i2p_group(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let air = self.air_on(cx);
        let Some(view) = self.i2p.view.clone() else {
            let row = if self.i2p.failed {
                self.retry_row(
                    "set-i2p-retry",
                    L(
                        "Couldn't read the I2P settings",
                        "Не удалось прочитать настройки I2P",
                    ),
                    p,
                    cx,
                    |this, cx| this.load_i2p(cx),
                )
            } else {
                Self::loading_row("set-i2p-loading")
            };
            return ui::Group::new("I2P").intake(air).row(row);
        };
        let (s, st) = (&view.settings, &view.state);
        let on = s.enabled;

        let enable = self
            .form_switch::<I2pBox>(
                "set-i2p-on",
                |s| &mut s.enabled,
                s,
                L("Peers on I2P (experimental)", "Пиры в\u{a0}сети I2P (экспериментально)"),
                L(
                    "Downloads also look for peers on the anonymous I2P network. Needs an I2P router: i2pd, or Java I2P with SAM on.",
                    "Загрузки ищут пиров ещё и в\u{a0}анонимной сети I2P. Нужен маршрутизатор I2P: i2pd или Java I2P с\u{a0}включённым SAM.",
                ),
                p,
                window,
                cx,
            )
            .keywords("i2p sam anonymous network анонимная сеть")
            .help(Term::I2p);

        let mut status = ui::Row::new("set-i2p-state", L("I2P router", "Маршрутизатор I2P"))
            .keywords("b32 address sam адрес")
            .sub(on);
        let keep = L(
            "Your I2P address stays the same: its key is kept in the data folder.",
            "Ваш адрес I2P не меняется: его ключ хранится в\u{a0}папке данных",
        );
        status = if !on {
            status.hint(Lf!("Off. {keep}", "Выключено. {keep}"))
        } else if st.connected {
            let addr = st.b32.clone().unwrap_or_default();
            let ver = st.version.clone().unwrap_or_else(|| "3".to_owned());
            status.hint(Lf!(
                "Connected (SAM {ver}). Your address: {addr}. It stays the same: its key is kept in the data folder.",
                "Подключено (SAM {ver}). Ваш адрес: {addr}. Он не меняется: ключ хранится в папке данных.",
            ))
        } else if let Some(e) = &st.error {
            status.hint(keep).warn(Some(Lf!(
                "Not connected: {e}. Check that the I2P router runs and SAM is on.",
                "Нет связи: {e}. Проверьте, что маршрутизатор I2P запущен и SAM включён.",
            )))
        } else {
            status.hint(Lf!("Connecting to the router… {keep}", "Подключаемся к маршрутизатору… {keep}"))
        };
        if on
            && st.connected
            && let Some(addr) = st.b32.clone()
        {
            status = status.control(
                ui::button(
                    "set-i2p-copy",
                    Some("copy"),
                    L("Copy address", "Скопировать адрес"),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(addr.clone()));
                    let said = Lf!("Copied {addr}", "Скопировано: {addr}");
                    this.model.update(cx, |m, cx| {
                        m.say(said, crate::model::ToastTone::Info, cx)
                    });
                })),
            );
        }

        let host = self
            .form_field(
                I2pBox::Host,
                L("Router address (SAM)", "Адрес маршрутизатора (SAM)"),
                L(
                    "The computer with the I2P router; usually this one, 127.0.0.1.",
                    "Компьютер с\u{a0}маршрутизатором I2P; обычно этот же, 127.0.0.1",
                ),
                "127.0.0.1",
                Look::Text(180.),
                Some(on),
                s,
                p,
                window,
                cx,
            )
            .help(Term::Sam);
        let port = self.form_field(
            I2pBox::Port,
            L("Router port (SAM)", "Порт маршрутизатора (SAM)"),
            L("7656 in i2pd and Java I2P.", "В i2pd и Java I2P это 7656"),
            "7656",
            Look::Num(""),
            Some(on),
            s,
            p,
            window,
            cx,
        );
        let mixed = self
            .form_switch::<I2pBox>(
                "set-i2p-mixed",
                |s| &mut s.mixed_mode,
                s,
                L("I2P and ordinary peers together", "I2P и обычные пиры вместе"),
                L(
                    "I2P and ordinary peers for every download. Off: a download whose trackers are all .i2p uses only I2P, the others never use it.",
                    "I2P и обычные пиры для всех загрузок. Если выключить, загрузка только с\u{a0}трекерами .i2p идёт лишь через I2P, остальные его не используют",
                ),
                p,
                window,
                cx,
            )
            .help(Term::I2pMixed)
            .sub(on);
        let pex = self
            .form_switch::<I2pBox>(
                "set-i2p-pex",
                |s| &mut s.pex,
                s,
                L("I2P peer exchange", "Обмен пирами в\u{a0}I2P"),
                L(
                    "Learn of I2P peers from the I2P peers you are connected to.",
                    "Узнавать о\u{a0}пирах I2P от подключённых пиров I2P",
                ),
                p,
                window,
                cx,
            )
            .sub(on)
            .keywords("pex")
            .help(Term::Pex);
        let mut main = ui::Group::new("I2P")
            .intake(air)
            .icon("ghost")
            .about(L(
                "A hidden network for more privacy. Needs an I2P router of its own",
                "Скрытая сеть для большей приватности. Нужен отдельный маршрутизатор I2P",
            ))
            .row(enable)
            .rows([status, host, port, mixed, pex]);

        let quantity_hint = L(
            "From 1 to 16. More tunnels are steadier and take more traffic.",
            "От 1 до 16. Чем их больше, тем стабильнее связь и больше трафик",
        );
        let length_hint = L(
            "Hops, from 0 to 7. Longer is more anonymous and slower.",
            "Узлов, от 0 до 7. Чем длиннее, тем анонимнее и медленнее",
        );
        let variance_hint = L(
            "From −7 to 7: up to that many hops are added to the length at random (taken away when negative).",
            "От −7 до 7: столько узлов случайно добавляется к длине (при минусе убирается)",
        );
        let rows = [
            (
                I2pBox::InQty,
                L("Inbound tunnels", "Входящих туннелей"),
                quantity_hint,
                "3",
            ),
            (
                I2pBox::OutQty,
                L("Outbound tunnels", "Исходящих туннелей"),
                quantity_hint,
                "3",
            ),
            (
                I2pBox::InLen,
                L("Inbound tunnel length", "Длина входящих туннелей"),
                length_hint,
                "3",
            ),
            (
                I2pBox::OutLen,
                L("Outbound tunnel length", "Длина исходящих туннелей"),
                length_hint,
                "3",
            ),
            (
                I2pBox::InVar,
                L("Inbound length variance", "Разброс длины входящих"),
                variance_hint,
                "0",
            ),
            (
                I2pBox::OutVar,
                L("Outbound length variance", "Разброс длины исходящих"),
                variance_hint,
                "0",
            ),
        ];
        for (b, title, hint, placeholder) in rows {
            let row = self.form_field(b, title, hint, placeholder, Look::Num(""), Some(on), s, p, window, cx);
            main = main.row(row.keywords("i2p tunnel hops туннель узлы").help(Term::Tunnels));
        }

        main
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_installed_passes_the_checks() {
        use I2pBox::*;
        use crate::views::settings::form::installed_passes;
        installed_passes(&[
            Host, Port, InQty, OutQty, InLen, OutLen, InVar, OutVar,
        ]);
    }

    #[test]
    fn boxes_check_what_is_typed() {
        let mut s = I2pSettings::default();
        I2pBox::Port.apply(" 7657 ", &mut s).unwrap();
        assert_eq!(s.sam_port, 7657);
        assert!(I2pBox::Port.apply("0", &mut s).is_err());
        assert!(I2pBox::Host.apply("", &mut s).is_err());
        assert!(I2pBox::Host.apply("http://x/", &mut s).is_err());
        I2pBox::Host.apply("router.lan", &mut s).unwrap();
        assert!(I2pBox::InQty.apply("0", &mut s).is_err());
        I2pBox::OutQty.apply("16", &mut s).unwrap();
        assert!(I2pBox::InLen.apply("8", &mut s).is_err());
        I2pBox::OutLen.apply("0", &mut s).unwrap();
        I2pBox::InVar.apply("−3", &mut s).unwrap();
        assert_eq!(s.inbound_length_variance, -3);
        assert!(I2pBox::OutVar.apply("8", &mut s).is_err());
        s.validate().unwrap();
        let d = I2pSettings::default();
        I2pBox::InVar.copy(&mut s, &d);
        assert_eq!(s.inbound_length_variance, d.inbound_length_variance);
        assert_eq!(s.outbound_quantity, 16, "the other boxes keep their values");
    }
}
