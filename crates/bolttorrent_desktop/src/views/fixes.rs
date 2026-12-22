//! «Что починить» (round 14, idea 1): everything that is wrong now, in both networks, each with
//! the button that mends it. A badge with their number stands in Tablo's title bar and at the
//! head of Classic's status bar; a press opens the list over whatever tab is open.
//!
//! [`collect`] reads the troubles from the snapshot and the journal and knows nothing of the
//! window; [`FixesView`] draws the list and runs the buttons. Once mended a trouble is not in the
//! next snapshot, and its line goes. One the user can live with is put away by «Скрыть» (round
//! 25): it leaves the badge's count and waits at the foot of the list, under «Скрытые», until it
//! is brought back. A tracker stays hidden for good; anything else until it is mended, so that
//! the next time it happens is told again.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

use gpui_kit::{
    AnyElement, AsyncApp, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    canvas, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{
        EngineEvent, EventKind, IntakeLink, Kind, Link, PauseReason, Snapshot, StateName, Torrent,
    },
    app::CloseTop,
    format::{bytes, clock, duration, when},
    i18n::{L, Lang, lang, plural},
    model::{AppModel, SettingsSection, ToastAction, ToastTone},
    motion,
    prefs::Look,
    present::{after_colon, engine_text, files_missing, human_error},
    theme::{self, KeyStop as _, Palette, size as sz},
    trouble,
    views::{
        classic::status_h,
        details,
        dialogs::{inert_cover, press_shade, scroll_thumb, tip},
    },
};

// ---- what is wrong -------------------------------------------------------------------------------

/// What a button of the list does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Settings → Network, on the adapter's row.
    PickAdapter,
    /// The network's session starts again on the port it lost.
    RestorePort(Kind),
    /// Intake takes another free port; Air keeps its own (this one).
    FreePort(u16),
    NetworkSettings,
    /// Settings → Downloads, on the threshold of the disk guard.
    GuardSettings,
    /// The torrents ask their trackers now.
    AskTrackers(Vec<String>),
    /// The tracker at this host leaves these torrents.
    RemoveTracker(String, Vec<String>),
    /// The folder the torrent's files are in now (`details::mend`).
    Mend(String),
    /// A download's files go to another folder.
    MoveFiles(String),
    Check(String),
    /// A folder in Explorer.
    Reveal(String),
}

/// How loud a button is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// The main way out.
    Main,
    Plain,
    /// An outline: the second way.
    Quiet,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FixAct {
    pub label: String,
    pub icon: &'static str,
    pub tone: Tone,
    pub act: Act,
}

/// One trouble: one line of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    /// The same while the trouble lasts.
    pub key: String,
    pub net: Kind,
    /// Something stands; amber: it goes on, but worse than it could.
    pub red: bool,
    pub icon: &'static str,
    pub title: String,
    pub text: String,
    pub when: Option<String>,
    /// The torrent it is about, if it is about one.
    pub hash: Option<String>,
    pub acts: Vec<FixAct>,
    /// What «Скрыть» remembers it by: its key, and for a torrent its error too, so that another
    /// error of the same torrent shows.
    pub mute: String,
}

/// A hidden tracker stays hidden though it answers now and then; the rest is forgotten once
/// mended.
fn for_good(mute: &str) -> bool {
    mute.starts_with("tracker-")
}

/// What the troubles are read from.
pub struct Facts<'a> {
    pub snap: &'a Snapshot,
    /// The engine's journal, newest first.
    pub events: &'a [EngineEvent],
    /// Now and the start of this run, unix seconds.
    pub now: u64,
    pub run: u64,
    /// No adapter was ever chosen: the bar over Air's list says that (`views::hints`).
    pub needs_adapter: bool,
    /// Seeding through a VPN is on: without it nothing of Air is a trouble.
    pub air: bool,
    /// The disk guard's threshold, GB.
    pub guard_gb: u32,
    /// Free bytes by folder, for what stands on a full disk; asked while the list is open.
    pub free: &'a HashMap<String, u64>,
}

/// Air is called unreachable only after this long without anyone coming in.
const UNREACHED_SECS: u64 = 15 * 60;
/// A tracker is a trouble once nobody got an answer for this long; it asks again by itself.
const SILENT_SECS: u64 = 30 * 60;
/// One that has not answered in this run yet is given this long before it counts.
const FIRST_TRY_SECS: u64 = 5 * 60;

/// The troubles of both networks: Air's first, and in each the red ones first.
pub fn collect(f: &Facts) -> Vec<Fix> {
    let mut out = Vec::new();
    for net in [Kind::Air, Kind::Intake] {
        if net == Kind::Air && !f.air {
            continue;
        }
        let mut part = Vec::new();
        session(f, net, &mut part);
        trackers(f, net, &mut part);
        for t in f.snap.torrents.iter().filter(|t| t.kind == net) {
            part.extend(torrent(f, t));
        }
        guarded(f, net, &mut part);
        part.sort_by_key(|x| !x.red);
        out.extend(part);
    }
    out
}

fn l2(en: String, ru: String) -> String {
    match lang() {
        Lang::En => en,
        Lang::Ru => ru,
    }
}

/// "since 14:33" for what still lasts; an older day as elsewhere ("yesterday").
fn since(at: u64, now: u64) -> String {
    let short = when(at, now);
    if short == clock(at, false) {
        l2(format!("since {short}"), format!("с {short}"))
    } else {
        short
    }
}

fn newest<'a>(f: &Facts<'a>, want: impl Fn(&EngineEvent) -> bool) -> Option<&'a EngineEvent> {
    f.events.iter().find(|e| want(e))
}

fn act(label: impl Into<String>, icon: &'static str, tone: Tone, act: Act) -> FixAct {
    FixAct {
        label: label.into(),
        icon,
        tone,
        act,
    }
}

/// The adapter that is gone, Intake's session that does not start, the port that moved.
fn session(f: &Facts, net: Kind, out: &mut Vec<Fix>) {
    match net {
        Kind::Air => {
            if let Link::Waiting { reason, .. } = &f.snap.link
                && !f.needs_adapter
            {
                // Only a loss it has not come back from: the journal keeps earlier ones too, and
                // the engine notes none when it starts without the adapter.
                let lost = crate::health::losses(f.events, f.snap)
                    .last()
                    .filter(|l| l.gone)
                    .map(|l| l.at);
                let stands = match lost.map(|at| f.now.saturating_sub(at)) {
                    Some(s) if s >= 60 => l2(
                        format!("Air has stood for {}.", duration(s)),
                        format!("Эфир стоит {}.", duration(s)),
                    ),
                    _ => L("Air has stopped.", "Эфир стоит.").to_owned(),
                };
                out.push(Fix {
                    key: "adapter".into(),
                    mute: "adapter".into(),
                    net,
                    red: true,
                    icon: "unplug",
                    title: engine_text(reason).trim_end_matches('.').to_owned(),
                    text: format!(
                        "{stands} {}",
                        L(
                            "When it is back, seeding goes on by itself",
                            "Появится — раздача продолжится сама"
                        )
                    ),
                    when: lost.map(|at| since(at, f.now)),
                    hash: None,
                    acts: vec![act(
                        L("Choose another adapter", "Выбрать другой адаптер"),
                        "settings",
                        Tone::Plain,
                        Act::PickAdapter,
                    )],
                });
            }
        }
        Kind::Intake => {
            if let IntakeLink::Error { reason } = &f.snap.intake_link {
                let why = reason
                    .strip_prefix("Could not start the download session: ")
                    .unwrap_or(reason);
                let why = after_colon(engine_text(why).trim_end_matches('.'));
                let at = newest(f, |e| {
                    e.kind == EventKind::SessionError && e.scope == Some(Kind::Intake)
                });
                // The call names both ports: without Air's it would move that one too.
                let port = f
                    .snap
                    .settings
                    .air_port
                    .filter(|_| reason.to_lowercase().contains("port"));
                out.push(Fix {
                    key: "intake-session".into(),
                    mute: "intake-session".into(),
                    net,
                    red: true,
                    icon: "server",
                    title: l2(
                        format!("The network did not start: {why}"),
                        format!("Сеть не запустилась: {why}"),
                    ),
                    text: if port.is_some() {
                        L(
                            "It keeps trying by itself. You can take another port",
                            "Пробует снова сама. Можно взять другой порт",
                        )
                    } else {
                        L("It keeps trying by itself", "Пробует снова сама")
                    }
                    .to_owned(),
                    when: at.map(|e| since(e.at_unix, f.now)),
                    hash: None,
                    acts: vec![match port {
                        Some(air) => act(
                            L("Take a free port", "Взять свободный порт"),
                            "refresh-cw",
                            Tone::Main,
                            Act::FreePort(air),
                        ),
                        None => act(
                            L("Network settings", "Настройки сети"),
                            "settings",
                            Tone::Plain,
                            Act::NetworkSettings,
                        ),
                    }],
                });
            }
        }
    }
    let Some(moved) = trouble::port_moved(f.snap, net) else {
        return;
    };
    let (wanted, now) = (moved.wanted, moved.now);
    let back = act(
        l2(
            format!("Go back to port {wanted}"),
            format!("Вернуть порт {wanted}"),
        ),
        "rotate-ccw",
        Tone::Main,
        Act::RestorePort(net),
    );
    match net {
        Kind::Air => {
            let reach = &f.snap.air_reach;
            let Some(up) = reach.up_since_unix else {
                return;
            };
            let alone = f.now.saturating_sub(up);
            if reach.incoming > 0 || alone < UNREACHED_SECS {
                return;
            }
            let d = duration(alone);
            out.push(Fix {
                key: "air-port".into(),
                mute: "air-port".into(),
                net,
                red: false,
                icon: "router",
                title: L("Nobody connects to Air", "К Эфиру никто не подключается").to_owned(),
                text: l2(
                    format!(
                        "{d} without an incoming connection. Port {wanted} was busy, and Air listens on {now}. If the VPN forwards {wanted}, go back to it"
                    ),
                    format!(
                        "{d} без входящих. Порт {wanted} был занят, и Эфир слушает {now}. Если VPN пробрасывает {wanted}, верните его"
                    ),
                ),
                when: Some(since(up, f.now)),
                hash: None,
                acts: vec![back],
            });
        }
        // With UPnP the router follows the port by itself: nothing to mend.
        Kind::Intake if !f.snap.settings.intake_upnp => {
            let at = newest(f, |e| {
                e.kind == EventKind::PortFallback && e.scope == Some(Kind::Intake)
            });
            out.push(Fix {
                key: "intake-port".into(),
                mute: "intake-port".into(),
                net,
                red: false,
                icon: "router",
                title: l2(
                    format!("The port for incoming connections changed to {now}"),
                    format!("Порт для входящих сменился на {now}"),
                ),
                text: l2(
                    format!(
                        "Port {wanted} was busy. If the router forwards {wanted}, go back to it"
                    ),
                    format!(
                        "Порт {wanted} был занят. Если роутер пробрасывает {wanted}, верните его"
                    ),
                ),
                when: at.map(|e| since(e.at_unix, f.now)),
                hash: None,
                acts: vec![back],
            });
        }
        Kind::Intake => {}
    }
}

/// The tracker addresses nobody gets an answer from, one line for all the torrents of each.
fn trackers(f: &Facts, net: Kind, out: &mut Vec<Fix>) {
    // The journal holds earlier runs too: what failed then says nothing of now.
    let run = f
        .snap
        .air_reach
        .up_since_unix
        .filter(|_| net == Kind::Air)
        .map_or(f.run, |up| up.min(f.run));
    let checked: HashSet<&str> = f
        .snap
        .torrents
        .iter()
        .filter(|t| t.state == StateName::Checking)
        .map(|t| t.info_hash.as_str())
        .collect();
    let checking = |h: &String| checked.contains(h.as_str());
    for b in trouble::bad_trackers(f.snap, net) {
        // What is being checked is not announced yet: the error is an old one.
        if b.hashes.iter().all(checking) {
            continue;
        }
        let first_fail = || {
            let its: HashSet<&String> = b.hashes.iter().collect();
            f.events
                .iter()
                .rev()
                .find(|e| {
                    e.kind == EventKind::TrackerError
                        && e.at_unix >= run
                        && e.info_hash.as_ref().is_some_and(|h| its.contains(h))
                        && e.text.split(" · ").next() == Some(b.host.as_str())
                })
                .map(|e| e.at_unix)
        };
        let from = match b.last_ok_secs {
            Some(s) if s < SILENT_SECS => continue,
            Some(s) => Some(f.now.saturating_sub(s)),
            None => first_fail(),
        };
        if b.last_ok_secs.is_none()
            && from.is_some_and(|at| f.now.saturating_sub(at) < FIRST_TRY_SECS)
        {
            continue;
        }
        let n = b.hashes.len();
        let one = n == 1;
        let whose = crate::i18n::count(
            n as u64,
            ["torrent", "torrents"],
            match net {
                Kind::Air => ["раздачи", "раздач", "раздач"],
                Kind::Intake => ["загрузки", "загрузок", "загрузок"],
            },
        );
        let its = match (net, one) {
            (Kind::Air, true) => "этой раздачи",
            (Kind::Air, false) => "этих раздач",
            (Kind::Intake, true) => "этой загрузки",
            (Kind::Intake, false) => "этих загрузок",
        };
        let text = match (b.others_answer, one) {
            (true, _) => l2(
                format!(
                    "On {whose}. The other trackers of {} answer",
                    if one { "it" } else { "these torrents" }
                ),
                format!("У {whose}. Другие трекеры {its} отвечают"),
            ),
            (false, true) => l2(
                format!("On {whose}. No other tracker of it answers"),
                format!("У {whose}. Другие трекеры {its} тоже не отвечают"),
            ),
            (false, false) => l2(
                format!("On {whose}. Some of them have no other tracker that answers"),
                format!("У {whose}. Не у всех отвечает другой трекер"),
            ),
        };
        // Only a tracker they can do without is offered to be removed: with none that answers
        // left nobody would find them (and the engine keeps a private torrent's only one).
        let mut acts = Vec::new();
        if b.others_answer {
            acts.push(act(
                if one {
                    L("Remove the tracker", "Убрать трекер").to_owned()
                } else {
                    l2(format!("Remove from all {n}"), format!("Убрать у всех {n}"))
                },
                "trash",
                Tone::Plain,
                Act::RemoveTracker(b.host.clone(), b.hashes.clone()),
            ));
        }
        let running = b.hashes.iter().filter(|h| !checking(h)).cloned().collect();
        acts.push(act(
            L("Ask again", "Обновить"),
            "refresh-cw",
            if b.others_answer {
                Tone::Quiet
            } else {
                Tone::Main
            },
            Act::AskTrackers(running),
        ));
        out.push(Fix {
            key: format!("tracker-{net:?}-{}", b.host),
            mute: format!("tracker-{net:?}-{}", b.host),
            net,
            red: !b.others_answer,
            icon: "server-off",
            title: human_error(&format!("{} · {}", b.host, b.error)),
            text,
            when: from.map(|at| since(at, f.now)),
            hash: one.then(|| b.hashes[0].clone()),
            acts,
        });
    }
}

/// The number of "(os error 112)", as Windows counts: a Mac's own for the same trouble is turned
/// into it.
fn os_code(error: &str) -> Option<u32> {
    let (_, rest) = error.rsplit_once("(os error ")?;
    let code = rest.split_once(')')?.0.parse().ok()?;
    if !cfg!(target_os = "macos") {
        return Some(code);
    }
    Some(match code {
        1 | 13 => 5,
        6 | 19 => 21,
        16 | 26 => 32,
        20 => 3,
        28 | 69 => 112,
        2 => 2,
        // Its other numbers mean something else on Windows; it has none this big.
        code if code < 110 => return None,
        code => code,
    })
}

fn disk_full(t: &Torrent) -> bool {
    t.state == StateName::Error && matches!(t.error.as_deref().and_then(os_code), Some(39 | 112))
}

/// "D:" of a path, or the share it is on; the disk's name on a Mac.
pub(crate) fn disk_of(folder: &str) -> String {
    let drive = super::classic::drive_of(folder);
    if !drive.is_empty() {
        return drive;
    }
    #[cfg(target_os = "macos")]
    if folder.starts_with('/') {
        return crate::sys::startup_disk();
    }
    let parts: Vec<&str> = folder
        .split('\\')
        .filter(|s| !s.is_empty())
        .take(2)
        .collect();
    if folder.starts_with("\\\\") && parts.len() == 2 {
        format!("\\\\{}\\{}", parts[0], parts[1])
    } else {
        folder.to_owned()
    }
}

/// A torrent in error: what happened and the way out its error names.
fn torrent(f: &Facts, t: &Torrent) -> Option<Fix> {
    if t.state != StateName::Error {
        return None;
    }
    let error = t.error.as_deref().unwrap_or_default();
    let hash = || t.info_hash.clone();
    let at = newest(f, |e| {
        e.kind == EventKind::TorrentError && e.info_hash.as_deref() == Some(&t.info_hash)
    });
    let fix = |icon, what: String, text: String, acts| Fix {
        key: format!("torrent-{}", t.info_hash),
        mute: format!("torrent-{}|{error}", t.info_hash),
        net: t.kind,
        red: true,
        icon,
        title: format!("{}: {what}", t.name),
        text,
        when: at.map(|e| when(e.at_unix, f.now)),
        hash: Some(hash()),
        acts,
    };
    let check = |tone| {
        act(
            L("Check again", "Проверить снова"),
            "file-check",
            tone,
            Act::Check(hash()),
        )
    };
    let reveal = |label: &str| {
        act(
            label,
            "folder-open",
            Tone::Plain,
            Act::Reveal(t.folder.clone()),
        )
    };
    // The files were moved by hand: the torrent is pointed at where they are now (read and
    // checked there, nothing moved), or they are put back and checked again.
    if error.contains("iles are not in ") {
        return Some(fix(
            "triangle-alert",
            L("the files are missing", "файлов нет на месте").to_owned(),
            files_text(error, t.kind),
            vec![
                act(
                    details::mend_label(t),
                    "folder-search",
                    Tone::Main,
                    Act::Mend(hash()),
                ),
                check(Tone::Plain),
                reveal(L("Open folder", "Открыть папку")),
            ],
        ));
    }
    if files_missing(error) {
        return Some(fix(
            "triangle-alert",
            L("the files do not match", "файлы не совпадают").to_owned(),
            files_text(error, t.kind),
            vec![
                act(
                    details::mend_label(t),
                    "folder-search",
                    Tone::Main,
                    Act::Mend(hash()),
                ),
                check(Tone::Plain),
            ],
        ));
    }
    if disk_full(t) {
        let disk = disk_of(&t.folder);
        let need = bytes(t.selected_bytes.saturating_sub(t.progress_bytes));
        let text = match f.free.get(&t.folder) {
            Some(free) => l2(
                format!("{need} more needed, {} free", bytes(*free)),
                format!("Нужно ещё {need}, свободно {}", bytes(*free)),
            ),
            None => l2(format!("{need} more needed"), format!("Нужно ещё {need}")),
        };
        let mut acts = Vec::new();
        // Air's files are seeded where they are: only a download's can be carried over.
        if t.kind == Kind::Intake {
            acts.push(act(
                L("Move to another disk…", "Перенести на другой диск…"),
                "folder-input",
                Tone::Main,
                Act::MoveFiles(hash()),
            ));
        } else {
            acts.push(check(Tone::Main));
        }
        acts.push(reveal(L("Open folder", "Открыть папку")));
        return Some(fix(
            "hard-drive",
            l2(
                format!("no room on disk {disk}"),
                format!("на диске {disk} нет места"),
            ),
            text,
            acts,
        ));
    }
    let shut = match os_code(error) {
        Some(5) => Some((
            l2(
                format!("no access to {}", t.folder),
                format!("нет доступа к {}", t.folder),
            ),
            L(
                "Windows does not let the files be read. Check the folder's permissions",
                "Windows не даёт открыть файлы. Проверьте права на папку",
            ),
        )),
        Some(32 | 33) => Some((
            L(
                "a file is held by another program",
                "файл занят другой программой",
            )
            .to_owned(),
            L(
                "Close that program and check again",
                "Закройте эту программу и проверьте снова",
            ),
        )),
        Some(21) => Some((
            {
                let disk = disk_of(&t.folder);
                l2(
                    format!("disk {disk} is not ready"),
                    format!("диск {disk} не готов"),
                )
            },
            L(
                "Connect the disk and check again",
                "Подключите диск и проверьте снова",
            ),
        )),
        _ => None,
    };
    if let Some((what, text)) = shut {
        return Some(fix(
            "file-lock",
            what,
            text.to_owned(),
            vec![
                reveal(L("Show in folder", "Показать в папке")),
                check(Tone::Quiet),
            ],
        ));
    }
    Some(fix(
        "triangle-alert",
        L("stopped with an error", "остановка с ошибкой").to_owned(),
        engine_text(error).trim_end_matches('.').to_owned(),
        vec![check(Tone::Main)],
    ))
}

/// How much of the files still matches, and what to do.
fn files_text(error: &str, net: Kind) -> String {
    let share = error
        .strip_prefix("The files do not match the torrent: verified ")
        .and_then(|r| r.split_once(" bytes"))
        .and_then(|(r, _)| r.split_once(" of "))
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
    let Some((done, total)) = share else {
        return engine_text(error).trim_end_matches('.').to_owned();
    };
    let (done, total) = (bytes(done), bytes(total));
    let todo = match net {
        Kind::Air => L(
            "Choose the folder with the complete original files",
            "Укажите папку с полными исходными файлами",
        ),
        Kind::Intake => L(
            "Show where the files are now, or put them back and check again",
            "Укажите, где файлы теперь, или верните их и проверьте снова",
        ),
    };
    l2(
        format!("{done} of {total} verified. {todo}"),
        format!("Сверено {done} из {total}. {todo}"),
    )
}

/// Downloads the disk guard stopped: one line a disk.
fn guarded(f: &Facts, net: Kind, out: &mut Vec<Fix>) {
    let mut disks: Vec<(String, Vec<&Torrent>)> = Vec::new();
    for t in &f.snap.torrents {
        if t.kind != net
            || t.state != StateName::Paused
            || t.pause_reason != Some(PauseReason::DiskGuard)
        {
            continue;
        }
        let disk = disk_of(&t.folder);
        match disks.iter_mut().find(|(d, _)| *d == disk) {
            Some((_, list)) => list.push(t),
            None => disks.push((disk, vec![t])),
        }
    }
    for (disk, list) in disks {
        let first = list[0];
        let one = list.len() == 1;
        let gb = f.guard_gb;
        let what = l2(
            format!("paused, less than {gb} GB left on disk {disk}"),
            format!("пауза, на диске {disk} меньше {gb} ГБ"),
        );
        out.push(Fix {
            key: format!("guard-{disk}"),
            mute: format!("guard-{disk}"),
            net,
            red: false,
            icon: "circle-pause",
            title: if one {
                format!("{}: {what}", first.name)
            } else {
                let n = list.len() as u64;
                format!(
                    "{}: {what}",
                    crate::i18n::count(
                        n,
                        ["download", "downloads"],
                        ["загрузка", "загрузки", "загрузок"]
                    )
                )
            },
            text: if one {
                L(
                    "It stopped by itself and goes on once there is room",
                    "Встала сама и продолжит, когда место освободится",
                )
            } else {
                L(
                    "They stopped by themselves and go on once there is room",
                    "Встали сами и продолжат, когда место освободится",
                )
            }
            .to_owned(),
            when: None,
            hash: one.then(|| first.info_hash.clone()),
            acts: vec![
                act(
                    L("Open folder", "Открыть папку"),
                    "folder-open",
                    Tone::Plain,
                    Act::Reveal(first.folder.clone()),
                ),
                act(
                    L("Change the threshold", "Изменить порог"),
                    "settings",
                    Tone::Quiet,
                    Act::GuardSettings,
                ),
            ],
        });
    }
}

// ---- for the window ------------------------------------------------------------------------------

fn of_with(m: &AppModel, free: &HashMap<String, u64>) -> Vec<Fix> {
    let Some(snap) = m.snap.as_deref() else {
        return Vec::new();
    };
    collect(&Facts {
        snap,
        events: &m.events,
        now: crate::model::unix_now(),
        run: m.run_unix,
        needs_adapter: m.needs_adapter(),
        air: m.air_on(),
        guard_gb: m
            .app
            .as_ref()
            .map_or(bolttorrent_services::DEFAULT_DISK_GUARD_MIN_GB, |a| {
                a.disk_guard_min_gb
            }),
        free,
    })
}

/// Everything wrong now, but for what the user hid.
pub fn of(m: &AppModel) -> Vec<Fix> {
    split(m, of_with(m, &HashMap::new())).0
}

/// What is wrong now and hidden.
pub fn hidden(m: &AppModel) -> Vec<Fix> {
    if m.prefs.hidden_fixes.is_empty() {
        return Vec::new();
    }
    split(m, of_with(m, &HashMap::new())).1
}

/// The shown ones and the hidden ones.
fn split(m: &AppModel, all: Vec<Fix>) -> (Vec<Fix>, Vec<Fix>) {
    all.into_iter()
        .partition(|x| !m.prefs.hidden_fixes.contains(&x.mute))
}

/// «Скрытые ошибки: 2».
pub fn hidden_text(n: usize) -> String {
    l2(format!("Hidden problems: {n}"), format!("Скрытые ошибки: {n}"))
}

/// The engine is given this long to say what is wrong before a hidden trouble counts as mended:
/// at the start nothing has failed yet.
const SETTLE_SECS: u64 = 3 * 60;

impl AppModel {
    /// «Скрыть»: the trouble leaves the badge, and the toast brings it back.
    pub fn hide_fix(&mut self, mute: String, cx: &mut Context<Self>) {
        if self.prefs.hidden_fixes.contains(&mute) {
            return;
        }
        self.prefs.hidden_fixes.push(mute.clone());
        self.save_hidden_fixes(cx);
        let back = ToastAction {
            label: L("Bring back", "Вернуть").to_owned(),
            run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                m.show_fix(&mute, cx);
            }),
        };
        let text = if for_good(self.prefs.hidden_fixes.last().map_or("", String::as_str)) {
            L(
                "Hidden: this tracker is no longer counted",
                "Скрыто: этот трекер больше не считается ошибкой",
            )
        } else {
            L(
                "Hidden until it is mended and happens again",
                "Скрыто, пока не починится и не случится снова",
            )
        };
        self.toast(text, ToastTone::Info, Some(8), Some(back), cx);
        cx.notify();
    }

    /// «Вернуть»: the trouble counts again.
    pub fn show_fix(&mut self, mute: &str, cx: &mut Context<Self>) {
        let n = self.prefs.hidden_fixes.len();
        self.prefs.hidden_fixes.retain(|x| x != mute);
        if self.prefs.hidden_fixes.len() != n {
            self.save_hidden_fixes(cx);
            cx.notify();
        }
    }

    /// The list with its hidden part unfolded, even with nothing else in it.
    pub fn open_hidden_fixes(&mut self, cx: &mut Context<Self>) {
        self.fixes_open = !hidden(self).is_empty();
        self.fixes_hidden = self.fixes_open;
        cx.notify();
    }

    /// Forgets the hidden troubles that were mended (after each snapshot).
    pub fn settle_hidden_fixes(&mut self) {
        if self.prefs.hidden_fixes.iter().all(|x| for_good(x))
            || crate::model::unix_now().saturating_sub(self.run_unix) < SETTLE_SECS
        {
            return;
        }
        let now: HashSet<String> = of_with(self, &HashMap::new())
            .into_iter()
            .map(|x| x.mute)
            .collect();
        let n = self.prefs.hidden_fixes.len();
        self.prefs
            .hidden_fixes
            .retain(|x| for_good(x) || now.contains(x));
        if self.prefs.hidden_fixes.len() != n {
            let _ = self.write_hidden_fixes();
        }
    }

    fn save_hidden_fixes(&mut self, cx: &mut Context<Self>) {
        let saved = self.write_hidden_fixes();
        self.prefs_saved(saved, cx);
    }
}

/// What the badge says: how many, and whether any of them is red.
pub fn tally(m: &AppModel) -> (usize, bool) {
    let all = of(m);
    (all.len(), all.iter().any(|x| x.red))
}

/// «5 ошибок».
pub fn count_text(n: usize) -> String {
    format!(
        "{n} {}",
        plural(
            n as u64,
            ["problem", "problems"],
            ["ошибка", "ошибки", "ошибок"]
        )
    )
}

pub fn badge_tip(n: usize) -> String {
    l2(
        format!("{}: what to fix and how", count_text(n)),
        format!("{}: что починить и как", count_text(n)),
    )
}

/// The badge's red, or amber when nothing stands: its words, its ground and its edge.
pub fn badge_colors(red: bool, p: &Palette) -> (Hsla, Hsla, Hsla) {
    let c = if red { p.red } else { p.amber };
    (c, soft(c, p), c.opacity(0.4))
}

fn soft(c: Hsla, p: &Palette) -> Hsla {
    c.opacity(if p.dark { 0.13 } else { 0.10 })
}

/// Put in the badge (which is `relative`): remembers where it stands, for the list to hang from.
pub fn badge_probe(m: &AppModel) -> impl IntoElement + use<> {
    let at = m.fixes_at.clone();
    canvas(
        move |b, window, _| {
            if at.get() != Some(b) {
                at.set(Some(b));
                window.on_next_frame(|window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A press on the badge: opens the list, or closes it.
pub fn press_badge(m: &mut AppModel, e: &ClickEvent, cx: &mut Context<AppModel>) {
    // The same press, going down, has just closed the list (it was beside it).
    let shut = m.fixes_shut_at.take();
    if let ClickEvent::Mouse(c) = e
        && shut == Some(c.down.position)
    {
        return;
    }
    let open = !m.fixes_open;
    m.open_fixes(open, cx);
}

/// The list's width, and the room it leaves at the window's edges.
const WIDTH: f32 = 470.;
const EDGE: f32 = 8.;
/// Between the badge and the list.
const GAP: f32 = 6.;

pub struct FixesView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    back: Option<FocusHandle>,
    open: bool,
    presence: motion::Presence,
    /// What it showed last, to leave the way it was: what counts, and what is hidden.
    last: (Vec<Fix>, Vec<Fix>),
    scroll: ScrollHandle,
    free: HashMap<String, u64>,
    /// Asks for the free space while the list is open.
    poll: Option<Task<()>>,
}

impl FixesView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, model, cx| {
            // Everything mended, or a dialog over it (a button of its own opens Settings).
            let m = model.read(cx);
            let empty = || of(m).is_empty() && !(m.fixes_hidden && !hidden(m).is_empty());
            if m.fixes_open && (m.modal_open() || empty()) {
                model.update(cx, |m, cx| m.open_fixes(false, cx));
            }
            cx.notify();
        })
        .detach();
        Self {
            model,
            focus: cx.focus_handle(),
            back: None,
            open: false,
            presence: motion::Presence::default(),
            last: Default::default(),
            scroll: ScrollHandle::new(),
            free: HashMap::new(),
            poll: None,
        }
    }

    /// The focus goes into the list while it is open, and back when it closes, unless a press
    /// took it elsewhere.
    fn sync(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if open == self.open {
            return;
        }
        self.open = open;
        if open {
            self.back = window.focused(cx);
            self.scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
            let h = self.focus.clone();
            window.defer(cx, move |window, cx| window.focus(&h, cx));
            self.poll = Some(self.ask_free(cx));
            return;
        }
        self.poll = None;
        let back = self.back.take();
        if self.focus.contains_focused(window, cx)
            && let Some(back) = back
        {
            window.defer(cx, move |window, cx| window.focus(&back, cx));
        }
    }

    fn ask_free(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Ok((b, folders)) = this.read_with(cx, |this, cx| {
                    let m = this.model.read(cx);
                    let mut folders: Vec<String> = m
                        .snap
                        .as_deref()
                        .map(|s| s.torrents.iter().filter(|t| disk_full(t)))
                        .into_iter()
                        .flatten()
                        .map(|t| t.folder.clone())
                        .collect();
                    folders.dedup();
                    (m.backend(), folders)
                }) else {
                    return;
                };
                for folder in folders {
                    if let Ok(Some(free)) = b.free_space(&folder).await {
                        let _ = this.update(cx, |this, cx| {
                            if this.free.insert(folder, free) != Some(free) {
                                cx.notify();
                            }
                        });
                    }
                }
                cx.background_executor()
                    .timer(Duration::from_secs(10))
                    .await;
            }
        })
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_fixes(false, cx));
    }

    /// The torrent of a line: its tab, its row, its details.
    fn show(&mut self, net: Kind, hash: String, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.open_fixes(false, cx);
            if m.stats_open || (!m.merged() && m.mode != net) {
                m.set_mode(net, cx);
            }
            m.open_details(Some(hash), None, cx);
        });
    }

    fn run(&mut self, what: Act, cx: &mut Context<Self>) {
        let model = self.model.clone();
        match what {
            Act::PickAdapter => model.update(cx, |m, cx| m.pick_adapter(cx)),
            Act::NetworkSettings => model.update(cx, |m, cx| {
                m.open_settings(true, Some(SettingsSection::Network), cx)
            }),
            Act::GuardSettings => model.update(cx, |m, cx| {
                m.settings_start = Some("jump:set-num-DiskGuardMinGb".into());
                m.open_settings(true, Some(SettingsSection::Downloads), cx)
            }),
            Act::RestorePort(net) => {
                model.update(cx, |m, cx| trouble::restore_port(m, net, cx));
            }
            Act::FreePort(air) => model.update(cx, |m, cx| {
                let call = m.backend().set_ports(Some(air), None);
                m.act(
                    L("Couldn't change the port", "Не удалось сменить порт"),
                    call,
                    cx,
                )
                .detach();
            }),
            Act::AskTrackers(list) => model.update(cx, |m, cx| trouble::ask_again(m, list, cx)),
            Act::RemoveTracker(host, list) => {
                model.update(cx, |m, cx| trouble::remove_tracker(m, host, list, cx));
            }
            Act::Mend(hash) => {
                let t = model.read(cx).torrent(&hash).cloned();
                if let Some(t) = t {
                    details::mend(&model, &t, cx);
                }
            }
            Act::MoveFiles(hash) => {
                super::dialogs::move_storage_dialog(model, hash, |_: &mut Self, _, _| {}, cx);
            }
            Act::Check(hash) => model.update(cx, |m, cx| {
                let call = m.backend().recheck(&hash);
                m.act(
                    L("Couldn't start the check", "Не удалось начать проверку"),
                    call,
                    cx,
                )
                .detach();
            }),
            Act::Reveal(folder) => model.update(cx, |m, cx| {
                let call = m.backend().reveal(&folder);
                m.act(
                    L("Couldn't open the folder", "Не удалось открыть папку"),
                    call,
                    cx,
                )
                .detach();
            }),
        }
    }

    // ---- drawing -----------------------------------------------------------------------------

    fn button(
        &self,
        i: usize,
        j: usize,
        b: &FixAct,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let clear = gpui_kit::transparent_black();
        let (bg, fg, hover) = match b.tone {
            Tone::Main => (
                p.k,
                p.k_ink,
                theme::mix(
                    p.k,
                    if p.dark {
                        gpui_kit::white()
                    } else {
                        gpui_kit::black()
                    },
                    0.88,
                ),
            ),
            Tone::Plain => (p.raise_2, p.text, p.raise_3),
            Tone::Quiet => (clear, p.text, p.raise_2),
        };
        let press = press_shade(bg, hover, p);
        let what = b.act.clone();
        let id = format!("fix-{i}-{j}");
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id.clone())
            .relative()
            .flex_shrink_0()
            .max_w_full()
            .min_h(px(28.))
            .px(px(10.))
            .rounded(theme::r(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(theme::fs(12.))
            .line_height(theme::fs(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .bg(bg)
            .text_color(fg)
            .when(b.tone == Tone::Quiet, |d| {
                d.border_1().border_color(p.line_2)
            })
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(press))
            .child(theme::svg_icon_inherit(b.icon, 16.))
            .child(div().min_w_0().truncate().child(b.label.clone()))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.run(what.clone(), cx)
            }))
            .into_any_element()
    }

    fn line(&self, i: usize, x: &Fix, last: bool, p: &Palette, cx: &mut Context<Self>) -> Div {
        let tone = if x.red { p.red } else { p.amber };
        let words = div()
            .id(SharedString::from(format!("fix-line-{i}")))
            .debug_selector(move || format!("fix-line-{i}"))
            .relative()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .text_size(theme::fs(13.))
                    .line_height(theme::fs(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(x.title.clone()),
            )
            .child(
                div()
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(17.))
                    .text_color(p.text_2)
                    .child(x.text.clone()),
            )
            .when_some(x.hash.clone(), |d, h| {
                // The line of one torrent leads to it; the light reaches past the words.
                let (net, hover) = (x.net, p.raise_2);
                d.mx(px(-6.))
                    .px(px(6.))
                    .my(px(-3.))
                    .py(px(3.))
                    .rounded(theme::r(6.))
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(hover))
                    .tooltip(tip(L("Show this torrent", "Показать эту раздачу")))
                    .on_click(cx.listener(move |this, _, _, cx| this.show(net, h.clone(), cx)))
            });
        let when = x.when.clone().map(|w| {
            div()
                .flex_shrink_0()
                .text_size(theme::fs(11.5))
                .line_height(theme::fs(17.))
                .font_features(theme::tnum())
                .text_color(p.text_3)
                .whitespace_nowrap()
                .child(w)
        });
        let acts = div().flex().flex_wrap().gap(px(6.)).mt(px(8.)).children(
            x.acts
                .iter()
                .enumerate()
                .map(|(j, b)| self.button(i, j, b, p, cx))
                .collect::<Vec<_>>(),
        );
        let aside = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(1.))
            .children(when)
            .child(self.hide_button(i, x, p, cx));
        div()
            .flex()
            .items_start()
            .gap(px(11.))
            .py(px(10.))
            .when(!last, |d| d.border_b_1().border_color(p.line))
            .child(
                div()
                    .flex_shrink_0()
                    .size(px(28.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(soft(tone, p))
                    .child(theme::svg_icon(x.icon, 16., tone)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(11.))
                            .child(div().flex_1().min_w_0().child(words))
                            .child(aside),
                    )
                    // Under the time too: two long buttons fit side by side.
                    .child(acts),
            )
    }

    /// «Скрыть» at the end of a line's buttons: plain words, the quietest thing there.
    fn hide_button(&self, i: usize, x: &Fix, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let mute = x.mute.clone();
        quiet_word(format!("fix-hide-{i}"), "eye-off", L("Hide", "Скрыть"), p)
            .h(px(24.))
            .mr(px(-8.))
            .tooltip(tip(if for_good(&x.mute) {
                L(
                    "Stop counting this tracker as a problem",
                    "Больше не считать этот трекер ошибкой",
                )
            } else {
                L(
                    "Put it away until it is mended and happens again",
                    "Убрать, пока не починится и не случится снова",
                )
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let mute = mute.clone();
                this.model.update(cx, |m, cx| m.hide_fix(mute, cx));
            }))
            .into_any_element()
    }

    /// The foot of the list: how many are hidden, and, unfolded, each with «Вернуть».
    fn hidden_part(&self, list: &[Fix], p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        if list.is_empty() {
            return None;
        }
        let open = self.model.read(cx).fixes_hidden;
        let head = quiet_word(
            "fixes-hidden".to_owned(),
            if open { "chevron-down" } else { "chevron-right" },
            &hidden_text(list.len()),
            p,
        )
        .ml(px(-8.))
        .on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.model.update(cx, |m, cx| {
                m.fixes_hidden = !m.fixes_hidden;
                cx.notify();
            });
        }));
        let lines = list.iter().enumerate().filter(|_| open).map(|(i, x)| {
            let mute = x.mute.clone();
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(theme::fs(12.))
                        .line_height(theme::fs(17.))
                        .text_color(p.text_2)
                        .child(x.title.clone()),
                )
                .child(
                    quiet_word(format!("fix-show-{i}"), "eye", L("Bring back", "Вернуть"), p)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let mute = mute.clone();
                            this.model.update(cx, |m, cx| m.show_fix(&mute, cx));
                        })),
                )
        });
        Some(
            div()
                .flex()
                .flex_col()
                .items_start()
                .py(px(6.))
                .child(head)
                .child(div().w_full().flex().flex_col().children(lines)),
        )
    }

    fn card(
        &self,
        list: &[Fix],
        hidden: &[Fix],
        leaving: bool,
        max_h: f32,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        // One network needs no heading: the list's own says how many there are.
        let headed = self.model.read(cx).air_on();
        let names = [
            L("Air · VPN seeding", "Эфир · раздача через VPN"),
            L("Regular network", "Обычная сеть"),
        ];
        let mut body = div().flex().flex_col();
        for (net, name) in [Kind::Air, Kind::Intake].into_iter().zip(names) {
            let n = list.iter().filter(|x| x.net == net).count();
            if n == 0 {
                continue;
            }
            body = body.when(headed, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .pt(px(8.))
                        .child(theme::caps(name, p))
                        .child(
                            div()
                                .text_size(theme::fs(10.5))
                                .text_color(p.text_3)
                                .child(n.to_string()),
                        ),
                )
            });
            let of_net = list.iter().enumerate().filter(|(_, x)| x.net == net);
            for (k, (i, x)) in of_net.enumerate() {
                body = body.child(self.line(i, x, k + 1 == n, p, cx));
            }
        }
        let foot = self.hidden_part(hidden, p, cx);
        body = body.children(foot.map(|d| {
            d.when(!list.is_empty(), |d| d.border_t_1().border_color(p.line))
        }));
        let head = div()
            .flex_shrink_0()
            .mx(px(14.))
            .pb(px(6.))
            .border_b_1()
            .border_color(p.line)
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(theme::fs(14.))
                    .line_height(theme::fs(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(L("What to fix", "Что починить")),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(list.len().to_string()),
            )
            .child(
                super::dialogs::icon_button(
                    "fixes-close",
                    theme::svg_icon_inherit("x", 12.),
                    22.,
                    32.,
                    6.,
                    p.text_3,
                    p.text,
                    p,
                )
                // The last stop: Tab goes through what mends first.
                .tab_index(1)
                .tooltip(tip(L("Close (Esc)", "Закрыть (Esc)")))
                .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            );
        div()
            .id("fixes")
            .debug_selector(|| "fixes".into())
            .occlude()
            .w_full()
            .max_h(px(max_h))
            .flex()
            .flex_col()
            .pt(px(12.))
            .pb(px(4.))
            .bg(p.menu)
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(14.))
            .overflow_hidden()
            .shadow(p.shadow())
            .text_color(p.text)
            .font_weight(FontWeight::NORMAL)
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_shrink(1.)
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("fixes-scroll")
                            .track_scroll(&self.scroll)
                            .key_scroll(&self.scroll)
                            .flex_shrink(1.)
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(14.))
                            .child(body),
                    )
                    .children(scroll_thumb(&self.scroll, p.line_2)),
            )
            .when(!leaving, |d| {
                d.track_focus(&self.focus)
                    .on_action(cx.listener(|this, _: &CloseTop, _, cx| this.close(cx)))
                    // A press in the list stays in it.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down_out(cx.listener(|this, e: &gpui_kit::MouseDownEvent, _, cx| {
                        let at = e.position;
                        this.model.update(cx, |m, cx| {
                            m.fixes_shut_at = Some(at);
                            m.open_fixes(false, cx);
                        });
                    }))
            })
            .when(leaving, |d| d.child(inert_cover("fixes")))
    }
}

/// A button that is only an icon and a word: it lights under the pointer.
fn quiet_word(id: String, icon: &'static str, label: &str, p: &Palette) -> Stateful<Div> {
    let (hover, hover_bg) = (p.text, p.raise_2);
    div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .relative()
        .flex_shrink_0()
        .h(px(28.))
        .px(px(8.))
        .rounded(theme::r(8.))
        .flex()
        .items_center()
        .gap(px(5.))
        .text_size(theme::fs(12.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .text_color(p.text_3)
        .cursor_pointer()
        .key_stop()
        .hover(move |s| s.text_color(hover).bg(hover_bg))
        .child(theme::svg_icon_inherit(icon, 16.))
        .child(label.to_owned())
}

/// Where the list goes: its left edge, its top or its distance from the window's bottom, and
/// how tall it may be. In Tablo it hangs under the badge, its right edge on the badge's; in
/// Classic it stands on the status bar. It never leaves the window.
fn place(look: Look, badge: (f32, f32, f32, f32), vw: f32, vh: f32) -> (f32, f32, f32, f32) {
    let (left, top, right, bottom) = badge;
    let w = WIDTH.min(vw - 2. * EDGE);
    let max_left = (vw - EDGE - w).max(EDGE);
    match look {
        Look::Tablo => {
            let y = bottom + GAP;
            ((right - w).clamp(EDGE, max_left), y, w, vh - y - EDGE)
        }
        Look::Classic => {
            let up = vh - top + GAP;
            (left.clamp(EDGE, max_left), up, w, vh - up - EDGE)
        }
    }
}

impl Render for FixesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (open, look, at) = {
            let m = self.model.read(cx);
            (m.fixes_open, m.look(), m.fixes_at.get())
        };
        self.sync(open, window, cx);
        let Some(v) = self
            .presence
            .tick(open, motion::POP_IN, motion::POP_OUT, window, cx)
        else {
            self.last = Default::default();
            return div().into_any_element();
        };
        if open {
            let m = self.model.read(cx);
            self.last = split(m, of_with(m, &self.free));
        }
        let p = theme::colors(cx);
        let vp = window.viewport_size();
        let (vw, vh) = (vp.width.as_f32(), vp.height.as_f32());
        let badge = at.map_or_else(
            // Not drawn yet (the first frame): about where it will be.
            || match look {
                Look::Tablo => (vw - 290., 8., vw - 240., sz::title_bar() - 8.),
                Look::Classic => (12., vh - status_h(), 90., vh),
            },
            |b| {
                (
                    b.left().as_f32(),
                    b.top().as_f32(),
                    b.right().as_f32(),
                    b.bottom().as_f32(),
                )
            },
        );
        let (x, y, w, max_h) = place(look, badge, vw, vh);
        let last = std::mem::take(&mut self.last);
        let card = self.card(&last.0, &last.1, !open, max_h, &p, cx);
        self.last = last;
        let card: AnyElement = if open {
            gpui_kit::base::FocusTrapElement::focus_trap(card, "fixes", &self.focus)
                .into_any_element()
        } else {
            card.into_any_element()
        };
        let up = look == Look::Classic;
        motion::drop(
            div()
                .absolute()
                .left(px(x))
                .w(px(w))
                .map(|d| if up { d.bottom(px(y)) } else { d.top(px(y)) })
                .child(card),
            v,
            up,
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{
            Backend as _, Tracker,
            demo::{DemoBackend, DemoOptions},
        },
        i18n::{TEST_LOCK, set_lang},
        views::list::sort::tests::torrent as a_torrent,
    };

    const NOW: u64 = 1_800_000_000;

    fn snap(torrents: Vec<Torrent>) -> Snapshot {
        let demo = DemoBackend::without_clock(DemoOptions::default());
        let mut s = futures::FutureExt::now_or_never(demo.snapshot())
            .expect("the demo answers at once")
            .unwrap();
        s.torrents = torrents;
        s.air_reach.up_since_unix = Some(NOW - 7200);
        s
    }

    fn read(s: &Snapshot, events: &[EngineEvent], needs_adapter: bool) -> Vec<Fix> {
        collect(&Facts {
            snap: s,
            events,
            now: NOW,
            run: NOW - 7200,
            needs_adapter,
            air: true,
            guard_gb: 5,
            free: &HashMap::new(),
        })
    }

    fn event(ago: u64, kind: EventKind, text: &str, hash: Option<&str>) -> EngineEvent {
        EngineEvent {
            id: 0,
            at_unix: NOW - ago,
            kind,
            info_hash: hash.map(str::to_owned),
            name: None,
            text: text.into(),
            scope: None,
            hidden: false,
        }
    }

    fn tracker(host: &str, error: Option<&str>, ok: Option<u64>) -> Tracker {
        Tracker {
            host: host.into(),
            seeders: None,
            leechers: None,
            last_ok_secs: ok,
            next_announce_secs: None,
            error: error.map(str::to_owned),
            contacted: true,
            updating: false,
            warning: None,
        }
    }

    fn broken(hash: &str, kind: Kind, error: &str) -> Torrent {
        let mut t = a_torrent(hash, kind, StateName::Error);
        t.error = Some(error.into());
        t.folder = "D:\\Downloads\\x".into();
        t
    }

    fn keys(list: &[Fix]) -> Vec<&str> {
        list.iter().map(|x| x.key.as_str()).collect()
    }

    fn acts(x: &Fix) -> Vec<&Act> {
        x.acts.iter().map(|b| &b.act).collect()
    }

    #[test]
    fn nothing_wrong_is_an_empty_list() {
        let _g = TEST_LOCK.lock();
        let s = snap(vec![a_torrent("a", Kind::Air, StateName::Seeding)]);
        assert!(read(&s, &[], false).is_empty());
    }

    #[test]
    fn a_missing_adapter_is_red_unless_none_was_ever_chosen() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let mut s = snap(Vec::new());
        s.link = Link::Waiting {
            reason: "Adapter \"TorrentVPN\" not found".into(),
            adapter: "TorrentVPN".into(),
        };
        let lost = [event(720, EventKind::AdapterLost, "", None)];
        let list = read(&s, &lost, false);
        assert_eq!(keys(&list), ["adapter"]);
        assert!(list[0].red);
        assert!(
            list[0].text.starts_with("Эфир стоит 12\u{a0}мин."),
            "{}",
            list[0].text
        );
        assert_eq!(acts(&list[0]), [&Act::PickAdapter]);
        assert!(
            read(&s, &lost, true).is_empty(),
            "the first-run bar says it"
        );
        set_lang(Lang::En);
    }

    /// The adapter was lost three days ago and came back; today BoltTorrent started before the
    /// VPN. Air has not stood for three days.
    #[test]
    fn an_old_loss_does_not_tell_how_long_air_stands_now() {
        let _g = TEST_LOCK.lock();
        let mut s = snap(Vec::new());
        s.link = Link::Waiting {
            reason: "Adapter \"VPN\" not found".into(),
            adapter: "VPN".into(),
        };
        let was = [
            event(3 * 86_400 - 60, EventKind::AdapterBack, "", None),
            event(3 * 86_400, EventKind::AdapterLost, "", None),
        ];
        let list = read(&s, &was, false);
        assert!(list[0].text.starts_with("Air has stopped."), "{}", list[0].text);
        assert_eq!(list[0].when, None);
    }

    /// One tracker of a big list goes silent: the tally is made at every draw of the title bar.
    #[test]
    fn a_silent_tracker_of_twenty_thousand_torrents_is_counted_at_once() {
        let _g = TEST_LOCK.lock();
        let list = (0..20_000)
            .map(|i| {
                let mut t = a_torrent("a", Kind::Air, StateName::Seeding);
                t.info_hash = format!("{i:040x}");
                t.trackers = vec![tracker("bt.example.org", Some("timed out"), Some(7200))];
                t
            })
            .collect();
        let s = snap(list);
        let t = web_time::Instant::now();
        let found = read(&s, &[], false);
        let took = t.elapsed();
        println!("20000 torrents, one silent tracker: {took:?}");
        assert_eq!(keys(&found), ["tracker-Air-bt.example.org"]);
        assert!(took < std::time::Duration::from_secs(2), "{took:?}");
    }

    #[test]
    fn a_moved_port_counts_only_while_nobody_comes_in() {
        let _g = TEST_LOCK.lock();
        let mut s = snap(Vec::new());
        s.link = Link::Up {
            adapter: "VPN".into(),
            address: "10.8.0.6".into(),
            listen_port: Some(50122),
        };
        s.settings.air_port_lost = Some(51413);
        s.air_reach.incoming = 0;
        s.air_reach.up_since_unix = Some(NOW - 14 * 60);
        assert!(read(&s, &[], false).is_empty(), "too early to tell");
        s.air_reach.up_since_unix = Some(NOW - 15 * 60);
        let list = read(&s, &[], false);
        assert_eq!(keys(&list), ["air-port"]);
        assert!(!list[0].red, "Air goes on: amber");
        assert_eq!(acts(&list[0]), [&Act::RestorePort(Kind::Air)]);
        s.air_reach.incoming = 1;
        assert!(read(&s, &[], false).is_empty(), "they do come in");

        // Intake's matters only when the router does not follow it by itself.
        s.intake_link = IntakeLink::Up {
            listen_port: Some(50000),
        };
        s.settings.intake_port_lost = Some(6881);
        s.settings.intake_upnp = true;
        assert!(read(&s, &[], false).is_empty());
        s.settings.intake_upnp = false;
        assert_eq!(keys(&read(&s, &[], false)), ["intake-port"]);
    }

    #[test]
    fn intakes_session_offers_a_port_only_when_the_port_is_to_blame() {
        let _g = TEST_LOCK.lock();
        let mut s = snap(Vec::new());
        let mut with = |reason: &str| {
            s.intake_link = IntakeLink::Error {
                reason: format!("Could not start the download session: {reason}"),
            };
            let list = read(&s, &[], false);
            assert_eq!(keys(&list), ["intake-session"]);
            assert!(list[0].red && list[0].net == Kind::Intake);
            list[0].acts[0].act.clone()
        };
        assert_eq!(
            with("Could not open a free TCP and UDP port"),
            Act::FreePort(51413)
        );
        assert_eq!(with("Adapter \"Wi-Fi\" not found"), Act::NetworkSettings);
    }

    #[test]
    fn a_silent_tracker_counts_after_half_an_hour() {
        let _g = TEST_LOCK.lock();
        let with = |ok: Option<u64>, other: Option<&str>, events: &[EngineEvent]| {
            let mut t = a_torrent("a", Kind::Air, StateName::Seeding);
            t.trackers = vec![
                tracker("dead.example", Some("timed out"), ok),
                tracker("ok.example", other, Some(10)),
            ];
            let mut b = a_torrent("b", Kind::Air, StateName::Seeding);
            b.trackers = t.trackers.clone();
            read(&snap(vec![t, b]), events, false)
        };
        assert!(
            with(Some(1700), None, &[]).is_empty(),
            "one time-out is nothing"
        );
        let list = with(Some(1800), None, &[]);
        assert_eq!(keys(&list), ["tracker-Air-dead.example"]);
        assert!(!list[0].red, "the others answer: amber");
        let both = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(
            acts(&list[0]),
            [
                &Act::RemoveTracker("dead.example".into(), both.clone()),
                &Act::AskTrackers(both)
            ]
        );
        assert_eq!(list[0].hash, None, "it is about two torrents");
        // Never answered in this run: as soon as the first tries are over.
        assert_eq!(with(None, None, &[]).len(), 1);
        let at = |ago| {
            let text = "dead.example · timed out";
            [event(ago, EventKind::TrackerError, text, Some("a"))]
        };
        assert!(
            with(None, None, &at(60)).is_empty(),
            "it has only just started"
        );
        assert_eq!(with(None, None, &at(600)).len(), 1);
        // No one else answers: red, and the other silent one is not long enough silent.
        let list = with(Some(4000), Some("timed out"), &[]);
        assert_eq!(list.len(), 1);
        assert!(list[0].red);
        let both = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(
            acts(&list[0]),
            [&Act::AskTrackers(both)],
            "the last one they have is not offered to be removed"
        );
    }

    #[test]
    fn each_error_of_a_torrent_names_its_own_way_out() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let one = |t: Torrent| {
            let list = read(&snap(vec![t]), &[], false);
            assert_eq!(list.len(), 1);
            assert!(list[0].red);
            assert!(list[0].hash.is_some());
            list.into_iter().next().unwrap()
        };
        let gone = "The files do not match the torrent: verified 2147483648 of 2576980377 bytes (83.3%). This torrent is set to seed only. Choose the folder";
        let x = one(broken("a", Kind::Air, gone));
        assert_eq!(acts(&x), [&Act::Mend("a".into()), &Act::Check("a".into())]);
        assert_eq!(x.acts[0].label, "Указать папку с файлами…");
        assert_eq!(x.acts[0].tone, Tone::Main);
        assert_eq!(
            x.text,
            "Сверено 2,0\u{a0}ГБ из 2,4\u{a0}ГБ. Укажите папку с полными исходными файлами"
        );
        let mac = cfg!(target_os = "macos");
        for code in if mac { [112, 28] } else { [112, 39] } {
            let mut t = broken(
                "b",
                Kind::Intake,
                &format!("write failed (os error {code})"),
            );
            t.selected_bytes = 3 << 30;
            t.progress_bytes = 1 << 30;
            let x = one(t);
            assert!(x.title.ends_with("на диске D: нет места"), "{}", x.title);
            assert_eq!(x.text, "Нужно ещё 2,0\u{a0}ГБ");
            assert_eq!(
                acts(&x),
                [
                    &Act::MoveFiles("b".into()),
                    &Act::Reveal("D:\\Downloads\\x".into())
                ]
            );
        }
        for code in if mac { [13, 16, 6] } else { [5, 32, 21] } {
            let x = one(broken(
                "c",
                Kind::Intake,
                &format!("read failed (os error {code})"),
            ));
            assert_eq!(
                acts(&x),
                [
                    &Act::Reveal("D:\\Downloads\\x".into()),
                    &Act::Check("c".into())
                ],
                "{code}"
            );
        }
        let moved = "2 of 3 files are not in D:\\dl. Put them back and check again. A check without them downloads them once more";
        let x = one(broken("e", Kind::Intake, moved));
        assert_eq!(
            acts(&x),
            [
                &Act::Mend("e".into()),
                &Act::Check("e".into()),
                &Act::Reveal("D:\\Downloads\\x".into())
            ],
            "files moved by hand: the folder they are in now comes first"
        );
        assert_eq!(x.acts[0].label, "Указать папку с файлами…");
        let x = one(broken("d", Kind::Intake, "something else"));
        assert_eq!(acts(&x), [&Act::Check("d".into())]);
        set_lang(Lang::En);
    }

    #[test]
    fn the_disk_guard_is_one_amber_line_a_disk() {
        let _g = TEST_LOCK.lock();
        let held = |h: &str, folder: &str| {
            let mut t = a_torrent(h, Kind::Intake, StateName::Paused);
            t.pause_reason = Some(PauseReason::DiskGuard);
            t.folder = folder.into();
            t
        };
        let mut by_hand = a_torrent("m", Kind::Intake, StateName::Paused);
        by_hand.pause_reason = Some(PauseReason::Manual);
        let s = snap(vec![
            held("a", "D:\\a"),
            held("b", "d:\\b"),
            held("c", "E:\\c"),
            by_hand,
        ]);
        let list = read(&s, &[], false);
        assert_eq!(keys(&list), ["guard-D:", "guard-E:"]);
        assert!(list.iter().all(|x| !x.red));
        assert_eq!(list[0].hash, None);
        assert_eq!(list[1].hash.as_deref(), Some("c"));
    }

    #[test]
    fn air_comes_first_and_red_before_amber() {
        let _g = TEST_LOCK.lock();
        let mut quiet = a_torrent("q", Kind::Air, StateName::Seeding);
        quiet.trackers = vec![
            tracker("dead.example", Some("timed out"), Some(9000)),
            tracker("ok.example", None, Some(5)),
        ];
        let s = snap(vec![
            broken("i", Kind::Intake, "x"),
            quiet,
            broken("a", Kind::Air, "x"),
        ]);
        assert_eq!(
            keys(&read(&s, &[], false)),
            ["torrent-a", "tracker-Air-dead.example", "torrent-i"]
        );
    }

    #[test]
    fn the_list_never_leaves_the_window() {
        // Tablo: under the badge, its right edge on the badge's.
        let (x, y, w, h) = place(Look::Tablo, (900., 8., 950., 36.), 1200., 820.);
        assert_eq!((x, y, w), (480., 42., 470.));
        assert_eq!(y + h, 812.);
        // A badge near the left edge of a narrow window.
        assert_eq!(place(Look::Tablo, (200., 8., 250., 36.), 960., 640.).0, 8.);
        assert_eq!(
            place(Look::Tablo, (200., 8., 250., 36.), 400., 640.).2,
            384.
        );
        // Classic: on the status bar, from the badge's left edge.
        let (x, up, _, h) = place(Look::Classic, (12., 795., 90., 815.), 1200., 820.);
        assert_eq!((x, up), (12., 31.));
        assert_eq!(820. - up - h, 8.);
    }
}
