//! [I3] BoltTorrent is open; [I3·] closing it; [I4, M3] a run as a big percent; [U2] uninstall
//! ticking off its rows; [I4b] «Stop the installation?».

use gpui_kit::{IntoElement as _, ParentElement as _, Styled as _, div, px};

use super::uninstall;
use crate::ui::{
    kit::{self, Btn, Kind, Page, Tone, Ui, act},
    motion,
    state::{Screen, State},
    theme::{INTER_DISPLAY, tnum},
    words,
};
use bolttorrent_setup::{Action, i18n::{L, Lf}, plan::Step};

pub fn ask(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let repair = s.action == Action::Repair;
    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .child(kit::titled(
            kit::tile("info", Tone::Mute, false, &p),
            L("BoltTorrent is open", "BoltTorrent открыт"),
            &p,
        ))
        .child(kit::lead(
            if repair {
                L(
                    "To repair it, BoltTorrent will close and save its list. It starts again after the repair",
                    "Чтобы восстановить его, BoltTorrent закроется и сохранит список раздач. После восстановления он запустится снова",
                )
            } else {
                L(
                    "To update it, BoltTorrent will close and save its list. It starts again after the update",
                    "Чтобы обновить его, BoltTorrent закроется и сохранит список раздач. После обновления он запустится снова",
                )
            },
            &p,
        ));
    let go = kit::button(
        ui,
        Btn::new(
            "close-and-go",
            if repair {
                L("Close and repair", "Закрыть и восстановить")
            } else {
                L("Close and update", "Закрыть и обновить")
            },
            Kind::Primary,
        ),
        act(|v, _, cx| v.go_on(cx)),
    );
    ui.ctl.primary = Some(0);
    let cancel = kit::button(
        ui,
        Btn::new("cancel", L("Cancel", "Отмена"), Kind::Secondary),
        act(|v, _, cx| v.back(cx)),
    );
    ui.ctl.escape = Some(act(|v, _, cx| v.back(cx)));
    let mut page = Page::new(body);
    page.mid = true;
    page.buttons = vec![go, cancel];
    page
}

fn title(s: &State) -> &'static str {
    match s.action {
        Action::Install if s.upgrade => L("Updating BoltTorrent", "Обновляем BoltTorrent"),
        Action::Install => L("Installing BoltTorrent", "Устанавливаем BoltTorrent"),
        Action::Repair => L("Repairing BoltTorrent", "Восстанавливаем BoltTorrent"),
        Action::Modify => L("Changing the options", "Меняем параметры"),
        Action::Uninstall => L("Uninstalling BoltTorrent", "Удаляем BoltTorrent"),
    }
}

/// The line under the bar: what is being done now.
pub fn status(s: &State) -> String {
    let g = &s.progress;
    let repair = s.action == Action::Repair;
    if g.undoing {
        return L("Putting everything back", "Возвращаем всё как было").to_owned();
    }
    let Some(step) = g.step else {
        return if g.checking || matches!(s.action, Action::Install | Action::Repair) {
            if repair {
                L("Checking files", "Проверяем файлы").to_owned()
            } else {
                L("Checking the setup file", "Проверяем файл установки").to_owned()
            }
        } else {
            L("Starting", "Начинаем").to_owned()
        };
    };
    let windows = || {
        L(
            "Rewriting the shortcut and Windows entries",
            "Записываем ярлык и записи в Windows",
        )
        .to_owned()
    };
    match step {
        Step::CloseApp => L("Closing BoltTorrent", "Закрываем BoltTorrent").to_owned(),
        Step::CheckSpace => L("Checking disk space", "Проверяем место на диске").to_owned(),
        Step::StageFiles if repair => L("Replacing damaged files", "Заменяем повреждённые файлы").to_owned(),
        Step::StageFiles => {
            let (done, total) = g.bytes;
            if total > 0 {
                Lf!("Copying files · {size}", "Копируем файлы · {size}", size = words::of_size(done, total))
            } else {
                L("Copying files", "Копируем файлы").to_owned()
            }
        }
        Step::PlaceFiles | Step::WriteRecord => {
            L("Putting the files in place", "Раскладываем файлы").to_owned()
        }
        Step::StartMenu | Step::AppsEntry | Step::Autostart(_) | Step::Associations(_)
            if repair =>
        {
            windows()
        }
        Step::StartMenu => L("Adding the Start menu shortcut", "Создаём ярлык в меню «Пуск»").to_owned(),
        Step::Desktop(true) => L("Adding the desktop shortcut", "Создаём ярлык на рабочем столе").to_owned(),
        Step::Desktop(false) => L("Removing the desktop shortcut", "Убираем ярлык с рабочего стола").to_owned(),
        Step::AppsEntry => L("Adding BoltTorrent to Settings › Apps", "Добавляем BoltTorrent в «Приложения»").to_owned(),
        Step::Autostart(_) => L("Setting up start with Windows", "Настраиваем запуск вместе с Windows").to_owned(),
        Step::Associations(_) => L("Setting up .torrent and magnet", "Настраиваем .torrent и magnet").to_owned(),
        Step::Cleanup => L("Almost done", "Почти готово").to_owned(),
        Step::HandBack => L(
            "Giving .torrent and magnet back to the previous app",
            "Возвращаем .torrent и magnet прежней программе",
        )
        .to_owned(),
        Step::RemoveAutostart | Step::RemoveNotifications | Step::RemoveShortcuts | Step::RemoveAppsEntry => L(
            "Removing the shortcut and Windows entries",
            "Убираем ярлык и записи в Windows",
        )
        .to_owned(),
        Step::DeleteData => L(
            "Moving your list and settings to the Recycle Bin",
            "Переносим список и настройки в корзину",
        )
        .to_owned(),
        Step::RemoveFiles => L("Removing the program files", "Удаляем файлы программы").to_owned(),
    }
}

/// The bar's value as it is drawn: catching up with the run over MOVE.
fn shown(ui: &mut Ui, s: &State) -> f32 {
    motion::tween(
        ui.window,
        ui.cx,
        "bar",
        s.progress.fraction,
        motion::MOVE,
        motion::ease_in_out,
    )
}

fn pct(s: &State) -> u32 {
    (s.progress.fraction * 100.).floor().clamp(0., 100.) as u32
}

pub fn progress(s: &State, ui: &mut Ui) -> Page {
    if s.action == Action::Uninstall {
        return uninstall_progress(s, ui);
    }
    let p = ui.p;
    if s.progress.step == Some(Step::CloseApp) && !s.progress.undoing {
        // [I3·] the one spinner, only while we wait
        let still = ui.cx.reduce_motion();
        let body = div()
            .w_full()
            .flex()
            .flex_col()
            .child(kit::titled(
                kit::spin_tile(&p, still),
                L("Closing BoltTorrent…", "Закрываем BoltTorrent…"),
                &p,
            ))
            .child(kit::lead(L("Saving the list", "Сохраняем список раздач"), &p));
        let mut page = Page::new(body);
        page.mid = true;
        return page;
    }
    let value = shown(ui, s);
    let n = pct(s);
    let line = status(s);
    let body = div()
        .flex_1()
        .w_full()
        .flex()
        .flex_col()
        .items_start()
        .child(kit::h2(title(s), &p))
        .child(kit::figure(n, true, &p).mt_auto())
        .child(div().mt(px(18.)).w_full().child(kit::bar(value, n, title(s), &p)))
        .child(
            div()
                .mt(px(12.))
                .text_size(px(13.5))
                .text_color(p.text_2)
                .font_features(tnum())
                .child(line),
        );
    let mut page = Page::new(body);
    let can_stop = s.action == Action::Install && !s.progress.copied() && !s.progress.undoing;
    if can_stop {
        page.buttons = vec![kit::button(
            ui,
            Btn::new("cancel", L("Cancel", "Отмена"), Kind::Secondary),
            act(|v, _, cx| v.go(Screen::Stop, cx)),
        )];
        ui.ctl.escape = Some(act(|v, _, cx| v.go(Screen::Stop, cx)));
    } else if s.action == Action::Install {
        page.buttons = vec![kit::quiet(L("Almost done", "Почти готово"), &p)];
    }
    page
}

/// [I4b]
pub fn stop(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let value = shown(ui, s);
    let n = pct(s);
    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .items_start()
        .child(kit::titled(
            kit::tile("triangle-alert", Tone::Warn, false, &p),
            L("Stop the installation?", "Остановить установку?"),
            &p,
        ))
        .child(kit::lead(
            L(
                "Copied files will be removed and your PC stays as it was",
                "Скопированные файлы удалятся, на компьютере всё останется как было",
            ),
            &p,
        ))
        .child(kit::figure(n, false, &p).mt(px(24.)))
        .child(div().mt(px(18.)).w_full().child(kit::bar(value, n, title(s), &p)));
    let keep = kit::button(
        ui,
        Btn::new("keep-going", L("Keep installing", "Продолжить"), Kind::Primary),
        act(|v, _, cx| v.go(Screen::Progress, cx)),
    );
    ui.ctl.primary = Some(0);
    let stop = kit::button(
        ui,
        Btn::new("stop", L("Stop", "Остановить"), Kind::Secondary),
        act(|v, _, cx| v.cancel_run(cx)),
    );
    ui.ctl.escape = Some(act(|v, _, cx| v.go(Screen::Progress, cx)));
    let mut page = Page::new(body);
    page.mid = true;
    page.buttons = vec![keep, stop];
    page
}

/// [U2] The same rows as on «Uninstall BoltTorrent?», ticking off; no cancel (half a program is
/// worse than either end).
fn uninstall_progress(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let value = shown(ui, s);
    let n = pct(s);
    let still = ui.cx.reduce_motion();
    let rows = uninstall::removal_lines(s, true, &p)
        .into_iter()
        .map(|l| kit::line(l, &p, still))
        .collect();
    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .flex()
                .items_end()
                .justify_between()
                .child(kit::h2(title(s), &p))
                .child(
                    div()
                        .font_family(INTER_DISPLAY)
                        .font_features(tnum())
                        .text_size(px(26.))
                        .line_height(px(30.))
                        .text_color(p.text_2)
                        .child(format!("{n}\u{a0}%")),
                ),
        )
        .child(div().mt(px(16.)).w_full().child(kit::bar(value, n, title(s), &p)))
        .child(
            div()
                .mt(px(18.))
                .w_full()
                .child(kit::ledger(vec![(L("Removed", "Уберём"), rows)], &p)),
        );
    let mut page = Page::new(body);
    page.buttons = vec![
        div()
            .text_size(px(13.5))
            .text_color(p.text_2)
            .child(status(s))
            .into_any_element(),
    ];
    page.foot_gap = 14.;
    page
}
