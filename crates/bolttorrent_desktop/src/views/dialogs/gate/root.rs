//! The download's own folder (issue #14): the first line of the files, with the torrent's name to
//! begin with, renamed there like any other. Only where the layout gives it a folder of its own.

use bolttorrent_core::{FolderNameProblem, folder_name_problem};

use super::{GateView, one::One};
use crate::{api::Kind, i18n::L};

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
        self.own_default_of(&self.one)
    }

    fn own_default_of(&self, one: &One) -> Option<String> {
        let p = one.preview.as_ref()?;
        if self.kind == Kind::Air {
            return None;
        }
        let name = if p.name.is_empty() { &p.info_hash } else { &p.name };
        bolttorrent_core::adding::own_folder_name(self.adding.layout, p.multi_file, name)
    }

    /// What its own folder is called now; empty when it gets none.
    pub(super) fn own_folder(&self) -> String {
        self.folder_name().or_else(|| self.own_default()).unwrap_or_default()
    }

    /// The name given here, where it counts: None for the torrent's own.
    pub(super) fn folder_name(&self) -> Option<String> {
        self.root_of(&self.one)
    }

    /// The same of any torrent of the dialog.
    pub(super) fn root_of(&self, one: &One) -> Option<String> {
        self.own_default_of(one)?;
        one.root_name.clone()
    }

    /// The torrent's own name for the folder, when it was given another one.
    pub(super) fn own_changed(&self) -> Option<String> {
        self.folder_name()?;
        self.own_default()
    }

    /// Takes a name for the folder, or says what is wrong with it. None at all is its own again.
    pub(super) fn take_root(&mut self, name: &str) -> Result<(), &'static str> {
        let name = name.trim();
        if let Some(problem) = (!name.is_empty()).then(|| folder_name_problem(name)).flatten() {
            return Err(problem_text(problem));
        }
        let other = !name.is_empty() && self.own_default().as_deref() != Some(name);
        self.one.root_name = other.then(|| name.to_owned());
        Ok(())
    }
}
