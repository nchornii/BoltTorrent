//! The pictures of the news (`super::news`): downloaded once from the tag of their version, checked
//! against the size and SHA-256 that were signed, and kept in `<data>\updates\pictures` under their
//! checksum. The window asks for one when it is about to show it; with a new version downloaded by
//! itself they come along, so that its news open whole, also without a connection.

use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::{Picture, UpdateFault, Updates, news::News, offline, write_whole};

impl Updates {
    fn pictures(&self) -> PathBuf {
        self.dir.join("pictures")
    }

    fn picture_path(&self, p: &Picture) -> PathBuf {
        let end = p.file.rsplit_once('.').map_or("png", |(_, e)| e);
        self.pictures().join(format!("{}.{end}", p.sha256))
    }

    pub(super) async fn picture(&self, p: &Picture) -> Result<PathBuf, UpdateFault> {
        let path = self.picture_path(p);
        // One at a time: two views may ask for the same one.
        let _one = self.drawing.lock().await;
        let (file, want) = (path.clone(), p.clone());
        let here = tokio::task::spawn_blocking(move || {
            std::fs::read(file).is_ok_and(|d| is(&d, &want))
        });
        if here.await.unwrap_or(false) {
            return Ok(path);
        }
        let wrong = |why: &str| UpdateFault::Untrusted(format!("{}: {why}", p.file));
        let mut resp = self.get(&self.src.picture_url(p)).await?;
        let mut data = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(offline)? {
            data.extend_from_slice(&chunk);
            if data.len() as u64 > p.size {
                return Err(wrong("the picture is larger than it should be"));
            }
        }
        if !is(&data, p) {
            return Err(wrong("the picture is not the one that was signed"));
        }
        write_whole(&path, &data).map_err(|e| UpdateFault::Disk(e.to_string()))?;
        Ok(path)
    }

    /// Brings what the news show, quietly: what does not come now is asked for by the window.
    pub(super) async fn bring_pictures(&self, news: &News) {
        for p in news.pictures() {
            if let Err(why) = self.picture(&p).await {
                tracing::debug!("No picture {} of {}: {why:?}", p.file, p.version);
                if matches!(why, UpdateFault::Offline(_)) {
                    break;
                }
            }
        }
    }

    /// Pictures of versions nobody speaks of any more go.
    pub(super) fn clear_pictures(&self) {
        let keep: Vec<PathBuf> = {
            let v = self.view.lock();
            let news = v.found.as_ref().map(|f| f.news.clone());
            [Some(v.news.clone()), news]
                .into_iter()
                .flatten()
                .flat_map(|n| n.pictures())
                .map(|p| self.picture_path(&p))
                .collect()
        };
        for f in std::fs::read_dir(self.pictures()).into_iter().flatten().flatten() {
            if !keep.contains(&f.path()) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
}

fn is(data: &[u8], p: &Picture) -> bool {
    data.len() as u64 == p.size && hex::encode(Sha256::digest(data)) == p.sha256
}

/// The picture as it lies in the repository: the demo of a build from source shows it.
pub fn in_repository(root: &Path, p: &Picture) -> PathBuf {
    root.join("docs/media/releases").join(&p.version).join(&p.file)
}
