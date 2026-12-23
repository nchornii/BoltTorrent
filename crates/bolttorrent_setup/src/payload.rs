//! The app's files inside the setup exe. `tools\make-setup.ps1` builds `bolttorrent-setup.exe`, then
//! `bolttorrent-pack` appends the payload to a copy of it:
//!
//! ```text
//! [ the setup exe as built ][ zstd frame: u32 manifest length, manifest JSON, file bytes... ][ footer ]
//! footer (64 bytes): "SBSETUP1", payload offset u64, payload length u64, SHA-256 of the payload, "SBPAYEND"
//! ```
//!
//! The setup reads its own file from the end: the footer says where the payload starts. The
//! checksum covers the compressed bytes and is checked before anything is installed; each file
//! also carries its own SHA-256 in the manifest, checked while it is written and used by Repair to
//! find installed files that changed. No build-order cycle: the setup is built first, the payload
//! is glued on after.

use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{error::SetupError, i18n::{L, Lf}, sys::Fs};

pub const MAGIC: [u8; 8] = *b"SBSETUP1";
pub const END: [u8; 8] = *b"SBPAYEND";
/// magic 8 + offset 8 + length 8 + SHA-256 32 + end 8.
pub const FOOTER_LEN: u64 = 64;
/// A manifest is a few hundred bytes; anything above this is not one.
const MANIFEST_MAX: u32 = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub size: u64,
    /// Lower-case hex.
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub product: String,
    /// `2.0.0+<commit>` as Settings > Apps shows it.
    pub version: String,
    /// The commit's time (Unix seconds): orders two builds of the same version.
    #[serde(default)]
    pub built: Option<u64>,
    pub files: Vec<FileEntry>,
}

impl Manifest {
    /// The size of all files, unpacked.
    pub fn total(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of what `r` yields, and how many bytes that was.
pub fn sha256_of(mut r: impl Read) -> io::Result<(String, u64)> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut n = 0u64;
    loop {
        let got = r.read(&mut buf)?;
        if got == 0 {
            break;
        }
        h.update(&buf[..got]);
        n += got as u64;
    }
    Ok((hex(&h.finalize()), n))
}

/// A name the payload may carry: a plain file name, nothing that climbs out of the folder.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':', '\0'])
        && name.len() < 200
}

fn damaged(reason: impl Into<String>) -> SetupError {
    SetupError::Damaged {
        reason: reason.into(),
    }
}

/// A writer that counts and hashes what passes through it.
struct Hashing<W> {
    inner: W,
    hash: Sha256,
    count: u64,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hash.update(&buf[..n]);
        self.count += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Writes `out`: `setup` with the files appended. Returns the manifest it wrote. `level` is
/// zstd's (19 for a release; 1 is enough for tests).
pub fn pack(
    setup: &Path,
    files: &[(String, PathBuf)],
    version: &str,
    built: Option<u64>,
    out: &Path,
    level: i32,
) -> io::Result<Manifest> {
    let mut entries = Vec::new();
    for (name, path) in files {
        if !safe_name(name) {
            return Err(io::Error::other(format!("not a plain file name: {name}")));
        }
        let (sha256, size) = sha256_of(BufReader::new(File::open(path)?))?;
        entries.push(FileEntry {
            name: name.clone(),
            size,
            sha256,
        });
    }
    let manifest = Manifest {
        product: "BoltTorrent".to_owned(),
        version: version.to_owned(),
        built,
        files: entries,
    };
    let json = serde_json::to_vec(&manifest).map_err(io::Error::other)?;

    let tmp = out.with_extension("partial");
    let mut file = File::create(&tmp)?;
    let offset = io::copy(&mut File::open(setup)?, &mut file)?;
    // a second handle on the same file (and file position) for the compressed part
    let hashing = Hashing {
        inner: io::BufWriter::new(file.try_clone()?),
        hash: Sha256::new(),
        count: 0,
    };
    let mut enc = zstd::Encoder::new(hashing, level)?;
    enc.include_checksum(true)?;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()) as u32;
    if threads > 1 {
        // zstdmt: the same frame, built on several threads
        let _ = enc.multithread(threads);
    }
    enc.write_all(&(json.len() as u32).to_le_bytes())?;
    enc.write_all(&json)?;
    for (_, path) in files {
        io::copy(&mut File::open(path)?, &mut enc)?;
    }
    let mut hashing = enc.finish()?;
    hashing.flush()?;
    let Hashing { inner, hash, count } = hashing;
    // lets go of the file before the footer is written to it
    drop(inner);
    let (len, digest) = (count, hash.finalize());
    let mut footer = Vec::with_capacity(FOOTER_LEN as usize);
    footer.extend_from_slice(&MAGIC);
    footer.extend_from_slice(&offset.to_le_bytes());
    footer.extend_from_slice(&len.to_le_bytes());
    footer.extend_from_slice(&digest);
    footer.extend_from_slice(&END);
    file.write_all(&footer)?;
    file.sync_all()?;
    drop(file);
    if out.exists() {
        std::fs::remove_file(out)?;
    }
    std::fs::rename(&tmp, out)?;
    Ok(manifest)
}

/// The payload of a setup exe.
#[derive(Clone, Debug)]
pub struct Payload {
    exe: PathBuf,
    offset: u64,
    len: u64,
    sha256: [u8; 32],
    pub manifest: Manifest,
}

impl Payload {
    /// Reads the footer and the manifest of `exe`. `Ok(None)`: the file carries no payload.
    /// The checksum is not checked here: `verify` does that.
    pub fn open(exe: &Path) -> Result<Option<Payload>, SetupError> {
        let mut f = File::open(exe).map_err(|e| SetupError::io(exe, e))?;
        let file_len = f.metadata().map_err(|e| SetupError::io(exe, e))?.len();
        if file_len < FOOTER_LEN {
            return Ok(None);
        }
        let mut footer = [0u8; FOOTER_LEN as usize];
        f.seek(SeekFrom::End(-(FOOTER_LEN as i64)))
            .and_then(|_| f.read_exact(&mut footer))
            .map_err(|e| SetupError::io(exe, e))?;
        if footer[..8] != MAGIC || footer[56..] != END {
            return Ok(None);
        }
        let num = |i: usize| u64::from_le_bytes(footer[i..i + 8].try_into().expect("8 bytes"));
        let (offset, len) = (num(8), num(16));
        let mut sha256 = [0u8; 32];
        sha256.copy_from_slice(&footer[24..56]);
        if offset.checked_add(len).and_then(|n| n.checked_add(FOOTER_LEN)) != Some(file_len) {
            return Err(damaged(L(
                "the file is cut short or has extra bytes",
                "файл обрезан или в нём лишние байты",
            )));
        }
        let mut p = Payload {
            exe: exe.to_owned(),
            offset,
            len,
            sha256,
            manifest: Manifest {
                product: String::new(),
                version: String::new(),
                built: None,
                files: Vec::new(),
            },
        };
        let mut dec = p.decoder()?;
        p.manifest = read_manifest(&mut dec)?;
        Ok(Some(p))
    }

    /// The setup exe this payload belongs to.
    pub fn exe(&self) -> &Path {
        &self.exe
    }

    /// The length of the setup exe without its payload: what a copy that only uninstalls needs.
    pub fn setup_len(&self) -> u64 {
        self.offset
    }

    fn raw(&self) -> Result<io::Take<BufReader<File>>, SetupError> {
        let mut f = File::open(&self.exe).map_err(|e| SetupError::io(&self.exe, e))?;
        f.seek(SeekFrom::Start(self.offset))
            .map_err(|e| SetupError::io(&self.exe, e))?;
        Ok(BufReader::with_capacity(1 << 16, f).take(self.len))
    }

    fn decoder(&self) -> Result<zstd::Decoder<'static, BufReader<io::Take<BufReader<File>>>>, SetupError> {
        zstd::Decoder::new(self.raw()?).map_err(|e| damaged(e.to_string()))
    }

    /// Checks the compressed bytes against the footer's checksum; `progress(done, total)`.
    pub fn verify(&self, progress: &mut dyn FnMut(u64, u64)) -> Result<(), SetupError> {
        let mut r = self.raw()?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        let mut done = 0u64;
        loop {
            let got = r.read(&mut buf).map_err(|e| SetupError::io(&self.exe, e))?;
            if got == 0 {
                break;
            }
            h.update(&buf[..got]);
            done += got as u64;
            progress(done, self.len);
        }
        if done != self.len || h.finalize().as_slice() != self.sha256 {
            return Err(damaged(L(
                "checksum does not match",
                "контрольная сумма не совпадает",
            )));
        }
        Ok(())
    }

    /// Unpacks the files: `dest(entry)` says where each goes (none: skipped, still checked).
    /// Every file is checked against its SHA-256 as it is written and flushed to the disk.
    /// `progress(bytes)` counts unpacked bytes of all files; when it answers false the unpacking
    /// stops with `SetupError::Cancelled`. On an error the files written so far stay: the caller
    /// removes them.
    pub fn extract(
        &self,
        fs: &dyn Fs,
        dest: &dyn Fn(&FileEntry) -> Option<PathBuf>,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), SetupError> {
        let mut dec = self.decoder()?;
        let manifest = read_manifest(&mut dec)?;
        if manifest != self.manifest {
            return Err(damaged("manifest changed"));
        }
        let mut done = 0u64;
        let mut buf = vec![0u8; 1 << 16];
        for entry in &manifest.files {
            let mut out = match dest(entry) {
                Some(path) => Some((
                    fs.create(&path).map_err(|e| SetupError::io(&path, e))?,
                    path,
                )),
                None => None,
            };
            let mut h = Sha256::new();
            let mut left = entry.size;
            while left > 0 {
                let want = left.min(buf.len() as u64) as usize;
                let got = dec.read(&mut buf[..want]).map_err(|e| damaged(e.to_string()))?;
                if got == 0 {
                    return Err(damaged(Lf!("{file}: cut short", "{file}: обрезан", file = entry.name)));
                }
                h.update(&buf[..got]);
                if let Some((w, path)) = out.as_mut() {
                    w.write_all(&buf[..got])
                        .map_err(|e| SetupError::io(path.clone(), e))?;
                }
                left -= got as u64;
                done += got as u64;
                if !progress(done) {
                    return Err(SetupError::Cancelled);
                }
            }
            if hex(&h.finalize()) != entry.sha256 {
                return Err(damaged(Lf!("{file}: checksum does not match", "{file}: контрольная сумма не совпадает", file = entry.name)));
            }
            if let Some((w, path)) = out {
                w.finish().map_err(|e| SetupError::io(path, e))?;
            }
        }
        Ok(())
    }
}

fn read_manifest(r: &mut impl Read) -> Result<Manifest, SetupError> {
    let mut n = [0u8; 4];
    r.read_exact(&mut n).map_err(|e| damaged(e.to_string()))?;
    let n = u32::from_le_bytes(n);
    if n == 0 || n > MANIFEST_MAX {
        return Err(damaged("bad manifest length"));
    }
    let mut json = vec![0u8; n as usize];
    r.read_exact(&mut json).map_err(|e| damaged(e.to_string()))?;
    let m: Manifest = serde_json::from_slice(&json).map_err(|e| damaged(e.to_string()))?;
    if m.files.is_empty() || m.files.iter().any(|f| !safe_name(&f.name)) {
        return Err(damaged("bad file list"));
    }
    Ok(m)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::sys::fake::TestFs;

    /// A setup with two small "exes" inside, in `dir`; returns its path.
    pub fn make_setup(dir: &Path, version: &str, built: Option<u64>) -> PathBuf {
        let bare = dir.join("bare-setup.exe");
        std::fs::write(&bare, b"MZ fake setup exe".repeat(50)).unwrap();
        let a = dir.join("bolttorrent.exe.src");
        let b = dir.join("bolttorrent-classic.exe.src");
        std::fs::write(&a, format!("app {version}").repeat(1000)).unwrap();
        std::fs::write(&b, format!("classic {version}").repeat(700)).unwrap();
        let lic = dir.join("LICENSE.src");
        std::fs::write(&lic, "GNU General Public License 3.0").unwrap();
        let out = dir.join(format!("setup-{version}.exe"));
        pack(
            &bare,
            &[
                ("bolttorrent.exe".into(), a),
                ("bolttorrent-classic.exe".into(), b),
                ("LICENSE".into(), lic),
            ],
            version,
            built,
            &out,
            1,
        )
        .unwrap();
        out
    }

    #[test]
    fn packs_checks_and_unpacks() {
        let t = tempfile::tempdir().unwrap();
        let setup = make_setup(t.path(), "2.0.0+abc", Some(100));
        let p = Payload::open(&setup).unwrap().expect("a payload");
        assert_eq!(p.manifest.version, "2.0.0+abc");
        assert_eq!(p.manifest.built, Some(100));
        assert_eq!(p.manifest.files.len(), 3);
        assert_eq!(p.setup_len(), 17 * 50);
        let mut seen = 0;
        p.verify(&mut |done, _| seen = done).unwrap();
        assert!(seen > 0);

        let fs = TestFs::new();
        let out = t.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let mut last = 0;
        p.extract(&fs, &|e| Some(out.join(&e.name)), &mut |d| {
            last = d;
            true
        })
        .unwrap();
        assert_eq!(last, p.manifest.total());
        // a «false» from the progress stops the unpacking
        let r = p.extract(&fs, &|e| Some(out.join(&e.name)), &mut |_| false);
        assert!(matches!(r, Err(SetupError::Cancelled)), "{r:?}");
        assert_eq!(
            std::fs::read_to_string(out.join("bolttorrent.exe")).unwrap(),
            "app 2.0.0+abc".repeat(1000)
        );
        // the setup part is the bare exe, byte for byte
        let whole = std::fs::read(&setup).unwrap();
        assert_eq!(&whole[..17], b"MZ fake setup exe");
    }

    #[test]
    fn a_bare_exe_has_no_payload() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("x.exe");
        std::fs::write(&f, vec![7u8; 500]).unwrap();
        assert!(Payload::open(&f).unwrap().is_none());
        std::fs::write(&f, b"tiny").unwrap();
        assert!(Payload::open(&f).unwrap().is_none());
    }

    #[test]
    fn a_damaged_payload_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let setup = make_setup(t.path(), "2.0.0+abc", None);
        let mut bytes = std::fs::read(&setup).unwrap();
        // a flipped byte in the middle of the compressed files
        let p = Payload::open(&setup).unwrap().unwrap();
        let mid = (p.offset + p.len / 2) as usize;
        bytes[mid] ^= 0x5a;
        std::fs::write(&setup, &bytes).unwrap();
        let p = Payload::open(&setup);
        // the manifest may still read; the checksum must not pass, nor the unpacking
        if let Ok(Some(p)) = p {
            assert!(matches!(
                p.verify(&mut |_, _| {}),
                Err(SetupError::Damaged { .. })
            ));
            let out = t.path().join("o");
            std::fs::create_dir_all(&out).unwrap();
            assert!(
                p.extract(&TestFs::new(), &|e| Some(out.join(&e.name)), &mut |_| true)
                    .is_err()
            );
        }

        // a download cut short
        let setup = make_setup(t.path(), "2.0.0+def", None);
        let bytes = std::fs::read(&setup).unwrap();
        let mut cut = bytes[..bytes.len() - 100].to_vec();
        cut.extend_from_slice(&bytes[bytes.len() - 64..]);
        std::fs::write(&setup, &cut).unwrap();
        assert!(matches!(
            Payload::open(&setup),
            Err(SetupError::Damaged { .. })
        ));
    }

    #[test]
    fn names_that_climb_out_are_refused() {
        assert!(safe_name("bolttorrent.exe"));
        for bad in ["", "..", "a\\b", "../x", "c:x", "a/b"] {
            assert!(!safe_name(bad), "{bad}");
        }
        let t = tempfile::tempdir().unwrap();
        let bare = t.path().join("b");
        std::fs::write(&bare, b"x").unwrap();
        assert!(
            pack(
                &bare,
                &[("..\\evil.exe".into(), bare.clone())],
                "1",
                None,
                &t.path().join("o.exe"),
                1
            )
            .is_err()
        );
    }
}
