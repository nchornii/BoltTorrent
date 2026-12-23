//! WebAPI v2: dispatch, `auth/*`, `sync/*`, `transfer/*` and `log/*`. The other groups live in
//! `api_app`, `api_torrents` and `api_extra`.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    sync::Arc,
};

use hyper::{Method, StatusCode, header};
use serde_json::{Map, Value, json};

use bolttorrent_core::{Batch, SpeedMode, TorrentRow};

use super::{
    api_app, api_extra, api_torrents, auth,
    form::{Params, pipe_list},
    http::{Caller, Conn, Reply},
    qb,
    settings::WebUiSettings,
};
use crate::state::AppState;

/// How long the answer to a command waits for the engine to have done it (`Ctx::accepted`).
const ACCEPT_WAIT: std::time::Duration = std::time::Duration::from_millis(700);

/// An error reply: qBittorrent's status code and a short text.
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

pub type ApiResult = Result<Reply, ApiError>;

pub fn bad(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, msg.into())
}

pub fn not_found(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::NOT_FOUND, msg.into())
}

pub fn conflict(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::CONFLICT, msg.into())
}

/// The engine refused (Air's rules, a missing file...): 409 with its own words.
impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        conflict(bolttorrent_core::status::sanitize(&format!("{e:#}")))
    }
}

/// One call's context.
pub struct Ctx<'a> {
    pub state: &'a Arc<AppState>,
    pub settings: &'a WebUiSettings,
    pub caller: &'a Caller,
    pub p: Params,
}

impl Ctx<'_> {
    pub fn services(&self) -> crate::Services {
        crate::Services {
            state: self.state.clone(),
        }
    }

    /// A required parameter.
    pub fn need(&self, key: &str) -> Result<&str, ApiError> {
        self.p
            .get(key)
            .ok_or_else(|| bad(format!("Missing required parameter: '{key}'")))
    }

    /// The torrent named by `hash` (or `id` in 5.x calls), or 404.
    pub fn torrent(&self) -> Result<TorrentRow, ApiError> {
        let hash = self
            .p
            .text("hash")
            .or_else(|| self.p.text("id"))
            .ok_or_else(|| bad("Missing required parameter: 'hash'"))?
            .to_ascii_lowercase();
        self.state
            .engine
            .torrents_snapshot()
            .torrents
            .iter()
            .find(|t| t.info_hash.eq_ignore_ascii_case(&hash))
            .cloned()
            .ok_or_else(|| not_found("Torrent hash was not found"))
    }

    /// `hashes` (or `hash`, or `ids`): `a|b|c` or `all`. Unknown ones are left out.
    pub fn hashes(&self) -> Result<(Vec<String>, bool), ApiError> {
        let raw = self
            .p
            .get("hashes")
            .or_else(|| self.p.get("hash"))
            .or_else(|| self.p.get("ids"))
            .ok_or_else(|| bad("Missing required parameter: 'hashes'"))?;
        let snap = self.state.engine.torrents_snapshot();
        if raw.trim().eq_ignore_ascii_case("all") || raw.trim() == "*" {
            return Ok((
                snap.torrents.iter().map(|t| t.info_hash.clone()).collect(),
                true,
            ));
        }
        let wanted: HashSet<String> = pipe_list(raw)
            .into_iter()
            .map(|h| h.to_ascii_lowercase())
            .collect();
        Ok((
            snap.torrents
                .iter()
                .filter(|t| wanted.contains(&t.info_hash.to_ascii_lowercase()))
                .map(|t| t.info_hash.clone())
                .collect(),
            false,
        ))
    }

    /// The answer to a command the engine did on all of `hashes` at once, by the rule of `each`.
    pub fn answer(all: bool, batch: Batch) -> ApiResult {
        match batch.failed.into_iter().chain(batch.left).next() {
            Some((_, why)) if !all => Err(anyhow::anyhow!(why).into()),
            _ => Ok(Reply::ok()),
        }
    }

    /// The answer to a command the engine may come to only after what it is doing (issue #50): what
    /// it did when that is known soon, otherwise that it is taken. It goes on without its caller;
    /// `bolttorrent_asked` of `torrents/info` says so until it begins, and a refusal that comes
    /// later goes to the log.
    pub async fn accepted(
        all: bool,
        work: impl Future<Output = anyhow::Result<Batch>> + Send + 'static,
    ) -> ApiResult {
        let mut work = Box::pin(work);
        if let Ok(done) = tokio::time::timeout(ACCEPT_WAIT, &mut work).await {
            return Self::answer(all, done?);
        }
        tokio::spawn(async move {
            match work.await {
                Ok(batch) => {
                    for (hash, why) in batch.failed.iter().chain(&batch.left) {
                        tracing::warn!("A command of the Web API was not done to {hash}: {why}");
                    }
                }
                Err(e) => tracing::warn!("A command of the Web API was not done: {e:#}"),
            }
        });
        Ok(Reply::ok())
    }

    /// Runs `f` for each torrent of `hashes`. With `all`, a torrent that refuses is skipped;
    /// with named torrents the first refusal is the answer (409 with the engine's words).
    pub async fn each<F, Fut>(&self, f: F) -> ApiResult
    where
        F: Fn(String) -> Fut,
        Fut: Future<Output = anyhow::Result<()>>,
    {
        let (hashes, all) = self.hashes()?;
        let mut first_err = None;
        for h in hashes {
            if let Err(e) = f(h).await
                && first_err.is_none()
            {
                first_err = Some(e);
            }
        }
        match first_err {
            Some(e) if !all => Err(e.into()),
            _ => Ok(Reply::ok()),
        }
    }
}

/// Calls that change something accept only POST (qBittorrent answers 405 otherwise).
const POST_ONLY: &[&str] = &[
    "auth/login",
    "auth/logout",
    "app/shutdown",
    "app/setPreferences",
    "app/setCookies",
    "app/sendTestEmail",
    "app/importSettings",
    "transfer/toggleSpeedLimitsMode",
    "transfer/setDownloadLimit",
    "transfer/setUploadLimit",
    "transfer/setSpeedLimits",
    "transfer/banPeers",
    "transfer/pauseSession",
    "transfer/resumeSession",
    "torrents/stop",
    "torrents/start",
    "torrents/pause",
    "torrents/resume",
    "torrents/delete",
    "torrents/recheck",
    "torrents/checkFirst",
    "torrents/setComplete",
    "torrents/reannounce",
    "torrents/searchDht",
    "torrents/add",
    "torrents/addTrackers",
    "torrents/editTracker",
    "torrents/removeTrackers",
    "torrents/replaceTrackers",
    "torrents/addPeers",
    "torrents/increasePrio",
    "torrents/decreasePrio",
    "torrents/topPrio",
    "torrents/bottomPrio",
    "torrents/filePrio",
    "torrents/deleteFiles",
    "torrents/recheckFiles",
    "torrents/stopRecheckFiles",
    "torrents/setDownloadLimit",
    "torrents/setShareLimits",
    "torrents/setUploadLimit",
    "torrents/setLocation",
    "torrents/setContentPath",
    "torrents/downloadRest",
    "torrents/setSavePath",
    "torrents/setDownloadPath",
    "torrents/rename",
    "torrents/setCategory",
    "torrents/createCategory",
    "torrents/editCategory",
    "torrents/removeCategories",
    "torrents/addTags",
    "torrents/removeTags",
    "torrents/setTags",
    "torrents/createTags",
    "torrents/deleteTags",
    "torrents/setAutoManagement",
    "torrents/toggleSequentialDownload",
    "torrents/toggleFirstLastPiecePrio",
    "torrents/setForceStart",
    "torrents/setSuperSeeding",
    "torrents/renameFile",
    "torrents/renameFolder",
    "torrents/setComment",
    "torrents/addWebSeeds",
    "torrents/editWebSeed",
    "torrents/removeWebSeeds",
    "rss/addFolder",
    "rss/addFeed",
    "rss/removeItem",
    "rss/moveItem",
    "rss/markAsRead",
    "rss/refreshItem",
    "rss/setRule",
    "rss/renameRule",
    "rss/removeRule",
    "rss/cloneRule",
    "rss/setFeedURL",
    "rss/setFeedRefreshInterval",
    "search/start",
    "search/stop",
    "search/delete",
    "search/installPlugin",
    "search/uninstallPlugin",
    "search/enablePlugin",
    "search/updatePlugins",
    "search/downloadTorrent",
    "torrentcreator/addTask",
    "torrentcreator/deleteTask",
    "transfer/setSpeedLimitsMode",
    "torrents/setSequentialDownload",
    "torrents/setFirstLastPiecePrio",
];

/// A call that changes something: on the list, or named like a setter (so a call added later
/// cannot be reached by GET by mistake, from an `<img src>` on another site for example).
fn post_only(rest: &str) -> bool {
    const VERBS: &[&str] = &[
        "set", "add", "remove", "delete", "create", "edit", "rename", "toggle", "ban",
        "install", "uninstall", "enable", "update", "mark", "refresh", "move", "clone",
        "increase", "decrease", "pause", "resume", "shutdown", "send",
    ];
    if POST_ONLY.contains(&rest) {
        return true;
    }
    let name = rest.rsplit('/').next().unwrap_or(rest);
    VERBS.iter().any(|v| {
        name.strip_prefix(v)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with(|c: char| c.is_ascii_uppercase()))
    })
}

/// A call that changes something is finished even when its client goes away meanwhile. Not the
/// sign-in: a check whose client left counts nothing (`auth::Attempt`).
pub fn runs_to_the_end(rest: &str) -> bool {
    let rest = rest.trim_end_matches('/');
    post_only(rest) && !rest.starts_with("auth/")
}

pub async fn dispatch(
    conn: &Conn,
    settings: &WebUiSettings,
    caller: &Caller,
    method: &Method,
    rest: &str,
    params: Params,
) -> Reply {
    let rest = rest.trim_end_matches('/');
    let Some((group, name)) = rest.split_once('/') else {
        return Reply::text(StatusCode::NOT_FOUND, "Endpoint does not exist");
    };
    if *method != Method::GET && *method != Method::POST {
        return Reply::text(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
    }
    if *method != Method::POST && post_only(rest) {
        return Reply::text(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
    }
    let open = group == "auth" && name == "login";
    if !open && caller.session.is_none() {
        return Reply::text(StatusCode::FORBIDDEN, "Forbidden");
    }
    let mut ctx = Ctx {
        state: &conn.state,
        settings,
        caller,
        p: params,
    };
    let result = match group {
        "auth" => auth_call(&mut ctx, name).await,
        "app" => api_app::call(&mut ctx, name).await,
        "torrents" => api_torrents::call(&mut ctx, name).await,
        "sync" => sync_call(&ctx, name).await,
        "transfer" => transfer_call(&ctx, name).await,
        "log" => log_call(&ctx, name),
        "rss" | "search" | "torrentcreator" => api_extra::call(&mut ctx, group, name).await,
        _ => Err(not_found("Endpoint does not exist")),
    };
    match result {
        Ok(r) => r,
        Err(ApiError(status, msg)) => Reply::text(status, msg),
    }
}

// ---- auth -------------------------------------------------------------------------------------


async fn auth_call(ctx: &mut Ctx<'_>, name: &str) -> ApiResult {
    let web = &ctx.state.webui;
    match name {
        "login" => {
            let user = ctx.p.get("username").unwrap_or("").to_owned();
            let pass = ctx.p.get("password").unwrap_or("").to_owned();
            if auth::bypassed(ctx.caller.ip, ctx.settings) {
                if matches!(ctx.caller.session, Some(auth::SessionKey::Client(..))) {
                    // let in without a password: whatever it sent is never checked or counted
                    return Ok(Reply::text(StatusCode::OK, "Ok."));
                }
                if user.is_empty() && pass.is_empty() {
                    // a bypassed address whose Host did not pass the bypass check, with no
                    // credentials (a *arr app left them empty): no session, nothing counted
                    tracing::warn!(
                        "Web UI: {} signed in without credentials, but its Host header keeps it from the bypass",
                        ctx.caller.ip
                    );
                    return Ok(Reply::text(StatusCode::OK, "Ok."));
                }
            }
            match web
                .auth
                .login(ctx.caller.ip, ctx.settings, &user, &pass)
                .await
            {
                Ok(sid) => {
                    let mut r = Reply::text(StatusCode::OK, "Ok.");
                    r.headers.push(ctx.caller.set_cookie(&sid));
                    Ok(r)
                }
                Err(auth::LoginError::Banned) => Err(ApiError(
                    StatusCode::FORBIDDEN,
                    "Your IP address has been banned after too many failed authentication attempts."
                        .into(),
                )),
                Err(auth::LoginError::Wrong) => {
                    tracing::warn!("Web UI: failed sign-in from {}", ctx.caller.ip);
                    Err(ApiError(StatusCode::UNAUTHORIZED, "Fails.".into()))
                }
            }
        }
        "logout" => {
            if let Some(auth::SessionKey::Sid(sid)) = &ctx.caller.session {
                web.auth.logout(sid);
            }
            let mut r = Reply::ok();
            r.headers.push((
                header::SET_COOKIE,
                format!(
                    "{}=; Max-Age=0; HttpOnly; SameSite=Strict; path=/",
                    ctx.caller.cookie
                ),
            ));
            Ok(r)
        }
        _ => Err(not_found("Endpoint does not exist")),
    }
}

// ---- sync -------------------------------------------------------------------------------------

/// The categories as qBittorrent lists them.
pub fn categories_json(state: &AppState) -> Map<String, Value> {
    state
        .engine
        .torrents_snapshot()
        .settings
        .categories
        .iter()
        .map(|c| (c.name.clone(), category_json(c)))
        .collect()
}

/// One category as qBittorrent 5.x writes it in `categories.json` (and its WebAPI answers),
/// with BoltTorrent's own options after: speed limits in bytes/s, tags and the masks that pick
/// it for new downloads.
fn category_json(c: &bolttorrent_core::Category) -> Value {
    use bolttorrent_core::{DownloadPath, LimitChoice};
    fn limit<T: Into<f64> + Copy>(l: LimitChoice<T>) -> Value {
        match l {
            LimitChoice::Global => json!(-2),
            LimitChoice::Unlimited => json!(-1),
            LimitChoice::Own(v) => json!(v.into()),
        }
    }
    let r = &c.rules;
    let download = match &r.download_path {
        DownloadPath::Global => Value::Null,
        DownloadPath::Off => Value::Bool(false),
        DownloadPath::Folder(f) => Value::String(f.display().to_string()),
    };
    let bytes = |kib: Option<u32>| kib.map_or(0, |k| u64::from(k) * 1024);
    json!({
        "name": c.name,
        "savePath": c.folder.as_ref().map(|f| f.display().to_string()).unwrap_or_default(),
        "download_path": download,
        "downloadPath": download,
        "ratio_limit": limit(r.share.ratio),
        "seeding_time_limit": limit(r.share.seed_time_mins),
        "inactive_seeding_time_limit": limit(r.share.inactive_mins),
        "share_limit_action": qb::action_name(r.share.action),
        "share_limits_mode": match r.share.match_all {
            None => "Default",
            Some(true) => "MatchAll",
            Some(false) => "MatchAny",
        },
        "upLimit": bytes(r.up_limit_kib),
        "dlLimit": bytes(r.down_limit_kib),
        "tags": r.tags,
        "autoNames": r.auto.names.join("\n"),
        "autoFiles": r.auto.files.join("\n"),
    })
}

/// Every tag: those created through the WebAPI and those in use.
pub fn all_tags(state: &AppState) -> Vec<String> {
    let mut tags = state.webui.tags.lock().clone();
    for t in &state.engine.torrents_snapshot().torrents {
        for tag in &t.tags {
            if !tags.iter().any(|x| x == tag) {
                tags.push(tag.clone());
            }
        }
    }
    tags.sort_by_key(|t| t.to_lowercase());
    tags
}

/// (upload, download) limits in effect, bytes per second; 0 = none.
pub fn global_limits(state: &AppState) -> (u64, u64, bool) {
    let snap = state.engine.torrents_snapshot();
    let s = &snap.settings;
    let quiet = s.speed_mode == SpeedMode::Quiet;
    let (up, down) = if quiet {
        quiet_limits(state)
    } else {
        (s.upload_limit_kib, s.download_limit_kib)
    };
    let b = |k: Option<u32>| k.map_or(0, |k| u64::from(k) * 1024);
    (b(up), b(down), quiet)
}

/// (upload, download) limits of Quiet mode as they act, KiB/s, also while none is set: then the
/// upload is held to config.toml's `quiet_upload_kib` and the download to its usual limit.
pub fn quiet_limits(state: &AppState) -> (Option<u32>, Option<u32>) {
    let snap = state.engine.torrents_snapshot();
    let s = &snap.settings;
    let some = |k: Option<u32>| k.filter(|&k| k > 0);
    let up = s.alt.up_kib.unwrap_or_else(|| {
        let q = state.engine.config().quiet_upload_kib;
        some(s.upload_limit_kib).map_or(q, |f| f.min(q))
    });
    (some(Some(up)), some(s.alt.down_kib.or(s.download_limit_kib)))
}

/// The status bar data (`transfer/info`, `server_state`).
pub fn server_state(state: &AppState) -> Map<String, Value> {
    let snap = state.engine.torrents_snapshot();
    let stats = state.engine.session_stats();
    let (up_limit, down_limit, quiet) = global_limits(state);
    let (days, archive) = state.engine.daily();
    let (mut all_up, mut all_down) = (archive.up, archive.down);
    for (_, d) in &days {
        all_up = all_up.saturating_add(d.up);
        all_down = all_down.saturating_add(d.down);
    }
    let ratio = if all_down == 0 {
        0.0
    } else {
        all_up as f64 / all_down as f64
    };
    let dir = state.settings.lock().download_dir.clone();
    let free = crate::sys::free_space(std::path::Path::new(&dir)).unwrap_or(0);
    let connection = if !snap.intake_link.is_up() && !snap.link.is_up() {
        "disconnected"
    } else if stats.incoming > 0 {
        "connected"
    } else {
        "firewalled"
    };
    let external = state
        .engine
        .net_extras()
        .status
        .natpmp_external_ip
        .unwrap_or_default();
    let cache = &stats.read_cache;
    // qBittorrent's way: a percentage as a string, "0" when there is nothing to tell.
    let percent = |v: f64| {
        if v > 0.0 {
            format!("{v:.2}")
        } else {
            "0".to_owned()
        }
    };
    let average_queue_ms = stats
        .io_wait_us_total
        .checked_div(stats.io_started_jobs)
        .map_or(0, |us| us / 1000);
    let v = json!({
        "alltime_dl": all_down,
        "alltime_ul": all_up,
        "average_time_queue": average_queue_ms,
        "connection_status": connection,
        "dht_nodes": stats.dht.map_or(0, |d| d.nodes),
        "dl_info_data": stats.downloaded_bytes,
        "dl_info_speed": snap.total_down_speed_bps,
        "dl_rate_limit": down_limit,
        "free_space_on_disk": free,
        "global_ratio": format!("{ratio:.2}"),
        "last_external_address_v4": external,
        "last_external_address_v6": "",
        "queued_io_jobs": stats.io_queued_jobs,
        "queueing": true,
        // Requests for blocks answered from memory, and read past the cache because its RAM
        // was taken, of all requests (issue #37). A miss is neither.
        "read_cache_hits": percent(cache.hit_percent()),
        "read_cache_overload": percent(cache.overload_percent()),
        "refresh_interval": 1500,
        "total_buffers_size": 0,
        "total_peer_connections": stats.peers_live,
        "total_queued_size": stats.io_queued_bytes,
        "total_wasted_session": 0,
        "up_info_data": stats.uploaded_bytes,
        "up_info_speed": snap.total_up_speed_bps,
        "up_rate_limit": up_limit,
        "use_alt_speed_limits": quiet,
        // qBittorrent 5.3: true while the session is paused
        "session_state": state.engine.session_paused(None),
        "write_cache_overload": "0",
        // BoltTorrent's own: the download session's start with its list (thousands of torrents
        // take minutes), or null. qBittorrent clients skip keys they do not know.
        "bolt_startup": snap.startup.as_ref().map(startup_json),
        "bolt_read_cache": read_cache_json(cache),
        // BoltTorrent's own (issue #37): the DHT of each session, or null while it is off.
        "bolt_dht": stats.dht.as_ref().map(dht_json),
    });
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// `bolt_read_cache` (issue #37): the cache of blocks read for peers, both sessions together.
/// `mode`: how much is read at once (`bolttorrent_read_mode`). Requests are counted once each,
/// as a hit (`coalesced`: those that waited for another peer's read), a miss or a bypass (the
/// cache's RAM was taken); `reads` are the disk reads made for them and `read` their bytes;
/// `wasted`: bytes read that no request used; `resident` and `reserved`: bytes held now and
/// taken by running reads, together never more than `capacity` (0: the cache is off).
fn read_cache_json(c: &bolttorrent_core::ReadCacheStats) -> Value {
    json!({
        "enabled": c.capacity_bytes > 0,
        "mode": c.mode,
        "capacity": c.capacity_bytes,
        "window": c.window_bytes,
        "hits": c.hits,
        "coalesced": c.coalesced,
        "misses": c.misses,
        "bypassed": c.bypassed,
        "evictions": c.evictions,
        "invalidations": c.invalidations,
        "resident": c.resident_bytes,
        "reserved": c.reserved_bytes,
        "requested": c.requested_bytes,
        "read": c.read_bytes,
        "reads": c.reads,
        "wasted": c.wasted_bytes,
    })
}

/// `bolt_startup` (issue #12): the step ("opening", "loading", "checking"), how far it got
/// (`done` of `total`, `progress` 0..1), seconds left (`eta`, null until it can be told), the
/// torrent it is at, and how many torrents wait to load, wait for their check, are being
/// checked, are ready and are seeding.
fn startup_json(s: &bolttorrent_core::Startup) -> Value {
    use bolttorrent_core::StartupStep;
    json!({
        "step": match s.step {
            StartupStep::Opening => "opening",
            StartupStep::Loading => "loading",
            StartupStep::Checking => "checking",
        },
        "done": s.done,
        "total": s.total,
        "progress": match s.step {
            StartupStep::Opening => 0.0,
            _ => s.done.min(s.total) as f64 / s.total.max(1) as f64,
        },
        "eta": s.eta_secs,
        "current": s.current,
        "waiting_to_load": s.load_waiting,
        "waiting_for_check": s.check_waiting,
        "checking": s.checking,
        "ready": s.ready,
        "seeding": s.seeding,
    })
}

/// `bolt_dht` (issue #37): the nodes and the port as in `dht_nodes`, then Intake's and Air's DHT
/// apart (null for a session without one): its state, nodes and buckets of each address family, the
/// torrents searched for, the lookups asking now (a lookup is one info hash in one address
/// family), the rounds since the start and of them those started by hand, and the UDP datagrams
/// with their bytes.
fn dht_json(d: &bolttorrent_core::DhtStats) -> Value {
    let part = |p: &bolttorrent_core::DhtPart| {
        json!({
            // "no_nodes": it looks for its first nodes and can find no peers yet
            "state": if p.nodes_v4 + p.nodes_v6 > 0 { "working" } else { "no_nodes" },
            "nodes_v4": p.nodes_v4,
            "nodes_v6": p.nodes_v6,
            "buckets_v4": p.buckets_v4,
            "buckets_v6": p.buckets_v6,
            "searched_hashes": p.searched,
            "lookups_running": p.lookups_running,
            "lookup_rounds": p.rounds,
            "manual_rounds": p.manual_rounds,
            "sent_bytes": p.sent_bytes,
            "sent_packets": p.sent_packets,
            "received_bytes": p.received_bytes,
            "received_packets": p.received_packets,
        })
    };
    json!({
        "port": d.port,
        "nodes": d.nodes,
        "outstanding_requests": d.outstanding_requests,
        "intake": d.intake.as_ref().map(part),
        "air": d.air.as_ref().map(part),
    })
}

/// What the list needs of each torrent besides its row, by info hash.
type Infos = HashMap<String, Arc<qb::StaticInfo>>;

/// Every torrent as qBittorrent shows it, by hash; also updates `last_activity`.
pub fn torrents_map(state: &AppState) -> Map<String, Value> {
    let snap = state.engine.torrents_snapshot();
    let infos = qb::static_infos(state, &snap.torrents);
    list_json(&snap.torrents, &infos, &mut state.webui.activity.lock(), qb::unix_now())
}

fn list_json(
    torrents: &[TorrentRow],
    infos: &Infos,
    activity: &mut HashMap<String, u64>,
    now: u64,
) -> Map<String, Value> {
    let ranks = qb::queue_ranks(torrents);
    let here: HashSet<&str> = torrents.iter().map(|t| t.info_hash.as_str()).collect();
    activity.retain(|h, _| here.contains(h.as_str()));
    let nothing = Arc::default();
    let mut out = Map::new();
    for t in torrents {
        let last = activity.entry(t.info_hash.clone()).or_default();
        *last = qb::last_activity(t, *last, now);
        let info = infos.get(&t.info_hash).unwrap_or(&nothing);
        let prio = ranks.get(&t.info_hash).copied().unwrap_or(0);
        out.insert(
            t.info_hash.clone(),
            Value::Object(qb::torrent_json(t, info, prio, *last, now)),
        );
    }
    out
}

/// Tracker URL → hashes of the torrents that use it (`maindata.trackers`).
fn trackers_map(torrents: &[TorrentRow], infos: &Infos) -> Map<String, Value> {
    let mut out: Map<String, Value> = Map::new();
    for t in torrents {
        for url in infos.get(&t.info_hash).iter().flat_map(|i| &i.trackers) {
            let entry = out.entry(url.clone()).or_insert_with(|| json!([]));
            if let Value::Array(a) = entry {
                a.push(json!(t.info_hash));
            }
        }
    }
    out
}

fn main_data(state: &AppState) -> Value {
    let snap = state.engine.torrents_snapshot();
    let infos = qb::static_infos(state, &snap.torrents);
    let now = qb::unix_now();
    json!({
        "torrents": list_json(&snap.torrents, &infos, &mut state.webui.activity.lock(), now),
        "categories": categories_json(state),
        "tags": all_tags(state),
        "server_state": server_state(state),
        "trackers": trackers_map(&snap.torrents, &infos),
    })
}

/// Fields that only tell the time: they move while nothing happens to the torrent.
const CLOCKS: [&str; 5] = [
    "last_activity",
    "reannounce",
    "seeding_time",
    "seen_complete",
    "time_active",
];
/// How far a clock may go before it is worth sending on its own, seconds.
const CLOCK_SLACK: u64 = 60;

/// A torrent whose clocks alone went on keeps the ones the client has: a long list at rest
/// would else be sent again with every poll. They go out with the torrent's next real change,
/// or once they are a minute off.
fn hold_clocks(old: &Value, new: &mut Value) {
    let (Some(old), Some(new)) = (
        old.get("torrents").and_then(Value::as_object),
        new.get_mut("torrents").and_then(Value::as_object_mut),
    ) else {
        return;
    };
    for (hash, now) in new {
        let (Some(Value::Object(was)), Value::Object(now)) = (old.get(hash), now) else {
            continue;
        };
        let close = |k: &str, a: &Value, b: &Value| {
            CLOCKS.contains(&k)
                && matches!((a.as_u64(), b.as_u64()), (Some(a), Some(b)) if a.abs_diff(b) < CLOCK_SLACK)
        };
        let at_rest = now
            .iter()
            .all(|(k, v)| was.get(k).is_some_and(|w| w == v || close(k, w, v)));
        if at_rest {
            for k in CLOCKS {
                if let Some(w) = was.get(k) {
                    now.insert(k.to_owned(), w.clone());
                }
            }
        }
    }
}

/// The fields of `new` that differ from `old`.
fn changed_fields(old: &Map<String, Value>, new: &Map<String, Value>) -> Map<String, Value> {
    new.iter()
        .filter(|(k, v)| old.get(*k) != Some(v))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// An object of objects (torrents, categories, peers): new or changed entries (each with
/// only its changed fields when `partial`), and the keys that went away.
fn diff_objects(
    old: Option<&Value>,
    new: Option<&Value>,
    partial: bool,
) -> (Map<String, Value>, Vec<Value>) {
    let empty = Map::new();
    let old = old.and_then(Value::as_object).unwrap_or(&empty);
    let new = new.and_then(Value::as_object).unwrap_or(&empty);
    let mut changed = Map::new();
    for (k, v) in new {
        match (old.get(k), v) {
            (Some(Value::Object(o)), Value::Object(n)) if partial => {
                let c = changed_fields(o, n);
                if !c.is_empty() {
                    changed.insert(k.clone(), Value::Object(c));
                }
            }
            (Some(o), n) if o == n => {}
            _ => {
                changed.insert(k.clone(), v.clone());
            }
        }
    }
    let removed = old
        .keys()
        .filter(|k| !new.contains_key(*k))
        .map(|k| json!(k))
        .collect();
    (changed, removed)
}

fn diff_lists(old: Option<&Value>, new: Option<&Value>) -> (Vec<Value>, Vec<Value>) {
    let empty = Vec::new();
    let old = old.and_then(Value::as_array).unwrap_or(&empty);
    let new = new.and_then(Value::as_array).unwrap_or(&empty);
    (
        new.iter().filter(|v| !old.contains(v)).cloned().collect(),
        old.iter().filter(|v| !new.contains(v)).cloned().collect(),
    )
}

/// `sync/maindata` between two states.
pub fn main_delta(old: &Value, new: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let (torrents, removed) = diff_objects(old.get("torrents"), new.get("torrents"), true);
    if !torrents.is_empty() {
        out.insert("torrents".into(), Value::Object(torrents));
    }
    if !removed.is_empty() {
        out.insert("torrents_removed".into(), Value::Array(removed));
    }
    let (cats, cats_removed) = diff_objects(old.get("categories"), new.get("categories"), false);
    if !cats.is_empty() {
        out.insert("categories".into(), Value::Object(cats));
    }
    if !cats_removed.is_empty() {
        out.insert("categories_removed".into(), Value::Array(cats_removed));
    }
    let (tags, tags_removed) = diff_lists(old.get("tags"), new.get("tags"));
    if !tags.is_empty() {
        out.insert("tags".into(), Value::Array(tags));
    }
    if !tags_removed.is_empty() {
        out.insert("tags_removed".into(), Value::Array(tags_removed));
    }
    let (trackers, trackers_removed) =
        diff_objects(old.get("trackers"), new.get("trackers"), false);
    if !trackers.is_empty() {
        out.insert("trackers".into(), Value::Object(trackers));
    }
    if !trackers_removed.is_empty() {
        out.insert("trackers_removed".into(), Value::Array(trackers_removed));
    }
    if let (Some(Value::Object(o)), Some(Value::Object(n))) =
        (old.get("server_state"), new.get("server_state"))
    {
        let c = changed_fields(o, n);
        if !c.is_empty() {
            out.insert("server_state".into(), Value::Object(c));
        }
    }
    out
}

/// Runs `f` on a thread that may take its time: a list of thousands of torrents is built,
/// compared and written out there, not on the threads every other request needs.
pub async fn off_thread(f: impl FnOnce() -> ApiResult + Send + 'static) -> ApiResult {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|e| {
        tracing::error!("Web UI: a request failed: {e}");
        Err(ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Internal Server Error".into(),
        ))
    })
}

/// Answers a sync call from the session's memory: the full data when the client's `rid` is
/// not the last one sent to it, else only what changed.
async fn sync_reply(
    ctx: &Ctx<'_>,
    key: &str,
    data: impl FnOnce() -> Value + Send + 'static,
    delta: fn(&Value, &mut Value) -> Map<String, Value>,
) -> ApiResult {
    let rid = ctx.p.i64("rid").unwrap_or(0);
    let memory = ctx.state.webui.auth.memory(ctx.caller.session.as_ref(), key);
    off_thread(move || {
        // two polls of one client wait for each other; nobody else does
        let mut mem = memory.lock();
        Ok(Reply::json(&answer_sync(&mut mem, rid, data(), delta)))
    })
    .await
}

fn answer_sync(
    mem: &mut auth::Memory,
    rid: i64,
    mut data: Value,
    delta: fn(&Value, &mut Value) -> Map<String, Value>,
) -> Value {
    let full = rid <= 0 || rid as u64 != mem.rid || mem.data.is_null();
    let mut out = if full {
        match data.clone() {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    } else {
        delta(&mem.data, &mut data)
    };
    mem.rid = mem.rid.wrapping_add(1).max(1);
    mem.data = data;
    out.insert("rid".into(), json!(mem.rid));
    if full {
        out.insert("full_update".into(), json!(true));
    }
    Value::Object(out)
}

/// qBittorrent's words for each peer flag (`flags_desc`).
fn flag_desc(flag: &str) -> Option<&'static str> {
    Some(match flag {
        "D" => "D = Currently downloading (interested and not choked)",
        "d" => "d = Our client is interested, but peer is choking",
        "U" => "U = Currently uploading (interested and not choked)",
        "u" => "u = Peer is interested, but we are choking",
        "K" => "K = Peer is unchoking us, but we're not interested",
        "?" => "? = We unchoked peer, but peer is not interested",
        "I" => "I = Incoming connection",
        "E" => "E = Encrypted traffic",
        "H" => "H = Peer from DHT",
        "X" => "X = Peer from PEX",
        "L" => "L = Peer from LSD",
        "P" => "P = μTP",
        _ => return None,
    })
}

fn peers_data(state: &Arc<AppState>, t: &TorrentRow) -> Value {
    let mut peers = Map::new();
    let mut reconnecting = Map::new();
    // With the country and host name when Settings ask for them, as the window shows them.
    let services = crate::Services {
        state: state.clone(),
    };
    for p in services.peers(&t.info_hash).unwrap_or_default() {
        if let Some(secs) = p.reconnect_in {
            reconnecting.insert(p.addr.clone(), json!(secs));
        }
        if p.state != "live" {
            continue;
        }
        let (ip, port) = match p.addr.parse::<std::net::SocketAddr>() {
            Ok(a) => (a.ip().to_string(), a.port()),
            Err(_) => (p.addr.clone(), 0),
        };
        let desc: Vec<&str> = p.flags.split_whitespace().filter_map(flag_desc).collect();
        let code = p.country.clone().unwrap_or_default();
        peers.insert(
            p.addr.clone(),
            json!({
                "client": p.client.clone().unwrap_or_default(),
                "connection": if p.conn_kind.as_deref() == Some("utp") { "μTP" } else { "BT" },
                // BoltTorrent knows the code only; the code stands in for the name.
                "country": code.to_ascii_uppercase(),
                "country_code": code.to_ascii_lowercase(),
                "dl_speed": p.down_bps,
                "downloaded": p.downloaded_bytes,
                "files": p.files.join("\n"),
                "flags": p.flags,
                "flags_desc": desc.join("\n"),
                "host_name": p.host.clone().unwrap_or_default(),
                "ip": ip,
                "port": port,
                "peer_id_client": "",
                "progress": p.progress.unwrap_or(0.0),
                "relevance": p.relevance.unwrap_or(0.0),
                "contribution": p.contribution,
                "up_speed": p.up_bps,
                "uploaded": p.uploaded_bytes,
            }),
        );
    }
    json!({ "peers": peers, "show_flags": true, RECONNECTING: reconnecting })
}

/// Issue #51: the peers that dropped off and are called back, with the seconds left. Beside
/// qBittorrent's `peers`, whose clients take everyone in it for connected.
const RECONNECTING: &str = "bolttorrent_reconnecting";

fn peers_delta(old: &Value, new: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let (peers, removed) = diff_objects(old.get("peers"), new.get("peers"), true);
    if !peers.is_empty() {
        out.insert("peers".into(), Value::Object(peers));
    }
    if !removed.is_empty() {
        out.insert("peers_removed".into(), Value::Array(removed));
    }
    out.insert("show_flags".into(), json!(true));
    // Whole each time: every number in it changes with every second.
    out.insert(RECONNECTING.into(), new.get(RECONNECTING).cloned().unwrap_or_default());
    out
}

async fn sync_call(ctx: &Ctx<'_>, name: &str) -> ApiResult {
    let state = ctx.state.clone();
    match name {
        "maindata" => {
            sync_reply(ctx, "main", move || main_data(&state), |old, new| {
                hold_clocks(old, new);
                main_delta(old, new)
            })
            .await
        }
        "torrentPeers" => {
            let t = ctx.torrent()?;
            let key = format!("peers:{}", t.info_hash);
            sync_reply(ctx, &key, move || peers_data(&state, &t), |old, new| {
                peers_delta(old, new)
            })
            .await
        }
        _ => Err(not_found("Endpoint does not exist")),
    }
}

// ---- transfer ---------------------------------------------------------------------------------

/// bytes/s → KiB/s for the engine; 0 or less = none.
pub fn to_kib(bytes: i64) -> Option<u32> {
    (bytes > 0).then(|| u32::try_from(((bytes as u64) / 1024).max(1)).unwrap_or(u32::MAX))
}

async fn transfer_call(ctx: &Ctx<'_>, name: &str) -> ApiResult {
    let engine = &ctx.state.engine;
    let snap = engine.torrents_snapshot();
    let s = &snap.settings;
    let quiet = s.speed_mode == SpeedMode::Quiet;
    match name {
        "info" => {
            let all = server_state(ctx.state);
            let keep = [
                "dl_info_speed",
                "dl_info_data",
                "up_info_speed",
                "up_info_data",
                "dl_rate_limit",
                "up_rate_limit",
                "dht_nodes",
                "connection_status",
                "last_external_address_v4",
                "last_external_address_v6",
                "bolt_startup",
                "bolt_read_cache",
                "bolt_dht",
            ];
            let out: Map<String, Value> = all
                .into_iter()
                .filter(|(k, _)| keep.contains(&k.as_str()))
                .collect();
            Ok(Reply::json(&out))
        }
        "speedLimitsMode" => Ok(Reply::text(StatusCode::OK, if quiet { "1" } else { "0" })),
        "speedHistory" => Ok(Reply::json(&super::look::speed_history(ctx.state))),
        "toggleSpeedLimitsMode" => {
            engine
                .set_speed_mode(if quiet {
                    SpeedMode::Full
                } else {
                    SpeedMode::Quiet
                })
                .await?;
            Ok(Reply::ok())
        }
        "setSpeedLimitsMode" => {
            let on = ctx
                .p
                .bool("mode")
                .ok_or_else(|| bad("Missing required parameter: 'mode'"))?;
            engine
                .set_speed_mode(if on {
                    SpeedMode::Quiet
                } else {
                    SpeedMode::Full
                })
                .await?;
            Ok(Reply::ok())
        }
        "downloadLimit" => Ok(Reply::text(
            StatusCode::OK,
            global_limits(ctx.state).1.to_string(),
        )),
        "uploadLimit" => Ok(Reply::text(
            StatusCode::OK,
            global_limits(ctx.state).0.to_string(),
        )),
        "setDownloadLimit" | "setUploadLimit" => {
            let limit = ctx
                .p
                .i64("limit")
                .ok_or_else(|| bad("Missing required parameter: 'limit'"))?;
            let down = name == "setDownloadLimit";
            if quiet {
                let (mut up, mut dn) = (s.alt.up_kib, s.alt.down_kib);
                if down {
                    dn = to_kib(limit);
                } else {
                    up = to_kib(limit);
                }
                engine.set_alt_limits(up, dn).await?;
            } else {
                let (mut up, mut dn) = (s.upload_limit_kib, s.download_limit_kib);
                if down {
                    dn = to_kib(limit);
                } else {
                    up = to_kib(limit);
                }
                engine.set_limits(up, dn).await?;
            }
            Ok(Reply::ok())
        }
        "getSpeedLimits" => {
            let b = |k: Option<u32>| k.map_or(0, |k| u64::from(k) * 1024);
            let (alt_up, alt_down) = quiet_limits(ctx.state);
            Ok(Reply::json(&json!({
                "up_limit": b(s.upload_limit_kib),
                "dl_limit": b(s.download_limit_kib),
                "alt_up_limit": b(alt_up),
                "alt_dl_limit": b(alt_down),
            })))
        }
        "setSpeedLimits" => {
            let pick = |key: &str, cur: Option<u32>| match ctx.p.i64(key) {
                Some(v) => to_kib(v),
                None => cur,
            };
            let up = pick("up_limit", s.upload_limit_kib);
            let dn = pick("dl_limit", s.download_limit_kib);
            // the numbers shown sent back: what was not set stays so
            let (shown_up, shown_dn) = quiet_limits(ctx.state);
            let keep = |new: Option<u32>, shown, set| if new == shown { set } else { new };
            let alt_up = keep(pick("alt_up_limit", shown_up), shown_up, s.alt.up_kib);
            let alt_dn = keep(pick("alt_dl_limit", shown_dn), shown_dn, s.alt.down_kib);
            engine.set_limits(up, dn).await?;
            engine.set_alt_limits(alt_up, alt_dn).await?;
            Ok(Reply::ok())
        }
        "banPeers" => {
            let peers = pipe_list(ctx.need("peers")?);
            for p in peers {
                engine.ban_peer(&p).await?;
            }
            Ok(Reply::ok())
        }
        // qBittorrent 5.3: the whole session (Air and Intake); resuming starts exactly what the
        // pause stopped. 204 whether anything changed or not, as in qBittorrent.
        "pauseSession" | "resumeSession" => {
            ctx.services()
                .pause_session(None, name == "pauseSession")
                .await?;
            Ok(Reply::new(StatusCode::NO_CONTENT, "text/plain", ""))
        }
        _ => Err(not_found("Endpoint does not exist")),
    }
}

// ---- log --------------------------------------------------------------------------------------

fn log_call(ctx: &Ctx, name: &str) -> ApiResult {
    let last = ctx.p.i64("last_known_id").unwrap_or(-1);
    match name {
        // BoltTorrent's own (issue #37): with `hash` and/or `peer`, the journal of that torrent
        // and that peer instead of the program's log; ids are the journal's own.
        "main" if ctx.p.text("hash").is_some() || ctx.p.text("peer").is_some() => {
            torrent_log(ctx, last)
        }
        "main" => {
            let on = |k: &str| ctx.p.bool(k).unwrap_or(true);
            let (normal, info, warning, critical) =
                (on("normal"), on("info"), on("warning"), on("critical"));
            let out: Vec<Value> = ctx
                .state
                .logging
                .buffer
                .numbered()
                .into_iter()
                .filter(|(id, _)| *id as i64 > last)
                .filter_map(|(id, l)| {
                    let kind = match l.level {
                        "ERROR" | "error" => 8,
                        "WARN" | "warn" => 4,
                        "INFO" | "info" => 1,
                        _ => 2,
                    };
                    let shown = match kind {
                        8 => critical,
                        4 => warning,
                        1 => normal,
                        _ => info,
                    };
                    shown.then(|| {
                        json!({
                            "id": id,
                            "message": l.text,
                            "timestamp": l.at_ms / 1000,
                            "type": kind,
                        })
                    })
                })
                .collect();
            Ok(Reply::json(&out))
        }
        // BoltTorrent keeps no list of blocked peers by connection
        "peers" => Ok(Reply::json(&json!([]))),
        _ => Err(not_found("Endpoint does not exist")),
    }
}

/// `log/main?hash=…&peer=…` (issue #37): the entries of one torrent, of one of its peers, or of
/// one peer in every torrent, with the level switches of `log/main`: `normal` is information,
/// `info` the detail, `warning`, `critical` the errors. A peer is `ip:port`, `[v6]:port`, an
/// address alone for all its connections, or an I2P address. Besides qBittorrent's fields each
/// entry has `bolt_topic` (tracker, dht, peer, ban, piece, torrent), `bolt_peer` and `bolt_hash`
/// (null for what happened to the whole tab, or before a torrent was known); the end of a DHT
/// search started by hand has `bolt_found` and `bolt_new`, the peers it found and those of them
/// the torrent did not know.
fn torrent_log(ctx: &Ctx, last: i64) -> ApiResult {
    use bolttorrent_core::{JournalEvent, JournalFilter, JournalLevel, LogEvent};
    let info_hash = match ctx.p.text("hash") {
        Some(_) => Some(ctx.torrent()?.info_hash.clone()),
        None => None,
    };
    let on = |k: &str| ctx.p.bool(k).unwrap_or(true);
    let filter = JournalFilter {
        info_hash,
        peer: ctx.p.text("peer").map(str::to_owned),
        after: u64::try_from(last).ok(),
        levels: [on("critical"), on("warning"), on("normal"), on("info")],
        ..Default::default()
    };
    let out: Vec<Value> = ctx
        .state
        .engine
        .torrent_log(&filter)
        .map_err(|e| bad(format!("{e:#}")))?
        .into_iter()
        .map(|l| {
            let mut line = json!({
                "id": l.id,
                "message": l.text(),
                "timestamp": l.at_ms / 1000,
                "type": match l.level {
                    JournalLevel::Error => 8,
                    JournalLevel::Warning => 4,
                    JournalLevel::Info => 1,
                    JournalLevel::Debug => 2,
                },
                "bolt_topic": l.topic.name(),
                "bolt_peer": l.peer,
                "bolt_hash": l.info_hash,
            });
            if let LogEvent::Session(JournalEvent::DhtSearchEnded { found, new }) = l.event {
                line["bolt_found"] = json!(found);
                line["bolt_new"] = json!(new);
            }
            line
        })
        .collect();
    Ok(Reply::json(&out))
}

#[cfg(test)]
mod tests {
    use bolttorrent_core::{Kind, SeedState, TrackerRow};

    use super::*;

    /// Issue #51: who is called back comes whole with every answer, and leaves with the last one.
    #[test]
    fn the_peers_called_back_are_told_beside_the_connected() {
        let peers = json!({ "1.2.3.4:5": { "ip": "1.2.3.4" } });
        let full = |calls: Value| json!({ "peers": peers, "show_flags": true, RECONNECTING: calls });
        let calls = json!({ "5.6.7.8:9": 40 });
        let delta = peers_delta(&full(json!({})), &full(calls.clone()));
        assert_eq!(delta.get(RECONNECTING), Some(&calls));
        assert!(!delta.contains_key("peers"), "nobody new is connected");
        let delta = peers_delta(&full(calls), &full(json!({})));
        assert_eq!(delta.get(RECONNECTING), Some(&json!({})));
    }

    /// A long start as remote clients see it (issue #12): its step, how far it got, the time
    /// left, the torrent it is at and where the torrents are.
    #[test]
    fn the_start_is_told_with_its_step_and_counts() {
        let start = bolttorrent_core::Startup {
            step: bolttorrent_core::StartupStep::Loading,
            done: 1250,
            total: 5000,
            eta_secs: Some(900),
            current: Some("Ubuntu".into()),
            load_waiting: 3750,
            check_waiting: 12,
            checking: 2,
            ready: 1100,
            seeding: 136,
        };
        assert_eq!(
            startup_json(&start),
            json!({
                "step": "loading", "done": 1250, "total": 5000, "progress": 0.25, "eta": 900,
                "current": "Ubuntu", "waiting_to_load": 3750, "waiting_for_check": 12,
                "checking": 2, "ready": 1100, "seeding": 136,
            })
        );
        let opening = bolttorrent_core::Startup { total: 5000, ..Default::default() };
        let v = startup_json(&opening);
        assert_eq!(v["step"], "opening");
        assert_eq!((&v["progress"], &v["eta"]), (&json!(0.0), &Value::Null));
    }

    #[test]
    fn maindata_delta_sends_only_changes() {
        let old = json!({
            "torrents": {"a": {"name": "A", "progress": 0.5}, "b": {"name": "B"}},
            "categories": {"x": {"name": "x", "savePath": ""}},
            "tags": ["t1"],
            "server_state": {"dl_info_speed": 1, "up_info_speed": 2},
            "trackers": {},
        });
        let new = json!({
            "torrents": {"a": {"name": "A", "progress": 0.75}, "c": {"name": "C"}},
            "categories": {"x": {"name": "x", "savePath": ""}, "y": {"name": "y", "savePath": "D:\\y"}},
            "tags": ["t2"],
            "server_state": {"dl_info_speed": 1, "up_info_speed": 3},
            "trackers": {},
        });
        let d = main_delta(&old, &new);
        assert_eq!(d["torrents"]["a"], json!({"progress": 0.75}));
        assert_eq!(d["torrents"]["c"], json!({"name": "C"}));
        assert_eq!(d["torrents_removed"], json!(["b"]));
        assert_eq!(
            d["categories"],
            json!({"y": {"name": "y", "savePath": "D:\\y"}})
        );
        assert!(d.get("categories_removed").is_none());
        assert_eq!(d["tags"], json!(["t2"]));
        assert_eq!(d["tags_removed"], json!(["t1"]));
        assert_eq!(d["server_state"], json!({"up_info_speed": 3}));
        assert!(d.get("trackers").is_none());
        assert!(main_delta(&new, &new).is_empty());
    }

    /// Thousands of torrents at rest: stopped, seeding to nobody, waiting for peers. A poll
    /// that finds nothing new sends none of them, whatever their clocks say.
    #[test]
    fn a_quiet_poll_of_a_long_list_sends_no_torrents() {
        const N: usize = 4000;
        const NOW: u64 = 1_800_000_000;
        // the list as the engine would show it `secs` after the first poll
        let rows = |secs: u64| -> Vec<TorrentRow> {
            (0..N)
                .map(|i| {
                    let mut t = TorrentRow {
                        record: bolttorrent_core::TorrentRecord {
                            info_hash: format!("{i:040x}"),
                            name: format!("Torrent number {i}"),
                            ..Default::default()
                        }
                        .into(),
                        added_unix: NOW - 1_000_000 + i as u64,
                        total_bytes: 1000,
                        selected_bytes: 1000,
                        kind: Kind::Intake,
                        ..Default::default()
                    };
                    match i % 4 {
                        0 | 1 => {
                            t.finished = true;
                            t.finished_unix = Some(t.added_unix + 60);
                            t.progress_bytes = 1000;
                            t.uploaded_bytes = 500;
                            t.seeding_secs = 5000;
                            t.idle_secs = 900;
                            t.state = SeedState::Paused;
                            if i % 4 == 1 {
                                t.state = SeedState::Seeding;
                                t.seeding_secs += secs;
                                t.idle_secs += secs;
                                t.trackers = vec![TrackerRow {
                                    host: "tracker.example".into(),
                                    seeders: None,
                                    leechers: None,
                                    last_ok_secs: Some(100 + secs),
                                    next_announce_secs: Some(1700 - secs),
                                    error: None,
                                    contacted: true,
                                    updating: false,
                                    warning: None,
                                    sent_peers: None,
                                }];
                            }
                        }
                        2 => t.state = SeedState::Paused,
                        _ => {
                            t.state = SeedState::Downloading;
                            t.stalled_secs = 100 + secs;
                        }
                    }
                    t
                })
                .collect()
        };
        let infos: Infos = HashMap::new();
        let mut activity = HashMap::new();
        let mut mem = auth::Memory::default();
        let mut poll = |rows: &[TorrentRow], rid: i64, secs: u64| {
            let data = json!({ "torrents": list_json(rows, &infos, &mut activity, NOW + secs) });
            answer_sync(&mut mem, rid, data, |old, new| {
                hold_clocks(old, new);
                main_delta(old, new)
            })
        };
        let first = poll(&rows(0), 0, 0);
        assert_eq!(first["full_update"], true);
        assert_eq!(first["torrents"].as_object().unwrap().len(), N);
        // quiet polls over a minute: nothing but the answer's number
        for (n, secs) in (1..).zip([1, 2, 3, 20, 59]) {
            let quiet = poll(&rows(secs), n, secs);
            assert_eq!(quiet, json!({ "rid": n + 1 }), "poll {n}");
        }
        // one torrent moves: it alone is sent, its clocks with it
        let mut moved = rows(59);
        moved[1].up_speed_bps = 10;
        let one = poll(&moved, 6, 59);
        let sent = one["torrents"].as_object().unwrap();
        assert_eq!(sent.len(), 1, "{one}");
        let sent = &sent[&moved[1].info_hash];
        assert_eq!(sent["upspeed"], 10);
        assert_eq!(sent["seeding_time"], 5059);
        assert!(sent.get("name").is_none());
        // the clocks of those that run are told once they are a minute off, and only they
        let later = poll(&rows(90), 7, 90);
        let sent = later["torrents"].as_object().unwrap();
        assert_eq!(sent.len(), N / 2, "the running half");
        for (hash, t) in sent.iter().filter(|(h, _)| **h != moved[1].info_hash) {
            for k in t.as_object().unwrap().keys() {
                assert!(CLOCKS.contains(&k.as_str()), "{hash}: {k}");
            }
        }
    }

    #[test]
    fn limits_in_kib() {
        assert_eq!(to_kib(0), None);
        assert_eq!(to_kib(-1), None);
        assert_eq!(to_kib(100), Some(1));
        assert_eq!(to_kib(1_048_576), Some(1024));
    }
}
