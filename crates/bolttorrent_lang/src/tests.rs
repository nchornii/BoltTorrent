use super::*;
use crate::po::Po;

const HUNGARIAN: &str = r#"# Example
msgid ""
msgstr ""
"Language: hu\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"

msgctxt "the name of your language, in your language"
msgid "English"
msgstr "Magyar"

#. Russian: Настройки
#: views/settings/mod.rs
msgid "Settings"
msgstr "Beállítások"

#, python-brace-format
msgid "{done} of {total} files"
msgstr "{total} fájlból {done}"

#, fuzzy
msgid "Pause"
msgstr "Szünet?"

msgid "Resume"
msgstr ""

msgid "peer"
msgid_plural "peers"
msgstr[0] "partner"
msgstr[1] "partner(ek)"

msgid ""
"Two "
"lines\n"
msgstr ""
"Két "
"sor\n"

#~ msgid "Old"
#~ msgstr "Régi"
"#;

fn folder(files: &[(&str, &str)]) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("bolttorrent-lang-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    files.iter().for_each(|(name, text)| std::fs::write(dir.join(name), text).unwrap());
    dir
}

/// The languages are one list for the whole program: the tests that add to it go one by one.
static ONE_BY_ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn a_file_in_the_users_folder_is_a_language() {
    let _one = ONE_BY_ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder(&[("hu.po", HUNGARIAN), ("ru.po", HUNGARIAN), ("notes.txt", "")]);
    assert_eq!(add_folder(&dir), (true, vec![]));
    let hu = Lang::parse("HU").expect("hu.po is there");
    assert_eq!((hu.as_str(), hu.name()), ("hu", "Magyar"));
    assert!(Lang::all().contains(&hu), "in place of the one the program has");
    assert_eq!(Lang::parse("ru"), Some(Lang::Ru), "the languages of the code have no file");

    speaking(hu, || {
        assert_eq!(L("Settings", "Настройки"), "Beállítások");
        assert_eq!(L("Two lines\n", "Две строки\n"), "Két sor\n");
        // Not translated, to be looked at again, gone from the program, never there: English.
        for en in ["Resume", "Pause", "Old", "Nobody knows this"] {
            assert_eq!(L(en, "?"), en);
        }
        let (done, all) = (3, 9);
        assert_eq!(Lf!("{done} of {total} files", "{done} из {total}", total = all), "9 fájlból 3");
        assert_eq!(Lf!("{done:.1} left", "осталось {rest}", rest = all - done), "3 left");
        let peers = |n| plural(n, ["peer", "peers"], ["пир", "пира", "пиров"]);
        assert_eq!((peers(1), peers(5)), ("partner", "partner(ek)"));
        assert_eq!(plural(2, ["seed", "seeds"], ["сид", "сида", "сидов"]), "seeds");
    });
    assert_eq!(L("Settings", "Настройки"), "Settings", "only this thread, only for a while");

    // The translator saves the file again: the window says the new words.
    std::fs::write(dir.join("hu.po"), HUNGARIAN.replace("Beállítások", "Opciók")).unwrap();
    let later = SystemTime::now() + std::time::Duration::from_secs(5);
    let file = std::fs::File::options().write(true).open(dir.join("hu.po")).unwrap();
    file.set_modified(later).unwrap();
    drop(file);
    assert_eq!(add_folder(&dir), (true, vec![]));
    assert_eq!(speaking(hu, || L("Settings", "Настройки")), "Opciók");
    assert_eq!(add_folder(&dir), (false, vec![]), "nothing new");

    // A slip in the file is told, and the words from before stay.
    std::fs::write(dir.join("hu.po"), "msgid \"Settings").unwrap();
    let (changed, wrong) = add_folder(&dir);
    assert!(!changed && wrong.len() == 1 && wrong[0].1.contains("line 1"), "{wrong:?}");
    assert_eq!(speaking(hu, || L("Settings", "Настройки")), "Opciók");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_made_up_language_marks_every_text() {
    speaking(marked(), || {
        assert_eq!(L("Settings", "Настройки"), "‹Settings›");
        assert_eq!(Lf!("{n} left", "осталось {n}", n = 3), "‹3 left›");
        assert_eq!(plural(1, ["peer", "peers"], ["пир", "пира", "пиров"]), "‹peer›");
        assert_eq!(numbers::decimal("1.5".into()), "1.5", "the marks are no number");
        assert_eq!(numbers::grouped(12_345), "12,345");
    });
    assert!(!Lang::all().contains(&marked()));
}

#[test]
fn the_russian_text_tells_the_meaning() {
    let mut po = Po::parse(HUNGARIAN).unwrap();
    // The first two meanings of one English text, whatever they are.
    let Some((en, ru, what)) = meanings::MEANINGS.first().copied() else { return };
    let entry = |ctx: Option<&str>, text: &str| po::Entry {
        ctx: ctx.map(str::to_owned),
        id: en.to_owned(),
        text: vec![text.to_owned()],
        ..Default::default()
    };
    po.entries.extend([entry(None, "plain"), entry(Some(what), "meant")]);
    let c = Catalog::of(po).unwrap();
    assert_eq!(c.text(en, ru), Some("meant"));
    assert_eq!(c.text(en, "не то"), Some("plain"));
}

#[test]
fn a_file_is_written_as_it_was_read() {
    let po = Po::parse(HUNGARIAN).unwrap();
    assert_eq!(po.field("language"), Some("hu"));
    let find = |id: &str| po.entries.iter().find(|e| e.id == id).unwrap();
    assert_eq!(find("Settings").hints, ["Russian: Настройки"]);
    assert_eq!(find("Settings").places, ["views/settings/mod.rs"]);
    assert_eq!(find("{done} of {total} files").flags, ["python-brace-format"]);
    assert!(find("Pause").fuzzy && find("Old").gone && !find("Resume").done());
    let again = po.write();
    assert_eq!(Po::parse(&again).unwrap(), po);
    assert_eq!(Po::parse(&again.replace('\n', "\r\n")).unwrap(), po, "as an editor on Windows saves it");
    assert_eq!(Po::parse(&again).unwrap().write(), again);
}

#[test]
fn mistakes_of_a_translation_are_told() {
    let head = "msgid \"\"\nmsgstr \"\"\n\"Language: hu\\n\"\n\"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"\n\n";
    let wrong = |rest: &str| check::check("hu", &Po::parse(&format!("{head}{rest}")).unwrap());
    assert!(wrong("msgid \"{n} files\"\nmsgstr \"{n} fájl\"\n").is_empty());
    assert!(wrong("msgid \"{n} files\"\nmsgstr \"{x} fájl\"\n").len() == 2, "a new name, and the old one is lost");
    assert!(wrong("msgid \" and\"\nmsgstr \"és\"\n").len() == 1, "its space is lost");
    assert!(wrong("msgid \"file\"\nmsgid_plural \"files\"\nmsgstr[0] \"fájl\"\n").len() == 1, "a form is missing");
    assert!(wrong("#. It may also use: {n}\nmsgid \"{nth} in line\"\nmsgstr \"{n}. a sorban\"\n").is_empty());
    assert!(!check::check("de", &Po::parse(head).unwrap()).is_empty(), "the file has another name");
}

/// Every file of `languages/`: a pull request with a mistake in it fails here, with these words.
#[test]
fn the_files_of_the_program_are_right() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../languages");
    let mut said = Vec::new();
    for entry in std::fs::read_dir(root).unwrap().flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let Some(code) = name.strip_suffix(".po") else { continue };
        match Po::parse(&std::fs::read_to_string(&path).unwrap()) {
            Ok(po) => said.extend(check::check(code, &po).into_iter().map(|w| format!("languages/{name}: {w}"))),
            Err(e) => said.push(format!("languages/{name}: {e}")),
        }
        assert!(Lang::parse(code).is_some(), "{name} is not in the program");
        let own = packed::PACKED.iter().find(|p| p.0 == code).unwrap();
        assert!(own.1 != code, "{name} does not say the language's name");
    }
    assert!(said.is_empty(), "\n{}", said.join("\n"));
}

#[test]
fn the_languages_of_the_system_choose_the_first_one() {
    let _one = ONE_BY_ONE.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(Lang::of_system(["ru-RU", "en-US"]), Lang::Ru);
    assert_eq!(Lang::of_system(["xx-XX", "en-GB", "ru-RU"]), Lang::En);
    assert_eq!(Lang::of_system(["be-BY", "ru-RU"]), Lang::Ru);
    assert_eq!(Lang::of_system(Vec::<String>::new()), Lang::En);
}
