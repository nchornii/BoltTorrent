//! `app/*`: versions, the default folder, network interfaces, shutdown, copies of the settings.
//! Its preferences are in `preferences.rs`.

use std::path::PathBuf;

use hyper::StatusCode;
use serde_json::{Value, json};

use super::{
    QBT_VERSION, WEBAPI_VERSION,
    api::{ApiResult, Ctx, bad, not_found},
    http::Reply,
    preferences::{preferences, set_preferences},
};
use crate::{BackupPart, BackupParts, BackupSource, BackupTake};

pub async fn call(ctx: &mut Ctx<'_>, name: &str) -> ApiResult {
    match name {
        "version" => Ok(Reply::text(StatusCode::OK, QBT_VERSION)),
        "webapiVersion" => Ok(Reply::text(StatusCode::OK, WEBAPI_VERSION)),
        "buildInfo" => Ok(Reply::json(&json!({
            "qt": "",
            "libtorrent": "rqbit 9.1 (BoltTorrent)",
            "boost": "",
            "openssl": "rustls",
            "zlib": "",
            "bitness": if cfg!(target_pointer_width = "64") { 64 } else { 32 },
            "platform": std::env::consts::OS,
            "app": format!("BoltTorrent {}", env!("CARGO_PKG_VERSION")),
        }))),
        "processInfo" => Ok(Reply::json(&json!({ "launch_time": launch_time() }))),
        "shutdown" => {
            tracing::info!("Web UI: {} asked BoltTorrent to quit", ctx.caller.ip);
            let _ = ctx.state.events.send(crate::ServiceEvent::ExitRequested);
            Ok(Reply::ok())
        }
        "preferences" => Ok(Reply::json(&preferences(ctx.state))),
        "setPreferences" => set_preferences(ctx).await,
        "exportSettings" => export_settings(ctx).await,
        "importSettings" => import_settings(ctx).await,
        "windowLook" => Ok(Reply::json(&super::look::window_look(ctx.state.engine.data_dir()))),
        "defaultSavePath" => Ok(Reply::text(
            StatusCode::OK,
            ctx.state.settings.lock().download_dir.clone(),
        )),
        "getFreeSpaceAtPath" => {
            let path = ctx.p.text("path").unwrap_or("").to_owned();
            let free = crate::sys::free_space(std::path::Path::new(&path)).unwrap_or(0);
            Ok(Reply::text(StatusCode::OK, free.to_string()))
        }
        "networkInterfaceList" => {
            let list: Vec<Value> = ctx
                .state
                .engine
                .adapters()
                .unwrap_or_default()
                .into_iter()
                .map(|a| json!({ "name": a.name, "value": a.name }))
                .collect();
            Ok(Reply::json(&list))
        }
        "networkInterfaceAddressList" => {
            let iface = ctx.p.text("iface").unwrap_or("");
            let list: Vec<String> = ctx
                .state
                .engine
                .adapters()
                .unwrap_or_default()
                .into_iter()
                .filter(|a| iface.is_empty() || a.name.eq_ignore_ascii_case(iface))
                .filter_map(|a| a.ipv4.map(|ip| ip.to_string()))
                .collect();
            Ok(Reply::json(&list))
        }
        // BoltTorrent does not send cookies when it fetches .torrent links: none are kept
        "cookies" => Ok(Reply::json(&json!([]))),
        "setCookies" => {
            let raw = ctx.p.get("cookies").unwrap_or("[]");
            match serde_json::from_str::<Value>(raw) {
                Ok(Value::Array(_)) => Ok(Reply::ok()),
                _ => Err(bad("Request was not a valid json array of cookie objects")),
            }
        }
        // qBittorrent 5.3: a test message with the saved settings.
        "sendTestEmail" => {
            let services = ctx.services();
            let mail = services.alerts().mail;
            services
                .send_test_mail(mail, None)
                .await
                .map_err(|e| super::api::conflict(format!("{e:#}")))?;
            Ok(Reply::ok())
        }
        _ => Err(not_found("Endpoint does not exist")),
    }
}

fn launch_time() -> u64 {
    static START: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *START.get_or_init(super::qb::unix_now)
}

/// The parts of a copy of the settings named by `parts` (`settings,tags`); None when it is missing.
fn backup_parts(ctx: &Ctx<'_>) -> Result<Option<BackupParts>, super::api::ApiError> {
    let Some(names) = ctx.p.text("parts") else {
        return Ok(None);
    };
    let of = |name: &str| {
        let known = BackupPart::ALL.into_iter().find(|p| p.name() == name);
        known.ok_or_else(|| {
            let all: Vec<&str> = BackupPart::ALL.iter().map(|p| p.name()).collect();
            bad(format!("\"{name}\" is no part of the settings: use {}", all.join(", ")))
        })
    };
    let names = names.split([',', '|']).map(str::trim).filter(|n| !n.is_empty());
    names.map(of).collect::<Result<_, _>>().map(Some)
}

/// BoltTorrent's own call: the file of the window's "Export settings" (`parts`: all but the
/// torrents when missing). It never has the passwords.
async fn export_settings(ctx: &Ctx<'_>) -> ApiResult {
    let all = || BackupPart::ALL.into_iter().filter(|p| *p != BackupPart::Torrents).collect();
    let parts = backup_parts(ctx)?.unwrap_or_else(all);
    let text = ctx.services().backup_text(parts).await?;
    let mut r = Reply::new(StatusCode::OK, "application/json", text);
    r.headers.push((
        hyper::header::CONTENT_DISPOSITION,
        super::api_torrents::attachment("BoltTorrent settings.json"),
    ));
    Ok(r)
}

/// BoltTorrent's own call: brings in the file sent with it. `parts`: what of it (all it has when
/// missing); `secrets=true`: its passwords too; `folders`: `{"D:\\Films": "E:\\Films"}`, folders of
/// the file and the ones here; `preview=true`: only says what would change.
async fn import_settings(ctx: &mut Ctx<'_>) -> ApiResult {
    let parts = backup_parts(ctx)?;
    let folders = match ctx.p.text("folders") {
        Some(text) => serde_json::from_str::<std::collections::BTreeMap<String, PathBuf>>(text)
            .map_err(|e| bad(format!("'folders' is not an object of paths: {e}")))?,
        None => Default::default(),
    };
    let folders: Vec<(String, PathBuf)> = folders.into_iter().collect();
    let mut files = std::mem::take(&mut ctx.p.files).into_values().flatten();
    let (Some(file), None) = (files.next(), files.next()) else {
        return Err(bad("Send one file of BoltTorrent's settings"));
    };
    let services = ctx.services();
    let from = BackupSource::Sent(file.data);
    if ctx.p.bool("preview").unwrap_or(false) {
        return Ok(Reply::json(&services.backup_look(from, folders).await?));
    }
    let parts = parts.unwrap_or_else(|| BackupPart::ALL.into());
    let secrets = ctx.p.bool("secrets").unwrap_or(false);
    tracing::info!("Web UI: {} sent settings to import", ctx.caller.ip);
    let take = BackupTake { parts, secrets, folders };
    Ok(Reply::json(&services.backup_import(from, None, take).await?))
}
