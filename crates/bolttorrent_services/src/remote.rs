//! A qBittorrent on another computer (issue #16): a server, a NAS or a seedbox, driven through its
//! WebAPI v2 (qBittorrent 4.1 and later, or another BoltTorrent with its Web UI on). The window
//! shows it on a page of its own: its torrents never mix with this computer's list, and nothing
//! here touches the local engine.
//!
//! * **The network.** Requests go the way of BoltTorrent's own web requests (`route`): the regular
//!   network, straight or through the proxy of the settings, never Air's adapter. Air belongs to
//!   this computer; the remote server seeds however it is set up there.
//! * **HTTPS** is always checked (`cert`): by the system, or against the one certificate the
//!   person agreed to. Redirects are not followed, so the password never goes to an address the
//!   person did not type.
//! * **The password or API key** goes only to the typed address. It stays in memory while the
//!   session lasts (to sign in again when the server forgets the session) and is wiped when it
//!   ends. «Remember» keeps it encrypted (`profiles`); an address with `user:password@` is
//!   refused. Error texts and logs never carry it.
//! * **The list** (`session`) is qBittorrent's `sync/maindata` with its `rid`: after the first
//!   answer only what changed comes over. Nothing asks by itself: the window calls `refresh`
//!   while its page is open.
//!
//! Every call names the server it is for, so a late answer of one never shows as another's.

mod cert;
mod profiles;
#[cfg(not(target_family = "wasm"))]
mod session;
mod types;

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use parking_lot::Mutex;

pub use cert::{CertTrouble, RemoteCert};
#[cfg(not(target_family = "wasm"))]
use profiles::Profiles;
pub use profiles::{CarriedSecret, CarriedServer, RemotesCarried};
#[cfg(not(target_family = "wasm"))]
use session::Session;
pub use types::*;

#[cfg(not(target_family = "wasm"))]
use crate::route::Route;

/// The biggest .torrent file sent to the server (qBittorrent's own limit is 100 MiB, but a real
/// one is a few MiB at most).
const MAX_TORRENT: u64 = 32 * 1024 * 1024;

/// The address as the server is called: http(s), no user name or password, no query, ending in
/// `/` so that `api/v2/…` goes under its path (a server behind a reverse proxy at `/qbt/`). An
/// address without a scheme is taken as http://, as qBittorrent's Web UI comes out of the box.
pub fn normalize_url(text: &str) -> Result<url::Url> {
    let text = text.trim();
    if text.is_empty() {
        return Err(RemoteFault::BadUrl);
    }
    let with_scheme = if text.contains("://") {
        text.to_owned()
    } else {
        format!("http://{text}")
    };
    let mut url = url::Url::parse(&with_scheme).map_err(|_| RemoteFault::BadUrl)?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(RemoteFault::BadUrl);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(RemoteFault::CredentialsInUrl);
    }
    url.set_query(None);
    url.set_fragment(None);
    // The Web UI's page itself, pasted from the browser's address bar.
    let mut path = url.path().to_owned();
    for page in ["index.html", "login.html", "api/v2/", "api/v2"] {
        if let Some(rest) = path.strip_suffix(page) {
            path = rest.to_owned();
        }
    }
    if !path.ends_with('/') {
        path.push('/');
    }
    url.set_path(&path);
    Ok(url)
}

/// How a password travels to an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteWay {
    /// HTTPS, or this computer itself.
    Safe,
    /// Plain HTTP inside the home network: whoever listens there can read it.
    PlainLocal,
    /// Plain HTTP over the internet: everybody on the way can read it.
    PlainInternet,
}

/// What to say about an address before a password goes there.
pub fn remote_way(text: &str) -> RemoteWay {
    let Ok(url) = normalize_url(text) else {
        return RemoteWay::Safe;
    };
    if url.scheme() == "https" {
        return RemoteWay::Safe;
    }
    let local = |yes: bool| {
        if yes {
            RemoteWay::PlainLocal
        } else {
            RemoteWay::PlainInternet
        }
    };
    match url.host() {
        Some(url::Host::Ipv4(ip)) if ip.is_loopback() => RemoteWay::Safe,
        Some(url::Host::Ipv4(ip)) => local(ip.is_private() || ip.is_link_local()),
        Some(url::Host::Ipv6(ip)) => match ip.to_ipv4_mapped() {
            Some(v4) if v4.is_loopback() => RemoteWay::Safe,
            Some(v4) => local(v4.is_private() || v4.is_link_local()),
            None if ip.is_loopback() => RemoteWay::Safe,
            None => local(ip.is_unique_local() || ip.is_unicast_link_local()),
        },
        Some(url::Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            if d == "localhost" || d.ends_with(".localhost") {
                return RemoteWay::Safe;
            }
            // Names that exist only at home; a name without a dot is one of the local network.
            let home = [".local", ".lan", ".home", ".home.arpa", ".internal", ".localdomain"];
            local(!d.contains('.') || home.iter().any(|h| d.ends_with(h)))
        }
        None => RemoteWay::Safe,
    }
}

/// A password in memory: never printed, zeroed when dropped.
struct Secret(String);

impl Secret {
    fn new(s: String) -> Self {
        Self(s)
    }

    fn text(&self) -> &str {
        &self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        // SAFETY: zero bytes are valid UTF-8, and the length stays the same.
        unsafe { self.0.as_bytes_mut() }.fill(0);
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("…")
    }
}

/// The remote servers of the window: the saved ones and the open session.
#[cfg(not(target_family = "wasm"))]
pub struct Remote {
    profiles: Profiles,
    route: Route,
    session: Mutex<Option<Arc<Session>>>,
    /// Grows with every try to connect and every goodbye: a try that ends after the next one
    /// began, or after the person gave up, changes nothing.
    tries: AtomicU64,
}

#[cfg(not(target_family = "wasm"))]
impl Remote {
    pub fn new(data_dir: &Path, route: Route) -> Self {
        Self {
            profiles: Profiles::load(data_dir),
            route,
            session: Mutex::new(None),
            tries: AtomicU64::new(0),
        }
    }

    pub fn servers(&self) -> Vec<RemoteServer> {
        self.profiles.all()
    }

    /// The saved servers for a copy of the settings (`backup`, issue #37), without their passwords.
    pub(crate) fn carry_out(&self) -> Vec<CarriedServer> {
        self.profiles.carry_out()
    }

    /// Their passwords and API keys, as they were typed.
    pub(crate) fn secrets_out(&self) -> Vec<CarriedSecret> {
        self.profiles.secrets_out()
    }

    /// What bringing the servers of a copy in would do.
    pub(crate) fn carry_look(&self, list: &[CarriedServer]) -> RemotesCarried {
        self.profiles.carry_look(list)
    }

    /// Adds the servers of a copy that are not here (`Profiles::carry_in`). An open session goes
    /// on with what it signed in with.
    pub(crate) fn carry_in(
        &self,
        list: &[CarriedServer],
        secrets: &[CarriedSecret],
    ) -> Result<RemotesCarried> {
        self.profiles.carry_in(list, secrets)
    }

    /// The server that was open last, if it is still saved.
    pub fn last(&self) -> Option<String> {
        self.profiles.last()
    }

    /// The server of the open session.
    pub fn connected(&self) -> Option<RemoteServer> {
        self.session.lock().as_ref().map(|s| s.server.lock().clone())
    }

    /// Saves a server without connecting to it. When it is the open one, the session goes on as
    /// long as its address and the way in are the same.
    pub fn save(&self, edit: RemoteEdit) -> Result<RemoteServer> {
        let c = profiles::check(edit)?;
        let open = self.open_one(c.edit.id.as_deref());
        // «Remember» ticked later: what the session signed in with is what to keep.
        let same = open.as_ref().filter(|s| same_door(&s.server.lock(), &c));
        let typed = c.edit.secret.as_ref().map(|s| Secret::new(s.clone()));
        let secret = typed
            .as_ref()
            .or_else(|| same.and_then(|s| s.secret.as_ref()));
        let (server, unkept) = self.profiles.save(&c, secret, None)?;
        if let Some(open) = &open {
            if same.is_some() && typed.is_none() {
                *open.server.lock() = server.clone();
            } else {
                self.disconnect();
            }
        }
        match unkept {
            Some(e) => Err(e),
            None => Ok(server),
        }
    }

    /// Forgets a server, its password and its certificate; an open session with it ends.
    pub fn forget(&self, id: &str) -> Result<()> {
        self.profiles.forget(id)?;
        if self.open_one(Some(id)).is_some() {
            self.disconnect();
        }
        Ok(())
    }

    fn open_one(&self, id: Option<&str>) -> Option<Arc<Session>> {
        let s = self.session.lock().clone()?;
        let it = Some(s.server.lock().id.as_str()) == id;
        it.then_some(s)
    }

    /// Signs in and answers the server's first view; then the server is saved (a new one gets
    /// its id), and the session that was open before ends. When it does not work, nothing is
    /// saved and the open session stays. `accept`: the fingerprint of the certificate the
    /// person just agreed to.
    pub async fn connect(
        &self,
        edit: RemoteEdit,
        accept: Option<String>,
    ) -> Result<RemoteConnected> {
        let c = profiles::check(edit)?;
        let this = self.tries.fetch_add(1, Ordering::SeqCst) + 1;
        let secret = self.profiles.secret(&c)?;
        if secret.is_none() && c.edit.auth == RemoteAuth::Key {
            return Err(RemoteFault::NoSecret);
        }
        let pinned = accept.clone().or_else(|| self.profiles.certificate(&c));
        let server = RemoteServer {
            url: c.edit.url.clone(),
            username: c.edit.username.clone(),
            auth: c.edit.auth,
            ..Default::default()
        };
        let s = Session::open(c.url.clone(), server, secret, pinned, &self.route).await?;
        let mut view = match s.refresh().await {
            Ok(v) => v,
            Err(e) => {
                s.sign_out().await;
                return Err(e);
            }
        };
        if self.tries.load(Ordering::SeqCst) != this {
            s.sign_out().await;
            return Err(RemoteFault::NotConnected);
        }
        let (server, unsaved) = match self.profiles.save(&c, s.secret.as_ref(), accept) {
            Ok((server, unkept)) => {
                let marked = self.profiles.opened(&server.id).err();
                (server, unkept.or(marked))
            }
            Err(e) => {
                // It works without the list: only until BoltTorrent closes.
                let mut server = s.server.lock().clone();
                server.id = c.edit.id.clone().unwrap_or_else(|| crate::files::new_id(&c.edit.url));
                server.name = c.edit.name.clone();
                (server, Some(e))
            }
        };
        tracing::info!("Connected to the remote server {} ({})", c.url, s.about());
        view.server = server.clone();
        *s.server.lock() = server;
        let mut open = self.session.lock();
        if self.tries.load(Ordering::SeqCst) != this {
            // Left while the list was being written.
            drop(open);
            s.sign_out().await;
            return Err(RemoteFault::NotConnected);
        }
        let old = open.replace(Arc::new(s));
        drop(open);
        end(old);
        Ok(RemoteConnected { view, unsaved })
    }

    /// A try to connect that is under way ends without a session; the open one stays.
    pub fn give_up(&self) {
        self.tries.fetch_add(1, Ordering::SeqCst);
    }

    /// Signs out and forgets the session and its password; a try to connect that is under way
    /// ends without a session too.
    pub fn disconnect(&self) {
        self.give_up();
        let old = self.session.lock().take();
        end(old);
    }

    /// Runs a call on the session with the server `id`; a session the server refuses for good
    /// is closed.
    async fn with<T>(
        &self,
        id: &str,
        f: impl AsyncFnOnce(&Session) -> Result<T>,
    ) -> Result<T> {
        let s = self.open_one(Some(id)).ok_or(RemoteFault::NotConnected)?;
        let r = f(&s).await;
        let mut open = self.session.lock();
        let still = open.as_ref().is_some_and(|o| Arc::ptr_eq(o, &s));
        if let Err(e) = &r
            && e.ends_session()
            && still
        {
            *open = None;
        }
        if still { r } else { Err(RemoteFault::NotConnected) }
    }

    /// What changed since the last view.
    pub async fn refresh(&self, id: &str) -> Result<RemoteView> {
        self.with(id, async |s| s.refresh().await).await
    }

    pub async fn details(&self, id: &str, hash: &str, tab: RemoteTab) -> Result<RemoteDetails> {
        self.with(id, async |s| s.details(hash, tab).await).await
    }

    pub async fn add(&self, id: &str, mut req: RemoteAdd) -> Result<RemoteAdded> {
        req.links = req
            .links
            .iter()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect();
        let mut files = Vec::new();
        for path in &req.files {
            files.push(read_torrent(path).await?);
        }
        if req.links.is_empty() && files.is_empty() {
            return Err(RemoteFault::NothingAdded);
        }
        self.with(id, async |s| s.add(&req, &files).await).await
    }

    pub async fn act(&self, id: &str, hashes: Vec<String>, act: RemoteAct) -> Result<()> {
        // An empty list never goes out: some of qBittorrent's calls read "all" there.
        if hashes.is_empty() || hashes.iter().any(|h| h.is_empty() || h == "all") {
            return Ok(());
        }
        self.with(id, async |s| s.act(&hashes, &act).await).await
    }

    pub async fn server_act(&self, id: &str, act: RemoteServerAct) -> Result<()> {
        self.with(id, async |s| s.server_act(&act).await).await
    }
}

fn same_door(s: &RemoteServer, c: &profiles::Checked) -> bool {
    s.auth == c.edit.auth && s.username == c.edit.username && s.url == c.edit.url
}

/// Tells the server goodbye in the background, where there is one.
#[cfg(not(target_family = "wasm"))]
fn end(old: Option<Arc<Session>>) {
    if let Some(s) = old
        && let Ok(rt) = tokio::runtime::Handle::try_current()
    {
        rt.spawn(async move { s.sign_out().await });
    }
}

#[cfg(not(target_family = "wasm"))]
async fn read_torrent(path: &Path) -> Result<(String, Vec<u8>)> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file.torrent".to_owned());
    let bad = || RemoteFault::TorrentFile(name.clone());
    let meta = tokio::fs::metadata(path).await.map_err(|_| bad())?;
    if meta.len() > MAX_TORRENT {
        return Err(bad());
    }
    let data = tokio::fs::read(path).await.map_err(|_| bad())?;
    // A bencoded dictionary starts with 'd'.
    if data.first() != Some(&b'd') {
        return Err(bad());
    }
    Ok((name, data))
}

#[cfg(not(target_family = "wasm"))]
impl crate::Services {
    /// The remote qBittorrent servers of the window. Its calls run on the services' runtime.
    pub fn remote(&self) -> &Remote {
        &self.state.remote
    }
}

#[cfg(test)]
mod tests;
