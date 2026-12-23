//! Read-only storage for seed-only clients.
//!
//! The stock filesystem storage creates directories, creates missing files, grows or
//! shrinks files to the length from the torrent and writes downloaded pieces over the
//! data. For a user who seeds their own release that is dangerous: a wrong folder or a
//! damaged file would be "repaired" with data from strangers, or files would be created
//! and truncated in the original folder. This storage only ever opens files for reading.

use std::{
    any::TypeId,
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, bail};

use crate::{
    storage::{
        BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage,
        filesystem::FilesystemStorageFactory, kept::KeptEnds,
    },
    torrent_state::{ManagedTorrentShared, TorrentMetadata},
};

#[derive(Default, Clone, Copy)]
pub struct ReadOnlyStorageFactory {}

impl StorageFactory for ReadOnlyStorageFactory {
    type Storage = ReadOnlyStorage;

    fn create(
        &self,
        shared: &ManagedTorrentShared,
        _metadata: &TorrentMetadata,
    ) -> anyhow::Result<ReadOnlyStorage> {
        Ok(ReadOnlyStorage {
            output_folder: shared.options.output_folder.clone(),
            files: Vec::new(),
        })
    }

    // Session persistence only accepts the filesystem storage. This one stores the same
    // data in the same place, so it identifies as one to keep persistence (and so
    // fast resume) working.
    fn is_type_id(&self, type_id: TypeId) -> bool {
        type_id == TypeId::of::<Self>() || type_id == TypeId::of::<FilesystemStorageFactory>()
    }

    fn clone_box(&self) -> BoxStorageFactory {
        self.boxed()
    }
}

struct Entry {
    path: PathBuf,
    file: Option<File>,
    /// Issue #34: `path` has only these ends of the file, which is this long.
    kept: Option<(KeptEnds, u64)>,
    /// Issue #42: it is there, and could not be opened for this reason.
    refused: Option<String>,
}

pub struct ReadOnlyStorage {
    output_folder: PathBuf,
    files: Vec<Arc<Entry>>,
}

impl ReadOnlyStorage {
    /// BoltTorrent (issue #14): the files of a torrent where the caller says each one is, by
    /// file index (None: it is not there, or a padding file). Each one there is opened for
    /// reading now; one that cannot be opened reads as missing.
    pub fn at(paths: Vec<Option<PathBuf>>) -> Self {
        let files = paths
            .into_iter()
            .map(|path| {
                let opened = path.as_ref().map(File::open);
                let refused = match &opened {
                    Some(Err(e)) if e.kind() != io::ErrorKind::NotFound => Some(e.to_string()),
                    _ => None,
                };
                Arc::new(Entry {
                    path: path.unwrap_or_default(),
                    file: opened.and_then(Result::ok),
                    kept: None,
                    refused,
                })
            })
            .collect();
        Self {
            output_folder: PathBuf::new(),
            files,
        }
    }

    /// BoltTorrent (issue #34): the path given for file `index` has only the ends kept of it
    /// after it was deleted; the whole file is `length` bytes long.
    pub fn kept(mut self, index: usize, ends: KeptEnds, length: u64) -> Self {
        if let Some(entry) = self.files.get_mut(index).and_then(Arc::get_mut) {
            entry.kept = Some((ends, length));
        }
        self
    }

    /// BoltTorrent (issue #42): why the file, which is there, could not be opened.
    pub fn refused(&self, index: usize) -> Option<&str> {
        self.files.get(index)?.refused.as_deref()
    }
}

#[cfg(windows)]
fn read_exact_at(f: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        let n = f.seek_read(buf, offset)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buf = &mut buf[n..];
        offset += n as u64;
    }
    Ok(())
}

#[cfg(unix)]
fn read_exact_at(f: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    f.read_exact_at(buf, offset)
}

impl TorrentStorage for ReadOnlyStorage {
    fn init(
        &mut self,
        _shared: &ManagedTorrentShared,
        metadata: &TorrentMetadata,
    ) -> anyhow::Result<()> {
        self.files = metadata
            .file_infos
            .iter()
            .map(|fi| {
                let path = self.output_folder.join(&fi.relative_filename);
                // A missing or unreadable file is not an error here: the pieces that need
                // it just fail the check, and the torrent reports that files do not match.
                let file = if fi.attrs.padding {
                    None
                } else {
                    File::open(&path).ok()
                };
                Arc::new(Entry {
                    path,
                    file,
                    kept: None,
                    refused: None,
                })
            })
            .collect();
        Ok(())
    }

    fn pread_exact(&self, file_id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        let entry = self.files.get(file_id).context("no such file")?;
        let file = entry
            .file
            .as_ref()
            .with_context(|| format!("file {:?} is missing or unreadable", entry.path))?;
        let offset = match entry.kept {
            Some((ends, length)) => ends
                .place(length, offset, buf.len() as u64)
                .with_context(|| format!("{:?} was deleted from the disk", entry.path))?,
            None => offset,
        };
        read_exact_at(file, buf, offset)
            .with_context(|| format!("error reading {:?} at {offset}", entry.path))
    }

    fn pwrite_all(&self, _file_id: usize, _offset: u64, _buf: &[u8]) -> anyhow::Result<()> {
        bail!("read-only storage: writing is not allowed")
    }

    fn remove_file(&self, _file_id: usize, _filename: &Path) -> anyhow::Result<()> {
        bail!("read-only storage: files are never removed")
    }

    fn remove_directory_if_empty(&self, _path: &Path) -> anyhow::Result<()> {
        Ok(())
    }

    fn ensure_file_length(&self, _file_id: usize, _length: u64) -> anyhow::Result<()> {
        // Never grow or truncate the user's files.
        Ok(())
    }

    fn length_on_disk(&self, file_id: usize) -> anyhow::Result<Option<u64>> {
        let entry = self.files.get(file_id).context("no such file")?;
        let Some(file) = &entry.file else {
            return Ok(None);
        };
        let there = file.metadata()?.len();
        Ok(Some(match entry.kept {
            Some((ends, length)) => ends.whole_length(length, there),
            None => there,
        }))
    }

    fn gone_from_disk(&self, file_id: usize) -> Option<std::ops::Range<u64>> {
        let (ends, length) = self.files.get(file_id)?.kept?;
        Some(ends.gone(length))
    }

    fn file_stamp(&self, file_id: usize) -> Option<crate::storage::FileStamp> {
        crate::storage::FileStamp::of(self.files.get(file_id)?.file.as_ref()?)
    }

    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        Ok(Box::new(Self {
            output_folder: self.output_folder.clone(),
            files: self.files.clone(),
        }))
    }
}
