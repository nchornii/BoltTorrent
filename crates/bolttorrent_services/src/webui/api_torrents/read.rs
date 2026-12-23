//! The list and the details of a torrent: `info`, `properties`, its pieces, trackers and files.

use super::*;

pub(super) fn info(state: &AppState, p: &Params) -> ApiResult {
    let map = torrents_map(state);
    let filter = p.get("filter").unwrap_or("all");
    let hashes: Option<HashSet<String>> = p.text("hashes").map(|h| {
        pipe_list(h)
            .into_iter()
            .map(|h| h.to_ascii_lowercase())
            .collect()
    });
    let mut list: Vec<Map<String, Value>> = map
        .into_iter()
        .filter_map(|(_, v)| match v {
            Value::Object(o) => Some(o),
            _ => None,
        })
        .filter(|o| qb::filter_matches(filter, o))
        .filter(|o| match p.get("category") {
            None => true,
            // names that differ only in case are one category, see `existing_category`
            Some(c) => o
                .get("category")
                .and_then(Value::as_str)
                .is_some_and(|x| x.eq_ignore_ascii_case(c)),
        })
        .filter(|o| match p.get("tag") {
            None => true,
            Some("") => o.get("tags").and_then(Value::as_str) == Some(""),
            Some(tag) => o
                .get("tags")
                .and_then(Value::as_str)
                .is_some_and(|t| t.split(", ").any(|x| x == tag)),
        })
        .filter(|o| match &hashes {
            None => true,
            Some(h) => o
                .get("hash")
                .and_then(Value::as_str)
                .is_some_and(|x| h.contains(&x.to_ascii_lowercase())),
        })
        .filter(|o| match p.bool("private") {
            None => true,
            Some(want) => o.get("private").and_then(Value::as_bool) == Some(want),
        })
        .collect();
    if let Some(key) = p.text("sort") {
        list.sort_by(|a, b| qb::compare(a, b, key));
    } else {
        list.sort_by(|a, b| qb::compare(a, b, "added_on"));
    }
    if p.bool("reverse").unwrap_or(false) {
        list.reverse();
    }
    let len = list.len() as i64;
    let offset = p.i64("offset").unwrap_or(0);
    let start = if offset < 0 {
        (len + offset).max(0)
    } else {
        offset.min(len)
    } as usize;
    let mut list: Vec<Map<String, Value>> = list.into_iter().skip(start).collect();
    if let Some(limit) = p.i64("limit").filter(|&l| l > 0) {
        list.truncate(limit as usize);
    }
    Ok(Reply::json(&list))
}

pub(super) fn properties(ctx: &Ctx) -> ApiResult {
    let t = ctx.torrent()?;
    let info = qb::static_info(ctx.state, &t.info_hash);
    let (save_path, _, download_path) = qb::paths(&t, &info);
    let now = qb::unix_now();
    let elapsed = now.saturating_sub(t.added_unix).max(1);
    let have = state_pieces_have(ctx.state, &t, &info);
    let last = ctx.state.webui.activity.lock().get(&t.info_hash).copied().unwrap_or(0);
    let seeds = t
        .peers
        .iter()
        .filter(|p| p.progress.is_some_and(|p| p >= 1.0))
        .count();
    let opt = |v: Option<u64>| v.map_or(-1, |v| v as i64);
    // json! has a recursion limit: two halves
    let mut out = json!({
        "addition_date": t.added_unix,
        "comment": info.comment,
        "completion_date": opt(t.finished_unix),
        "created_by": info.created_by,
        "creation_date": opt(info.creation_unix),
        "dl_limit": t.down_limit_kib.map_or(-1, |k| i64::from(k) * 1024),
        "dl_speed": t.down_speed_bps,
        "dl_speed_avg": t.downloaded_bytes / elapsed,
        "download_path": download_path,
        "eta": t.eta_secs.unwrap_or(qb::MAX_ETA).min(qb::MAX_ETA),
        "has_metadata": true,
        "hash": t.info_hash,
        "infohash_v1": qb::infohash_v1(&t),
        "infohash_v2": t.info_hash_v2.clone().unwrap_or_default(),
        "isPrivate": info.private,
        "is_private": info.private,
        "last_seen": match qb::seen_complete(&t, qb::last_activity(&t, last, now), now) {
            0 => -1,
            at => at as i64,
        },
        "name": t.name,
    });
    let rest = json!({
        "nb_connections": t.peers_connected,
        "nb_connections_limit": t.peer_limit.map_or(-1, i64::from),
        "peers": t.peers.len().saturating_sub(seeds),
        "peers_total": t.leechers.unwrap_or(0),
        "piece_size": info.piece_length,
        "pieces_have": have,
        "pieces_num": info.pieces,
        "popularity": 0,
        "reannounce": t.trackers.iter().filter_map(|x| x.next_announce_secs).min().unwrap_or(0),
        "save_path": save_path,
        "seeding_time": t.seeding_secs,
        "seeds": seeds,
        "seeds_total": t.seeders.unwrap_or(0),
        "share_ratio": qb::ratio(&t),
        "time_elapsed": if t.finished { t.seeding_secs } else { elapsed },
        "total_downloaded": t.downloaded_bytes,
        "total_downloaded_session": t.downloaded_bytes,
        "total_size": t.total_bytes,
        "total_uploaded": t.uploaded_bytes,
        "total_uploaded_session": t.uploaded_bytes,
        "total_wasted": 0,
        "up_limit": t.up_limit_kib.map_or(-1, |k| i64::from(k) * 1024),
        "up_speed": t.up_speed_bps,
        "up_speed_avg": t.uploaded_bytes / elapsed,
    });
    if let (Value::Object(a), Value::Object(b)) = (&mut out, rest) {
        a.extend(b);
    }
    Ok(Reply::json(&out))
}

fn state_pieces_have(state: &AppState, t: &TorrentRow, info: &StaticInfo) -> u64 {
    match state.engine.haves(&t.info_hash) {
        Ok((bits, count)) => (0..count as usize)
            .filter(|i| bits.get(i / 8).is_some_and(|b| b & (0x80 >> (i % 8)) != 0))
            .count() as u64,
        Err(_) if t.finished || t.kind == Kind::Air => u64::from(info.pieces),
        Err(_) => 0,
    }
}

pub(super) fn piece_states(ctx: &Ctx) -> ApiResult {
    let t = ctx.torrent()?;
    let info = qb::static_info(ctx.state, &t.info_hash);
    let states: Vec<u8> = match ctx.state.engine.haves(&t.info_hash) {
        Ok((bits, count)) => (0..count as usize)
            .map(|i| {
                if bits.get(i / 8).is_some_and(|b| b & (0x80 >> (i % 8)) != 0) {
                    2
                } else {
                    0
                }
            })
            .collect(),
        Err(_) => {
            let v = if t.finished || t.kind == Kind::Air {
                2
            } else {
                0
            };
            vec![v; info.pieces as usize]
        }
    };
    Ok(Reply::json(&states))
}

pub(super) fn trackers(ctx: &Ctx) -> ApiResult {
    let t = ctx.torrent()?;
    let info = qb::static_info(ctx.state, &t.info_hash);
    let snap = ctx.state.engine.torrents_snapshot();
    let s = &snap.settings;
    let (dht, lsd) = if t.kind == Kind::Intake {
        (s.intake_dht, s.intake_lsd)
    } else {
        (ctx.state.engine.network().0, false)
    };
    let pseudo = |name: &str, on: bool| {
        let (status, msg) = if info.private {
            (0, "This torrent is private")
        } else if on {
            (2, "")
        } else {
            (0, "")
        };
        json!({
            "url": name, "status": status, "tier": -1, "msg": msg,
            "num_peers": 0, "num_seeds": 0, "num_leeches": 0, "num_downloaded": 0,
        })
    };
    let mut out = vec![
        pseudo("** [DHT] **", dht),
        pseudo("** [PeX] **", true),
        pseudo("** [LSD] **", lsd),
    ];
    // Issue #28: the whole address, as qBittorrent gives it: a client sends it back to
    // `editTracker` and `removeTrackers`. The API needs a login; the window, the logs and the
    // events keep showing the masked form, and so does the built-in page
    // (`bolttorrent_masked_url`).
    for row in ctx.state.engine.tracker_urls(&t.info_hash).unwrap_or_default() {
        let host = bolttorrent_core::status::host_of(&row.url);
        let live = t.trackers.iter().find(|x| x.host == host);
        let status = match live {
            Some(l) if l.updating => 3,
            Some(l) if l.error.is_some() => 4,
            Some(l) if l.contacted => 2,
            _ => 1,
        };
        let seeds = live.and_then(|l| l.seeders).map_or(-1, i64::from);
        let leeches = live.and_then(|l| l.leechers).map_or(-1, i64::from);
        let next = live.and_then(|l| l.next_announce_secs).unwrap_or(0);
        out.push(json!({
            "bolttorrent_masked_url": bolttorrent_core::status::sanitize(&row.url),
            "url": row.url,
            "status": status,
            "tier": row.tier,
            // qBittorrent's message: the error, else the warning of a tracker that answered.
            "msg": live
                .and_then(|l| l.error.clone().or_else(|| l.warning.clone()))
                .unwrap_or_default(),
            "num_peers": if seeds < 0 { -1 } else { seeds + leeches.max(0) },
            "num_seeds": seeds,
            "num_leeches": leeches,
            "num_downloaded": -1,
            "next_announce": next,
            "min_announce": next,
            "endpoints": [],
        }));
    }
    Ok(Reply::json(&out))
}

pub(super) fn files(ctx: &Ctx) -> ApiResult {
    let t = ctx.torrent()?;
    let info = qb::static_info(ctx.state, &t.info_hash);
    let root = qb::root_name(&t);
    let wanted: Option<Vec<usize>> = ctx
        .p
        .text("indexes")
        .map(|s| pipe_list(s).iter().filter_map(|i| i.parse().ok()).collect());
    let files = ctx.state.engine.files(&t.info_hash)?;
    let piece = u64::from(info.piece_length.max(1));
    // How many connected peers have each piece; empty while the torrent is not running.
    let counts = ctx
        .state
        .engine
        .piece_availability(&t.info_hash)
        .unwrap_or_default();
    let mut offset = 0u64;
    let mut out = Vec::new();
    for f in &files {
        let first = offset / piece;
        let last = (offset + f.length.max(1) - 1) / piece;
        offset += f.length;
        if wanted.as_ref().is_some_and(|w| !w.contains(&f.index)) {
            continue;
        }
        let mut name = f.path.join("/");
        if let Some(r) = &root {
            name = format!("{r}/{name}");
        }
        let mut file = json!({
            "index": f.index,
            "name": name,
            "size": f.length,
            "progress": file_progress(f),
            "priority": qb::file_priority(f.priority, f.included),
            "is_seed": f.have_bytes >= f.length,
            "piece_range": [first, last],
            "availability": file_availability(&counts, first, last),
        });
        // BoltTorrent's own, while the files are checked: where the check is with this one.
        if let Some(c) = f.check {
            file["bolttorrent_check"] = json!(check_word(c));
        }
        // And one deleted from the disk while the rest is seeded.
        if f.deleted {
            file["bolttorrent_deleted"] = json!(true);
        }
        // What a check of chosen files found of it (issue #42).
        if let Some(found) = &f.found {
            file["bolttorrent_checked"] = super::super::recheck_files::found(found);
        }
        out.push(file);
    }
    Ok(Reply::json(&out))
}

/// A file's `progress`: how much of it is here. While the files are checked (issue #9), what the
/// check has found whole of it so far, as qBittorrent's: nothing before the check comes to it, and
/// a file it went past is not whole for having been read (`bolttorrent_check` says where it is).
pub(super) fn file_progress(f: &FileRow) -> f64 {
    if f.length == 0 {
        1.0
    } else {
        (f.have_bytes as f64 / f.length as f64).min(1.0)
    }
}

/// `bolttorrent_check` of a file in `torrents/files`.
pub(super) fn check_word(c: FileCheck) -> &'static str {
    match c {
        FileCheck::Waiting => "waiting",
        FileCheck::Reading { .. } => "checking",
        FileCheck::Checked { unreadable: true } => "unreadable",
        FileCheck::Checked { unreadable: false } => "checked",
    }
}

/// qBittorrent's file availability: the share of the file's pieces some connected peer has;
/// -1 while the torrent is not running.
fn file_availability(counts: &[u32], first: u64, last: u64) -> f64 {
    let (first, last) = (first as usize, last as usize);
    if counts.is_empty() || first >= counts.len() {
        return -1.0;
    }
    let range = &counts[first..=last.min(counts.len() - 1)];
    range.iter().filter(|c| **c > 0).count() as f64 / range.len() as f64
}
