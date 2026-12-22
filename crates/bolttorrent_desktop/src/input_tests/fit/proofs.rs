//! That the check looks at everything, and sees what it is for.

use gpui_kit::{IntoElement, ParentElement as _, Render, Styled as _, Window, div};

use super::*;
use crate::i18n::L;

/// The views `AppView` draws over the window that `--open` calls by another name, or that come
/// with another option.
const OTHER_NAMES: [(&str, &str); 4] = [
    // `--toast`, each kind of them.
    ("toasts", ""),
    ("picker", "look"),
    // One view for the file going out and coming in.
    ("settings_file", "importsettings"),
    // `--look`.
    ("classic", ""),
];

#[test]
fn every_dialog_has_a_name() {
    let open = scenes::values("--open");
    let app = include_str!("../../app.rs");
    let start = app.find("impl Render for AppView").expect("AppView draws itself in app.rs");
    let views: Vec<&str> = app[start..]
        .split(".child(self.")
        .skip(1)
        .filter_map(|s| s.split_once(".clone())").map(|s| s.0))
        .filter(|s| s.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
        .collect();
    assert!(views.len() > 20, "the views over the window are not found in app.rs any more: {views:?}");
    for v in views {
        let name = OTHER_NAMES.iter().find(|n| n.0 == v).map_or(v.replace('_', ""), |n| n.1.to_owned());
        assert!(
            name.is_empty() || open.contains(&name),
            "nothing looks whether the texts of `AppView::{v}` fit: give it a name in `--open` \
             (cli.rs, AppModel::apply_start), or name it in OTHER_NAMES",
        );
    }
}

/// A name that opens nothing would be a scene that looks at the bare window again.
#[test]
fn every_name_opens_something() {
    let names = scenes::values("--open");
    let empty = Mutex::new(Vec::new());
    on_all_cores(&names, |name, letters| {
        // Files play in the user's own player; the details stand beside the list without asking.
        if name == "player" || name == "details" {
            return;
        }
        let bare = Scene::new("look=tablo&mode=intake");
        let scene = Scene::new(&format!("look=tablo&mode=intake&open={name}"));
        let mut g = Glass::new(&bare, Lang::En, letters.clone());
        let size = Pane::Main.sizes()[1];
        g.show(&bare);
        g.resize(size);
        let was = g.frame().print();
        g.show(&scene);
        g.resize(size);
        if g.frame().print() == was {
            empty.lock().unwrap().push(name.clone());
        }
    });
    let empty = empty.into_inner().unwrap();
    assert!(empty.is_empty(), "`--open` shows nothing for {empty:?}");
}

/// Texts that are wrong in every way the check knows, and a few that are not.
struct Bad;

impl Render for Bad {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let grey = gpui_kit::rgb(0x808080);
        let row = |y: f32| div().absolute().left(px(10.)).top(px(y)).h(px(20.)).whitespace_nowrap();
        div()
            .size_full()
            .bg(gpui_kit::white())
            .font_family("Inter")
            .text_size(px(14.))
            .child(row(0.).child(L("Fits well", "Помещается")))
            .child(row(30.).w(px(60.)).overflow_hidden().child(L("Cut at the side", "Обрезано сбоку")))
            .child(row(60.).w(px(60.)).truncate().child(L("Shortened words", "Сокращённые слова")))
            .child(row(90.).w(px(60.)).truncate().child("A name of a torrent"))
            // One that begins like a text of the window's: it stays a name.
            .child(row(90.).left(px(200.)).w(px(60.)).truncate().child("Cut at the end, 2024"))
            .child(row(120.).w(px(40.)).bg(grey).child(L("Wider than its box", "Шире своей рамки")))
            .child(row(150.).child(L("Under the next one", "Под следующим")))
            .child(row(152.).left(px(60.)).child("4 KB/s"))
            .child(row(180.).h(px(6.)).overflow_hidden().child(L("Half as high", "Вполовину ниже")))
            .child(row(210.).w(px(20.)).overflow_hidden().child("1250"))
            .child(row(240.).w(px(10.)).overflow_hidden().child(crate::theme::svg_icon("plus", 16., grey.into())))
    }
}

#[test]
fn the_rules_see_what_is_wrong() {
    said::listen();
    crate::i18n::set_lang(Lang::En);
    let letters = Arc::new(Letters::new());
    let reader = Reader::new(letters.clone());
    let r = reader.clone();
    let assets = Arc::new(crate::icons::Assets);
    let mut app =
        HeadlessAppContext::with_platform(letters.clone(), assets, move || Ok(Some(Box::new(r.clone()))));
    let window = app.open_window(gpui_kit::size(px(400.), px(300.)), |_, cx| cx.new(|_| Bad)).unwrap();
    app.capture_screenshot(window.into()).unwrap();
    let f = reader.frame.borrow().clone();
    let told: Vec<String> =
        rules::faults(&f, &Words::new(said::so_far()), &letters).iter().map(Fault::to_string).collect();
    let want = [
        "«Cut at the side» is cut at the side",
        "«1250» is cut at the side",
        "«icons/plus.svg» is cut at the side",
        "«Half as high» is cut at the top or the bottom",
        "«Shortened words» is shortened to «",
        "«Wider than its box» goes out of its box",
        "«Under the next one» and «4 KB/s» lie over each other",
    ];
    for w in want {
        assert!(told.iter().any(|t| t.starts_with(w)), "not seen: {w}\n{}", told.join("\n"));
    }
    // The name may be shortened, and nothing is wrong with the first line.
    assert_eq!(told.len(), want.len(), "{}", told.join("\n"));
    assert!(told.iter().any(|t| t.contains("proofs.rs:")), "a failure says where the words are");
}

#[test]
fn a_translation_without_room_is_seen() {
    let label = |lang, text: &str, width, room| {
        let key = ["views/list/mod.rs:1", "at once", "960×640", "look=tablo"].map(str::to_owned);
        (lang, Label { key, text: text.to_owned(), width, room })
    };
    let en = label(Lang::En, "at once", 40., 90.);
    let told = |ru| too_long(&[en.clone(), ru]).len();
    assert_eq!(told(label(Lang::Ru, "торрентов сразу", 88., 90.)), 1, "longer, and the box is full");
    assert_eq!(told(label(Lang::Ru, "торрентов сразу", 88., 140.)), 0, "its box grew with it");
    assert_eq!(told(label(Lang::Ru, "сразу", 45., 90.)), 0, "there is room");
}
