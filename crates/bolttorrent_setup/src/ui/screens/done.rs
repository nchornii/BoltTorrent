//! [I5] installed, [I5u] updated, [M4] repaired, [U3] uninstalled. The tick just stands there.

use gpui_kit::{AnyElement, ParentElement as _, Styled as _, div, px};

use crate::ui::{
    kit::{self, Btn, Kind, Page, Tone, Ui, act},
    state::State,
    theme::Palette,
    words,
};
use bolttorrent_setup::{
    Action,
    i18n::{L, Lf},
};

fn head(title: &str, text: &str, p: &Palette) -> gpui_kit::Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_start()
        .child(kit::tile("check", Tone::Accent, true, p))
        .child(kit::h1(title, p).mt(px(18.)))
        .child(kit::lead(text, p))
}

/// Notes the engine left (a file removed at the next sign-in, something it could not put back).
fn notes(s: &State, p: &Palette) -> Vec<AnyElement> {
    use gpui_kit::IntoElement as _;
    s.notes
        .iter()
        .take(2)
        .map(|n| kit::note(n, None, p).into_any_element())
        .collect()
}

/// «Launch BoltTorrent» + «Close», or «Done» when it runs again already.
fn launch_or_done(s: &State, ui: &mut Ui) -> Vec<AnyElement> {
    if s.relaunched {
        let done = kit::button(
            ui,
            Btn::new("done", L("Done", "Готово"), Kind::Primary),
            act(|v, window, cx| v.close(window, cx)),
        );
        ui.ctl.primary = Some(ui.ctl.acts.len() - 1);
        return vec![done];
    }
    let launch = kit::button(
        ui,
        Btn::new("launch", L("Launch BoltTorrent", "Запустить BoltTorrent"), Kind::Primary),
        act(|v, window, cx| v.launch(window, cx)),
    );
    ui.ctl.primary = Some(ui.ctl.acts.len() - 1);
    let close = kit::button(
        ui,
        Btn::new("close", L("Close", "Закрыть"), Kind::Secondary),
        act(|v, window, cx| v.close(window, cx)),
    );
    vec![launch, close]
}

pub fn done(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let ours = s.ours.as_deref().map(words::version).unwrap_or_default().to_owned();
    let (title, text) = match s.action {
        Action::Repair => {
            let mut parts = Vec::new();
            if s.replaced > 0 {
                parts.push(words::files_replaced(s.replaced));
            }
            if s.fixed.0 {
                parts.push(
                    L("the Start menu shortcut rewritten", "ярлык в меню «Пуск» записан заново").to_owned(),
                );
            }
            if s.fixed.1 {
                parts.push(
                    L("the Settings › Apps entry rewritten", "запись в «Приложениях» записана заново").to_owned(),
                );
            }
            let text = if parts.is_empty() {
                L(
                    "Everything was fine: files intact, entries in place",
                    "Всё было в порядке: файлы целы, записи на месте",
                )
                .to_owned()
            } else {
                capitalize(&parts.join(bolttorrent_lang::numbers::comma()))
            };
            (L("BoltTorrent is repaired", "BoltTorrent восстановлен").to_owned(), text)
        }
        _ if s.upgrade => (
            Lf!("BoltTorrent is updated to {ours}", "BoltTorrent обновлён до {ours}"),
            if s.relaunched {
                L(
                    "Your list and settings are in place. BoltTorrent is running again",
                    "Список раздач и настройки на месте. BoltTorrent снова запущен",
                )
            } else {
                L("Your list and settings are in place", "Список раздач и настройки на месте")
            }
            .to_owned(),
        ),
        _ => (
            L("BoltTorrent is installed", "BoltTorrent установлен").to_owned(),
            L(
                "It's in the Start menu. On first start you'll pick the window style and the network for seeding",
                "Он в меню «Пуск». При первом запуске выберете вид окна и сеть для раздачи",
            )
            .to_owned(),
        ),
    };
    let mut body = head(&title, &text, &p);
    if let Some(name) = &s.assoc_kept {
        let open = kit::link(
            ui,
            "default-apps",
            L("Open Default apps", "Открыть «Приложения по умолчанию»"),
            act(|v, _, cx| v.open_default_apps(cx)),
        );
        body = body.child(kit::note(
            &Lf!(
                "Windows kept .torrent with {name}. You can pick BoltTorrent in Default apps",
                "Windows оставила .torrent за {name}. Выбрать BoltTorrent можно в «Приложениях по умолчанию»",
            ),
            Some(open),
            &p,
        ));
    }
    body = body.children(notes(s, &p));
    let buttons = launch_or_done(s, ui);
    ui.ctl.escape = Some(act(|v, window, cx| v.close(window, cx)));
    let mut page = Page::new(body);
    page.buttons = buttons;
    page
}

pub fn removed(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let text = if s.delete_data && s.data_gone {
        L(
            "Your list and settings are in the Recycle Bin; you can restore them until it's emptied",
            "Список раздач и настройки в корзине: до её очистки их можно вернуть",
        )
        .to_owned()
    } else if let Some(dir) = &s.data_elsewhere {
        let dir = dir.display();
        Lf!(
            "Your list and settings stay in {dir}. A new install picks them up",
            "Список раздач и\u{a0}настройки остались в\u{a0}{dir}. Если установите BoltTorrent снова, он их подхватит",
        )
    } else {
        L(
            "Your list and settings stay in %APPDATA%\\bolttorrent. A new install picks them up",
            "Список раздач и настройки остались в %APPDATA%\\bolttorrent. Если установите BoltTorrent снова, он их подхватит",
        )
        .to_owned()
    };
    let body = head(L("BoltTorrent is uninstalled", "BoltTorrent удалён"), &text, &p).children(notes(s, &p));
    let close = kit::button(
        ui,
        Btn::new("close", L("Close", "Закрыть"), Kind::Primary),
        act(|v, window, cx| v.close(window, cx)),
    );
    ui.ctl.primary = Some(0);
    ui.ctl.escape = Some(act(|v, window, cx| v.close(window, cx)));
    let mut page = Page::new(body);
    page.buttons = vec![close];
    page
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
