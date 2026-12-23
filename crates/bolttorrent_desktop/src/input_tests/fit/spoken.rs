//! Every text of the window can be translated: it comes through `L`, `Lf!`, `plural` or the like. The
//! window is laid out in a made-up language that says each text it is asked for in ‹marks›
//! (`bolttorrent_lang::marked`), and what stands on screen without them never asked.

use super::*;
use crate::input_tests::fit::sources::Dictionary;

/// Names made of the same letters as the window's own words: a folder and an RSS folder of the demo, a
/// country's code, a site cut short.
const NAMES: &[&str] = &["Downloads", "Series", "GB", "Internet Archive — 19…"];

/// A name, a path, a key (a Mac's has its signs before it), or a page that is not translated: what a
/// version brought is in English and Russian.
fn a_name(text: &str, scene: &Scene) -> bool {
    let version = |v: &str| v.trim().chars().all(|c| c.is_ascii_digit() || c == '.');
    NAMES.contains(&text)
        || text.strip_prefix("BoltTorrent").is_some_and(version)
        || text.trim_start_matches(['⌘', '⇧', '⌥', '⌃']).chars().count() == 1
        || text.contains(":\\")
        || text.ends_with(':') && text.len() == 2
        || matches!(scene.open(), "news" | "whatsnew")
}

/// `text` without what stands in the marks. A sentence that is shown in parts has lost one of them.
fn past_the_marks(text: &str) -> String {
    let mut out = String::new();
    let mut deep = 0;
    for c in text.chars() {
        match c {
            '‹' => deep += 1,
            '›' if deep == 0 => out.clear(),
            '›' => deep -= 1,
            c if deep == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

#[test]
fn every_text_asks_the_languages() {
    let scenes = scenes::asked();
    let jobs = shared(&scenes, 12, &[bolttorrent_lang::marked()]);
    let english = Dictionary::of(Lang::En);
    let past = Mutex::new(BTreeMap::<String, String>::new());
    let marked = AtomicUsize::new(0);
    on_all_cores(&jobs, |(lang, some), letters| {
        let mut g = Glass::new(&scenes[some[0]], *lang, letters.clone());
        for &n in some {
            g.show(&scenes[n]);
            g.resize(Pane::of(&scenes[n]).sizes()[0]);
            for t in &g.frame().texts {
                let rest = past_the_marks(&t.text);
                marked.fetch_add(usize::from(rest.len() < t.text.len()), Ordering::Relaxed);
                let rest = rest.trim();
                // What is not made of the window's words is a name, a path or what somebody typed.
                if rest.chars().any(char::is_alphabetic) && !a_name(rest, &scenes[n]) && english.makes(rest) {
                    let place = || format!("{} | «{}»", scenes[n].0, t.text);
                    past.lock().unwrap().entry(rest.to_owned()).or_insert_with(place);
                }
            }
        }
    });
    let past = past.into_inner().unwrap();
    assert!(marked.into_inner() > 1000 || scenes::ask().is_some(), "the texts are marked");
    let told: Vec<String> = past.iter().map(|(text, place)| format!("«{text}»: {place}")).collect();
    assert!(
        told.is_empty(),
        "{} texts are the same in every language; give them to `L` or `Lf!`, or to `NAMES` if they are names\n{}",
        told.len(),
        told.join("\n"),
    );
}

/// Nothing a person on Linux can come across speaks of Windows or of a Mac, of their parts or of
/// their paths: what stands on screen in any scene, and what was asked of the languages for it (a
/// hint nobody has pointed at yet). A text for another system gets its own in `linux_texts.rs`.
#[cfg(target_os = "linux")]
#[test]
fn nothing_here_speaks_of_another_system() {
    /// Names of windows in the menu, not the system; and names of files, which are checked for every
    /// system they may be carried to.
    const FINE: &[&str] = &[
        "Windows",
        "Windows and search",
        "Windows keeps this name for a device",
        "Это имя Windows оставляет для устройства",
    ];
    /// Asked for with their page, on rows that are left out of it here.
    const NOT_SHOWN: &[&str] = &[
        "Windows default apps",
        "Приложения по умолчанию в\u{a0}Windows",
        "If the switches above don't stick, make BoltTorrent the default in Windows Settings.",
        "Если переключатели выше не сработали: назначить BoltTorrent вручную в\u{a0}параметрах Windows",
        "Windows and Office then warn before opening such files (SmartScreen, Protected View).",
        "Тогда Windows и Office предупредят перед открытием таких файлов (SmartScreen, защищённый просмотр)",
        "This version of Windows has no Mica; the window stays opaque.",
        "В этой версии Windows нет Mica, окно остаётся непрозрачным",
        "For a .cmd, .bat or another console program. Off: it runs without a window.",
        "Для .cmd, .bat и других консольных программ. Выключено: они работают без окна",
    ];
    let words = regex::Regex::new(
        r"\bWindows\b|\bMac\b|\bmacOS\b|Мак[аеу]?\b|\bExplorer\b|Проводник|Recycle|[Tt]askbar|панел[ьи] задач|DPAPI|\bFinder\b|SmartScreen|PowerShell|cmd\.exe|⌘|\breg(istry|edit)\b|реестр",
    )
    .unwrap();
    let paths = regex::Regex::new(r"\b[A-Z]:\\|\.exe\b|\.cmd\b|\.bat\b|%APPDATA%").unwrap();
    let scenes = scenes::asked();
    let jobs = shared(&scenes, 12, &[Lang::En, Lang::Ru]);
    let told = Mutex::new(BTreeMap::<String, String>::new());
    let seen = AtomicUsize::new(0);
    on_all_cores(&jobs, |(lang, some), letters| {
        let mut g = Glass::new(&scenes[some[0]], *lang, letters.clone());
        let tell = |text: &str, place: String| {
            if !FINE.contains(&text) {
                told.lock().unwrap().entry(text.to_owned()).or_insert(place);
            }
        };
        for &n in some {
            // What a version brought is told as it was, on every system, and a copy of the settings
            // may come from any of them.
            if matches!(scenes[n].open(), "news" | "whatsnew" | "importsettings") {
                continue;
            }
            g.show(&scenes[n]);
            g.resize(Pane::of(&scenes[n]).sizes()[0]);
            for t in &g.frame().texts {
                seen.fetch_add(1, Ordering::Relaxed);
                if words.is_match(&t.text) || NOT_SHOWN.contains(&t.text.as_ref()) {
                    tell(&t.text, scenes[n].0.clone());
                }
            }
        }
        for (text, said) in &g.words().said {
            if (words.is_match(text) || paths.is_match(text)) && !NOT_SHOWN.contains(&text.as_str()) {
                tell(text, said.at.to_string());
            }
        }
    });
    assert!(seen.into_inner() > 1000 || scenes::ask().is_some());
    let told: Vec<String> =
        told.into_inner().unwrap().iter().map(|(text, place)| format!("«{text}»: {place}")).collect();
    assert!(told.is_empty(), "{} texts are another system's\n{}", told.len(), told.join("\n"));
}
