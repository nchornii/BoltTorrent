//! Renaming a file or a folder of a download in place (qBittorrent 5.3's "Rename…"): a pencil
//! by its name on the Files tab (and by a one-file download's name on Options) turns the name
//! into a field. Enter renames on disk, Esc or a click elsewhere keeps the old name; a refused
//! name says why under the field and stays to be corrected. Air's files never get the pencil.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, AsyncApp, Context, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, WeakEntity, Window, div, px,
};

use crate::{i18n::L, present::engine_text, theme::Palette, theme::glyph};

use super::{DetailsView, l2, ui};

pub(super) struct Renaming {
    /// The file's or the folder's path in the torrent, as `files` gives it.
    path: Vec<String>,
    input: Entity<InputState>,
    error: Option<String>,
    /// The name `error` is about.
    refused: String,
    /// The engine is renaming it: a blur no longer cancels.
    busy: bool,
    _sub: Subscription,
}

impl Renaming {
    /// Whether this path's name is being edited.
    pub(super) fn is_of(&self, path: &[String]) -> bool {
        self.path == path
    }
}

impl DetailsView {
    /// Turns the name of `path` into a field holding it, selected up to a file's ending.
    pub(super) fn start_rename(
        &mut self,
        path: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = path.last().cloned().unwrap_or_default();
        let file = self.files.iter().flatten().any(|f| f.path == path);
        let stem = if file { bolttorrent_core::names::stem_len(&name) } else { name.len() };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| match ev {
            InputEvent::PressEnter { .. } => this.submit_rename(cx),
            InputEvent::Blur => {
                if this.renaming.as_ref().is_some_and(|r| !r.busy) {
                    this.cancel_rename(cx);
                }
            }
            InputEvent::Change => {
                // The reason goes as soon as the name is another one (an event without a
                // change of text keeps it).
                if let Some(r) = &mut this.renaming
                    && r.error.is_some()
                    && r.input.read(cx).value() != r.refused.as_str()
                {
                    r.error = None;
                    cx.notify();
                }
            }
            _ => {}
        });
        input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.set_selected_range(0..stem, cx);
        });
        self.renaming = Some(Renaming {
            path,
            input,
            error: None,
            refused: String::new(),
            busy: false,
            _sub: sub,
        });
        cx.notify();
    }

    pub(super) fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() {
            cx.notify();
        }
    }

    fn submit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(hash) = self.hash.clone() else {
            return;
        };
        let Some(r) = &mut self.renaming else {
            return;
        };
        if r.busy {
            return;
        }
        let name = r.input.read(cx).value().to_string();
        if r.path.last() == Some(&name) {
            self.cancel_rename(cx);
            return;
        }
        // The engine checks again; this says it at once, without a round trip.
        if let Err(e) = bolttorrent_core::disk::validate_file_name(&name) {
            r.error = Some(engine_text(&format!("{e:#}")));
            r.refused = name;
            cx.notify();
            return;
        }
        r.busy = true;
        let path = r.path.clone();
        let call = self
            .model
            .read(cx)
            .backend()
            .rename_path(&hash, path.clone(), name.clone());
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = call.await;
            let _ = this.update(cx, |this, cx| {
                let ours = this.hash.as_deref() == Some(hash.as_str());
                // The field this answer is for: another torrent's, or another file's, opened
                // meanwhile, stays as it is.
                let field = this.renaming.as_mut().filter(|r| ours && r.path == path);
                match (result, field) {
                    (Ok(()), field) => {
                        if field.is_some() {
                            this.renaming = None;
                        }
                        if ours {
                            this.reload_files(cx);
                        }
                    }
                    (Err(e), Some(r)) => {
                        r.busy = false;
                        r.error = Some(engine_text(&format!("{e:#}")));
                        r.refused = name;
                    }
                    // Nowhere to say it by the name: in a toast.
                    (Err(e), None) => this.model.update(cx, |m, cx| {
                        m.failed(L("Couldn't rename", "Не удалось переименовать"), &e, cx)
                    }),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The field in place of the name, when `path` is the one being renamed.
    pub(super) fn rename_field(
        &self,
        path: &[String],
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let r = self.renaming.as_ref().filter(|r| r.path == path)?;
        let focused = r.input.focus_handle(cx).is_focused(window);
        Some(
            div()
                .id("ft-rename")
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .py(px(2.))
                // Esc drops the new name here, not the whole panel.
                .on_action(cx.listener(|this, _: &crate::app::CloseTop, _, cx| {
                    this.cancel_rename(cx)
                }))
                .child(ui::input(&r.input, focused, p).border_color(if r.error.is_some() {
                    p.red
                } else if focused {
                    p.text_3
                } else {
                    p.line_2
                }))
                .children(r.error.clone().map(|e| {
                    div()
                        .text_size(crate::theme::fs(12.))
                        .line_height(crate::theme::fs(16.))
                        .text_color(p.red)
                        .child(e)
                }))
                .into_any_element(),
        )
    }

    /// The pencil by a name: renames the file or folder at `path`.
    pub(super) fn rename_button(
        &self,
        id: impl Into<SharedString>,
        path: Vec<String>,
        folder: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = path.last().cloned().unwrap_or_default();
        let tip = if folder {
            l2(
                format!("Rename the folder “{name}”"),
                format!("Переименовать папку «{name}»"),
            )
        } else {
            l2(
                format!("Rename “{name}”"),
                format!("Переименовать «{name}»"),
            )
        };
        ui::icon_button(id, glyph::RENAME, true, &tip, p)
            .flex_shrink_0()
            .text_color(p.text_3)
            .on_click(cx.listener(move |this, _, window, cx| {
                // Not the tick of the row it sits in.
                cx.stop_propagation();
                this.start_rename(path.clone(), window, cx);
            }))
            .into_any_element()
    }
}

/// What the Options tab says about a one-file download's file.
pub(super) fn file_name_label() -> &'static str {
    L("File name", "Имя файла")
}
