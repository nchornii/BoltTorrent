//! The folder `.unwanted` of qBittorrent (issue #54). With "Keep unselected files in .unwanted
//! folder" on it keeps what it has of a file left out not at the file's place but in a folder of
//! that name beside it: `Show/subs/.unwanted/a.srt`, with `.!qB` at the end while it is not whole
//! (`TorrentImpl::makeActualPath`). There are the ends of pieces whose other part is in a chosen
//! file.
//!
//! BoltTorrent reads them there, as files of the torrent with that path (`Seed::renames`), and moves
//! or copies nothing: qBittorrent may still have the torrent, and finds its files as it left them.
//! Only when such a file is chosen does it take its place (`engine/unwanted.rs`).

use std::path::{Path, PathBuf};

use crate::disk::{Endings, names_of};

pub(crate) const FOLDER: &str = ".unwanted";

/// The path a file has there.
pub(crate) fn inside(path: &[String]) -> Vec<String> {
    let mut out = path.to_vec();
    out.insert(path.len().saturating_sub(1), FOLDER.to_owned());
    out
}

/// The path of a file outside it; None when it is not in there.
pub(crate) fn outside(path: &[String]) -> Option<Vec<String>> {
    let at = path.len().checked_sub(2)?;
    (path[at] == FOLDER).then(|| {
        let mut out = path.to_vec();
        out.remove(at);
        out
    })
}

/// The one file under the names `path` may have, and its length. None when there is none, when
/// there are two (which is the right one nobody can say), and for a link, a folder or a file
/// longer than the torrent says.
pub(crate) fn the_one(path: &Path, endings: &Endings, length: u64) -> Option<(PathBuf, u64)> {
    let mut found = None;
    for name in names_of(path, endings) {
        let Ok(meta) = std::fs::symlink_metadata(&name) else {
            continue;
        };
        if found.is_some() || !meta.is_file() || meta.len() > length {
            return None;
        }
        found = Some((name, meta.len()));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(p: &str) -> Vec<String> {
        p.split('/').map(str::to_owned).collect()
    }

    #[test]
    fn the_path_there_and_back() {
        assert_eq!(inside(&path("subs/a.srt")), path("subs/.unwanted/a.srt"));
        assert_eq!(inside(&path("a.srt")), path(".unwanted/a.srt"));
        assert_eq!(outside(&path("subs/.unwanted/a.srt")), Some(path("subs/a.srt")));
        assert_eq!(outside(&path(".unwanted/a.srt")), Some(path("a.srt")));
        for other in ["a.srt", ".unwanted", ".unwanted/subs/a.srt", "subs/a.srt"] {
            assert_eq!(outside(&path(other)), None, "{other}");
        }
    }

    #[test]
    fn one_file_or_none() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.srt");
        let look = || the_one(&file, &Endings::default(), 5);
        assert_eq!(look(), None);
        let unfinished = dir.path().join("a.srt.!qB");
        std::fs::write(&unfinished, b"123").unwrap();
        assert_eq!(look(), Some((unfinished.clone(), 3)));
        std::fs::write(&unfinished, b"123456").unwrap();
        assert_eq!(look(), None, "too long to be it");
        std::fs::write(&unfinished, b"123").unwrap();
        std::fs::write(&file, b"12345").unwrap();
        assert_eq!(look(), None, "two of them");
        std::fs::remove_file(&unfinished).unwrap();
        assert_eq!(look(), Some((file.clone(), 5)));
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert_eq!(look(), None);
    }
}
