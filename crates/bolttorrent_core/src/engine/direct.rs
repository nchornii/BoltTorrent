//! Direct downloads (issue #46): files from http(s) links, beside the torrents of the list.
//!
//! They belong to Intake and go where its session goes: through its proxy, and with an adapter
//! chosen for downloads through that adapter only (`Session::http_get`); without the session they
//! wait. Its download limit is one for them and the torrents. Each runs in a task of its own
//! (`Shared::fetch_direct`), as many at once as "Downloads at once" says, counted apart from the
//! torrents. Their list is `direct.json`: `seeds.json` holds torrents only.
//!
//! What is saved as received is on the disk for certain: the file is flushed before the number is
//! written, and what is after it is dropped when the download goes on.

use std::sync::atomic::AtomicU64;

use librqbit::{HttpAnswer, SpeedEstimator};
use reqwest::header::{self, HeaderMap, HeaderValue};
use tokio::io::{AsyncSeekExt as _, AsyncWriteExt as _};

use super::{
    sources::{FETCHED_URL_LIFE, LinkScheme, MAX_TORRENT_DOWNLOAD, is_loopback_url, link_scheme},
    *,
};
use crate::{
    direct::{self, Direct, DirectLook, DirectRetry, DirectRow, Said},
    status::TorrentRecord,
};

/// How long a server may send nothing.
const SILENCE: Duration = Duration::from_secs(60);
/// The file is flushed and its size saved this often.
const FLUSH_EVERY: Duration = Duration::from_secs(10);
const REDIRECTS: usize = 10;

/// What a link gave when it was looked at, for the add that follows.
#[derive(Clone)]
pub(super) struct Looked {
    url: String,
    said: Said,
    at: Instant,
}

/// A download that has its task.
struct Live {
    stop: CancellationToken,
    now: Arc<Now>,
    task: JoinHandle<()>,
}

/// How far a running one is.
#[derive(Default)]
struct Now {
    have: AtomicU64,
    /// Received and not counted yet (`run_directs`).
    fresh: AtomicU64,
    speed: SpeedEstimator,
    /// When `speed` was last told; it goes by looks a second apart.
    looked: Mutex<Option<Instant>>,
    /// What is left, for the time it takes.
    total: AtomicU64,
    /// When it is asked again, after how many failed tries, and why.
    retry: Mutex<Option<(Instant, u32, String)>>,
}

impl Now {
    /// It begins, or begins again after a break: the speed counts from here.
    fn start(&self, have: u64, total: Option<u64>) {
        self.have.store(have, Ordering::Relaxed);
        self.total.store(total.unwrap_or(0), Ordering::Relaxed);
        self.speed.reset();
        *self.looked.lock() = None;
        self.look();
    }

    fn look(&self) {
        let mut looked = self.looked.lock();
        let now = Instant::now();
        if looked.is_some_and(|at| now.duration_since(at) < Duration::from_millis(800)) {
            return;
        }
        *looked = Some(now);
        let have = self.have.load(Ordering::Relaxed);
        let total = self.total.load(Ordering::Relaxed);
        self.speed.add_snapshot(have, Some(total.saturating_sub(have)), now);
    }
}

pub(super) struct Directs {
    path: PathBuf,
    list: Mutex<Vec<Direct>>,
    live: Mutex<HashMap<String, Live>>,
    /// None of these is started: its file or its record is being changed (`hold`).
    held: Mutex<HashSet<String>>,
    looked: Mutex<VecDeque<Looked>>,
    /// Taken off the list without their files a moment ago, with their places (`undo.rs`).
    kept: Mutex<Vec<(usize, Direct, Instant)>>,
    /// One writer of the file at a time: the last list taken is the last one written.
    file: Mutex<()>,
}

/// See `Directs::hold`.
struct Held<'a>(&'a Directs, String);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0.held.lock().remove(&self.1);
    }
}

impl Directs {
    pub(super) fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("direct.json");
        Self {
            list: Mutex::new(direct::load(&path)),
            path,
            live: Mutex::default(),
            held: Mutex::default(),
            looked: Mutex::default(),
            kept: Mutex::default(),
            file: Mutex::default(),
        }
    }

    /// Keeps this one from being started for as long as the answer lives. A task that is told to stop
    /// still flushes its file, and the tick of that second would start another one beside it.
    fn hold(&self, id: &str) -> Held<'_> {
        self.held.lock().insert(id.to_owned());
        Held(self, id.to_owned())
    }

    pub(super) fn has(&self, id: &str) -> bool {
        self.list.lock().iter().any(|d| d.id == id)
    }

    pub(super) fn added(&self, id: &str) -> Option<u64> {
        self.get(id).map(|d| d.added_unix)
    }

    fn get(&self, id: &str) -> Option<Direct> {
        self.list.lock().iter().find(|d| d.id == id).cloned()
    }

    fn edit<T>(&self, id: &str, f: impl FnOnce(&mut Direct) -> T) -> Option<T> {
        self.list.lock().iter_mut().find(|d| d.id == id).map(f)
    }

    fn save(&self) -> anyhow::Result<()> {
        let _one = self.file.lock();
        let list = self.list.lock().clone();
        direct::save(&self.path, &list).context("Could not save direct.json")
    }

    fn save_logged(&self) {
        if let Err(e) = self.save() {
            tracing::warn!("{e:#}");
        }
    }
}

impl Shared {
    /// Writes the list on a thread of its own: a flush waits for the disk, and a slow one must not
    /// hold the engine up. Whoever writes takes the list as it is then, so the last one is right.
    fn save_directs(self: &Arc<Self>) -> JoinHandle<()> {
        let sh = self.clone();
        tokio::task::spawn_blocking(move || sh.directs.save_logged())
    }
}

/// How a try to get the file ended, when it did not get it.
struct Failed {
    why: String,
    /// Asking again may help.
    again: bool,
    /// How long the server asks to wait.
    wait: Option<Duration>,
}

impl Failed {
    fn for_good(why: impl Into<String>) -> Self {
        Self { why: why.into(), again: false, wait: None }
    }

    fn of(e: &anyhow::Error) -> Self {
        Self { why: sanitize(&format!("{e:#}")), again: true, wait: None }
    }

    /// The disk did not take it: asking the server again would not help.
    fn on_disk(folder: &Path, e: &std::io::Error) -> Self {
        Self::for_good(match e.kind() {
            std::io::ErrorKind::StorageFull => format!("Not enough space on the disk for the file: {}", folder.display()),
            _ => format!("Could not write to {}: {e}", folder.display()),
        })
    }
}

enum Got {
    Whole,
    /// Paused, removed, or the session or the program stops.
    Stopped,
}

/// Sees that nothing between here and the server changes the bytes.
fn plain_headers() -> HeaderMap {
    HeaderMap::from_iter([(header::ACCEPT_ENCODING, HeaderValue::from_static("identity"))])
}

/// The link as it is asked for: what is after `#` is for browsers.
fn without_fragment(url: &str) -> anyhow::Result<url::Url> {
    let mut url = url::Url::parse(url.trim()).context("invalid URL")?;
    url.set_fragment(None);
    Ok(url)
}

impl Engine {
    /// `preview_for` for somebody at the window: a link to a file that is no torrent is one to
    /// download as it is (`Preview::direct`). Rules, scripts and the Web API keep `preview_for`.
    pub fn preview_any(&self, kind: Kind, source: Source, air_folder: Option<PathBuf>) -> Answer<Preview> {
        self.run(|sh| async move {
            match sh.link_to_a_file(kind, &source).await? {
                Some(looked) => Ok(sh.preview_direct(&looked)),
                None => sh.preview(kind, source, air_folder).await,
            }
        })
    }

    /// `add_request`, or a direct download when that is what the link gives.
    pub fn add_any(&self, req: AddRequest) -> Answer<String> {
        self.run(|sh| async move {
            match sh.link_to_a_file(req.kind, &req.source).await? {
                Some(looked) => sh.add_direct(req, looked).await,
                None => Ok(sh.add_request(req).await?.0),
            }
        })
    }
}

// ---- looking at a link ---------------------------------------------------------------------------

impl Shared {
    /// What an http(s) link for Intake gives, when that is a file and no .torrent.
    async fn link_to_a_file(&self, kind: Kind, source: &Source) -> anyhow::Result<Option<Looked>> {
        let link = match source {
            Source::Url(l) | Source::Magnet(l) => l.clone(),
            Source::File(p) => p.to_string_lossy().into_owned(),
        };
        if kind != Kind::Intake || link_scheme(&link)? != LinkScheme::Http {
            return Ok(None);
        }
        let link = link.trim();
        if self.fetched(Kind::Intake, link).is_some() {
            return Ok(None);
        }
        let fresh = |l: &&Looked| l.url == link && l.at.elapsed() < FETCHED_URL_LIFE;
        if let Some(looked) = self.directs.looked.lock().iter().find(fresh) {
            return Ok(Some(looked.clone()));
        }
        let session = self.require_session(Kind::Intake)?;
        let token = session.cancellation_token().clone();
        tokio::select! {
            biased;
            _ = token.cancelled() => bail!(network_unavailable(Kind::Intake)),
            looked = tokio::time::timeout(SILENCE, self.ask_link(&session, link)) =>
                looked.context("The server did not answer within 60 seconds")?,
        }
    }

    /// Asks once: a .torrent is read whole and kept for the preview and the add, so a link that
    /// works one time works for it as before.
    async fn ask_link(&self, session: &Session, link: &str) -> anyhow::Result<Option<Looked>> {
        let mut answer = self.open_link(session, link, plain_headers()).await
            .map_err(|e| anyhow!("Could not open the link: {}", sanitize(&format!("{e:#}"))))?;
        if !(200..300).contains(&answer.status) {
            bail!("{}", direct::refusal(answer.status).0);
        }
        let said = Said::of(answer.status, &answer.headers, &answer.url);
        let mut start = Vec::new();
        while start.len() < 2 && let Some(chunk) = answer.chunk().await? {
            start.extend_from_slice(&chunk);
        }
        if direct::looks_like_torrent(&start) {
            while let Some(chunk) = answer.chunk().await? {
                ensure!(
                    start.len() + chunk.len() <= MAX_TORRENT_DOWNLOAD,
                    "the file is larger than {MAX_TORRENT_DOWNLOAD} bytes"
                );
                start.extend_from_slice(&chunk);
            }
            self.keep_fetched(Kind::Intake, link, start.into())?;
            return Ok(None);
        }
        // An address that says .torrent and gives something else is a tracker's page or its
        // "you have no right" in plain text, never what was asked for.
        let torrent_asked = without_fragment(link)?.path().to_ascii_lowercase().ends_with(".torrent");
        ensure!(!said.page && !direct::looks_like_page(&start) && !torrent_asked, NOT_A_TORRENT);
        let looked = Looked { url: link.to_owned(), said, at: Instant::now() };
        let mut kept = self.directs.looked.lock();
        kept.retain(|l| l.url != link);
        kept.push_front(looked.clone());
        kept.truncate(32);
        Ok(Some(looked))
    }

    /// One GET, on the way a .torrent link goes (`load_url`).
    async fn open_link(&self, session: &Session, link: &str, headers: HeaderMap) -> anyhow::Result<HttpAnswer> {
        let url = without_fragment(link)?;
        // A server on this computer is asked past the proxies, unless an adapter is chosen.
        if is_loopback_url(link) && self.store.lock().settings.intake_adapter.is_none() {
            let local = |u: &url::Url| is_loopback_url(u.as_str());
            let answer = librqbit::get_local(url, headers.clone(), local).await?;
            let away = (300..400).contains(&answer.status)
                .then(|| answer.headers.get(header::LOCATION)?.to_str().ok())
                .flatten();
            return match away {
                Some(next) => session.http_get(answer.url.join(next)?, headers, REDIRECTS).await,
                None => Ok(answer),
            };
        }
        session.http_get(url, headers, REDIRECTS).await
    }

    fn preview_direct(&self, looked: &Looked) -> Preview {
        let here = self.directs.list.lock().iter().find(|d| d.url == looked.url).map(|d| d.id.clone());
        let Said { name, total, resumes, .. } = looked.said.clone();
        Preview {
            already: here.is_some().then_some(Kind::Intake),
            info_hash: here.unwrap_or_else(|| direct::id_of(&looked.url)),
            total_bytes: total.unwrap_or(0),
            private: false,
            tracker_hosts: Vec::new(),
            files: vec![PreviewFile { index: 0, path: vec![name.clone()], length: total.unwrap_or(0) }],
            name,
            multi_file: false,
            air: None,
            select_only: None,
            info_hash_v2: None,
            direct: Some(DirectLook {
                host: direct::host(&looked.url),
                size_known: total.is_some(),
                resumes,
            }),
        }
    }
}

// ---- the list ------------------------------------------------------------------------------------

impl Shared {
    async fn add_direct(self: &Arc<Self>, req: AddRequest, looked: Looked) -> anyhow::Result<String> {
        ensure!(!self.shutdown.is_cancelled(), "Engine stopped");
        ensure!(!req.folder.as_os_str().is_empty(), "Choose a folder for the download");
        let given = req.opts.renames.get(&0).and_then(|path| path.last());
        let name = match given {
            Some(name) => {
                ensure!(direct::clean_name(name) == *name, "\"{name}\" cannot be a file's name");
                name.clone()
            }
            None => looked.said.name.clone(),
        };
        let (ending, category) = {
            let store = self.store.lock();
            let known = |c: &String| store.settings.categories.iter().any(|k| k.name == *c);
            (store.settings.incomplete_suffix.clone(), req.opts.category.filter(known))
        };
        let folder = req.folder;
        let seen = folder.clone();
        let there: HashSet<String> = tokio::task::spawn_blocking(move || {
            let names = std::fs::read_dir(&seen).into_iter().flatten().flatten();
            names.map(|e| e.file_name().to_string_lossy().to_lowercase()).collect()
        })
        .await?;
        let (id, held) = {
            let mut list = self.directs.list.lock();
            ensure!(!list.iter().any(|d| d.url == looked.url), "This download is already in the list");
            let ours: HashSet<String> = (list.iter())
                .filter(|d| d.folder == folder)
                .map(|d| d.name.to_lowercase())
                .collect();
            // Nothing on the disk is ever written over.
            let name = direct::free_name(&name, |n| {
                let part = format!("{n}{ending}").to_lowercase();
                let n = n.to_lowercase();
                there.contains(&n) || there.contains(&part) || ours.contains(&n)
            });
            let mut id = direct::id_of(&looked.url);
            while list.iter().any(|d| d.id == id) {
                id = direct::id_of(&id);
            }
            let fresh = Direct {
                id: id.clone(),
                url: looked.url,
                name,
                folder,
                ending,
                added_unix: unix_now(),
                finished_unix: None,
                total: looked.said.total,
                have: 0,
                fetched: 0,
                etag: None,
                modified: None,
                resumes: looked.said.resumes,
                paused: req.start_paused.then_some(PauseReason::Manual),
                paused_with_all: false,
                forced: false,
                category,
                tags: Vec::new(),
                display_name: None,
                error: None,
            };
            // Not begun by a tick before it is saved and told: it could be done before it was added.
            let held = self.directs.hold(&id);
            if req.opts.add_to_top == Some(true) { list.insert(0, fresh) } else { list.push(fresh) }
            (id, held)
        };
        let sh = self.clone();
        if let Err(e) = tokio::task::spawn_blocking(move || sh.directs.save()).await? {
            self.directs.list.lock().retain(|d| d.id != id);
            return Err(e);
        }
        self.direct_event(EventKind::Added, &id, "Download added");
        drop(held);
        self.run_directs();
        self.publish();
        Ok(id)
    }

    fn direct_event(&self, kind: EventKind, id: &str, text: &str) {
        if let Some(d) = self.directs.get(id) {
            self.telemetry.lock().record_direct_event(kind, id, d.shown_name(), text);
        }
    }

    /// Of `hashes`, the direct downloads and the rest.
    pub(super) fn split_directs(&self, hashes: Vec<String>) -> (Vec<String>, Vec<String>) {
        hashes.into_iter().partition(|h| self.directs.has(h))
    }

    /// Pauses or starts them. `all`: with "Pause all" and "Resume all".
    pub(super) fn pause_directs(self: &Arc<Self>, ids: &[String], paused: bool, all: bool) -> Batch {
        let mut batch = Batch::default();
        {
            let mut list = self.directs.list.lock();
            // "Resume all" undoes "Pause all": what was paused by itself before it waits on.
            let together = all && !paused && list.iter().any(|d| d.paused_with_all);
            for d in list.iter_mut().filter(|d| ids.contains(&d.id) && d.finished_unix.is_none()) {
                if paused {
                    if d.paused == Some(PauseReason::Manual) || all && d.error.is_some() {
                        continue;
                    }
                    (d.paused, d.paused_with_all, d.forced) = (Some(PauseReason::Manual), all, false);
                } else {
                    if together && !d.paused_with_all {
                        batch.own_pause.push(d.id.clone());
                        continue;
                    }
                    if d.runs() || all && d.paused.is_none() {
                        continue;
                    }
                    (d.paused, d.paused_with_all, d.error) = (None, false, None);
                }
                batch.done.push(d.id.clone());
            }
        }
        self.directs_changed(!batch.done.is_empty());
        batch
    }

    pub(super) fn direct_ids(&self) -> Vec<String> {
        self.directs.list.lock().iter().map(|d| d.id.clone()).collect()
    }

    fn directs_changed(self: &Arc<Self>, changed: bool) {
        if changed {
            self.save_directs();
            self.run_directs();
            self.publish();
        }
    }

    /// The disk guard's pause and its end; true when it was taken.
    pub(super) fn guard_direct(self: &Arc<Self>, id: &str, folder: &Path, paused: bool) -> bool {
        let guard = Some(PauseReason::DiskGuard);
        let done = self.directs.edit(id, |d| {
            let fits = d.folder == folder && d.finished_unix.is_none();
            let was = if paused { None } else { guard };
            let takes = fits && d.paused == was && !(paused && d.error.is_some());
            if takes {
                d.paused = if paused { guard } else { None };
            }
            takes
        }) == Some(true);
        self.directs_changed(done);
        done
    }

    /// "Start now": it takes no place among the others.
    pub(super) fn force_direct(self: &Arc<Self>, id: &str, forced: bool) {
        let done = self.directs.edit(id, |d| {
            d.forced = forced;
            if forced {
                (d.paused, d.paused_with_all, d.error) = (None, false, None);
            }
        });
        self.directs_changed(done.is_some());
    }

    /// From its first byte again: its file is gone, or not wanted as it is.
    pub(super) async fn direct_again(self: &Arc<Self>, id: &str) -> anyhow::Result<()> {
        let held = self.directs.hold(id);
        self.stop_direct(id).await;
        let old = self.directs.get(id).context("Torrent not found in the list")?;
        let file = old.file();
        ensure!(
            old.finished_unix.is_none() || !tokio::fs::try_exists(&file).await?,
            "The file is there already: {}",
            file.display()
        );
        self.directs.edit(id, |d| {
            d.start_over();
            (d.finished_unix, d.paused, d.paused_with_all, d.error) = (None, None, false, None);
        });
        drop(held);
        self.directs_changed(true);
        Ok(())
    }

    pub(super) fn set_direct_meta(self: &Arc<Self>, edits: Vec<TorrentMeta>) -> Batch {
        let categories: HashSet<String> = {
            let store = self.store.lock();
            store.settings.categories.iter().map(|c| c.name.clone()).collect()
        };
        let own = |text: Option<String>| text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        let mut batch = Batch::default();
        for edit in edits {
            let category = own(edit.category);
            if let Some(c) = category.as_ref().filter(|c| !categories.contains(*c)) {
                batch.fail(&edit.hash, &anyhow!("There is no category \"{c}\""));
                continue;
            }
            self.directs.edit(&edit.hash, |d| {
                d.display_name = own(edit.name).filter(|n| *n != d.name);
                d.category = category;
                d.tags = edit.tags;
            });
            batch.done.push(edit.hash);
        }
        self.directs_changed(!batch.done.is_empty());
        batch
    }

    /// The categories changed: `of` says from its id and its category what the new one is.
    pub(super) fn refile_directs(self: &Arc<Self>, of: impl Fn(&str, Option<String>) -> Option<String>) {
        let mut changed = false;
        for d in self.directs.list.lock().iter_mut() {
            let new = of(&d.id, d.category.clone());
            changed |= new != d.category;
            d.category = new;
        }
        self.directs_changed(changed);
    }

    /// Takes them off the list. `attended`: somebody is at this computer (`Engine::remove_many`).
    pub(super) async fn remove_directs(
        self: &Arc<Self>,
        ids: Vec<String>,
        delete_files: bool,
        attended: bool,
    ) -> Batch {
        let mode = self.store.lock().settings.adding.remove_mode;
        let mut batch = Batch::default();
        for id in ids {
            let Some(d) = self.directs.get(&id) else { continue };
            // A program removed in the background never asks: the drive must have a bin.
            if delete_files && mode == crate::adding::RemoveMode::RecycleBin
                && let Err(e) = crate::adding::ensure_recycle_bin(&d.folder)
            {
                batch.fail(&id, &e);
                continue;
            }
            let _held = self.directs.hold(&id);
            self.stop_direct(&id).await;
            self.direct_event(EventKind::Removed, &id, "Download removed");
            let gone = {
                let mut list = self.directs.list.lock();
                list.iter().position(|d| d.id == id).map(|at| (at, list.remove(at)))
            };
            let Some((at, d)) = gone else { continue };
            batch.done.push(id.clone());
            if delete_files {
                let kept = tokio::task::spawn_blocking(move || {
                    let file = if d.finished_unix.is_some() { d.file() } else { d.part() };
                    let files: Vec<PathBuf> = [file].into_iter().filter(|f| f.is_file()).collect();
                    match mode {
                        _ if files.is_empty() => Vec::new(),
                        crate::adding::RemoveMode::RecycleBin => crate::adding::recycle(&files, attended),
                        crate::adding::RemoveMode::Delete => crate::adding::delete(&files),
                    }
                });
                if let Ok(Some(k)) = kept.await.map(|k| k.into_iter().next()) {
                    let text = format!("Removed from the list, but {} stays: {}", k.path.display(), k.why);
                    batch.left.push((id, text));
                }
            } else if attended {
                self.directs.kept.lock().push((at, d, Instant::now()));
            }
        }
        self.directs_changed(!batch.done.is_empty());
        batch
    }

    /// Puts back what was removed a moment ago, each to its place; the rest of `hashes` is
    /// somebody else's.
    pub(super) fn bring_directs_back(self: &Arc<Self>, hashes: Vec<String>) -> (Vec<String>, Vec<String>) {
        let mut back = Vec::new();
        {
            let mut kept = self.directs.kept.lock();
            kept.retain(|(_, _, gone)| gone.elapsed() < undo::KEPT_FOR);
            let mut list = self.directs.list.lock();
            // The last to go is the first to come: the places are those of that moment.
            while let Some(i) = kept.iter().rposition(|(_, d, _)| hashes.contains(&d.id)) {
                let (at, d, _) = kept.remove(i);
                if list.iter().any(|other| other.id == d.id) {
                    continue;
                }
                back.push(d.id.clone());
                let at = at.min(list.len());
                list.insert(at, d);
            }
        }
        if !back.is_empty() {
            self.telemetry.lock().hide_removals(&back);
        }
        self.directs_changed(!back.is_empty());
        let rest = hashes.into_iter().filter(|h| !back.contains(h)).collect();
        (back, rest)
    }

    pub(super) fn direct_link(&self, id: &str) -> Option<String> {
        self.directs.get(id).map(|d| d.url)
    }

    pub(super) fn direct_file(&self, id: &str) -> Option<PathBuf> {
        self.directs.get(id).map(|d| d.file())
    }

    pub(super) fn direct_files(&self, id: &str) -> Option<Vec<FileRow>> {
        let d = self.directs.get(id)?;
        let have = self.directs.live.lock().get(id).map_or(d.have, |l| l.now.have.load(Ordering::Relaxed));
        Some(vec![FileRow {
            index: 0,
            path: vec![if d.finished_unix.is_some() { d.name } else { format!("{}{}", d.name, d.ending) }],
            length: d.total.unwrap_or(have),
            have_bytes: have,
            included: true,
            priority: FilePriority::Normal,
            folder: None,
            check: None,
            deleted: false,
            found: None,
        }])
    }

    pub(super) fn direct_rows(&self, up: bool, session_paused: bool) -> Vec<TorrentRow> {
        // In the order `run_directs` takes them.
        let live = self.directs.live.lock();
        let list = self.directs.list.lock();
        let row = |d: &Direct| {
            let running = live.get(&d.id).filter(|l| d.runs() && !l.stop.is_cancelled());
            let have = running.map_or(d.have, |l| l.now.have.load(Ordering::Relaxed));
            let paused = d.paused.or(session_paused.then_some(PauseReason::Session));
            let (state, reason) = match () {
                _ if d.finished_unix.is_some() => (SeedState::Done, None),
                _ if d.error.is_some() => (SeedState::Error, None),
                _ if paused.is_some() => (SeedState::Paused, paused),
                _ if !up => (SeedState::WaitingNetwork, None),
                _ if running.is_some() => (SeedState::Downloading, None),
                _ => (SeedState::Queued, Some(PauseReason::Queue)),
            };
            let retry = running.and_then(|l| l.now.retry.lock().clone()).map(|(at, tries, why)| DirectRetry {
                in_secs: at.saturating_duration_since(Instant::now()).as_secs(),
                tries,
                why,
            });
            let speed = running.filter(|_| retry.is_none()).map_or(0, |l| l.now.speed.bps());
            let left = d.total.map(|t| t.saturating_sub(have));
            let record = TorrentRecord {
                info_hash: d.id.clone(),
                name: d.shown_name().to_owned(),
                original_name: d.name.clone(),
                display_name: d.display_name.clone(),
                category: d.category.clone(),
                tags: d.tags.clone(),
                folder: d.folder.clone(),
                ..TorrentRecord::default()
            };
            TorrentRow {
                record: Arc::new(record),
                kind: Kind::Intake,
                state,
                forced: d.forced,
                total_bytes: d.total.unwrap_or(0),
                selected_bytes: d.total.unwrap_or(0),
                progress_bytes: have,
                downloaded_bytes: d.fetched,
                down_speed_bps: speed,
                eta_secs: left.filter(|_| speed > 0).map(|l| l.div_ceil(speed)),
                error: d.error.clone(),
                added_unix: d.added_unix,
                finished: d.finished_unix.is_some(),
                finished_unix: d.finished_unix,
                pause_reason: reason,
                paused_with_all: d.paused_with_all,
                direct: Some(DirectRow {
                    host: d.host(),
                    size_known: d.total.is_some(),
                    resumes: d.resumes,
                    retry,
                }),
                ..TorrentRow::default()
            }
        };
        list.iter().map(row).collect()
    }
}

// ---- downloading ---------------------------------------------------------------------------------

impl Shared {
    /// Starts those that may run and stops the others; counts what came since the last look. On
    /// every tick and after every change.
    pub(super) fn run_directs(self: &Arc<Self>) {
        let session = self.session(Kind::Intake).filter(|s| !s.cancellation_token().is_cancelled());
        let (places, held) = {
            let store = self.store.lock();
            (store.settings.max_active_downloads, store.paused_sessions.contains(&Kind::Intake))
        };
        let mut live = self.directs.live.lock();
        let go = match &session {
            Some(_) if !held && !self.shutdown.is_cancelled() => {
                let mut go = direct::wanted(&self.directs.list.lock(), places);
                let held = self.directs.held.lock();
                go.retain(|id| !held.contains(id));
                go
            }
            _ => Vec::new(),
        };
        let mut came = Vec::new();
        live.retain(|id, l| {
            l.now.look();
            let fresh = l.now.fresh.swap(0, Ordering::Relaxed);
            if fresh > 0 {
                came.push((id.clone(), fresh));
            }
            if !go.contains(id) {
                l.stop.cancel();
            }
            !l.task.is_finished()
        });
        if let Some(session) = session {
            for id in go {
                // One that still ends its last turn starts again on the next tick.
                if live.contains_key(&id) {
                    continue;
                }
                let now = Arc::new(Now::default());
                let have = self.directs.get(&id).map_or(0, |d| d.have);
                now.have.store(have, Ordering::Relaxed);
                let stop = self.shutdown.child_token();
                let task = tokio::spawn({
                    let (sh, id, now, stop) = (self.clone(), id.clone(), now.clone(), stop.clone());
                    let session = session.clone();
                    async move { sh.fetch_direct(&id, &now, &session, &stop).await }
                });
                live.insert(id, Live { stop, now, task });
            }
        }
        drop(live);
        for (id, bytes) in came {
            if let Some(name) = self.directs.edit(&id, |d| {
                d.fetched = d.fetched.saturating_add(bytes);
                d.shown_name().to_owned()
            }) {
                self.telemetry.lock().count_direct(&id, &name, bytes);
            }
        }
    }

    /// Ends the task of one and waits until it has let go of its file.
    async fn stop_direct(&self, id: &str) {
        let live = self.directs.live.lock().remove(id);
        if let Some(live) = live {
            live.stop.cancel();
            let _ = live.task.await;
        }
    }

    /// Before the program ends: every file flushed, every size saved.
    pub(super) async fn finish_directs(&self) {
        let live: Vec<Live> = self.directs.live.lock().drain().map(|(_, l)| l).collect();
        for l in &live {
            l.stop.cancel();
        }
        for l in live {
            let _ = l.task.await;
        }
        self.directs.save_logged();
    }

    /// One download from here to its end, a pause or an error; what fails for a while is asked
    /// again by itself.
    async fn fetch_direct(self: &Arc<Self>, id: &str, now: &Now, session: &Arc<Session>, stop: &CancellationToken) {
        let mut tries = 0;
        loop {
            let before = now.have.load(Ordering::Relaxed);
            let failed = match self.try_direct(id, now, session, stop).await {
                Ok(Got::Stopped) => return,
                Ok(Got::Whole) => match self.finish_direct(id).await {
                    Ok(()) => return,
                    Err(e) => Failed::for_good(sanitize(&format!("{e:#}"))),
                },
                Err(failed) => failed,
            };
            // Something came: the server works, and the count begins again.
            tries = if now.have.load(Ordering::Relaxed) > before { 1 } else { tries + 1 };
            if !failed.again || tries >= direct::MOST_TRIES {
                tracing::warn!("Direct download from {}: {}", self.directs.get(id).map(|d| d.host()).unwrap_or_default(), failed.why);
                self.directs.edit(id, |d| d.error = Some(failed.why.clone()));
                let _ = self.save_directs().await;
                self.direct_event(EventKind::TorrentError, id, &failed.why);
                self.publish();
                return;
            }
            let wait = direct::wait_after(tries, failed.wait);
            tracing::debug!("Direct download stopped at byte {}: {}. Asked again in {wait:?}", now.have.load(Ordering::Relaxed), failed.why);
            *now.retry.lock() = Some((Instant::now() + wait, tries, failed.why));
            tokio::select! {
                _ = stop.cancelled() => return,
                _ = session.cancellation_token().cancelled() => return,
                _ = tokio::time::sleep(wait) => {}
            }
            *now.retry.lock() = None;
        }
    }

    /// Asks for what is missing and writes it down.
    async fn try_direct(self: &Arc<Self>, id: &str, now: &Now, session: &Arc<Session>, stop: &CancellationToken) -> Result<Got, Failed> {
        let gone = session.cancellation_token().clone();
        let Some(mut d) = self.directs.get(id) else { return Ok(Got::Stopped) };
        let part = d.part();
        let on_disk = |e: std::io::Error| Failed::on_disk(&d.folder, &e);
        tokio::fs::create_dir_all(&d.folder).await.map_err(on_disk)?;
        // Never more than was flushed, and never more than is there.
        let there = tokio::fs::metadata(&part).await.map_or(0, |m| m.len());
        let mut have = if there >= d.have { d.have } else { 0 };
        let mut ranged = true;
        let (mut answer, said) = loop {
            let mut headers = plain_headers();
            if ranged {
                // Asked from the first byte too: the answer says whether it can go on later.
                headers.insert(header::RANGE, HeaderValue::from_str(&format!("bytes={have}-")).expect("digits"));
                // Another file under the same address comes whole then, not its rest.
                let same = d.etag.as_deref().or(d.modified.as_deref()).filter(|_| have > 0);
                if let Some(v) = same.and_then(|s| HeaderValue::from_str(s).ok()) {
                    headers.insert(header::IF_RANGE, v);
                }
            }
            let asked = tokio::time::timeout(SILENCE, self.open_link(session, &d.url, headers));
            let answer = tokio::select! {
                biased;
                _ = stop.cancelled() => return Ok(Got::Stopped),
                _ = gone.cancelled() => return Ok(Got::Stopped),
                a = asked => a
                    .map_err(|_| Failed::of(&anyhow!("The server did not answer within 60 seconds")))?
                    .map_err(|e| Failed::of(&e))?,
            };
            let said = Said::of(answer.status, &answer.headers, &answer.url);
            tracing::debug!("Direct download from {}: asked from byte {have}, HTTP {}", d.host(), answer.status);
            match answer.status {
                206 if direct::range_of(&answer.headers).is_some_and(|(from, _)| from == have)
                    && (have == 0 || said.total.is_none() || d.total.is_none() || said.total == d.total) => {
                    break (answer, said);
                }
                200 => {
                    have = 0;
                    break (answer, said);
                }
                // Not the part that was asked for, or none is left to give: whole, then.
                206 | 416 if ranged => {
                    if answer.status == 416 && have > 0 && d.total == Some(have) {
                        return Ok(Got::Whole);
                    }
                    have = 0;
                    ranged = false;
                }
                status => {
                    let (why, again) = direct::refusal(status);
                    let wait = answer.headers.get(header::RETRY_AFTER);
                    let wait = wait.and_then(|v| v.to_str().ok()?.trim().parse().ok()).map(Duration::from_secs);
                    return Err(Failed { why, again, wait });
                }
            }
        };
        if said.page {
            return Err(Failed::for_good(direct::PAGE_NOW));
        }
        (d.total, d.resumes, d.have) = (said.total, said.resumes, have);
        (d.etag, d.modified) = (said.etag, said.modified);
        self.directs.edit(id, |s| {
            (s.total, s.resumes, s.have) = (d.total, d.resumes, d.have);
            (s.etag, s.modified) = (d.etag.clone(), d.modified.clone());
        });
        now.start(have, d.total);
        let _ = self.save_directs().await;

        let mut open = tokio::fs::OpenOptions::new();
        let mut file = open.create(true).write(true).truncate(false).open(&part).await.map_err(on_disk)?;
        file.set_len(have).await.map_err(on_disk)?;
        file.seek(std::io::SeekFrom::Start(have)).await.map_err(on_disk)?;
        let mut file = tokio::io::BufWriter::with_capacity(1 << 20, file);
        let mut flushed = Instant::now();
        let end = loop {
            let chunk = tokio::select! {
                biased;
                _ = stop.cancelled() => break Ok(Got::Stopped),
                _ = gone.cancelled() => break Ok(Got::Stopped),
                c = tokio::time::timeout(SILENCE, answer.chunk()) => match c {
                    Ok(Ok(chunk)) => chunk,
                    Ok(Err(e)) => break Err(Failed::of(&e.context("The connection broke"))),
                    Err(_) => break Err(Failed::of(&anyhow!("The server sent nothing for 60 seconds"))),
                },
            };
            let Some(chunk) = chunk else {
                break match d.total {
                    Some(total) if have < total => {
                        Err(Failed::of(&anyhow!("The connection ended before the file did")))
                    }
                    _ => Ok(Got::Whole),
                };
            };
            let Some(size) = u32::try_from(chunk.len()).ok().and_then(NonZeroU32::new) else { continue };
            // The limit is one for all that Intake downloads; a slow reader slows the server.
            tokio::select! {
                biased;
                _ = stop.cancelled() => break Ok(Got::Stopped),
                _ = gone.cancelled() => break Ok(Got::Stopped),
                _ = session.ratelimits.prepare_for_download(size) => {}
            }
            if let Err(e) = file.write_all(&chunk).await {
                break Err(on_disk(e));
            }
            have += u64::from(size.get());
            now.have.store(have, Ordering::Relaxed);
            now.fresh.fetch_add(u64::from(size.get()), Ordering::Relaxed);
            if flushed.elapsed() >= FLUSH_EVERY {
                if let Err(e) = self.keep_direct(id, &mut file, have).await {
                    break Err(on_disk(e));
                }
                flushed = Instant::now();
            }
        };
        // Whatever ended it: what came is kept.
        match self.keep_direct(id, &mut file, have).await {
            Err(e) if end.is_ok() => Err(on_disk(e)),
            _ => end,
        }
    }

    /// Flushes the file, then saves how much of it is there.
    async fn keep_direct(self: &Arc<Self>, id: &str, file: &mut tokio::io::BufWriter<tokio::fs::File>, have: u64) -> std::io::Result<()> {
        file.flush().await?;
        file.get_ref().sync_data().await?;
        self.directs.edit(id, |d| d.have = have);
        let _ = self.save_directs().await;
        Ok(())
    }

    /// The whole file is here: it gets its name.
    async fn finish_direct(self: &Arc<Self>, id: &str) -> anyhow::Result<()> {
        let Some(d) = self.directs.get(id) else { return Ok(()) };
        let marked = self.store.lock().settings.behaviour.mark_of_the_web;
        let name = tokio::task::spawn_blocking(move || {
            // Somebody else's file may have taken the name meanwhile: it is not written over.
            let name = direct::free_name(&d.name, |n| d.folder.join(n).exists());
            let file = d.folder.join(&name);
            std::fs::rename(d.part(), &file)
                .with_context(|| format!("Could not give the file its name in {}", d.folder.display()))?;
            if marked && let Err(e) = crate::behaviour::mark_of_the_web(&file, None) {
                tracing::debug!("No Mark-of-the-Web on {}: {e}", file.display());
            }
            anyhow::Ok(name)
        })
        .await??;
        self.directs.edit(id, |d| {
            d.name = name;
            d.finished_unix = Some(unix_now());
            d.total = Some(d.have);
            (d.paused, d.forced) = (None, false);
        });
        let _ = self.save_directs().await;
        self.direct_event(EventKind::DownloadDone, id, "Download complete");
        self.run_directs();
        self.publish();
        Ok(())
    }
}

impl Engine {
    /// Where the file of a direct download (issue #46) lies, or will once it is whole; None: a
    /// torrent, or nothing of the list.
    pub fn direct_file(&self, id: &str) -> Option<PathBuf> {
        self.shared.direct_file(id)
    }
}
