//! The demo's settings file (issue #37): a copy with passwords from the user's other computer,
//! where the drives have other letters. A file named "damaged…" cannot be read, and one named
//! "before import…" is this computer's own.

use std::path::PathBuf;

use anyhow::bail;
use serde_json::{Value, json};

use crate::api::types::{
    BackupChange, BackupDone, BackupLook, BackupMade, BackupNote, BackupPart, BackupParts,
    BackupService, BackupTake, FolderGap, FolderOf, RemotesCarried, RssCarried,
};

const TORRENTS: usize = 46;

pub(super) fn made(torrents: usize, to: PathBuf, parts: &BackupParts, secrets: bool) -> BackupMade {
    let torrents = if parts.contains(&BackupPart::Torrents) { torrents } else { 0 };
    BackupMade { file: to, bytes: 18_400 + 61_000 * torrents as u64, torrents, torrents_left: 0, secrets }
}

pub(super) fn look(file: PathBuf, folders: &[(String, PathBuf)]) -> anyhow::Result<BackupLook> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // The demo's paths are Windows' on a Mac too.
    let name = name.rsplit('\\').next().unwrap_or_default().to_owned();
    if name.starts_with("damaged") {
        bail!("The file is damaged or was changed after it was saved");
    }
    let own = name.starts_with("before import");
    let change = |part: BackupPart, key: &str, old: Value, new: Value| BackupChange {
        part,
        key: key.into(),
        old,
        new,
    };
    use BackupPart::{Categories, Schedule, Settings, Torrents, WebUi};
    let mut changes = vec![
        change(Settings, "upload_limit_kib", json!(null), json!(6000)),
        change(Settings, "max_active_downloads", json!(3), json!(5)),
        change(Settings, "default_ratio_limit", json!(2.0), json!(null)),
        change(Settings, "incomplete_ext", json!(false), json!(true)),
        change(Settings, "adding.excluded_names", json!([]), json!(["*.txt", "*.url", "sample*"])),
        change(Settings, "net.add_trackers", json!(""), json!("udp://a.example:80\nudp://b.example:80")),
        change(Settings, "window.theme", json!("system"), json!("dark")),
        change(Settings, "window.download_dir", json!("D:\\Downloads"), json!("E:\\Downloads")),
        change(Settings, "window.disk_guard_min_gb", json!(2), json!(20)),
        change(Settings, "window.layout", json!({}), json!({"tabs": 1})),
        change(Settings, "alerts.added", json!(false), json!(true)),
        change(Schedule, "schedule.enabled", json!(false), json!(true)),
        change(Schedule, "schedule.from", json!("09:00"), json!("08:30")),
        change(Schedule, "schedule.up_kib", json!(null), json!(500)),
        change(WebUi, "webui.port", json!(8080), json!(8181)),
    ];
    if own {
        changes.truncate(3);
        return Ok(BackupLook {
            file,
            fingerprint: "demo".into(),
            made_unix: super::unix_now() - 3 * 3600,
            app_version: env!("CARGO_PKG_VERSION").into(),
            system: "windows".into(),
            has: BackupPart::ALL.into_iter().filter(|p| *p != Torrents).collect(),
            secrets: true,
            own: true,
            changes,
            ..BackupLook::default()
        });
    }
    let gap = |folder: &str, torrents: usize, of: Vec<FolderOf>| FolderGap {
        folder: folder.into(),
        there: false,
        torrents,
        of,
    };
    let mut gaps = vec![
        gap("F:\\Films", 31, vec![FolderOf::Category("Films".into())]),
        gap("F:\\Music", 6, vec![FolderOf::Category("Music".into()), FolderOf::Rule("Live sets".into())]),
        gap("F:\\Watch", 0, vec![FolderOf::Watch]),
    ];
    gaps.retain(|g| !folders.iter().any(|(from, _)| *from == g.folder));
    Ok(BackupLook {
        file,
        fingerprint: "demo".into(),
        made_unix: super::unix_now() - 4 * 86400,
        app_version: env!("CARGO_PKG_VERSION").into(),
        system: "windows".into(),
        has: BackupPart::ALL.into_iter().collect(),
        secrets: true,
        own: false,
        changes,
        categories_new: vec!["Films".into(), "Music".into(), "Courses".into()],
        categories_changed: vec!["Linux".into()],
        tags_new: Vec::new(),
        rss: RssCarried { feeds_new: 4, rules_new: 2, rules_replaced: 1, ..RssCarried::default() },
        remotes: RemotesCarried { new: vec!["Seedbox".into()], bad: 0 },
        torrents_new: TORRENTS,
        torrents_here: 3,
        notes: vec![
            (Settings, BackupNote::PasswordNeeded { of: BackupService::Mail, in_file: true }),
            (Settings, BackupNote::ProgramLeft("C:\\Tools\\sort.exe \"%F\"".into())),
            (Settings, BackupNote::FilesMove(3)),
            (Categories, BackupNote::CategoryFolderKept("Linux".into())),
            (WebUi, BackupNote::StaysOff(BackupService::WebUi)),
            (Torrents, BackupNote::OrdinaryNetwork),
        ],
        gaps,
    })
}

pub(super) fn done(take: &BackupTake) -> BackupDone {
    let mut done = BackupDone {
        before: "C:\\Users\\you\\AppData\\Roaming\\bolttorrent\\backups\\before import 2026-12-22 14-02-11.json".into(),
        ..BackupDone::default()
    };
    if take.parts.contains(&BackupPart::Torrents) {
        done.torrents_added = TORRENTS - 1;
        done.torrents_failed = vec![(
            "Old lecture notes".into(),
            "D:\\Downloads\\notes.pdf is a file of the download \"Course notes\"".into(),
        )];
    }
    done
}
