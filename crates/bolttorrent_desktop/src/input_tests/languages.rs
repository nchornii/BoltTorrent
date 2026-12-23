//! The languages of the window in the hands of a user: the list in Settings, and a translation of
//! their own that they save and look at.

use super::*;
use crate::i18n::Lang;

fn translation(settings: &str) -> String {
    format!(
        "msgid \"\"\nmsgstr \"\"\n\"Language: qaa\\n\"\n\"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"\n\n\
         msgctxt \"{}\"\nmsgid \"{}\"\nmsgstr \"Próba\"\n\n\
         msgid \"Settings\"\nmsgstr \"{settings}\"\n",
        bolttorrent_lang::OWN_NAME.0,
        bolttorrent_lang::OWN_NAME.1,
    )
}

fn told(w: &mut Win) -> Vec<String> {
    w.read(|m| m.toasts.iter().map(|t| t.message()).collect())
}

#[gpui_kit::test]
fn a_translation_of_ones_own_is_chosen_and_read_again(cx: &mut TestAppContext) {
    let data = std::env::temp_dir().join(format!("bolttorrent-own-{}", std::process::id()));
    let folder = data.join("languages");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("qaa.po");
    std::fs::write(&file, translation("Beállítások")).unwrap();
    crate::i18n::find_own(&data);

    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_settings(true, Some(crate::model::SettingsSection::General), cx));
    // The list of the languages, each by its own name.
    w.click_at("set-lang-sel");
    let own = Lang::parse("qaa").unwrap();
    let at = Lang::all().iter().position(|l| *l == own).unwrap();
    w.click_at(format!("set-lang-opt-{at}").leak());
    assert_eq!((crate::i18n::lang(), w.read(|m| m.prefs.lang)), (own, own));
    assert_eq!(crate::i18n::L("Settings", "Настройки"), "Beállítások");

    // Saved again in an editor: the words are there on coming back to the window.
    let save = |text: &str, later: u64| {
        std::fs::write(&file, text).unwrap();
        let time = std::time::SystemTime::now() + std::time::Duration::from_secs(later);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
    };
    save(&translation("Opciók"), 5);
    w.update_model(|m, cx| m.look_at_own_languages(cx));
    assert_eq!(crate::i18n::L("Settings", "Настройки"), "Opciók");
    assert!(told(&mut w).is_empty());

    // With a mistake in the file the words from before stay, and its line is told, once.
    save("msgid \"Settings", 10);
    w.update_model(|m, cx| m.look_at_own_languages(cx));
    let said = told(&mut w);
    assert!(said.len() == 1 && said[0].contains("qaa.po") && said[0].contains("line 1"), "{said:?}");
    w.update_model(|m, cx| m.look_at_own_languages(cx));
    assert_eq!(told(&mut w).len(), 1);
    assert_eq!(crate::i18n::L("Settings", "Настройки"), "Opciók");
    std::fs::remove_dir_all(data).unwrap();
}
