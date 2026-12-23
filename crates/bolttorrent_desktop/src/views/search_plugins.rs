//! «Где искать» (qBittorrent's "Search plugins…" window, grown): every source Search asks, with a
//! switch each: the built-in Internet Archive, the sites added by qBittorrent's search plugins, the
//! owner's Jackett and Prowlarr. Plugins are installed here from a file or a link, removed and
//! compared with the official ones. A plugin is a program of someone else's: the first install asks
//! the owner to confirm that once. Opened from Search, Settings → Search and the palette
//! (`AppModel::plugins_open`).


use gpui_kit::component::input::InputState;
use gpui_kit::{AsyncApp, Context, Entity, PathPromptOptions, Subscription, WeakEntity, Window};

use crate::views::after::After as _;
use crate::{
    api::{Call, Indexer, PluginSettings, PluginUpdated, PluginsView, PythonState, SearchPlugin},
    i18n::{L, Lf},
    model::{AppModel, ToastAction, ToastTone},
    views::{
        dialogs::{DialogFocus, Shown},
        popup::Popup,
    },
};

/// What waits for the owner's word on running someone else's code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pending {
    File,
    Link,
}

/// What the open menu is of.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Menu {
    /// The ways to add a site, and what is done with all of them.
    Add,
    /// A site, by its plugin's id.
    Site(String),
}

/// What "Check for updates" came to: the note about what is updated (or that nothing is newer),
/// and the one about what could not be.
fn update_texts(done: &[PluginUpdated], plugins: &[SearchPlugin]) -> (Option<String>, Option<String>) {
    let name = |u: &PluginUpdated| {
        let p = plugins.iter().find(|p| p.id == u.id);
        p.map_or(u.id.clone(), |p| p.display_name().to_owned())
    };
    let (failed, updated): (Vec<_>, Vec<_>) = done.iter().partition(|u| u.error.is_some());
    let list: Vec<String> = updated
        .iter()
        .map(|u| format!("{} {} \u{2192} {}", name(u), u.from, u.to))
        .collect();
    let updated = match (list.is_empty(), failed.is_empty()) {
        (true, true) => Some(L("All plugins are up to date", "Все плагины свежие").to_owned()),
        (true, false) => None,
        _ => {
            let list = list.join(crate::i18n::comma());
            Some(Lf!("Updated: {list}", "Обновлено: {list}"))
        }
    };
    let names: Vec<String> = failed.iter().map(|u| name(u)).collect();
    let failed = failed.first().and_then(|u| u.error.as_deref()).map(|e| {
        let names = names.join(crate::i18n::comma());
        let why = crate::present::engine_text(e);
        Lf!("Not updated: {names}. {why}", "Не обновлено: {names}. {why}")
    });
    (updated, failed)
}

pub struct PluginsDialog {
    model: Entity<AppModel>,
    focus: DialogFocus,
    presence: Shown<()>,
    shown: bool,
    view: Option<PluginsView>,
    failed: bool,
    /// Installing or checking for updates.
    busy: bool,
    link: Option<Entity<InputState>>,
    link_open: bool,
    link_err: Option<String>,
    /// A plugin came from the link: the box is emptied and the dialog takes the focus back on
    /// the next frame.
    link_done: bool,
    pending: Option<Pending>,
    /// The owner's Torznab indexers.
    indexers: Option<Vec<Indexer>>,
    popup: Option<Popup>,
    menu: Menu,
    _subs: Vec<Subscription>,
    /// A plugin «Удалить» was pressed on: hidden from the list, uninstalled when its toast's
    /// «Вернуть» has had its time (`UNDO_FOR`), and the number of that press.
    going: Option<(SearchPlugin, u64)>,
    goings: u64,
}

/// How long «Вернуть» is offered after a plugin is removed.
const UNDO_FOR: u32 = 6;

impl PluginsDialog {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        // A plugin that only waits for its «Undo» to pass goes before the app does.
        cx.on_app_quit(|this, cx| {
            let call = this
                .going
                .take()
                .map(|(plugin, _)| this.model.read(cx).backend().uninstall_plugin(&plugin.id));
            async move {
                if let Some(call) = call {
                    let _ = call.await;
                }
            }
        })
        .detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            presence: Shown::default(),
            shown: false,
            view: None,
            failed: false,
            busy: false,
            link: None,
            link_open: false,
            link_err: None,
            link_done: false,
            pending: None,
            indexers: None,
            popup: None,
            menu: Menu::Add,
            _subs: Vec::new(),
            going: None,
            goings: 0,
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.popup.take().is_some() || self.pending.take().is_some() {
            cx.notify();
            return;
        }
        self.model.update(cx, |m, cx| m.open_plugins(false, cx));
    }

    /// The link box goes (Cancel, or Esc in it); the dialog keeps the focus, so the next Esc
    /// reaches it.
    fn close_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.link_open = false;
        self.link_err = None;
        window.focus(&self.focus.handle, cx);
        cx.notify();
    }

    fn load(&mut self, fresh_python: bool, cx: &mut Context<Self>) {
        let b = self.model.read(cx).backend();
        let call: Call<(PluginsView, Vec<Indexer>)> =
            Box::pin(futures::future::try_join(b.search_plugins(fresh_python), b.indexers()));
        let task = self.model.update(cx, |m, cx| {
            m.act(
                L(
                    "Couldn't read where to search",
                    "Не удалось прочитать, где искать",
                ),
                call,
                cx,
            )
        });
        cx.after(task, move |this, v, cx| {
            this.failed = v.is_none();
            if let Some((view, indexers)) = v {
                this.view = Some(view);
                this.indexers = Some(indexers);
            }
            cx.notify();
        });
    }

    fn toast(&self, text: String, tone: ToastTone, cx: &mut Context<Self>) {
        self.model
            .update(cx, |m, cx| m.say(text, tone, cx));
    }

    fn set_enabled(&mut self, id: String, on: bool, cx: &mut Context<Self>) {
        if let Some(p) = self
            .view
            .as_mut()
            .and_then(|v| v.plugins.iter_mut().find(|p| p.id == id))
        {
            p.enabled = on;
        }
        let call = self.model.read(cx).backend().set_plugin_enabled(&id, on);
        let task = self.model.update(cx, |m, cx| {
            m.act(
                L("Couldn't change the plugin", "Не удалось изменить плагин"),
                call,
                cx,
            )
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            task.await;
            let _ = this.update(cx, |this, cx| this.load(false, cx));
        })
        .detach();
        cx.notify();
    }

    /// «Удалить»: the plugin leaves the list at once and «Вернуть» is offered in a toast; the
    /// file is deleted when the toast has had its time (a plugin is not easily found again).
    /// One at a time: a second press uninstalls the first now.
    fn remove(&mut self, plugin: SearchPlugin, cx: &mut Context<Self>) {
        if let Some((before, _)) = self.going.take() {
            self.uninstall(before, cx);
        }
        self.goings += 1;
        let n = self.goings;
        let name = plugin.display_name().to_owned();
        self.going = Some((plugin, n));
        let weak = cx.entity().downgrade();
        let back = ToastAction::new(L("Undo", "Вернуть"), move |_, cx| {
            let _ = weak.update(cx, |this, cx| {
                if this.going.as_ref().is_some_and(|(_, k)| *k == n) {
                    this.going = None;
                    cx.notify();
                }
            });
        });
        self.model.update(cx, |m, cx| {
            m.toast(
                Lf!("\u{201c}{name}\u{201d} removed", "«{name}» удалён"),
                ToastTone::Info,
                Some(UNDO_FOR),
                Some(back),
                cx,
            );
        });
        cx.after_time(std::time::Duration::from_secs(u64::from(UNDO_FOR)), move |this, cx| {
            if let Some((plugin, _)) = this.going.take_if(|(_, k)| *k == n) {
                this.uninstall(plugin, cx);
            }
        }).detach();
        cx.notify();
    }

    fn uninstall(&mut self, plugin: SearchPlugin, cx: &mut Context<Self>) {
        let call = self.model.read(cx).backend().uninstall_plugin(&plugin.id);
        let task = self.model.update(cx, |m, cx| {
            m.act(
                L("Couldn't uninstall the plugin", "Не удалось удалить плагин"),
                call,
                cx,
            )
        });
        let name = plugin.display_name().to_owned();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            // Said already, with «Вернуть», when it left the list; a failure has its own toast.
            let _ = (task.await, name);
            let _ = this.update(cx, |this, cx| this.load(false, cx));
        })
        .detach();
    }

    /// Install from a file or a link: the first time, after the warning.
    fn ask(&mut self, what: Pending, window: &mut Window, cx: &mut Context<Self>) {
        let warned = self.view.as_ref().is_some_and(|v| v.settings.warned);
        if !warned {
            self.pending = Some(what);
            cx.notify();
            return;
        }
        self.go(what, window, cx);
    }

    fn accept_warning(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(what) = self.pending.take() else {
            return;
        };
        if let Some(v) = self.view.as_mut() {
            v.settings.warned = true;
            let s: PluginSettings = v.settings.clone();
            let call = self.model.read(cx).backend().set_plugin_settings(s);
            self.model
                .update(cx, |m, cx| {
                    m.act(
                        L(
                            "Couldn't save the setting",
                            "Не удалось сохранить настройку",
                        ),
                        call,
                        cx,
                    )
                })
                .detach();
        }
        self.go(what, window, cx);
    }

    fn go(&mut self, what: Pending, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Pending::File => self.pick_file(cx),
            Pending::Link => {
                self.link_open = true;
                self.link_err = None;
                if let Some(s) = self.link.clone() {
                    window.defer(cx, move |window, cx| {
                        s.update(cx, |s, cx| s.focus(window, cx))
                    });
                }
                cx.notify();
            }
        }
    }

    fn pick_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let model = self.model.clone();
        cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match rx.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        let path = path.to_string_lossy().into_owned();
                        let _ = this.update(cx, |this, cx| this.install(path, cx));
                    }
                }
                Ok(Err(e)) => model.update(cx, |m, cx| {
                    m.failed(
                        L(
                            "Couldn't open the file picker",
                            "Не удалось открыть выбор файла",
                        ),
                        &e,
                        cx,
                    )
                }),
                _ => {}
            },
        )
        .detach();
    }

    fn install(&mut self, source: String, cx: &mut Context<Self>) {
        self.busy = true;
        let call = self.model.read(cx).backend().install_plugin(source);
        let task = self.model.update(cx, |m, cx| {
            m.act(
                L(
                    "Couldn't install the plugin",
                    "Не удалось установить плагин",
                ),
                call,
                cx,
            )
        });
        cx.after(task, move |this, got, cx| {
            this.busy = false;
            if let Some(p) = got {
                // Removed a moment ago and installed again: it stays.
                this.going.take_if(|(old, _)| old.id == p.id);
                let (name, v) = (p.display_name().to_owned(), p.version.clone());
                this.toast(
                    Lf!("\u{201c}{name}\u{201d} {v} installed", "«{name}» {v} установлен"),
                    ToastTone::Ok,
                    cx,
                );
                if this.link_open {
                    this.link_open = false;
                    this.link_done = true;
                }
            }
            this.load(false, cx);
        });
        cx.notify();
    }

    fn install_link(&mut self, cx: &mut Context<Self>) {
        let url = self
            .link
            .as_ref()
            .map(|s| s.read(cx).value().trim().to_owned())
            .unwrap_or_default();
        let lower = url.to_ascii_lowercase();
        // Only https: a plugin is a program, and nothing in between may swap it.
        if !lower.starts_with("https://")
            || !lower
                .split(['?', '#'])
                .next()
                .unwrap_or("")
                .ends_with(".py")
        {
            self.link_err = Some(
                L(
                    "Paste an https:// link to the plugin's .py file.",
                    "Вставьте ссылку https:// на файл плагина .py.",
                )
                .to_owned(),
            );
            cx.notify();
            return;
        }
        self.link_err = None;
        self.install(url, cx);
    }

    fn check_updates(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        let call = self.model.read(cx).backend().update_plugins();
        let task = self.model.update(cx, |m, cx| {
            m.act(
                L(
                    "Couldn't check for updates",
                    "Не удалось проверить обновления",
                ),
                call,
                cx,
            )
        });
        cx.after(task, move |this, done, cx| {
            this.busy = false;
            if let Some(done) = done {
                let plugins = this.view.as_ref().map_or(&[][..], |v| v.plugins.as_slice());
                let (updated, failed) = update_texts(&done, plugins);
                if let Some(text) = updated {
                    this.toast(text, ToastTone::Ok, cx);
                }
                if let Some(text) = failed {
                    this.toast(text, ToastTone::Error, cx);
                }
            }
            this.load(false, cx);
        });
        cx.notify();
    }

    fn choose_python(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let path = path.to_string_lossy().into_owned();
                let _ = this.update(cx, |this, cx| {
                    let Some(v) = this.view.as_ref() else { return };
                    let s = PluginSettings {
                        python_path: path,
                        ..v.settings.clone()
                    };
                    let call = this.model.read(cx).backend().set_plugin_settings(s);
                    let task = this.model.update(cx, |m, cx| {
                        m.act(
                            L(
                                "Couldn't save the setting",
                                "Не удалось сохранить настройку",
                            ),
                            call,
                            cx,
                        )
                    });
                    cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                        task.await;
                        let _ = this.update(cx, |this, cx| this.load(true, cx));
                    })
                    .detach();
                });
            }
        })
        .detach();
    }
}

/// The line about Python: found, too old, missing, or a path that doesn't work.
pub fn python_line(v: &PluginsView) -> (String, Option<String>, bool) {
    let py = &v.python;
    let min = &py.min;
    match py.state {
        PythonState::Ok => (
            Lf!("Python {version}", "Python {version}", version = py.version.clone().unwrap_or_default()),
            py.exe.clone(),
            true,
        ),
        PythonState::TooOld => (
            Lf!(
                "Python {version} is too old: plugins need {min} or later",
                "Python {version} слишком старый: плагинам нужен {min} или новее",
                version = py.version.clone().unwrap_or_default(),
            ),
            py.exe.clone(),
            false,
        ),
        PythonState::BadPath => (
            L("The chosen python.exe doesn't run", "Выбранный python.exe не запускается").to_owned(),
            py.exe.clone(),
            false,
        ),
        PythonState::Missing => (
            Lf!(
                "Python isn't installed: plugins need Python {min} or later",
                "Python не установлен: плагинам нужен Python {min} или новее",
            ),
            Some(
                L(
                    "BoltTorrent never installs it. Install it from python.org (tick \u{201c}Add python.exe to PATH\u{201d}), then press \u{201c}Look again\u{201d}.",
                    "BoltTorrent его не ставит. Установите с python.org (отметьте «Add python.exe to PATH») и нажмите «Найти снова».",
                )
                .to_owned(),
            ),
            false,
        ),
    }
}

mod sources;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::PythonStatus;

    /// What was updated is told also when another plugin failed.
    #[test]
    fn updates_and_failures_are_told_apart() {
        let one = |id: &str, error: Option<&str>| PluginUpdated {
            id: id.into(),
            from: "1.0".into(),
            to: "2.0".into(),
            error: error.map(str::to_owned),
        };
        let plugins = [SearchPlugin {
            id: "eztv".into(),
            name: "EZTV".into(),
            ..Default::default()
        }];
        let (updated, failed) = update_texts(&[], &plugins);
        assert!(updated.is_some() && failed.is_none());
        let bad = one("jackett", Some("no answer"));
        let (updated, failed) = update_texts(&[one("eztv", None), bad.clone()], &plugins);
        assert!(updated.unwrap().ends_with("EZTV 1.0 \u{2192} 2.0"));
        let failed = failed.unwrap();
        assert!(failed.contains("jackett") && !failed.contains("EZTV"), "{failed}");
        assert!(update_texts(&[bad], &plugins).0.is_none());
    }

    /// The plugins window in a headless window on the demo engine (`rss::ui_tests`).
    mod ui {
        use gpui_kit::{ClipboardItem, Focusable as _, TestAppContext};

        use super::*;
        use crate::views::rss::ui_tests::open;

        #[gpui_kit::test]
        fn a_pasted_link_goes_in_and_esc_closes_only_its_box(cx: &mut TestAppContext) {
            let ui = open(cx);
            let view = ui.h.read_with(cx, |h, _| h.plugins.clone());
            let model = ui.model(cx);
            ui.act(cx, |_, cx| {
                model.update(cx, |m, cx| m.open_plugins(true, cx))
            });
            assert!(
                view.read_with(cx, |v, _| v.view.is_some()),
                "the plugins were read"
            );
            // «Install from link…» after the warning: the box opens with the caret in it.
            ui.act(cx, |w, cx| {
                view.update(cx, |v, cx| v.go(Pending::Link, w, cx))
            });
            let link = view
                .read_with(cx, |v, _| v.link.clone())
                .expect("the link box");
            let focused = ui.act(cx, |w, cx| link.read(cx).focus_handle(cx).is_focused(w));
            assert!(focused);
            let url = "https://raw.githubusercontent.com/qbittorrent/search-plugins/master/nova3/engines/eztv.py";
            cx.write_to_clipboard(ClipboardItem::new_string(url.into()));
            ui.press(cx, "ctrl-v");
            assert_eq!(link.read_with(cx, |s, _| s.value().to_string()), url);
            assert_eq!(
                ui.pasted_links(cx),
                0,
                "the box took Ctrl+V, not the window"
            );

            ui.press(cx, "escape");
            assert!(
                !view.read_with(cx, |v, _| v.link_open),
                "Esc closed the link box"
            );
            assert!(
                model.read_with(cx, |m, _| m.plugins_open),
                "and only the box"
            );
            ui.press(cx, "escape");
            assert!(
                !model.read_with(cx, |m, _| m.plugins_open),
                "the next Esc closes the window"
            );
        }

        /// Audit 15: «Удалить» hides the plugin and offers «Вернуть»; the file goes only when
        /// the toast has had its time.
        #[gpui_kit::test]
        fn a_removed_plugin_can_come_back(cx: &mut TestAppContext) {
            let ui = open(cx);
            let view = ui.h.read_with(cx, |h, _| h.plugins.clone());
            let model = ui.model(cx);
            ui.act(cx, |_, cx| {
                model.update(cx, |m, cx| m.open_plugins(true, cx))
            });
            let installed = |cx: &mut TestAppContext| {
                view.read_with(cx, |v, _| v.view.as_ref().map_or(0, |v| v.plugins.len()))
            };
            let first = view
                .read_with(cx, |v, _| v.view.as_ref().and_then(|v| v.plugins.first().cloned()))
                .expect("the demo has plugins");
            let before = installed(cx);
            ui.act(cx, |_, cx| view.update(cx, |v, cx| v.remove(first.clone(), cx)));
            let toast = model
                .read_with(cx, |m, _| m.toasts.last().filter(|t| t.action.is_some()).map(|t| t.id))
                .expect("a toast with «Undo»");
            assert!(view.read_with(cx, |v, _| v.going.is_some()), "hidden from the list");
            ui.act(cx, |_, cx| model.update(cx, |m, cx| m.run_toast_action(toast, cx)));
            assert!(view.read_with(cx, |v, _| v.going.is_none()), "back in the list");
            // The toast's time is the executor's clock in a test.
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(u64::from(UNDO_FOR) + 1));
            ui.settle(cx);
            assert_eq!(installed(cx), before, "«Undo» kept the plugin");

            ui.act(cx, |_, cx| view.update(cx, |v, cx| v.remove(first.clone(), cx)));
            // The toast's time is the executor's clock in a test.
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(u64::from(UNDO_FOR) + 1));
            ui.settle(cx);
            assert!(view.read_with(cx, |v, _| v.going.is_none()));
            assert_eq!(installed(cx), before - 1, "uninstalled when the toast was done");
        }

        /// Removed and installed again before the toast is over: it stays. Quitting before
        /// that: it goes, as the toast said.
        #[gpui_kit::test]
        fn a_pending_removal_neither_takes_a_new_copy_nor_gets_lost(cx: &mut TestAppContext) {
            let ui = open(cx);
            let view = ui.h.read_with(cx, |h, _| h.plugins.clone());
            let model = ui.model(cx);
            ui.act(cx, |_, cx| {
                model.update(cx, |m, cx| m.open_plugins(true, cx))
            });
            let plugins = |v: &PluginsDialog| v.view.as_ref().unwrap().plugins.clone();
            let first = view.read_with(cx, |v, _| plugins(v)[0].clone());
            let has = |cx: &mut TestAppContext| {
                view.read_with(cx, |v, _| plugins(v).iter().any(|p| p.id == first.id))
            };
            ui.act(cx, |_, cx| view.update(cx, |v, cx| v.remove(first.clone(), cx)));
            let link = format!("https://example.org/{}.py", first.id);
            ui.act(cx, |_, cx| view.update(cx, |v, cx| v.install(link, cx)));
            ui.wait_engine(cx, 1500);
            assert!(view.read_with(cx, |v, _| v.going.is_none() && !v.busy), "shown again");
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(u64::from(UNDO_FOR) + 1));
            ui.settle(cx);
            assert!(has(cx), "the new copy stays");

            ui.act(cx, |_, cx| view.update(cx, |v, cx| v.remove(first.clone(), cx)));
            let backend = model.read_with(cx, |m, _| m.backend());
            cx.quit();
            let left = futures::executor::block_on(backend.search_plugins(false)).unwrap();
            assert!(left.plugins.iter().all(|p| p.id != first.id), "gone with the app");
        }
    }

    #[test]
    fn python_lines() {
        let mut v = PluginsView {
            python: PythonStatus {
                state: PythonState::Missing,
                exe: None,
                version: None,
                min: "3.9".into(),
            },
            ..Default::default()
        };
        let (line, small, ok) = python_line(&v);
        assert!(!ok && line.contains("3.9") && small.is_some());
        v.python.state = PythonState::Ok;
        v.python.version = Some("3.13.1".into());
        v.python.exe = Some("C:\\Py\\python.exe".into());
        let (line, small, ok) = python_line(&v);
        assert!(ok && line.ends_with("3.13.1"));
        assert_eq!(small.as_deref(), Some("C:\\Py\\python.exe"));
    }
}
