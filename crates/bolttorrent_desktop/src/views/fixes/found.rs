//! What is wrong now and what helps: the troubles of the session, the trackers and the torrents, collected from
//! what the engine says. Only words and what a button does, nothing drawn.

use super::*;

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
    /// «Освободить место» on this disk.
    FreeSpace(String),
    Check(String),
    /// A complete download whose files are gone: they download again, once it is confirmed.
    Again(String),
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
pub(super) fn for_good(mute: &str) -> bool {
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

/// "since 14:33" for what still lasts; an older day as elsewhere ("yesterday").
fn since(at: u64, now: u64) -> String {
    let short = when(at, now);
    if short == clock(at, false) {
        Lf!("since {short}", "с {short}")
    } else {
        short
    }
}

fn newest<'a>(f: &Facts<'a>, want: impl Fn(&EngineEvent) -> bool) -> Option<&'a EngineEvent> {
    f.events.iter().find(|e| want(e))
}

pub(super) fn act(label: impl Into<String>, icon: &'static str, tone: Tone, act: Act) -> FixAct {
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
                    Some(s) if s >= 60 => Lf!(
                        "Air has stood for {time}.",
                        "Эфир стоит {time}.",
                        time = duration(s),
                    ),
                    _ => L("Air has stopped.", "Эфир стоит.").to_owned(),
                };
                out.push(Fix {
                    key: "adapter".into(),
                    mute: "adapter".into(),
                    net,
                    red: true,
                    icon: "unplug",
                    title: engine_text(reason).trim_end_matches(crate::i18n::STOPS).to_owned(),
                    text: Lf!(
                        "{stands} When it is back, seeding goes on by itself",
                        "{stands} Появится — раздача продолжится сама",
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
                let why = after_colon(engine_text(why).trim_end_matches(crate::i18n::STOPS));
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
                    title: Lf!("The network did not start: {why}", "Сеть не запустилась: {why}"),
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
        Lf!("Go back to port {wanted}", "Вернуть порт {wanted}"),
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
                text: Lf!(
                    "{d} without an incoming connection. Port {wanted} was busy, and Air listens on {now}. If the VPN forwards {wanted}, go back to it",
                    "{d} без входящих. Порт {wanted} был занят, и Эфир слушает {now}. Если VPN пробрасывает {wanted}, верните его",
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
                title: Lf!(
                    "The port for incoming connections changed to {now}",
                    "Порт для входящих сменился на {now}",
                ),
                text: Lf!(
                    "Port {wanted} was busy. If the router forwards {wanted}, go back to it",
                    "Порт {wanted} был занят. Если роутер пробрасывает {wanted}, верните его",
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
pub(super) fn trackers(f: &Facts, net: Kind, out: &mut Vec<Fix>) {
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
        let ru_its = match (net, one) {
            (Kind::Air, true) => "этой раздачи",
            (Kind::Air, false) => "этих раздач",
            (Kind::Intake, true) => "этой загрузки",
            (Kind::Intake, false) => "этих загрузок",
        };
        let text = match (b.others_answer, one) {
            (true, true) => Lf!(
                "On {whose}. The other trackers of it answer",
                "У {whose}. Другие трекеры {ru_its} отвечают",
            ),
            (true, false) => Lf!(
                "On {whose}. The other trackers of these torrents answer",
                "У {whose}. Другие трекеры {ru_its} отвечают",
            ),
            (false, true) => Lf!(
                "On {whose}. No other tracker of it answers",
                "У {whose}. Другие трекеры {ru_its} тоже не отвечают",
            ),
            (false, false) => Lf!(
                "On {whose}. Some of them have no other tracker that answers",
                "У {whose}. Не у всех отвечает другой трекер",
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
                    Lf!("Remove from all {n}", "Убрать у всех {n}")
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

/// The number of "(os error 112)", as Windows counts: that of a Mac or of Linux for the same
/// trouble is turned into it.
fn os_code(error: &str) -> Option<u32> {
    let (_, rest) = error.rsplit_once("(os error ")?;
    let code = rest.split_once(')')?.0.parse().ok()?;
    if cfg!(windows) {
        return Some(code);
    }
    let quota = if cfg!(target_os = "macos") { 69 } else { 122 };
    Some(match code {
        1 | 13 => 5,
        6 | 19 => 21,
        16 | 26 => 32,
        20 => 3,
        28 => 112,
        code if code == quota => 112,
        2 | 112 => code,
        // Their other numbers mean something else on Windows; they have none this big.
        code if code < 134 => return None,
        code => code,
    })
}

pub(crate) fn disk_full(t: &Torrent) -> bool {
    t.state == StateName::Error && matches!(t.error.as_deref().and_then(os_code), Some(39 | 112))
}

/// "D:" of a path, or the share it is on; the disk's name on a Mac, on Linux where it is mounted.
pub(crate) fn disk_of(folder: &str) -> String {
    let drive = super::super::classic::drive_of(folder);
    if !drive.is_empty() {
        return drive;
    }
    #[cfg(target_os = "macos")]
    if folder.starts_with('/') {
        return crate::sys::startup_disk();
    }
    #[cfg(target_os = "linux")]
    if folder.starts_with('/') {
        return "/".to_owned();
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

pub(super) fn free_space(disk: &str) -> FixAct {
    act(
        L("Free up space…", "Освободить место…"),
        "hard-drive",
        Tone::Main,
        Act::FreeSpace(disk.to_owned()),
    )
}

/// A torrent in error: what happened and the way out its error names.
pub(super) fn torrent(f: &Facts, t: &Torrent) -> Option<Fix> {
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
        title: format!("{}{colon}{what}", t.name, colon = crate::i18n::colon()),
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
    if t.direct.is_some() {
        // A file from a link (issue #46): its server is asked again.
        let mut acts = vec![act(details::mend_label(t), "play", Tone::Main, Act::Mend(hash()))];
        if error.starts_with("Not enough space") {
            acts.insert(0, free_space(&disk_of(&t.folder)));
        }
        acts.push(reveal(L("Open folder", "Открыть папку")));
        let what = L("couldn't be downloaded", "не удалось скачать").to_owned();
        return Some(fix("triangle-alert", what, engine_text(error), acts));
    }
    // The files were moved by hand: the torrent is pointed at where they are now (read and
    // checked there, nothing moved), or they are put back and checked again.
    if files_gone(error) {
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
                act(again::label(), "download", Tone::Quiet, Act::Again(hash())),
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
            Some(free) => Lf!(
                "{need} more needed, {size} free",
                "Нужно ещё {need}, свободно {size}",
                size = bytes(*free),
            ),
            None => Lf!("{need} more needed", "Нужно ещё {need}"),
        };
        let mut acts = Vec::new();
        // Air's files are seeded where they are: only a download's can be carried over.
        if t.kind == Kind::Intake {
            acts.push(free_space(&disk));
            acts.push(act(
                L("Move to another disk…", "Перенести на другой диск…"),
                "folder-input",
                Tone::Plain,
                Act::MoveFiles(hash()),
            ));
        } else {
            acts.push(check(Tone::Main));
            acts.push(reveal(L("Open folder", "Открыть папку")));
        }
        return Some(fix(
            "hard-drive",
            Lf!("no room on disk {disk}", "на диске {disk} нет места"),
            text,
            acts,
        ));
    }
    let shut = match os_code(error) {
        Some(5) => Some((
            Lf!("no access to {folder}", "нет доступа к {folder}", folder = t.folder),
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
                Lf!("disk {disk} is not ready", "диск {disk} не готов")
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
        engine_text(error).trim_end_matches(crate::i18n::STOPS).to_owned(),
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
        return engine_text(error).trim_end_matches(crate::i18n::STOPS).to_owned();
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
    Lf!("{done} of {total} verified. {todo}", "Сверено {done} из {total}. {todo}")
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
        let what = Lf!(
            "paused, less than {gb} GB left on disk {disk}",
            "пауза, на диске {disk} меньше {gb} ГБ",
        );
        out.push(Fix {
            key: format!("guard-{disk}"),
            mute: format!("guard-{disk}"),
            net,
            red: false,
            icon: "circle-pause",
            title: if one {
                format!("{}{colon}{what}", first.name, colon = crate::i18n::colon())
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
                free_space(&disk_of(&first.folder)),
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

pub(super) fn of_with(m: &AppModel, free: &HashMap<String, u64>) -> Vec<Fix> {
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
pub(super) fn split(m: &AppModel, all: Vec<Fix>) -> (Vec<Fix>, Vec<Fix>) {
    all.into_iter()
        .partition(|x| !m.prefs.hidden_fixes.contains(&x.mute))
}

/// «Скрытые ошибки: 2».
pub fn hidden_text(n: usize) -> String {
    Lf!("Hidden problems: {n}", "Скрытые ошибки: {n}")
}

/// The engine is given this long to say what is wrong before a hidden trouble counts as mended:
/// at the start nothing has failed yet.
pub(super) const SETTLE_SECS: u64 = 3 * 60;
