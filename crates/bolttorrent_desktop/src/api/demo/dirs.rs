//! The demo's folders: C:, D: and E: are there and no other drive. Windows' own folders cannot be
//! written to. How much is free is told by `State::disk_room`.

use crate::{api::DirLook, i18n::L};

/// Where somebody who sorts by hand sent the last downloads: the last of them on a stick that is
/// not plugged in now.
pub fn recent_folders() -> Vec<String> {
    let films = L("E:\\Video\\Films", "E:\\Video\\Фильмы");
    let series = L("E:\\Video\\Series", "E:\\Video\\Сериалы");
    [films, series, "D:\\Distr", "G:\\Music"].map(str::to_owned).to_vec()
}

/// What the demo's disk says of a folder. A path of another make (a Mac's) is on a good disk.
pub(super) fn look(path: &str) -> DirLook {
    let lower = path.to_lowercase();
    let away = lower.get(..2).is_some_and(|at| {
        at == "\\\\" || at.ends_with(':') && !["c:", "d:", "e:"].contains(&at)
    });
    if away {
        return DirLook::default();
    }
    let there = !lower.contains("new folder") && !lower.contains("новая папка");
    let closed = lower.starts_with("c:\\windows") || lower.starts_with("c:\\program files");
    DirLook {
        drive: true,
        there,
        free: None,
        writable: there.then_some(!closed),
    }
}
