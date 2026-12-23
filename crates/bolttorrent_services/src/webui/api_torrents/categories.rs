//! The categories: `createCategory`, `editCategory` and their options, as qBittorrent writes them.

use super::*;

/// The category that has this name, as it is written in the list. Two that differ only in case
/// cannot both exist (the engine refuses them), so Sonarr's "TV" is the "tv" that is there.
pub(super) fn existing_category(state: &AppState, name: &str) -> Option<String> {
    let snap = state.engine.torrents_snapshot();
    let mut all = snap.settings.categories.iter();
    all.find(|c| c.name.eq_ignore_ascii_case(name)).map(|c| c.name.clone())
}

/// Adds the category when there is none of this name; the name to give to torrents.
pub(super) async fn ensure_category(state: &AppState, name: &str) -> anyhow::Result<String> {
    if let Some(name) = existing_category(state, name) {
        return Ok(name);
    }
    let snap = state.engine.torrents_snapshot();
    let mut list = snap.settings.categories.clone();
    list.push(Category::new(name, None));
    state.engine.set_categories(list).await?;
    Ok(name.to_owned())
}

pub(super) async fn edit_category(ctx: &Ctx<'_>, create: bool) -> ApiResult {
    let name = ctx
        .p
        .text("category")
        .ok_or_else(|| bad("Category name is empty"))?
        .to_owned();
    if name.contains('\\') || name.starts_with('/') || name.ends_with('/') || name.contains("//") {
        return Err(conflict("Category name is invalid"));
    }
    let folder = ctx
        .p
        .text("savePath")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty());
    if let Some(f) = &folder
        && !f.is_absolute()
    {
        return Err(conflict(FULL_PATH));
    }
    let mut list = ctx.state.engine.torrents_snapshot().settings.categories.clone();
    match list.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&name)) {
        Some(c) if create && c.name != name => {
            return Err(conflict(format!(
                "Category already exists as \"{}\": names that differ only in case are one",
                c.name
            )));
        }
        Some(_) if create => return Err(conflict("Category already exists")),
        Some(c) => {
            if ctx.p.has("savePath") {
                c.folder = folder;
            }
            category_rules(&ctx.p, &mut c.rules)?;
        }
        None if create => {
            let mut c = Category::new(name, folder);
            category_rules(&ctx.p, &mut c.rules)?;
            list.push(c);
        }
        None => return Err(not_found("Category does not exist")),
    }
    save_categories(ctx.state, list).await?;
    Ok(Reply::ok())
}

/// Saves the categories. Downloads already past limits that the new list would have removed at
/// once (a category's action, or the global one where a category is gone) keep what they do
/// now, stopping instead: nobody is there to be asked (the window asks).
pub(super) async fn save_categories(state: &AppState, list: Vec<Category>) -> Result<(), ApiError> {
    let engine = &state.engine;
    let snap = engine.torrents_snapshot();
    let s = &snap.settings;
    let due = engine.would_remove(&bolttorrent_core::ShareTry {
        share: s.share.clone(),
        ratio: s.default_ratio_limit,
        seed_time_mins: s.default_seed_time_mins,
        categories: Some(list.clone()),
    });
    if !due.is_empty() {
        engine
            .keep_at_limit(due.into_iter().map(|(hash, _)| hash).collect())
            .await?;
    }
    engine.set_categories(list).await?;
    Ok(())
}

/// The options of `createCategory` and `editCategory` besides the name and `savePath`, as
/// qBittorrent 5.x names them (`downloadPathEnabled`, `downloadPath`, `ratioLimit`,
/// `seedingTimeLimit`, `inactiveSeedingTimeLimit`, `shareLimitAction`, `shareLimitsMode`), and
/// BoltTorrent's own (`upLimit`, `dlLimit` in bytes/s, `tags`, `autoNames`, `autoFiles`: masks
/// one per line). Only those given change.
fn category_rules(p: &Params, rules: &mut bolttorrent_core::CategoryRules) -> Result<(), ApiError> {
    use bolttorrent_core::DownloadPath;
    let enabled = p.bool("downloadPathEnabled");
    let path = p.text("downloadPath").map(PathBuf::from);
    if p.has("downloadPathEnabled") || p.has("downloadPath") {
        rules.download_path = match (enabled, path) {
            (Some(false), _) => DownloadPath::Off,
            (_, Some(f)) if !f.is_absolute() => return Err(conflict(FULL_PATH)),
            (_, Some(f)) => DownloadPath::Folder(f),
            // On without a folder of its own, or neither said: the global folder.
            (_, None) => DownloadPath::Global,
        };
    }
    let share = &mut rules.share;
    if let Some(v) = either(p, &["ratioLimit", "ratio_limit"]) {
        share.ratio = limit_param(v, |r| (r <= 9998.0).then_some(r as f32))?;
    }
    let mins = |v: f64| (v.fract() == 0.0).then(|| u32::try_from(v as i64).ok()).flatten();
    if let Some(v) = either(p, &["seedingTimeLimit", "seeding_time_limit"]) {
        share.seed_time_mins = limit_param(v, mins)?;
    }
    if let Some(v) = either(p, &["inactiveSeedingTimeLimit", "inactive_seeding_time_limit"]) {
        share.inactive_mins = limit_param(v, mins)?;
    }
    if let Some(v) = either(p, &["shareLimitAction", "share_limit_action"]) {
        share.action = qb::action_from(v).ok_or_else(|| bad(format!("Unknown action: {v}")))?;
    }
    if let Some(v) = either(p, &["shareLimitsMode", "share_limits_mode"]) {
        share.match_all = match v.trim() {
            "" | "Default" => None,
            "MatchAll" => Some(true),
            "MatchAny" => Some(false),
            _ => return Err(bad(format!("Unknown share limits mode: {v}"))),
        };
    }
    if p.has("upLimit") {
        rules.up_limit_kib = p.i64("upLimit").and_then(to_kib);
    }
    if p.has("dlLimit") {
        rules.down_limit_kib = p.i64("dlLimit").and_then(to_kib);
    }
    if let Some(tags) = p.get("tags") {
        rules.tags = tag_list(tags);
    }
    if let Some(masks) = p.get("autoNames") {
        rules.auto.names = bolttorrent_core::adding::parse_masks(masks);
    }
    if let Some(masks) = p.get("autoFiles") {
        rules.auto.files = bolttorrent_core::adding::parse_masks(masks);
    }
    Ok(())
}

/// The first of these parameters that is there: qBittorrent's WebAPI names (`ratioLimit`), else
/// those of its `categories.json` (`ratio_limit`).
fn either<'a>(p: &'a Params, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| p.get(k))
}

/// A share limit as qBittorrent writes it: -2 the global one, -1 none, else the value.
fn limit_param<T>(text: &str, own: impl Fn(f64) -> Option<T>) -> Result<LimitChoice<T>, ApiError> {
    let v: f64 = text
        .trim()
        .parse()
        .map_err(|_| bad(format!("Not a number: {text}")))?;
    Ok(match v {
        v if v <= -2.0 => LimitChoice::Global,
        v if v < 0.0 => LimitChoice::Unlimited,
        v => LimitChoice::Own(own(v).ok_or_else(|| bad(format!("Out of range: {text}")))?),
    })
}
