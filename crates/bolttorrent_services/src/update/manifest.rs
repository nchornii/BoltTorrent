//! `bolttorrent-update.json`: the file every release carries beside its installer. It says which
//! version the release is, what the installer must look like (size, SHA-256) and what is new,
//! signed with Ed25519. `bolttorrent-sign` (src/bin) writes it on the build machine, the app reads
//! it: both through this module, so the two cannot drift apart.
//!
//! The signature is what makes an update trusted. The address it came from is not: whoever can
//! put a file on the release page still cannot make BoltTorrent run it without the private key.

use anyhow::{Context as _, bail, ensure};
use aws_lc_rs::{
    rand::SystemRandom,
    signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey},
};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};

use super::news::{self, News, ReleaseNews};

/// The public halves of the keys releases are signed with, base64. More than one while a key is
/// being replaced: the release that brings the new one is still signed with the old one.
pub const PUBLIC_KEYS: &[&str] = &["8T3QgeFjuCCbjvrOh2Mrfil3uYM21QDWCqQreGclLH4="];

/// The names of the two files on the release page.
pub const MANIFEST_FILE: &str = "bolttorrent-update.json";
pub const SETUP_FILE: &str = "bolttorrent-setup.exe";

/// What the app on a Mac downloads: `BoltTorrent.app` packed by `tar`. Beside the disk images, which are for
/// people: an image would have to be mounted.
pub const MAC_FILES: [(System, &str); 2] = [
    (System::MacArm, "bolttorrent-update-macos-arm64.tar.xz"),
    (System::MacIntel, "bolttorrent-update-macos-x86_64.tar.xz"),
];

/// `MACOSX_DEPLOYMENT_TARGET` of tools/mac/build.sh.
pub const MAC_SYSTEM: &str = "13.0";

/// The AppImages: people download the same files.
pub const LINUX_FILES: [(System, &str); 2] = [
    (System::Linux, "bolttorrent-linux-x86_64.AppImage"),
    (System::LinuxArm, "bolttorrent-linux-arm64.AppImage"),
];

/// The oldest glibc they start with: that of tools/linux/pack/base.Containerfile. `build-packages.sh` checks
/// that the program asks for no newer one.
pub const LINUX_GLIBC: &str = "2.28";

const PRODUCT: &str = "bolttorrent";
/// What is signed starts with this, so a signature made for anything else never fits.
const CONTEXT: &[u8] = b"bolttorrent-update-v1\n";
/// The manifest is a few kilobytes; a setup is some 60 MB.
pub const MANIFEST_MAX: usize = 256 * 1024;
const SETUP_MAX: u64 = 512 * 1024 * 1024;

/// `major.minor.patch`, compared as numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

impl Version {
    /// `2.1.0`, nothing else: releases have no suffixes. What follows `+` or `-` in a build's
    /// own version (`2.1.0+1c39e99`) is not part of it.
    pub fn parse(s: &str) -> Option<Version> {
        let mut it = s.trim().split('.').map(|n| {
            (!n.is_empty() && n.len() <= 9 && n.bytes().all(|b| b.is_ascii_digit()))
                .then(|| n.parse::<u64>().ok())
                .flatten()
        });
        let v = Version(it.next()??, it.next()??, it.next()??);
        it.next().is_none().then_some(v)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub product: String,
    pub version: String,
    /// Unix seconds.
    #[serde(default)]
    pub published: u64,
    /// Windows'. The apps from 2.1 to 2.6 do not read a file without it.
    pub setup: SetupFile,
    /// Releases up to 2.6 have none: there the app on a Mac had to be replaced by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac: Option<MacPart>,
    /// Releases up to 2.7 have none: Linux came with 2.8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux: Option<LinuxPart>,
    /// What is new, for the apps from 2.1 to 2.6: they show a list.
    #[serde(default)]
    pub notes: Notes,
    /// The same with headings, main things and pictures, and of the versions before it
    /// (`super::news`). A release up to 2.6 has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub news: Vec<ReleaseNews>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SetupFile {
    pub size: u64,
    /// Lower-case hex.
    pub sha256: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MacPart {
    /// The oldest macOS the app starts on: `13.0`.
    pub system: String,
    pub arm64: Pack,
    pub x86_64: Pack,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LinuxPart {
    /// The oldest glibc the program starts with: `2.28`.
    pub glibc: String,
    pub x86_64: Pack,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arm64: Option<Pack>,
}

/// A file of the release and what it must look like.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Pack {
    pub file: String,
    pub size: u64,
    /// Lower-case hex.
    pub sha256: String,
}

impl Pack {
    fn check(&self, end: &str) -> anyhow::Result<()> {
        // It becomes a part of an address and of a file's name here.
        let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
        ensure!(
            self.file.bytes().all(plain) && self.file.ends_with(end) && !self.file.starts_with('.'),
            "{:?} is no name for a file",
            self.file
        );
        looks_right(&self.file, self.size, &self.sha256)
    }
}

/// The computer an update is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Windows,
    /// A Mac by its processor, whatever the running app was built for: one built for Intel on
    /// Apple silicon gets the native one.
    MacArm,
    MacIntel,
    /// By the program's own processor: x86-64, or 64-bit ARM.
    Linux,
    LinuxArm,
}

impl System {
    pub fn here() -> Self {
        #[cfg(target_os = "macos")]
        return if super::mac::apple_silicon() { System::MacArm } else { System::MacIntel };
        #[cfg(target_os = "linux")]
        return if cfg!(target_arch = "aarch64") { System::LinuxArm } else { System::Linux };
        #[cfg(windows)]
        System::Windows
    }
}

/// `13.0` of `27.3.1`: what a version of a system is compared by.
pub fn system_version(s: &str) -> Option<(u32, u32)> {
    let mut it = s.trim().split('.').map(|n| n.parse::<u32>().ok());
    let major = it.next()??;
    Some((major, it.next().unwrap_or(Some(0))?))
}

/// What is new, one change a line, in both languages of the window.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Notes {
    pub en: Vec<String>,
    pub ru: Vec<String>,
}

impl Notes {
    /// For the apps from 2.1 to 2.6: they show eight changes and say "and more" when there is a ninth.
    pub fn short(news: Option<&ReleaseNews>) -> Self {
        let list = |s: &[news::Section]| {
            s.iter().flat_map(|s| s.items.iter()).take(9).map(|i| news::plain(i)).collect()
        };
        news.map_or_else(Notes::default, |n| Notes { en: list(&n.en), ru: list(&n.ru) })
    }
}

/// The file as it is: the manifest as text (signed byte for byte) and its signature, in one file
/// so that the two always come from the same release.
#[derive(Serialize, Deserialize)]
struct Envelope {
    manifest: String,
    signature: String,
}

fn looks_right(what: &str, size: u64, sha: &str) -> anyhow::Result<()> {
    ensure!((1..=SETUP_MAX).contains(&size), "{what}: its size makes no sense");
    ensure!(
        sha.len() == 64 && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "{what}: its checksum makes no sense"
    );
    Ok(())
}

fn signed_bytes(manifest: &str) -> Vec<u8> {
    [CONTEXT, manifest.as_bytes()].concat()
}

impl Manifest {
    pub fn new(version: &str, published: u64, setup: SetupFile, notes: Notes) -> Self {
        Manifest {
            product: PRODUCT.to_owned(),
            version: version.to_owned(),
            published,
            setup,
            mac: None,
            linux: None,
            notes,
            news: Vec::new(),
        }
    }

    /// The file for `system` at the version `os` (Linux: of glibc). None: this release has nothing for it, or
    /// wants a newer system.
    pub fn pack(&self, system: System, os: (u32, u32)) -> Option<Pack> {
        let mac = |of: fn(&MacPart) -> &Pack| {
            let part = self.mac.as_ref()?;
            (system_version(&part.system)? <= os).then(|| of(part).clone())
        };
        let linux = |of: fn(&LinuxPart) -> Option<&Pack>| {
            let part = self.linux.as_ref()?;
            of(part).filter(|_| system_version(&part.glibc).is_some_and(|v| v <= os)).cloned()
        };
        match system {
            System::Windows => Some(Pack {
                file: SETUP_FILE.to_owned(),
                size: self.setup.size,
                sha256: self.setup.sha256.clone(),
            }),
            System::MacArm => mac(|p| &p.arm64),
            System::MacIntel => mac(|p| &p.x86_64),
            System::Linux => linux(|p| Some(&p.x86_64)),
            System::LinuxArm => linux(|p| p.arm64.as_ref()),
        }
    }

    /// What is new after `have`, the newest version first.
    pub fn news_after(&self, have: Version) -> News {
        let to = self.number().unwrap_or(have);
        let list = news::between(&self.news, have, to);
        if list.is_empty() {
            return News::of(&[ReleaseNews::from_notes(&self.version, &self.notes.en, &self.notes.ru)]);
        }
        News::of(&list)
    }

    fn check(&self) -> anyhow::Result<()> {
        ensure!(self.product == PRODUCT, "it is for another program");
        ensure!(
            Version::parse(&self.version).is_some(),
            "its version is not a version"
        );
        looks_right("the installer", self.setup.size, &self.setup.sha256)?;
        if let Some(mac) = &self.mac {
            ensure!(system_version(&mac.system).is_some(), "its macOS is not a version");
            for p in [&mac.arm64, &mac.x86_64] {
                p.check(".tar.xz")?;
            }
        }
        if let Some(linux) = &self.linux {
            ensure!(system_version(&linux.glibc).is_some(), "its glibc is not a version");
            for p in [Some(&linux.x86_64), linux.arm64.as_ref()].into_iter().flatten() {
                p.check(".AppImage")?;
            }
        }
        self.news.iter().try_for_each(ReleaseNews::check)
    }

    pub fn number(&self) -> Option<Version> {
        Version::parse(&self.version)
    }

    /// The text that gets signed. The release workflow signs it with openssl, in a job that runs
    /// none of our programs: `CONTEXT` and this text, then both as an `Envelope`.
    pub fn text(&self) -> anyhow::Result<String> {
        self.check()?;
        Ok(serde_json::to_string(self)?)
    }

    /// Signs it: the bytes of `bolttorrent-update.json`. `key` is a PKCS#8 private key.
    pub fn seal(&self, key: &[u8]) -> anyhow::Result<Vec<u8>> {
        let manifest = self.text()?;
        let pair = Ed25519KeyPair::from_pkcs8(key)
            .map_err(|e| anyhow::anyhow!("not an Ed25519 private key: {e}"))?;
        let signature = B64.encode(pair.sign(&signed_bytes(&manifest)));
        Ok(serde_json::to_vec_pretty(&Envelope {
            manifest,
            signature,
        })?)
    }

    /// Reads `bolttorrent-update.json` and takes it only when one of `keys` signed it.
    pub fn open(bytes: &[u8], keys: &[&str]) -> anyhow::Result<Manifest> {
        ensure!(bytes.len() <= MANIFEST_MAX, "the update file is too large");
        let e: Envelope = serde_json::from_slice(bytes).context("the update file is not readable")?;
        let signature = B64
            .decode(e.signature.trim())
            .context("the signature is not readable")?;
        let data = signed_bytes(&e.manifest);
        let signed = keys.iter().any(|k| {
            B64.decode(k).is_ok_and(|k| {
                UnparsedPublicKey::new(&ED25519, k)
                    .verify(&data, &signature)
                    .is_ok()
            })
        });
        if !signed {
            bail!("the signature is not BoltTorrent's");
        }
        let m: Manifest =
            serde_json::from_str(&e.manifest).context("the update file is not readable")?;
        m.check()?;
        Ok(m)
    }
}

/// A new key pair: the private half as PKCS#8, the public one as it goes into `PUBLIC_KEYS`.
pub fn new_key() -> anyhow::Result<(Vec<u8>, String)> {
    let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
        .map_err(|_| anyhow::anyhow!("could not make a key"))?;
    let key = doc.as_ref().to_vec();
    let public = public_of(&key)?;
    Ok((key, public))
}

/// The public half of a PKCS#8 private key.
pub fn public_of(key: &[u8]) -> anyhow::Result<String> {
    let pair = Ed25519KeyPair::from_pkcs8(key)
        .map_err(|e| anyhow::anyhow!("not an Ed25519 private key: {e}"))?;
    Ok(B64.encode(pair.public_key().as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(version: &str) -> Manifest {
        Manifest::new(
            version,
            1_797_000_000,
            SetupFile {
                size: 60_000_000,
                sha256: "ab".repeat(32),
            },
            Notes {
                en: vec!["One".into()],
                ru: vec!["Раз".into()],
            },
        )
    }

    #[test]
    fn versions_are_numbers() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("2.1.10") > v("2.1.9") && v("2.10.0") > v("2.9.9") && v("3.0.0") > v("2.99.99"));
        assert_eq!(v(" 2.1.0 "), Version(2, 1, 0));
        for bad in ["", "2", "2.1", "2.1.0.0", "2.1.x", "v2.1.0", "2.1.0-beta", "2..0", "2.1.+1"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_signed_manifest_is_taken() {
        let (key, public) = new_key().unwrap();
        let (_, other) = new_key().unwrap();
        let m = manifest("2.2.0");
        let sealed = m.seal(&key).unwrap();
        assert_eq!(Manifest::open(&sealed, &[&public]).unwrap(), m);
        // An older key beside the new one.
        assert!(Manifest::open(&sealed, &[&other, &public]).is_ok());
        assert!(Manifest::open(&sealed, &[&other]).is_err());
        assert!(Manifest::open(&sealed, &[]).is_err());

        // Any change of what was signed breaks it.
        let text = String::from_utf8(sealed.clone()).unwrap();
        let forged = text.replace("2.2.0", "9.9.9");
        assert_ne!(forged, text);
        assert!(Manifest::open(forged.as_bytes(), &[&public]).is_err());
        let swapped = text.replace("abab", "cdcd");
        assert!(Manifest::open(swapped.as_bytes(), &[&public]).is_err());
        assert!(Manifest::open(b"{}", &[&public]).is_err());
        assert!(Manifest::open(b"<html>404</html>", &[&public]).is_err());
    }

    /// The release workflow signs `text` with openssl and puts the envelope together with jq. This
    /// is what its step «Sign» made of the same manifest with a key thrown away since.
    #[test]
    fn what_the_release_workflow_signs_is_taken() {
        let m = manifest("2.2.0");
        let sealed = serde_json::json!({
            "manifest": m.text().unwrap(),
            "signature": "VLCgFObawHdoj8e6153BZerBJyxf0EDIGFElI8zDvQs4O3P8uMD/dsR3ZAokssONzDTFKlxCSnGvvbz+ID+UCA==",
        });
        let public = "ewdGUDT7ASlK9+cjcVcX+Km0z640Q1Xafbg/pAiRKeI=";
        assert_eq!(Manifest::open(sealed.to_string().as_bytes(), &[public]).unwrap(), m);
    }

    #[test]
    fn a_manifest_that_makes_no_sense_is_not_signed() {
        let (key, _) = new_key().unwrap();
        assert!(manifest("2.2").seal(&key).is_err());
        let mut m = manifest("2.2.0");
        m.setup.sha256 = "../../evil".into();
        assert!(m.seal(&key).is_err());
        let mut m = manifest("2.2.0");
        m.setup.size = 0;
        assert!(m.seal(&key).is_err());
        assert!(manifest("2.2.0").seal(b"not a key").is_err());
    }

    #[test]
    fn the_built_in_keys_are_keys() {
        assert!(!PUBLIC_KEYS.is_empty());
        for k in PUBLIC_KEYS {
            assert_eq!(B64.decode(k).unwrap().len(), 32, "{k}");
        }
    }

    /// The apps from 2.1 to 2.6, as they read the file: the fields they know, and no more than they take.
    #[test]
    fn an_older_app_reads_a_newer_file() {
        #[derive(Deserialize)]
        struct Old {
            product: String,
            version: String,
            setup: SetupFile,
            notes: Notes,
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let news = news::read(&root, "2.6.0").unwrap();
        let mut m = manifest("2.6.0");
        m.notes = Notes::short(news.first());
        m.news = news;
        m.mac = Some(mac("13.0"));
        let (key, public) = new_key().unwrap();
        let sealed = m.seal(&key).unwrap();
        assert!(sealed.len() < 256 * 1024 * 3 / 4, "{} bytes", sealed.len());
        let e: Envelope = serde_json::from_slice(&sealed).unwrap();
        let old: Old = serde_json::from_str(&e.manifest).unwrap();
        assert_eq!((old.product.as_str(), old.version.as_str()), ("bolttorrent", "2.6.0"));
        assert_eq!(old.setup, m.setup);
        // It shows eight and says "and more" when there is a ninth.
        assert_eq!((old.notes.en.len(), old.notes.ru.len()), (9, 9));
        assert!(old.notes.en[0].starts_with("A qBittorrent on another computer"));
        assert_eq!(Manifest::open(&sealed, &[&public]).unwrap(), m);
    }

    /// 2.7, which does not know of Linux, as it reads the file: its own structs and its own look at them.
    #[test]
    fn version_2_7_reads_a_file_with_a_part_for_linux() {
        #[derive(Deserialize, Debug, PartialEq)]
        struct Manifest27 {
            product: String,
            version: String,
            #[serde(default)]
            published: u64,
            setup: SetupFile,
            #[serde(default)]
            mac: Option<MacPart>,
            #[serde(default)]
            notes: Notes,
            #[serde(default)]
            news: Vec<ReleaseNews>,
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut m = manifest("2.7.0");
        m.news = news::read(&root, "2.7.0").unwrap();
        m.notes = Notes::short(m.news.first());
        (m.mac, m.linux) = (Some(mac("13.0")), Some(linux("2.28")));
        let (key, public) = new_key().unwrap();
        let sealed = m.seal(&key).unwrap();
        assert!(sealed.len() <= 256 * 1024 * 3 / 4, "{} bytes", sealed.len());
        let e: Envelope = serde_json::from_slice(&sealed).unwrap();
        assert!(e.manifest.contains("\"linux\""));
        let old: Manifest27 = serde_json::from_str(&e.manifest).unwrap();
        assert_eq!((old.product.as_str(), old.version.as_str(), old.published), (PRODUCT, "2.7.0", m.published));
        assert_eq!((&old.setup, &old.mac, &old.notes, &old.news), (&m.setup, &m.mac, &m.notes, &m.news));
        assert_eq!(Manifest::open(&sealed, &[&public]).unwrap(), m);
    }

    /// And the other way: what 2.1 to 2.6 were released with.
    #[test]
    fn a_newer_app_reads_an_older_file() {
        let (key, public) = new_key().unwrap();
        let m = manifest("2.6.0");
        let text = m.text().unwrap();
        assert!(!text.contains("mac") && !text.contains("news"), "{text}");
        let m = Manifest::open(&m.seal(&key).unwrap(), &[&public]).unwrap();
        let news = m.news_after(Version(2, 5, 0));
        assert_eq!(news.list(true)[0].sections[0].items, ["Раз"]);
        assert_eq!(news.list(false)[0].version, "2.6.0");
        assert!(m.pack(System::Windows, (0, 0)).is_some());
        assert_eq!(m.pack(System::MacArm, (27, 3)), None, "no part for a Mac");
        assert_eq!(m.pack(System::Linux, (2, 41)), None, "nor for Linux");
    }

    fn linux(glibc: &str) -> LinuxPart {
        let pack = |file: &str| Pack { file: file.into(), size: 45_000_000, sha256: "ef".repeat(32) };
        LinuxPart { glibc: glibc.into(), x86_64: pack(LINUX_FILES[0].1), arm64: Some(pack(LINUX_FILES[1].1)) }
    }

    #[test]
    fn linux_gets_the_appimage_of_its_processor() {
        let mut m = manifest("2.8.0");
        m.linux = Some(linux(LINUX_GLIBC));
        let file = |m: &Manifest, s, os| m.pack(s, os).map(|p| p.file);
        assert_eq!(file(&m, System::Linux, (2, 28)).as_deref(), Some("bolttorrent-linux-x86_64.AppImage"));
        assert_eq!(file(&m, System::LinuxArm, (2, 41)).as_deref(), Some("bolttorrent-linux-arm64.AppImage"));
        assert_eq!(file(&m, System::Linux, (2, 27)), None, "glibc is too old for it");
        assert_eq!(file(&m, System::MacArm, (27, 3)), None);
        let (key, _) = new_key().unwrap();
        for bad in ["../x.AppImage", "x.tar.gz", ".AppImage", "a b.AppImage"] {
            let mut m = m.clone();
            m.linux.as_mut().unwrap().x86_64.file = bad.into();
            assert!(m.seal(&key).is_err(), "{bad}");
        }
        m.linux.as_mut().unwrap().arm64 = None;
        assert_eq!(file(&m, System::LinuxArm, (2, 41)), None, "a release without it");
        assert!(m.seal(&key).is_ok());
        m.linux.as_mut().unwrap().glibc = "new".into();
        assert!(m.seal(&key).is_err());
    }

    fn mac(system: &str) -> MacPart {
        let pack = |file: &str| Pack { file: file.into(), size: 25_000_000, sha256: "cd".repeat(32) };
        MacPart { system: system.into(), arm64: pack(MAC_FILES[0].1), x86_64: pack(MAC_FILES[1].1) }
    }

    #[test]
    fn a_mac_gets_the_file_of_its_processor() {
        let mut m = manifest("2.7.0");
        m.mac = Some(mac("14.0"));
        let file = |s, os| m.pack(s, os).map(|p| p.file);
        assert_eq!(file(System::MacArm, (27, 3)).as_deref(), Some("bolttorrent-update-macos-arm64.tar.xz"));
        assert_eq!(file(System::MacIntel, (14, 0)).as_deref(), Some("bolttorrent-update-macos-x86_64.tar.xz"));
        assert_eq!(file(System::Windows, (0, 0)).as_deref(), Some(SETUP_FILE));
        assert_eq!(file(System::MacArm, (13, 9)), None, "macOS is too old for it");
        assert_eq!(file(System::Linux, (2, 39)), None, "no part for Linux");
        assert_eq!(system_version("27.3.1"), Some((27, 3)));
        assert_eq!(system_version("14"), Some((14, 0)));
        assert_eq!(system_version("x"), None);
        let (key, _) = new_key().unwrap();
        for bad in ["../x.tar.xz", "x.dmg", ".tar.xz", "a b.tar.xz"] {
            let mut m = m.clone();
            m.mac.as_mut().unwrap().arm64.file = bad.into();
            assert!(m.seal(&key).is_err(), "{bad}");
        }
        m.mac.as_mut().unwrap().x86_64.size = 0;
        assert!(m.seal(&key).is_err());
    }

    /// Who skipped a version reads of both; who did not, of the new one.
    #[test]
    fn the_news_begin_after_the_version_that_is_here() {
        let one = |v: &str| ReleaseNews::from_notes(v, &["x".into()], &[]);
        let mut m = manifest("2.7.0");
        m.news = vec![one("2.7.0"), one("2.6.0"), one("2.5.0")];
        let after = |v| m.news_after(v).en.iter().map(|n| n.version.clone()).collect::<Vec<_>>();
        assert_eq!(after(Version(2, 5, 0)), ["2.7.0", "2.6.0"]);
        assert_eq!(after(Version(2, 6, 0)), ["2.7.0"]);
    }
}
