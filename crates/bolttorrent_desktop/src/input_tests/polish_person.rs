//! What a walk through the window as somebody who only wants a film stumbled over (2026-12-22,
//! `docs/internal/polish-2026-12-22/review-person.md`).

use super::{polish_settings::Finder, *};
use crate::{
    api::{Source, StateName},
    i18n::Lang,
};

/// A window with what most people have.
fn plain(cx: &mut TestAppContext, look: Look) -> Win {
    open_with(cx, look, Scenario::Plain, Prefs::default(), StartOptions::default())
}

/// People say more than a row does, and the row must be first all the same.
const SAID_FULLY: &[(&str, &str)] = &[
    ("ночью медленнее", "set-sch-on"),
    ("крупнее буквы", "set-text-row"),
    ("куда качать фильмы", "set-dl-dir"),
    #[cfg(not(target_os = "macos"))]
    ("звук когда скачалось", "set-al-sound"),
    ("не раздавать после скачивания", "set-ratio-row"),
    ("скорость ночью", "set-sch-on"),
    ("чтобы ночью качало медленнее", "set-sch-on"),
    ("телефон управлять", "set-web-on"),
    ("не спать пока качается", "set-keep-awake"),
    ("тёмная тема вечером", "set-look-mode-row"),
    ("slower at night please", "set-sch-on"),
    ("bigger letters", "set-text-row"),
    ("where to save movies", "set-dl-dir"),
    ("don't seed after the download", "set-ratio-row"),
];

#[gpui_kit::test]
fn a_word_too_many_does_not_empty_the_search(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    let mut bad = Vec::new();
    for lang in [Lang::Ru, Lang::En] {
        crate::i18n::set_lang(lang);
        let mut w = plain(cx, Look::Tablo);
        let finder = Finder::new(&mut w);
        for (q, want) in SAID_FULLY {
            let got = Finder::ask(&finder, &mut w, q);
            let first: Vec<_> = got.iter().take(6).map(|(_, id)| id.as_str()).collect();
            if first.first() != Some(want) || got.len() > 12 {
                bad.push(format!("{lang:?} «{q}»: {want} is wanted first, got {first:?} of {}", got.len()));
            }
        }
        assert!(Finder::ask(&finder, &mut w, "синий трактор").is_empty(), "{lang:?}: nothing is made up");
    }
    crate::i18n::set_lang(Lang::En);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The palette takes the same questions, and its commands do without the little words.
#[gpui_kit::test]
fn the_palette_understands_whole_sentences(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::Ru);
    let mut w = plain(cx, Look::Tablo);
    let mut go = |typed: &str| {
        w.keys("ctrl-p");
        w.type_text(typed);
        w.frames(3);
        w.keys("enter");
        w.frames(6);
        let at = w.read(|m| {
            let settings = m.settings_open.then_some(m.settings_section);
            (settings, m.create_open, m.gate.is_some())
        });
        w.update_model(|m, cx| m.close_all_dialogs(cx));
        w.frames(2);
        at
    };
    assert_eq!(go("ночью медленнее").0, Some(crate::model::SettingsSection::Speed));
    // Finding 6: the door to sharing is called what it opens, and answers to its old name.
    for q in ["поделиться", "поделиться с другом", "создать торрент"] {
        assert!(go(q).1, "«{q}» opens the sharing");
    }
    assert!(go("как добавить торрент").2, "the little word is not asked of the command");
    crate::i18n::set_lang(Lang::En);
}

/// Every download as its state is now, by name.
fn states(w: &mut Win) -> Vec<(String, StateName)> {
    w.read(|m| {
        let all = &m.snap.as_ref().unwrap().torrents;
        all.iter().map(|t| (t.info_hash.clone(), t.state)).collect()
    })
}

/// «Возобновить все» undoes «Приостановить все»: a download paused by itself before that stays
/// paused, a note tells of it and can start it too. With nothing paused so, all are meant.
#[gpui_kit::test]
fn resume_all_leaves_what_was_paused_by_hand(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = plain(cx, look);
        let by_hand = |w: &mut Win| {
            w.read(|m| {
                let all = &m.snap.as_ref().unwrap().torrents;
                all.iter().filter(|t| t.state == StateName::Paused).count()
            })
        };
        // The one paused on purpose.
        let mine = states(&mut w).into_iter().find(|(_, s)| *s == StateName::Downloading).unwrap().0;
        let others = by_hand(&mut w);
        let call = w.read(|m| m.backend().set_paused(vec![mine.clone()], true));
        w.update_model(|m, cx| m.act("", call, cx).detach());
        w.wait(|m| m.torrent(&mine).unwrap().state == StateName::Paused);
        w.keys("ctrl-alt-p");
        w.tick_until("all stand", |w| {
            states(w).iter().all(|(_, s)| !matches!(s, StateName::Downloading | StateName::Seeding))
        });
        w.keys("ctrl-alt-r");
        w.tick_until("the others go on", |w| by_hand(w) == others + 1);
        assert_eq!(w.read(|m| m.torrent(&mine).unwrap().state), StateName::Paused, "{look:?}");
        let note = w.read(|m| m.toasts.iter().find(|t| t.action.is_some()).map(|t| t.text.clone()));
        assert!(note.is_some_and(|t| t.ends_with(&format!(": {}", others + 1))), "{look:?}");
        // Pressed again there is nothing of «Приостановить все» left: those that wait are meant.
        w.keys("ctrl-alt-r");
        w.tick_until("all go on", |w| by_hand(w) == 0);
    }
}

/// An address that may be a page is asked first: «Скачать» waits, and a page is told as one, with
/// the way to it instead of another try.
#[gpui_kit::test]
fn a_web_page_is_not_a_torrent(cx: &mut TestAppContext) {
    const PAGE: &str = "https://bt.example.org/forum/viewtopic.php?t=6512340";
    let mut w = plain(cx, Look::Classic);
    let had = states(&mut w).len();
    w.clip(PAGE);
    w.keys("ctrl-v");
    w.frames(2);
    // Pressed at once: nothing is downloaded from it.
    w.keys("enter");
    w.click_at("g-start");
    assert!(w.read(|m| m.gate.is_some()), "the dialog waits for what the address gives");
    w.tick_until("the page is told", |w| w.drawn("g-error"));
    assert!(!w.drawn("g-retry"));
    w.click_at("g-open-page");
    assert_eq!(w.cx.opened_url().as_deref(), Some(PAGE));
    w.update_model(|m, cx| m.open_gate(None, cx));

    // Among others: they go, and the page stays to be opened.
    let magnet = |n: u8| Source::Magnet(format!("magnet:?xt=urn:btih:{n:040x}&dn=Torrent+{n}"));
    let sources = vec![magnet(1), Source::Url(PAGE.into()), magnet(2)];
    w.update_model(|m, cx| m.ask_about(crate::api::Kind::Intake, sources, cx));
    w.frames(2);
    w.click_at("g-start");
    w.tick_until("both magnets are in the list", |w| states(w).len() == had + 2);
    let left = w.read(|m| m.gate_sources().cloned().collect::<Vec<_>>());
    assert_eq!(left, [Source::Url(PAGE.into())]);
    w.update_model(|m, cx| m.open_gate(None, cx));

    // An address of a .torrent is one by its looks: as before, there is no need to wait.
    w.update_model(|m, cx| {
        m.receive(vec![Source::Url("https://example.org/dl/One.torrent?key=1".into())], cx)
    });
    w.frames(2);
    w.keys("enter");
    w.wait(|m| m.gate.is_none());
}

/// «Не показывать окно добавления»: the note about a page leads to it too.
#[gpui_kit::test]
fn a_page_added_without_the_dialog_is_told(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    let mut adding = w.read(|m| m.snap.as_ref().unwrap().settings.adding.clone());
    adding.show_dialog = false;
    let call = w.read(|m| m.backend().set_adding(adding));
    w.update_model(|m, cx| m.act("", call, cx).detach());
    w.wait(|m| !m.snap.as_ref().unwrap().settings.adding.show_dialog);
    w.update_model(|m, cx| m.receive(vec![Source::Url("https://example.org/a-page".into())], cx));
    let told = |m: &AppModel| m.toasts.iter().find(|t| t.action.is_some()).cloned();
    w.tick_until("a note", |w| w.read(|m| told(m).is_some()));
    let note = w.read(told).unwrap();
    assert!(note.text.starts_with("This is a web page"), "{}", note.text);
    w.update_model(|m, cx| (note.action.unwrap().run)(m, cx));
    assert_eq!(w.cx.opened_url().as_deref(), Some("https://example.org/a-page"));
}

/// A tick of a dialog is Space's; Enter there presses the main button, whether the mouse or Tab
/// led to it. What would delete for good waits for its button.
#[gpui_kit::test]
fn enter_on_a_tick_presses_the_main_button(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    let first = |w: &mut Win| {
        let hash = states(w)[0].0.clone();
        let h = hash.clone();
        w.update_model(|m, cx| m.ask_remove(Some(vec![h]), cx));
        w.frames(2);
        hash
    };
    // Ticked and unticked with the mouse, then Enter: it is removed, its files stay.
    let hash = first(&mut w);
    w.click_at("rm-files");
    w.click_at("rm-files");
    w.press("enter");
    w.tick_until("it is removed", |w| w.read(|m| m.torrent(&hash).is_none()));
    // Tab leads to the tick, Space ticks it, and Enter deletes nothing for good.
    let hash = first(&mut w);
    w.keys("tab");
    w.press("space");
    w.press("enter");
    w.frames(3);
    assert!(w.read(|m| m.removing.is_some() && m.torrent(&hash).is_some()), "never for good");
    w.press("space");
    w.press("enter");
    w.tick_until("it is removed", |w| w.read(|m| m.torrent(&hash).is_none()));
}

/// ▷ goes on, the clapperboard plays: a finished download that stands has both, and its wide
/// button still opens the folder.
#[gpui_kit::test]
fn a_finished_one_on_pause_goes_on_from_the_panel(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    w.cx.simulate_resize(gpui_kit::size(px(1500.), px(900.)));
    let hash = w.read(|m| {
        let all = &m.snap.as_ref().unwrap().torrents;
        let t = all.iter().find(|t| t.finished && crate::views::list::menu::playable(t));
        t.expect("a finished film").info_hash.clone()
    });
    let call = w.read(|m| m.backend().set_paused(vec![hash.clone()], true));
    w.update_model(|m, cx| m.act("", call, cx).detach());
    w.wait(|m| m.torrent(&hash).unwrap().state == StateName::Paused);
    let h = hash.clone();
    w.update_model(|m, cx| m.select(Some(h), cx));
    w.frames(3);
    assert!(w.drawn("panel-open") && w.drawn("panel-play"));
    w.click_at("panel-seed");
    w.wait(|m| m.torrent(&hash).unwrap().state != StateName::Paused);
    w.frames(2);
    assert!(!w.drawn("panel-seed") && w.drawn("panel-pause"));
}

/// One line and one page for a torrent, a link or several; the old keys still open it, and the
/// caret waits for the link.
#[gpui_kit::test]
fn one_door_for_files_and_links(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Classic);
    for keys in ["ctrl-o", "ctrl-shift-o"] {
        w.keys(keys);
        w.frames(3);
        assert!(w.read(|m| m.gate.as_ref().is_some_and(|g| g.source.is_none())), "{keys}");
        w.type_text("magnet");
        let typed: Vec<String> =
            w.boxes_on_screen().into_iter().map(|(b, _)| b).map(|b| b.value(&mut w.cx)).collect();
        assert!(typed.iter().any(|t| t == "magnet"), "{keys}: {typed:?}");
        w.update_model(|m, cx| m.open_gate(None, cx));
        w.frames(3);
    }
}

/// Classic's bar tells of a disk too small for what still downloads, as Tablo's does.
#[gpui_kit::test]
fn classic_warns_that_the_downloads_will_not_fit(cx: &mut TestAppContext) {
    let full = |cx: &mut TestAppContext, scenario| {
        open_with(cx, Look::Classic, scenario, Prefs::default(), StartOptions::default())
    };
    let mut w = full(cx, Scenario::Full);
    w.tick_until("the disk answered", |w| w.drawn("cl-sb-free"));
    assert!(w.drawn("cl-sb-short"), "D: has 317 MB");
    // Room made in «Освободить место» is seen as soon as it closes.
    w.click_at("cl-sb-free");
    w.tick_until("the finished ones are listed", |w| w.drawn("space-row-0"));
    w.click_at("space-row-0");
    w.click_at("space-go");
    w.click_at("confirm-ok");
    w.tick_until("it is gone", |w| !w.drawn("space-spin") && w.read(|m| m.win.confirm.is_none()));
    w.frames(3);
    std::thread::sleep(Duration::from_millis(50));
    w.update_model(|m, cx| m.close_space(cx));
    w.frames(2);
    for _ in 0..20 {
        w.cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
    w.frames(2);
    assert!(w.drawn("cl-sb-free") && !w.drawn("cl-sb-short"), "at once, not half a minute later");
    let mut w = full(cx, Scenario::Plain);
    w.tick_until("the disk answered", |w| w.drawn("cl-sb-free"));
    assert!(!w.drawn("cl-sb-short"));
}

/// The step of the panel is the menu's, and RSS's menu calls it as its page does.
#[gpui_kit::test]
fn one_name_for_one_step(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    for lang in [Lang::En, Lang::Ru] {
        crate::i18n::set_lang(lang);
        let mut w = plain(cx, Look::Tablo);
        let t = w.read(|m| {
            let all = &m.snap.as_ref().unwrap().torrents;
            all.iter().find(|t| !t.forced).unwrap().clone()
        });
        assert_eq!(crate::why::Act::StartNow.label(), crate::views::list::menu::force_label(&t));
    }
    crate::i18n::set_lang(Lang::En);
}

/// ↓ in the find box is Enter: the first row found, and the keys are the list's.
#[gpui_kit::test]
fn down_leaves_the_find_box(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = plain(cx, look);
        w.keys("ctrl-f");
        w.type_text("a");
        w.frames(2);
        w.keys("down");
        w.frames(2);
        let first = w.read(|m| m.selected.get(m.mode).clone());
        assert!(first.is_some(), "{look:?}");
        w.keys("down");
        w.frames(2);
        let second = w.read(|m| m.selected.get(m.mode).clone());
        assert!(second.is_some() && second != first, "{look:?}: the list has the keys");
        assert_eq!(w.read(|m| m.search.clone()), "a", "{look:?}");
    }
}

/// An article remembers the torrent it became: with another name and after a new start of the
/// window it is «В списке», not «Скачано».
#[gpui_kit::test]
fn an_article_knows_its_torrent(cx: &mut TestAppContext) {
    use crate::views::have::{Have, Offer};
    let mut w = plain(cx, Look::Tablo);
    let b = w.read(|m| m.backend());
    let items = futures::executor::block_on(b.rss_items(None)).unwrap();
    let new = |x: &&crate::api::RssItem| !x.downloaded && x.link.ends_with(".torrent");
    let x = items.iter().find(new).expect("a new article").clone();
    let had: Vec<String> = states(&mut w).into_iter().map(|(h, _)| h).collect();
    w.update_model(|m, cx| m.receive(vec![Source::Url(x.link.clone())], cx));
    w.frames(2);
    w.keys("enter");
    let new = |w: &mut Win| states(w).into_iter().map(|(h, _)| h).find(|h| !had.contains(h));
    w.tick_until("it is in the list", |w| new(w).is_some());
    let hash = new(&mut w).unwrap();
    // As after a new start: the window has forgotten which link gave what.
    w.update_model(|m, _| m.added_links.clear());
    let now = futures::executor::block_on(b.rss_items(None)).unwrap();
    let now = now.into_iter().find(|i| i.id == x.id).unwrap();
    assert!(now.downloaded);
    let found = w.read(|m| {
        let mut h = Have::default();
        h.follow(m);
        let offer = Offer { link: &now.link, hash: now.info_hash.as_deref(), title: "Another name", size: None };
        h.find(offer, m).map(|t| t.info_hash.clone())
    });
    assert_eq!(found, Some(hash.clone()));
    // Added by hand it has no category, and none is made up of an empty word.
    assert_eq!(w.read(|m| m.torrent(&hash).unwrap().category.clone()), None);
}

/// «Перенести на E:…» frees the full disk and keeps the torrents: one question with the folder,
/// then they lie there, and the download that had no room goes on.
#[gpui_kit::test]
fn a_full_disk_is_freed_by_moving(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open_with(cx, look, Scenario::Full, Prefs::default(), StartOptions::default());
        w.update_model(|m, cx| m.open_space(None, cx));
        w.tick_until("the finished ones are listed", |w| w.drawn("space-row-0") && w.drawn("space-move"));
        let had = states(&mut w).len();
        w.click_at("space-move");
        assert!(w.read(|m| m.win.confirm.is_none()), "{look:?}: nothing is ticked");
        w.click_at("space-row-0");
        w.click_at("space-row-1");
        w.click_at("space-move");
        let (title, text) =
            w.read(|m| m.win.confirm.as_ref().map(|c| (c.title.clone(), c.text.clone()))).expect("a question");
        let plain = |s: String| s.replace('\u{a0}', " ");
        assert_eq!(plain(title), "Move 2 torrents to E:?", "{look:?}");
        assert_eq!(plain(text), "The files (110 GB) go to E:\\Video. Seeding goes on from there.");
        w.click_at("confirm-ok");
        // One after another, the demo takes a second for each.
        for name in ["Blender Open Movies", "Silent films"] {
            w.tick_until(&format!("{name} lies on E:"), |w| {
                w.read(|m| {
                    let all = &m.snap.as_ref().unwrap().torrents;
                    let t = all.iter().find(|t| t.name.starts_with(name)).unwrap();
                    t.folder.starts_with("E:\\Video\\")
                })
            });
        }
        assert_eq!(states(&mut w).len(), had, "{look:?}: nothing left the list");
        w.tick_until("the stopped download goes on", |w| {
            w.read(|m| {
                let all = &m.snap.as_ref().unwrap().torrents;
                all.iter().all(|t| t.state != StateName::Error)
            })
        });
        w.keys("escape");
        assert!(!w.read(|m| m.space_open), "{look:?}");
    }
}
