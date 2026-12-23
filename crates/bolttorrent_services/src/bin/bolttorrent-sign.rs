//! Signs a release for the app's own updates (`bolttorrent_services::update`). Runs on the build
//! machine (.github\workflows\release.yml) and, once, where the key is made.
//!
//! ```text
//! bolttorrent-sign keygen <private key file>      makes a key pair; prints only the public half
//! bolttorrent-sign public <private key file>      the public half of a key
//! bolttorrent-sign sign --setup <exe> --version 2.1.0 --out bolttorrent-update.json
//!                    [--mac <folder>] [--linux <folder>] [--root <repository> | --news <file>] [--key <file>]
//! bolttorrent-sign prepare --setup <exe> --version 2.1.0 --out manifest.json [--mac …] [--linux …] [--root …]
//!                                                what `sign` would sign: needs no key
//! bolttorrent-sign check <bolttorrent-update.json> --setup <exe> [--mac <folder>] [--linux <folder>]
//! bolttorrent-sign notes <changelog> <version>    the changes of one version, for the release page
//! bolttorrent-sign news --version 2.1.0 --out crates/bolttorrent_services/src/update/news.json [--root .]
//!                                                what the version brought, for the window (`update::news`)
//! ```
//!
//! `--mac`: the folder with the two archives of the Mac's app (`manifest::MAC_FILES`). `--linux`: the one with
//! the two AppImages (`manifest::LINUX_FILES`); `--without linux-arm64` leaves the one for ARM out, and only by that
//! word: a release that lost it on the way is not signed. `--root`: the news come from the
//! changelogs, stories and pictures there; `--news`: from a file `news` has written.
//!
//! The private key comes from `--key`, else from the variable BOLTTORRENT_UPDATE_KEY (base64, as the
//! key file holds it). `sign` checks its own work against the keys built into the app, so a
//! release signed with the wrong key never leaves the build machine. The release workflow does not
//! give the key to this program: it signs what `prepare` wrote with openssl, and `check` looks at
//! the result.

use std::{collections::HashMap, io::Read as _, path::Path};

use anyhow::{Context as _, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use sha2::{Digest as _, Sha256};

use bolttorrent_services::update::{
    manifest::{
        LINUX_FILES, LINUX_GLIBC, LinuxPart, MAC_FILES, MAC_SYSTEM, MacPart, Manifest, Notes, PUBLIC_KEYS, Pack, SetupFile, new_key, public_of,
    },
    news::{self, ReleaseNews},
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("bolttorrent-sign: {e:#}");
        std::process::exit(1);
    }
}

fn run(args: &[String]) -> anyhow::Result<()> {
    let (plain, named) = split(args)?;
    let plain: Vec<&str> = plain.iter().map(String::as_str).collect();
    let need = |k: &str| named.get(k).with_context(|| format!("--{k} is missing"));
    match plain.as_slice() {
        ["keygen", file] => {
            ensure!(!Path::new(file).exists(), "{file} is there already");
            let (key, public) = new_key()?;
            if let Some(dir) = Path::new(file).parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(file, B64.encode(key)).with_context(|| file.to_string())?;
            println!("{public}");
        }
        ["public", file] => println!("{}", public_of(&read_key(Some(file))?)?),
        [what @ ("sign" | "prepare")] => {
            let (setup, version, out) = (need("setup")?, need("version")?, need("out")?);
            let news: Vec<ReleaseNews> = match (named.get("root"), named.get("news")) {
                (Some(root), _) => news::read(Path::new(root), version)?,
                (None, Some(file)) => {
                    let text = std::fs::read(file).with_context(|| file.clone())?;
                    serde_json::from_slice(&text).with_context(|| file.clone())?
                }
                _ => Vec::new(),
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs();
            let mut m = Manifest::new(version, now, measure(setup)?, Notes::short(news.first()));
            m.mac = named.get("mac").map(|dir| mac_part(Path::new(dir))).transpose()?;
            m.linux = named.get("linux").map(|dir| linux_part(Path::new(dir), without_arm(&named)?)).transpose()?;
            m.news = news;
            if *what == "prepare" {
                std::fs::write(out, m.text()?).with_context(|| out.clone())?;
                println!("{out}: {version}, not signed yet");
                return Ok(());
            }
            let sealed = m.seal(&read_key(named.get("key").map(String::as_str))?)?;
            Manifest::open(&sealed, PUBLIC_KEYS)
                .context("the key is not the one this version of BoltTorrent trusts")?;
            std::fs::write(out, sealed).with_context(|| out.clone())?;
            println!("{out}: {version}, {} bytes, sha256 {}", m.setup.size, m.setup.sha256);
            let part = |there: bool, what: &str| format!("{} for {what}", if there { "a part" } else { "nothing" });
            let (mac, linux) = (part(m.mac.is_some(), "a Mac"), part(m.linux.is_some(), "Linux"));
            println!("   {} versions of news, {mac}, {linux}", m.news.len());
        }
        ["check", file] => {
            let m = Manifest::open(&std::fs::read(file)?, PUBLIC_KEYS)?;
            let setup = named.get("setup").context("--setup is missing")?;
            ensure!(measure(setup)? == m.setup, "{setup} is not the installer it was signed for");
            if let Some(dir) = named.get("mac") {
                let mac = m.mac.as_ref().context("nothing was signed for a Mac")?;
                for p in [&mac.arm64, &mac.x86_64] {
                    let is = pack(Path::new(dir), &p.file)?;
                    ensure!(is == *p, "{} is not the one that was signed", p.file);
                }
            }
            if let Some(dir) = named.get("linux") {
                let linux = m.linux.as_ref().context("nothing was signed for Linux")?;
                ensure!(
                    linux.arm64.is_none() == without_arm(&named)?,
                    "the part for Linux on ARM is there or not, and --without says otherwise"
                );
                for p in [Some(&linux.x86_64), linux.arm64.as_ref()].into_iter().flatten() {
                    let is = pack(Path::new(dir), &p.file)?;
                    ensure!(is == *p, "{} is not the one that was signed", p.file);
                }
            }
            println!("{file}: {} OK", m.version);
        }
        ["notes", file, version] => {
            let (_, sections) = news::sections_of(&std::fs::read_to_string(file)?, version);
            ensure!(!sections.is_empty(), "{file} says nothing about {version}");
            for n in sections.iter().flat_map(|s| &s.items) {
                println!("- {n}");
            }
        }
        ["news"] => {
            let (version, out) = (need("version")?, need("out")?);
            let root = named.get("root").map_or(".", String::as_str);
            let news = news::read(Path::new(root), version)?;
            let mut text = serde_json::to_string_pretty(&news)?;
            text.push('\n');
            std::fs::write(out, &text).with_context(|| out.clone())?;
            println!("{out}: {} versions, {} bytes", news.len(), text.len());
        }
        _ => bail!("what to do? keygen, public, sign, prepare, check, notes or news (see src/bin/bolttorrent-sign.rs)"),
    }
    Ok(())
}

/// Plain words, and `--name value` pairs.
fn split(args: &[String]) -> anyhow::Result<(Vec<String>, HashMap<String, String>)> {
    let (mut plain, mut named) = (Vec::new(), HashMap::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.strip_prefix("--") {
            Some(name) => {
                let v = it.next().with_context(|| format!("{a} needs a value"))?;
                named.insert(name.to_owned(), v.clone());
            }
            None => plain.push(a.clone()),
        }
    }
    Ok((plain, named))
}

fn read_key(file: Option<&str>) -> anyhow::Result<Vec<u8>> {
    let text = match file {
        Some(f) => std::fs::read_to_string(f).with_context(|| f.to_owned())?,
        None => std::env::var("BOLTTORRENT_UPDATE_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
            .context("no key: set BOLTTORRENT_UPDATE_KEY or pass --key <file>")?,
    };
    B64.decode(text.trim()).context("the key is not base64")
}

/// The two archives in `dir`, as `tools/mac/build.sh --pack` leaves them.
fn mac_part(dir: &Path) -> anyhow::Result<MacPart> {
    let [(_, arm64), (_, x86_64)] = MAC_FILES;
    Ok(MacPart {
        system: MAC_SYSTEM.to_owned(),
        arm64: pack(dir, arm64)?,
        x86_64: pack(dir, x86_64)?,
    })
}

/// `--without linux-arm64`: this release has nothing for Linux on ARM, and whoever makes it knows.
fn without_arm(named: &HashMap<String, String>) -> anyhow::Result<bool> {
    match named.get("without").map(String::as_str) {
        None => Ok(false),
        Some("linux-arm64") => Ok(true),
        Some(other) => bail!("--without {other}: only linux-arm64 can be left out"),
    }
}

/// The two AppImages in `dir`, as `tools/linux/build-packages.sh` leaves them.
fn linux_part(dir: &Path, without_arm: bool) -> anyhow::Result<LinuxPart> {
    let [(_, x86_64), (_, arm64)] = LINUX_FILES;
    ensure!(!without_arm || !dir.join(arm64).exists(), "{arm64} is there, and --without leaves it out");
    Ok(LinuxPart {
        glibc: LINUX_GLIBC.to_owned(),
        x86_64: pack(dir, x86_64)?,
        arm64: (!without_arm).then(|| pack(dir, arm64)).transpose()?,
    })
}

fn pack(dir: &Path, file: &str) -> anyhow::Result<Pack> {
    let f = measure(&dir.join(file).to_string_lossy())?;
    Ok(Pack { file: file.to_owned(), size: f.size, sha256: f.sha256 })
}

fn measure(setup: &str) -> anyhow::Result<SetupFile> {
    let mut f = std::fs::File::open(setup).with_context(|| setup.to_owned())?;
    let (mut h, mut size, mut buf) = (Sha256::new(), 0u64, vec![0u8; 1 << 16]);
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        size += n as u64;
    }
    Ok(SetupFile {
        size,
        sha256: hex::encode(h.finalize()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arm_is_left_out_only_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let [(_, x86_64), (_, arm64)] = LINUX_FILES;
        std::fs::write(dir.path().join(x86_64), "x").unwrap();
        assert!(linux_part(dir.path(), false).is_err(), "it got lost");
        assert_eq!(linux_part(dir.path(), true).unwrap().arm64, None);
        std::fs::write(dir.path().join(arm64), "a").unwrap();
        assert_eq!(linux_part(dir.path(), false).unwrap().arm64.unwrap().file, arm64);
        assert!(linux_part(dir.path(), true).is_err(), "it is there");
        let named = |v: &str| HashMap::from([("without".to_owned(), v.to_owned())]);
        assert!(without_arm(&named("linux-arm64")).unwrap() && !without_arm(&HashMap::new()).unwrap());
        assert!(without_arm(&named("mac")).is_err());
    }
}
