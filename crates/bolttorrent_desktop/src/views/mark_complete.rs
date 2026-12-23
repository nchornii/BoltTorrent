//! "Mark as complete…" (issue #29): downloads already in the list are taken as complete without a
//! check, keeping their category, tags, statistics and the rest. The engine first says what it
//! would claim (`Backend::completion_report`: the names and sizes of the files only). When a
//! chosen file is missing or has another size, nothing is marked and the window names the files;
//! otherwise it asks, saying what it means, and marks them on «Mark complete». Each piece is then
//! checked before it is first uploaded, and a damaged one sends the torrent to a full check (issue
//! #21).
//!
//! Issue #42: the files that stop it can be checked by themselves, from the same question. When
//! all that stops it is something after the ends of files, the answer may be to check them, cut
//! that off if they are whole, and go on by itself.

use std::rc::Rc;

use gpui_kit::{AsyncApp, Context, Entity, WeakEntity};

use crate::{
    api::{CompleteFile, CompleteReport, FilesChecked},
    format,
    i18n::{L, Lf},
    model::{AppModel, ToastRun, ToastTone},
    present::{after_colon, engine_text},
    views::{
        check_files,
        list::actions::{batch_in, call},
        session_ctl::{self, Confirm},
    },
};

/// The command's name in the row menu and the palette.
pub fn label() -> &'static str {
    L("Mark as complete…", "Отметить завершённой…")
}

/// Looks at the files of `hashes`, then asks, or says what stands in the way.
pub(crate) fn ask<V: 'static>(model: &Entity<AppModel>, hashes: Vec<String>, cx: &mut Context<V>) {
    if hashes.is_empty() {
        return;
    }
    let what = L("Couldn't look at the files", "Не удалось посмотреть файлы");
    let looked = call(model, what, move |b| b.completion_report(hashes), cx);
    let model = model.clone();
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let Some(reports) = looked.await else { return };
        model.update(cx, |m, cx| answer(m, &reports, cx));
    })
    .detach();
}

fn answer(m: &mut AppModel, reports: &[CompleteReport], cx: &mut Context<AppModel>) {
    if let [one] = reports
        && let Some(q) = offer(one)
    {
        session_ctl::ask(m, q, cx);
        return;
    }
    if let Some(text) = refusal(reports) {
        m.say(text, ToastTone::Error, cx);
        return;
    }
    let hashes: Vec<String> = reports.iter().map(|r| r.hash.clone()).collect();
    let go: ToastRun = Rc::new(move |m, cx| {
        let list = hashes.clone();
        let what = L("Couldn't mark as complete", "Не удалось отметить завершённой");
        batch_in(m, what, |b| b.mark_complete(list), None, cx)
    });
    session_ctl::ask(m, question(reports, go), cx);
}

/// The files that stop `r` and can be read: they are on the disk.
fn checkable(r: &CompleteReport) -> Vec<&CompleteFile> {
    let stops = r.files.iter().filter(|f| f.chosen && !f.fits() && !f.both_names);
    stops.filter(|f| f.found.is_some() && f.damaged.is_none()).collect()
}

/// Its bytes after the end the torrent gives it.
fn extra(f: &CompleteFile) -> u64 {
    f.found.map_or(0, |found| found.saturating_sub(f.expected))
}

/// Issue #42: instead of only refusing, a check of the files that stop it. None when none of them
/// could be read. Where each of them only is too long, a second answer goes the whole way: check,
/// cut what is extra if the rest is whole, mark.
pub(crate) fn offer(r: &CompleteReport) -> Option<Confirm> {
    let files = checkable(r);
    let named: Vec<check_files::Named> = files
        .iter()
        .map(|f| (f.index as u32, f.path.rsplit('/').next().unwrap_or(&f.path).to_owned()))
        .collect();
    if named.is_empty() || r.can_mark() {
        return None;
    }
    let stops = r.files.iter().filter(|f| !f.fits() && (f.chosen || f.both_names)).count();
    let all_longer = files.len() == stops && files.iter().all(|f| extra(f) > 0);
    let what = some_of(
        (r.files.iter().filter(|f| !f.fits() && (f.chosen || f.both_names)))
            .map(file_problem)
            .collect(),
    );
    let hash = r.hash.clone();
    let check: ToastRun = {
        let (hash, named) = (hash.clone(), named.clone());
        Rc::new(move |m, cx| check_files::start(m, hash.clone(), named.clone(), cx))
    };
    let check_label = check_files::label(named.len(), false);
    let one = named.len() == 1;
    if !all_longer {
        return Some(Confirm {
            title: L("Can't be marked as complete yet", "Отметить завершённой пока нельзя").to_owned(),
            about: None,
            text: Lf!(
                "Every chosen file must be there with its size: {what}. The files that are there can be checked by themselves, without reading the rest of the torrent.",
                "Все выбранные файлы должны быть на\u{a0}месте и\u{a0}нужного размера: {what}. Файлы, которые есть, можно проверить отдельно, не\u{a0}читая всю раздачу.",
            ),
            ok: check_label,
            danger: false,
            run: check,
            other: None,
        });
    }
    let bytes = check_files::exact(files.iter().map(|f| extra(f)).sum());
    let names = some_of(
        (named.iter())
            .map(|(_, name)| Lf!("“{name}”", "«{name}»"))
            .collect(),
    );
    let go: ToastRun = Rc::new(move |m, cx| check_cut_mark(m, hash.clone(), named.clone(), cx));
    Some(Confirm {
        title: if one {
            L("A file is longer than the torrent says", "Файл длиннее, чем указано в\u{a0}торренте")
        } else {
            L("Files are longer than the torrent says", "Файлы длиннее, чем указано в\u{a0}торренте")
        }
        .to_owned(),
        about: None,
        text: Lf!(
            "{names}: {bytes} extra at the end. BoltTorrent reads only {these}. If all that belongs to the torrent is whole, the extra is deleted for good and the torrent is marked as complete. The other files are not read now: each piece is checked before it is first sent.",
            "{names}: лишнее в\u{a0}конце, {bytes}. BoltTorrent прочитает только {these}. Если всё, что относится к\u{a0}раздаче, цело, лишнее удалится насовсем, а\u{a0}раздача отметится завершённой. Остальные файлы сейчас не\u{a0}читаются: каждый кусок проверяется перед первой отдачей.",
            these = if one { L("this file", "этот файл") } else { L("these files", "эти файлы") },
        ),
        ok: L("Mark complete", "Отметить").to_owned(),
        danger: false,
        run: go,
        other: Some((L("Only check", "Только проверить").to_owned(), check)),
    })
}

/// The whole way, as the person agreed: a file that is not whole ends it, and the window says what
/// was found.
fn check_cut_mark(
    m: &mut AppModel,
    hash: String,
    files: Vec<check_files::Named>,
    cx: &mut Context<AppModel>,
) {
    let b = m.backend();
    let indices: Vec<u32> = files.iter().map(|(i, _)| *i).collect();
    let what = L("Couldn't check the files", "Не удалось проверить файлы");
    let read = m.act(what, b.check_files(&hash, indices), cx);
    cx.spawn(async move |this: WeakEntity<AppModel>, cx: &mut AsyncApp| {
        let Some(done) = read.await else { return };
        if !goes_on(&done, &files) {
            let _ = this.update(cx, |m, cx| check_files::tell(m, &hash, &files, &done, cx));
            return;
        }
        let longer: Vec<u32> =
            check_files::longer(&done, &|_| String::new()).into_iter().map(|(i, ..)| i).collect();
        if !longer.is_empty() {
            let what = L("Couldn't cut the file", "Не удалось отрезать лишнее");
            let cut = this.update(cx, |m, cx| {
                let call = m.backend().cut_extra(&hash, longer);
                m.act(what, call, cx)
            });
            let Ok(cut) = cut else { return };
            let Some(cut) = cut.await else { return };
            if !cut.kept.is_empty() {
                let (text, tone) = check_files::cut_words(&cut);
                let _ = this.update(cx, |m, cx| m.say(text, tone, cx));
                return;
            }
        }
        let _ = this.update(cx, |m, cx| {
            let what = L("Couldn't mark as complete", "Не удалось отметить завершённой");
            let said = L("Marked as complete", "Отмечена завершённой").to_owned();
            batch_in(m, what, |b| b.mark_complete(vec![hash.clone()]), Some(said), cx)
        });
    })
    .detach();
}

/// Everything that was asked about is whole.
fn goes_on(done: &FilesChecked, files: &[check_files::Named]) -> bool {
    done.end == Default::default()
        && files.iter().all(|(i, _)| {
            done.files.iter().any(|(of, f)| *of == *i as usize && f.is_good())
        })
}

/// The question before marking: what it claims, what it does not do, what guards the peers.
pub(crate) fn question(reports: &[CompleteReport], go: ToastRun) -> Confirm {
    let size = format::bytes(reports.iter().map(|r| r.claimed_bytes).sum());
    let (about, what) = match reports {
        [one] => (Some(one.name.clone()), Lf!("Size: {size}", "Размер: {size}")),
        many => (None, Lf!("Torrents: {n}, {size}", "Раздач: {n}, {size}", n = many.len())),
    };
    Confirm {
        about,
        title: L(
            "Mark as complete without a check?",
            "Отметить завершённой без проверки?",
        )
        .to_owned(),
        text: Lf!(
            "{what}. The files are there with the right sizes, but their contents are not read now. Each piece is checked before it is first sent: a damaged one is never sent, and the torrent is then checked in full. Use this only for files you know are right.",
            "{what}. Файлы на месте и нужного размера, но их содержимое сейчас не читается. Каждый кусок проверяется перед первой отдачей: повреждённый не уйдёт пирам, а раздача тогда проверится целиком. Отмечайте так только файлы, в которых уверены.",
        ),
        ok: L("Mark complete", "Отметить").to_owned(),
        danger: false,
        run: go,
        other: None,
    }
}

/// What stops the marking, in the reader's words: the files that are missing or of another size,
/// by torrent when there are several. None when nothing does.
pub(crate) fn refusal(reports: &[CompleteReport]) -> Option<String> {
    let reasons: Vec<String> = reports
        .iter()
        .filter(|r| !r.can_mark())
        .map(|r| {
            let files: Vec<&CompleteFile> = r
                .files
                .iter()
                .filter(|f| !f.fits() && (f.chosen || f.both_names))
                .collect();
            let why = if files.is_empty() {
                let said: Vec<String> = r.refused.iter().map(|s| engine_text(s)).collect();
                after_colon(&said.join(". "))
            } else {
                some_of(files.iter().map(|f| file_problem(f)).collect())
            };
            if reports.len() > 1 {
                format!("{} — {why}", r.name)
            } else {
                why
            }
        })
        .collect();
    if reasons.is_empty() {
        return None;
    }
    let head = L(
        "Not marked as complete. Every chosen file must be there with its size",
        "Не отмечено. Все выбранные файлы должны быть на месте и нужного размера",
    );
    Some(format!("{head}{colon}{}", reasons.join("; "), colon = crate::i18n::colon()))
}

/// The first three, and how many more.
fn some_of(mut items: Vec<String>) -> String {
    let more = items.len().saturating_sub(3);
    items.truncate(3);
    let mut text = items.join(crate::i18n::comma());
    if more > 0 {
        text.push_str(&Lf!(" and {more} more", " и ещё {more}"));
    }
    text
}

/// One file that stops it.
fn file_problem(f: &CompleteFile) -> String {
    let path = &f.path;
    if f.both_names {
        let ending = f.ending().unwrap_or(bolttorrent_core::disk::INCOMPLETE_EXT);
        return Lf!(
            "{path} is there twice, with {ending} and without",
            "{path} лежит дважды: с {ending} и без",
        );
    }
    if f.unreadable.is_some() {
        return Lf!("the size of {path} could not be read", "не удалось узнать размер {path}");
    }
    if let Some(good) = f.damaged {
        let (good, all) = (format::bytes(good), format::bytes(f.expected));
        return Lf!(
            "{path} was checked, and {good} of {all} is whole",
            "{path} проверен, в нём цело {good} из {all}",
        );
    }
    match f.found {
        None => Lf!("{path} is missing", "нет файла {path}"),
        Some(found) => {
            let (mut have, mut want) = (format::bytes(found), format::bytes(f.expected));
            if have == want {
                // Close enough to read the same: the exact numbers.
                (have, want) = (found.to_string(), f.expected.to_string());
            }
            Lf!("{path} is {have} instead of {want}", "{path}: {have} вместо {want}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    fn file(path: &str, expected: u64, found: Option<u64>) -> CompleteFile {
        CompleteFile {
            index: 0,
            path: path.to_owned(),
            expected,
            chosen: true,
            on_disk: None,
            found,
            both_names: false,
            unreadable: None,
            damaged: None,
        }
    }

    fn report(name: &str, files: Vec<CompleteFile>, refused: &[&str]) -> CompleteReport {
        CompleteReport {
            hash: name.to_owned(),
            name: name.to_owned(),
            chosen_bytes: files.iter().map(|f| f.expected).sum(),
            claimed_bytes: files.iter().filter(|f| f.fits()).map(|f| f.expected).sum(),
            files,
            refused: refused.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// Issue #42: a file that is only too long gets the whole way in one question, with the exact
    /// number of bytes; one that is there and short a check by itself; one that is not there none.
    #[test]
    fn what_stops_it_can_be_checked_from_the_same_question() {
        let _g = TEST_LOCK.lock();
        let of = |files| report("Set", files, &["refused"]);
        let long = file("Show/e1.mkv", 1 << 30, Some((1 << 30) + 4_823_449));
        set_lang(Lang::Ru);
        let q = offer(&of(vec![long.clone(), file("b", 5, Some(5))])).unwrap();
        let text = q.text.replace('\u{a0}', " ");
        assert!(text.starts_with("«e1.mkv»: лишнее в конце, 4 823 449 байт. "), "{text}");
        assert!(text.contains("лишнее удалится насовсем"), "{text}");
        assert!(text.contains("перед первой отдачей"), "{text}");
        assert_eq!(q.other.as_ref().unwrap().0, "Только проверить");
        set_lang(Lang::En);
        let q = offer(&of(vec![long.clone(), file("b", 50, Some(5)), file("c", 5, None)])).unwrap();
        assert_eq!((q.ok.as_str(), q.other.is_none()), ("Check files (2)", true));
        assert!(q.text.contains("c is missing"), "{}", q.text);
        assert!(offer(&of(vec![file("c", 5, None)])).is_none(), "nothing to read");
        let known = CompleteFile { damaged: Some(3), ..file("b", 5, Some(5)) };
        assert!(offer(&of(vec![known.clone()])).is_none(), "it was read already");
        assert!(refusal(&[of(vec![known])]).unwrap().contains("b was checked, and 3"));
        assert!(offer(&report("Set", vec![file("b", 5, Some(5))], &[])).is_none());
    }

    /// The question says what is claimed and how the peers are kept safe, in both languages;
    /// the refusal names the files that do not fit, the first three of them, and nothing is
    /// asked then.
    #[test]
    fn the_question_and_the_refusal_say_what_matters() {
        let _g = TEST_LOCK.lock();
        let go: ToastRun = Rc::new(|_, _| {});
        let fine = report("Film", vec![file("a.mkv", 2048, Some(2048))], &[]);
        set_lang(Lang::En);
        assert_eq!(refusal(std::slice::from_ref(&fine)), None);
        let q = question(std::slice::from_ref(&fine), go.clone());
        assert_eq!(q.about.as_deref(), Some("Film"));
        assert!(q.text.starts_with("Size: 2"), "{}", q.text);
        assert!(q.text.contains("never sent"), "{}", q.text);
        assert_eq!(q.ok, "Mark complete");

        let short = report(
            "Set",
            vec![
                file("a.bin", 16484, Some(100)),
                file("b.bin", 10, None),
                file("c.bin", 16484, Some(16483)),
                file("d.bin", 10, None),
                file("e.bin", 10, None),
            ],
            &["refused"],
        );
        let both = [fine.clone(), short.clone()];
        let text = refusal(&both).unwrap();
        assert!(
            text.starts_with(
                "Not marked as complete. Every chosen file must be there with its size: Set — a.bin is 100"
            ),
            "{text}"
        );
        assert!(
            text.ends_with(", b.bin is missing, c.bin is 16483 instead of 16484 and 2 more"),
            "{text}"
        );
        assert!(!text.contains("Film"), "{text}");
        set_lang(Lang::Ru);
        let text = refusal(std::slice::from_ref(&short)).unwrap();
        let q = question(&both, go);
        set_lang(Lang::En);
        assert!(text.contains("нет файла b.bin"), "{text}");
        assert!(text.contains("и ещё 2"), "{text}");
        assert!(q.text.starts_with("Раздач: 2"), "{}", q.text);
        assert_eq!(q.title, "Отметить завершённой без проверки?");
    }
}
