//! [I1] «Install BoltTorrent»: one click, the facts on tiles; [I2] the options.

use gpui_kit::{ParentElement as _, Styled as _, div, px};

use crate::ui::{
    kit::{self, Btn, Kind, Page, Ui, act},
    state::{Opt, Screen, State},
    words,
};
use bolttorrent_setup::i18n::{L, Lf};

pub fn welcome(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let body = div()
        .flex_1()
        .w_full()
        .flex()
        .flex_col()
        .items_start()
        .child(kit::mark(48.))
        .child(kit::h1(L("Install BoltTorrent", "Установить BoltTorrent"), &p).mt(px(18.)))
        .child(kit::lead(
            L(
                "A torrent client that seeds through your VPN and downloads on the regular network",
                "Торрент-клиент: раздаёт через ваш VPN, качает по обычной сети",
            ),
            &p,
        ))
        .child(
            div()
                .mt_auto()
                .w_full()
                .flex()
                .gap(px(8.))
                .child(kit::fact(L("Space", "Место"), &words::size(s.size), &p).w(px(155.)).flex_shrink_0())
                .child(
                    kit::fact(L("Who for", "Для кого"), L("Just you", "Только вы"), &p)
                        .w(px(155.))
                        .flex_shrink_0(),
                )
                .child(kit::fact(L("Folder", "Папка"), &words::short_path(&s.dir, 2), &p).flex_1()),
        );
    let install = kit::button(
        ui,
        Btn::new("install", L("Install", "Установить"), Kind::Primary),
        act(|v, _, cx| v.install(cx)),
    );
    ui.ctl.primary = Some(0);
    let options = kit::button(
        ui,
        Btn::new("options", L("Options", "Параметры"), Kind::Link),
        act(|v, _, cx| v.go(Screen::Options, cx)),
    );
    ui.ctl.escape = Some(act(|v, window, cx| v.close(window, cx)));
    let mut page = Page::new(body);
    page.buttons = vec![install, options];
    page.fine = s.ours.as_deref().map(|v| {
        kit::fine(
            &Lf!("Version {version}", "Версия {version}", version = words::version(v)),
            None,
            p.text_3,
            &p,
        )
    });
    page
}

/// The text under «Open .torrent files and magnet links».
pub fn assoc_hint(s: &State) -> String {
    match &s.opener {
        Some(name) => Lf!("{name} opens them now", "Сейчас их открывает {name}"),
        None => L(
            "Double-clicking a .torrent opens BoltTorrent",
            "Двойной щелчок по .torrent откроет BoltTorrent",
        )
        .to_owned(),
    }
}

pub fn options(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let room = match s.free {
        Some(free) => Lf!(
            "Needs {size}, free {free}",
            "Нужно {size}, свободно {free}",
            size = words::size(s.size),
            free = words::size(free),
        ),
        None => Lf!("Needs {size}", "Нужно {size}", size = words::size(s.size)),
    };
    let full = s.dir.display().to_string();
    let folder = kit::folder_row(
        ui,
        L("Folder", "Папка"),
        &words::short_path(&s.dir, 4),
        &full,
        &room,
        Some((
            L("Change…", "Изменить…"),
            act(|v, window, cx| v.pick_dir(window, cx)),
        )),
    );
    let rows = [
        (
            Opt::Desktop,
            L("Desktop shortcut", "Ярлык на рабочем столе"),
            L(
                "There is always one in the Start menu",
                "В меню «Пуск» ярлык будет в любом случае",
            )
            .to_owned(),
        ),
        (
            Opt::Autostart,
            L("Start with Windows", "Запускать вместе с Windows"),
            L(
                "Minimized to the tray: seeding goes on, the window stays out of the way",
                "Свёрнутым в трей: раздача идёт, окно не мешает",
            )
            .to_owned(),
        ),
        (
            Opt::Assoc,
            L(
                "Open .torrent files and magnet links",
                "Открывать .torrent и magnet-ссылки",
            ),
            assoc_hint(s),
        ),
    ];
    let mut list = vec![folder];
    for (opt, label, hint) in rows {
        let on = s.is_on(opt);
        list.push(kit::switch_row(
            ui,
            opt,
            label,
            &hint,
            on,
            act(move |v, _, cx| v.toggle(opt, cx)),
        ));
    }
    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .child(kit::h2(L("Install options", "Параметры установки"), &p))
        .child(div().mt(px(16.)).w_full().child(kit::group(list, &p)));
    let install = kit::button(
        ui,
        Btn::new("install", L("Install", "Установить"), Kind::Primary),
        act(|v, _, cx| v.install(cx)),
    );
    ui.ctl.primary = Some(ui.ctl.acts.len() - 1);
    let back = kit::button(
        ui,
        Btn::new("back", L("Back", "Назад"), Kind::Secondary),
        act(|v, _, cx| v.go(Screen::Welcome, cx)),
    );
    ui.ctl.escape = Some(act(|v, _, cx| v.go(Screen::Welcome, cx)));
    let mut page = Page::new(body);
    page.buttons = vec![install, back];
    page.foot_gap = 16.;
    page
}
