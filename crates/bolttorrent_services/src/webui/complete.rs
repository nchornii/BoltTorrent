//! BoltTorrent's own calls for "Mark as complete" (issue #29); qBittorrent has none.
//!
//! * `GET torrents/completionReport?hashes=a|b`: what marking would claim, from the names and
//!   sizes of the files only. Changes nothing.
//! * `POST torrents/setComplete` with `hashes` and `confirm=true`: takes the downloads as
//!   complete without reading their files. Each piece is then checked before it is first
//!   uploaded, and a damaged one sends its torrent to a full check. Without `confirm=true` it is
//!   refused (400), as the window asks first. All or nothing: when one of the torrents cannot be
//!   marked (a chosen file missing or of another size), none is, and the answer (409) says why.
//!   `hashes=all` is refused: the risk is taken for torrents one names.

use serde_json::{Value, json};

use super::{
    api::{ApiResult, Ctx, bad},
    http::Reply,
};

/// The words of a refusal without `confirm=true`.
const NEEDS_CONFIRM: &str = "Marking a torrent complete needs confirm=true. Its files are not read: each piece is checked before it is first uploaded, and a damaged one sends the torrent to a full check";

fn named(ctx: &Ctx<'_>) -> Result<Vec<String>, super::api::ApiError> {
    let (hashes, all) = ctx.hashes()?;
    if all {
        return Err(bad("Name the torrents to mark complete; 'all' is not accepted"));
    }
    Ok(hashes)
}

pub async fn report(ctx: &mut Ctx<'_>) -> ApiResult {
    let hashes = named(ctx)?;
    let reports = ctx.state.engine.completion_report(hashes).await?;
    let list: Vec<Value> = reports
        .iter()
        .map(|r| {
            json!({
                "hash": r.hash,
                "name": r.name,
                "can_mark": r.can_mark(),
                "refused": r.refused,
                "chosen_size": r.chosen_bytes,
                "claimed_size": r.claimed_bytes,
                "files": r.files.iter().map(|f| json!({
                    "index": f.index,
                    "name": f.path,
                    "size": f.expected,
                    "chosen": f.chosen,
                    // -1: not on the disk, or its size could not be read.
                    "size_on_disk": f.found.map_or(-1, |n| i64::try_from(n).unwrap_or(i64::MAX)),
                    "fits": f.fits(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(Reply::json(&list))
}

pub async fn set(ctx: &mut Ctx<'_>) -> ApiResult {
    let hashes = named(ctx)?;
    if ctx.p.bool("confirm") != Some(true) {
        return Err(bad(NEEDS_CONFIRM));
    }
    let work = ctx.state.engine.mark_complete(hashes, true);
    Ctx::accepted(false, async move {
        let mut batch = work.await?;
        for (hash, why) in &mut batch.failed {
            *why = format!("{hash}: {why}");
        }
        Ok(batch)
    })
    .await
}
