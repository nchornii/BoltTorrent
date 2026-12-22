//! One signed-in server: requests with the session's cookie or the API key, one more sign-in by
//! itself when the server forgot the session, and the list kept up to date with the deltas of
//! `sync/maindata`.
//!
//! A refresh takes the lock of the list; an action does not, so «Stop» never waits for a slow
//! list. Nothing here holds a lock of the window's thread.

use std::{
    collections::{BTreeMap, HashMap},
    io::Read as _,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use parking_lot::Mutex;
use reqwest::{
    Method,
    header::{self, HeaderMap, HeaderValue},
};
use serde::Deserialize;

use super::{
    Secret,
    cert::{self, Seen},
    types::*,
};
use crate::route::Route;

/// The first WebAPI with `torrents/stop` and `torrents/start` (qBittorrent 5.0); older ones have
/// `pause` and `resume`.
pub(super) const STOP_START_API: (u32, u32) = (2, 11);
/// The first WebAPI with tags (qBittorrent 4.2).
const TAGS_API: (u32, u32) = (2, 3);
/// The most of an answer that is read. The whole list of 20 000 torrents is about 40 MiB.
const MAX_ANSWER: usize = 96 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// For everything but what sends files.
const TIMEOUT: Duration = Duration::from_secs(30);
const SEND_TIMEOUT: Duration = Duration::from_secs(300);
/// qBittorrent's "infinity" of a remaining time.
const ETA_INFINITE: u64 = 8_640_000;

#[derive(Default)]
struct Cookies {
    /// Grows with every sign-in: a call that was refused knows whether somebody else signed in
    /// since it was sent.
    signed_in: u64,
    /// `SID`, or `QBT_SID_<port>` of qBittorrent 5.
    jar: BTreeMap<String, String>,
}

/// What the server last said about its list.
#[derive(Default)]
struct Synced {
    rid: i64,
    torrents: HashMap<String, Arc<RemoteTorrent>>,
    categories: BTreeMap<String, RemoteCategory>,
    tags: Vec<String>,
    transfer: RemoteTransfer,
}

pub(super) struct Session {
    pub server: Mutex<RemoteServer>,
    base: url::Url,
    http: reqwest::Client,
    /// The certificate the last handshake refused.
    seen: Seen,
    auth: RemoteAuth,
    username: String,
    /// None: the server lets this computer in without one.
    pub secret: Option<Secret>,
    cookies: Mutex<Cookies>,
    /// One sign-in at a time: many wrong ones in a row get the address banned.
    signing_in: tokio::sync::Mutex<()>,
    version: String,
    api: String,
    can: RemoteCan,
    /// `pause` and `resume` instead of `stop` and `start`.
    legacy: AtomicBool,
    synced: tokio::sync::Mutex<Synced>,
}

struct Answer {
    status: u16,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Answer {
    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).trim().to_owned()
    }

    fn refused(&self) -> RemoteFault {
        RemoteFault::Refused(self.status, short(&self.text()))
    }

    /// A page in HTML: not from the WebAPI, which speaks plain text and JSON.
    fn page(&self) -> bool {
        self.text().starts_with('<')
    }

    fn proxy_login(&self) -> bool {
        self.status == 407 || (self.status == 401 && self.headers.contains_key(header::WWW_AUTHENTICATE))
    }

    fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_slice(&self.body).map_err(|e| {
            tracing::warn!("The remote server's answer could not be read: {e}");
            RemoteFault::BadAnswer
        })
    }
}

/// A short piece of the server's own words for an error (its body is plain text).
pub(super) fn short(text: &str) -> String {
    let t = text.trim();
    if t.starts_with('<') || t.starts_with('{') {
        // an HTML error page or JSON says nothing a person can use here
        return String::new();
    }
    t.chars().filter(|c| !c.is_control()).take(200).collect()
}

/// "2.11.2" → (2, 11).
pub(super) fn api_level(api: &str) -> Option<(u32, u32)> {
    let mut parts = api.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor))
}

/// The first `name=value` of each Set-Cookie header.
pub(super) fn cookies_of(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| {
            let pair = v.split(';').next()?.trim();
            let (name, value) = pair.split_once('=')?;
            let name = name.trim();
            (!name.is_empty()).then(|| (name.to_owned(), value.trim().to_owned()))
        })
        .collect()
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    let mut s = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        s.append_pair(k, v);
    }
    s.finish()
}

/// Words of a transport error, without the address and never with the password (which is only
/// in the body of the sign-in, and the body is never in an error).
fn transport_fault(e: &reqwest::Error, https: bool) -> RemoteFault {
    if e.is_timeout() {
        return RemoteFault::Timeout;
    }
    let mut chain: Vec<String> = Vec::new();
    let mut source = std::error::Error::source(e);
    while let Some(s) = source {
        let text = s.to_string();
        if !chain.contains(&text) {
            chain.push(text);
        }
        source = s.source();
    }
    let words = chain.last().cloned().unwrap_or_default();
    let all = chain.join(" ").to_ascii_lowercase();
    let tls = ["tls", "ssl", "handshake", "certificate", "invalid peer", "corrupt message", "alert"];
    if https && tls.iter().any(|w| all.contains(w)) {
        return RemoteFault::Handshake(words);
    }
    RemoteFault::Unreachable(words)
}

fn client(route: &Route, pinned: Option<String>, seen: Seen) -> Result<reqwest::Client> {
    let tls = cert::config(pinned, seen).map_err(|e| RemoteFault::Handshake(e.to_string()))?;
    let builder = reqwest::Client::builder()
        .user_agent(concat!("BoltTorrent/", env!("CARGO_PKG_VERSION")))
        .tls_backend_preconfigured(tls)
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(TIMEOUT)
        // The password goes to the typed address only.
        .redirect(reqwest::redirect::Policy::none());
    route
        .now()
        .apply(builder)
        .and_then(|b| Ok(b.build()?))
        .map_err(|e| RemoteFault::Unreachable(format!("{e:#}")))
}

impl Session {
    /// Signs in and learns what the server is. `pinned`: the certificate the person agreed to.
    pub async fn open(
        base: url::Url,
        server: RemoteServer,
        secret: Option<Secret>,
        pinned: Option<String>,
        route: &Route,
    ) -> Result<Self> {
        let seen = Seen::default();
        let mut s = Self {
            http: client(route, pinned, seen.clone())?,
            base,
            seen,
            auth: server.auth,
            username: server.username.clone(),
            server: Mutex::new(server),
            secret,
            cookies: Mutex::default(),
            signing_in: tokio::sync::Mutex::default(),
            version: String::new(),
            api: String::new(),
            can: RemoteCan { tags: true },
            legacy: AtomicBool::new(false),
            synced: tokio::sync::Mutex::default(),
        };
        if s.auth == RemoteAuth::Password && s.secret.is_some() {
            s.sign_in().await?;
        }
        s.learn_version().await?;
        Ok(s)
    }

    fn https(&self) -> bool {
        self.base.scheme() == "https"
    }

    fn url(&self, path: &str) -> url::Url {
        self.base.join(path).unwrap_or_else(|_| self.base.clone())
    }

    /// The Referer and Origin of the server's own page: qBittorrent's CSRF check compares them
    /// with its Host.
    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        let mut r = self
            .http
            .request(method, self.url(path))
            .header(header::REFERER, self.base.as_str())
            .header(header::ORIGIN, self.base.origin().ascii_serialization())
            .header(header::ACCEPT_ENCODING, "gzip");
        match (self.auth, &self.secret) {
            (RemoteAuth::Key, Some(key)) => {
                if let Ok(mut v) = HeaderValue::from_str(&format!("Bearer {}", key.text())) {
                    v.set_sensitive(true);
                    r = r.header(header::AUTHORIZATION, v);
                }
            }
            _ => {
                let c = self.cookies.lock();
                if !c.jar.is_empty() {
                    let all: Vec<String> = c.jar.iter().map(|(k, v)| format!("{k}={v}")).collect();
                    if let Ok(mut v) = HeaderValue::from_str(&all.join("; ")) {
                        v.set_sensitive(true);
                        r = r.header(header::COOKIE, v);
                    }
                }
            }
        }
        r
    }

    async fn send(&self, r: reqwest::RequestBuilder) -> Result<Answer> {
        let fault = |e: reqwest::Error| {
            // What the check saw says more than the handshake's error.
            match self.seen.lock().take() {
                Some(c) if !e.is_timeout() => RemoteFault::Certificate(Box::new(c)),
                _ => transport_fault(&e, self.https()),
            }
        };
        let mut resp = r.send().await.map_err(fault)?;
        let status = resp.status();
        if status.is_redirection() {
            let to = resp
                .headers()
                .get(header::LOCATION)
                .and_then(|l| l.to_str().ok())
                .and_then(|l| resp.url().join(l).ok())
                .map(|u| self.moved_to(u))
                .unwrap_or_default();
            return Err(RemoteFault::Redirected(to));
        }
        let headers = resp.headers().clone();
        let mut body = Vec::new();
        while let Some(piece) = resp.chunk().await.map_err(fault)? {
            if body.len() + piece.len() > MAX_ANSWER {
                return Err(RemoteFault::BadAnswer);
            }
            body.extend_from_slice(&piece);
        }
        let gzip = headers
            .get(header::CONTENT_ENCODING)
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"gzip"));
        if gzip {
            let mut plain = Vec::new();
            flate2::read::MultiGzDecoder::new(body.as_slice())
                .take(MAX_ANSWER as u64 + 1)
                .read_to_end(&mut plain)
                .map_err(|_| RemoteFault::BadAnswer)?;
            if plain.len() > MAX_ANSWER {
                return Err(RemoteFault::BadAnswer);
            }
            body = plain;
        }
        Ok(Answer {
            status: status.as_u16(),
            headers,
            body,
        })
    }

    /// The server's address a redirect of one of our calls speaks of: without the call itself.
    fn moved_to(&self, mut to: url::Url) -> String {
        to.set_query(None);
        to.set_fragment(None);
        let _ = to.set_username("");
        let _ = to.set_password(None);
        let path = to.path().to_owned();
        if let Some(i) = path.find("api/v2/") {
            to.set_path(&path[..i]);
        }
        to.to_string()
    }

    async fn sign_in(&self) -> Result<()> {
        let Some(secret) = &self.secret else {
            return Err(RemoteFault::NoSecret);
        };
        self.cookies.lock().jar.clear();
        let body = form_body(&[("username", &self.username), ("password", secret.text())]);
        let a = self.send(self.form(Method::POST, "api/v2/auth/login", body)).await?;
        match (a.status, a.text().as_str()) {
            // "Ok." of older versions, nothing of the newer ones
            (200..=299, "Ok." | "") => {
                let mut c = self.cookies.lock();
                c.signed_in += 1;
                c.jar.extend(cookies_of(&a.headers));
                Ok(())
            }
            (200..=299, "Fails.") => Err(RemoteFault::WrongLogin),
            _ if a.proxy_login() => Err(RemoteFault::ProxyLogin),
            // Newer versions answer a wrong password with 401, and every version answers so
            // when it does not take the address it was called by.
            (401, _) => Err(self.host_refused().await.unwrap_or(RemoteFault::WrongLogin)),
            (403, _) if !a.page() => Err(RemoteFault::Banned),
            (404 | 405 | 501, _) => Err(self.other_program().await),
            (400.., _) => Err(a.refused()),
            _ => Err(RemoteFault::NotQbittorrent),
        }
    }

    /// Whether the server refuses the very name it is called by: it then says 401 to everything,
    /// while to one that is only not signed in it says 403.
    async fn host_refused(&self) -> Option<RemoteFault> {
        let r = self.http.request(Method::GET, self.url("api/v2/app/version"));
        let a = self.send(r).await.ok()?;
        (a.status == 401).then_some(RemoteFault::HostRefused)
    }

    /// No WebAPI v2 here: qBittorrent before 4.1, whose first WebAPI answered at `/version/…`, or
    /// something else.
    async fn other_program(&self) -> RemoteFault {
        let old = self.send(self.request(Method::GET, "version/api")).await;
        if !old.is_ok_and(|a| a.ok() && a.text().parse::<u32>().is_ok()) {
            return RemoteFault::NotQbittorrent;
        }
        let version = match self.send(self.request(Method::GET, "version/qbittorrent")).await {
            Ok(a) if a.ok() && !a.page() => short(&a.text()),
            _ => String::new(),
        };
        RemoteFault::TooOld(version)
    }

    fn form(&self, method: Method, path: &str, body: String) -> reqwest::RequestBuilder {
        self.request(method, path)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body)
    }

    /// Sends a request; when the server forgot the session, signs in again once and repeats it.
    async fn call(&self, make: impl Fn() -> reqwest::RequestBuilder) -> Result<Answer> {
        let before = self.cookies.lock().signed_in;
        let a = self.send(make()).await?;
        if !matches!(a.status, 401 | 403 | 407) {
            return Ok(a);
        }
        if a.proxy_login() {
            return Err(RemoteFault::ProxyLogin);
        }
        if self.auth == RemoteAuth::Key {
            return Err(self.host_refused().await.unwrap_or(RemoteFault::WrongKey));
        }
        if self.secret.is_none() {
            return Err(self.host_refused().await.unwrap_or(RemoteFault::NoSecret));
        }
        {
            let _one = self.signing_in.lock().await;
            if self.cookies.lock().signed_in == before {
                tracing::info!("The remote server ended the session: signing in again");
                self.sign_in().await?;
            }
        }
        let a = self.send(make()).await?;
        // The password is right, and still no: the server has something against this call.
        Ok(a)
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Answer> {
        let mut path = format!("api/v2/{path}");
        if !query.is_empty() {
            path.push('?');
            path.push_str(&form_body(query));
        }
        self.call(|| self.request(Method::GET, &path)).await
    }

    async fn post(&self, path: &str, pairs: &[(&str, &str)]) -> Result<Answer> {
        let path = format!("api/v2/{path}");
        let body = form_body(pairs);
        self.call(|| self.form(Method::POST, &path, body.clone())).await
    }

    /// A POST that answers nothing but its status.
    async fn post_ok(&self, path: &str, pairs: &[(&str, &str)]) -> Result<()> {
        let a = self.post(path, pairs).await?;
        match a.status {
            200..=299 => Ok(()),
            404 | 405 => Err(RemoteFault::Unsupported),
            _ => Err(a.refused()),
        }
    }

    async fn learn_version(&mut self) -> Result<()> {
        let a = self.get("app/version", &[]).await?;
        let version = a.text();
        if a.status == 404 {
            return Err(self.other_program().await);
        }
        if !a.ok() && !a.page() {
            return Err(a.refused());
        }
        if !a.ok() || version.is_empty() || version.len() > 64 || a.page() {
            return Err(RemoteFault::NotQbittorrent);
        }
        let a = self.get("app/webapiVersion", &[]).await?;
        let api = a.text();
        let level = a.ok().then(|| api_level(&api)).flatten();
        let Some(level) = level else {
            return Err(RemoteFault::NotQbittorrent);
        };
        if level < (2, 0) {
            return Err(RemoteFault::TooOld(version));
        }
        self.legacy = AtomicBool::new(level < STOP_START_API);
        self.can = RemoteCan {
            tags: level >= TAGS_API,
        };
        self.version = version;
        self.api = api;
        Ok(())
    }

    pub fn about(&self) -> &str {
        &self.version
    }

    /// Ends the session on the server too (a key has none). Best effort: the server forgets it
    /// on its own after a while.
    pub async fn sign_out(&self) {
        if self.cookies.lock().jar.is_empty() {
            return;
        }
        let r = self.form(Method::POST, "api/v2/auth/logout", String::new());
        let _ = tokio::time::timeout(Duration::from_secs(3), self.send(r)).await;
    }

    /// What changed since the last view.
    pub async fn refresh(&self) -> Result<RemoteView> {
        let mut synced = self.synced.lock().await;
        let rid = synced.rid.to_string();
        let a = self.get("sync/maindata", &[("rid", &rid)]).await?;
        if !a.ok() {
            return Err(a.refused());
        }
        match a.json::<MainData>() {
            Ok(data) => synced.merge(data),
            Err(e) => {
                // Start over next time: what was in it will not come again.
                synced.rid = 0;
                return Err(e);
            }
        }
        Ok(self.view(&synced))
    }

    fn view(&self, s: &Synced) -> RemoteView {
        RemoteView {
            server: self.server.lock().clone(),
            version: self.version.clone(),
            api: self.api.clone(),
            can: self.can,
            transfer: s.transfer.clone(),
            torrents: s.torrents.values().cloned().collect(),
            categories: s.categories.values().cloned().collect(),
            tags: s.tags.clone(),
        }
    }

    // ---- actions ------------------------------------------------------------------------------

    pub async fn act(&self, hashes: &[String], act: &RemoteAct) -> Result<()> {
        let all = hashes.join("|");
        let h = ("hashes", all.as_str());
        let yes = |b: bool| if b { "true" } else { "false" };
        match act {
            RemoteAct::Start => self.start_or_stop(&all, false).await,
            RemoteAct::Stop => self.start_or_stop(&all, true).await,
            RemoteAct::Force(on) => {
                self.post_ok("torrents/setForceStart", &[h, ("value", yes(*on))])
                    .await
            }
            RemoteAct::Recheck => self.post_ok("torrents/recheck", &[h]).await,
            RemoteAct::Reannounce => self.post_ok("torrents/reannounce", &[h]).await,
            RemoteAct::Remove { files } => {
                self.post_ok("torrents/delete", &[h, ("deleteFiles", yes(*files))])
                    .await
            }
            RemoteAct::Limits { down, up } => {
                self.post_ok("torrents/setDownloadLimit", &[h, ("limit", &down.to_string())])
                    .await?;
                self.post_ok("torrents/setUploadLimit", &[h, ("limit", &up.to_string())])
                    .await
            }
            RemoteAct::Category(name) => {
                self.post_ok("torrents/setCategory", &[h, ("category", name)])
                    .await
            }
            RemoteAct::Tags { add, remove } => {
                if !add.is_empty() {
                    self.post_ok("torrents/addTags", &[h, ("tags", &add.join(","))])
                        .await?;
                }
                if !remove.is_empty() {
                    self.post_ok("torrents/removeTags", &[h, ("tags", &remove.join(","))])
                        .await?;
                }
                Ok(())
            }
            RemoteAct::Queue(to) => {
                let call = match to {
                    RemoteQueue::Up => "torrents/increasePrio",
                    RemoteQueue::Down => "torrents/decreasePrio",
                    RemoteQueue::Top => "torrents/topPrio",
                    RemoteQueue::Bottom => "torrents/bottomPrio",
                };
                self.post_ok(call, &[h]).await
            }
            RemoteAct::Files { files, priority } => {
                let Some(hash) = hashes.first() else {
                    return Ok(());
                };
                let ids: Vec<String> = files.iter().map(u32::to_string).collect();
                let pairs = [
                    ("hash", hash.as_str()),
                    ("id", &ids.join("|")),
                    ("priority", &priority.number().to_string()),
                ];
                let a = self.post("torrents/filePrio", &pairs).await?;
                match a.status {
                    200..=299 => Ok(()),
                    404 => Err(RemoteFault::Gone),
                    _ => Err(a.refused()),
                }
            }
        }
    }

    async fn start_or_stop(&self, hashes: &str, stop: bool) -> Result<()> {
        let name = |legacy: bool| match (stop, legacy) {
            (true, false) => "torrents/stop",
            (false, false) => "torrents/start",
            (true, true) => "torrents/pause",
            (false, true) => "torrents/resume",
        };
        let legacy = self.legacy.load(Ordering::Relaxed);
        match self.post_ok(name(legacy), &[("hashes", hashes)]).await {
            Err(RemoteFault::Unsupported) => {
                // the version said one thing and the server does the other (a fork, a proxy)
                self.post_ok(name(!legacy), &[("hashes", hashes)]).await?;
                self.legacy.store(!legacy, Ordering::Relaxed);
                Ok(())
            }
            r => r,
        }
    }

    pub async fn server_act(&self, act: &RemoteServerAct) -> Result<()> {
        match act {
            RemoteServerAct::Limits { down, up } => {
                self.post_ok("transfer/setDownloadLimit", &[("limit", &down.to_string())])
                    .await?;
                self.post_ok("transfer/setUploadLimit", &[("limit", &up.to_string())])
                    .await
            }
            RemoteServerAct::AltLimits(on) => {
                // There is only a switch to turn, so ask how it stands first.
                let a = self.get("transfer/speedLimitsMode", &[]).await?;
                if !a.ok() {
                    return Err(a.refused());
                }
                if (a.text() == "1") == *on {
                    return Ok(());
                }
                self.post_ok("transfer/toggleSpeedLimitsMode", &[]).await
            }
            RemoteServerAct::NewCategory(c) => {
                self.post_ok(
                    "torrents/createCategory",
                    &[("category", &c.name), ("savePath", &c.save_path)],
                )
                .await
            }
        }
    }

    pub async fn add(&self, req: &RemoteAdd, files: &[(String, Vec<u8>)]) -> Result<RemoteAdded> {
        let boundary = format!("----BoltTorrentRemote{:016x}", rand::random::<u64>());
        let body = add_body(req, files, &boundary);
        let ctype = format!("multipart/form-data; boundary={boundary}");
        let a = self
            .call(|| {
                self.request(Method::POST, "api/v2/torrents/add")
                    .header(header::CONTENT_TYPE, ctype.clone())
                    .timeout(SEND_TIMEOUT)
                    .body(body.clone())
            })
            .await?;
        let asked = u32::try_from(req.links.len() + files.len()).unwrap_or(u32::MAX);
        // qBittorrent 5.2 and BoltTorrent answer how it went; older ones "Ok." or "Fails."
        if (a.ok() || a.status == 409)
            && let Ok(n) = serde_json::from_slice::<AddCounts>(&a.body)
        {
            let added = (size(n.success_count) + size(n.pending_count)) as u32;
            let failed = size(n.failure_count) as u32;
            return if added == 0 && failed > 0 {
                Err(RemoteFault::NothingAdded)
            } else {
                Ok(RemoteAdded { added, failed })
            };
        }
        match (a.status, a.text().as_str()) {
            (200..=299, "Fails.") | (409, _) => Err(RemoteFault::NothingAdded),
            (200..=299, _) => Ok(RemoteAdded {
                added: asked,
                failed: 0,
            }),
            (404 | 405, _) => Err(RemoteFault::Unsupported),
            (415, _) if files.len() == 1 => Err(RemoteFault::TorrentFile(files[0].0.clone())),
            _ => Err(a.refused()),
        }
    }

    // ---- a torrent's details ------------------------------------------------------------------

    pub async fn details(&self, hash: &str, tab: RemoteTab) -> Result<RemoteDetails> {
        let path = match tab {
            RemoteTab::General => "torrents/properties",
            RemoteTab::Files => "torrents/files",
            RemoteTab::Trackers => "torrents/trackers",
            RemoteTab::Peers => "sync/torrentPeers",
        };
        let mut query = vec![("hash", hash)];
        if tab == RemoteTab::Peers {
            // everything each time: the list is short, and there is nothing to lose track of
            query.push(("rid", "0"));
        }
        let a = self.get(path, &query).await?;
        match a.status {
            200..=299 => {}
            404 => return Err(RemoteFault::Gone),
            _ => return Err(a.refused()),
        }
        Ok(match tab {
            RemoteTab::General => RemoteDetails::General(Box::new(a.json::<Props>()?.into())),
            RemoteTab::Files => RemoteDetails::Files(
                a.json::<Vec<File>>()?
                    .into_iter()
                    .enumerate()
                    .map(|(i, f)| f.shown(i))
                    .collect(),
            ),
            RemoteTab::Trackers => RemoteDetails::Trackers(
                a.json::<Vec<Tracker>>()?.into_iter().map(Into::into).collect(),
            ),
            RemoteTab::Peers => {
                let mut all: Vec<RemotePeer> = a
                    .json::<Peers>()?
                    .peers
                    .into_iter()
                    .map(|(address, p)| p.shown(address))
                    .collect();
                all.sort_by(|a, b| {
                    (b.down_speed + b.up_speed)
                        .cmp(&(a.down_speed + a.up_speed))
                        .then_with(|| a.address.cmp(&b.address))
                });
                RemoteDetails::Peers(all)
            }
        })
    }
}

fn add_body(req: &RemoteAdd, files: &[(String, Vec<u8>)], boundary: &str) -> Vec<u8> {
    let flag = |b: bool| if b { "true" } else { "false" }.to_owned();
    let mut fields: Vec<(&str, String)> = Vec::new();
    if !req.links.is_empty() {
        fields.push(("urls", req.links.join("\n")));
    }
    // 5.x reads `stopped`, 4.x `paused`
    fields.push(("stopped", flag(req.stopped)));
    fields.push(("paused", flag(req.stopped)));
    let given = |s: &Option<String>| {
        s.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    if let Some(p) = given(&req.save_path) {
        fields.push(("savepath", p));
        // with it on, the category's folder would win over the asked one
        fields.push(("autoTMM", flag(false)));
    }
    if let Some(c) = given(&req.category) {
        fields.push(("category", c));
    }
    if !req.tags.is_empty() {
        fields.push(("tags", req.tags.join(",")));
    }
    if req.sequential {
        fields.push(("sequentialDownload", flag(true)));
    }
    let mut body = Vec::new();
    for (k, v) in &fields {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n")
                .as_bytes(),
        );
    }
    for (name, data) in files {
        let name: String = name
            .chars()
            .filter(|c| !matches!(c, '"' | '\\') && !c.is_control())
            .collect();
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"torrents\"; filename=\"{name}\"\r\nContent-Type: application/x-bittorrent\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

// ---- what the server writes -------------------------------------------------------------------

/// `sync/maindata`. A list that is not there did not change.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct MainData {
    rid: i64,
    full_update: bool,
    torrents: HashMap<String, TorrentDelta>,
    torrents_removed: Vec<String>,
    categories: BTreeMap<String, CategoryDelta>,
    categories_removed: Vec<String>,
    tags: Vec<String>,
    tags_removed: Vec<String>,
    server_state: StateDelta,
}

/// The fields of a torrent that changed.
#[derive(Default, Deserialize)]
#[serde(default)]
struct TorrentDelta {
    name: Option<String>,
    state: Option<String>,
    #[serde(deserialize_with = "real")]
    progress: Option<f64>,
    #[serde(deserialize_with = "whole")]
    size: Option<i64>,
    #[serde(deserialize_with = "whole")]
    amount_left: Option<i64>,
    #[serde(deserialize_with = "whole")]
    downloaded: Option<i64>,
    #[serde(deserialize_with = "whole")]
    uploaded: Option<i64>,
    #[serde(deserialize_with = "whole")]
    dlspeed: Option<i64>,
    #[serde(deserialize_with = "whole")]
    upspeed: Option<i64>,
    #[serde(deserialize_with = "whole")]
    dl_limit: Option<i64>,
    #[serde(deserialize_with = "whole")]
    up_limit: Option<i64>,
    #[serde(deserialize_with = "whole")]
    eta: Option<i64>,
    #[serde(deserialize_with = "real")]
    ratio: Option<f64>,
    #[serde(deserialize_with = "whole")]
    num_seeds: Option<i64>,
    #[serde(deserialize_with = "whole")]
    num_complete: Option<i64>,
    #[serde(deserialize_with = "whole")]
    num_leechs: Option<i64>,
    #[serde(deserialize_with = "whole")]
    num_incomplete: Option<i64>,
    #[serde(deserialize_with = "whole")]
    added_on: Option<i64>,
    #[serde(deserialize_with = "whole")]
    completion_on: Option<i64>,
    #[serde(deserialize_with = "whole")]
    priority: Option<i64>,
    force_start: Option<bool>,
    category: Option<String>,
    tags: Option<String>,
    save_path: Option<String>,
    tracker: Option<String>,
    magnet_uri: Option<String>,
    error: Option<String>,
    stop_reason: Option<String>,
    #[serde(deserialize_with = "real")]
    max_ratio: Option<f64>,
    #[serde(deserialize_with = "whole")]
    max_seeding_time: Option<i64>,
    #[serde(deserialize_with = "whole")]
    seeding_time: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CategoryDelta {
    #[serde(rename = "savePath")]
    save_path: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct StateDelta {
    #[serde(deserialize_with = "whole")]
    dl_info_speed: Option<i64>,
    #[serde(deserialize_with = "whole")]
    up_info_speed: Option<i64>,
    #[serde(deserialize_with = "whole")]
    dl_info_data: Option<i64>,
    #[serde(deserialize_with = "whole")]
    up_info_data: Option<i64>,
    #[serde(deserialize_with = "whole")]
    dl_rate_limit: Option<i64>,
    #[serde(deserialize_with = "whole")]
    up_rate_limit: Option<i64>,
    use_alt_speed_limits: Option<bool>,
    queueing: Option<bool>,
    #[serde(deserialize_with = "whole")]
    alltime_dl: Option<i64>,
    #[serde(deserialize_with = "whole")]
    alltime_ul: Option<i64>,
    #[serde(deserialize_with = "whole")]
    free_space_on_disk: Option<i64>,
    connection_status: Option<String>,
    #[serde(deserialize_with = "whole")]
    dht_nodes: Option<i64>,
    #[serde(deserialize_with = "whole")]
    total_peer_connections: Option<i64>,
    #[serde(deserialize_with = "whole")]
    refresh_interval: Option<i64>,
}

fn put<T>(to: &mut T, v: Option<T>) {
    if let Some(v) = v {
        *to = v;
    }
}

fn put_size(to: &mut u64, v: Option<i64>) {
    if v.is_some() {
        *to = size(v);
    }
}

fn put_known(to: &mut Option<u64>, v: Option<i64>) {
    if v.is_some() {
        *to = known(v);
    }
}

impl TorrentDelta {
    fn lay_over(self, t: &mut RemoteTorrent) {
        put(&mut t.name, self.name.filter(|n| !n.is_empty()));
        put(&mut t.progress, self.progress.map(|p| p.clamp(0., 1.)));
        if let Some(s) = self.state {
            t.status = RemoteStatus::of(&s, t.progress);
            t.forced = s.starts_with("forced");
        }
        put(&mut t.forced, self.force_start);
        put_size(&mut t.size, self.size);
        put_size(&mut t.left, self.amount_left);
        put_size(&mut t.downloaded, self.downloaded);
        put_size(&mut t.uploaded, self.uploaded);
        put_size(&mut t.down_speed, self.dlspeed);
        put_size(&mut t.up_speed, self.upspeed);
        put_size(&mut t.down_limit, self.dl_limit);
        put_size(&mut t.up_limit, self.up_limit);
        if self.eta.is_some() {
            t.eta = known(self.eta).filter(|e| *e < ETA_INFINITE);
        }
        // -1: more than it can count
        put(&mut t.ratio, self.ratio.map(|r| if r < 0. { f64::INFINITY } else { r }));
        put_size(&mut t.seeds, self.num_seeds);
        put_size(&mut t.seeds_all, self.num_complete);
        put_size(&mut t.peers, self.num_leechs);
        put_size(&mut t.peers_all, self.num_incomplete);
        put(&mut t.added_on, self.added_on);
        if self.completion_on.is_some() {
            t.finished_on = moment(self.completion_on);
        }
        put_size(&mut t.queue, self.priority);
        put(&mut t.category, self.category);
        put(&mut t.tags, self.tags.map(|t| split_tags(&t)));
        put(&mut t.save_path, self.save_path);
        put(&mut t.tracker, self.tracker);
        put(&mut t.magnet, self.magnet_uri);
        put(&mut t.error, self.error);
        put(&mut t.stop_reason, self.stop_reason);
        // -1: no limit
        put(&mut t.max_ratio, self.max_ratio.map(|r| (r >= 0.).then_some(r)));
        put_known(&mut t.max_seeding_mins, self.max_seeding_time);
        put_size(&mut t.seeding_secs, self.seeding_time);
    }
}

fn split_tags(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

impl StateDelta {
    fn lay_over(self, t: &mut RemoteTransfer) {
        put_size(&mut t.down_speed, self.dl_info_speed);
        put_size(&mut t.up_speed, self.up_info_speed);
        put_size(&mut t.downloaded, self.dl_info_data);
        put_size(&mut t.uploaded, self.up_info_data);
        put_size(&mut t.down_limit, self.dl_rate_limit);
        put_size(&mut t.up_limit, self.up_rate_limit);
        put(&mut t.alt_limits, self.use_alt_speed_limits);
        put(&mut t.queueing, self.queueing);
        put_known(&mut t.all_time_down, self.alltime_dl);
        put_known(&mut t.all_time_up, self.alltime_ul);
        put_known(&mut t.free_space, self.free_space_on_disk);
        put(&mut t.connection, self.connection_status);
        put_size(&mut t.dht_nodes, self.dht_nodes);
        put_known(&mut t.peers, self.total_peer_connections);
        put_known(&mut t.refresh_ms, self.refresh_interval);
    }
}

impl Synced {
    /// Lays a `sync/maindata` answer over what is known. A torrent nothing changed in keeps its
    /// `Arc`, so the window can tell it by its address.
    fn merge(&mut self, data: MainData) {
        if data.full_update {
            *self = Self::default();
        }
        self.rid = data.rid;
        for (hash, delta) in data.torrents {
            match self.torrents.get_mut(&hash) {
                Some(t) => delta.lay_over(Arc::make_mut(t)),
                None => {
                    let mut t = RemoteTorrent {
                        name: hash.clone(),
                        hash: hash.clone(),
                        ..Default::default()
                    };
                    delta.lay_over(&mut t);
                    self.torrents.insert(hash, Arc::new(t));
                }
            }
        }
        for h in &data.torrents_removed {
            self.torrents.remove(h);
        }
        for (name, c) in data.categories {
            let e = self.categories.entry(name.clone()).or_default();
            e.name = name;
            put(&mut e.save_path, c.save_path);
        }
        for c in &data.categories_removed {
            self.categories.remove(c);
        }
        self.tags.extend(data.tags);
        self.tags.retain(|t| !data.tags_removed.contains(t));
        self.tags.sort_by_key(|t| t.to_lowercase());
        self.tags.dedup();
        data.server_state.lay_over(&mut self.transfer);
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AddCounts {
    #[serde(deserialize_with = "whole")]
    success_count: Option<i64>,
    #[serde(deserialize_with = "whole")]
    pending_count: Option<i64>,
    #[serde(deserialize_with = "whole")]
    failure_count: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Props {
    #[serde(deserialize_with = "whole")]
    total_size: Option<i64>,
    #[serde(deserialize_with = "whole")]
    pieces_num: Option<i64>,
    #[serde(deserialize_with = "whole")]
    piece_size: Option<i64>,
    #[serde(deserialize_with = "whole")]
    pieces_have: Option<i64>,
    #[serde(deserialize_with = "whole")]
    nb_connections: Option<i64>,
    #[serde(deserialize_with = "whole")]
    nb_connections_limit: Option<i64>,
    #[serde(deserialize_with = "whole")]
    total_wasted: Option<i64>,
    #[serde(deserialize_with = "whole")]
    time_elapsed: Option<i64>,
    #[serde(deserialize_with = "whole")]
    seeding_time: Option<i64>,
    #[serde(deserialize_with = "whole")]
    reannounce: Option<i64>,
    #[serde(deserialize_with = "whole")]
    last_seen: Option<i64>,
    #[serde(deserialize_with = "whole")]
    creation_date: Option<i64>,
    created_by: Option<String>,
    comment: Option<String>,
    private: Option<bool>,
    is_private: Option<bool>,
    save_path: Option<String>,
}

impl From<Props> for RemoteProps {
    fn from(p: Props) -> Self {
        Self {
            total_size: size(p.total_size),
            pieces: size(p.pieces_num),
            piece_size: size(p.piece_size),
            pieces_have: size(p.pieces_have),
            connections: size(p.nb_connections),
            connections_limit: known(p.nb_connections_limit).filter(|n| *n > 0),
            wasted: size(p.total_wasted),
            active: size(p.time_elapsed),
            seeding: size(p.seeding_time),
            reannounce: known(p.reannounce).filter(|n| *n > 0 && *n < ETA_INFINITE),
            last_seen: moment(p.last_seen),
            created_on: moment(p.creation_date),
            created_by: p.created_by.unwrap_or_default(),
            comment: p.comment.unwrap_or_default(),
            private: p.private.or(p.is_private),
            save_path: p.save_path.unwrap_or_default(),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct File {
    /// Since WebAPI 2.8.2; before that a file's number is its place.
    #[serde(deserialize_with = "whole")]
    index: Option<i64>,
    name: Option<String>,
    #[serde(deserialize_with = "whole")]
    size: Option<i64>,
    #[serde(deserialize_with = "real")]
    progress: Option<f64>,
    #[serde(deserialize_with = "whole")]
    priority: Option<i64>,
}

impl File {
    fn shown(self, place: usize) -> RemoteFile {
        RemoteFile {
            index: self
                .index
                .and_then(|i| u32::try_from(i).ok())
                .unwrap_or(place as u32),
            path: self.name.unwrap_or_default(),
            size: size(self.size),
            progress: self.progress.unwrap_or(0.).clamp(0., 1.),
            priority: RemotePriority::of(self.priority.unwrap_or(1)),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Tracker {
    url: Option<String>,
    #[serde(deserialize_with = "whole")]
    tier: Option<i64>,
    #[serde(deserialize_with = "whole")]
    status: Option<i64>,
    #[serde(deserialize_with = "whole")]
    num_seeds: Option<i64>,
    #[serde(deserialize_with = "whole")]
    num_leeches: Option<i64>,
    #[serde(deserialize_with = "whole")]
    num_peers: Option<i64>,
    msg: Option<String>,
    updating: Option<bool>,
}

impl From<Tracker> for RemoteTracker {
    fn from(t: Tracker) -> Self {
        let url = t.url.unwrap_or_default();
        // "** [DHT] **": not a tracker
        let own = url
            .strip_prefix("** [")
            .and_then(|u| u.strip_suffix("] **"))
            .map(str::to_owned);
        let state = match t.status {
            _ if t.updating == Some(true) => RemoteTrackerState::Updating,
            Some(0) => RemoteTrackerState::Off,
            Some(2) => RemoteTrackerState::Working,
            Some(3) => RemoteTrackerState::Updating,
            Some(4..) => RemoteTrackerState::Failed,
            _ => RemoteTrackerState::NotContacted,
        };
        Self {
            tier: if own.is_some() { None } else { t.tier },
            url: own.unwrap_or(url),
            state,
            seeds: known(t.num_seeds),
            leeches: known(t.num_leeches),
            peers: known(t.num_peers),
            message: t.msg.unwrap_or_default(),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Peers {
    peers: HashMap<String, Peer>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Peer {
    client: Option<String>,
    country_code: Option<String>,
    flags: Option<String>,
    #[serde(deserialize_with = "real")]
    progress: Option<f64>,
    #[serde(deserialize_with = "whole")]
    dl_speed: Option<i64>,
    #[serde(deserialize_with = "whole")]
    up_speed: Option<i64>,
    #[serde(deserialize_with = "whole")]
    downloaded: Option<i64>,
    #[serde(deserialize_with = "whole")]
    uploaded: Option<i64>,
}

impl Peer {
    fn shown(self, address: String) -> RemotePeer {
        RemotePeer {
            address,
            client: self.client.unwrap_or_default(),
            country: self
                .country_code
                .map(|c| c.to_ascii_uppercase())
                .filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()))
                .unwrap_or_default(),
            progress: self.progress.unwrap_or(0.).clamp(0., 1.),
            down_speed: size(self.dl_speed),
            up_speed: size(self.up_speed),
            downloaded: size(self.downloaded),
            uploaded: size(self.uploaded),
            flags: self.flags.unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn lay(s: &mut Synced, v: serde_json::Value) {
        s.merge(serde_json::from_value(v).unwrap());
    }

    #[test]
    fn maindata_deltas_are_laid_over_what_is_known() {
        let mut s = Synced::default();
        lay(
            &mut s,
            json!({
                "rid": 1, "full_update": true,
                "torrents": {
                    "aa": {"name": "Alpha", "state": "forcedDL", "progress": 0.5, "size": 100,
                           "dlspeed": 10, "eta": 8640000, "added_on": 2, "num_seeds": 3, "tags": "one, two",
                           "ratio": -1, "completion_on": -1, "force_start": true, "priority": 4},
                    "bb": {"name": "Beta", "state": "stoppedUP", "progress": 1, "added_on": 1,
                           "completion_on": 77, "ratio": 2, "max_ratio": 2, "seeding_time": 90,
                           "max_seeding_time": -1, "stop_reason": "limit"}
                },
                "categories": {"films": {"name": "films", "savePath": "/data/films"}, "old": {}},
                "tags": ["Two", "one"],
                "trackers": {"http://t/": ["aa"]},
                "server_state": {"dl_info_speed": 10, "connection_status": "connected",
                                 "free_space_on_disk": 5, "global_ratio": "-", "queueing": true,
                                 "refresh_interval": 1500, "use_alt_speed_limits": false}
            }),
        );
        let b = s.torrents["bb"].clone();
        assert_eq!((b.finished_on, b.status), (Some(77), RemoteStatus::Completed));
        // which limit it reached, and BoltTorrent's word when the server is one (issue #39)
        assert_eq!((b.max_ratio, b.max_seeding_mins, b.seeding_secs), (Some(2.), None, 90));
        assert_eq!((b.limits_hit(), b.stop_reason.as_str()), ((true, false), "limit"));
        let a = &s.torrents["aa"];
        assert_eq!((a.eta, a.ratio, a.finished_on, a.queue), (None, f64::INFINITY, None, 4));
        assert_eq!((a.max_ratio, a.limits_hit(), a.stop_reason.as_str()), (None, (false, false), ""));
        assert_eq!((a.tags.as_slice(), a.forced), (["one".to_owned(), "two".to_owned()].as_slice(), true));
        lay(
            &mut s,
            json!({
                "rid": 2,
                "torrents": {"aa": {"progress": 0.75, "dlspeed": 20, "eta": 30, "ratio": 0.5}},
                "categories_removed": ["old"], "tags": ["three"], "tags_removed": ["Two"],
                "server_state": {"dl_info_speed": 20}
            }),
        );
        assert_eq!(s.rid, 2);
        let a = &s.torrents["aa"];
        assert_eq!((a.name.as_str(), a.progress, a.down_speed, a.eta), ("Alpha", 0.75, 20, Some(30)));
        assert_eq!((a.size, a.seeds, a.status), (100, 3, RemoteStatus::Downloading));
        assert!(Arc::ptr_eq(&b, &s.torrents["bb"]), "nothing changed in it");
        assert_eq!(s.categories.len(), 1);
        assert_eq!(s.categories["films"].save_path, "/data/films");
        assert_eq!(s.tags, ["one", "three"]);
        let t = &s.transfer;
        assert_eq!((t.down_speed, t.free_space, t.refresh_ms, t.queueing), (20, Some(5), Some(1500), true));
        assert_eq!(t.connection, "connected");
        lay(&mut s, json!({"rid": 3, "torrents_removed": ["bb"]}));
        assert_eq!(s.torrents.len(), 1);
        // a full update starts over
        lay(&mut s, json!({"rid": 1, "full_update": true, "torrents": {}}));
        assert!(s.torrents.is_empty() && s.categories.is_empty() && s.tags.is_empty());
        assert_eq!(s.transfer, RemoteTransfer::default());
    }

    #[test]
    fn odd_numbers_do_not_lose_the_list() {
        let mut s = Synced::default();
        lay(
            &mut s,
            json!({"rid": 1, "torrents": {
                "aa": {"size": -1, "progress": "0.5", "eta": null, "dlspeed": 1.5e3, "num_seeds": {}, "ratio": [], "colour": "red"},
                "bb": {}
            }}),
        );
        let a = &s.torrents["aa"];
        assert_eq!((a.name.as_str(), a.size, a.progress, a.down_speed, a.seeds), ("aa", 0, 0.5, 1500, 0));
        assert_eq!(s.torrents["bb"].status, RemoteStatus::Other);
    }

    #[test]
    fn ten_thousand_torrents_are_laid_over_quickly() {
        let row = json!({"name": "A torrent with a name of a usual length [2160p]", "state": "stalledUP",
            "progress": 1.0, "size": 5_000_000_000u64, "ratio": 1.25, "added_on": 1_700_000_000,
            "save_path": "/data/films", "category": "films", "tags": "a, b",
            "magnet_uri": "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"});
        let all: serde_json::Map<String, serde_json::Value> =
            (0..10_000).map(|i| (format!("{i:040x}"), row.clone())).collect();
        let full = json!({"rid": 1, "full_update": true, "torrents": all}).to_string();
        let started = std::time::Instant::now();
        let mut s = Synced::default();
        s.merge(serde_json::from_str(&full).unwrap());
        let whole = started.elapsed();
        let started = std::time::Instant::now();
        for _ in 0..20 {
            lay(&mut s, json!({"rid": 2, "torrents": {format!("{:040x}", 7): {"upspeed": 5}}}));
        }
        let small = started.elapsed() / 20;
        assert_eq!(s.torrents.len(), 10_000);
        // generous: a debug build on a busy machine
        assert!(whole < Duration::from_secs(5), "{whole:?}");
        assert!(small < Duration::from_millis(50), "{small:?}");
    }

    #[test]
    fn details_are_read() {
        let p: RemoteProps = serde_json::from_value::<Props>(json!({
            "total_size": 10, "pieces_num": 4, "nb_connections_limit": -1, "reannounce": 0,
            "last_seen": -1, "creation_date": 5, "is_private": true, "comment": "hi"
        }))
        .unwrap()
        .into();
        assert_eq!((p.connections_limit, p.reannounce, p.last_seen), (None, None, None));
        assert_eq!((p.created_on, p.private, p.comment.as_str()), (Some(5), Some(true), "hi"));
        // 4.1 sends no index
        let f: Vec<File> = serde_json::from_value(json!([
            {"name": "a/b", "size": 1, "progress": 0.5, "priority": 0}, {"name": "c", "priority": 7, "index": 9}
        ]))
        .unwrap();
        let f: Vec<RemoteFile> = f.into_iter().enumerate().map(|(i, f)| f.shown(i)).collect();
        assert_eq!((f[0].index, f[0].priority), (0, RemotePriority::Skip));
        assert_eq!((f[1].index, f[1].priority), (9, RemotePriority::Max));
        let t: Vec<Tracker> = serde_json::from_value(json!([
            {"url": "** [DHT] **", "tier": "", "status": 2, "num_seeds": 0, "msg": ""},
            {"url": "udp://t:1", "tier": 0, "status": 4, "num_seeds": -1, "msg": "gone"},
            {"url": "udp://u:1", "tier": 1, "status": 2, "updating": true},
            {"url": "udp://v:1", "tier": 1, "status": 6}
        ]))
        .unwrap();
        let t: Vec<RemoteTracker> = t.into_iter().map(Into::into).collect();
        assert_eq!((t[0].url.as_str(), t[0].tier, t[0].state), ("DHT", None, RemoteTrackerState::Working));
        assert_eq!((t[1].tier, t[1].seeds, t[1].state), (Some(0), None, RemoteTrackerState::Failed));
        assert_eq!(t[2].state, RemoteTrackerState::Updating);
        assert_eq!(t[3].state, RemoteTrackerState::Failed);
    }

    #[test]
    fn the_body_of_an_add() {
        let req = RemoteAdd {
            links: vec!["magnet:?a".into(), "https://b/c.torrent".into()],
            stopped: true,
            save_path: Some(" /data/films ".into()),
            category: Some("films".into()),
            tags: vec!["a".into(), "b".into()],
            sequential: true,
            ..Default::default()
        };
        let body = add_body(&req, &[("x\"y\r\n.torrent".into(), b"d4:infoe".to_vec())], "BB");
        let text = String::from_utf8(body).unwrap();
        for part in [
            "name=\"urls\"\r\n\r\nmagnet:?a\nhttps://b/c.torrent\r\n",
            "name=\"stopped\"\r\n\r\ntrue\r\n",
            "name=\"paused\"\r\n\r\ntrue\r\n",
            "name=\"savepath\"\r\n\r\n/data/films\r\n",
            "name=\"autoTMM\"\r\n\r\nfalse\r\n",
            "name=\"category\"\r\n\r\nfilms\r\n",
            "name=\"tags\"\r\n\r\na,b\r\n",
            "name=\"sequentialDownload\"\r\n\r\ntrue\r\n",
            "filename=\"xy.torrent\"",
            "\r\n\r\nd4:infoe\r\n--BB--\r\n",
        ] {
            assert!(text.contains(part), "{part:?} in {text}");
        }
        let plain = String::from_utf8(add_body(&RemoteAdd::default(), &[], "BB")).unwrap();
        for none in ["savepath", "autoTMM", "category", "tags", "sequential", "urls"] {
            assert!(!plain.contains(none), "{none}");
        }
    }
}
