//! [E1–E7] One line of what happened, one or two of what to do, and the buttons that do it.
//! After any error the computer is as it was before the run began.

use gpui_kit::{
    InteractiveElement as _, IntoElement as _, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use crate::ui::{
    kit::{self, Act, Btn, Kind, Page, Tone, Ui, act},
    state::{Problem, Screen, State},
    words,
};
use bolttorrent_setup::{Action, i18n::{L, Lf}};

/// The page of the newest version.
pub const DOWNLOAD_PAGE: &str = "https://github.com/Piwqust/bolttorrent/releases/latest";

struct Spec {
    icon: &'static str,
    tone: Tone,
    title: String,
    text: String,
    foot: Option<&'static str>,
    buttons: Vec<(&'static str, &'static str, Kind, Act)>,
    escape: Option<Act>,
}

fn nothing_done(s: &State) -> &'static str {
    if s.upgrade || s.action == Action::Repair {
        L(
            "Everything changed so far was put back",
            "Всё, что успели изменить, вернули как было",
        )
    } else {
        L("Nothing was installed", "Ничего не установлено")
    }
}

fn spec(s: &State, problem: &Problem) -> Spec {
    let close = || act(|v, window, cx| v.close(window, cx));
    let back = || act(|v, _, cx| v.dismiss(cx));
    let retry = || act(|v, _, cx| v.retry(cx));
    let pick_another = || {
        vec![
            (
                "choose-dir",
                L("Choose folder…", "Выбрать папку…"),
                Kind::Primary,
                act(|v, window, cx| v.pick_dir(window, cx)),
            ),
            (
                "default-dir",
                L("Use the default folder", "Вернуть обычную папку"),
                Kind::Secondary,
                act(|v, _, cx| v.default_dir(cx)),
            ),
        ]
    };
    let fresh = s.installed.is_none();
    match problem {
        Problem::Running => Spec {
            icon: "triangle-alert",
            tone: Tone::Warn,
            title: L("BoltTorrent won't close", "BoltTorrent не закрывается").into(),
            text: L(
                "It didn't respond in 30\u{a0}seconds. It may be finishing a file move: wait a little and press Retry. Closing it by force cuts the move short",
                "Он не ответил за 30\u{a0}секунд. Возможно, он заканчивает перенос файлов: подождите и\u{a0}нажмите «Повторить». Если закрыть принудительно, перенос прервётся",
            )
            .into(),
            foot: None,
            buttons: vec![
                ("retry", L("Retry", "Повторить"), Kind::Primary, retry()),
                (
                    "force",
                    L("Force close", "Закрыть принудительно"),
                    Kind::Secondary,
                    act(|v, _, cx| v.force_close(cx)),
                ),
                ("cancel", L("Cancel", "Отмена"), Kind::Secondary, back()),
            ],
            escape: Some(back()),
        },
        Problem::Space {
            need,
            free,
            drive,
            writing,
        } => {
            let title = match drive {
                Some(d) => Lf!("Not enough space on drive {d}", "Не хватает места на диске {d}"),
                None => L("Not enough disk space", "Не хватает места на диске").to_owned(),
            };
            let text = if *writing {
                L(
                    "The drive filled up while writing. Free up space and press Retry",
                    "Диск заполнился во время записи. Освободите место и нажмите «Повторить»",
                )
                .to_owned()
            } else {
                Lf!(
                    "Needs {need}, free {free}. {advice}",
                    "Нужно {need}, свободно {free}. {advice}",
                    need = words::size(*need),
                    free = words::size(*free),
                    advice = if fresh {
                        L(
                            "Free up space or pick a folder on another drive",
                            "Освободите место или выберите папку на другом диске",
                        )
                    } else {
                        L("Free up space and press Retry", "Освободите место и нажмите «Повторить»")
                    },
                )
            };
            let mut buttons = vec![("retry", L("Retry", "Повторить"), Kind::Primary, retry())];
            if fresh {
                buttons.push((
                    "choose-dir",
                    L("Choose folder…", "Выбрать папку…"),
                    Kind::Secondary,
                    act(|v, window, cx| v.pick_dir(window, cx)),
                ));
            }
            buttons.push(("cancel", L("Cancel", "Отмена"), Kind::Secondary, back()));
            Spec {
                icon: "hard-drive",
                tone: Tone::Warn,
                title,
                text,
                foot: Some(nothing_done(s)),
                buttons,
                escape: Some(back()),
            }
        }
        Problem::Busy => Spec {
            icon: "info",
            tone: Tone::Mute,
            title: L(
                "Another setup is running",
                "Уже идёт другая установка",
            )
            .into(),
            text: L(
                "It may be BoltTorrent updating itself. Wait until it has finished and press Retry",
                "Возможно, BoltTorrent обновляется сам. Подождите, пока установка закончится, и\u{a0}нажмите «Повторить»",
            )
            .into(),
            foot: None,
            buttons: vec![
                ("retry", L("Retry", "Повторить"), Kind::Primary, retry()),
                ("cancel", L("Cancel", "Отмена"), Kind::Secondary, back()),
            ],
            escape: Some(back()),
        },
        Problem::Foreign { path } => Spec {
            icon: "triangle-alert",
            tone: Tone::Warn,
            title: L("This folder has other files", "В\u{a0}этой папке чужие файлы").into(),
            text: Lf!(
                "BoltTorrent would replace some of the files in {folder}. Pick another folder",
                "BoltTorrent заменил\u{a0}бы часть файлов в {folder}. Выберите другую папку",
                folder = words::short_path(path, 3),
            ),
            foot: Some(nothing_done(s)),
            buttons: pick_another(),
            escape: Some(back()),
        },
        Problem::Locked { file } => Spec {
            icon: "lock",
            tone: Tone::Warn,
            title: L("A file is in use", "Файл занят").into(),
            text: Lf!(
                "{file} is held by another program. Close whatever may hold it (an antivirus, an archiver) and press Retry",
                "{file} открыт в другой программе. Закройте то, что может его держать (антивирус, архиватор), и нажмите «Повторить»",
            ),
            foot: Some(nothing_done(s)),
            buttons: vec![
                ("retry", L("Retry", "Повторить"), Kind::Primary, retry()),
                ("cancel", L("Cancel", "Отмена"), Kind::Secondary, back()),
            ],
            escape: Some(back()),
        },
        Problem::Access { path } if fresh => Spec {
            icon: "lock",
            tone: Tone::Warn,
            title: L("No access to this folder", "Нет доступа к папке").into(),
            text: Lf!(
                "Windows doesn't allow writing to {folder} without administrator rights. Pick a folder in your profile",
                "Windows не даёт записывать в {folder} без прав администратора. Выберите папку в своём профиле",
                folder = words::short_path(path, 3),
            ),
            foot: Some(nothing_done(s)),
            buttons: pick_another(),
            escape: Some(back()),
        },
        Problem::Access { path } => Spec {
            icon: "lock",
            tone: Tone::Warn,
            title: L("No access to a file", "Нет доступа к файлу").into(),
            text: Lf!(
                "Windows didn't allow writing {folder}. Close the programs that may hold it and press Retry",
                "Windows не дала записать {folder}. Закройте программы, которые могут его держать, и нажмите «Повторить»",
                folder = words::short_path(path, 2),
            ),
            foot: Some(nothing_done(s)),
            buttons: vec![
                ("retry", L("Retry", "Повторить"), Kind::Primary, retry()),
                ("cancel", L("Cancel", "Отмена"), Kind::Secondary, back()),
            ],
            escape: Some(back()),
        },
        Problem::Newer { installed, ours } => Spec {
            icon: "arrow-circle-up",
            tone: Tone::Mute,
            title: L("A newer version is installed", "Уже стоит более новая версия").into(),
            text: Lf!(
                "You have BoltTorrent {installed}; this file has {ours}. Installing it would replace the newer version with an older one",
                "У вас BoltTorrent {installed}, в этом файле {ours}. Установка заменила бы новую версию старой",
                installed = words::version(installed),
                ours = words::version(ours),
            ),
            foot: None,
            buttons: vec![
                (
                    "open-app",
                    L("Open BoltTorrent", "Открыть BoltTorrent"),
                    Kind::Primary,
                    act(|v, window, cx| v.launch(window, cx)),
                ),
                ("close", L("Close", "Закрыть"), Kind::Secondary, close()),
            ],
            escape: Some(close()),
        },
        Problem::Damaged { bare } => {
            let buttons = vec![
                (
                    "download-page",
                    L("Open the download page", "Открыть страницу загрузки"),
                    Kind::Primary,
                    act(|v, _, cx| v.open_download_page(cx)),
                ),
                ("close", L("Close", "Закрыть"), Kind::Secondary, close()),
            ];
            Spec {
                icon: "triangle-alert",
                tone: Tone::Warn,
                title: L("The setup file is damaged", "Файл установки повреждён").into(),
                text: if *bare {
                    L(
                        "This copy of the setup carries no BoltTorrent files. Use bolttorrent-setup.exe from a release: nothing on your PC was changed",
                        "В этой копии установщика нет файлов BoltTorrent. Возьмите bolttorrent-setup.exe из выпуска: на компьютере ничего не изменилось",
                    )
                } else {
                    L(
                        "It probably didn't download completely. Download it again: nothing on your PC was changed",
                        "Похоже, он скачался не до конца. Скачайте его заново: на компьютере ничего не изменилось",
                    )
                }
                .into(),
                foot: None,
                buttons,
                escape: Some(close()),
            }
        }
        Problem::Failed { text } => Spec {
            icon: "circle-alert",
            tone: Tone::Red,
            title: match s.action {
                Action::Install if s.upgrade => L("Update failed", "Не удалось обновить"),
                Action::Install => L("Installation failed", "Не удалось установить"),
                Action::Repair => L("Repair failed", "Не удалось восстановить"),
                Action::Modify => L("Couldn't change the options", "Не удалось изменить параметры"),
                Action::Uninstall => L("Uninstall failed", "Не удалось удалить"),
            }
            .into(),
            text: if s.action == Action::Uninstall {
                text.clone()
            } else {
                Lf!(
                    "{text}. Everything changed so far was put back",
                    "{text}. Всё, что успели изменить, вернули как было",
                )
            },
            foot: None,
            buttons: vec![
                ("retry", L("Retry", "Повторить"), Kind::Primary, retry()),
                (
                    "open-log",
                    L("Open log", "Открыть журнал"),
                    Kind::Secondary,
                    act(|v, _, cx| v.open_log(cx)),
                ),
                ("close", L("Close", "Закрыть"), Kind::Secondary, close()),
            ],
            escape: Some(close()),
        },
        Problem::NotInstalled => {
            let mut buttons = Vec::new();
            if s.ours.is_some() {
                buttons.push((
                    "install",
                    L("Install", "Установить"),
                    Kind::Primary,
                    act(|v, _, cx| v.go(Screen::Welcome, cx)),
                ));
            }
            buttons.push((
                "close",
                L("Close", "Закрыть"),
                if buttons.is_empty() { Kind::Primary } else { Kind::Secondary },
                close(),
            ));
            Spec {
                icon: "info",
                tone: Tone::Mute,
                title: L("BoltTorrent is not installed", "BoltTorrent не установлен").into(),
                text: L("There is nothing to repair or remove", "Восстанавливать и удалять нечего").into(),
                foot: None,
                buttons,
                escape: Some(close()),
            }
        }
    }
}

pub fn page(s: &State, ui: &mut Ui) -> Page {
    let p = ui.p;
    let Some(problem) = s.problem.clone() else {
        return Page::new(div());
    };
    let sp = spec(s, &problem);
    // a new error is said at once (a live region) with its title and text
    let said = SharedString::from(format!("{}{stop}{}", sp.title, sp.text, stop = bolttorrent_lang::numbers::stop()));
    let body = div()
        .id("problem")
        .role(Role::Alert)
        .aria_label(said)
        .a11y_synthetic_children(|b| b.parent_node().set_live(gpui_kit::accesskit::Live::Assertive))
        .w_full()
        .flex()
        .flex_col()
        .child(kit::titled(kit::tile(sp.icon, sp.tone, false, &p), &sp.title, &p))
        .child(kit::lead(&sp.text, &p))
        .children(sp.foot.map(|f| kit::sub(f, &p)))
        .children(
            s.notes
                .iter()
                .take(2)
                .map(|n| kit::note(n, None, &p).into_any_element()),
        );
    let mut buttons = Vec::new();
    for (i, (id, label, kind, a)) in sp.buttons.into_iter().enumerate() {
        buttons.push(kit::button(ui, Btn::new(id, label, kind), a));
        if i == 0 {
            ui.ctl.primary = Some(ui.ctl.acts.len() - 1);
        }
    }
    ui.ctl.escape = sp.escape;
    let mut page = Page::new(body);
    page.mid = true;
    page.buttons = buttons;
    page
}
