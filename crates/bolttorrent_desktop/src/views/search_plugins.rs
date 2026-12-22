//! Search plugins (qBittorrent's "Search plugins…" window): which Python runs them, the
//! installed plugins with their version, site and a tick to switch each on or off, and
//! installing from a file or a link, uninstalling and checking the official index for newer
//! versions. A plugin is a program of someone else's: the first install asks the owner to
//! confirm that once. Opened from Search, Settings → Search and the palette
//! (`AppModel::plugins_open`).

use crate::theme::KeyStop as _;
use std::rc::Rc;

use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, AsyncApp, Context, Div, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, PathPromptOptions,
    Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity,
    Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, PluginSettings, PluginUpdated, PluginsView, PythonState, SearchPlugin},
    app::CloseTop,
    i18n::L,
    model::{AppModel, ToastAction, ToastTone},
    theme::{self, Palette, glyph},
    views::{
        dialogs::{
            Btn, DialogFocus, Frame, Shown, Size, btn, dialog, field_err, glyph_el, input_frame,
            scroll_thumb, tinted, tip, wait,
        },
        rss::{cell, empty_state, ibtn, l2, th, thead, trow},
        search::PYTHON_DOWNLOAD,
    },
};

/// What waits for the owner's word on running someone else's code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pending {
    File,
    Link,
}

/// The columns' default widths: version and site (qBittorrent 5.4 can fit them to what they
/// hold).
const W_VERSION: f32 = 84.;
const W_SITE: f32 = 260.;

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
            let list = list.join(", ");
            Some(l2(format!("Updated: {list}"), format!("Обновлено: {list}")))
        }
    };
    let names: Vec<String> = failed.iter().map(|u| name(u)).collect();
    let failed = failed.first().and_then(|u| u.error.as_deref()).map(|e| {
        let names = names.join(", ");
        let why = crate::present::engine_text(e);
        l2(
            format!("Not updated: {names}. {why}"),
            format!("Не обновлено: {names}. {why}"),
        )
    });
    (updated, failed)
}

/// A column as wide as its longest text (about 0.57 em a letter at 13 px), within limits.
pub fn fit_width(texts: &[&str], header: &str, min: f32, max: f32) -> f32 {
    let longest = texts
        .iter()
        .map(|t| t.chars().count())
        .chain(std::iter::once(header.chars().count()))
        .max()
        .unwrap_or(0) as f32;
    (longest * theme::fs(13.).as_f32() * 0.57 + 24.)
        .clamp(min, max)
        .round()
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
    /// Version and site columns as wide as their texts.
    fitted: bool,
    header_menu: bool,
    scroll: ScrollHandle,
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
            fitted: false,
            header_menu: false,
            scroll: ScrollHandle::new(),
            _subs: Vec::new(),
            going: None,
            goings: 0,
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.header_menu) || self.pending.take().is_some() {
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
        let call = self.model.read(cx).backend().search_plugins(fresh_python);
        let task = self.model.update(cx, |m, cx| {
            m.act(
                L(
                    "Couldn't read the search plugins",
                    "Не удалось прочитать поисковые плагины",
                ),
                call,
                cx,
            )
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let v = task.await;
            let _ = this.update(cx, |this, cx| {
                this.failed = v.is_none();
                if v.is_some() {
                    this.view = v;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toast(&self, text: String, tone: ToastTone, cx: &mut Context<Self>) {
        self.model
            .update(cx, |m, cx| m.toast(text, tone, None, None, cx));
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
        let back = ToastAction {
            label: L("Undo", "Вернуть").to_owned(),
            run: Rc::new(move |_: &mut AppModel, cx: &mut Context<AppModel>| {
                let _ = weak.update(cx, |this, cx| {
                    if this.going.as_ref().is_some_and(|(_, k)| *k == n) {
                        this.going = None;
                        cx.notify();
                    }
                });
            }),
        };
        self.model.update(cx, |m, cx| {
            m.toast(
                l2(
                    format!("\u{201c}{name}\u{201d} removed"),
                    format!("«{name}» удалён"),
                ),
                ToastTone::Info,
                Some(UNDO_FOR),
                Some(back),
                cx,
            );
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(u64::from(UNDO_FOR)))
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some((plugin, _)) = this.going.take_if(|(_, k)| *k == n) {
                    this.uninstall(plugin, cx);
                }
            });
        })
        .detach();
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
        let rx = crate::pick::own_files(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        }, cx);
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
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                if let Some(p) = got {
                    // Removed a moment ago and installed again: it stays.
                    this.going.take_if(|(old, _)| old.id == p.id);
                    let (name, v) = (p.display_name().to_owned(), p.version.clone());
                    this.toast(
                        l2(
                            format!("\u{201c}{name}\u{201d} {v} installed"),
                            format!("«{name}» {v} установлен"),
                        ),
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
        })
        .detach();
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
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let done = task.await;
            let _ = this.update(cx, |this, cx| {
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
        })
        .detach();
        cx.notify();
    }

    fn choose_python(&mut self, cx: &mut Context<Self>) {
        let rx = crate::pick::paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        }, cx);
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
            l2(
                format!("Python {}", py.version.clone().unwrap_or_default()),
                format!("Python {}", py.version.clone().unwrap_or_default()),
            ),
            py.exe.clone(),
            true,
        ),
        PythonState::TooOld => (
            l2(
                format!(
                    "Python {} is too old: plugins need {min} or later",
                    py.version.clone().unwrap_or_default()
                ),
                format!(
                    "Python {} слишком старый: плагинам нужен {min} или новее",
                    py.version.clone().unwrap_or_default()
                ),
            ),
            py.exe.clone(),
            false,
        ),
        PythonState::BadPath => (
            l2(
                "The chosen python.exe doesn't run".into(),
                "Выбранный python.exe не запускается".into(),
            ),
            py.exe.clone(),
            false,
        ),
        PythonState::Missing => (
            l2(
                format!("Python isn't installed: plugins need Python {min} or later"),
                format!("Python не установлен: плагинам нужен Python {min} или новее"),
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

impl PluginsDialog {
    fn python_block(&self, v: &PluginsView, p: &Palette, cx: &mut Context<Self>) -> Div {
        let (line, small, ok) = python_line(v);
        let (border, icon) = if ok {
            (p.green.opacity(0.5), p.green)
        } else {
            (p.amber.opacity(0.55), p.amber)
        };
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .py(px(10.))
            .mb(px(12.))
            .rounded(theme::r(8.))
            .border_1()
            .border_color(border)
            .child(theme::icon(glyph::PUZZLE, 20., icon))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(line),
                    )
                    .when_some(small, |d, s| {
                        d.child(
                            div()
                                .text_size(theme::fs(12.))
                                .line_height(theme::fs(16.))
                                .text_color(p.text_3)
                                .child(s),
                        )
                    }),
            )
            .when(!ok, |d| {
                d.child(
                    btn(
                        "pl-py-get",
                        Btn::Primary,
                        Size::Sm,
                        Some(glyph::DOWNLOAD),
                        L("Install Python", "Установить Python"),
                        false,
                        p,
                    )
                    .on_click(|_, _, cx| cx.open_url(PYTHON_DOWNLOAD)),
                )
            })
            .child(
                btn(
                    "pl-py-again",
                    Btn::Ghost,
                    Size::Sm,
                    Some(glyph::REFRESH),
                    L("Look again", "Найти снова"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
            )
            .child(
                btn(
                    "pl-py-pick",
                    Btn::Quiet,
                    Size::Sm,
                    Some(glyph::FOLDER_OPEN),
                    L("Choose python.exe\u{2026}", "Выбрать python.exe\u{2026}"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| this.choose_python(cx))),
            )
    }

    fn warning(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(10.))
            .px(px(14.))
            .py(px(12.))
            .mb(px(12.))
            .rounded(theme::r(8.))
            .bg(p.amber.opacity(0.12))
            .border_1()
            .border_color(p.amber.opacity(0.4))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(p.amber)
                    .child(glyph_el(glyph::WARNING, 16.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(L(
                                "A plugin runs on this computer with your rights",
                                "Плагин работает на этом компьютере с вашими правами",
                            )),
                    ),
            )
            .child(
                div()
                    .text_size(theme::fs(13.))
                    .line_height(theme::fs(19.))
                    .text_color(p.text_2)
                    .child(L(
                        "A search plugin is a Python program written by someone else. BoltTorrent runs it as it is: it can read and change your files and reach the internet like any program you start. Install plugins only from people you trust, such as qBittorrent's list of plugins.",
                        "Поисковый плагин — программа на Python, написанная другим человеком. BoltTorrent запускает её как есть: она может читать и менять ваши файлы и ходить в интернет, как любая программа. Ставьте плагины только из источников, которым доверяете, например из списка плагинов qBittorrent.",
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        btn(
                            "pl-warn-ok",
                            Btn::Primary,
                            Size::Sm,
                            None,
                            L("I understand, continue", "Понятно, продолжить"),
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.accept_warning(window, cx))),
                    )
                    .child(
                        btn(
                            "pl-warn-no",
                            Btn::Ghost,
                            Size::Sm,
                            None,
                            L("Cancel", "Отмена"),
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pending = None;
                            cx.notify();
                        })),
                    ),
            )
    }

    fn link_row(&self, window: &Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let Some(s) = self.link.clone() else {
            return div();
        };
        let focused = s.read(cx).focus_handle(cx).is_focused(window);
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .mb(px(12.))
            // Esc in the box gives up the link, not the whole window (whichever of the box's Esc
            // and the window's comes first).
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.close_link(window, cx)))
            .on_action(cx.listener(|this, _: &CloseTop, window, cx| this.close_link(window, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        input_frame(focused, self.link_err.is_some(), p)
                            .flex_1()
                            .min_w_0()
                            .h(px(32.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .font_family(theme::font_mono())
                            .child(
                                Input::new(&s)
                                    .appearance(false)
                                    .bordered(false)
                                    .h(px(28.))
                                    .px_0()
                                    .text_size(theme::fs(12.)),
                            ),
                    )
                    .child(
                        btn(
                            "pl-link-go",
                            Btn::Primary,
                            Size::Md,
                            Some(glyph::DOWNLOAD),
                            L("Install", "Установить"),
                            self.busy,
                            p,
                        )
                        .when(!self.busy, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| this.install_link(cx)))
                        }),
                    )
                    .child(
                        btn(
                            "pl-link-no",
                            Btn::Ghost,
                            Size::Md,
                            None,
                            L("Cancel", "Отмена"),
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.close_link(window, cx))),
                    ),
            )
            .when_some(self.link_err.clone(), |d, e| d.child(field_err(e, p)))
    }

    fn table(&self, v: &PluginsView, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        if v.plugins.is_empty() {
            return empty_state(
                glyph::PUZZLE,
                L("No search plugins yet", "Поисковых плагинов пока нет"),
                L(
                    "A plugin teaches Search one more site. qBittorrent's plugins work here unchanged: install a plugin's .py file, or paste a link to one from qBittorrent's list of search plugins.",
                    "Плагин учит Поиск ещё одному сайту. Плагины qBittorrent работают здесь без изменений: установите файл плагина .py или вставьте ссылку на него из списка поисковых плагинов qBittorrent.",
                ),
                None,
                p,
            )
            .into_any_element();
        }
        let versions: Vec<&str> = v.plugins.iter().map(|x| x.version.as_str()).collect();
        let sites: Vec<&str> = v.plugins.iter().map(|x| x.url.as_str()).collect();
        let (wv, ws) = if self.fitted {
            (
                fit_width(&versions, L("Version", "Версия"), 64., 160.),
                fit_width(&sites, L("Site", "Сайт"), 80., 420.),
            )
        } else {
            (W_VERSION, W_SITE)
        };
        const W_ON: f32 = 44.;
        const W_ACT: f32 = 44.;
        let head = thead(p)
            .id("pl-head")
            .child(th(L("On", "Вкл."), Some(W_ON), false))
            .child(th(L("Name", "Название"), None, false))
            .child(th(L("Version", "Версия"), Some(wv), false))
            .child(th(L("Site", "Сайт"), Some(ws), false))
            .child(div().w(px(W_ACT)).flex_shrink_0())
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.header_menu = !this.header_menu;
                    cx.notify();
                }),
            );
        let mut body = div()
            .id("pl-rows")
            .track_scroll(&self.scroll)
            .key_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col();
        let going = self.going.as_ref().map(|(g, _)| g.id.clone());
        for (i, x) in v.plugins.iter().enumerate() {
            // Removed a moment ago: gone from the list while «Вернуть» is offered.
            if going.as_ref() == Some(&x.id) {
                continue;
            }
            let (id, on) = (x.id.clone(), x.enabled);
            let gone = x.clone();
            let name = div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if on { p.text } else { p.text_2 })
                        .child(x.display_name().to_owned()),
                )
                .child(
                    div()
                        .text_size(theme::fs(12.))
                        .text_color(if x.error.is_some() { p.red } else { p.text_3 })
                        .child(match &x.error {
                            Some(e) => {
                                l2(format!("Doesn't load: {e}"), format!("Не загружается: {e}"))
                            }
                            None => format!("{}.py", x.id),
                        }),
                );
            body = body.child(
                trow(("pl-r", i), p)
                    .child(
                        cell(Some(W_ON), false).child(
                            div()
                                .id(("pl-on", i))
                                .cursor_pointer()
                                .key_stop()
                                .child(theme::check_box(on, false, p))
                                .tooltip(tip(if on {
                                    L(
                                        "Searches: click to switch off",
                                        "Ищет: нажмите, чтобы выключить",
                                    )
                                } else {
                                    L(
                                        "Off: click to switch on",
                                        "Выключен: нажмите, чтобы включить",
                                    )
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_enabled(id.clone(), !on, cx)
                                })),
                        ),
                    )
                    .child(cell(None, false).child(name))
                    .child(cell(Some(wv), false).font_features(theme::tnum()).child(
                        if x.version.is_empty() {
                            "\u{2014}".to_owned()
                        } else {
                            x.version.clone()
                        },
                    ))
                    .child(
                        cell(Some(ws), false).child(
                            div()
                                .id(("pl-site", i))
                                .truncate()
                                .text_color(p.text_2)
                                .child(x.url.clone())
                                .tooltip(tip(x.url.clone())),
                        ),
                    )
                    .child(
                        cell(Some(W_ACT), true).child(
                            ibtn(
                                ("pl-del", i),
                                glyph::DELETE,
                                28.,
                                l2(
                                    format!("Uninstall {}", x.display_name()),
                                    format!("Удалить {}", x.display_name()),
                                ),
                                false,
                                p,
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.remove(gone.clone(), cx)),
                            ),
                        ),
                    ),
            );
        }
        let hover = p.raise_2;
        let item = |id: &'static str, label: &str, fitted: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .h(px(28.))
                .px(px(10.))
                .rounded(theme::r(5.))
                .flex()
                .items_center()
                .whitespace_nowrap()
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover))
                .child(label.to_owned())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.fitted = fitted;
                    this.header_menu = false;
                    cx.notify();
                }))
        };
        let menu = self.header_menu.then(|| {
            div()
                .id("pl-head-menu")
                .absolute()
                .top(px(30.))
                .left(px(40.))
                .p(px(4.))
                .bg(p.menu)
                .border_1()
                .border_color(p.line_2)
                .rounded(theme::r(8.))
                .shadow(p.shadow_sm())
                .text_size(theme::fs(13.))
                .occlude()
                .child(item(
                    "pl-fit",
                    L(
                        "Resize columns to their contents",
                        "Подогнать ширину колонок",
                    ),
                    true,
                    cx,
                ))
                .child(item(
                    "pl-unfit",
                    L("Default column widths", "Ширина колонок по умолчанию"),
                    false,
                    cx,
                ))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.header_menu = false;
                    cx.notify();
                }))
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(body)
                    .children(scroll_thumb(&self.scroll, p.line_2)),
            )
            .children(menu)
            .into_any_element()
    }
}

impl Render for PluginsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.read(cx).plugins_open;
        let opened = self.focus.sync(open, window, cx);
        if self.link.is_none() {
            let s = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("https://raw.githubusercontent.com/\u{2026}/engines/name.py")
            });
            self._subs
                .push(cx.subscribe(&s, |this, _, ev: &InputEvent, cx| match ev {
                    InputEvent::PressEnter { .. } => this.install_link(cx),
                    InputEvent::Change => {
                        this.link_err = None;
                        cx.notify();
                    }
                    _ => {}
                }));
            self.link = Some(s);
        }
        if std::mem::take(&mut self.link_done)
            && let Some(s) = &self.link
        {
            s.update(cx, |s, cx| s.set_value("", window, cx));
            if open {
                let h = self.focus.handle.clone();
                window.defer(cx, move |window, cx| window.focus(&h, cx));
            }
        }
        if !open && self.shown {
            self.shown = false;
            self.pending = None;
            self.header_menu = false;
            self.link_open = false;
        }
        let Some(at) = self.presence.tick_open(open, window, cx) else {
            return div().into_any_element();
        };
        if open && (opened || !self.shown) {
            self.shown = true;
            self.load(false, cx);
        }
        let p = tinted(&theme::colors(cx), Kind::Intake);
        let body_h = (window.viewport_size().height.as_f32() - 260.).clamp(300., 520.);
        let body: AnyElement = match self.view.clone() {
            None if self.failed => empty_state(
                glyph::WARNING,
                L(
                    "Couldn't read the search plugins",
                    "Не удалось прочитать поисковые плагины",
                ),
                L(
                    "BoltTorrent's engine didn't answer. Try again in a moment.",
                    "Движок BoltTorrent не ответил. Повторите через минуту.",
                ),
                None,
                &p,
            )
            .into_any_element(),
            None => wait(
                "pl-wait",
                L("Reading the plugins\u{2026}", "Читаем плагины\u{2026}"),
                &p,
            )
            .into_any_element(),
            Some(v) => {
                let mut b = div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(self.python_block(&v, &p, cx));
                if self.pending.is_some() {
                    b = b.child(self.warning(&p, cx));
                }
                if self.link_open {
                    b = b.child(self.link_row(window, &p, cx));
                }
                b.child(self.table(&v, &p, cx)).into_any_element()
            }
        };
        let idle = !self.busy && self.view.is_some();
        let n = self.view.as_ref().map_or(0, |v| v.plugins.len());
        let on = self
            .view
            .as_ref()
            .map_or(0, |v| v.plugins.iter().filter(|x| x.enabled).count());
        let footer = vec![
            div()
                .flex_1()
                .min_w_0()
                .text_size(theme::fs(13.))
                .font_features(theme::tnum())
                .text_color(p.text_2)
                .when(self.busy, |d| {
                    d.child(L("Working\u{2026}", "Выполняем\u{2026}"))
                })
                .when(!self.busy && n > 0, |d| {
                    d.child(l2(
                        format!("{on} of {n} on"),
                        format!("Включено {on} из {n}"),
                    ))
                })
                .into_any_element(),
            btn(
                "pl-file",
                Btn::Ghost,
                Size::Md,
                Some(glyph::FOLDER_OPEN),
                L("Install from file\u{2026}", "Из файла\u{2026}"),
                !idle,
                &p,
            )
            .when(idle, |b| {
                b.on_click(cx.listener(|this, _, window, cx| this.ask(Pending::File, window, cx)))
            })
            .tooltip(tip(L(
                "Install a plugin from a .py file",
                "Установить плагин из файла .py",
            )))
            .into_any_element(),
            btn(
                "pl-link",
                Btn::Ghost,
                Size::Md,
                Some(glyph::LINK),
                L("Install from link\u{2026}", "По ссылке\u{2026}"),
                !idle,
                &p,
            )
            .when(idle, |b| {
                b.on_click(cx.listener(|this, _, window, cx| this.ask(Pending::Link, window, cx)))
            })
            .tooltip(tip(L(
                "Install a plugin from a link",
                "Установить плагин по ссылке",
            )))
            .into_any_element(),
            btn(
                "pl-update",
                Btn::Ghost,
                Size::Md,
                Some(glyph::REFRESH),
                L("Check for updates", "Проверить обновления"),
                !(idle && n > 0),
                &p,
            )
            .when(idle && n > 0, |b| {
                b.on_click(cx.listener(|this, _, _, cx| this.check_updates(cx)))
            })
            .tooltip(tip(L(
                "Compares with qBittorrent's official plugins and installs newer versions",
                "Сверяет с официальными плагинами qBittorrent и ставит новые версии",
            )))
            .into_any_element(),
            btn(
                "pl-close",
                Btn::Primary,
                Size::Md,
                None,
                L("Close", "Закрыть"),
                false,
                &p,
            )
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .into_any_element(),
        ];
        dialog(
            Frame {
                id: "plugins",
                width: 860.,
                title: L("Search plugins", "Поисковые плагины").into(),
                sub: Some(
                    L(
                        "Plugins in qBittorrent's format, run by your Python over the regular network. Right-click the list's header to fit its columns.",
                        "Формат qBittorrent; плагины запускает ваш Python в обычной сети. Правый щелчок по шапке подгоняет колонки.",
                    )
                    .into(),
                ),
                body: div()
                    .h(px(body_h))
                    .flex()
                    .flex_col()
                    .child(body)
                    .into_any_element(),
                footer: Some(footer),
                at,
                body_scrolls: false,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::PythonStatus;

    #[test]
    fn columns_fit_their_texts_within_limits() {
        let narrow = fit_width(&["1.2"], "Version", 64., 160.);
        let wide = fit_width(
            &["https://www.publicdomaintorrents.info"],
            "Site",
            80.,
            420.,
        );
        assert!(narrow >= 64. && narrow < wide);
        assert_eq!(fit_width(&[&"x".repeat(500)], "Site", 80., 420.), 420.);
    }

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

    /// The plugins window in a headless window on the demo engine (`rss::ui`).
    mod ui {
        use gpui_kit::{ClipboardItem, TestAppContext};

        use super::*;
        use crate::views::rss::ui::open;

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
