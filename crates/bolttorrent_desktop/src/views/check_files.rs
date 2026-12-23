//! A check of chosen files of a torrent (issue #42) as the window asks for it and tells of it: the
//! command's name, what was found of a file in its own words, one sentence for all of them, and the
//! question before the extra bytes after a file's end are cut off. The Files tab
//! (`details/check_files.rs`), the palette and "Mark as complete" (`mark_complete.rs`) call it.

use std::rc::Rc;

use gpui_kit::{AsyncApp, Context, WeakEntity};

use crate::views::after::After as _;
use crate::{
    api::{CutFiles, FileFound, FileVerdict, FilesCheckEnd, FilesChecked, Kind, StateName, Torrent},
    format::{bytes, count, percent},
    i18n::{L, Lf, plural},
    model::{AppModel, ToastAction, ToastRun, ToastTone},
    present::{after_colon, engine_text},
    views::session_ctl::{self, Confirm},
};

/// A file asked about: its index and its name.
pub type Named = (u32, String);

/// How long the sentence stands, in seconds: it may hold a button.
const STANDS: u32 = 12;

/// "Check file", "Check files (3)", "Check folder".
pub fn label(files: usize, folder: bool) -> String {
    match files {
        _ if folder => L("Check folder", "Проверить папку").to_owned(),
        1 => L("Check file", "Проверить файл").to_owned(),
        n => Lf!("Check files ({n})", "Проверить файлы ({n})"),
    }
}

pub fn stop_label() -> &'static str {
    L("Stop checking", "Остановить проверку")
}

pub fn cut_label(extra: u64) -> String {
    let size = bytes(extra);
    Lf!("Cut off the extra {size}…", "Отрезать лишние {size}…")
}

fn failed() -> &'static str {
    L("Couldn't check the files", "Не удалось проверить файлы")
}

/// Whether chosen files of `t` can be checked now: it is in its session, and neither moved nor
/// read whole at this time.
pub fn can_check(t: &Torrent) -> bool {
    match t.state {
        StateName::Moving
        | StateName::Loading
        | StateName::WaitingAdapter
        | StateName::WaitingNetwork => false,
        StateName::Checking => t.check_waits(),
        _ => true,
    }
}

/// "3 files" in the genitive of «проверка».
fn of_files(n: u32) -> String {
    count(u64::from(n), ["file", "files"], ["файла", "файлов", "файлов"])
}

/// The torrent's line while chosen files of it are checked: "checking 1 file, 43%".
pub fn row_words(t: &Torrent) -> Option<String> {
    let c = t.file_check.as_ref()?;
    Some(match c.fraction {
        Some(f) => {
            let (n, p) = (of_files(c.files), percent(f64::from(f)));
            Lf!("checking {n}, {p}", "проверка {n}, {p}")
        }
        None => {
            let n = count(u64::from(c.files), ["file", "files"], ["файл", "файла", "файлов"]);
            let wait = plural(u64::from(c.files), ["waits", "wait"], ["ждёт", "ждут", "ждут"]);
            Lf!("{n} {wait} to be checked", "{n} {wait} проверки")
        }
    })
}

/// The files a piece of it hangs on: "“b.bin”", "“b.bin” and 2 more".
fn neighbours(f: &FileFound) -> String {
    let name = |path: &String| path.rsplit('/').next().unwrap_or(path).to_owned();
    let first = f.hangs_on.first().map(name).unwrap_or_default();
    match f.hangs_on.len() + f.hangs_on_more as usize {
        0 | 1 => Lf!("“{first}”", "«{first}»"),
        n => Lf!("“{first}” and {n} more", "«{first}» и\u{a0}ещё {n}", n = n - 1),
    }
}

/// What was found of a file, as a sentence of its own: the hint of its line.
pub fn found_words(f: &FileFound) -> String {
    let (good, all) = (bytes(f.good), bytes(f.length));
    let part = || {
        Lf!("Checked: {good} of {all} is whole", "Проверен: цело {good} из {all}")
    };
    match f.verdict() {
        FileVerdict::Whole => L("Checked: all of it is whole", "Проверен: цел").to_owned(),
        FileVerdict::Longer { extra } => {
            let extra = bytes(extra);
            Lf!(
                "Checked: the file is whole, and {extra} after its end is extra",
                "Проверен: файл цел, но\u{a0}после его конца {extra} лишних",
            )
        }
        FileVerdict::Unsure => {
            let (unsure, other) = (bytes(f.unsure), neighbours(f));
            Lf!(
                "Checked: {good} is whole. The other {unsure} can't be confirmed: they share a piece with {other}, which is missing or damaged",
                "Проверен: цело {good}. Ещё {unsure} не\u{a0}подтвердить: этот кусок общий с\u{a0}{other}, а\u{a0}там данные повреждены или их нет",
            )
        }
        FileVerdict::Damaged => {
            let lost = bytes(f.lost);
            Lf!(
                "Checked: {lost} is damaged, {good} of {all} is whole",
                "Проверен: повреждено {lost}, цело {good} из {all}",
            )
        }
        FileVerdict::Part if f.good == 0 => {
            L("Checked: nothing of it is whole", "Проверен: целого в\u{a0}нём нет").to_owned()
        }
        FileVerdict::Part => part(),
        FileVerdict::Missing => {
            L("Checked: it is not on the disk", "Проверен: на\u{a0}диске его нет").to_owned()
        }
        FileVerdict::Unreadable => {
            let why = f.unreadable.as_deref().map(engine_text).unwrap_or_default();
            let why = after_colon(why.trim_end_matches(crate::i18n::STOPS));
            Lf!("It could not be read: {why}", "Прочитать не\u{a0}удалось: {why}")
        }
    }
}

/// What follows from pieces that turned out damaged.
fn again_words(again: u64, t: Option<&Torrent>) -> Option<String> {
    if t.is_some_and(|t| t.kind == Kind::Air) {
        return None;
    }
    let size = bytes(again);
    (again > 0).then(|| {
        if t.is_some_and(|t| matches!(t.state, StateName::Paused | StateName::Done)) {
            Lf!(
                "{size} will download again once the torrent runs",
                "{size} скачаются снова, когда раздача заработает",
            )
        } else {
            Lf!("{size} download again", "{size} скачиваются снова")
        }
    })
}

/// One sentence for everything that was asked for. `only`: the name of the only file.
pub(crate) fn sentence(
    done: &FilesChecked,
    only: Option<&str>,
    t: Option<&Torrent>,
) -> (String, ToastTone) {
    match done.end {
        FilesCheckEnd::AllChecked => {
            let text = L(
                "All files of the torrent are being checked, these too",
                "Проверяются все файлы раздачи, и\u{a0}эти тоже",
            );
            return (text.to_owned(), ToastTone::Info);
        }
        FilesCheckEnd::Interrupted => {
            let text = L(
                "The check ended: the files were moved, renamed or deleted",
                "Проверка прервана: файлы перенесли, переименовали или удалили",
            );
            return (text.to_owned(), ToastTone::Info);
        }
        FilesCheckEnd::Stopped => {
            let n = done.files.len();
            let text = Lf!(
                "The check was stopped. Files checked: {n}",
                "Проверка остановлена. Проверено файлов: {n}",
            );
            return (text, ToastTone::Info);
        }
        FilesCheckEnd::Done => {}
    }
    let mut tone = ToastTone::Ok;
    let mut parts = Vec::new();
    if let ([(_, f)], Some(name)) = (&done.files[..], only) {
        // «Серия 3.mkv: цел» reads as the line's hint does, without its first word.
        let words = found_words(f);
        let words = words.split_once(": ").or(words.split_once('：')).map_or(words.as_str(), |(_, rest)| rest);
        parts.push(match f.verdict() {
            FileVerdict::Unreadable => {
                Lf!("“{name}” could not be read: {words}", "Не\u{a0}удалось прочитать «{name}»: {words}")
            }
            _ => Lf!("“{name}”: {words}", "«{name}»: {words}"),
        });
        tone = match f.verdict() {
            FileVerdict::Whole | FileVerdict::Longer { .. } => ToastTone::Ok,
            FileVerdict::Unsure | FileVerdict::Part => ToastTone::Info,
            _ => ToastTone::Error,
        };
    } else {
        let n = done.files.len();
        parts.push(Lf!("Files checked: {n}", "Проверено файлов: {n}"));
        let of = |is: &dyn Fn(FileVerdict) -> bool| {
            done.files.iter().filter(|(_, f)| is(f.verdict())).count()
        };
        let mut counts = Vec::new();
        let mut say = |n: usize, en: &'static str, ru: &'static str| {
            if n > 0 {
                counts.push(format!("{} {n}", L(en, ru)));
            }
            n > 0
        };
        say(done.good(), "whole:", "целы:");
        let longer = of(&|v| matches!(v, FileVerdict::Longer { .. }));
        say(longer, "with extra bytes at the end:", "с\u{a0}лишним в\u{a0}конце:");
        if say(of(&|v| v == FileVerdict::Unsure), "can't be confirmed:", "не\u{a0}подтвердить:")
            | say(of(&|v| v == FileVerdict::Part), "whole in part:", "целы частично:")
        {
            tone = ToastTone::Info;
        }
        if say(of(&|v| v == FileVerdict::Damaged), "damaged:", "повреждены:")
            | say(of(&|v| v == FileVerdict::Missing), "missing:", "нет на\u{a0}диске:")
            | say(of(&|v| v == FileVerdict::Unreadable), "unreadable:", "не\u{a0}читаются:")
        {
            tone = ToastTone::Error;
        }
        let mut counts = counts.join(crate::i18n::comma());
        if let Some(first) = counts.chars().next() {
            let upper: String = first.to_uppercase().collect();
            counts.replace_range(..first.len_utf8(), &upper);
        }
        parts.push(counts);
    }
    parts.extend(again_words(done.again, t));
    (parts.join(". "), tone)
}

/// Checks these files, says what it found, and offers to cut what is after the end of a good one.
pub fn start(m: &mut AppModel, hash: String, files: Vec<Named>, cx: &mut Context<AppModel>) {
    if files.is_empty() {
        return;
    }
    let call = m.backend().check_files(&hash, files.iter().map(|(i, _)| *i).collect());
    let task = m.act(failed(), call, cx);
    cx.after_ok(task, move |m, done, cx| tell(m, &hash, &files, &done, cx));
}

/// Says what a check found.
pub(crate) fn tell(
    m: &mut AppModel,
    hash: &str,
    files: &[Named],
    done: &FilesChecked,
    cx: &mut Context<AppModel>,
) {
    let name = |i: usize| files.iter().find(|(f, _)| *f as usize == i).map(|(_, n)| n.clone());
    let only = match &done.files[..] {
        [(index, _)] => name(*index),
        _ => None,
    };
    let (text, tone) = sentence(done, only.as_deref(), m.torrent(hash));
    let longer = longer(done, &|i| name(i).unwrap_or_default());
    let cut = (!longer.is_empty() && m.torrent(hash).is_some_and(|t| t.kind == Kind::Intake)).then(|| {
        let hash = hash.to_owned();
        ToastAction::new(L("Cut off…", "Отрезать…"), move |m, cx| ask_cut(m, hash.clone(), longer.clone(), cx))
    });
    let secs = cut.is_some().then_some(STANDS);
    m.toast(text, tone, secs, cut, cx);
}

/// A good file with something after its end: its index, its name and how much.
pub type Longer = (u32, String, u64);

pub(crate) fn longer(done: &FilesChecked, name: &dyn Fn(usize) -> String) -> Vec<Longer> {
    (done.files.iter())
        .filter_map(|(i, f)| match f.verdict() {
            FileVerdict::Longer { extra } => Some((*i as u32, name(*i), extra)),
            _ => None,
        })
        .collect()
}

/// "4,823,449 bytes", spelt out: it is what goes for good.
pub fn exact(n: u64) -> String {
    let n_text = crate::views::classic::ui::grouped(n);
    let word = plural(n, ["byte", "bytes"], ["байт", "байта", "байт"]);
    format!("{n_text}\u{a0}{word}")
}

/// The one question before the extra bytes go. The number stands in the text, where nothing
/// shortens it.
pub fn cut_question(files: &[Longer], run: ToastRun) -> Confirm {
    let extra = exact(files.iter().map(|(_, _, extra)| extra).sum());
    let (title, text) = match files {
        [(_, name, _)] => (
            L("Cut off the end of the file?", "Отрезать лишнее от\u{a0}файла?"),
            Lf!(
                "“{name}” is longer than the torrent says. All of it that belongs to the torrent was read and is whole, and it stays. The {extra} after that are deleted for good.",
                "«{name}» длиннее, чем указано в\u{a0}торренте. Всё, что относится к\u{a0}раздаче, прочитано и\u{a0}цело, оно останется. {extra} после этого удалятся насовсем.",
            ),
        ),
        many => (
            L("Cut off the ends of the files?", "Отрезать лишнее от\u{a0}файлов?"),
            Lf!(
                "{many} files are longer than the torrent says. All of them that belongs to the torrent was read and is whole, and it stays. The {extra} after that are deleted for good.",
                "Файлов длиннее, чем указано в\u{a0}торренте: {many}. Всё, что относится к\u{a0}раздаче, прочитано и\u{a0}цело, оно останется. {extra} после этого удалятся насовсем.",
                many = many.len(),
            ),
        ),
    };
    Confirm {
        title: title.to_owned(),
        about: None,
        text,
        ok: L("Cut off", "Отрезать").to_owned(),
        danger: true,
        run,
        other: None,
    }
}

pub fn ask_cut(m: &mut AppModel, hash: String, files: Vec<Longer>, cx: &mut Context<AppModel>) {
    let asked = files.clone();
    let run: ToastRun = Rc::new(move |m, cx| {
        let what = L("Couldn't cut the file", "Не удалось отрезать лишнее");
        let call = m.backend().cut_extra(&hash, asked.iter().map(|(i, ..)| *i).collect());
        let task = m.act(what, call, cx);
        cx.spawn(async move |this: WeakEntity<AppModel>, cx: &mut AsyncApp| {
            let Some(done) = task.await else { return };
            let (text, tone) = cut_words(&done);
            let _ = this.update(cx, |m, cx| m.say(text, tone, cx));
        })
        .detach();
    });
    session_ctl::ask(m, cut_question(&files, run), cx);
}

/// What the cut did, and why a file stayed as it was.
pub(crate) fn cut_words(done: &CutFiles) -> (String, ToastTone) {
    let gone = exact(done.cut.iter().map(|(_, n)| n).sum());
    let went = Lf!("Cut off: {gone}", "Отрезано: {gone}");
    let Some((_, why)) = done.kept.first() else {
        return (went, ToastTone::Ok);
    };
    let why = engine_text(why);
    let kept = Lf!("Not cut: {why}", "Не\u{a0}отрезано: {why}", why = after_colon(&why));
    let text = if done.cut.is_empty() { kept } else { format!("{went}{stop}{kept}", stop = crate::i18n::stop()) };
    (text, ToastTone::Error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    fn found(length: u64, good: u64, on_disk: Option<u64>) -> FileFound {
        FileFound { length, good, on_disk, ..Default::default() }
    }

    fn done(files: Vec<FileFound>, again: u64) -> FilesChecked {
        FilesChecked { files: files.into_iter().enumerate().collect(), again, ..Default::default() }
    }

    fn said(d: &FilesChecked, only: Option<&str>) -> String {
        sentence(d, only, None).0.replace('\u{a0}', " ")
    }

    const MB: u64 = 1 << 20;

    /// Issue #42: each result in words of its own. A piece shared with a neighbour is never called
    /// damage, and an error's colour is kept for what is wrong.
    #[test]
    fn each_result_has_its_own_words() {
        let _g = TEST_LOCK.lock();
        let whole = found(100 * MB, 100 * MB, Some(100 * MB));
        let longer = found(100 * MB, 100 * MB, Some(100 * MB + 4_823_449));
        let unsure = FileFound {
            unsure: 4 * MB,
            hangs_on: vec!["Show/e2.mkv".into()],
            ..found(100 * MB, 96 * MB, Some(100 * MB))
        };
        let damaged = FileFound { lost: 16 * MB, ..found(100 * MB, 84 * MB, Some(100 * MB)) };
        let missing = found(100 * MB, 0, None);
        set_lang(Lang::Ru);
        assert_eq!(said(&done(vec![whole.clone()], 0), Some("e1.mkv")), "«e1.mkv»: цел");
        assert_eq!(
            said(&done(vec![longer.clone()], 0), Some("e1.mkv")),
            "«e1.mkv»: файл цел, но после его конца 4,6 МБ лишних"
        );
        let one = done(vec![unsure.clone()], 0);
        let words = said(&one, Some("e1.mkv"));
        assert!(words.contains("не подтвердить") && words.contains("«e2.mkv»"), "{words}");
        assert!(!words.contains("повреждён") && !words.contains("повреждено"), "{words}");
        assert!(sentence(&one, Some("e1.mkv"), None).1 == ToastTone::Info);
        let bad = done(vec![damaged.clone()], 16 * MB);
        assert_eq!(
            said(&bad, Some("e1.mkv")),
            "«e1.mkv»: повреждено 16,0 МБ, цело 84,0 МБ из 100 МБ. 16,0 МБ скачиваются снова"
        );
        assert!(sentence(&bad, Some("e1.mkv"), None).1 == ToastTone::Error);
        let all = done(vec![whole, longer, unsure, damaged, missing], 16 * MB);
        assert_eq!(
            said(&all, None),
            "Проверено файлов: 5. Целы: 2, с лишним в конце: 1, не подтвердить: 1, повреждены: 1, \
             нет на диске: 1. 16,0 МБ скачиваются снова"
        );
        let q = cut_question(&[(1, "e1.mkv".into(), 4_823_449)], Rc::new(|_, _| {}));
        let text = q.text.replace('\u{a0}', " ");
        assert!(text.starts_with("«e1.mkv» длиннее"), "{text}");
        assert!(text.ends_with("4 823 449 байт после этого удалятся насовсем."), "{text}");
        assert!(q.danger);
        set_lang(Lang::En);
        assert_eq!(
            said(&all, None),
            "Files checked: 5. Whole: 2, with extra bytes at the end: 1, can't be confirmed: 1, \
             damaged: 1, missing: 1. 16.0 MB download again"
        );
        assert_eq!([label(1, false), label(3, false), label(9, true)], [
            "Check file",
            "Check files (3)",
            "Check folder"
        ]);
    }
}
