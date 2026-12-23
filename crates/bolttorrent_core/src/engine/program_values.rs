//! What qBittorrent hands an external program about a torrent besides what the snapshot row
//! has: its content path, root path, file count and current tracker.

use super::*;

/// qBittorrent's %F, %R, %C and %T of a torrent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProgramValues {
    /// The single file, or the folder the files are rooted in.
    pub content_path: PathBuf,
    /// The torrent's own folder (its first subfolder); None when its files lie straight in the
    /// save folder.
    pub root_path: Option<PathBuf>,
    pub files: usize,
    /// The first tracker of the torrent's list (its address as the torrent has it).
    pub tracker: Option<String>,
}

impl Engine {
    pub fn program_values(&self, hash: &str) -> anyhow::Result<ProgramValues> {
        if let Some(file) = self.shared.direct_file(hash) {
            return Ok(ProgramValues { content_path: file, files: 1, ..Default::default() });
        }
        let seed = self.shared.seed(hash)?;
        let meta = self.shared.metainfo(hash)?;
        // Its folder is where the files are rooted, its own folder (or the one found) included.
        let root = seed.folder.clone();
        let rooted = seed.root_name(meta.multi_file).is_some();
        let content_path = match (meta.multi_file, meta.files.first()) {
            (false, Some(f)) => f.path.iter().fold(root.clone(), |p, part| p.join(part)),
            _ => root.clone(),
        };
        Ok(ProgramValues {
            content_path,
            root_path: rooted.then_some(root),
            files: meta.files.len(),
            tracker: effective_trackers(&seed, &meta)
                .into_iter()
                .next()
                .map(|t| t.url),
        })
    }
}
