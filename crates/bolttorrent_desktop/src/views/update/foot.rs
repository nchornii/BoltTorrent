//! The foot of the news: what happens next in one line, and the button that does it. Its button
//! keeps its place and its width from «Скачать» to «Обновить и перезапустить», so a hand that waits
//! over it does not miss.

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, relative,
};

use crate::theme::Words as _;
use crate::{
    api::{UpdateMode, UpdatePhase, UpdatePlace},
    format::{bytes, percent},
    i18n::{L, Lf},
    model::AppModel,
    theme::{self, Palette},
    views::{
        dialogs::{Btn, Size, btn, svg_btn, tip},
        settings::updates::{fault_words, package_words},
        tablo::figures_width,
    },
};

use super::{
    news::NewsView,
    say::{Say, Trouble},
};

/// Where the new version is taken by hand.
pub fn release_page(m: &AppModel) -> String {
    let v = m.update.found.as_ref().map_or(&m.update.current, |f| &f.version);
    bolttorrent_services::update::release_page(v)
}

/// System Settings → Privacy & Security → App Management.
const APP_MANAGEMENT: &str =
    "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_AppBundles";

fn restart_words() -> &'static str {
    L("Update and restart", "Обновить и\u{a0}перезапустить")
}

impl NewsView {
    pub(super) fn foot(
        &self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let m = self.model.read(cx);
        let (v, say) = (&m.update, m.update_say());
        let Some(found) = &v.found else {
            return Vec::new();
        };
        let auto = m.update_mode() == UpdateMode::Auto;
        let installing = v.phase == UpdatePhase::Installing;
        let portable = v.place == UpdatePlace::Portable;
        let fault = v.fault.as_ref().map(fault_words);
        let later = |hint: &'static str| {
            btn("news-later", Btn::Quiet, Size::Md, None, L("Later", "Позже"), false, p)
                .tooltip(tip(hint))
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .into_any_element()
        };
        let by_hand = |kind: Btn| {
            let page = release_page(m);
            svg_btn(
                "news-page",
                kind,
                Size::Md,
                "external-link",
                L("Download from GitHub", "Скачать с\u{a0}GitHub"),
                false,
                p,
            )
            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&page)))
            .into_any_element()
        };
        let wide = 28.
            + figures_width(window, restart_words(), theme::fs(13.), FontWeight::SEMIBOLD).ceil();
        let go = |id: &'static str, label: String, on: bool| {
            btn(id, Btn::Primary, Size::Md, None, label, !on, p)
                .min_w(px(wide))
                .justify_center()
        };

        let (words, bad, buttons): (String, bool, Vec<AnyElement>) = match &say {
            _ if installing => (
                will_happen().into(),
                false,
                vec![go("news-go", L("Restarting…", "Перезапускаем…").into(), false).into_any_element()],
            ),
            // The new version comes after it has been moved.
            Say::Trouble(Trouble::Image { .. }, _) => (
                L(
                    "BoltTorrent runs from the disk image and can't update itself there.",
                    "BoltTorrent запущен с\u{a0}образа диска и\u{a0}обновляться там не\u{a0}может.",
                )
                .into(),
                true,
                vec![
                    btn(
                        "news-move",
                        Btn::Primary,
                        Size::Md,
                        None,
                        L("Install…", "Установить…"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.open_news(cx));
                    }))
                    .into_any_element(),
                ],
            ),
            Say::Trouble(Trouble::NoRight, _) => (
                L(
                    "BoltTorrent may not change its own files in this folder. Download the new version and install it yourself.",
                    "BoltTorrent не\u{a0}может менять свои файлы в\u{a0}этой папке. Скачайте новую версию и\u{a0}поставьте её сами.",
                )
                .into(),
                true,
                vec![by_hand(Btn::Primary)],
            ),
            // A Mac's own switch decides it.
            Say::Trouble(Trouble::Refused, _) if theme::on_mac() => (
                fault.unwrap_or_default(),
                true,
                vec![
                    btn(
                        "news-allow",
                        Btn::Quiet,
                        Size::Md,
                        None,
                        L("Open System Settings", "Открыть настройки"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.open_url(APP_MANAGEMENT)))
                    .into_any_element(),
                    go("news-go", L("Try again", "Попробовать ещё раз").into(), true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| m.install_update(cx));
                        }))
                        .into_any_element(),
                ],
            ),
            Say::Trouble(Trouble::Refused | Trouble::Failed, _) => (
                fault.unwrap_or_else(|| {
                    L(
                        "This version would not install twice. Download it and install it yourself.",
                        "Эта версия два раза не\u{a0}установилась. Скачайте её и\u{a0}поставьте сами.",
                    )
                    .into()
                }),
                true,
                vec![
                    btn(
                        "news-again",
                        Btn::Quiet,
                        Size::Md,
                        None,
                        L("Try again", "Попробовать ещё раз"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.install_update(cx));
                    }))
                    .into_any_element(),
                    by_hand(Btn::Primary),
                ],
            ),
            Say::Ready(_) => (
                fault.clone().unwrap_or_else(|| will_happen().into()),
                fault.is_some(),
                vec![
                    later(if auto {
                        L(
                            "BoltTorrent updates by itself when you quit it",
                            "BoltTorrent обновится сам, когда вы из\u{a0}него выйдете",
                        )
                    } else {
                        L(
                            "The button stays in the title bar",
                            "Кнопка останется в\u{a0}заголовке окна",
                        )
                    }),
                    go("news-go", restart_words().into(), true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| m.install_update(cx));
                        }))
                        .into_any_element(),
                ],
            ),
            Say::Coming(_, part) => {
                let (done, total) = match v.phase {
                    UpdatePhase::Downloading { done, total } => (done, total),
                    _ => (0, found.size),
                };
                let (done, total) = (bytes(done), bytes(total));
                let mut buttons = Vec::new();
                // What downloads by itself would begin again in a minute.
                if !auto {
                    buttons.push(
                        btn("news-cancel", Btn::Quiet, Size::Md, None, L("Cancel", "Отменить"), false, p)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.update(cx, |m, cx| m.cancel_update(cx));
                            }))
                            .into_any_element(),
                    );
                }
                buttons.push(filling(*part, wide, p));
                (
                    Lf!(
                        "{done} of {total} downloaded. You can close this window, the download goes on.",
                        "Скачано {done} из\u{a0}{total}. Можно закрыть это окно, загрузка продолжится.",
                    ),
                    false,
                    buttons,
                )
            }
            _ if portable => (
                L(
                    "This is a portable copy: download the new one and replace the files.",
                    "Эта копия переносная: скачайте новую и\u{a0}замените файлы.",
                )
                .into(),
                false,
                vec![by_hand(Btn::Primary)],
            ),
            _ if let UpdatePlace::Package(from) = v.place => {
                (package_words(from).into(), false, vec![by_hand(Btn::Primary)])
            }
            _ => (
                fault.clone().unwrap_or_else(|| {
                    L(
                        "It downloads in the background. You choose when to restart.",
                        "Скачается в\u{a0}фоне. Когда перезапустить, решаете вы.",
                    )
                    .into()
                }),
                fault.is_some(),
                vec![
                    later(L(
                        "The button stays in the title bar",
                        "Кнопка останется в\u{a0}заголовке окна",
                    )),
                    go(
                        "news-go",
                        {
                            let size = bytes(found.size);
                            Lf!("Download, {size}", "Скачать, {size}")
                        },
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.download_update(cx));
                    }))
                    .into_any_element(),
                ],
            ),
        };

        let line = div()
            .debug_selector(|| "news-line".into())
            .rest()
            .row(8.)
            .text(12.5, 17.)
            .text_color(if bad { p.text } else { p.text_2 })
            .when(bad, |d| d.child(theme::svg_icon_as("triangle-alert", 16., p.amber, true)))
            .child(div().min_w_0().child(words));
        std::iter::once(line.into_any_element()).chain(buttons).collect()
    }
}

fn will_happen() -> &'static str {
    L(
        "BoltTorrent closes for a few seconds, then downloads carry on",
        "BoltTorrent закроется на\u{a0}несколько секунд, загрузки продолжатся",
    )
}

/// The button while the version is on its way: it fills from the left, as much as is here.
fn filling(part: f32, wide: f32, p: &Palette) -> AnyElement {
    let share = percent(f64::from(part));
    let label = Lf!("Downloading {share}", "Скачиваем {share}");
    let r = theme::r(6.);
    div()
        .id("news-go")
        .debug_selector(|| "news-filling".into())
        .relative()
        .flex_shrink_0()
        .h(px(32.))
        .px(px(14.))
        .min_w(px(wide))
        .rounded(r)
        .bg(p.raise_2)
        .middle()
        .text(13., 13.)
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(theme::tnum())
        .text_color(p.text)
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(relative(part.clamp(0.02, 1.)))
                .rounded_l(r)
                .when(part > 0.98, |d| d.rounded_r(r))
                .bg(p.k.opacity(if p.dark { 0.30 } else { 0.22 })),
        )
        .child(div().relative().child(label))
        .into_any_element()
}
