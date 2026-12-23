//! What the details read from the engine, how often, and what is forgotten when another torrent is shown.

use super::*;
use crate::views::after::After as _;

/// Waits while the details are not on screen (`DetailsView::on_screen`): the loads of the open
/// tab do not run for nobody. False once the view is gone.
pub(super) async fn wait_shown(this: &WeakEntity<DetailsView>, cx: &mut AsyncApp) -> bool {
    loop {
        match this.read_with(cx, |this, cx| this.on_screen(cx)) {
            Ok(true) => return true,
            Ok(false) => {
                cx.background_executor()
                    .timer(Duration::from_millis(1000))
                    .await
            }
            Err(_) => return false,
        }
    }
}

/// How the disk keeps up, asked only while a slow download shows (`why_plate.rs`).
async fn ask_disk(
    this: &WeakEntity<DetailsView>,
    b: &Arc<dyn Backend>,
    cx: &mut AsyncApp,
) -> Option<crate::api::SessionStats> {
    let wanted = this.update(cx, |this, cx| this.wants_disk(cx)).unwrap_or(false);
    if wanted { b.session_stats().await.ok() } else { None }
}

/// What a torrent received, or gave away by the minute and, where it is asked for, by the quarter of
/// a day.
type Traffic = (Option<crate::api::Received>, Option<Vec<u64>>, Option<UploadDays>);

async fn ask_traffic(
    this: &WeakEntity<DetailsView>,
    b: &Arc<dyn Backend>,
    hash: &str,
    cx: &mut AsyncApp,
) -> Traffic {
    let asked = this.update(cx, |this, cx| {
        let t = this.hash.as_deref().and_then(|h| this.model.read(cx).torrent(h));
        (t.is_some_and(|t| t.kind == Kind::Intake && !t.finished), this.wants_days())
    });
    match asked {
        Ok((true, _)) => (b.received(hash).await.ok(), None, None),
        Ok((_, long)) => {
            let minutes = b.minutes(hash).await.ok();
            (None, minutes, if long { b.upload_days(hash).await.ok() } else { None })
        }
        Err(_) => (None, None, None),
    }
}

impl DetailsView {
    /// Whether the chart of the torrent's own traffic shows: in Tablo, and in Classic's speed tab
    /// while that is about one torrent.
    pub(super) fn wants_traffic(&self, cx: &gpui_kit::App) -> bool {
        let m = self.model.read(cx);
        self.panel
            || !self.docked
            || m.pane_tab == crate::model::PaneTab::Speed && !m.prefs.charts.pane_all
    }

    /// What did not come leaves what is there.
    fn got_traffic(&mut self, (received, minutes, days): Traffic) {
        self.received = received.or(self.received.take());
        self.minutes = minutes.or(self.minutes.take());
        self.days = days.or(self.days.take());
    }

    fn got_disk(&mut self, s: Option<crate::api::SessionStats>) {
        match s {
            Some(s) => self.why.note_disk(&s),
            None => self.why.forget_disk(),
        }
    }

    /// Whether somebody can see the details: in a window of their own, while that one is not
    /// minimized; in the main window, while it is on screen and, in Classic, the pane is
    /// unfolded and Statistics is not over it. (Tablo's panel drops its torrent when it goes,
    /// see `new`; its drawer has none while it is closed.)
    pub(super) fn on_screen(&self, cx: &gpui_kit::App) -> bool {
        if self.always_docked {
            return self.own_shown;
        }
        let m = self.model.read(cx);
        let covered = m.look() == crate::prefs::Look::Classic
            && (m.stats_open
                || m.pane_folded
                || m.prefs.layout.classic.pane == crate::layout::PaneDock::Hidden
                || crate::views::popout::is_open(cx, crate::layout::Panel::Details));
        m.shown && !covered
    }

    /// The window of their own came on screen or left it.
    pub fn set_own_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.own_shown = shown;
        self.follow_screen(cx);
    }

    /// Back on screen, the open tab loads now and not at the next look of `wait_shown`.
    pub(super) fn follow_screen(&mut self, cx: &mut Context<Self>) {
        let seen = self.on_screen(cx);
        if seen && !self.seen && self.hash.is_some() {
            self.restart(cx);
        }
        self.seen = seen;
    }

    /// Another torrent (or none): everything loaded for the last one goes.
    pub(super) fn reset_for_torrent(&mut self) {
        self.poll = None;
        self.info_task = None;
        self.haves = None;
        self.haves_failed = false;
        self.info = None;
        self.comment = Default::default();
        self.hash_copied = false;
        self.magnet_copied = false;
        self.path_copied = false;
        self.files = None;
        self.sel = None;
        self.files_changed(false);
        self.dirty = false;
        self.open_dirs.clear();
        self.clear_files_q = true;
        self.file_hover = None;
        self.file_key = None;
        self.files_pointed = false;
        self.peers = None;
        self.peers_all = false;
        self.tracker_rows = None;
        self.clear_trackers_box = true;
        self.own_open = Default::default();
        self.edit.begin();
        self.skip_blur = false;
        self.minutes = None;
        self.received = None;
        self.days = None;
        self.moving = false;
        self.popup = None;
        self.popup_gone.set(None);
        self.extra = Default::default();
        self.forget_picked = true;
        self.why = Default::default();
        self.renaming = None;
        self.log.forget();
    }

    /// The open select's choices go: they leave the way they came.
    pub(super) fn close_select(&mut self) {
        if let Some(p) = self.popup.take() {
            self.popup_gone.set(Some(p));
        }
    }

    /// How often the piece map refreshes: often while pieces change.
    fn pieces_every(&self, cx: &Context<Self>) -> Duration {
        // (`wait_shown` below holds the loads while the window is off screen.)
        let busy = self
            .hash
            .as_deref()
            .and_then(|h| self.model.read(cx).torrent(h))
            .is_some_and(|t| matches!(t.state, StateName::Downloading | StateName::Checking));
        Duration::from_millis(match busy {
            true => 2000,
            _ if self.wants_traffic(cx) => 2500,
            _ => 15000,
        })
    }

    /// Starts the loads of the open tab (and stops the ones of the tab before).
    pub(super) fn restart(&mut self, cx: &mut Context<Self>) {
        self.poll = None;
        let Some(hash) = self.hash.clone() else {
            return;
        };
        let b = self.model.read(cx).backend();
        self.poll = match self.tab {
            // The panel's Overview, in its column or in the drawer: the upload by the minute, and
            // the piece map only while a download or a check changes it.
            DetailsTab::Overview if self.panel || !self.docked => Some(cx.spawn(
                async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                    let mut n: u32 = 0;
                    loop {
                        if !wait_shown(&this, cx).await {
                            break;
                        }
                        let want_pieces = this
                            .update(cx, |this, cx| {
                                this.hash
                                    .as_deref()
                                    .and_then(|h| this.model.read(cx).torrent(h))
                                    .is_some_and(|t| {
                                        t.kind == Kind::Intake && !t.finished
                                            || t.state == StateName::Checking
                                    })
                            })
                            .unwrap_or(false);
                        let traffic = ask_traffic(&this, &b, &hash, cx).await;
                        let haves = if want_pieces && n.is_multiple_of(2) {
                            Some(b.haves(&hash).await)
                        } else {
                            None
                        };
                        let avail = if haves.is_some() {
                            b.piece_availability(&hash).await.ok()
                        } else {
                            None
                        };
                        let disk = ask_disk(&this, &b, cx).await;
                        let ok = this.update(cx, |this, cx| {
                            this.got_disk(disk);
                            this.got_traffic(traffic);
                            if avail.is_some() {
                                this.extra.avail = avail;
                            }
                            match haves {
                                Some(Ok(h)) => {
                                    this.haves = Some(h);
                                    this.haves_failed = false;
                                }
                                Some(Err(_)) => this.haves_failed = true,
                                None => {}
                            }
                            cx.notify();
                        });
                        if ok.is_err() {
                            break;
                        }
                        n = n.wrapping_add(1);
                        cx.background_executor()
                            .timer(Duration::from_millis(2500))
                            .await;
                    }
                },
            )),
            DetailsTab::Overview => Some(cx.spawn(
                async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
                    if !wait_shown(&this, cx).await {
                        break;
                    }
                    let r = b.haves(&hash).await;
                    let avail = b.piece_availability(&hash).await.ok();
                    let disk = ask_disk(&this, &b, cx).await;
                    let wanted = this.update(cx, |this, cx| this.wants_traffic(cx));
                    let traffic = match wanted {
                        Ok(true) => ask_traffic(&this, &b, &hash, cx).await,
                        _ => Traffic::default(),
                    };
                    let every = this.update(cx, |this, cx| {
                        this.got_disk(disk);
                        this.got_traffic(traffic);
                        this.extra.avail = avail;
                        match r {
                            Ok(h) => {
                                this.haves = Some(h);
                                this.haves_failed = false;
                            }
                            Err(_) => this.haves_failed = true,
                        }
                        cx.notify();
                        this.pieces_every(cx)
                    });
                    let Ok(every) = every else { break };
                    cx.background_executor().timer(every).await;
                },
            )),
            DetailsTab::Files => Some(cx.spawn(
                async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
                    if !wait_shown(&this, cx).await {
                        break;
                    }
                    if let Ok(rows) = b.files(&hash).await
                        && this
                            .update(cx, |this, cx| this.got_files(rows, cx))
                            .is_err()
                    {
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(3000))
                        .await;
                },
            )),
            DetailsTab::Peers => Some(cx.spawn(
                async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
                    if !wait_shown(&this, cx).await {
                        break;
                    }
                    let rows = b.peers(&hash).await.unwrap_or_default();
                    let ok = this.update(cx, |this, cx| {
                        // The same peers draw nothing new.
                        if this.peers.as_ref() != Some(&rows) {
                            this.peers = Some(rows);
                            cx.notify();
                        }
                    });
                    if ok.is_err() {
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(1500))
                        .await;
                },
            )),
            DetailsTab::Trackers => {
                self.load_trackers(cx);
                None
            }
            DetailsTab::Sources => {
                self.load_sources(cx);
                None
            }
            // Options names a one-file download's file, to rename it there.
            DetailsTab::Options => {
                self.reload_files(cx);
                None
            }
            DetailsTab::Journal => self.poll_log(hash, b, cx),
        };
    }

    pub(super) fn got_files(&mut self, rows: Vec<FileRow>, cx: &mut Context<Self>) {
        let mut ticks = false;
        if !(self.dirty && self.sel.is_some()) {
            let sel: BTreeSet<u32> = rows
                .iter()
                .filter(|f| f.included)
                .map(|f| f.index)
                .collect();
            if self.sel.as_ref() != Some(&sel) {
                self.sel = Some(sel);
                ticks = true;
            }
        }
        // A poll that brings the files as they are shown changes nothing: the folders' sums
        // stay (adding them up is a walk through the whole tree), nothing is drawn anew.
        if self.files.as_ref() == Some(&rows) {
            if ticks {
                self.files_changed(true);
            }
            // An order that waited (the pointer over the list, its five seconds) may be due.
            if ticks || self.file_tree.as_ref().is_some_and(|t| t.waits()) {
                cx.notify();
            }
            return;
        }
        let same = self.files.as_ref().is_some_and(|old| {
            old.len() == rows.len()
                && old
                    .iter()
                    .zip(&rows)
                    .all(|(a, b)| a.index == b.index && a.path == b.path)
        });
        self.files_changed(same);
        self.files = Some(rows);
        cx.notify();
    }

    /// Loads the files once more now (after a change of priority or selection).
    pub(super) fn reload_files(&mut self, cx: &mut Context<Self>) {
        let Some(hash) = self.hash.clone() else {
            return;
        };
        let call = self.model.read(cx).backend().files(&hash);
        cx.after_ok(call, move |this, rows, cx| {
            if this.hash.as_deref() == Some(hash.as_str()) {
                this.got_files(rows, cx);
            }
        });
    }

    /// The tracker addresses of the editor.
    pub(super) fn load_trackers(&mut self, cx: &mut Context<Self>) {
        let Some(hash) = self.hash.clone() else {
            return;
        };
        let call = self.model.read(cx).backend().trackers(&hash);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let rows = call.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                if this.hash.as_deref() == Some(hash.as_str()) {
                    this.tracker_rows = Some(rows);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The facts of the .torrent file, once per torrent.
    pub(super) fn load_info(&mut self, cx: &mut Context<Self>) {
        let Some(hash) = self.hash.clone() else {
            return;
        };
        let call = self.model.read(cx).backend().torrent_info(&hash);
        self.info_task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                if let Ok(info) = call.await {
                    let _ = this.update(cx, |this, cx| {
                        this.comment = comment::Comment::of(info.comment.as_deref());
                        this.info = Some(info);
                        cx.notify();
                    });
                }
            }),
        );
    }
}
