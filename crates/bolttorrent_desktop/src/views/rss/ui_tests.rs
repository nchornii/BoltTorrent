//! The tool windows (RSS, Search, Search plugins) in a headless GPUI window on the demo engine,
//! with the app's own key bindings: what a click, a key or Ctrl+V really does. The clipboard is
//! the test platform's, never the system's.

use std::sync::Arc;

use gpui_kit::{
    AnyWindowHandle, Bounds, ClipboardItem, FocusHandle, Focusable as _, Render, TestAppContext, WindowBounds,
    WindowOptions, component::input::InputState, point, size, test::TestWindowExt as _,
};

use super::*;
use crate::{
    api::{
        Backend,
        demo::{DemoBackend, DemoOptions},
    },
    app::{CloseTop, PasteLink},
    appearance::Appearance,
    model::StartOptions,
    prefs::{Look, Prefs},
    views::{search::SearchView, search_plugins::PluginsDialog},
};

/// A bare root under the three windows that answers Ctrl+V and Esc as the app's root does.
pub struct Harness {
    pub model: Entity<AppModel>,
    pub rss: Entity<RssView>,
    pub search: Entity<SearchView>,
    pub plugins: Entity<PluginsDialog>,
    focus: FocusHandle,
    /// How often Ctrl+V got past a text box to the window (the app would add a link).
    pub pasted_links: usize,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            // The app root's context: the window's own Ctrl+V and Esc are bound in it.
            .key_context(crate::app::WINDOW)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &PasteLink, _, _| this.pasted_links += 1))
            .on_action(cx.listener(|this, _: &CloseTop, _, cx| {
                this.model.update(cx, |m, cx| m.escape(cx))
            }))
            .child(self.rss.clone())
            .child(self.search.clone())
            .child(self.plugins.clone())
    }
}

pub struct Ui {
    pub window: AnyWindowHandle,
    pub h: Entity<Harness>,
    _lang: parking_lot::MutexGuard<'static, ()>,
}

impl Ui {
    pub fn model(&self, cx: &mut TestAppContext) -> Entity<AppModel> {
        self.h.read_with(cx, |h, _| h.model.clone())
    }

    /// Runs `f` in the window, then lets the answers of the demo engine come in and the
    /// window draw them.
    pub fn act<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Window, &mut gpui_kit::App) -> R,
    ) -> R {
        let r = cx.update_window(self.window, |_, w, cx| f(w, cx)).unwrap();
        self.settle(cx);
        r
    }

    pub fn settle(&self, cx: &mut TestAppContext) {
        // On a busy computer an answer's timer can fire before `wait_engine`.
        cx.executor().allow_parking();
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update_window(self.window, |_, w, cx| w.render_frame(cx))
                .unwrap();
        }
    }

    /// Waits out the demo engine's answers that take real time (a refresh, a Torznab
    /// search: `futures_timer` on its own thread), so that none of them wakes a task after
    /// the test has ended.
    pub fn wait_engine(&self, cx: &mut TestAppContext, ms: u64) {
        // In steps: an answer may start the next wait (the add dialog off: read the link,
        // then add it).
        for _ in 0..ms.div_ceil(100) {
            std::thread::sleep(std::time::Duration::from_millis(100));
            // A running search is polled on the test's own clock.
            cx.executor().advance_clock(std::time::Duration::from_millis(400));
            self.settle(cx);
        }
    }

    /// Puts the caret in a box, as a click would.
    pub fn focus(&self, cx: &mut TestAppContext, s: &Entity<InputState>) {
        let s = s.clone();
        self.act(cx, move |w, cx| s.update(cx, |s, cx| s.focus(w, cx)));
    }

    pub fn press(&self, cx: &mut TestAppContext, keys: &str) {
        self.act(cx, |w, cx| w.press(&crate::keys::pressed(keys), cx));
    }

    pub fn typing(&self, cx: &mut TestAppContext, text: &str) {
        self.act(cx, |w, cx| w.input(text, cx));
    }

    pub fn pasted_links(&self, cx: &mut TestAppContext) -> usize {
        self.h.read_with(cx, |h, _| h.pasted_links)
    }
}

/// The demo engine standing still, the window 1200×820, English.
pub fn open(cx: &mut TestAppContext) -> Ui {
    let lang = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(crate::i18n::Lang::En);
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::app::bind_keys(cx);
        crate::theme::apply(
            cx,
            true,
            Kind::Intake,
            false,
            Look::Tablo,
            &Appearance::default(),
        );
    });
    let backend: Arc<dyn Backend> =
        Arc::new(DemoBackend::without_clock(DemoOptions::default()));
    let model = cx.new(|cx| {
        AppModel::new_with_prefs(backend, Prefs::default(), None, StartOptions::default(), cx)
    });
    let opening = cx
        .update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: point(px(0.), px(0.)),
                        size: size(px(1200.), px(820.)),
                    })),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    let rss = cx.new(|cx| RssView::new(model.clone(), cx));
                    let search = cx.new(|cx| SearchView::new(model.clone(), cx));
                    let plugins = cx.new(|cx| PluginsDialog::new(model.clone(), cx));
                    cx.new(|cx| {
                        let focus = cx.focus_handle();
                        window.focus(&focus, cx);
                        Harness {
                            model: model.clone(),
                            rss,
                            search,
                            plugins,
                            focus,
                            pasted_links: 0,
                        }
                    })
                },
            )
        });
    let (window, h) = cx
        .foreground_executor()
        .block_test(opening)
        .expect("a test window");
    let ui = Ui {
        window,
        h,
        _lang: lang,
    };
    ui.settle(cx);
    ui
}

/// The RSS window open on its feeds, read from the demo engine.
fn open_rss(cx: &mut TestAppContext) -> (Ui, Entity<RssView>) {
    let ui = open(cx);
    let rss = ui.h.read_with(cx, |h, _| h.rss.clone());
    let model = ui.model(cx);
    ui.act(cx, |_, cx| model.update(cx, |m, cx| m.open_rss(true, cx)));
    assert!(
        rss.read_with(cx, |r, _| r.feeds.is_some()),
        "the feeds were read"
    );
    (ui, rss)
}

fn inputs<T>(rss: &Entity<RssView>, cx: &mut TestAppContext, f: impl Fn(&Inputs) -> T) -> T {
    rss.read_with(cx, |r, _| f(r.inputs.as_ref().expect("the boxes are made")))
}

fn value(s: &Entity<InputState>, cx: &mut TestAppContext) -> String {
    s.read_with(cx, |s, _| s.value().to_string())
}

/// «Add a feed»: its box opens with the caret in it.
fn open_add(ui: &Ui, rss: &Entity<RssView>, cx: &mut TestAppContext) -> Entity<InputState> {
    ui.act(cx, |_, cx| rss.update(cx, |r, cx| r.start_add(cx)));
    let url = inputs(rss, cx, |i| i.add_url.clone());
    let focused = ui.act(cx, |w, cx| url.read(cx).focus_handle(cx).is_focused(w));
    assert!(focused, "the box has the caret");
    url
}

#[gpui_kit::test]
fn a_pasted_feed_address_is_added_with_enter(cx: &mut TestAppContext) {
    let (ui, rss) = open_rss(cx);
    let before = rss.read_with(cx, |r, _| r.feeds.as_ref().map_or(0, Vec::len));
    let url = open_add(&ui, &rss, cx);
    cx.write_to_clipboard(ClipboardItem::new_string(
        "https://example.org/releases.rss".into(),
    ));
    ui.press(cx, "ctrl-v");
    assert_eq!(value(&url, cx), "https://example.org/releases.rss");
    assert_eq!(
        ui.pasted_links(cx),
        0,
        "the box took Ctrl+V, not the window"
    );

    ui.press(cx, "enter");
    let (feeds, chosen, err) = rss.read_with(cx, |r, _| {
        (
            r.feeds.clone().unwrap_or_default(),
            r.feed.clone(),
            r.add_err.clone(),
        )
    });
    assert_eq!(err, None);
    assert_eq!(feeds.len(), before + 1, "the feed was added");
    let added = feeds
        .iter()
        .find(|f| f.url == "https://example.org/releases.rss")
        .expect("the new feed is listed");
    assert_eq!(chosen.as_deref(), Some(added.id.as_str()), "and chosen");
    assert_eq!(value(&url, cx), "", "the box is emptied for the next one");
    // A new feed is refreshed at once: the demo answers after 700 ms.
    assert!(rss.read_with(cx, |r, _| r.refreshing.is_some()));
    ui.wait_engine(cx, 900);
    assert!(rss.read_with(cx, |r, _| r.refreshing.is_none()));
}

#[gpui_kit::test]
fn a_box_copies_cuts_and_undoes(cx: &mut TestAppContext) {
    let (ui, rss) = open_rss(cx);
    let name = inputs(&rss, cx, |i| i.filter.clone());
    ui.focus(cx, &name);
    ui.typing(cx, "Releases");
    ui.press(cx, "ctrl-a");
    ui.press(cx, "ctrl-c");
    assert_eq!(
        cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("Releases")
    );
    ui.press(cx, "ctrl-x");
    assert_eq!(value(&name, cx), "");
    ui.press(cx, "ctrl-z");
    assert_eq!(value(&name, cx), "Releases");
    ui.press(cx, "end");
    ui.press(cx, "ctrl-v");
    assert_eq!(value(&name, cx), "ReleasesReleases");
    assert_eq!(ui.pasted_links(cx), 0);
}

#[gpui_kit::test]
fn a_bad_address_says_why_and_keeps_the_caret(cx: &mut TestAppContext) {
    let (ui, rss) = open_rss(cx);
    let url = open_add(&ui, &rss, cx);
    ui.typing(cx, "example.org/rss");
    ui.press(cx, "enter");
    assert!(rss.read_with(cx, |r, _| r.add_err.is_some()));
    let focused = ui.act(cx, |w, cx| url.read(cx).focus_handle(cx).is_focused(w));
    assert!(focused, "the address box keeps the caret");
}

#[gpui_kit::test]
fn esc_in_the_rename_box_keeps_the_window(cx: &mut TestAppContext) {
    let (ui, rss) = open_rss(cx);
    let folder = rss
        .read_with(cx, |r, _| r.folders.first().cloned())
        .expect("the demo has folders");
    ui.act(cx, |_, cx| {
        rss.update(cx, |r, cx| {
            r.start_rename(Renaming::Folder(folder.clone()), cx)
        })
    });
    let ren = inputs(&rss, cx, |i| i.rename.clone());
    assert_eq!(value(&ren, cx), folder_name(&folder));
    ui.typing(cx, " x");
    ui.press(cx, "escape");
    let model = ui.model(cx);
    assert!(
        model.read_with(cx, |m, _| m.rss_open),
        "Esc gave up the rename only"
    );
    assert!(rss.read_with(cx, |r, _| r.renaming.is_none()));
    assert!(
        rss.read_with(cx, |r, _| r.folders.contains(&folder)),
        "the folder kept its name"
    );
    // The dialog has the focus back: the next Esc closes it.
    ui.press(cx, "escape");
    assert!(!model.read_with(cx, |m, _| m.rss_open));
}

#[gpui_kit::test]
fn a_folder_is_renamed_with_enter(cx: &mut TestAppContext) {
    let (ui, rss) = open_rss(cx);
    let folder = rss
        .read_with(cx, |r, _| r.folders.first().cloned())
        .expect("the demo has folders");
    ui.act(cx, |_, cx| {
        rss.update(cx, |r, cx| {
            r.start_rename(Renaming::Folder(folder.clone()), cx)
        })
    });
    ui.press(cx, "ctrl-a");
    ui.typing(cx, "Distros");
    ui.press(cx, "enter");
    let folders = rss.read_with(cx, |r, _| r.folders.clone());
    assert!(
        folders.iter().any(|f| folder_name(f) == "Distros"),
        "{folders:?}"
    );
    let model = ui.model(cx);
    assert!(model.read_with(cx, |m, _| m.rss_open));
}

#[gpui_kit::test]
fn download_follows_the_add_dialog_setting(cx: &mut TestAppContext) {
    let (ui, rss) = open_rss(cx);
    let model = ui.model(cx);
    let link = rss
        .read_with(cx, |r, _| r.items.first().map(|i| i.link.clone()))
        .expect("the demo has items");
    // The add dialog on (the default): it opens with the link, over the RSS window.
    ui.act(cx, |_, cx| {
        rss.update(cx, |r, cx| r.download(link.clone(), false, cx))
    });
    assert!(model.read_with(cx, |m, _| m.gate.is_some() && m.rss_open));

    // Off (Settings → Downloads): straight to Intake, the RSS window stays.
    ui.act(cx, |_, cx| {
        model.update(cx, |m, cx| {
            m.open_gate(None, cx);
            let mut s = (**m.snap.as_ref().expect("a snapshot")).clone();
            s.settings.adding.show_dialog = false;
            m.snap = Some(Arc::new(s));
            m.open_rss(true, cx);
        })
    });
    ui.act(cx, |_, cx| {
        rss.update(cx, |r, cx| r.download(link.clone(), false, cx))
    });
    assert!(model.read_with(cx, |m, _| m.gate.is_none() && m.rss_open));
    // The demo reads the link (1.4 s) and adds it (0.2 s), then says so. Looked for at every
    // step: with the machine busy the note goes before twenty of them are over.
    let said = (0..60).any(|_| {
        ui.wait_engine(cx, 100);
        model.read_with(cx, |m, _| !m.toasts.is_empty())
    });
    assert!(said, "a note says the download was added");
}

/// An article whose link may be only a page opens it; its menu has the Download a rule would
/// try. Once its torrent is added, by hand too, the article counts as downloaded.
#[gpui_kit::test]
fn an_article_taken_by_hand_is_marked(cx: &mut TestAppContext) {
    let (ui, rss) = open_rss(cx);
    let model = ui.model(cx);
    ui.act(cx, |_, cx| {
        model.update(cx, |m, _| {
            let mut s = (**m.snap.as_ref().expect("a snapshot")).clone();
            s.settings.adding.show_dialog = false;
            m.snap = Some(Arc::new(s));
        })
    });
    // Its feed alone, so that its row is in sight.
    ui.act(cx, |_, cx| {
        rss.update(cx, |r, cx| {
            let page = r.items.iter().find(|x| x.page_link && !x.downloaded);
            r.feed = page.map(|x| x.feed_id.clone());
            cx.notify();
        })
    });
    let (i, id) = rss
        .read_with(cx, |r, _| {
            let shown = &r.order.rows;
            let i = shown.iter().position(|x| r.items[*x].page_link && !r.items[*x].downloaded)?;
            Some((i, r.items[shown[i]].id.clone()))
        })
        .expect("the demo has an article with a page link");
    let row = format!("rss-it-{i}").leak();
    let mut vcx = gpui_kit::VisualTestContext::from_window(ui.window, cx);
    let at = vcx.debug_bounds(row).expect("its row is in sight").center();
    let none = gpui_kit::Modifiers::none();
    vcx.simulate_mouse_down(at, gpui_kit::MouseButton::Right, none);
    vcx.simulate_mouse_up(at, gpui_kit::MouseButton::Right, none);
    ui.settle(cx);
    let mut vcx = gpui_kit::VisualTestContext::from_window(ui.window, cx);
    let get = vcx.debug_bounds("rss-m-get").expect("its menu offers to download it");
    vcx.simulate_click(get.center(), none);
    ui.wait_engine(cx, 2000);
    assert!(rss.read_with(cx, |r, _| {
        r.items.iter().any(|x| x.id == id && x.downloaded && x.read)
    }));
}

/// «Remove folder» waits for its «Undo»; quitting meanwhile still removes it.
#[gpui_kit::test]
fn a_folder_being_removed_goes_with_the_app(cx: &mut TestAppContext) {
    let (ui, rss) = open_rss(cx);
    let folder = rss.read_with(cx, |r, _| r.folders[0].clone());
    ui.act(cx, |_, cx| rss.update(cx, |r, cx| r.remove_folder(folder.clone(), cx)));
    let backend = ui.model(cx).read_with(cx, |m, _| m.backend());
    let left = || futures::executor::block_on(backend.rss_folders()).unwrap();
    assert!(left().contains(&folder), "«Undo» is still offered");
    cx.quit();
    assert!(!left().contains(&folder));
}

#[gpui_kit::test]
fn the_rule_boxes_edit_the_rule(cx: &mut TestAppContext) {
    let (ui, rss) = open_rss(cx);
    ui.act(cx, |_, cx| rss.update(cx, |r, cx| r.add_rule(cx)));
    let (name, must, days) = inputs(&rss, cx, |i| {
        (i.name.clone(), i.must.clone(), i.days.clone())
    });
    let focused = ui.act(cx, |w, cx| name.read(cx).focus_handle(cx).is_focused(w));
    assert!(focused, "a new rule puts the caret in its name");
    ui.typing(cx, "Weekly");
    ui.focus(cx, &must);
    cx.write_to_clipboard(ClipboardItem::new_string("show 1080p".into()));
    ui.press(cx, "ctrl-v");
    ui.focus(cx, &days);
    ui.typing(cx, "3");
    ui.typing(cx, "x");
    let r = rss
        .read_with(cx, |r, _| r.rule().cloned())
        .expect("the new rule");
    assert_eq!(r.name, "Weekly");
    assert_eq!(r.must_contain, "show 1080p");
    assert_eq!(r.ignore_days, 3);
    assert_eq!(value(&days, cx), "3", "a letter is refused, not read as 0");
    assert!(rss.read_with(cx, |r, _| r.draft.as_ref().is_some_and(|d| d.changed())));
}
