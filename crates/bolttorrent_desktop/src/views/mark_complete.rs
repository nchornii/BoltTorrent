//! "Mark as complete…" (issue #29): downloads already in the list are taken as complete without a
//! check, keeping their category, tags, statistics and the rest. The engine first says what it
//! would claim (`Backend::completion_report`: the names and sizes of the files only). When a
//! chosen file is missing or has another size, nothing is marked and the toast names the files;
//! otherwise the window asks, saying what it means, and marks them on «Mark complete». Each piece
//! is then checked before it is first uploaded, and a damaged one sends the torrent to a full
//! check (issue #21).

use std::rc::Rc;

use gpui_kit::{AsyncApp, Context, Entity, WeakEntity};

use crate::{
    api::{CompleteFile, CompleteReport},
    format,
    i18n::{L, Lang, lang},
    model::{AppModel, ToastRun, ToastTone},
    present::{after_colon, engine_text},
    views::{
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
    if let Some(text) = refusal(reports) {
        m.toast(text, ToastTone::Error, None, None, cx);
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

/// The question before marking: what it claims, what it does not do, what guards the peers.
pub(crate) fn question(reports: &[CompleteReport], go: ToastRun) -> Confirm {
    let size = format::bytes(reports.iter().map(|r| r.claimed_bytes).sum());
    let what = match (lang(), reports) {
        (Lang::En, [one]) => format!("“{}”, {size}", one.name),
        (Lang::Ru, [one]) => format!("«{}», {size}", one.name),
        (Lang::En, many) => format!("Torrents: {}, {size}", many.len()),
        (Lang::Ru, many) => format!("Раздач: {}, {size}", many.len()),
    };
    Confirm {
        title: L(
            "Mark as complete without a check?",
            "Отметить завершённой без проверки?",
        )
        .to_owned(),
        text: match lang() {
            Lang::En => format!(
                "{what}. The files are there with the right sizes, but their contents are not read now. Each piece is checked before it is first sent: a damaged one is never sent, and the torrent is then checked in full. Use this only for files you know are right."
            ),
            Lang::Ru => format!(
                "{what}. Файлы на месте и нужного размера, но их содержимое сейчас не читается. Каждый кусок проверяется перед первой отдачей: повреждённый не уйдёт пирам, а раздача тогда проверится целиком. Отмечайте так только файлы, в которых уверены."
            ),
        },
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
    Some(format!("{head}: {}", reasons.join("; ")))
}

/// The first three, and how many more.
fn some_of(mut items: Vec<String>) -> String {
    let more = items.len().saturating_sub(3);
    items.truncate(3);
    let mut text = items.join(", ");
    if more > 0 {
        text.push_str(&match lang() {
            Lang::En => format!(" and {more} more"),
            Lang::Ru => format!(" и ещё {more}"),
        });
    }
    text
}

/// One file that stops it.
fn file_problem(f: &CompleteFile) -> String {
    let path = &f.path;
    if f.both_names {
        let ending = f.ending().unwrap_or(bolttorrent_core::disk::INCOMPLETE_EXT);
        return match lang() {
            Lang::En => format!("{path} is there twice, with {ending} and without"),
            Lang::Ru => format!("{path} лежит дважды: с {ending} и без"),
        };
    }
    if f.unreadable.is_some() {
        return match lang() {
            Lang::En => format!("the size of {path} could not be read"),
            Lang::Ru => format!("не удалось узнать размер {path}"),
        };
    }
    match f.found {
        None => match lang() {
            Lang::En => format!("{path} is missing"),
            Lang::Ru => format!("нет файла {path}"),
        },
        Some(found) => {
            let (mut have, mut want) = (format::bytes(found), format::bytes(f.expected));
            if have == want {
                // Close enough to read the same: the exact numbers.
                (have, want) = (found.to_string(), f.expected.to_string());
            }
            match lang() {
                Lang::En => format!("{path} is {have} instead of {want}"),
                Lang::Ru => format!("{path}: {have} вместо {want}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{TEST_LOCK, set_lang};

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
        assert!(q.text.starts_with("“Film”, 2"), "{}", q.text);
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
