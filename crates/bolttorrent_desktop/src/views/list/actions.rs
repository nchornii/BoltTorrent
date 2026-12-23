//! The torrent commands, for every view that offers them: Tablo's list and its bulk bar, the
//! Classic table, Classic's menu bar, the palette and the keyboard run the same engine calls
//! here, so a fix in one reaches all of them.
//!
//! A command works on its targets: the rows picked with Ctrl or Shift when the row it was asked
//! for is one of them (or when it named no row: a shortcut, the menu bar), else that row, else
//! the selected one. Pausing, resuming, checking and removing several is one engine call with one
//! save (`batch`); other commands run one call after another (`bulk`). The failures of either
//! come back as one toast.

use std::{collections::{HashMap, HashSet}, rc::Rc, sync::Arc, time::Duration};

use futures::future::{Either, select};

use gpui_kit::{
    App, AsyncApp, ClipboardItem, Context, Entity, InteractiveElement, Task,
    WeakEntity, actions,
};

use crate::{
    api::{AfterDone, Backend, Batch, Call, Kind, StartupStep, Torrent},
    i18n::{L, Lf},
    keys,
    model::{AppModel, Gate, SettingsSection, ToastAction, ToastTone},
};

use super::{
    dht_search::can_search_dht,
    menu::{RowAct, can_force, can_order, can_super_seed, playable},
    sort::{pauses, rests, starts},
};

actions!(
    bolttorrent_torrent,
    [
        /// Ctrl+Shift+F: start now, past the queues; again: back to the queue
        ForceStart,
        /// Ctrl+Shift+R
        Recheck,
        /// Ctrl+Shift+U: ask every tracker now
        Reannounce,
        /// Ctrl+C in the list
        CopyName,
        /// Ctrl+Shift+C
        CopyMagnet,
        CopyHash,
        /// Ctrl+E
        OpenFolder,
        /// Ctrl+S: one .torrent, or a folder for several
        SaveTorrentFile,
        /// Alt+Enter: category, tags and limits of the targets
        EditTorrents,
        /// F2: the torrent's name, in its box on the Options tab (a file or folder of a
        /// download with the focus renames itself instead: `details::rename`)
        RenameTorrent,
        /// Move files (Intake; Air: as `UseFolder`)
        SetLocation,
        /// "Use existing folder…": go on from a folder that holds the files already (issue #14)
        UseFolder,
        /// The torrent as a playlist in the owner's player
        PlayTorrent,
        SuperSeed,
        AddPeersTo,
        /// «Заменить адрес трекера…» of the targets (issue #28)
        ReplaceTrackerAddress,
        /// Alt+Home / Alt+End in the list
        QueueTop,
        QueueBottom,
        /// Ctrl+Alt+P / Ctrl+Alt+R: every torrent of the open tab
        PauseAll,
        ResumeAll,
        /// Ctrl+Shift+O: the page of Ctrl+O, the caret in its box, for links of downloads
        AddLinks,
        /// The link (or links) on the clipboard
        AddFromClipboard,
        /// Ctrl+Shift+E: the engine's journal (Log → Events)
        ShowEvents,
        /// «Здоровье Эфира»
        ShowHealth,
        /// Help → Check for updates; once there is one, its news
        LookForUpdates,
        /// Help → What's new: the news of the version that runs
        ShowNews,
        /// What happens when every download is done
        AfterDoneNothing,
        AfterDoneSleep,
        AfterDoneShutdown,
        AfterDoneQuit,
        /// Settings → Speed, Settings → Queue and seeding
        OpenSpeedSettings,
        OpenQueueSettings,
        /// Copy → Comment, Copy → Content path
        CopyComment,
        CopyContentPath,
        /// Every torrent of the open tab stops and, later, exactly those start again (the
        /// session's pause of qBittorrent 5.3); `ToggleSession` does whichever is due.
        PauseSession,
        ResumeSession,
        ToggleSession,
        /// Ctrl+Alt+L: the window asks for the password before showing anything again
        LockWindow,
        /// The search plugins dialog (qBittorrent's View → Search engine → Search plugins…)
        OpenSearchPlugins,
        /// Copy → Info hash v2 (a v2 or hybrid torrent)
        CopyHashV2,
    ]
);

/// The window's own context (`AppView`): these keys work in both looks, wherever the focus is,
/// unless a dialog is open. A text box keeps the keys it binds itself.
const WINDOW: &str = crate::app::WINDOW;
/// The list (Tablo) and the table (Classic): keys that mean something else in a text box.
const LIST: &str = "TorrentList";

/// The keystrokes, and how the menus write them.
pub const KEYS: [(&str, &str); 16] = [
    ("ctrl-shift-f", "Ctrl+Shift+F"),
    ("ctrl-shift-r", "Ctrl+Shift+R"),
    ("ctrl-shift-u", "Ctrl+Shift+U"),
    ("ctrl-shift-c", "Ctrl+Shift+C"),
    ("ctrl-e", "Ctrl+E"),
    ("ctrl-s", "Ctrl+S"),
    ("alt-enter", "Alt+Enter"),
    ("ctrl-alt-p", "Ctrl+Alt+P"),
    ("ctrl-alt-r", "Ctrl+Alt+R"),
    ("ctrl-shift-o", "Ctrl+Shift+O"),
    ("ctrl-shift-e", "Ctrl+Shift+E"),
    ("ctrl-c", "Ctrl+C"),
    ("alt-home", "Alt+Home"),
    ("alt-end", "Alt+End"),
    ("ctrl-alt-l", "Ctrl+Alt+L"),
    ("f2", "F2"),
];

pub fn bind_keys(cx: &mut App) {
    let k = |i: usize| KEYS[i].0;
    cx.bind_keys([
        keys::bind(k(0), ForceStart, Some(WINDOW)),
        keys::bind(k(1), Recheck, Some(WINDOW)),
        keys::bind(k(2), Reannounce, Some(WINDOW)),
        keys::bind(k(3), CopyMagnet, Some(WINDOW)),
        keys::bind(k(4), OpenFolder, Some(WINDOW)),
        keys::bind(k(5), SaveTorrentFile, Some(WINDOW)),
        keys::bind(k(6), EditTorrents, Some(WINDOW)),
        keys::bind(k(7), PauseAll, Some(WINDOW)),
        keys::bind(k(8), ResumeAll, Some(WINDOW)),
        keys::bind(k(9), AddLinks, Some(WINDOW)),
        keys::bind(k(10), ShowEvents, Some(WINDOW)),
        keys::bind(k(11), CopyName, Some(LIST)),
        keys::bind(k(12), QueueTop, Some(LIST)),
        keys::bind(k(13), QueueBottom, Some(LIST)),
        keys::bind(k(14), LockWindow, Some(WINDOW)),
        keys::bind(k(15), RenameTorrent, Some(WINDOW)),
    ]);
}

/// Handles the actions above on the window's root element (`AppView`). Nothing happens while
/// a dialog is open.
pub fn wire<E: InteractiveElement, V: 'static>(
    el: E,
    model: &Entity<AppModel>,
    cx: &mut Context<V>,
) -> E {
    macro_rules! on {
        ($el:expr, $( $action:ty => $f:expr ),* $(,)?) => {{
            let mut el = $el;
            $(
                let m = model.clone();
                el = el.on_action(cx.listener(move |_, _: &$action, _, cx| {
                    if !m.read(cx).modal_open() {
                        #[allow(clippy::redundant_closure_call)]
                        ($f)(&m, cx);
                    }
                }));
            )*
            el
        }};
    }
    on!(el,
        ForceStart => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::Force, None, cx),
        Recheck => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::Check, None, cx),
        Reannounce => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::Announce, None, cx),
        CopyName => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::CopyName, None, cx),
        CopyMagnet => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::CopyMagnet, None, cx),
        CopyHash => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::CopyHash, None, cx),
        OpenFolder => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::OpenFolder, None, cx),
        SaveTorrentFile => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::SaveTorrent, None, cx),
        EditTorrents => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::Edit, None, cx),
        RenameTorrent => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::Rename, None, cx),
        SetLocation => |m: &Entity<AppModel>, cx: &mut Context<V>| {
            let air = m
                .read(cx)
                .selected
                .get(m.read(cx).mode)
                .as_deref()
                .and_then(|h| m.read(cx).kind_of(h))
                .unwrap_or(m.read(cx).mode)
                == Kind::Air;
            let act = if air { RowAct::UseFolder } else { RowAct::MoveFiles };
            run(m, act, None, cx)
        },
        UseFolder => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::UseFolder, None, cx),
        PlayTorrent => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::Play, None, cx),
        SuperSeed => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::SuperSeed, None, cx),
        AddPeersTo => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::AddPeers, None, cx),
        ReplaceTrackerAddress => |m: &Entity<AppModel>, cx: &mut Context<V>| {
            run(m, RowAct::ReplaceTrackers, None, cx)
        },
        QueueTop => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::QueueTop, None, cx),
        QueueBottom => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::QueueBottom, None, cx),
        PauseAll => |m: &Entity<AppModel>, cx: &mut Context<V>| pause_all(m, true, cx),
        ResumeAll => |m: &Entity<AppModel>, cx: &mut Context<V>| pause_all(m, false, cx),
        AddLinks => |m: &Entity<AppModel>, cx: &mut Context<V>| {
            m.update(cx, |m, cx| m.open_links(Some(String::new()), cx))
        },
        AddFromClipboard => |m: &Entity<AppModel>, cx: &mut Context<V>| add_from_clipboard(m, cx),
        ShowEvents => |m: &Entity<AppModel>, cx: &mut Context<V>| m.update(cx, |m, cx| m.open_events(cx)),
        ShowHealth => |m: &Entity<AppModel>, cx: &mut Context<V>| m.update(cx, |m, cx| m.open_health(true, cx)),
        LookForUpdates => |m: &Entity<AppModel>, cx: &mut Context<V>| m.update(cx, |m, cx| m.look_for_updates(cx)),
        ShowNews => |m: &Entity<AppModel>, cx: &mut Context<V>| m.update(cx, |m, cx| m.open_whats_new(cx)),
        AfterDoneNothing => |m: &Entity<AppModel>, cx: &mut Context<V>| set_after_done(m, AfterDone::Nothing, cx),
        AfterDoneSleep => |m: &Entity<AppModel>, cx: &mut Context<V>| set_after_done(m, AfterDone::Sleep, cx),
        AfterDoneShutdown => |m: &Entity<AppModel>, cx: &mut Context<V>| set_after_done(m, AfterDone::Shutdown, cx),
        AfterDoneQuit => |m: &Entity<AppModel>, cx: &mut Context<V>| set_after_done(m, AfterDone::Quit, cx),
        OpenSpeedSettings => |m: &Entity<AppModel>, cx: &mut Context<V>| {
            m.update(cx, |m, cx| m.open_settings(true, Some(SettingsSection::Speed), cx))
        },
        OpenQueueSettings => |m: &Entity<AppModel>, cx: &mut Context<V>| {
            m.update(cx, |m, cx| m.open_settings(true, Some(SettingsSection::Connections), cx))
        },
        CopyComment => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::CopyComment, None, cx),
        CopyContentPath => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::CopyPath, None, cx),
        PauseSession => |m: &Entity<AppModel>, cx: &mut Context<V>| crate::views::session_ctl::pause(m, true, cx),
        ResumeSession => |m: &Entity<AppModel>, cx: &mut Context<V>| crate::views::session_ctl::pause(m, false, cx),
        ToggleSession => |m: &Entity<AppModel>, cx: &mut Context<V>| crate::views::session_ctl::toggle(m, cx),
        LockWindow => |m: &Entity<AppModel>, cx: &mut Context<V>| crate::views::session_ctl::lock(m, cx),
        OpenSearchPlugins => |m: &Entity<AppModel>, cx: &mut Context<V>| {
            m.update(cx, |m, cx| m.open_plugins(true, cx))
        },
        CopyHashV2 => |m: &Entity<AppModel>, cx: &mut Context<V>| run(m, RowAct::CopyHashV2, None, cx),
    )
}

// ---- targets -----------------------------------------------------------------------------

/// The torrents a command works on (see the module's comment), in the open tab's order.
pub(crate) fn targets(m: &AppModel, hash: Option<&str>) -> Vec<Torrent> {
    // The Statistics tab replaces the list. Keep the selection for the return trip,
    // without offering commands on invisible rows in the menus or via shortcuts.
    if m.stats_open && hash.is_none() {
        return Vec::new();
    }
    pick(
        m.list_torrents(),
        &m.picked,
        m.selected.get(m.mode).as_deref(),
        hash,
    )
}

/// The rule of `targets` on plain data: the tab's torrents, the picked and the selected rows.
fn pick(
    list: Vec<&Torrent>,
    picked: &[String],
    selected: Option<&str>,
    hash: Option<&str>,
) -> Vec<Torrent> {
    let in_picked = hash.is_none_or(|h| picked.iter().any(|p| p == h));
    if !picked.is_empty() && in_picked {
        let picked: std::collections::HashSet<_> = picked.iter().collect();
        let v: Vec<Torrent> = list
            .iter()
            .copied()
            .filter(|t| picked.contains(&t.info_hash))
            .cloned()
            .collect();
        if !v.is_empty() {
            return v;
        }
    }
    let want = hash.or(selected);
    list.into_iter()
        .filter(|t| Some(t.info_hash.as_str()) == want)
        .cloned()
        .collect()
}

/// The torrent a toggle reads its state from: the named row, else the selected one if it is a
/// target, else the first target.
fn anchor(m: &AppModel, hash: Option<&str>, all: &[Torrent]) -> Option<Torrent> {
    let want = hash
        .map(str::to_owned)
        .or_else(|| m.selected.get(m.mode).clone());
    want.and_then(|h| all.iter().find(|t| t.info_hash == h).cloned())
        .or_else(|| all.first().cloned())
}

// ---- engine calls --------------------------------------------------------------------------

/// One engine call through `AppModel::act` (its failure becomes a toast).
pub(crate) fn call<V: 'static, T: Send + 'static>(
    model: &Entity<AppModel>,
    what: &str,
    make: impl FnOnce(&Arc<dyn Backend>) -> Call<T>,
    cx: &mut Context<V>,
) -> Task<Option<T>> {
    let what = what.to_owned();
    model.update(cx, |m, cx| {
        let b = m.backend();
        let call = make(&b);
        m.act(what, call, cx)
    })
}

/// A command the engine does on all its torrents at once, with one save of the list. Its
/// failures come back as one toast; `ok`, if any, once all of it has worked.
pub(crate) fn batch<V: 'static>(
    model: &Entity<AppModel>,
    what: &'static str,
    make: impl FnOnce(&Arc<dyn Backend>) -> Call<Batch>,
    ok: Option<String>,
    cx: &mut Context<V>,
) {
    let model = model.clone();
    let call = make(&model.read(cx).backend());
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let result = answered(call, &model.downgrade(), cx).await;
        model.update(cx, |m, cx| report_batch(m, what, result, ok, cx));
    })
    .detach();
}

/// How long a command on several torrents is waited for without a word.
const PATIENCE: Duration = Duration::from_secs(2);

/// What a command came to. While the engine is busy with something else its rows say what waits
/// (`Torrent::asked`); for several, one note says that they are taken, and what comes before them
/// (issue #50).
async fn answered(
    call: Call<Batch>,
    model: &WeakEntity<AppModel>,
    cx: &mut AsyncApp,
) -> anyhow::Result<Batch> {
    let patience = cx.background_executor().timer(PATIENCE);
    match select(call, patience).await {
        Either::Left((result, _)) => result,
        Either::Right((_, call)) => {
            let _ = model.update(cx, |m, cx| {
                if let Some(text) = taken_text(m) {
                    m.toast(text, ToastTone::Info, None, None, cx);
                }
            });
            call.await
        }
    }
}

/// How many torrents wait for what was asked of them; None for one, whose row says it.
fn taken_text(m: &AppModel) -> Option<String> {
    let snap = m.snap.as_deref()?;
    let n = snap.torrents.iter().filter(|t| t.asked.is_some()).count();
    if n < 2 {
        return None;
    }
    let loads = snap.startup.as_ref().is_some_and(|s| s.step != StartupStep::Checking);
    Some(if loads {
        Lf!(
            "Accepted, torrents in line: {n}. The list is still loading, they go in between",
            "Принято, раздач на очереди: {n}. Список ещё открывается, они пойдут вперемежку с ним",
        )
    } else {
        Lf!(
            "Accepted, torrents in line: {n}. They start once BoltTorrent is free",
            "Принято, раздач на очереди: {n}. Очередь дойдёт, когда программа освободится",
        )
    })
}

/// `batch` from inside the model (a question's answer, the palette): the model is the one being
/// updated, so it is reached through `cx`, not through its handle.
pub(crate) fn batch_in(
    m: &AppModel,
    what: &'static str,
    make: impl FnOnce(&Arc<dyn Backend>) -> Call<Batch>,
    ok: Option<String>,
    cx: &mut Context<AppModel>,
) {
    let call = make(&m.backend());
    cx.spawn(async move |this: WeakEntity<AppModel>, cx: &mut AsyncApp| {
        let result = answered(call, &this, cx).await;
        let _ = this.update(cx, |m, cx| report_batch(m, what, result, ok, cx));
    })
    .detach();
}

/// The toast after a command on many torrents: which failed and why, or that finished
/// downloads now seed without the limit they had reached.
pub(crate) fn report_batch(
    m: &mut AppModel,
    what: &str,
    result: anyhow::Result<Batch>,
    ok: Option<String>,
    cx: &mut Context<AppModel>,
) {
    let batch = match result {
        Ok(batch) => batch,
        Err(e) => return m.failed(what, &e, cx),
    };
    let left = left_text(&batch);
    if let Some(text) = &left {
        m.toast(text.clone(), ToastTone::Error, None, None, cx);
    }
    // Past their limits, they were not started: one question about all of them (issue #39).
    crate::stops::ask(m, batch.past_limit.clone(), batch.done.len(), crate::stops::Go::Resume, cx);
    match batch_trouble(m, what, &batch) {
        Some(text) => m.toast(text, ToastTone::Error, None, None, cx),
        None if left.is_some() => return,
        None if !batch.own_pause.is_empty() => {
            let n = batch.own_pause.len();
            let text = Lf!(
                "Still paused, as you left them: {n}",
                "На паузе остались остановленные отдельно: {n}",
            );
            let hashes = batch.own_pause;
            let too = ToastAction {
                label: L("Resume them too", "Продолжить и их").to_owned(),
                run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                    let hashes = hashes.clone();
                    batch_in(m, pause_what(false), |b| b.set_paused(hashes, false), None, cx);
                }),
            };
            m.toast(text, ToastTone::Info, None, Some(too), cx)
        }
        None => match unlimited_text(m, &batch.unlimited).or(ok) {
            Some(ok) => m.toast(ok, ToastTone::Ok, None, None, cx),
            None => return,
        },
    };
}

/// What a command could not be done to: how many of how many, and the first one's reason.
pub(crate) fn batch_trouble(m: &AppModel, what: &str, batch: &Batch) -> Option<String> {
    let (hash, why) = batch.failed.first()?;
    let why = crate::present::engine_text(why);
    let why = why.trim_end_matches(crate::i18n::STOPS);
    let (n, total) = (batch.failed.len(), batch.failed.len() + batch.done.len());
    if total == 1 {
        return Some(format!("{what}{colon}{}{end}", crate::present::after_colon(why), colon = crate::i18n::colon(), end = crate::i18n::stop().trim_end()));
    }
    let first = match m.torrent(hash) {
        Some(t) => Lf!("“{name}”: ", "«{name}»: ", name = t.name),
        None => String::new(),
    };
    Some(Lf!(
        "{what}: failed for {n} of {total}. {first}{why}.",
        "{what}: не получилось для {n} из {total}. {first}{why}.",
    ))
}

/// Torrents that are gone from the list while files of theirs could not be deleted: where the
/// first one's are and why. Not "couldn't remove", which would not be true.
fn left_text(batch: &Batch) -> Option<String> {
    let (_, first) = batch.left.first()?;
    let text = crate::present::engine_text(first);
    let text = text.trim_end_matches(crate::i18n::STOPS);
    Some(match batch.left.len() - 1 {
        0 => format!("{text}."),
        more => Lf!(
            "{text}. Other torrents with files left: {more}.",
            "{text}. Ещё раздач, от которых остались файлы: {more}.",
        ),
    })
}

/// Finished downloads resumed on purpose lose the limit they had reached: said, since it is
/// for good.
fn unlimited_text(m: &AppModel, hashes: &[String]) -> Option<String> {
    let first = hashes.first()?;
    Some(match (m.torrent(first), hashes.len()) {
        (Some(t), 1) => Lf!(
            "“{name}” seeds on with no limit. You can set a new one in its options",
            "«{name}» раздаётся дальше, без предела. Новый можно задать в её настройках",
            name = t.name,
        ),
        (_, n) => Lf!("Seeding on with no limit: {n}", "Раздаются дальше, без предела: {n}"),
    })
}

/// One call per torrent, made only when the one before has answered (the live engine starts a
/// call as soon as it is made, and queue moves must keep their order). The failures come back
/// as one toast; `ok`, if any, once every call has worked.
pub(crate) fn bulk<V: 'static>(
    model: &Entity<AppModel>,
    what: &'static str,
    hashes: Vec<String>,
    make: impl Fn(&Arc<dyn Backend>, &str) -> Call<()> + 'static,
    ok: Option<String>,
    cx: &mut Context<V>,
) {
    if hashes.is_empty() {
        return;
    }
    let model = model.clone();
    let b = model.read(cx).backend();
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let total = hashes.len();
        let mut errors = Vec::new();
        for h in &hashes {
            if let Err(e) = make(&b, h).await {
                errors.push(e);
            }
        }
        model.update(cx, |m, cx| report(m, what, total, &errors, ok, cx));
    })
    .detach();
}

/// `bulk` from inside the model, as `batch_in` is to `batch`.
pub(crate) fn bulk_in(
    m: &AppModel,
    what: &'static str,
    hashes: Vec<String>,
    make: impl Fn(&Arc<dyn Backend>, &str) -> Call<()> + 'static,
    ok: Option<String>,
    cx: &mut Context<AppModel>,
) {
    if hashes.is_empty() {
        return;
    }
    let b = m.backend();
    cx.spawn(async move |this: WeakEntity<AppModel>, cx: &mut AsyncApp| {
        let total = hashes.len();
        let mut errors = Vec::new();
        for h in &hashes {
            if let Err(e) = make(&b, h).await {
                errors.push(e);
            }
        }
        let _ = this.update(cx, |m, cx| report(m, what, total, &errors, ok, cx));
    })
    .detach();
}

/// Removes torrents from the list without asking (their files stay): "Confirm when
/// removing" is off.
pub(crate) fn remove_now(m: &AppModel, hashes: Vec<String>, cx: &mut Context<AppModel>) {
    let names = names_of(m, &hashes);
    let call = m.backend().remove_many(hashes, false);
    cx.spawn(async move |this: WeakEntity<AppModel>, cx: &mut AsyncApp| {
        let result = call.await;
        let _ = this.update(cx, |m, cx| told_removed(m, result, names, cx));
    })
    .detach();
}

/// Torrents of the list with their names, for `told_removed`: they are asked for before it goes.
pub(crate) fn names_of(m: &AppModel, hashes: &[String]) -> Vec<(String, String)> {
    let all = m.snap.as_deref().map_or(&[][..], |s| &s.torrents);
    let by: HashMap<&str, &Torrent> = all.iter().map(|t| (t.info_hash.as_str(), t)).collect();
    let named = |h: &String| by.get(h.as_str()).map(|t| (h.clone(), t.name.clone()));
    hashes.iter().filter_map(named).collect()
}

/// After a removal without the files: what failed, and what went, with the way back.
pub(crate) fn told_removed(
    m: &mut AppModel,
    result: anyhow::Result<Batch>,
    names: Vec<(String, String)>,
    cx: &mut Context<AppModel>,
) {
    let done: HashSet<String> =
        result.iter().flat_map(|b| b.done.iter().cloned()).collect();
    report_batch(m, L("Couldn't remove", "Не удалось убрать"), result, None, cx);
    m.removed(names.into_iter().filter(|(h, _)| done.contains(h)).collect(), cx);
}

/// The toast after a command on `total` torrents.
pub(crate) fn report(
    m: &mut AppModel,
    what: &str,
    total: usize,
    errors: &[anyhow::Error],
    ok: Option<String>,
    cx: &mut Context<AppModel>,
) {
    match errors {
        [] => {
            if let Some(ok) = ok {
                m.toast(ok, ToastTone::Ok, None, None, cx);
            }
        }
        [e] if total == 1 => m.failed(what, e, cx),
        [first, ..] => {
            let n = errors.len();
            let why = crate::present::after_colon(&crate::present::engine_text(&format!(
                "{first:#}"
            )));
            let text = Lf!(
                "{what}: failed for {n} of {total}. The first: {why}",
                "{what}: не получилось для {n} из {total}. Первая причина: {why}",
            );
            m.toast(text, ToastTone::Error, None, None, cx);
        }
    }
}

/// Pauses a running torrent, resumes a paused or finished one, lets a failed one try again.
pub(crate) fn toggle_pause<V: 'static>(model: &Entity<AppModel>, t: &Torrent, cx: &mut Context<V>) {
    if rests(t) {
        return reveal(model, t, cx);
    }
    set_paused(model, vec![t.info_hash.clone()], !starts(t), cx);
}

/// Space on a row: what its button does, to every picked row when it is one of them.
pub(crate) fn toggle_row<V: 'static>(model: &Entity<AppModel>, t: &Torrent, cx: &mut Context<V>) {
    let act = match starts(t) {
        _ if rests(t) => RowAct::OpenFolder,
        true => RowAct::Resume,
        false => RowAct::Pause,
    };
    run(model, act, Some(&t.info_hash), cx);
}

pub(crate) fn set_paused<V: 'static>(
    model: &Entity<AppModel>,
    hashes: Vec<String>,
    paused: bool,
    cx: &mut Context<V>,
) {
    if !hashes.is_empty() {
        let what = pause_what(paused);
        batch(model, what, |b| b.set_paused(hashes, paused), None, cx);
    }
}

/// Starts `hashes` past the queues, or puts them back in line; of those `past` their share limits
/// it asks first, as a plain resume does.
pub(crate) fn force<V: 'static>(
    model: &Entity<AppModel>,
    hashes: Vec<String>,
    past: Vec<String>,
    on: bool,
    cx: &mut Context<V>,
) {
    let started = hashes.len();
    bulk(model, force_what(), hashes, move |b, h| b.set_forced(h, on), None, cx);
    model.update(cx, |m, cx| {
        crate::stops::ask(m, past, started, crate::stops::Go::Force, cx);
    });
}

pub(crate) fn force_what() -> &'static str {
    L("Couldn't change forced start", "Не удалось изменить запуск вне очереди")
}

pub(crate) fn pause_what(paused: bool) -> &'static str {
    if paused {
        L("Couldn't pause", "Не удалось поставить на паузу")
    } else {
        L("Couldn't resume", "Не удалось продолжить")
    }
}

pub(crate) fn reveal<V: 'static>(model: &Entity<AppModel>, t: &Torrent, cx: &mut Context<V>) {
    let folder = t.folder.clone();
    call(
        model,
        L("Couldn't open the folder", "Не удалось открыть папку"),
        move |b| b.reveal(&folder),
        cx,
    )
    .detach();
}

/// The torrent in the owner's player.
pub(crate) fn play<V: 'static>(model: &Entity<AppModel>, t: &Torrent, cx: &mut Context<V>) {
    let h = t.info_hash.clone();
    call(
        model,
        L("Couldn't open the player", "Не удалось открыть плеер"),
        move |b| b.open_in_player(&h, None),
        cx,
    )
    .detach();
}

/// Moves downloads in the queue by the engine's calls, one after another (`queue::steps`).
pub(crate) fn move_in_line<V: 'static>(
    model: &Entity<AppModel>,
    calls: Vec<(String, u32)>,
    cx: &mut Context<V>,
) {
    if calls.is_empty() {
        return;
    }
    let model = model.clone();
    let b = model.read(cx).backend();
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let total = calls.len();
        let mut errors = Vec::new();
        for (h, to) in &calls {
            if let Err(e) = b.move_in_queue(h, *to).await {
                errors.push(e);
            }
        }
        model.update(cx, |m, cx| report(m, queue_what(), total, &errors, None, cx));
    })
    .detach();
}

fn queue_what() -> &'static str {
    L(
        "Couldn't move it in the queue",
        "Не удалось сдвинуть в очереди",
    )
}

/// Classic's «Ссылка»: the links on the clipboard go to the add dialog; with none it asks for one.
pub(crate) fn add_from_clipboard<V: 'static>(model: &Entity<AppModel>, cx: &mut Context<V>) {
    let text = cx
        .read_from_clipboard()
        .and_then(|c| c.text())
        .unwrap_or_default();
    let (links, _) = crate::views::dialogs::links::parse_links(&text);
    model.update(cx, |m, cx| match links.len() {
        0 => {
            let gate = Gate {
                kind: m.mode,
                source: None,
            };
            m.open_gate(Some(gate), cx)
        }
        1 => m.receive(links, cx),
        _ => {
            let text: Vec<&str> = links.iter().map(|s| s.key()).collect();
            m.open_links(Some(text.join("\n")), cx)
        }
    });
}

/// Every torrent of the open tab paused, or those that were paused so resumed (all that are
/// paused, when none was).
pub(crate) fn pause_all<V: 'static>(model: &Entity<AppModel>, pause: bool, cx: &mut Context<V>) {
    let scope = model.read(cx).scope();
    batch(model, pause_what(pause), |b| b.pause_all(scope, pause), None, cx);
}

/// What the computer does once every download is done (Tablo's side panel has the same).
pub(crate) fn set_after_done<V: 'static>(
    model: &Entity<AppModel>,
    v: AfterDone,
    cx: &mut Context<V>,
) {
    model.update(cx, |m, cx| m.set_after_done(v, cx));
}

/// Puts text on the clipboard and says what was copied.
fn copy<V: 'static>(model: &Entity<AppModel>, text: String, said: String, cx: &mut Context<V>) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    model.update(cx, |m, cx| {
        m.toast(said, ToastTone::Ok, None, None, cx);
    });
}

/// "Name copied" for one, "Names copied: 3" for several.
fn copied(n: usize, one: (&str, &str), many: (&str, &str)) -> String {
    match n {
        1 => L(one.0, one.1).to_owned(),
        n => format!("{}{colon}{n}", L(many.0, many.1), colon = crate::i18n::colon()),
    }
}

/// Runs one entry of the row menu on a torrent (and the other picked ones, when it is one of
/// them).
pub(crate) fn run_row<V: 'static>(
    model: &Entity<AppModel>,
    act: RowAct,
    hash: &str,
    cx: &mut Context<V>,
) {
    run(model, act, Some(hash), cx);
}

fn say_only_torrents<V: 'static>(model: &Entity<AppModel>, name: &str, cx: &mut Context<V>) {
    let text = Lf!(
        "“{name}” came from a link. This command is only for torrents.",
        "«{name}» скачан по ссылке. Эта команда только для торрентов.",
    );
    model.update(cx, |m, cx| {
        m.toast(text, ToastTone::Info, None, None, cx);
    });
}

/// Runs a command on its targets (see the module's comment).
pub(crate) fn run<V: 'static>(
    model: &Entity<AppModel>,
    act: RowAct,
    hash: Option<&str>,
    cx: &mut Context<V>,
) {
    let (all, t) = {
        let m = model.read(cx);
        let all = targets(m, hash);
        let t = anchor(m, hash, &all);
        (all, t)
    };
    let Some(mut t) = t else {
        return;
    };
    let mut all = all;
    if !super::menu::for_a_file(act) {
        // Picked together with torrents, a file from a link (issue #46) is left out.
        all.retain(|x| x.direct.is_none());
        if t.direct.is_some() {
            match all.first() {
                Some(torrent) => t = torrent.clone(),
                None => return say_only_torrents(model, &t.name, cx),
            }
        }
    }
    let h = t.info_hash.clone();
    let hashes = |keep: &dyn Fn(&Torrent) -> bool| -> Vec<String> {
        all.iter()
            .filter(|x| keep(x))
            .map(|x| x.info_hash.clone())
            .collect()
    };
    match act {
        RowAct::Pause => set_paused(model, hashes(&pauses), true, cx),
        RowAct::Resume => set_paused(model, hashes(&starts), false, cx),
        RowAct::Details => model.update(cx, |m, cx| m.open_details(Some(h), None, cx)),
        RowAct::DetailsWindow => {
            model.update(cx, |m, cx| m.select(Some(h), cx));
            cx.defer(|cx| crate::views::popout::take_out(cx, crate::layout::Panel::Details));
        }
        RowAct::Options => model.update(cx, |m, cx| m.open_options(h, cx)),
        RowAct::Rename => model.update(cx, |m, cx| m.rename_torrent(h, cx)),
        RowAct::OpenFolder => reveal(model, &t, cx),
        RowAct::CheckFirst => {
            let list = hashes(&|x| x.in_check_line());
            if !list.is_empty() {
                let what = L("Couldn't move the check up", "Не удалось поднять проверку");
                call(model, what, |b| b.check_first(list), cx).detach();
            }
        }
        RowAct::Check => {
            let list = hashes(&|_| true);
            let what = L("Couldn't start the check", "Не удалось начать проверку");
            let ask = model
                .read(cx)
                .app
                .as_ref()
                .is_some_and(|a| a.behaviour.confirm_recheck);
            if ask {
                // "Confirm torrent recheck" (Advanced): the check runs once answered.
                let n = list.len();
                let go: crate::model::ToastRun = std::rc::Rc::new(move |m, cx| {
                    let list = list.clone();
                    batch_in(m, what, |b| b.recheck_many(list), None, cx)
                });
                model.update(cx, |m, cx| {
                    crate::views::session_ctl::ask(
                        m,
                        crate::views::session_ctl::recheck_question(n, go),
                        cx,
                    )
                });
            } else {
                batch(model, what, |b| b.recheck_many(list), None, cx)
            }
        }
        RowAct::MarkComplete => {
            let list = hashes(&super::menu::can_mark_complete);
            crate::views::mark_complete::ask(model, list, cx);
        }
        RowAct::Announce => bulk(
            model,
            L("Couldn't announce", "Не удалось обратиться к трекерам"),
            hashes(&|_| true),
            |b, h| b.reannounce(h),
            Some(L("Asking the trackers now", "Спрашиваем трекеры сейчас").to_owned()),
            cx,
        ),
        RowAct::SearchDht => super::dht_search::run(model, hashes(&can_search_dht), cx),
        // The shortcut on Air's torrents alone: say why nothing happens.
        RowAct::Force if !all.iter().any(can_force) => model.update(cx, |m, cx| {
            m.toast(
                L(
                    "Air never waits in a queue, so there is nothing to start ahead of it.",
                    "Эфир не ждёт очереди: запускать вне её нечего.",
                ),
                ToastTone::Info,
                None,
                None,
                cx,
            );
        }),
        RowAct::Force => {
            // As the clicked row's menu says it; an Air row among them has no say.
            let on = if can_force(&t) {
                !t.forced
            } else {
                all.iter().any(|x| can_force(x) && !x.forced)
            };
            let of = |past: bool| {
                hashes(&|x| can_force(x) && x.forced != on && (on && crate::stops::asks(x)) == past)
            };
            force(model, of(false), of(true), on, cx);
        }
        RowAct::SuperSeed => {
            let on = !t.super_seeding;
            bulk(
                model,
                L(
                    "Couldn't switch super seeding",
                    "Не удалось переключить суперсид",
                ),
                hashes(&|x| can_super_seed(x) && x.super_seeding != on),
                move |b, h| b.set_super_seeding(h, on),
                None,
                cx,
            );
        }
        // Their lists open in the menu itself.
        RowAct::QueueMenu | RowAct::CopyMenu | RowAct::MoreMenu => {}
        RowAct::Sequential => {
            let on = !t.sequential;
            bulk(
                model,
                L(
                    "Couldn't change the download order",
                    "Не удалось сменить порядок загрузки",
                ),
                hashes(&|x| can_order(x) && x.sequential != on),
                move |b, h| b.set_sequential(h, on),
                None,
                cx,
            );
        }
        RowAct::FirstLast => {
            let on = !t.first_last_pieces;
            bulk(
                model,
                L(
                    "Couldn't change the download order",
                    "Не удалось сменить порядок загрузки",
                ),
                hashes(&|x| can_order(x) && x.first_last_pieces != on),
                move |b, h| b.set_first_last_pieces(h, on),
                None,
                cx,
            );
        }
        RowAct::Play if playable(&t) => play(model, &t, cx),
        RowAct::Play => {}
        RowAct::CopyName => {
            let text = all.iter().map(|x| x.name.as_str()).collect::<Vec<_>>();
            let said = copied(
                text.len(),
                ("Name copied", "Название скопировано"),
                ("Names copied", "Скопировано названий"),
            );
            copy(model, text.join("\n"), said, cx);
        }
        RowAct::CopyHash => {
            let text = all.iter().map(|x| x.info_hash.as_str()).collect::<Vec<_>>();
            let said = copied(
                text.len(),
                ("Info hash copied", "Хеш скопирован"),
                ("Info hashes copied", "Скопировано хешей"),
            );
            copy(model, text.join("\n"), said, cx);
        }
        // BEP 52: only the v2 and hybrid torrents among the targets have one.
        RowAct::CopyHashV2 => {
            let text = all
                .iter()
                .filter_map(|x| x.info_hash_v2.as_deref())
                .collect::<Vec<_>>();
            if !text.is_empty() {
                let said = copied(
                    text.len(),
                    ("Info hash v2 copied", "Хеш v2 скопирован"),
                    ("Info hashes v2 copied", "Скопировано хешей v2"),
                );
                copy(model, text.join("\n"), said, cx);
            }
        }
        RowAct::CopyMagnet => copy_magnets(model, hashes(&|_| true), cx),
        RowAct::CopyPath => {
            let said = copied(
                all.len(),
                ("Content path copied", "Путь к содержимому скопирован"),
                ("Content paths copied", "Скопировано путей"),
            );
            // The disk is asked whether the torrent has a folder of its own: a sleeping or a
            // network one takes its time, and the window must not wait with it.
            let paths = cx.background_executor().spawn(async move {
                let paths: Vec<String> = all
                    .iter()
                    .map(|x| content_path(x).display().to_string())
                    .collect();
                paths.join("\n")
            });
            let model = model.clone();
            cx.spawn(async move |_, cx: &mut AsyncApp| {
                let text = paths.await;
                model.update(cx, |m, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    m.toast(said, ToastTone::Ok, None, None, cx);
                });
            })
            .detach();
        }
        RowAct::CopyComment => copy_comments(model, hashes(&|_| true), cx),
        RowAct::SaveTorrent if all.len() > 1 => {
            crate::views::dialogs::save_torrents_dialog(model.clone(), all, cx);
        }
        RowAct::SaveTorrent => crate::views::dialogs::save_torrent_dialog(
            model.clone(),
            h,
            &t.name,
            crate::views::dialogs::save_dir(&t.folder),
            false,
            cx,
        ),
        RowAct::AddPeers => model.update(cx, |m, cx| m.ask_add_peers(Some(h), cx)),
        RowAct::ReplaceTrackers => {
            let list = hashes(&|x| !x.trackers.is_empty());
            model.update(cx, |m, cx| m.ask_replace_trackers(Some(list), cx));
        }
        // One has them among its Options; the dialog with «don't change» is for several.
        RowAct::Edit if all.len() == 1 => model.update(cx, |m, cx| m.open_options(h, cx)),
        RowAct::Edit => {
            let list = hashes(&|_| true);
            model.update(cx, |m, cx| m.ask_edit(Some(list), cx));
        }
        RowAct::MoveFiles => {
            let list = hashes(&|x| x.kind == Kind::Intake);
            if list.len() == 1 {
                crate::views::dialogs::move_storage_dialog(model.clone(), h, |_, _, _| {}, cx);
            } else {
                crate::views::dialogs::to_folder_dialog(model.clone(), list, cx);
            }
        }
        RowAct::UseFolder => {
            let list = hashes(&|_| true);
            crate::views::dialogs::use_folder::use_folder_dialog(model.clone(), list, cx);
        }
        RowAct::DownloadRest => {
            for h in hashes(&|x| x.found_part.is_some()) {
                model.update(cx, |m, cx| crate::views::dialogs::use_folder::download_rest(m, h, cx));
            }
        }
        RowAct::QueueUp | RowAct::QueueDown => {
            let taken = hashes(&super::queue::in_line);
            let m = model.read(cx);
            let line = super::queue::line(&m.torrents_of(Kind::Intake));
            let line: Vec<String> = line.iter().map(|t| t.info_hash.clone()).collect();
            let goal = super::queue::stepped(&line, &taken, act == RowAct::QueueUp);
            move_in_line(model, super::queue::steps(&line, &taken, &goal), cx);
        }
        RowAct::QueueTop | RowAct::QueueBottom => {
            let top = act == RowAct::QueueTop;
            let mut queued: Vec<(u32, String)> = all
                .iter()
                .filter(|x| x.kind == Kind::Intake && !x.finished)
                .filter_map(|x| x.queue_pos.map(|p| (p, x.info_hash.clone())))
                .collect();
            queued.sort();
            // To the top the last goes first, to the bottom the first: the picked keep their
            // order among themselves.
            if top {
                queued.reverse();
            }
            let list: Vec<String> = queued.into_iter().map(|(_, h)| h).collect();
            let to = if top { 0 } else { u32::MAX };
            bulk(
                model,
                queue_what(),
                list,
                move |b, h| b.move_in_queue(h, to),
                None,
                cx,
            );
        }
        RowAct::Remove => {
            let list = hashes(&|_| true);
            model.update(cx, |m, cx| m.ask_remove(Some(list), cx));
        }
    }
}

/// Where a torrent's content is: its own file or folder inside its folder (the name it was
/// added with), else the folder itself (a torrent laid out without its subfolder).
pub(crate) fn content_path(t: &Torrent) -> std::path::PathBuf {
    let folder = std::path::Path::new(&t.folder);
    let own = folder.join(&t.original_name);
    if !t.original_name.is_empty() && own.exists() {
        own
    } else {
        folder.to_path_buf()
    }
}

/// The comments of the targets' .torrent files, one per line; those without one are skipped.
fn copy_comments<V: 'static>(model: &Entity<AppModel>, hashes: Vec<String>, cx: &mut Context<V>) {
    let model = model.clone();
    let b = model.read(cx).backend();
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let total = hashes.len();
        let mut comments = Vec::new();
        let mut errors = Vec::new();
        for h in &hashes {
            match b.torrent_info(h).await {
                Ok(info) => comments.extend(info.comment.filter(|c| !c.trim().is_empty())),
                Err(e) => errors.push(e),
            }
        }
        model.update(cx, |m, cx| {
            if comments.is_empty() && errors.is_empty() {
                m.toast(
                    L(
                        "The .torrent has no comment",
                        "В .torrent нет комментария",
                    )
                    .to_owned(),
                    ToastTone::Info,
                    None,
                    None,
                    cx,
                );
                return;
            }
            if !comments.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(comments.join("\n")));
            }
            let said = copied(
                comments.len(),
                ("Comment copied", "Комментарий скопирован"),
                ("Comments copied", "Скопировано комментариев"),
            );
            report(
                m,
                L(
                    "Couldn't read the comment",
                    "Не удалось прочитать комментарий",
                ),
                total,
                &errors,
                Some(said),
                cx,
            );
        });
    })
    .detach();
}

/// The magnet links of the targets, one per line, on the clipboard.
fn copy_magnets<V: 'static>(model: &Entity<AppModel>, hashes: Vec<String>, cx: &mut Context<V>) {
    let model = model.clone();
    let b = model.read(cx).backend();
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let total = hashes.len();
        let mut links = Vec::new();
        let mut errors = Vec::new();
        for h in &hashes {
            match b.magnet_link(h).await {
                Ok(link) => links.push(link),
                Err(e) => errors.push(e),
            }
        }
        model.update(cx, |m, cx| {
            if !links.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(links.join("\n")));
            }
            // A file from a link (issue #46) gives the link it came from.
            let said = if links.iter().all(|l| l.starts_with("magnet:")) {
                copied(
                    links.len(),
                    ("Magnet link copied", "Magnet-ссылка скопирована"),
                    ("Magnet links copied", "Скопировано magnet-ссылок"),
                )
            } else {
                copied(
                    links.len(),
                    ("Link copied", "Ссылка скопирована"),
                    ("Links copied", "Скопировано ссылок"),
                )
            };
            report(
                m,
                L(
                    "Couldn't make the magnet link",
                    "Не удалось получить magnet-ссылку",
                ),
                total,
                &errors,
                Some(said),
                cx,
            );
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::StateName, views::list::sort::tests::torrent};

    #[test]
    fn keys_are_written_the_way_menus_show_them() {
        for (stroke, shown) in KEYS {
            let want: Vec<String> = stroke
                .split('-')
                .map(|p| match p {
                    "ctrl" => "Ctrl".to_owned(),
                    "alt" => "Alt".to_owned(),
                    "shift" => "Shift".to_owned(),
                    "enter" => "Enter".to_owned(),
                    "home" => "Home".to_owned(),
                    "end" => "End".to_owned(),
                    k => k.to_uppercase(),
                })
                .collect();
            assert_eq!(want.join("+"), shown);
        }
        let mut strokes: Vec<&str> = KEYS.iter().map(|k| k.0).collect();
        strokes.sort();
        strokes.dedup();
        assert_eq!(strokes.len(), KEYS.len(), "a key bound twice");
        // Keys the window already uses for something else.
        for taken in [
            "ctrl-o",
            "ctrl-n",
            "ctrl-f",
            "ctrl-l",
            "ctrl-r",
            "ctrl-k",
            "ctrl-p",
            "ctrl-h",
            "ctrl-v",
            "ctrl-a",
            "ctrl-j",
            "ctrl-shift-n",
            "ctrl-shift-q",
            "ctrl-shift-t",
            "ctrl-shift-p",
            "ctrl-shift-m",
            "ctrl-shift-l",
        ] {
            assert!(!strokes.contains(&taken), "{taken} is taken");
        }
    }

    #[test]
    fn a_command_on_a_picked_row_takes_all_the_picked() {
        let list = [
            torrent("a", Kind::Intake, StateName::Downloading),
            torrent("b", Kind::Intake, StateName::Paused),
            torrent("c", Kind::Intake, StateName::Queued),
        ];
        let targets = |picked: &[&str], selected: Option<&str>, hash: Option<&str>| {
            let picked: Vec<String> = picked.iter().map(|s| s.to_string()).collect();
            pick(list.iter().collect(), &picked, selected, hash)
                .into_iter()
                .map(|t| t.info_hash.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(targets(&["a", "c"], Some("c"), Some("a")), ["a", "c"]);
        assert_eq!(
            targets(&["a", "c"], Some("c"), Some("b")),
            ["b"],
            "a row outside the picked is alone"
        );
        assert_eq!(
            targets(&["a", "c"], Some("c"), None),
            ["a", "c"],
            "the keyboard takes the picked"
        );
        assert_eq!(
            targets(&[], Some("b"), None),
            ["b"],
            "else the selected one"
        );
        assert_eq!(targets(&[], Some("b"), Some("c")), ["c"]);
        assert!(targets(&[], None, None).is_empty());
        assert_eq!(
            targets(&["gone"], Some("a"), None),
            ["a"],
            "picked rows of another tab do not count"
        );
    }
}
