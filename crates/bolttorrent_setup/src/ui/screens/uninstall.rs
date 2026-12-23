//! [U1] «Uninstall BoltTorrent?» as «Опись»: every change it takes back is a row, in the order it
//! runs; what stays is said aside, and the list and settings stay unless the box is ticked (then
//! they go to the Recycle Bin, never deleted for good). Downloaded files are never touched.

use gpui_kit::{ParentElement as _, Styled as _, div, px};

use crate::ui::{
    kit::{self, Btn, Cell, Control, Kind, Line, Page, Tone, Ui, act},
    state::{Screen, State},
    theme::Palette,
    words,
};
use bolttorrent_setup::{i18n::{L, Lf}, plan::Step};

/// `%APPDATA%\bolttorrent · 1,8 МБ`.
pub fn data_detail(s: &State) -> String {
    match s.data {
        Some(d) => format!("%APPDATA%\\bolttorrent · {}", words::size(d.bytes)),
        None => "%APPDATA%\\bolttorrent".to_owned(),
    }
}

/// The warning under a ticked box.
fn data_warning(s: &State) -> String {
    let size = s.data.map(|d| words::size(d.bytes)).unwrap_or_default();
    let what = match s.data.and_then(|d| d.seeds) {
        Some(n) => Lf!("{seeds}, settings and logs", "{seeds}, настройки и журнал", seeds = words::seeds(n)),
        None => L("Your list, settings and logs", "Список раздач, настройки и журнал").to_owned(),
    };
    // the folder is named in the row already
    Lf!(
        "{what} ({size}) go to the Recycle Bin. A new install will start with an empty list",
        "{what} ({size}) уйдут в корзину. После переустановки BoltTorrent начнёт с пустого списка",
    )
}

/// The rows of what uninstall takes back, in the order the engine runs it. With `states` (U2)
/// each row ticks off as its steps pass, and closing an open BoltTorrent leads.
pub fn removal_lines(s: &State, states: bool, pal: &Palette) -> Vec<Line> {
    let p = &s.progress;
    let cell = |steps: &[Step]| -> Cell {
        if !states {
            return Cell::None;
        }
        if steps.iter().all(|x| p.done.contains(x)) && !steps.is_empty() {
            Cell::Done
        } else if p.step.is_some_and(|x| steps.contains(&x)) {
            if steps.contains(&Step::CloseApp) {
                Cell::Spin
            } else {
                Cell::Running
            }
        } else {
            Cell::Waiting
        }
    };
    let mut out = Vec::new();
    if states && s.was_open {
        out.push(
            Line::new("power", L("Close the running BoltTorrent", "Закрыть открытый BoltTorrent"))
                .detail(L("its list is saved", "список сохранится"))
                .cell(cell(&[Step::CloseApp])),
        );
    }
    let c = &s.current;
    if c.torrent || c.magnet {
        let back = s
            .previous
            .as_ref()
            .map(|n| Lf!("back to {n}", "вернём {n}"))
            .unwrap_or_default();
        out.push(
            Line::new("magnet", L(".torrent and magnet links", ".torrent и magnet-ссылки"))
                .detail(back)
                .cell(cell(&[Step::HandBack])),
        );
    }
    if c.autostart {
        out.push(
            Line::new("power", L("Start with Windows", "Запуск вместе с Windows"))
                .detail("HKCU\\…\\Run")
                .cell(cell(&[Step::RemoveAutostart])),
        );
    }
    out.push(
        Line::new(
            "layout-grid",
            if c.desktop_shortcut {
                L("Start menu and desktop shortcuts", "Ярлыки в «Пуске» и на рабочем столе")
            } else {
                L("Start menu shortcut", "Ярлык в меню «Пуск»")
            },
        )
        .detail("BoltTorrent.lnk")
        .cell(cell(&[Step::RemoveShortcuts])),
    );
    out.push(
        Line::new("app-window", L("Settings › Apps entry", "Запись в «Приложениях»"))
            .cell(cell(&[Step::RemoveAppsEntry])),
    );
    if states && s.delete_data && s.data.is_some() {
        out.push(
            Line::new("list", L("Your list and settings → Recycle Bin", "Список и настройки → в корзину"))
                .detail(data_detail(s))
                .icon_color(pal.amber)
                .cell(cell(&[Step::DeleteData])),
        );
    }
    out.push(
        Line::new("package", L("Program", "Программа"))
            .detail(format!(
                "{} · {}",
                words::short_path(&s.dir, 4),
                words::size(s.installed_size.max(1))
            ))
            .cell(cell(&[Step::RemoveFiles])),
    );
    out
}

pub fn page(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let gone: Vec<_> = removal_lines(s, false, &p)
        .into_iter()
        .map(|l| kit::line(l, &p, true))
        .collect();
    let files = kit::line(
        Line::new("download", L("Downloaded and seeded files", "Скачанные и раздаваемые файлы"))
            .detail(L("never deleted", "никогда не удаляются"))
            .icon_color(p.ok),
        &p,
        true,
    );
    let elsewhere = s.data_elsewhere.as_ref().map(|dir| {
        kit::line(
            Line::new("list", L("Your list and settings", "Список раздач и настройки"))
                .detail(words::short_path(dir, 4)),
            &p,
            true,
        )
    });
    let data_row = s.data.filter(|_| elsewhere.is_none()).map(|_| {
        let on = s.delete_data;
        // the size first: the tick box takes the end of the row
        let detail = match s.data {
            Some(d) => format!("{} · %APPDATA%\\bolttorrent", words::size(d.bytes)),
            None => data_detail(s),
        };
        let mut l = Line::new("list", L("Your list and settings", "Список раздач и настройки"))
            .detail(detail);
        if on {
            l = l.icon_color(p.amber).below(data_warning(s), p.amber);
        }
        kit::line_control(
            ui,
            "delete-data",
            l,
            Control::Tick {
                on,
                word: L("delete", "удалить").to_owned(),
                color: p.red,
            },
            L("Also delete my list and settings", "Также удалить список раздач и настройки"),
            act(|v, _, cx| v.toggle_delete_data(cx)),
        )
    });
    let mut groups = vec![(L("Removed", "Уберём"), gone)];
    match (data_row, s.delete_data) {
        (Some(row), true) => {
            groups.push((L("To the Recycle Bin", "В корзину"), vec![row]));
            groups.push((L("Left as is", "Не трогаем"), vec![files]));
        }
        (Some(row), false) => groups.push((L("Left as is", "Не трогаем"), vec![row, files])),
        (None, _) => {
            let rows = elsewhere.into_iter().chain([files]).collect();
            groups.push((L("Left as is", "Не трогаем"), rows));
        }
    }
    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .child(kit::titled(
            kit::tile("trash", Tone::Red, false, &p),
            L("Uninstall BoltTorrent?", "Удалить BoltTorrent?"),
            &p,
        ))
        .child(div().mt(px(14.)).w_full().child(kit::ledger(groups, &p)));
    let remove = kit::button(
        ui,
        Btn::new(
            "uninstall",
            if s.delete_data {
                L("Uninstall and delete data", "Удалить всё")
            } else {
                L("Uninstall", "Удалить")
            },
            Kind::Danger,
        ),
        act(|v, _, cx| v.uninstall(cx)),
    );
    let primary = ui.ctl.acts.len() - 1;
    ui.ctl.primary = Some(primary);
    // opened from Settings › Apps «Uninstall», Cancel closes; from the maintenance page, it goes back
    let cancel_act = if s.back == Screen::Uninstall {
        act(|v, window, cx| v.close(window, cx))
    } else {
        act(|v, _, cx| v.back(cx))
    };
    let cancel = kit::button(
        ui,
        Btn::new("cancel", L("Cancel", "Отмена"), Kind::Secondary),
        cancel_act.clone(),
    );
    ui.ctl.escape = Some(cancel_act);
    let mut page = Page::new(body);
    page.buttons = vec![remove, cancel];
    page.foot_gap = 14.;
    if s.open {
        page.fine = Some(kit::fine(
            L(
                "BoltTorrent is open: it will close and save its list",
                "BoltTorrent открыт: он закроется и сохранит список",
            ),
            Some("info"),
            p.text_3,
            &p,
        ));
    }
    page
}
