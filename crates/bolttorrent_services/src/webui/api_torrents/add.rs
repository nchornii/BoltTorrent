//! `torrents/add`: files, links and magnets with the options sent beside them.

use super::*;

/// What `torrents/add` asks besides the sources.
#[derive(Clone)]
struct AddParams {
    folder: PathBuf,
    category: Option<String>,
    tags: Vec<String>,
    paused: bool,
    skip_check: bool,
    layout: Option<ContentLayout>,
    rename: Option<String>,
    up: Option<u32>,
    down: Option<u32>,
    share: Option<SeedLimits>,
    auto_tmm: Option<bool>,
    sequential: bool,
    first_last: bool,
    top: Option<bool>,
    stop_condition: Option<StopCondition>,
    forced: bool,
}

fn layout_from(ctx: &Ctx) -> Option<ContentLayout> {
    if let Some(l) = ctx.p.text("contentLayout") {
        return match l {
            "Subfolder" | "Create subfolder" => Some(ContentLayout::Subfolder),
            "NoSubfolder" | "Don't create subfolder" => Some(ContentLayout::NoSubfolder),
            _ => Some(ContentLayout::Original),
        };
    }
    match ctx.p.bool("root_folder") {
        Some(true) => Some(ContentLayout::Subfolder),
        Some(false) => Some(ContentLayout::NoSubfolder),
        None => None,
    }
}

fn limit_choice_f(v: Option<f64>) -> LimitChoice<f32> {
    match v {
        None => LimitChoice::Global,
        Some(v) if v <= -2.0 => LimitChoice::Global,
        Some(v) if v < 0.0 => LimitChoice::Unlimited,
        Some(v) => LimitChoice::Own(v as f32),
    }
}

fn limit_choice_u(v: Option<i64>) -> LimitChoice<u32> {
    match v {
        None => LimitChoice::Global,
        Some(v) if v <= -2 => LimitChoice::Global,
        Some(v) if v < 0 => LimitChoice::Unlimited,
        Some(v) => LimitChoice::Own(u32::try_from(v).unwrap_or(u32::MAX)),
    }
}

pub(super) fn share_limits(ctx: &Ctx) -> Result<SeedLimits, ApiError> {
    let ratio = ctx.p.f64("ratioLimit");
    let time = ctx.p.i64("seedingTimeLimit");
    if ratio.is_none() && time.is_none() {
        return Err(bad("Missing required parameter: 'ratioLimit'"));
    }
    let action = match ctx.p.get("shareLimitAction") {
        None => None,
        Some(a) => qb::action_from(a).ok_or_else(|| bad("Invalid shareLimitAction"))?,
    };
    Ok(SeedLimits {
        ratio: limit_choice_f(ratio),
        seed_time_mins: limit_choice_u(time),
        inactive_mins: limit_choice_u(ctx.p.i64("inactiveSeedingTimeLimit")),
        action,
    })
}

/// Adds one source to Intake and applies the options the engine takes after adding.
async fn add_one(state: Arc<AppState>, source: Source, p: AddParams) -> anyhow::Result<String> {
    let settings = state.engine.torrents_snapshot().settings.clone();
    let hash = state
        .engine
        .add_request(AddRequest {
            source,
            kind: Kind::Intake,
            folder: p.folder.clone(),
            only_files: None,
            start_paused: p.paused,
            ratio_limit: settings.default_ratio_limit,
            opts: AddOptions {
                layout: p.layout,
                auto_tmm: p.auto_tmm,
                category: p.category.clone(),
                stop_condition: p.stop_condition,
                add_to_top: p.top,
                skip_check: p.skip_check,
                ..AddOptions::default()
            },
        })
        .await?;
    let t = row(&state, &hash)?;
    let mut tags = t.tags.clone();
    for g in &p.tags {
        if !tags.contains(g) {
            tags.push(g.clone());
        }
    }
    if p.rename.is_some() || tags != t.tags || p.category != t.category {
        state
            .engine
            .set_torrent_meta(
                &hash,
                p.rename.clone().or(t.display_name.clone()),
                p.category.clone().or(t.category.clone()),
                tags,
            )
            .await?;
    }
    if p.up.is_some() || p.down.is_some() {
        state
            .engine
            .set_torrent_limits(&hash, p.up, p.down, t.peer_limit)
            .await?;
    }
    if let Some(share) = p.share {
        state.engine.set_share_limits(&hash, share).await?;
    }
    if p.sequential {
        state.engine.set_sequential(&hash, true).await?;
    }
    if p.first_last {
        state.engine.set_first_last_pieces(&hash, true).await?;
    }
    if p.forced {
        state.engine.set_forced(&hash, true).await?;
    }
    Ok(hash)
}

pub(super) async fn add(ctx: &mut Ctx<'_>) -> ApiResult {
    let p = &ctx.p;
    let urls: Vec<String> = p
        .get("urls")
        .unwrap_or("")
        .lines()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_owned)
        .collect();
    let uploads: Vec<Upload> = p.files.get("torrents").cloned().unwrap_or_default();
    if urls.is_empty() && uploads.is_empty() {
        return Err(bad("Missing required parameter: 'urls' or 'torrents'"));
    }
    let category = match p.text("category") {
        Some(c) => Some(ensure_category(ctx.state, c).await?),
        None => None,
    };
    let save = p.text("savepath").or_else(|| p.text("savePath"));
    let folder = match save {
        Some(s) => {
            let f = PathBuf::from(s);
            if !f.is_absolute() {
                return Err(bad(FULL_PATH));
            }
            f
        }
        None => PathBuf::from(ctx.state.settings.lock().download_dir.clone()),
    };
    let share = if p.has("ratioLimit") || p.has("seedingTimeLimit") {
        Some(SeedLimits {
            ratio: limit_choice_f(p.f64("ratioLimit")),
            seed_time_mins: limit_choice_u(p.i64("seedingTimeLimit")),
            inactive_mins: limit_choice_u(p.i64("inactiveSeedingTimeLimit")),
            action: p
                .get("shareLimitAction")
                .and_then(qb::action_from)
                .flatten(),
        })
    } else {
        None
    };
    let settings = ctx.state.engine.torrents_snapshot().settings.clone();
    let params = AddParams {
        folder,
        category,
        tags: tag_list(p.get("tags").unwrap_or("")),
        paused: p
            .bool("stopped")
            .or_else(|| p.bool("paused"))
            .unwrap_or(settings.adding.start_paused),
        skip_check: p
            .bool("skip_checking")
            .or_else(|| p.bool("seedMode"))
            .unwrap_or(false),
        layout: layout_from(ctx),
        rename: p.text("rename").map(str::to_owned),
        up: p.i64("upLimit").and_then(to_kib),
        down: p.i64("dlLimit").and_then(to_kib),
        share,
        // an explicit folder means manual mode, as in qBittorrent
        auto_tmm: p.bool("autoTMM").or(save.map(|_| false)),
        sequential: p.bool("sequentialDownload").unwrap_or(false),
        first_last: p.bool("firstLastPiecePrio").unwrap_or(false),
        top: p.bool("addToTopOfQueue"),
        stop_condition: match p.text("stopCondition") {
            Some("MetadataReceived") => Some(StopCondition::MetadataReceived),
            Some("FilesChecked") => Some(StopCondition::FilesChecked),
            Some("None") => Some(StopCondition::None),
            _ => None,
        },
        forced: p.bool("forced").unwrap_or(false),
    };
    remember_tags(ctx.state, &params.tags);

    let (mut success, mut failure, mut pending) = (0u32, 0u32, 0u32);
    let mut added = Vec::new();
    let mut last_error = None;
    // .torrent files are added at once
    let dir = ctx.state.engine.data_dir().join("webui-upload");
    for up in uploads {
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join(format!(
            "{}-{}.torrent",
            std::process::id(),
            super::super::auth::random_token()
        ));
        if let Err(e) = std::fs::write(&file, &up.data) {
            failure += 1;
            last_error = Some(format!("{e}"));
            continue;
        }
        let r = add_one(
            ctx.state.clone(),
            Source::File(file.clone()),
            params.clone(),
        )
        .await;
        let _ = std::fs::remove_file(&file);
        match r {
            Ok(h) => {
                success += 1;
                added.push(h);
            }
            Err(e) => {
                tracing::warn!("Web UI: could not add {}: {e:#}", up.filename);
                if format!("{e:#}").contains("Invalid .torrent") {
                    return Err(ApiError(
                        StatusCode::UNSUPPORTED_MEDIA_TYPE,
                        "Torrent file is not valid".into(),
                    ));
                }
                last_error = Some(format!("{e:#}"));
                failure += 1;
            }
        }
    }
    // links are fetched in the background (a magnet's file list can take minutes)
    for url in urls {
        let source = if url.starts_with("magnet:") {
            Source::Magnet(url.clone())
        } else if url.starts_with("http://") || url.starts_with("https://") {
            Source::Url(url.clone())
        } else if let Some(path) = url.strip_prefix("file:///") {
            Source::File(PathBuf::from(path))
        } else if url.len() == 40 && url.chars().all(|c| c.is_ascii_hexdigit()) {
            Source::Magnet(format!("magnet:?xt=urn:btih:{url}"))
        } else if PathBuf::from(&url).is_absolute() {
            Source::File(PathBuf::from(&url))
        } else {
            failure += 1;
            last_error = Some(format!("Not a link BoltTorrent can add: {url}"));
            continue;
        };
        pending += 1;
        let (state, params) = (ctx.state.clone(), params.clone());
        ctx.state.rt.spawn(async move {
            if let Err(e) = add_one(state, source, params).await {
                tracing::warn!(
                    "Web UI: could not add {}: {e:#}",
                    bolttorrent_core::status::sanitize(&url)
                );
            }
        });
    }
    let body = json!({
        "success_count": success,
        "pending_count": pending,
        "failure_count": failure,
        "added_torrent_ids": added,
    });
    if success == 0 && pending == 0 {
        return Err(conflict(
            last_error.unwrap_or_else(|| "No torrents were added".into()),
        ));
    }
    let mut r = Reply::json(&body);
    if pending > 0 {
        r.status = StatusCode::ACCEPTED;
    }
    Ok(r)
}
