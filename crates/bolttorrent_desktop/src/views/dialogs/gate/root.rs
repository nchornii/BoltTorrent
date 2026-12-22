//! «Имя папки»: the name of the download's own folder, the torrent's own to begin with, and
//! where its files go then (issue #14). Only where the layout gives it a folder of its own.

use bolttorrent_core::{FolderNameProblem, folder_name_problem};
use gpui_kit::{
    App, Context, Div, Focusable as _, InteractiveElement as _, ParentElement as _, Styled as _,
    Window, component::input::Input, div, px,
};

use super::GateView;
use crate::{
    api::Kind,
    i18n::{L, Lang, lang},
    theme::{self, Palette},
    views::dialogs::{field, field_err, hint, input_frame},
};

/// What is wrong with a folder name, said in the window.
pub fn problem_text(problem: FolderNameProblem) -> &'static str {
    match problem {
        FolderNameProblem::Dots => L(
            "A folder can't be called “.” or “..”",
            "Папку нельзя назвать «.» или «..»",
        ),
        FolderNameProblem::Character => L(
            "A folder name can't contain \\ / : * ? \" < > |",
            "В имени папки не может быть \\ / : * ? \" < > |",
        ),
        FolderNameProblem::Ending => L(
            "A folder name can't end with a dot",
            "Имя папки не может кончаться точкой",
        ),
        FolderNameProblem::Unfinished => L(
            "A folder name can't end with .!qB: it marks unfinished files",
            "Имя папки не может кончаться на .!qB: так помечаются недокачанные файлы",
        ),
        FolderNameProblem::Device => L(
            "Windows keeps this name for a device",
            "Это имя Windows оставляет для устройства",
        ),
        FolderNameProblem::TooLong => L(
            "The name is too long: 255 characters at most",
            "Слишком длинное имя: не больше 255 символов",
        ),
    }
}

impl GateView {
    /// The name its own folder gets when none is typed; None when it gets no folder of its own
    /// (no subfolder, a single file as it is, Air, the files not known yet).
    pub(super) fn own_default(&self) -> Option<String> {
        let p = self.preview.as_ref()?;
        if self.kind == Kind::Air {
            return None;
        }
        let name = if p.name.is_empty() { &p.info_hash } else { &p.name };
        bolttorrent_core::adding::own_folder_name(self.adding.layout, p.multi_file, name)
    }

    /// The box follows the torrent's name, and the layout's (a single file in a subfolder has
    /// it without its extension), while it holds what it was given; what was typed stays. A new
    /// torrent fills it again (`root_said` None).
    pub(super) fn sync_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(want), Some(i)) = (self.own_default(), &self.inputs) else {
            return;
        };
        if self.root_said.as_ref() == Some(&want) {
            return;
        }
        let state = i.root.clone();
        let typed = state.read(cx).value().trim().to_owned();
        let untouched = self.root_said.as_ref().is_none_or(|said| typed == said.trim());
        // `--folder-name`: typed in already, for pictures.
        let given = match self.root_said {
            None => self.model.update(cx, |m, _| m.gate_folder_name.take()),
            Some(_) => None,
        };
        state.update(cx, |s, cx| {
            if let Some(given) = given {
                s.set_value(given, window, cx);
            } else if untouched {
                s.set_value(want.clone(), window, cx);
            }
            // Emptied, it goes by this name.
            s.set_placeholder(want.clone(), window, cx);
        });
        self.root_said = Some(want);
    }

    /// The name typed, where it counts: None for the torrent's own.
    pub(super) fn folder_name(&self, cx: &App) -> Option<String> {
        self.own_default()?;
        let typed = self.inputs.as_ref()?.root.read(cx).value().trim().to_owned();
        (!typed.is_empty()).then_some(typed)
    }

    pub(super) fn root_problem(&self, cx: &App) -> Option<FolderNameProblem> {
        folder_name_problem(&self.folder_name(cx)?)
    }

    /// The box under the folder, and under it where the files go or what is wrong with the name.
    pub(super) fn render_root(&self, window: &Window, p: &Palette, cx: &App) -> Option<Div> {
        self.own_default()?;
        let state = self.inputs.as_ref()?.root.clone();
        let focused = state.focus_handle(cx).contains_focused(window, cx);
        let problem = self.root_problem(cx);
        let path = self.goes_to(cx);
        let path = path.display();
        let below = match problem {
            Some(problem) => {
                field_err(problem_text(problem), p).debug_selector(|| "g-root-err".into())
            }
            None => hint(
                match lang() {
                    Lang::En => format!("Files go to {path}"),
                    Lang::Ru => format!("Файлы лягут в {path}"),
                },
                p,
            )
            .mt(px(6.)),
        };
        let input = input_frame(focused, problem.is_some(), p)
            .h(px(32.))
            .px(px(10.))
            .child(
                Input::new(&state)
                    .appearance(false)
                    .bordered(false)
                    .h(px(30.))
                    .px_0()
                    .text_size(theme::fs(13.)),
            );
        Some(
            div()
                .debug_selector(|| "g-root".into())
                .mb(px(10.))
                .child(field(L("Folder name", "Имя папки"), input, p).mt(px(2.)))
                .child(below),
        )
    }
}
