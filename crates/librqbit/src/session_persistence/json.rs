use std::{any::TypeId, collections::HashMap, path::PathBuf, sync::Arc};

use crate::{
    api::TorrentIdOrHash,
    bitv::{
        BitV, DiskBackedBitV, PendingFlushes, part_filename, read_part, remove_if_there, write_whole,
    },
    bitv_factory::BitVFactory,
    chunk_tracker::Unread,
    session::TorrentId,
    spawn_utils::BlockingSpawner,
    storage::filesystem::FilesystemStorageFactory,
    torrent_state::{ManagedTorrentHandle, SavedBorders},
    type_aliases::BF,
};
use anyhow::{Context, bail};
use async_trait::async_trait;
use futures::{StreamExt, stream::BoxStream};
use itertools::Itertools;
use librqbit_core::Id20;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::{debug, trace, warn};

use super::{SerializedTorrent, SessionPersistenceStore};

/// How long a slow disk may take to save the last pieces of a torrent.
const LONGEST_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Serialize, Deserialize, Default)]
struct SerializedSessionDatabase {
    torrents: HashMap<usize, SerializedTorrent>,
}

pub struct JsonSessionPersistenceStore {
    output_folder: PathBuf,
    db_filename: PathBuf,
    db_content: tokio::sync::RwLock<SerializedSessionDatabase>,
    spawner: BlockingSpawner,
    /// By torrent, the bitfields on their way to the disk.
    flushes: parking_lot::Mutex<HashMap<Id20, Arc<PendingFlushes>>>,
    /// The caller keeps the list of torrents: nothing but the bitfields goes to the disk.
    bitfields_only: bool,
}

impl std::fmt::Debug for JsonSessionPersistenceStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "JSON database: {:?}", self.output_folder)
    }
}

impl JsonSessionPersistenceStore {
    pub async fn new(
        output_folder: PathBuf,
        spawner: BlockingSpawner,
        restore_torrents: bool,
    ) -> anyhow::Result<Self> {
        let db_filename = output_folder.join("session.json");
        tokio::fs::create_dir_all(&output_folder)
            .await
            .with_context(|| {
                format!("couldn't create directory {output_folder:?} for session storage")
            })?;

        let db = if !restore_torrents {
            // The bitfields are keyed by info hash and don't need the old ID mapping. The list
            // an older version wrote here is of no use to anybody.
            let _ = tokio::fs::remove_file(&db_filename).await;
            Default::default()
        } else {
            match tokio::fs::File::open(&db_filename).await {
                Ok(f) => {
                    let mut buf = Vec::new();
                    let mut rdr = tokio::io::BufReader::new(f);
                    rdr.read_to_end(&mut buf).await?;

                    serde_json::from_reader(&buf[..])
                        .context("error deserializing session database")?
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
                Err(e) => {
                    return Err(e).context(format!("error opening session file {db_filename:?}"));
                }
            }
        };

        Ok(Self {
            db_filename,
            output_folder,
            db_content: tokio::sync::RwLock::new(db),
            spawner,
            flushes: Default::default(),
            bitfields_only: !restore_torrents,
        })
    }

    async fn to_hash(&self, id: TorrentIdOrHash) -> anyhow::Result<Id20> {
        match id {
            TorrentIdOrHash::Id(id) => self
                .db_content
                .read()
                .await
                .torrents
                .get(&id)
                .map(|v| *v.info_hash())
                .context("not found"),
            TorrentIdOrHash::Hash(h) => Ok(h),
        }
    }

    /// What counts the flushes of this torrent's bitfield from now on. Waits for those of the
    /// one before, so that what is read next from the disk is the last state.
    async fn new_flushes(&self, hash: Id20) -> Arc<PendingFlushes> {
        let new = Arc::new(PendingFlushes::default());
        let old = self.flushes.lock().insert(hash, new.clone());
        if let Some(old) = old
            && tokio::time::timeout(LONGEST_WAIT, old.finish()).await.is_err()
        {
            warn!(?hash, "the last pieces of the torrent are not saved yet");
        }
        new
    }

    /// Before the saved pieces of a torrent are removed: a save under way may be changing the
    /// name of their file (issue #32), and would bring them back.
    async fn finish_flushes_of(&self, hash: Id20) {
        let flushes = self.flushes.lock().get(&hash).cloned();
        if let Some(flushes) = flushes
            && tokio::time::timeout(LONGEST_WAIT, flushes.finish()).await.is_err()
        {
            warn!(?hash, "the last pieces of the torrent are not saved yet");
        }
    }

    async fn flush(&self) -> anyhow::Result<()> {
        if self.bitfields_only {
            return Ok(());
        }
        // we don't need the write lock technically, but we need to stop concurrent modifications
        let db_content = self.db_content.write().await;
        let tmp_filename = format!("{}.tmp", self.db_filename.to_str().unwrap());
        let mut tmp = tokio::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&tmp_filename)
            .await
            .with_context(|| format!("error opening {tmp_filename:?}"))?;
        trace!(?tmp_filename, "opened temp file");

        let mut buf = Vec::new();
        serde_json::to_writer(&mut buf, &*db_content).context("error serializing")?;

        trace!(?tmp_filename, "serialized DB as JSON");
        tmp.write_all(&buf)
            .await
            .with_context(|| format!("error writing {tmp_filename:?}"))?;
        trace!(?tmp_filename, "wrote to temp file");

        tokio::fs::rename(&tmp_filename, &self.db_filename)
            .await
            .context("error renaming persistence file")?;
        trace!(filename=?self.db_filename, "wrote persistence");
        Ok(())
    }

    fn torrent_bytes_filename(&self, info_hash: &Id20) -> PathBuf {
        self.output_folder.join(format!("{info_hash:?}.torrent"))
    }

    fn bitv_filename(&self, info_hash: &Id20) -> PathBuf {
        self.output_folder.join(format!("{info_hash:?}.bitv"))
    }

    async fn update_db(
        &self,
        id: TorrentId,
        torrent: &ManagedTorrentHandle,
        write_torrent_file: bool,
    ) -> anyhow::Result<()> {
        if !torrent
            .shared
            .storage_factory
            .is_type_id(TypeId::of::<FilesystemStorageFactory>())
        {
            bail!("storages other than FilesystemStorageFactory are not supported");
        }

        let st = SerializedTorrent {
            seed_only: torrent.shared().options.seed_only,
            trackers: torrent
                .shared()
                .trackers
                .read()
                .iter()
                .map(|u| u.to_string())
                .collect(),
            info_hash: torrent.info_hash(),
            // we don't serialize this here, but to a file instead.
            torrent_bytes: Default::default(),
            only_files: torrent.only_files().clone(),
            is_paused: torrent.is_paused(),
            output_folder: torrent.shared().options.output_folder.clone(),
        };

        let torrent_bytes = torrent
            .metadata
            .load()
            .as_ref()
            .map(|i| i.torrent_bytes.clone())
            .unwrap_or_default();

        if write_torrent_file && !self.bitfields_only && !torrent_bytes.is_empty() {
            let torrent_bytes_file = self.torrent_bytes_filename(&torrent.info_hash());
            match tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&torrent_bytes_file)
                .await
            {
                Ok(mut f) => {
                    if let Err(e) = f.write_all(&torrent_bytes).await {
                        warn!(error=?e, file=?torrent_bytes_file, "error writing torrent bytes")
                    }
                }
                Err(e) => {
                    warn!(error=?e, file=?torrent_bytes_file, "error opening torrent bytes file")
                }
            }
        }

        self.db_content.write().await.torrents.insert(id, st);
        self.flush().await?;

        Ok(())
    }

    async fn remove(&self, id: TorrentId, with_fastresume: bool) -> anyhow::Result<()> {
        debug!(?id, "attempting to delete");
        // BIG NOTE: DO NOT inline this variable. Otherwise Rust doesn't drop the lock and it deadlocks
        // when calling flush - because let bindings prolong the duration.
        let removed = self.db_content.write().await.torrents.remove(&id);
        if let Some(t) = removed {
            debug!(?id, "deleted from in-memory db, flushing");
            self.flush().await?;
            let mut files = vec![self.torrent_bytes_filename(&t.info_hash)];
            if with_fastresume {
                self.finish_flushes_of(t.info_hash).await;
                let bitv = self.bitv_filename(&t.info_hash);
                let _ = tokio::fs::remove_file(part_filename(&bitv)).await;
                forget_claims(&borders_filename(&bitv)).await;
                files.push(bitv);
            }
            for tf in files {
                if let Err(e) = tokio::fs::remove_file(&tf).await {
                    if self.bitfields_only && e.kind() == std::io::ErrorKind::NotFound {
                        continue;
                    }
                    warn!(error=?e, filename=?tf, "error removing");
                } else {
                    debug!(filename=?tf, "removed");
                }
            }
        } else {
            bail!("error deleting: didn't find torrent id={id}")
        }

        Ok(())
    }
}

/// The bitfield goes, and what it claimed of border pieces with it. The sums of their parts are the
/// torrent's own, and stay (BoltTorrent, issue #54).
async fn forget_claims(borders: &std::path::Path) {
    let Ok(bytes) = tokio::fs::read(borders).await else { return };
    let mut saved: SavedBorders = serde_json::from_slice(&bytes).unwrap_or_default();
    if saved.lacking.is_empty() && !saved.is_empty() {
        return;
    }
    saved.doubt();
    let kept = match (saved.is_empty(), serde_json::to_vec(&saved)) {
        (false, Ok(bytes)) => write_whole(borders, &bytes),
        _ => remove_if_there(borders),
    };
    if let Err(e) = kept {
        warn!("error forgetting border pieces: {e:#}");
    }
}

/// `<hash>.border`, next to `<hash>.bitv` (BoltTorrent, issue #54).
fn borders_filename(bitv: &std::path::Path) -> PathBuf {
    bitv.with_extension("border")
}

#[async_trait::async_trait]
impl BitVFactory for JsonSessionPersistenceStore {
    async fn load(&self, id: TorrentIdOrHash) -> anyhow::Result<Option<Box<dyn BitV>>> {
        let h = self.to_hash(id).await?;
        let filename = self.bitv_filename(&h);
        let flushes = self.new_flushes(h).await;
        match DiskBackedBitV::new(filename, self.spawner.clone(), flushes).await {
            Ok(bitv) => {
                // Left by a crash between the two (`bitv/saved.rs`): this one is right.
                let _ = tokio::fs::remove_file(part_filename(&self.bitv_filename(&h))).await;
                Ok(Some(bitv.into_dyn()))
            }
            Err(e) => {
                if let Some(e) = e.downcast_ref::<std::io::Error>()
                    && matches!(e.kind(), std::io::ErrorKind::NotFound)
                {
                    return Ok(None);
                }
                return Err(e);
            }
        }
    }

    async fn clear(&self, id: TorrentIdOrHash) -> anyhow::Result<()> {
        let h = self.to_hash(id).await?;
        let filename = self.bitv_filename(&h);
        self.finish_flushes_of(h).await;
        let part = tokio::fs::remove_file(part_filename(&filename)).await;
        forget_claims(&borders_filename(&filename)).await;
        match tokio::fs::remove_file(&filename).await {
            // The torrent had the other file.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && part.is_ok() => Ok(()),
            r => r.with_context(|| format!("error removing {filename:?}")),
        }
    }

    async fn load_unread(&self, id: TorrentIdOrHash, len: usize) -> anyhow::Result<Option<(BF, BF)>> {
        let filename = part_filename(&self.bitv_filename(&self.to_hash(id).await?));
        match tokio::fs::read(&filename).await {
            Ok(bytes) => {
                let saved = read_part(&bytes, len);
                if saved.is_none() {
                    warn!(?filename, "not the saved pieces of this torrent, ignoring them");
                }
                Ok(saved)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("error reading {filename:?}")),
        }
    }

    async fn store_unread(
        &self,
        id: TorrentIdOrHash,
        unread: &Unread,
    ) -> anyhow::Result<Box<dyn BitV>> {
        let h = self.to_hash(id).await?;
        let flushes = self.new_flushes(h).await;
        let filename = self.bitv_filename(&h);
        let bitv =
            DiskBackedBitV::with_unread(filename, unread.clone(), self.spawner.clone(), flushes);
        Ok(bitv.await?.into_dyn())
    }

    async fn store_initial_check(
        &self,
        id: TorrentIdOrHash,
        b: BF,
    ) -> anyhow::Result<Box<dyn BitV>> {
        let h = self.to_hash(id).await?;
        let filename = self.bitv_filename(&h);
        let flushes = self.new_flushes(h).await;
        let tmp_filename = format!("{}.tmp", filename.to_str().context("bug")?);
        let mut dst = tokio::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_filename)
            .await
            .with_context(|| format!("error opening {filename:?}"))?;
        tokio::io::copy(&mut b.as_raw_slice(), &mut dst)
            .await
            .context("error writing bitslice to {filename:?}")?;
        // BoltTorrent (issue #30): on the disk before it takes the name. After a power cut a
        // renamed file whose data was never flushed can read back as zeros, and a map brought
        // over from another client is in no other place.
        dst.sync_all()
            .await
            .with_context(|| format!("error flushing {tmp_filename:?}"))?;
        drop(dst);
        tokio::fs::rename(&tmp_filename, &filename)
            .await
            .with_context(|| format!("error renaming {tmp_filename:?} to {filename:?}"))?;
        let _ = tokio::fs::remove_file(part_filename(&filename)).await;
        trace!(?filename, "stored initial check bitfield");
        Ok(
            DiskBackedBitV::new(filename.clone(), self.spawner.clone(), flushes)
                .await
                .with_context(|| format!("error constructing MmapBitV from file {filename:?}"))?
                .into_dyn(),
        )
    }

    async fn load_borders(&self, id: TorrentIdOrHash) -> anyhow::Result<SavedBorders> {
        let filename = borders_filename(&self.bitv_filename(&self.to_hash(id).await?));
        match tokio::fs::read(&filename).await {
            // One that is damaged only says less: its pieces are downloaded.
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                warn!(?filename, "not what is known of border pieces, ignoring it: {e:#}");
                SavedBorders::default()
            })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(SavedBorders::default()),
            Err(e) => Err(e).with_context(|| format!("error reading {filename:?}")),
        }
    }

    async fn store_borders(&self, id: TorrentIdOrHash, borders: &SavedBorders) -> anyhow::Result<()> {
        let filename = borders_filename(&self.bitv_filename(&self.to_hash(id).await?));
        let bytes = (!borders.is_empty()).then(|| serde_json::to_vec(borders)).transpose()?;
        self.spawner
            .block_in_place_with_semaphore(|| match &bytes {
                Some(bytes) => write_whole(&filename, bytes),
                None => remove_if_there(&filename),
            })
            .await
    }

    async fn finish_flushing(&self) {
        let all: Vec<_> = self.flushes.lock().values().cloned().collect();
        futures::future::join_all(all.iter().map(|f| f.finish())).await;
    }
}

#[async_trait]
impl SessionPersistenceStore for JsonSessionPersistenceStore {
    async fn next_id(&self) -> anyhow::Result<TorrentId> {
        Ok(self
            .db_content
            .read()
            .await
            .torrents
            .keys()
            .copied()
            .max()
            .map(|max| max + 1)
            .unwrap_or(0))
    }

    async fn delete(&self, id: TorrentId) -> anyhow::Result<()> {
        self.remove(id, true).await
    }

    async fn forget(&self, id: TorrentId) -> anyhow::Result<()> {
        self.remove(id, false).await
    }

    async fn get(&self, id: TorrentId) -> anyhow::Result<SerializedTorrent> {
        let mut st = self
            .db_content
            .read()
            .await
            .torrents
            .get(&id)
            .cloned()
            .context("no torrent found")?;
        let mut buf = Vec::new();
        let torrent_bytes_filename = self.torrent_bytes_filename(&st.info_hash);
        let mut torrent_bytes_file = match tokio::fs::File::open(&torrent_bytes_filename).await {
            Ok(f) => f,
            Err(e) => {
                warn!(error=?e, filename=?torrent_bytes_filename, "error opening torrent bytes file");
                return Ok(st);
            }
        };
        if let Err(e) = torrent_bytes_file.read_to_end(&mut buf).await {
            warn!(error=?e, filename=?torrent_bytes_filename, "error reading torrent bytes file");
        } else {
            st.torrent_bytes = buf.into();
        }
        return Ok(st);
    }

    async fn stream_all(
        &self,
    ) -> anyhow::Result<BoxStream<'_, anyhow::Result<(TorrentId, SerializedTorrent)>>> {
        let all_ids = self
            .db_content
            .read()
            .await
            .torrents
            .keys()
            .copied()
            .collect_vec();
        Ok(futures::stream::iter(all_ids)
            .then(move |id| async move { self.get(id).await.map(move |st| (id, st)) })
            .boxed())
    }

    async fn store(&self, id: TorrentId, torrent: &ManagedTorrentHandle) -> anyhow::Result<()> {
        self.update_db(id, torrent, true).await
    }

    async fn update_metadata(
        &self,
        id: TorrentId,
        torrent: &ManagedTorrentHandle,
    ) -> anyhow::Result<()> {
        self.update_db(id, torrent, false).await
    }
}
