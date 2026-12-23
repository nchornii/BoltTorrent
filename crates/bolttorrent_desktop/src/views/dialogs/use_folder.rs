//! "Use existing folder…" / «Указать папку с файлами…» (issue #14): a torrent is pointed at a
//! folder that already holds its files, maybe under another name. The system's folder dialog,
//! a look at what is there by name and size, a question, then the engine reads every piece
//! there without writing a byte and goes on from that folder; the old one is not touched. A
//! download that found only a part waits for "Download the rest here".

use std::rc::Rc;

use gpui_kit::{AsyncApp, Context, Entity, WeakEntity};

use crate::{
    api::{FolderLook, FoundFiles, Kind},
    i18n::{L, Lf, plural},
    model::{AppModel, ToastAction, ToastTone},
    views::session_ctl::Confirm,
};

use super::{folder_prompt, picked_folder};

/// The command, in the menus, the palette and the details.
pub fn label() -> &'static str {
    L("Use existing folder…", "Указать папку с файлами…")
}

/// The same on a button in the details' narrowest column.
pub fn short_label() -> &'static str {
    L("Pick a folder…", "Указать папку…")
}

/// What lets a download that found a part of its files download the rest there.
pub fn rest_label() -> &'static str {
    L("Download the rest here", "Докачать недостающее сюда")
}

/// The same on a button in the details' narrowest column.
pub fn short_rest_label() -> &'static str {
    L("Get the rest", "Докачать")
}

/// "of 13 files" / «из 13 файлов».
fn of_files(total: u32) -> String {
    let files = plural(u64::from(total), ["file", "files"], ["файла", "файлов", "файлов"]);
    Lf!("of {total} {files}", "из {total} {files}")
}

/// What a check found, in the reader's words: "Found 9 of 13 files: 8 checked by their hashes,
/// 1 only in part; 4 missing".
pub fn found_words(f: &FoundFiles) -> String {
    let n = u64::from;
    if f.is_complete() && f.found == f.total {
        return match f.total {
            1 => L("The file is checked by its hashes", "Файл проверен по хэшам").to_owned(),
            total => {
                let files = plural(n(total), ["files", "files"], ["файл", "файла", "файлов"]);
                Lf!(
                    "All {total} {files} are checked by their hashes",
                    "Все {total} {files} проверены по хэшам",
                )
            }
        };
    }
    let parts: Vec<String> = [
        (
            f.verified,
            plural(
                n(f.verified),
                ["checked by their hashes"; 2],
                ["проверен по хэшам", "проверены по хэшам", "проверены по хэшам"],
            ),
        ),
        (f.partly, L("only in part", "частично")),
        (
            f.unchecked,
            L("could not be checked", "не удалось проверить"),
        ),
        (
            f.mismatched,
            plural(
                n(f.mismatched),
                ["does not match", "do not match"],
                ["не совпадает", "не совпадают", "не совпадают"],
            ),
        ),
        (
            f.unreadable,
            plural(
                n(f.unreadable),
                ["cannot be read"; 2],
                ["не читается", "не читаются", "не читаются"],
            ),
        ),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, words)| format!("{count} {words}"))
    .collect();
    let mut text = Lf!(
        "Found {found} {of_files}",
        "Найдено {found} {of_files}",
        found = f.found,
        of_files = of_files(f.total),
    );
    if !parts.is_empty() {
        text.push_str(crate::i18n::colon());
        text.push_str(&parts.join(crate::i18n::comma()));
    }
    if f.missing() > 0 {
        text.push_str(&Lf!("; {missing} missing", "; {missing} нет", missing = f.missing()));
    }
    text
}

/// What a first look found, before anything is read: "9 of 13 files are there with their
/// names and sizes, 1 with another size; 3 are not there".
pub fn look_words(look: &FolderLook) -> String {
    let mut text = Lf!(
        "{sized} {of_files} {are} there with their names and sizes",
        "{sized} {of_files} на месте: совпадают имя и размер",
        sized = look.sized,
        of_files = of_files(look.total),
        are = plural(look.sized.into(), ["is", "are"], ["", "", ""]),
    );
    if look.other_size > 0 {
        text.push_str(&Lf!(
            ", {other_size} with another size",
            ", у {other_size} другой размер",
            other_size = look.other_size,
        ));
    }
    if look.missing() > 0 {
        text.push_str(&Lf!("; {missing} not there", "; {missing} нет", missing = look.missing()));
    }
    text
}

/// Asks for the folder that holds the files of `hashes`, then as `ask`.
pub fn use_folder_dialog<V: 'static>(
    model: Entity<AppModel>,
    hashes: Vec<String>,
    cx: &mut Context<V>,
) {
    if hashes.is_empty() {
        return;
    }
    let rx = cx.prompt_for_paths(folder_prompt(Some(L("Use this folder", "Взять эту папку"))));
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let Some(dir) = picked_folder(rx, &model, cx).await else {
            return;
        };
        ask(model, hashes, dir, cx).await;
    })
    .detach();
}

/// Looks at `dir` for each torrent, by names and sizes only, and asks before anything is read.
/// Nothing of them there: says so and asks nothing.
pub async fn ask(model: Entity<AppModel>, hashes: Vec<String>, dir: String, cx: &mut AsyncApp) {
    let b = model.read_with(cx, |m, _| m.backend());
    let mut looks = Vec::new();
    let mut errors = Vec::new();
    for h in &hashes {
        match b.look_at_folder(h, dir.clone()).await {
            Ok(look) => looks.push((h.clone(), look)),
            Err(e) => errors.push(e),
        }
    }
    model.update(cx, |m, cx| {
        let what = L("Couldn't use the folder", "Не удалось указать папку");
        if let Some(e) = errors.first()
            && looks.is_empty()
        {
            return m.failed(what, e, cx);
        }
        let there = looks.iter().any(|(_, l)| l.sized + l.other_size > 0);
        if !there {
            let text = Lf!(
                "{what}: none of the files are in {dir}. Nothing was changed.",
                "{what}: в {dir} нет ни одного из файлов. Ничего не изменилось.",
            );
            m.say(text, ToastTone::Error, cx);
            return;
        }
        m.win.confirm = Some(question(m, looks, &dir));
        cx.notify();
    });
}

/// The question before the check, with what the look found.
fn question(m: &AppModel, looks: Vec<(String, FolderLook)>, dir: &str) -> Confirm {
    let name = |h: &str| m.torrent(h).map(|t| t.name.clone()).unwrap_or_default();
    let (title, about) = match looks.as_slice() {
        [(h, _)] => (L("Use this folder?", "Указать эту папку?").to_owned(), Some(name(h))),
        _ => (
            Lf!(
                "Use this folder for {looks} torrents?",
                "Указать эту папку для раздач: {looks}?",
                looks = looks.len(),
            ),
            None,
        ),
    };
    let mut text = String::new();
    for (h, look) in &looks {
        let place = look.folder.display().to_string();
        let line = match looks.len() {
            1 => Lf!("In {place}: ", "В {place}: "),
            _ => Lf!("“{name}” in {place}: ", "«{name}» в {place}: ", name = name(h)),
        };
        text.push_str(&line);
        text.push_str(&look_words(look));
        text.push_str(".\n");
    }
    text.push_str(L(
        "The files stay where they are: BoltTorrent reads them and checks them against the torrent. The old folder is not touched.",
        "Файлы останутся где лежат, BoltTorrent прочитает и сверит их; старая папка не трогается.",
    ));
    let kind = |h: &str| m.torrent(h).map(|t| t.kind);
    let part = looks.iter().any(|(_, l)| l.missing() + l.other_size > 0);
    if part && looks.iter().any(|(h, _)| kind(h) == Some(Kind::Intake)) {
        text.push(' ');
        text.push_str(L(
            "What is missing can be downloaded there afterwards with “Download the rest here”.",
            "Недостающее можно будет докачать туда же: «Докачать недостающее сюда».",
        ));
    }
    if part && looks.iter().any(|(h, _)| kind(h) == Some(Kind::Air)) {
        text.push(' ');
        text.push_str(L(
            "Air seeds only complete originals: with a file missing or changed, it stays where it was.",
            "Эфир раздаёт только полные исходные файлы: если какого-то нет или он другой, всё останется как было.",
        ));
    }
    let hashes: Vec<String> = looks.into_iter().map(|(h, _)| h).collect();
    let dir = dir.to_owned();
    Confirm {
        title,
        about,
        text,
        ok: L("Check and use", "Проверить и указать").to_owned(),
        danger: false,
        run: Rc::new(move |m, cx| run(m, hashes.clone(), dir.clone(), cx)),
        other: None,
    }
}

/// Points them at `dir` one after another; each is checked there while its row says so.
fn run(m: &mut AppModel, hashes: Vec<String>, dir: String, cx: &mut Context<AppModel>) {
    let b = m.backend();
    cx.spawn(async move |this: WeakEntity<AppModel>, cx: &mut AsyncApp| {
        let mut results = Vec::new();
        for h in &hashes {
            results.push((h.clone(), b.use_folder(h, dir.clone()).await));
        }
        let _ = this.update(cx, |m, cx| tell(m, results, cx));
    })
    .detach();
}

/// What came of it: a toast for each torrent (several: one for all that went well).
fn tell(
    m: &mut AppModel,
    results: Vec<(String, anyhow::Result<FoundFiles>)>,
    cx: &mut Context<AppModel>,
) {
    let what = L("Couldn't use the folder", "Не удалось указать папку");
    let several = results.len() > 1;
    let mut whole = 0;
    for (h, result) in results {
        let name = m.torrent(&h).map(|t| t.name.clone()).unwrap_or_default();
        match result {
            Err(e) if several => {
                let why = crate::present::engine_text(&format!("{e:#}"));
                let text = Lf!(
                    "{what} for “{name}”: {why}",
                    "{what} для «{name}»: {why}",
                    why = crate::present::after_colon(&why),
                );
                m.say(text, ToastTone::Error, cx);
            }
            Err(e) => m.failed(what, &e, cx),
            Ok(found) if found.is_complete() => {
                whole += 1;
                if !several {
                    let place = found.folder.display().to_string();
                    let text = Lf!(
                        "“{name}” goes on from {place}. {found}",
                        "«{name}» теперь берётся из {place}. {found}",
                        found = found_words(&found),
                    );
                    m.say(text, ToastTone::Ok, cx);
                }
            }
            // Short, beside its button: what was found file by file is on the details' plate.
            Ok(found) => {
                let of = of_files(found.total);
                let text = Lf!(
                    "“{name}”: found {found} {of}, it waits on pause.",
                    "«{name}»: найдено {found} {of}, загрузка на паузе.",
                    found = found.found,
                );
                let rest = ToastAction::new(L("Download the rest", "Докачать"), move |m, cx| download_rest(m, h.clone(), cx));
                m.toast(text, ToastTone::Info, Some(0), Some(rest), cx);
            }
        }
    }
    if several && whole > 0 {
        let text = Lf!("Checked and in use: {whole}", "Проверены и указаны: {whole}");
        m.say(text, ToastTone::Ok, cx);
    }
}

/// "Download the rest here".
pub fn download_rest(m: &mut AppModel, hash: String, cx: &mut Context<AppModel>) {
    let call = m.backend().download_rest(&hash);
    m.act(
        L("Couldn't download the rest", "Не удалось докачать недостающее"),
        call,
        cx,
    )
    .detach();
}

/// `ask` for a folder known already: the one beside a torrent's lost folder that the import
/// from qBittorrent found, or `--open usefolder` (the demo's pictures).
pub fn ask_about<V: 'static>(
    model: Entity<AppModel>,
    hash: String,
    dir: String,
    cx: &mut Context<V>,
) {
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| ask(model, vec![hash], dir, cx).await)
        .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    fn found(total: u32, found: u32, verified: u32, partly: u32) -> FoundFiles {
        FoundFiles {
            total,
            found,
            verified,
            partly,
            verified_bytes: u64::from(verified) * 10 + u64::from(partly) * 5,
            selected_bytes: u64::from(total) * 10,
            ..FoundFiles::default()
        }
    }

    #[test]
    fn what_was_found_reads_in_both_languages() {
        let _g = TEST_LOCK.lock();
        let part = found(13, 9, 8, 1);
        set_lang(Lang::En);
        assert_eq!(
            found_words(&part),
            "Found 9 of 13 files: 8 checked by their hashes, 1 only in part; 4 missing"
        );
        assert_eq!(found_words(&found(1, 1, 1, 0)), "The file is checked by its hashes");
        assert_eq!(found_words(&found(2, 2, 2, 0)), "All 2 files are checked by their hashes");
        set_lang(Lang::Ru);
        assert_eq!(
            found_words(&part),
            "Найдено 9 из 13 файлов: 8 проверены по хэшам, 1 частично; 4 нет"
        );
        assert_eq!(found_words(&found(21, 21, 21, 0)), "Все 21 файл проверены по хэшам");
        let one = FoundFiles {
            mismatched: 1,
            found: 2,
            ..found(3, 2, 1, 0)
        };
        assert_eq!(
            found_words(&one),
            "Найдено 2 из 3 файлов: 1 проверен по хэшам, 1 не совпадает; 1 нет"
        );
        let look = FolderLook {
            folder: "D:\\Films".into(),
            total: 13,
            sized: 9,
            other_size: 1,
        };
        assert_eq!(
            look_words(&look),
            "9 из 13 файлов на месте: совпадают имя и размер, у 1 другой размер; 3 нет"
        );
        set_lang(Lang::En);
        assert_eq!(
            look_words(&look),
            "9 of 13 files are there with their names and sizes, 1 with another size; 3 not there"
        );
    }
}
