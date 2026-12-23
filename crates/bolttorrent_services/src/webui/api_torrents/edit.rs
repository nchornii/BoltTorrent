//! Changes of a torrent: trackers, its place in the queue, files, web seeds, its folder.

use super::*;

pub(super) async fn edit_tracker(ctx: &Ctx<'_>) -> ApiResult {
    let t = ctx.torrent()?;
    let old = ctx
        .p
        .text("url")
        .or_else(|| ctx.p.text("origUrl"))
        .ok_or_else(|| bad("Missing required parameter: 'url'"))?;
    let new = ctx.p.text("newUrl").ok_or_else(|| bad("Missing required parameter: 'newUrl'"))?;
    if new.contains('…') || !url::Url::parse(new)
        .is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "udp") && u.has_host())
    {
        return Err(bad("New tracker URL is invalid"));
    }
    ctx.state.engine.edit_tracker_url(&t.info_hash, old, new).await?;
    Ok(Reply::new(StatusCode::NO_CONTENT, "text/plain", ""))
}

pub(super) async fn remove_trackers(ctx: &Ctx<'_>) -> ApiResult {
    let urls = pipe_list(ctx.need("urls")?);
    let (hashes, _) = ctx.hashes()?;
    if hashes.is_empty() {
        return Err(not_found("Torrent hash was not found"));
    }
    ctx.state.engine.remove_tracker_urls(hashes, urls).await?;
    Ok(Reply::ok())
}

/// BoltTorrent's own (issue #28): `from` at the start of the tracker addresses of `hashes`
/// becomes `to`, the rest of each address (its path and key) stays. All torrents in one save of
/// the list. The answer counts what changed and names the torrents left as they were.
pub(super) async fn replace_trackers(ctx: &Ctx<'_>) -> ApiResult {
    let (from, to) = (ctx.need("from")?.trim(), ctx.need("to")?.trim());
    for (name, value) in [("from", from), ("to", to)] {
        let ok = !value.contains('…')
            && url::Url::parse(value)
                .is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "udp") && u.has_host());
        if !ok {
            return Err(bad(format!("'{name}' must start with http://, https:// or udp:// and a host")));
        }
    }
    let (hashes, all) = ctx.hashes()?;
    if !all && hashes.is_empty() {
        return Err(not_found("Torrent hash was not found"));
    }
    let report = ctx
        .state
        .engine
        .replace_tracker_prefix((!all).then_some(hashes), from, to)
        .await?;
    let failed: Vec<Value> = report
        .failed
        .iter()
        .map(|f| {
            let error = bolttorrent_core::status::sanitize(&f.error);
            json!({ "hash": f.hash, "name": f.name, "error": error })
        })
        .collect();
    Ok(Reply::json(&json!({
        "torrents": report.torrents,
        "trackers": report.trackers,
        "failed": failed,
    })))
}

pub(super) async fn queue(ctx: &Ctx<'_>, name: &str) -> ApiResult {
    let (hashes, _) = ctx.hashes()?;
    let engine = &ctx.state.engine;
    let mut first_err = None;
    let mut ordered = hashes.clone();
    // move the later ones first when going up, the earlier ones first when going down, so a
    // group keeps its own order
    let ranks = qb::queue_ranks(&engine.torrents_snapshot().torrents);
    ordered.sort_by_key(|h| ranks.get(h).copied().unwrap_or(i64::MAX));
    if matches!(name, "decreasePrio" | "topPrio") {
        ordered.reverse();
    }
    for h in ordered {
        let ranks = qb::queue_ranks(&engine.torrents_snapshot().torrents);
        let Some(&rank) = ranks.get(&h) else { continue };
        let pos = (rank - 1) as usize;
        let new = match name {
            "increasePrio" => pos.saturating_sub(1),
            "decreasePrio" => pos + 1,
            "topPrio" => 0,
            _ => usize::MAX / 2,
        };
        if let Err(e) = engine.move_in_queue(&h, new).await
            && first_err.is_none()
        {
            first_err = Some(e);
        }
    }
    match first_err {
        Some(e) => Err(e.into()),
        None => Ok(Reply::ok()),
    }
}

pub(super) async fn file_prio(ctx: &Ctx<'_>) -> ApiResult {
    let prio = ctx
        .p
        .i64("priority")
        .and_then(qb::priority_from)
        .ok_or_else(|| bad("Priority is invalid"))?;
    let ids: Result<Vec<usize>, _> = pipe_list(ctx.need("id")?)
        .iter()
        .map(|i| i.parse::<usize>())
        .collect();
    let ids = ids.map_err(|_| bad("File IDs must be integers"))?;
    let t = ctx.torrent()?;
    let files = ctx.state.engine.files(&t.info_hash)?;
    if ids.iter().any(|i| !files.iter().any(|f| f.index == *i)) {
        return Err(conflict("File IDs are not valid"));
    }
    ctx.state
        .engine
        .set_file_priority(&t.info_hash, ids, prio)
        .await?;
    Ok(Reply::ok())
}

/// `renameFile` / `renameFolder`: the paths as `files` shows them (the torrent's own folder
/// first). The engine renames the last part in place.
pub(super) async fn rename_path(ctx: &Ctx<'_>) -> ApiResult {
    let t = ctx.torrent()?;
    let old = ctx.need("oldPath")?.trim().replace('\\', "/");
    let new = ctx
        .p
        .get("newPath")
        .ok_or_else(|| bad("Missing required parameter: 'newPath'"))?
        .trim()
        .replace('\\', "/");
    let root = qb::root_name(&t);
    let inside = |p: &str| -> Result<Vec<String>, ApiError> {
        let mut parts: Vec<String> = p
            .split('/')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if let Some(r) = &root {
            if parts.first() != Some(r) || parts.len() < 2 {
                return Err(conflict(
                    "Renaming the torrent's own folder is not supported: rename the torrent",
                ));
            }
            parts.remove(0);
        }
        if parts.is_empty() {
            return Err(conflict("Invalid path"));
        }
        Ok(parts)
    };
    let from = inside(&old)?;
    let to = inside(&new)?;
    if from[..from.len() - 1] != to[..to.len() - 1] {
        return Err(conflict(
            "Moving a file to another folder is not supported: only its name can change",
        ));
    }
    let new_name = to.last().cloned().unwrap_or_default();
    ctx.state
        .engine
        .rename_path(&t.info_hash, from, new_name)
        .await?;
    Ok(Reply::ok())
}

/// A web seed address qBittorrent accepts: http or https with a host.
fn web_seed_url(u: &str) -> Result<String, ApiError> {
    let u = u.trim();
    let ok = url::Url::parse(u).is_ok_and(|p| matches!(p.scheme(), "http" | "https") && p.has_host());
    if ok {
        Ok(u.to_owned())
    } else {
        Err(bad(format!("URL is not valid: {u}")))
    }
}

/// `addWebSeeds`, `editWebSeed`, `removeWebSeeds` (one torrent, `hash`). Intake only: the
/// engine refuses Air, whose files never come over HTTP outside the adapter.
pub(super) async fn web_seeds(ctx: &Ctx<'_>, name: &str) -> ApiResult {
    let t = ctx.torrent()?;
    let engine = &ctx.state.engine;
    let mut list = engine.web_seeds(&t.info_hash)?;
    match name {
        "addWebSeeds" => {
            for u in pipe_list(ctx.need("urls")?) {
                let u = web_seed_url(&u)?;
                if !list.iter().any(|s| s.url == u && !s.bep17) {
                    list.push(HttpSource::web(u));
                }
            }
        }
        "editWebSeed" => {
            let orig = ctx.need("origUrl")?.trim().to_owned();
            let new = web_seed_url(ctx.need("newUrl")?)?;
            let Some(i) = list.iter().position(|s| s.url == orig) else {
                return Err(conflict(format!("\"{orig}\" is not an existing URL")));
            };
            if new != orig {
                if list.iter().any(|s| s.url == new && s.bep17 == list[i].bep17) {
                    return Err(conflict(format!("\"{new}\" is already a web seed")));
                }
                list[i].url = new;
            }
        }
        _ => {
            let gone: Vec<String> = pipe_list(ctx.need("urls")?)
                .iter()
                .map(|u| web_seed_url(u))
                .collect::<Result<_, _>>()?;
            list.retain(|s| !gone.contains(&s.url));
        }
    }
    engine.set_web_seeds(&t.info_hash, list).await?;
    Ok(Reply::ok())
}

/// One folder written two ways: letter case, the kind of slash and one at the end do not count.
pub(super) fn same_folder(a: &str, b: &str) -> bool {
    Path::new(&a.to_lowercase()) == Path::new(&b.to_lowercase())
}

/// Moves the torrents' files to `folder`. The answer comes at once, as in qBittorrent: copying
/// to another disk can take hours. What goes wrong then is written into the journal.
/// What `setContentPath` found: counts of the files that count (chosen, not empty).
pub(super) fn found_json(found: &FoundFiles) -> Value {
    json!({
        "content_path": found.folder.display().to_string(),
        "complete": found.is_complete(),
        "files": found.total,
        "found": found.found,
        "verified": found.verified,
        "partly": found.partly,
        "unchecked": found.unchecked,
        "mismatched": found.mismatched,
        "unreadable": found.unreadable,
        "missing": found.missing(),
        "verified_bytes": found.verified_bytes,
        "selected_bytes": found.selected_bytes,
        "summary": found.summary(),
    })
}

pub(super) async fn set_location(ctx: &Ctx<'_>, folder: PathBuf) -> ApiResult {
    let engine = ctx.state.engine.clone();
    let (hashes, all) = ctx.hashes()?;
    let mut refused = None;
    let mut moves = Vec::new();
    for h in hashes {
        let Ok(t) = row(ctx.state, &h) else { continue };
        if t.kind == Kind::Air {
            // refused before anything is done, in the engine's own words
            refused = engine.move_storage(&h, folder.clone()).await.err().or(refused);
            continue;
        }
        let (now_in, ..) = qb::paths(&t, &qb::static_info(ctx.state, &h));
        // a torrent that is there already has nothing to move
        if !same_folder(&now_in, &folder.to_string_lossy()) {
            moves.push(h);
        }
    }
    ctx.state.rt.spawn(async move {
        for h in moves {
            if let Err(e) = engine.move_storage(&h, folder.clone()).await {
                let head = crate::notify::localize(
                    "The files were not moved",
                    "Файлы не\u{a0}перенесены",
                );
                tracing::warn!("Web UI: could not move {h}: {e:#}");
                engine.note_torrent_problem(&h, &format!("{head}: {e:#}"));
            }
        }
    });
    match refused {
        Some(e) if !all => Err(e.into()),
        _ => Ok(Reply::ok()),
    }
}
