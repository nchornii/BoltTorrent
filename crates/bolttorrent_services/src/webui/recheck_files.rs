//! BoltTorrent's own calls for a check of chosen files (issue #42); qBittorrent checks the whole
//! torrent only.
//!
//! * `POST torrents/recheckFiles` with `hash` and `id` (`|` between them, as `filePrio` takes
//!   them): reads the pieces that touch these files, ahead of the checks nobody asked for, and
//!   changes only those. Answers at once. A paused torrent stays paused. More files asked for
//!   meanwhile join the same check; `torrents/recheck` takes over from it.
//!   With `cutExtra=true` a file that turns out good and longer than the torrent says loses the
//!   bytes after its end. Without it nothing on the disk changes, whatever is found.
//! * `POST torrents/stopRecheckFiles` with `hash` stops it. What it has read stays.
//!
//! In `torrents/files` a file has `bolttorrent_check` while it waits or is read, and then
//! `bolttorrent_checked` with what was found ([`found`]), until something of the file changes.

use bolttorrent_core::{FileFound, FileVerdict};
use serde_json::{Value, json};

use super::{
    api::{ApiResult, Ctx, bad, conflict},
    form::pipe_list,
    http::Reply,
};

pub async fn start(ctx: &Ctx<'_>) -> ApiResult {
    let ids: Result<Vec<usize>, _> =
        pipe_list(ctx.need("id")?).iter().map(|i| i.parse::<usize>()).collect();
    let ids = ids.map_err(|_| bad("File IDs must be integers"))?;
    let t = ctx.torrent()?;
    let files = ctx.state.engine.files(&t.info_hash)?;
    if ids.is_empty() || ids.iter().any(|i| !files.iter().any(|f| f.index == *i)) {
        return Err(conflict("File IDs are not valid"));
    }
    let cut = ctx.p.bool("cutExtra") == Some(true);
    ctx.state.engine.start_file_check(&t.info_hash, ids, cut).await?;
    Ok(Reply::ok())
}

pub fn stop(ctx: &Ctx<'_>) -> ApiResult {
    let t = ctx.torrent()?;
    ctx.state.engine.stop_file_check(&t.info_hash);
    Ok(Reply::ok())
}

/// `bolttorrent_checked` of a file: the `result` in a word, the bytes found whole (`good`), those
/// that cannot be confirmed (`unsure`) for the files in `hangs_on`, and the bytes after its end
/// (`extra`).
pub fn found(f: &FileFound) -> Value {
    let (result, extra) = match f.verdict() {
        FileVerdict::Whole => ("whole", 0),
        FileVerdict::Longer { extra } => ("longer", extra),
        FileVerdict::Unsure => ("unsure", 0),
        FileVerdict::Damaged => ("damaged", 0),
        FileVerdict::Part => ("partial", 0),
        FileVerdict::Missing => ("missing", 0),
        FileVerdict::Unreadable => ("unreadable", 0),
    };
    let mut v = json!({
        "result": result,
        "good": f.good,
        "unsure": f.unsure,
        "extra": extra,
        "hangs_on": f.hangs_on,
    });
    if let Some(why) = &f.unreadable {
        v["reason"] = json!(why);
    }
    v
}
