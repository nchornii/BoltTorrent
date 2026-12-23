//! `torrents/*`: the list, details, adding, and every change, each through the engine's own
//! call (so Air's rules apply as in the window: what Air refuses answers 409 with the engine's
//! words).

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use hyper::StatusCode;
use serde_json::{Map, Value, json};

use bolttorrent_core::{
    web_seeds::HttpSource,
    AddOptions, AddRequest, Category, ContentLayout, FileCheck, FileRow, FoundFiles, Kind,
    LimitChoice, SeedLimits, Source, StopCondition, TorrentMeta, TorrentRow,
};

use super::{
    api::{
        ApiError, ApiResult, Ctx, all_tags, bad, categories_json, conflict, not_found, off_thread,
        to_kib, torrents_map,
    },
    bencode,
    form::{Params, Upload, pipe_list},
    http::Reply,
    qb,
};
use crate::state::AppState;

/// `torrents/add`.
mod add;
/// The categories.
mod categories;
/// Trackers, the queue, files, web seeds, the folder.
mod edit;
/// The list and the details.
mod read;
use add::*;
use categories::*;
use edit::*;
use read::*;

const FULL_PATH: &str = if cfg!(target_os = "macos") {
    "Choose a full folder path, such as /Users/you/Torrents"
} else if cfg!(target_os = "linux") {
    "Choose a full folder path, such as /home/you/Torrents"
} else {
    "Choose a full folder path, such as D:\\Torrents"
};

/// A torrent's name, category and tags as they are.
fn meta_of(t: &TorrentRow) -> TorrentMeta {
    TorrentMeta {
        hash: t.info_hash.clone(),
        name: t.display_name.clone(),
        category: t.category.clone(),
        tags: t.tags.clone(),
    }
}

/// Gives the torrents of `hashes` the name, category and tags `edit` makes for each, the
/// changed ones in one go.
async fn relabel(ctx: &Ctx<'_>, edit: impl Fn(&TorrentRow) -> TorrentMeta) -> ApiResult {
    let (hashes, all) = ctx.hashes()?;
    let hashes: HashSet<String> = hashes.into_iter().collect();
    let edits: Vec<TorrentMeta> = {
        let snap = ctx.state.engine.torrents_snapshot();
        snap.torrents
            .iter()
            .filter(|t| hashes.contains(&t.info_hash))
            .map(|t| (t, edit(t)))
            .filter(|(t, e)| e.category != t.category || e.tags != t.tags)
            .map(|(_, e)| e)
            .collect()
    };
    Ctx::answer(all, ctx.state.engine.set_torrents_meta(edits).await?)
}

pub async fn call(ctx: &mut Ctx<'_>, name: &str) -> ApiResult {
    let engine = ctx.state.engine.clone();
    match name {
        "info" => {
            let (state, p) = (ctx.state.clone(), ctx.p.clone());
            off_thread(move || info(&state, &p)).await
        }
        "count" => Ok(Reply::text(
            StatusCode::OK,
            engine.torrents_snapshot().torrents.len().to_string(),
        )),
        "properties" => properties(ctx),
        "trackers" => trackers(ctx),
        "webseeds" => {
            let t = ctx.torrent()?;
            let list: Vec<Value> = ctx
                .state
                .engine
                .web_seeds(&t.info_hash)?
                .into_iter()
                .map(|s| json!({ "url": s.url }))
                .collect();
            Ok(Reply::json(&list))
        }
        "files" => files(ctx),
        "pieceStates" => piece_states(ctx),
        "pieceHashes" => {
            let t = ctx.torrent()?;
            let bytes = torrent_bytes(ctx.state, &t.info_hash)?;
            Ok(Reply::json(
                &bencode::piece_hashes(&bytes).unwrap_or_default(),
            ))
        }
        "export" => {
            let t = ctx.torrent()?;
            let bytes = torrent_bytes(ctx.state, &t.info_hash)?;
            let mut r = Reply::new(StatusCode::OK, "application/x-bittorrent", bytes);
            r.headers.push((
                hyper::header::CONTENT_DISPOSITION,
                attachment(&format!("{}.torrent", t.name)),
            ));
            Ok(r)
        }
        "stop" | "pause" | "start" | "resume" => {
            let paused = matches!(name, "stop" | "pause");
            let (hashes, all) = ctx.hashes()?;
            if all {
                Ctx::accepted(all, engine.pause_all(None, paused)).await
            } else {
                Ctx::accepted(all, engine.set_paused_many(hashes, paused)).await
            }
        }
        "delete" => {
            let files = ctx.p.bool("deleteFiles").unwrap_or(false);
            let (hashes, all) = ctx.hashes()?;
            // Nobody may be at this computer to answer a question of Windows.
            Ctx::answer(all, engine.remove_many(hashes, files, false).await?)
        }
        "recheck" => {
            let (hashes, all) = ctx.hashes()?;
            Ctx::accepted(all, engine.recheck_many(hashes)).await
        }
        // BoltTorrent's own (issues #10, #17): qBittorrent has no line of checks to skip. Air's
        // torrents wait in the same line as the downloads. Unknown hashes are left out rather
        // than refused.
        "checkFirst" => {
            let (hashes, _) = ctx.hashes()?;
            let snap = engine.torrents_snapshot();
            let known: Vec<String> = hashes
                .into_iter()
                .filter(|h| snap.torrents.iter().any(|t| &t.info_hash == h))
                .collect();
            engine.check_first(known).await?;
            Ok(Reply::ok())
        }
        // BoltTorrent's own (issue #29): qBittorrent has no way to take a download as complete
        // without a check. See `complete.rs`.
        "completionReport" => super::complete::report(ctx).await,
        "setComplete" => super::complete::set(ctx).await,
        "reannounce" => {
            ctx.each(|h| {
                let e = engine.clone();
                async move { e.reannounce(&h) }
            })
            .await
        }
        // BoltTorrent's own (issue #37): asks the DHT for the peers of these torrents now, without
        // announcing to their trackers. The answer: by hash, the `result` (`started` with its
        // `lookups`, `running`, `too_soon` with `wait_secs`, `too_many`: as many are asking as
        // may at once, `no_nodes`, `not_searching`), or `refused` with the `reason` (a private
        // torrent, one in Air, one not running, DHT off). One named torrent refused is 409 with
        // the engine's words. A search that started has the `line` of its entry in
        // `log/main?hash=…`: what it found is the entry after it (`last_known_id`).
        "searchDht" => {
            let (hashes, all) = ctx.hashes()?;
            let alone = !all && hashes.len() == 1;
            let mut out = Map::new();
            for h in hashes {
                let v = match engine.search_dht(&h) {
                    Ok(r) => {
                        let mut v = serde_json::to_value(r.result).unwrap_or(Value::Null);
                        if let Some(line) = r.line {
                            v["line"] = json!(line);
                        }
                        v
                    }
                    Err(e) if alone => return Err(e.into()),
                    Err(e) => json!({ "result": "refused", "reason": format!("{e:#}") }),
                };
                out.insert(h, v);
            }
            Ok(Reply::json(&out))
        }
        "add" => add(ctx).await,
        "addTrackers" => {
            let urls: Vec<String> = ctx
                .need("urls")?
                .lines()
                .map(str::trim)
                .filter(|u| !u.is_empty())
                .map(str::to_owned)
                .collect();
            if ctx.p.get("hash").is_some_and(|h| !is_all(h)) && ctx.hashes()?.0.is_empty() {
                return Err(not_found("Torrent hash was not found"));
            }
            ctx.each(|h| {
                let (e, urls) = (engine.clone(), urls.clone());
                async move { e.add_trackers(&h, urls).await }
            })
            .await
        }
        "editTracker" => edit_tracker(ctx).await,
        "removeTrackers" => remove_trackers(ctx).await,
        "replaceTrackers" => replace_trackers(ctx).await,
        "addPeers" => {
            let peers = pipe_list(ctx.need("peers")?);
            let valid: Vec<String> = peers
                .into_iter()
                .filter(|p| p.parse::<std::net::SocketAddr>().is_ok())
                .collect();
            if valid.is_empty() {
                return Err(bad("None of the supplied peers are valid"));
            }
            let services = ctx.services();
            ctx.each(|h| {
                let (s, v) = (services.clone(), valid.clone());
                async move { s.add_peers(&h, v).await.map(|_| ()) }
            })
            .await
        }
        "increasePrio" | "decreasePrio" | "topPrio" | "bottomPrio" => queue(ctx, name).await,
        "filePrio" => file_prio(ctx).await,
        // BoltTorrent's own (issue #34): qBittorrent cannot delete chosen files of a torrent.
        // See `delete_files.rs`.
        "deleteFiles" => super::delete_files::delete(ctx).await,
        // BoltTorrent's own (issue #42): qBittorrent checks the whole torrent only. See
        // `recheck_files.rs`.
        "recheckFiles" => super::recheck_files::start(ctx).await,
        "stopRecheckFiles" => super::recheck_files::stop(ctx),
        "downloadLimit" | "uploadLimit" => {
            let hashes: HashSet<String> = ctx.hashes()?.0.into_iter().collect();
            let snap = engine.torrents_snapshot();
            let mut out = Map::new();
            for t in snap
                .torrents
                .iter()
                .filter(|t| hashes.contains(&t.info_hash))
            {
                let k = if name == "downloadLimit" {
                    t.down_limit_kib
                } else {
                    t.up_limit_kib
                };
                out.insert(
                    t.info_hash.clone(),
                    json!(k.map_or(0, |k| u64::from(k) * 1024)),
                );
            }
            Ok(Reply::json(&out))
        }
        "setDownloadLimit" | "setUploadLimit" => {
            let limit = ctx
                .p
                .i64("limit")
                .ok_or_else(|| bad("Missing required parameter: 'limit'"))?;
            let down = name == "setDownloadLimit";
            let state = ctx.state.clone();
            ctx.each(|h| {
                let state = state.clone();
                async move {
                    let t = row(&state, &h)?;
                    let (up, dn) = if down {
                        (t.up_limit_kib, to_kib(limit))
                    } else {
                        (to_kib(limit), t.down_limit_kib)
                    };
                    state
                        .engine
                        .set_torrent_limits(&h, up, dn, t.peer_limit)
                        .await
                }
            })
            .await
        }
        "setShareLimits" => {
            let limits = share_limits(ctx)?;
            ctx.each(|h| {
                let e = engine.clone();
                async move { e.set_share_limits(&h, limits).await }
            })
            .await
        }
        "setLocation" | "setSavePath" => {
            let key = if name == "setLocation" {
                "location"
            } else {
                "path"
            };
            let location = ctx
                .p
                .text(key)
                .or_else(|| ctx.p.text("savePath"))
                .ok_or_else(|| bad("Save path is empty"))?
                .to_owned();
            let folder = PathBuf::from(&location);
            if !folder.is_absolute() {
                return Err(bad(FULL_PATH));
            }
            std::fs::create_dir_all(&folder)
                .map_err(|e| conflict(format!("Cannot create save path: {e}")))?;
            set_location(ctx, folder).await
        }
        // BoltTorrent's own (issue #14): "Use existing folder…". The torrent goes on from `path`,
        // the folder of its files or the one that holds it, once they are checked there by
        // reading only; nothing is moved (`setLocation` moves). Answers what was found, after the
        // check; refused (409), it stays where it was.
        "setContentPath" => {
            let t = ctx.torrent()?;
            let path = ctx
                .p
                .text("path")
                .ok_or_else(|| bad("Missing required parameter: 'path'"))?;
            let folder = PathBuf::from(path);
            if !folder.is_absolute() {
                return Err(bad(FULL_PATH));
            }
            let found = engine.use_folder(&t.info_hash, folder).await?;
            Ok(Reply::json(&found_json(&found)))
        }
        // BoltTorrent's own: a download that found only a part of its files where it was pointed
        // at downloads the rest there.
        "downloadRest" => {
            let t = ctx.torrent()?;
            engine.download_rest(&t.info_hash).await?;
            Ok(Reply::ok())
        }
        "setDownloadPath" => Err(conflict(
            "BoltTorrent keeps unfinished downloads in one folder for all of them (Settings → Downloads)",
        )),
        "rename" => {
            let t = ctx.torrent()?;
            let new_name = ctx
                .p
                .text("name")
                .ok_or_else(|| conflict("Torrent name is empty"))?;
            engine
                .set_torrent_meta(
                    &t.info_hash,
                    Some(new_name.to_owned()),
                    t.category.clone(),
                    t.tags.clone(),
                )
                .await?;
            Ok(Reply::ok())
        }
        "setCategory" => {
            let cat = ctx.p.get("category").unwrap_or("").trim().to_owned();
            let cat = if cat.is_empty() {
                cat
            } else {
                existing_category(ctx.state, &cat)
                    .ok_or_else(|| conflict("Category name does not exist"))?
            };
            relabel(ctx, |t| TorrentMeta {
                category: (!cat.is_empty()).then(|| cat.clone()),
                ..meta_of(t)
            })
            .await
        }
        "categories" => Ok(Reply::json(&categories_json(ctx.state))),
        "createCategory" | "editCategory" => edit_category(ctx, name == "createCategory").await,
        "removeCategories" => {
            let gone: Vec<String> = ctx
                .need("categories")?
                .lines()
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_owned)
                .collect();
            let list: Vec<Category> = engine
                .torrents_snapshot()
                .settings
                .categories
                .iter()
                .filter(|c| !gone.iter().any(|g| g.eq_ignore_ascii_case(&c.name)))
                .cloned()
                .collect();
            save_categories(ctx.state, list).await?;
            Ok(Reply::ok())
        }
        "tags" => Ok(Reply::json(&all_tags(ctx.state))),
        "createTags" => {
            let new = tag_list(ctx.need("tags")?);
            remember_tags(ctx.state, &new);
            Ok(Reply::ok())
        }
        "deleteTags" => {
            let gone = tag_list(ctx.need("tags")?);
            ctx.state.webui.tags.lock().retain(|t| !gone.contains(t));
            ctx.state.webui.save_tags();
            let mut edits: Vec<TorrentMeta> = Vec::new();
            for t in engine.torrents_snapshot().torrents.iter() {
                if t.tags.iter().any(|x| gone.contains(x)) {
                    let mut edit = meta_of(t);
                    edit.tags.retain(|x| !gone.contains(x));
                    edits.push(edit);
                }
            }
            Ctx::answer(false, engine.set_torrents_meta(edits).await?)
        }
        "addTags" | "removeTags" | "setTags" => {
            let given = tag_list(ctx.p.get("tags").unwrap_or(""));
            if name != "removeTags" {
                remember_tags(ctx.state, &given);
            }
            relabel(ctx, |t| {
                let mut edit = meta_of(t);
                match name {
                    "addTags" => {
                        for g in &given {
                            if !edit.tags.contains(g) {
                                edit.tags.push(g.clone());
                            }
                        }
                    }
                    // an empty list removes every tag
                    "removeTags" if given.is_empty() => edit.tags.clear(),
                    "removeTags" => edit.tags.retain(|x| !given.contains(x)),
                    _ => edit.tags = given.clone(),
                }
                edit
            })
            .await
        }
        "setAutoManagement" => {
            let on = ctx.p.bool("enable").unwrap_or(false);
            ctx.each(|h| {
                let e = engine.clone();
                async move { e.set_auto_tmm(&h, on).await }
            })
            .await
        }
        "toggleSequentialDownload" | "toggleFirstLastPiecePrio" => {
            let seq = name == "toggleSequentialDownload";
            let state = ctx.state.clone();
            ctx.each(|h| {
                let state = state.clone();
                async move {
                    let t = row(&state, &h)?;
                    if seq {
                        state.engine.set_sequential(&h, !t.sequential).await
                    } else {
                        state
                            .engine
                            .set_first_last_pieces(&h, !t.first_last_pieces)
                            .await
                    }
                }
            })
            .await
        }
        "setSequentialDownload" | "setFirstLastPiecePrio" => {
            let on = ctx.p.bool("value").unwrap_or(false);
            let seq = name == "setSequentialDownload";
            ctx.each(|h| {
                let e = engine.clone();
                async move {
                    if seq {
                        e.set_sequential(&h, on).await
                    } else {
                        e.set_first_last_pieces(&h, on).await
                    }
                }
            })
            .await
        }
        "setForceStart" => {
            let on = ctx.p.bool("value").unwrap_or(false);
            let (hashes, all) = ctx.hashes()?;
            Ctx::accepted(all, async move {
                let mut batch = bolttorrent_core::Batch::default();
                for h in hashes {
                    match engine.set_forced(&h, on).await {
                        Ok(()) => batch.done.push(h),
                        Err(e) => batch.failed.push((h, format!("{e:#}"))),
                    }
                }
                Ok(batch)
            })
            .await
        }
        "setSuperSeeding" => {
            let on = ctx.p.bool("value").unwrap_or(false);
            ctx.each(|h| {
                let e = engine.clone();
                async move { e.set_super_seeding(&h, on).await }
            })
            .await
        }
        "renameFile" | "renameFolder" => rename_path(ctx).await,
        "addWebSeeds" | "editWebSeed" | "removeWebSeeds" => web_seeds(ctx, name).await,
        "setComment" => Err(conflict(
            "BoltTorrent keeps the .torrent file as it came: this cannot be changed",
        )),
        _ => Err(not_found("Endpoint does not exist")),
    }
}

fn is_all(h: &str) -> bool {
    h.trim().eq_ignore_ascii_case("all") || h.trim() == "*"
}

fn row(state: &AppState, hash: &str) -> anyhow::Result<TorrentRow> {
    state
        .engine
        .torrents_snapshot()
        .torrents
        .iter()
        .find(|t| t.info_hash == hash)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Torrent hash was not found"))
}

fn torrent_bytes(state: &AppState, hash: &str) -> Result<Vec<u8>, ApiError> {
    let path = state.engine.torrent_file(hash)?;
    std::fs::read(path).map_err(|e| conflict(format!("Could not read the .torrent file: {e}")))
}

/// `Content-Disposition` of a file to save: the name in ASCII for old clients, and as it is in
/// `filename*` (RFC 6266); a header with other letters in it would not be sent at all.
pub(super) fn attachment(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    let plain: String = name.chars().map(|c| if c.is_ascii() { c } else { '_' }).collect();
    let mut exact = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            exact.push(char::from(b));
        } else {
            exact.push_str(&format!("%{b:02X}"));
        }
    }
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{exact}")
}

fn tag_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

fn remember_tags(state: &AppState, new: &[String]) {
    let mut changed = false;
    {
        let mut tags = state.webui.tags.lock();
        for t in new {
            if !tags.contains(t) {
                tags.push(t.clone());
                changed = true;
            }
        }
    }
    if changed {
        state.webui.save_tags();
    }
}

use qb::StaticInfo;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_folder_written_another_way_is_the_same() {
        assert!(same_folder("D:\\Фильмы\\TV", "d:/фильмы/tv/"));
        assert!(!same_folder("D:\\Films", "D:\\Films\\TV"));
    }

    #[test]
    fn a_file_name_in_any_alphabet() {
        assert_eq!(
            attachment("Debian (12).torrent"),
            "attachment; filename=\"Debian (12).torrent\"; filename*=UTF-8''Debian%20%2812%29.torrent"
        );
        let h = attachment("Фильм: \"1\"\n.torrent");
        assert_eq!(
            h,
            "attachment; filename=\"______ _1__.torrent\"; \
             filename*=UTF-8''%D0%A4%D0%B8%D0%BB%D1%8C%D0%BC_%20_1__.torrent"
        );
        assert!(hyper::header::HeaderValue::from_str(&h).is_ok());
    }

    /// Issue #9: while the files are checked, a file's progress is what the check found whole of
    /// it so far, never more; `bolttorrent_check` says where the check is with it.
    #[test]
    fn a_file_in_a_check_shows_what_the_check_found() {
        let file = |have, check| FileRow {
            index: 0,
            path: vec!["a.mkv".to_owned()],
            length: 200,
            have_bytes: have,
            included: true,
            priority: bolttorrent_core::FilePriority::Normal,
            folder: None,
            check,
            deleted: false,
            found: None,
        };
        assert_eq!(file_progress(&file(200, None)), 1.0);
        assert_eq!(file_progress(&file(50, None)), 0.25);
        // Not come to yet: nothing found (the engine says 0 then, whatever was there before).
        assert_eq!(file_progress(&file(0, Some(FileCheck::Waiting))), 0.0);
        assert_eq!(check_word(FileCheck::Waiting), "waiting");
        // Read now: 150 of 200 read, 100 of them whole.
        let reading = FileCheck::Reading { checked: Some(150) };
        assert_eq!(file_progress(&file(100, Some(reading))), 0.5);
        assert_eq!(check_word(reading), "checking");
        // Gone past: 93 % whole is not all of it, an unreadable one has nothing.
        let read = FileCheck::Checked { unreadable: false };
        assert_eq!(file_progress(&file(186, Some(read))), 0.93);
        assert_eq!(check_word(read), "checked");
        let bad = FileCheck::Checked { unreadable: true };
        assert_eq!(file_progress(&file(0, Some(bad))), 0.0);
        assert_eq!(check_word(bad), "unreadable");
    }
}
