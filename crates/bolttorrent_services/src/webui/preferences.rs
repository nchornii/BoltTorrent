//! `app/preferences` and `app/setPreferences`: BoltTorrent's settings under qBittorrent's names.
//!
//! What each preference is stands in `table.rs`, a table for each group of settings;
//! `set_preferences_now` gives each group to the call the window uses. What BoltTorrent has no
//! setting for is told as qBittorrent's default (`fixed`), so clients show a complete page.

mod pref;
mod table;

use std::{collections::HashSet, sync::Arc};

use serde_json::{Map, Value, json};

use bolttorrent_core::{EncryptionMode, EngineOptions, EngineSettings, Kind};

use super::{
    api::{ApiError, ApiResult, Ctx, bad},
    http::Reply,
    password,
};
use crate::state::AppState;
use pref::{Pref, Taken};
use table::*;

/// `app/preferences`: every table, told.
pub fn preferences(state: &AppState) -> Map<String, Value> {
    fn add<T>(m: &mut Map<String, Value>, table: &[Pref<T>], now: &T, state: &AppState) {
        m.extend(table.iter().map(|p| (p.key.to_owned(), (p.tell)(now, state))));
    }
    let snap = state.engine.torrents_snapshot();
    let s = &snap.settings;
    let app = state.settings.lock().clone();
    let web = state.webui.settings.lock().clone();
    let mut m = fixed(state, s);
    add(&mut m, WINDOW, &app, state);
    add(&mut m, ALERTS, &state.alerts.for_window(), state);
    add(&mut m, RSS, &state.rss.options(), state);
    for table in [SPEED, QUIET, DISK, NETWORK, RATIO, OPTIONS, ALONE] {
        add(&mut m, table, s, state);
    }
    add(&mut m, ADDING, &s.adding, state);
    add(&mut m, I2P, &state.engine.i2p().settings, state);
    add(&mut m, BEHAVIOUR, &s.behaviour, state);
    add(&mut m, SHARE, &s.share, state);
    add(&mut m, RULES, &s.rules, state);
    add(&mut m, NET, &s.net, state);
    add(&mut m, WEB, &web, state);
    m
}

/// What only looks like a setting: qBittorrent's defaults, and what another line says already.
fn fixed(state: &AppState, s: &EngineSettings) -> Map<String, Value> {
    const OFF: &[&str] = &[
        "performance_warning",
        "delete_torrent_content_files",
        "use_unwanted_folder",
        "use_unwanted_folder_enabled",
        "use_subcategories",
        "use_category_paths_in_manual_mode",
        "remove_torrent_file_backup",
        "random_port",
        "proxy_rss",
        "proxy_misc",
        "ip_filter_trackers",
        "enable_multi_connections_from_same_ip",
        "enable_piece_extent_affinity",
        "enable_upload_suggestions",
        "enable_coalesce_read_write",
        "status_bar_external_ip",
    ];
    const ON: &[&str] = &[
        "proxy_torrents_only",
        "pex",
        "queueing_enabled",
        "enable_os_cache",
        "confirm_torrent_deletion",
        "confirm_torrent_recheck",
    ];
    const EMPTY: &[&str] = &["add_trackers_url_list", "web_ui_api_key", "current_interface_address"];
    const NUMBERS: &[(&str, u64)] = &[
        ("upnp_lease_duration", 0),
        ("rss_fetch_delay", 2),
        ("async_io_threads", 10),
        ("hashing_threads", 1),
        ("file_pool_size", 100),
        ("checking_memory_use", 32),
        // What is read for peers is kept for a minute at most.
        ("disk_cache_ttl", bolttorrent_core::READ_CACHE_TTL.as_secs()),
        ("disk_queue_size", 1024 * 1024),
        ("disk_io_type", 0),
        ("disk_io_read_mode", 1),
        ("disk_io_write_mode", 1),
        ("outgoing_ports_min", 0),
        ("outgoing_ports_max", 0),
        ("upload_choking_algorithm", 1),
        ("upload_slots_behavior", 0),
        ("utp_tcp_mixed_mode", 0),
        ("send_buffer_watermark", 500),
        ("send_buffer_low_watermark", 10),
        ("send_buffer_watermark_factor", 50),
        ("socket_backlog_size", 30),
        ("save_resume_data_interval", 60),
        ("refresh_interval", 1500),
        ("torrent_file_size_limit", 100 * 1024 * 1024),
    ];
    let watched = s.adding.watch.iter().map(|w| {
        let target = w.save_path.as_ref().map_or(json!(1), |p| json!(p.display().to_string()));
        (w.folder.display().to_string(), target)
    });
    let proxied = s.intake_proxy.is_some();
    let lang = crate::state::saved_lang(state.engine.data_dir());
    let one_time = state.webui.is_one_time(&state.webui.settings.lock().password_hash);
    let ours = [
        ("locale", json!(lang.as_deref().unwrap_or("en"))),
        // BoltTorrent's own: false while nobody chose a language, as on a new server. The built-in
        // page then keeps the browser's.
        ("bolttorrent_locale_chosen", json!(lang.is_some())),
        // The password was made for this run (issue #35): the page offers to set one that stays.
        ("bolttorrent_one_time_password", json!(one_time)),
        ("scan_dirs", Value::Object(watched.collect())),
        ("proxy_bittorrent", json!(proxied)),
        ("proxy_peer_connections", json!(proxied)),
        ("current_interface_name", text(&s.intake_adapter)),
    ];
    let named = |keys: &'static [&'static str], v: Value| keys.iter().map(move |k| (*k, v.clone()));
    named(OFF, json!(false))
        .chain(named(ON, json!(true)))
        .chain(named(EMPTY, json!("")))
        .chain(NUMBERS.iter().map(|(k, n)| (*k, json!(n))))
        .chain(ours)
        .map(|(k, v)| (k.to_owned(), v))
        .collect()
}

/// `app/setPreferences`: each group of keys with something new in it goes to the setting it
/// belongs to through the same call the window uses. Unknown keys are accepted and ignored.
/// A session that several of them restart (port, DHT, encryption, proxy…) restarts once, at
/// the end: each restart attaches the whole list again.
pub async fn set_preferences(ctx: &mut Ctx<'_>) -> ApiResult {
    let hold = ctx.state.engine.hold_restarts();
    let result = set_preferences_now(ctx).await;
    hold.finish().await;
    result
}

async fn set_preferences_now(ctx: &mut Ctx<'_>) -> ApiResult {
    let raw = ctx.need("json")?;
    let obj: Map<String, Value> = match serde_json::from_str(raw) {
        Ok(Value::Object(m)) => m,
        _ => return Err(bad("The preferences must be a JSON object")),
    };
    let j = Json::new(&obj, preferences(ctx.state));
    let state = ctx.state.clone();
    let engine = state.engine.clone();
    let services = ctx.services();
    let s = engine.torrents_snapshot().settings.clone();

    // ---- what may be refused is looked at before anything is changed
    if j.changed("max_active_downloads") && j.i64("max_active_downloads") == Some(0) {
        return Err(bad(
            "\"Downloads at once\" is at least 1, or -1 for no limit",
        ));
    }
    let web = new_web_settings(&state, &j).await?;

    if j.fresh(WINDOW) {
        services
            .edit_app_settings(|cur| {
                let next = j.take(WINDOW, cur).map_err(|e| anyhow::anyhow!(e.1))?;
                Ok(next.unwrap_or_else(|| cur.clone()))
            })
            .await
            .map_err(|e| bad(format!("{e:#}")))?;
    }
    if let Some(a) = j.take(ALERTS, &services.alerts())? {
        // An empty password from a form that never shows it keeps the saved one.
        let password = j.str("mail_notification_password").filter(|p| !p.is_empty());
        services.set_alerts(a, password).map_err(err)?;
    }
    if let Some(r) = j.take(RSS, &services.rss_options())? {
        services.rss_set_options(r).map_err(err)?;
    }
    if let Some(n) = j.take(SPEED, &s)? {
        engine.set_limits(n.upload_limit_kib, n.download_limit_kib).await.map_err(err)?;
    }
    if let Some(n) = j.take(QUIET, &s)? {
        engine.set_alt_limits(n.alt.up_kib, n.alt.down_kib).await.map_err(err)?;
    }
    if let Some(ad) = j.take(ADDING, &s.adding)? {
        engine.set_adding(ad).await.map_err(err)?;
    }
    if let Some(n) = j.take(DISK, &s)? {
        engine
            .set_disk_options(n.preallocate, n.incomplete_folder, n.incomplete_ext, n.move_completed_files)
            .await
            .map_err(err)?;
    }
    // BoltTorrent's own: the ending itself, a string beside qBittorrent's boolean (issue #37).
    if let Some(suffix) = j.str("bolttorrent_incomplete_files_ext")
        && suffix.trim() != s.incomplete_suffix
    {
        engine.set_incomplete_suffix(suffix).await.map_err(err)?;
    }

    // ---- Intake's network
    if let Some(port) = j.i64("listen_port")
        && s.intake_port.map(i64::from) != Some(port)
        && port > 0
    {
        // Intake's port alone: Air keeps its port and goes on seeding
        engine.set_intake_port(port).await.map_err(err)?;
    }
    if let Some(n) = j.take(NETWORK, &s)? {
        engine
            .set_network(Kind::Intake, n.intake_dht, n.intake_utp, n.intake_lsd, n.intake_upnp)
            .await
            .map_err(err)?;
    }
    if let Some(e) = j.i64("encryption")
        && encryption_number(s.intake_encryption) != e
    {
        let mode = match e {
            1 => EncryptionMode::Require,
            2 => EncryptionMode::Off,
            _ => EncryptionMode::Prefer,
        };
        engine.set_encryption(Kind::Intake, mode).await.map_err(err)?;
    }
    if let Some(name) = j.str("current_network_interface") {
        let want = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
        if want != s.intake_adapter {
            engine.set_intake_adapter(want).await.map_err(err)?;
        }
    }
    if let Some(i) = j.take(I2P, &engine.i2p().settings)? {
        engine.set_i2p(i).await.map_err(err)?;
    }

    // ---- queue and share limits
    if let Some(b) = j.take(BEHAVIOUR, &s.behaviour)?
        && b != s.behaviour
    {
        engine.set_behaviour(b).await.map_err(err)?;
    }
    if let Some(n) = j.i64("max_active_downloads")
        && j.changed("max_active_downloads")
    {
        let n = u32::try_from(n).map_or(ANY_DOWNLOADS, |n| n.clamp(1, ANY_DOWNLOADS));
        engine.set_max_active(n).await.map_err(err)?;
    }
    if let Some(n) = j.take(RATIO, &s)? {
        engine.set_default_ratio(n.default_ratio_limit).await.map_err(err)?;
    }
    if let Some(n) = j.take(OPTIONS, &s)? {
        let o = EngineOptions {
            peer_limit_global: n.peer_limit_global,
            peer_limit_default: n.peer_limit_default,
            max_active_seeds: n.max_active_seeds,
            default_seed_time_mins: n.default_seed_time_mins,
            move_completed_to: n.move_completed_to,
            blocklist: n.blocklist,
            intake_proxy: n.intake_proxy,
        };
        engine.set_engine_options(o).await.map_err(err)?;
    }
    if let Some(sh) = j.take(SHARE, &s.share)? {
        engine.set_share_settings(sh).await.map_err(err)?;
    }
    if let Some(r) = j.take(RULES, &s.rules)? {
        engine.set_peer_rules(r).await.map_err(err)?;
    }
    if let Some(n) = j.take(NET, &s.net)? {
        engine.set_net_extras(n).await.map_err(err)?;
    }
    if let Some(list) = j.str("banned_IPs")
        && j.changed("banned_IPs")
    {
        let want: Vec<String> = list
            .split(['\n', ',', ';'])
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        for ip in s.banned.iter().filter(|b| !want.contains(b)) {
            engine.unban_peer(ip).await.map_err(err)?;
        }
        for ip in want.iter().filter(|w| !s.banned.contains(w)) {
            engine.ban_peer(ip).await.map_err(err)?;
        }
    }

    // ---- the Web UI itself (its listener changes after this answer is sent)
    if let Some(change) = web {
        change.save().map_err(|e| bad(format!("{e:#}")))?;
        change.switch_later(std::time::Duration::from_millis(300));
    }
    let left = j.not_understood();
    if !left.is_empty() {
        tracing::info!(
            "Web UI: BoltTorrent has no setting for these, they were left as they are: {}",
            left.join(", ")
        );
    }
    Ok(Reply::ok())
}

/// The Web UI's own settings among the preferences, checked and with their listener ready; None
/// when there is nothing new.
async fn new_web_settings(
    state: &Arc<AppState>,
    j: &Json<'_>,
) -> Result<Option<super::Change>, ApiError> {
    if !(j.fresh(WEB) | j.changed("web_ui_password")) {
        return Ok(None);
    }
    // the slow hash first, on a blocking thread; the settings are read after it
    let new_hash = match j.str("web_ui_password").filter(|p| !p.is_empty()) {
        Some(p) => {
            password::validate_new(&p).map_err(|e| bad(format!("{e:#}")))?;
            Some(password::hash_blocking(p).await.map_err(err)?)
        }
        None => None,
    };
    super::prepare(state, super::Origin::Api, |w| {
        for p in WEB {
            (p.take)(w, j).map_err(|e| anyhow::anyhow!(e.1))?;
        }
        if let Some(h) = new_hash {
            w.password_hash = h;
        }
        Ok(())
    })
    .await
    .map(Some)
    .map_err(|e| bad(format!("{e:#}")))
}

fn err(e: anyhow::Error) -> ApiError {
    bad(bolttorrent_core::status::sanitize(&format!("{e:#}")))
}

/// Reads typed values out of the `json` of `setPreferences`.
struct Json<'a> {
    sent: &'a Map<String, Value>,
    /// `preferences` as they are. Many clients send the whole page back to change one thing on
    /// it; a value that says what is there already changes nothing. Some of ours cannot be said
    /// in qBittorrent's terms (a schedule for Monday, Wednesday and Friday, `socks5h`, a limit
    /// nobody set) and would be lost with the first such save.
    now: Map<String, Value>,
    /// The keys asked for: what is left was not understood.
    known: parking_lot::Mutex<HashSet<&'static str>>,
}

impl<'a> Json<'a> {
    fn new(sent: &'a Map<String, Value>, now: Map<String, Value>) -> Self {
        Self {
            sent,
            now,
            known: parking_lot::Mutex::default(),
        }
    }

    /// Sent, and not what is there already.
    fn changed(&self, k: &'static str) -> bool {
        self.known.lock().insert(k);
        self.differs(k)
    }

    fn differs(&self, k: &str) -> bool {
        let text = |v: &Value| match v {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        match (self.sent.get(k), self.now.get(k)) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(new), Some(now)) => {
                new != now
                    && text(new) != text(now)
                    && !matches!((new.as_f64(), now.as_f64()), (Some(a), Some(b)) if a == b)
            }
        }
    }

    /// One of them was sent with something new.
    fn any(&self, keys: &[&'static str]) -> bool {
        keys.iter().filter(|k| self.changed(k)).count() > 0
    }

    /// One of the table's was sent with something new.
    fn fresh<T>(&self, table: &[Pref<T>]) -> bool {
        table.iter().filter(|p| self.changed(p.key)).count() > 0
    }

    /// `now` with what was sent of the table; None when nothing of it is new.
    fn take<T: Clone>(&self, table: &[Pref<T>], now: &T) -> Result<Option<T>, ApiError> {
        if !self.fresh(table) {
            return Ok(None);
        }
        let mut next = now.clone();
        for p in table {
            (p.take)(&mut next, self)?;
        }
        Ok(Some(next))
    }

    /// Changes to keys nothing here reads.
    fn not_understood(&self) -> Vec<&str> {
        let known = self.known.lock();
        self.sent
            .keys()
            .map(String::as_str)
            .filter(|k| !known.contains(k) && self.differs(k))
            .collect()
    }

    fn get(&self, k: &'static str) -> Option<&Value> {
        self.known.lock().insert(k);
        self.sent.get(k)
    }
    fn bool(&self, k: &'static str) -> Option<bool> {
        match self.get(k)? {
            Value::Bool(b) => Some(*b),
            Value::Number(n) => n.as_i64().map(|n| n != 0),
            Value::String(s) => match s.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }
    fn i64(&self, k: &'static str) -> Option<i64> {
        match self.get(k)? {
            Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    fn f64(&self, k: &'static str) -> Option<f64> {
        match self.get(k)? {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    fn str(&self, k: &'static str) -> Option<String> {
        match self.get(k)? {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }

    fn with_bool(&self, k: &'static str, set: impl FnOnce(bool)) -> Taken {
        if let Some(v) = self.bool(k) {
            set(v);
        }
        Ok(())
    }
    fn with_i64(&self, k: &'static str, set: impl FnOnce(i64)) -> Taken {
        if let Some(v) = self.i64(k) {
            set(v);
        }
        Ok(())
    }
    fn with_str(&self, k: &'static str, set: impl FnOnce(&str)) -> Taken {
        if let Some(v) = self.str(k) {
            set(&v);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name in two tables would be told by one and taken by the other.
    #[tokio::test]
    async fn every_preference_stands_in_one_place() {
        let dir = tempfile::tempdir().unwrap();
        let state = crate::testserver::offline_state(dir.path());
        let mut keys: Vec<String> =
            fixed(&state, &state.engine.snapshot().settings).into_iter().map(|(k, _)| k).collect();
        fn add<T>(keys: &mut Vec<String>, table: &[Pref<T>]) {
            keys.extend(table.iter().map(|p| p.key.to_owned()));
        }
        add(&mut keys, WINDOW);
        add(&mut keys, ALERTS);
        add(&mut keys, RSS);
        for table in [SPEED, QUIET, DISK, NETWORK, RATIO, OPTIONS, ALONE] {
            add(&mut keys, table);
        }
        add(&mut keys, ADDING);
        add(&mut keys, I2P);
        add(&mut keys, BEHAVIOUR);
        add(&mut keys, SHARE);
        add(&mut keys, RULES);
        add(&mut keys, NET);
        add(&mut keys, WEB);
        keys.sort();
        // In the order they were put in, when a crate built with this one asks serde_json for that.
        let mut told: Vec<String> = preferences(&state).into_iter().map(|(k, _)| k).collect();
        told.sort();
        assert_eq!(keys, told);
    }
}
