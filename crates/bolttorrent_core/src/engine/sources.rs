//! Where a new torrent comes from: a file, a link to one, a magnet link. Each becomes the bytes
//! of a .torrent, over the network of the session it is for, and is kept from the preview to the add.

use librqbit::AddTorrentResponse;

use super::{
    trackers::{filter_magnet_trackers, is_retracker, is_retracker_host, is_udp_tracker},
    *,
};

#[derive(Debug, Clone)]
pub enum Source {
    File(PathBuf),
    Magnet(String),
    /// An http(s) link to a .torrent file.
    Url(String),
}

/// Largest .torrent file downloaded from a link.
pub(super) const MAX_TORRENT_DOWNLOAD: usize = 10 * 1024 * 1024;

/// Redirects followed when downloading a .torrent file.
const MAX_TORRENT_REDIRECTS: usize = 5;

/// An address that answered with something that is no .torrent.
pub const NOT_A_TORRENT: &str =
    "The link gives something other than a .torrent file, most often a web page or a sign-in page";

#[derive(Debug, Clone)]
pub struct PreviewFile {
    pub index: usize,
    pub path: Vec<String>,
    pub length: u64,
}

#[derive(Debug, Clone)]
pub struct Preview {
    pub info_hash: String,
    pub name: String,
    pub total_bytes: u64,
    pub private: bool,
    pub tracker_hosts: Vec<String>,
    pub files: Vec<PreviewFile>,
    /// Its files are in a folder of its name (a multi-file torrent), not one file alone.
    pub multi_file: bool,
    pub already: Option<Kind>,
    pub air: Option<Analysis>,
    /// The files a magnet link's `so=` chooses; None: all.
    pub select_only: Option<Vec<usize>>,
    /// BEP 52: the v2 info hash of a v2 or hybrid torrent.
    pub info_hash_v2: Option<String>,
    /// Issue #46: the link gives a file, not a torrent; it is the one of `files`.
    pub direct: Option<crate::direct::DirectLook>,
}

#[derive(Clone)]
pub(super) struct ResolvedMagnet {
    pub(super) bytes: Bytes,
    pub(super) peers: Vec<SocketAddr>,
}

/// A .torrent file downloaded for a preview.
pub(super) struct FetchedUrl {
    pub(super) kind: Kind,
    pub(super) url: String,
    pub(super) hash: Id20,
    pub(super) bytes: Bytes,
    pub(super) at: Instant,
}

/// A release is often updated under the same address: after this long the address is asked again.
pub(super) const FETCHED_URL_LIFE: Duration = Duration::from_secs(10 * 60);

/// How many magnet links look for their metadata at the same time in one session.
pub(super) const MAGNET_LOOKUPS: usize = 8;

pub(super) type MagnetLock = Arc<tokio::sync::Mutex<()>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LinkScheme {
    /// Not a link: a path.
    None,
    Http,
    Magnet,
    File,
}

enum LocalFetch {
    Body(Bytes),
    /// A redirect away from this computer: fetched through the session.
    Elsewhere(String),
}

impl Engine {
    pub async fn preview(
        &self,
        source: Source,
        air_folder: Option<PathBuf>,
    ) -> anyhow::Result<Preview> {
        let kind = if air_folder.is_some() {
            Kind::Air
        } else {
            Kind::Intake
        };
        self.preview_for(kind, source, air_folder).await
    }

    pub async fn preview_for(
        &self,
        kind: Kind,
        source: Source,
        air_folder: Option<PathBuf>,
    ) -> anyhow::Result<Preview> {
        self.run(|sh| async move { sh.preview(kind, source, air_folder).await })
            .await
    }

    /// The .torrent bytes from preview, if the hash identifies a single cached version.
    pub fn cached_torrent(&self, info_hash: &str) -> Option<Vec<u8>> {
        let id = Id20::from_str(info_hash.trim()).ok()?;
        let magnets = self.shared.magnets.lock();
        let urls = self.shared.urls.lock();
        let mut versions = magnets
            .iter()
            .filter(|(_, hash, _)| *hash == id)
            .map(|(_, _, cached)| &cached.bytes)
            .chain(
                urls.iter()
                    .filter(|fetched| fetched.hash == id)
                    .map(|fetched| &fetched.bytes),
            );
        let first = versions.next()?;
        versions.all(|bytes| bytes == first).then(|| first.to_vec())
    }
}

impl Shared {
    pub(super) async fn preview(
        &self,
        kind: Kind,
        source: Source,
        air_folder: Option<PathBuf>,
    ) -> anyhow::Result<Preview> {
        let bytes = self.load_source(kind, &source, true).await?.bytes;
        let source_for_so = source.clone();
        let (meta, air) = tokio::task::spawn_blocking(move || {
            let meta = Metainfo::parse(&bytes)?;
            if air_folder.is_some() {
                meta.ensure_names_fit()?;
            }
            let air = air_folder
                .as_deref()
                .map(|folder| analyze_metainfo(&meta, folder))
                .transpose()?;
            anyhow::Ok((meta, air))
        })
        .await??;
        let already = self.store.lock().find(&meta.info_hash).map(|s| s.kind);
        let select_only = (kind == Kind::Intake)
            .then(|| magnet_select_only(&source_for_so, &meta.files))
            .flatten();
        Ok(Preview {
            select_only,
            info_hash_v2: meta.info_hash_v2,
            info_hash: meta.info_hash,
            name: meta.name,
            total_bytes: meta.total_bytes,
            private: meta.private,
            tracker_hosts: meta
                .tracker_hosts
                .into_iter()
                .filter(|host| kind != Kind::Air || !is_retracker_host(host))
                .collect(),
            files: meta.files,
            multi_file: meta.multi_file,
            already,
            air,
            direct: None,
        })
    }

    pub(super) async fn load_source(
        &self,
        kind: Kind,
        source: &Source,
        preview: bool,
    ) -> anyhow::Result<ResolvedMagnet> {
        match source {
            Source::File(path) => {
                let text = path.to_string_lossy();
                let path = match link_scheme(&text)? {
                    LinkScheme::Http => return self.load_url(kind, &text).await,
                    LinkScheme::Magnet => return self.load_magnet(kind, &text, preview).await,
                    LinkScheme::File => url::Url::parse(text.trim())
                        .ok()
                        .and_then(|u| u.to_file_path().ok())
                        .context("Invalid file:// link")?,
                    LinkScheme::None => path.clone(),
                };
                let bytes = tokio::fs::read(&path)
                    .await
                    .with_context(|| format!("Could not read {}", path.display()))?;
                Ok(ResolvedMagnet {
                    bytes: bytes.into(),
                    peers: Vec::new(),
                })
            }
            Source::Magnet(url) => match link_scheme(url)? {
                LinkScheme::Http => self.load_url(kind, url).await,
                _ => self.load_magnet(kind, url, preview).await,
            },
            Source::Url(url) => {
                ensure!(
                    link_scheme(url)? == LinkScheme::Http,
                    "Expected an http:// or https:// link to a .torrent file"
                );
                self.load_url(kind, url).await
            }
        }
    }

    /// Fetch once per session kind for preview and add.
    async fn load_url(&self, kind: Kind, url: &str) -> anyhow::Result<ResolvedMagnet> {
        let session = self.require_session(kind)?;
        let url = url.trim();
        if let Some(bytes) = self.fetched(kind, url) {
            return Ok(ResolvedMagnet {
                bytes,
                peers: Vec::new(),
            });
        }
        let token = session.cancellation_token().clone();
        // Neither the proxy of the settings nor one the system gives every program (HTTP_PROXY,
        // which the session's client follows with "Use the system proxy") stands between two
        // programs of this computer.
        let local = kind == Kind::Intake
            && is_loopback_url(url)
            && self.store.lock().settings.intake_adapter.is_none();
        let fetch = async {
            if local {
                // A local indexer (Jackett, Prowlarr) is on this computer, not behind a proxy:
                // it is asked directly, and only a redirect away from this computer goes the
                // session's way.
                match fetch_local_torrent(url).await? {
                    LocalFetch::Body(bytes) => return Ok(bytes),
                    LocalFetch::Elsewhere(next) => {
                        return session
                            .fetch_torrent_url(&next, MAX_TORRENT_DOWNLOAD, MAX_TORRENT_REDIRECTS)
                            .await;
                    }
                }
            }
            session
                .fetch_torrent_url(url, MAX_TORRENT_DOWNLOAD, MAX_TORRENT_REDIRECTS)
                .await
        };
        let bytes = tokio::select! {
            biased;
            _ = token.cancelled() => bail!(network_unavailable(kind)),
            result = tokio::time::timeout(Duration::from_secs(60), fetch) => result
                .context("The server did not send the .torrent file within 60 seconds")?
                .map_err(|e| anyhow!("Could not download .torrent file: {}", sanitize(&format!("{e:#}"))))?,
        };
        drop(session);
        self.keep_fetched(kind, url, bytes)
    }

    /// The .torrent this link gave a moment ago.
    pub(super) fn fetched(&self, kind: Kind, url: &str) -> Option<Bytes> {
        (self.urls.lock().iter())
            .find(|f| f.kind == kind && f.url == url && f.at.elapsed() < FETCHED_URL_LIFE)
            .map(|f| f.bytes.clone())
    }

    /// Keeps what a link gave, from a preview to its add.
    pub(super) fn keep_fetched(&self, kind: Kind, url: &str, bytes: Bytes) -> anyhow::Result<ResolvedMagnet> {
        // A .torrent is a bencoded dictionary: anything else is most often a web page.
        ensure!(bytes.first() == Some(&b'd'), NOT_A_TORRENT);
        let meta = Metainfo::parse(&bytes)?;
        let hash = Id20::from_str(&meta.info_hash).map_err(|e| anyhow!("{e}"))?;
        let resolved = ResolvedMagnet {
            bytes,
            peers: Vec::new(),
        };
        let mut urls = self.urls.lock();
        urls.retain(|f| f.kind != kind || f.url != url);
        urls.push_front(FetchedUrl {
            kind,
            url: url.to_owned(),
            hash,
            bytes: resolved.bytes.clone(),
            at: Instant::now(),
        });
        urls.truncate(32);
        Ok(resolved)
    }

    /// The torrent is in the list now: its link is asked again the next time.
    pub(super) fn forget_urls(&self, info_hash: &str) {
        self.urls.lock().retain(|f| f.hash.as_string() != info_hash);
    }

    async fn load_magnet(
        &self,
        kind: Kind,
        url: &str,
        preview: bool,
    ) -> anyhow::Result<ResolvedMagnet> {
        let url = url.trim();
        ensure!(url.starts_with("magnet:"), "Expected a magnet: link");
        // BEP 52: a link with only a v2 hash (`btmh`) is known by it truncated to 20 bytes.
        let magnet = Magnet::parse(url).context("Invalid magnet link")?;
        let hash = magnet
            .as_id20()
            .or_else(|| magnet.as_id32().map(|h| h.truncate_for_dht()))
            .context("Magnet link has no info hash")?;
        let minute = Duration::from_secs(60);
        let timeout_message = "Could not fetch magnet metadata within 60 seconds";
        // Somebody waits in front of a preview: it stands in no queue.
        let mut _slot = None;
        if preview {
            self.require_session(kind)?;
        } else if self.cached_magnet(kind, hash).is_none() {
            let slots = match kind {
                Kind::Air => &self.air_magnet_slots,
                Kind::Intake => &self.intake_magnet_slots,
            };
            _slot = Some(slots.acquire().await?);
        }
        let lock = {
            let mut locks = self.magnet_locks.lock();
            locks.retain(|_, lock| Arc::strong_count(lock) > 1);
            locks.entry((kind, hash)).or_default().clone()
        };
        let _guard = tokio::time::timeout(minute, lock.lock())
            .await
            .context(timeout_message)?;
        let session = self.session(kind);
        if preview {
            ensure!(session.is_some(), network_unavailable(kind));
        }
        if let Some(cached) = self.cached_magnet(kind, hash) {
            return Ok(cached);
        }
        let existing = self
            .store
            .lock()
            .find(&hash.as_string())
            .map(|s| s.torrent_file.clone());
        if let Some(path) = existing {
            return Ok(ResolvedMagnet {
                bytes: tokio::fs::read(path).await?.into(),
                peers: Vec::new(),
            });
        }
        let session = session.context(network_unavailable(kind))?;
        let mut link = url.to_owned();
        if kind == Kind::Air {
            let skipped;
            (link, skipped) = filter_magnet_trackers(url, is_retracker);
            if skipped > 0 {
                self.log_retracker_skip(&hash.as_string(), &hash.as_string());
            }
        } else if self.intake_proxied() {
            let skipped;
            (link, skipped) = filter_magnet_trackers(url, is_udp_tracker);
            if skipped > 0 && self.udp_skipped.lock().insert(hash.as_string()) {
                tracing::info!(
                    "Magnet link {}: {skipped} udp:// tracker(s) skipped while downloads use a proxy",
                    hash.as_string()
                );
            }
        }
        let token = session.cancellation_token();
        let resolved = tokio::select! {
            biased;
            _ = token.cancelled() => bail!(network_unavailable(kind)),
            result = tokio::time::timeout(minute, session.add_torrent(
                AddTorrent::from_url(link),
                Some(AddTorrentOptions {
                    list_only: true,
                    output_folder: Some(self.data_dir.to_string_lossy().into_owned()),
                    ..Default::default()
                }),
            )) => {
                result.context(timeout_message)?
                    .context("Could not fetch magnet metadata")?
            }
        };
        let AddTorrentResponse::ListOnly(resolved) = resolved else {
            bail!("The session did not return magnet metadata");
        };
        ensure!(
            resolved.info_hash == hash,
            "Magnet metadata does not match the link"
        );
        let meta = Metainfo::parse(&resolved.torrent_bytes)?;
        let cached = ResolvedMagnet {
            bytes: resolved.torrent_bytes,
            peers: if meta.private {
                Vec::new()
            } else {
                resolved.seen_peers
            },
        };
        self.remember(kind, hash, cached.clone());
        Ok(cached)
    }

    fn cached_magnet(&self, kind: Kind, hash: Id20) -> Option<ResolvedMagnet> {
        self.magnets
            .lock()
            .iter()
            .find(|(k, id, _)| *k == kind && *id == hash)
            .map(|(_, _, cached)| cached.clone())
    }

    fn remember(&self, kind: Kind, hash: Id20, resolved: ResolvedMagnet) {
        let mut magnets = self.magnets.lock();
        magnets.retain(|(k, id, _)| *k != kind || *id != hash);
        magnets.push_front((kind, hash, resolved));
        magnets.truncate(32);
    }
}

/// What kind of link `source` is. Only http(s), magnet and file links are accepted.
pub(super) fn link_scheme(source: &str) -> anyhow::Result<LinkScheme> {
    let source = source.trim_start();
    if source
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("magnet:"))
    {
        return Ok(LinkScheme::Magnet);
    }
    let Some((scheme, _)) = source.split_once("://") else {
        return Ok(LinkScheme::None);
    };
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => Ok(LinkScheme::Http),
        "file" => Ok(LinkScheme::File),
        _ => bail!(
            "Unsupported link scheme {}://. Use HTTP(S), a magnet link, or a .torrent file",
            sanitize(scheme)
        ),
    }
}

/// Whether the link points at this computer (localhost, 127.x.x.x, ::1).
pub(super) fn is_loopback_url(link: &str) -> bool {
    url::Url::parse(link.trim()).is_ok_and(|u| match u.host() {
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    })
}

/// Downloads a .torrent file from this computer directly, never through a proxy, following
/// redirects only while they stay on this computer. Same limits as the session's download.
async fn fetch_local_torrent(link: &str) -> anyhow::Result<LocalFetch> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .build()
        .context("Could not set up the HTTP client")?;
    let mut url = url::Url::parse(link.trim()).context("invalid URL")?;
    for _ in 0..=MAX_TORRENT_REDIRECTS {
        let mut response = client
            .get(url.clone())
            .send()
            .await
            .context("error downloading the .torrent file")?;
        let status = response.status();
        if status.is_redirection() {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .context("the server redirected without saying where")?;
            let next = url
                .join(location)
                .context("the server redirected to a bad address")?;
            if is_loopback_url(next.as_str()) {
                url = next;
                continue;
            }
            return Ok(LocalFetch::Elsewhere(next.into()));
        }
        ensure!(
            status.is_success(),
            "the server answered with HTTP status {status}"
        );
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                body.len() + chunk.len() <= MAX_TORRENT_DOWNLOAD,
                "the file is larger than {MAX_TORRENT_DOWNLOAD} bytes"
            );
            body.extend_from_slice(&chunk);
        }
        return Ok(LocalFetch::Body(body.into()));
    }
    bail!("too many redirects")
}

/// The `so=` file selection of a magnet link (BEP 53). Its indices count every file of the
/// .torrent, padding files included, like `PreviewFile::index`: only those of real files are
/// kept (a padding file's index, or one past the end, is ignored).
pub(super) fn magnet_select_only(source: &Source, files: &[PreviewFile]) -> Option<Vec<usize>> {
    let link = match source {
        Source::Magnet(link) => link.as_str(),
        Source::File(path) => path.to_str()?,
        Source::Url(_) => return None,
    };
    let link = link.trim();
    if !link.starts_with("magnet:") {
        return None;
    }
    let mut so = Magnet::parse(link).ok()?.get_select_only()?;
    so.retain(|&i| files.iter().any(|f| f.index == i));
    so.sort_unstable();
    so.dedup();
    (!so.is_empty()).then_some(so)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnet_so_counts_padding_files() {
        // Files 0, 2 and 4 are real; 1 and 3 are padding.
        let files: Vec<PreviewFile> = [0, 2, 4]
            .into_iter()
            .map(|index| PreviewFile {
                index,
                path: vec![format!("f{index}")],
                length: 1,
            })
            .collect();
        let link = |so: &str| {
            Source::Magnet(format!(
                "magnet:?xt=urn:btih:{}&so={so}",
                "ab".repeat(20)
            ))
        };
        assert_eq!(magnet_select_only(&link("4"), &files), Some(vec![4]));
        assert_eq!(magnet_select_only(&link("1-4"), &files), Some(vec![2, 4]));
        assert_eq!(magnet_select_only(&link("3"), &files), None, "padding only");
        assert_eq!(magnet_select_only(&link("5,9"), &files), None);
    }

    #[test]
    fn link_schemes() {
        assert_eq!(link_scheme("C:\\x\\a.torrent").unwrap(), LinkScheme::None);
        assert_eq!(
            link_scheme(" https://h/a.torrent").unwrap(),
            LinkScheme::Http
        );
        assert_eq!(link_scheme("HTTP://h/a.torrent").unwrap(), LinkScheme::Http);
        assert_eq!(
            link_scheme("magnet:?xt=urn:btih:00").unwrap(),
            LinkScheme::Magnet
        );
        assert_eq!(
            link_scheme("file:///C:/a.torrent").unwrap(),
            LinkScheme::File
        );
        assert!(link_scheme("ftp://h/a.torrent").is_err());
    }

    #[test]
    fn links_to_this_computer_are_known() {
        for local in [
            "http://127.0.0.1:9117/dl/x?file=1",
            "http://localhost:9696/api",
            "https://LOCALHOST/x",
            "http://[::1]:9117/x",
            "http://127.5.0.1/x",
        ] {
            assert!(is_loopback_url(local), "{local}");
        }
        for remote in [
            "http://192.168.1.2:9117/x",
            "https://tracker.example/x.torrent",
            "http://localhost.example.com/x",
            "not a url",
        ] {
            assert!(!is_loopback_url(remote), "{remote}");
        }
    }
}
