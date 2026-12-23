//! [M1] BoltTorrent is installed: what is in place as «Опись» rows, the three options as switches
//! right in the list ([M2] «Save» appears once one changes), Repair and Uninstall; [M1u] an update
//! on top when this setup carries another build.

use gpui_kit::{FontWeight, IntoElement as _, ParentElement as _, Styled as _, div, px};

use crate::ui::{
    kit::{self, Btn, Cell, Control, Kind, Line, Page, Ui, act},
    state::{Opt, State},
    theme::INTER_DISPLAY,
    words,
};
use bolttorrent_setup::i18n::{L, Lf};

pub fn page(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let update = s.update();
    let installed = s.installed.as_deref().map(words::version);

    // the head: the mark, «BoltTorrent 2.0.0», when and where
    let mut line = Vec::new();
    if let Some(d) = s.installed_on.as_deref().and_then(words::date) {
        line.push(Lf!("Installed {date}", "Установлен {date}", date = d));
    }
    line.push(words::short_path(&s.dir, 4));
    let head = div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(kit::mark(40.))
        .child(
            div()
                .flex()
                .flex_col()
                .child(kit::h2(
                    &match installed {
                        Some(v) => format!("BoltTorrent {v}"),
                        None => "BoltTorrent".to_owned(),
                    },
                    &p,
                ))
                .child(kit::sub(&line.join(" · "), &p)),
        );

    // [M1u] the update: lime outline, the main button
    let banner = update.then(|| {
        let ours = s.ours.clone().unwrap_or_default();
        let same = installed == Some(words::version(&ours));
        let title = if same {
            Lf!(
                "New build {version}{build}",
                "Новая сборка {version}{build}",
                version = words::version(&ours),
                build = words::build(&ours).map(|b| format!(" · {b}")).unwrap_or_default(),
            )
        } else {
            Lf!("Version {version}", "Новая версия {version}", version = words::version(&ours))
        };
        let yours = match (&s.installed, same) {
            (Some(i), true) => format!(
                "{}{}",
                words::version(i),
                words::build(i).map(|b| format!(" · {b}")).unwrap_or_default()
            ),
            (Some(i), false) => words::version(i).to_owned(),
            (None, _) => "?".to_owned(),
        };
        let button = kit::button(
            ui,
            Btn::new("update", L("Update", "Обновить"), Kind::Primary),
            act(|v, _, cx| v.update(cx)),
        );
        ui.ctl.primary = Some(ui.ctl.acts.len() - 1);
        div()
            .mt(px(12.))
            .w_full()
            .flex()
            .items_center()
            .gap(px(14.))
            .pl(px(16.))
            .pr(px(10.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(p.raise)
            .border(px(1.5))
            .border_color(p.accent)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .font_family(INTER_DISPLAY)
                            .text_size(px(17.))
                            .line_height(px(21.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(p.text_2)
                            .child(Lf!(
                                "You have {yours}. Your list and settings are kept",
                                "У вас {yours}. Список раздач и настройки сохранятся",
                            )),
                    ),
            )
            .child(button)
    });

    // what is installed now
    let fine = p.text_3;
    let warn = p.amber;
    let st = s.status;
    let program = Line::new("package", L("Program", "Программа"))
        .detail(words::short_path(&s.dir, 4))
        .cell(match st.and_then(|x| x.files) {
            Some(true) => Cell::Word(L("fine", "в порядке").into(), fine),
            Some(false) => Cell::Word(L("needs repair", "нужно восстановить").into(), warn),
            None => Cell::Word(L("in place", "на месте").into(), fine),
        });
    let place = |ok: bool| {
        if ok {
            Cell::Word(L("in place", "на месте").into(), fine)
        } else {
            Cell::Word(L("missing", "нет").into(), warn)
        }
    };
    let start = Line::new("layout-grid", L("Start menu shortcut", "Ярлык в меню «Пуск»"))
        .detail("BoltTorrent.lnk")
        .cell(place(st.is_none_or(|x| x.start_menu)));
    let entry = Line::new("app-window", L("Settings › Apps entry", "Запись в «Приложениях»"))
        .detail(L("Modify and Uninstall open this window", "«Изменить» и «Удалить» откроют это окно"))
        .cell(place(st.is_none_or(|x| x.apps_entry)));
    let mut rows = vec![kit::line(program, &p, true), kit::line(start, &p, true)];
    let switches = [
        (
            Opt::Desktop,
            "monitor",
            L("Desktop shortcut", "Ярлык на рабочем столе"),
            "BoltTorrent.lnk".to_owned(),
            String::new(),
        ),
        (
            Opt::Autostart,
            "power",
            L("Start with Windows", "Запуск вместе с Windows"),
            "HKCU\\…\\Run".to_owned(),
            "HKCU\\…\\Run".to_owned(),
        ),
        (
            Opt::Assoc,
            "magnet",
            L(".torrent and magnet links", ".torrent и magnet-ссылки"),
            "BoltTorrent".to_owned(),
            s.opener
                .as_ref()
                .map(|n| Lf!("{n} has them now", "сейчас открывает {n}"))
                .unwrap_or_default(),
        ),
    ];
    for (opt, icon, label, on_detail, off_detail) in switches {
        let on = s.is_on(opt);
        // the Fill twin marks what is on
        let icon: &'static str = match (icon, on) {
            ("monitor", true) => "monitor-fill",
            ("power", true) => "power-fill",
            ("magnet", true) => "magnet-fill",
            (i, _) => i,
        };
        let l = Line::new(icon, label)
            .detail(if on { on_detail } else { off_detail })
            .muted(!on);
        let l = if on { l.icon_color(p.text) } else { l };
        rows.push(kit::line_control(
            ui,
            &format!("m-{opt:?}").to_lowercase(),
            l,
            Control::Switch(on),
            label,
            act(move |v, _, cx| v.toggle(opt, cx)),
        ));
    }
    rows.push(kit::line(entry, &p, true));
    let mut groups = vec![(L("Installed now", "Установлено"), rows)];
    if !update {
        groups.push((
            L("Left as is", "Не трогаем"),
            vec![
                kit::line(
                    Line::new("list", L("Your list and settings", "Список раздач и настройки"))
                        .detail(super::uninstall::data_detail(s))
                        .icon_color(p.ok),
                    &p,
                    true,
                ),
                kit::line(
                    Line::new("download", L("Downloaded and seeded files", "Скачанные и раздаваемые файлы"))
                        .detail(L("never deleted", "никогда не удаляются"))
                        .icon_color(p.ok),
                    &p,
                    true,
                ),
            ],
        ));
    }
    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .child(head)
        .children(banner)
        .child(
            div()
                .mt(px(if update { 12. } else { 14. }))
                .w_full()
                .child(kit::ledger(groups, &p)),
        );

    let mut page = Page::new(body);
    page.foot_gap = 14.;
    if s.dirty() {
        // [M2] the switches changed: save them, or put them back
        let save = kit::button(
            ui,
            Btn::new("save", L("Save", "Сохранить"), Kind::Primary),
            act(|v, _, cx| v.save(cx)),
        );
        if !update {
            ui.ctl.primary = Some(ui.ctl.acts.len() - 1);
        }
        let revert = kit::button(
            ui,
            Btn::new("revert", L("Undo changes", "Вернуть как было"), Kind::Secondary),
            act(|v, _, cx| v.revert(cx)),
        );
        ui.ctl.escape = Some(act(|v, _, cx| v.revert(cx)));
        page.buttons = vec![save, revert];
    } else {
        let repair = s.ours.is_some().then(|| {
            kit::button(
                ui,
                Btn::new("repair", L("Repair", "Восстановить"), Kind::Secondary).icon("wrench"),
                act(|v, _, cx| v.repair(cx)),
            )
        });
        let remove = kit::button(
            ui,
            Btn::new("ask-uninstall", L("Uninstall", "Удалить"), Kind::Secondary)
                .icon("trash")
                .danger_text(),
            act(|v, _, cx| v.ask_uninstall(cx)),
        );
        let close = kit::button(
            ui,
            Btn::new("close", L("Close", "Закрыть"), Kind::Secondary),
            act(|v, window, cx| v.close(window, cx)),
        );
        if !update {
            ui.ctl.primary = Some(ui.ctl.acts.len() - 1);
        }
        ui.ctl.escape = Some(act(|v, window, cx| v.close(window, cx)));
        page.buttons = repair.into_iter().chain([remove]).collect();
        page.fine = Some(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .children(s.flash.then(|| kit::fine(L("Saved", "Сохранено"), Some("check"), p.ok, &p)))
                .child(close)
                .into_any_element(),
        );
    }
    page
}
