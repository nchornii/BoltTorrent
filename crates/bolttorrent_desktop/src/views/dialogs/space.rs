//! «Освободить место» (`AppModel::open_space`): the disks the list lies on, and what is finished
//! on one of them, the biggest first or those that gave nothing for the longest time. Ticked ones
//! are removed with their files the way the list removes them, after one question; how much that
//! gives stands at the foot all the while. Where another disk of the list has the room, they can
//! be moved there instead (`moving`).
//!
//! Only finished downloads of the regular network are offered: Air's files are the user's own. One
//! whose files another torrent has too is shown and cannot be ticked (the engine would refuse it).
//! Nothing is ticked beforehand.

mod facts;
/// The ticked ones moved to another disk.
mod moving;

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    rc::Rc,
    time::Duration,
};

use gpui_kit::{
    AnyElement, AsyncApp, ClickEvent, Context, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, ScrollStrategy,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, UniformListScrollHandle,
    WeakEntity, Window, div, prelude::FluentBuilder as _, px, relative, uniform_list,
};

use crate::views::after::After as _;
use crate::{
    api::{DiskRoom, InUse, LastUploads},
    format::bytes,
    i18n::{L, Lf, count},
    model::{AppModel, ToastAction, ToastTone},
    theme::{self, KeyStop as _, Words as _, Palette},
    views::{
        details::ui as parts,
        dialogs::{
            At, Btn, DialogFocus, Frame, Shown, Size, dialog, icon_button, remove, scroll_thumb,
            spinner, svg_btn, tip,
        },
        fixes::disk_full,
        list::{actions::report_batch, ui::tag_pill},
        session_ctl::{self, Confirm},
        tablo::figures_width,
    },
};

use facts::{Disk, Picked, Row};

/// How many rows of the list are in sight in a high window.
const ROWS: f32 = 7.5;
/// How often the disks are asked while the window is open.
const ROOMS_EVERY: Duration = Duration::from_secs(5);

/// 48 px, and as much more as the user's text is bigger.
fn row_h() -> f32 {
    (theme::fs(16.).as_f32() * 3.).round()
}

fn now_unix() -> u64 {
    crate::clock::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What the rows were made for: they are made again only when one of these is another.
#[derive(Clone, Debug, PartialEq)]
struct Made {
    list: u64,
    disk: String,
    old_first: bool,
    last: usize,
}

pub struct SpaceView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<()>,
    disks: Vec<Disk>,
    /// What each disk answered, by name; None: it does not answer.
    rooms: HashMap<String, Option<DiskRoom>>,
    disk: Option<String>,
    old_first: bool,
    last: LastUploads,
    /// The answers of `last_uploads` so far.
    last_asked: usize,
    rows: Rc<Vec<Row>>,
    /// The bytes of all the rows, and of the ticked ones.
    total: u64,
    sum: u64,
    made: Option<Made>,
    /// The snapshot (by its place), the disk and the order the view was last brought up to: a
    /// frame that has none of them new has nothing to count.
    seen: Option<(usize, Option<String>, bool, usize)>,
    /// Whose files another torrent has, and the downloads nobody has said it of yet.
    used: HashMap<String, InUse>,
    unknown: HashSet<String>,
    ticked: HashSet<String>,
    /// The row the keys stand on, and the one a stretch begins with.
    cursor: usize,
    anchor: usize,
    list_focus: FocusHandle,
    /// The keys are in the list, as last drawn.
    list_has_keys: bool,
    scroll: UniformListScrollHandle,
    /// The ticked ones are on their way to another disk.
    moving: Option<moving::Moving>,
    /// The disk what was freed last went to; None: it was deleted.
    moved_to: Option<String>,
    /// How many are being deleted now.
    deleting: Option<usize>,
    /// What the last removal gave, until something else is ticked.
    freed: Option<u64>,
    /// Something was removed from this disk: the downloads that stopped there go on as soon as
    /// there is enough. With the Recycle Bin that is once it is emptied.
    owed: Option<String>,
    poll: Option<Task<()>>,
}

/// How much more the downloads on `disk` need than the `free` bytes it has left; what the guard
/// keeps free is not for them.
pub fn lacking(m: &AppModel, disk: &str, free: u64) -> u64 {
    let Some(s) = m.snap.as_deref() else { return 0 };
    let need = facts::need_on(&s.torrents, disk, s.settings.preallocate);
    let d = Disk { need, ..Default::default() };
    facts::short(&d, DiskRoom { free, total: 0 }, SpaceView::keep(m))
}

/// What the free space of a status bar says under the pointer; `short`: the downloads will not fit.
pub fn room_hint(short: bool) -> &'static str {
    if short {
        L(
            "The queue will not fit on the disk. Click to free up space",
            "Очередь не поместится на диск. Щёлкните, чтобы освободить место",
        )
    } else {
        L(
            "Room on the disk new downloads go to. Click to free up space",
            "Место на диске, куда идут новые загрузки. Щёлкните, чтобы освободить",
        )
    }
}

impl SpaceView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |this, _, cx| {
            // A closed window has nothing to keep up to date.
            if this.model.read(cx).space_open || this.poll.is_some() {
                cx.notify();
            }
        })
        .detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            disks: Vec::new(),
            rooms: HashMap::new(),
            disk: None,
            old_first: false,
            last: LastUploads::default(),
            last_asked: 0,
            rows: Rc::default(),
            total: 0,
            sum: 0,
            made: None,
            seen: None,
            used: HashMap::new(),
            unknown: HashSet::new(),
            ticked: HashSet::new(),
            cursor: 0,
            anchor: 0,
            list_focus: cx.focus_handle().tab_stop(true).tab_index(0),
            list_has_keys: false,
            scroll: UniformListScrollHandle::new(),
            moving: None,
            moved_to: None,
            deleting: None,
            freed: None,
            owed: None,
            poll: None,
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.close_space(cx));
    }

    /// The window opens as if for the first time: on the disk it was asked about, nothing ticked.
    fn begin(&mut self, cx: &mut Context<Self>) {
        self.ticked.clear();
        self.sum = 0;
        self.disk = self.model.read(cx).space_disk.clone();
        self.old_first = false;
        (self.freed, self.owed) = (None, None);
        (self.made, self.seen) = (None, None);
        self.rooms.clear();
        (self.cursor, self.anchor) = (0, 0);
        self.poll = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(call) = this.read_with(cx, |v, cx| v.model.read(cx).backend().last_uploads()) else {
                return;
            };
            if let Ok(last) = call.await {
                let _ = this.update(cx, |v, cx| {
                    v.last = last;
                    v.last_asked += 1;
                    cx.notify();
                });
            }
            loop {
                let Ok(asked) = this.update(cx, |v, cx| v.ask_rooms(cx)) else {
                    return;
                };
                asked.await;
                if this.update(cx, |v, cx| v.go_on(cx)).is_err() {
                    return;
                }
                cx.background_executor().timer(ROOMS_EVERY).await;
            }
        }));
    }

    fn ask_rooms(&self, cx: &mut Context<Self>) -> Task<()> {
        let backend = self.model.read(cx).backend();
        let asks: Vec<_> = self
            .disks
            .iter()
            .map(|d| (d.name.clone(), backend.disk_room(&d.folder)))
            .collect();
        // At the same time: a disk that wakes up holds back only its own line.
        let tasks: Vec<Task<()>> = asks
            .into_iter()
            .map(|(name, ask)| {
                cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                    let room = ask.await.ok().flatten();
                    let _ = this.update(cx, |v, cx| {
                        if v.rooms.insert(name, room) != Some(room) {
                            cx.notify();
                        }
                    });
                })
            })
            .collect();
        cx.spawn(async move |_, _: &mut AsyncApp| {
            futures::future::join_all(tasks).await;
        })
    }

    /// Brings what is drawn up to the last snapshot: the disks' sums with each one, the rows only
    /// when the list itself is another.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let Some(snap) = m.snap.clone() else { return };
        let at = std::sync::Arc::as_ptr(&snap) as usize;
        let now = Some((at, self.disk.clone(), self.old_first, self.last_asked));
        if self.seen == now {
            return;
        }
        let list = &snap.torrents;
        let asked = m.space_disk.clone();
        let home = m.app.as_ref().map_or("", |a| a.download_dir.as_str());
        let known = self.disks.len();
        self.disks = facts::disks(list, home, asked.as_deref(), snap.settings.preallocate);
        let chosen = self.disk.as_ref().filter(|n| self.disks.iter().any(|d| d.name == **n));
        let Some(disk) = chosen.cloned().or_else(|| self.disks.first().map(|d| d.name.clone())) else {
            return;
        };
        self.disk = Some(disk.clone());
        self.seen = Some((at, self.disk.clone(), self.old_first, self.last_asked));
        let made = Made {
            list: facts::print_of(list),
            disk: disk.clone(),
            old_first: self.old_first,
            last: self.last_asked,
        };
        let list_is_new = self.made.as_ref().is_none_or(|was| was.list != made.list);
        if self.made.as_ref() != Some(&made) {
            self.rows = Rc::new(facts::rows(list, &disk, self.old_first, &self.last, now_unix()));
            self.made = Some(made);
            self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
            // What left the list is not ticked any more.
            let there: HashSet<&str> = self.rows.iter().map(|r| r.hash.as_str()).collect();
            self.ticked.retain(|h| there.contains(h.as_str()));
            self.total = self.rows.iter().map(|r| r.size).sum();
            self.count_ticked();
        }
        if list_is_new {
            let ask = facts::may_share(list);
            self.unknown = ask.iter().filter(|h| !self.used.contains_key(*h)).cloned().collect();
            let print = self.made.as_ref().map(|m| m.list);
            let call = self.model.read(cx).backend().files_in_use(ask);
            cx.after(call, move |v, answer, cx| {
                // Asked about a list that is another one by now: its own answer is coming.
                if v.made.as_ref().map(|m| m.list) != print {
                    return;
                }
                // Without an answer they can be ticked: the engine itself refuses them.
                let used = answer.unwrap_or_default();
                v.used = used.into_iter().map(|u| (u.info_hash.clone(), u)).collect();
                v.unknown.clear();
                v.ticked.retain(|h| !v.used.contains_key(h));
                v.count_ticked();
                cx.notify();
            });
        }
        if known != self.disks.len() {
            self.ask_rooms(cx).detach();
        }
    }

    fn count_ticked(&mut self) {
        let ticked = self.rows.iter().filter(|r| self.ticked.contains(&r.hash));
        self.sum = ticked.map(|r| r.size).sum();
    }

    fn free_to_tick(&self, hash: &str) -> bool {
        !self.used.contains_key(hash) && !self.unknown.contains(hash)
    }

    /// Ticks or unticks the row; with `stretch`, all from the one pressed before to it, as that
    /// one is.
    fn tick(&mut self, i: usize, stretch: bool, cx: &mut Context<Self>) {
        let rows = self.rows.clone();
        let Some(row) = rows.get(i) else { return };
        if self.busy() {
            return;
        }
        self.freed = None;
        self.cursor = i;
        if stretch && self.anchor < rows.len() {
            let on = self.ticked.contains(&rows[self.anchor].hash);
            let (a, b) = (self.anchor.min(i), self.anchor.max(i));
            for r in &rows[a..=b] {
                if on && self.free_to_tick(&r.hash) {
                    self.ticked.insert(r.hash.clone());
                } else {
                    self.ticked.remove(&r.hash);
                }
            }
        } else {
            self.anchor = i;
            if !self.ticked.remove(&row.hash) && self.free_to_tick(&row.hash) {
                self.ticked.insert(row.hash.clone());
            }
        }
        self.count_ticked();
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform || self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() - 1;
        let page = (ROWS as usize).max(1);
        let to = match k.key.as_str() {
            "up" => self.cursor.saturating_sub(1),
            "down" => (self.cursor + 1).min(last),
            "pageup" => self.cursor.saturating_sub(page),
            "pagedown" => (self.cursor + page).min(last),
            "home" => 0,
            "end" => last,
            "space" => {
                cx.stop_propagation();
                return self.tick(self.cursor, k.modifiers.shift, cx);
            }
            _ => return,
        };
        cx.stop_propagation();
        if k.modifiers.shift {
            self.tick(to, true, cx);
        }
        self.cursor = to;
        self.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn choose(&mut self, disk: String, cx: &mut Context<Self>) {
        if self.disk.as_ref() != Some(&disk) && !self.busy() {
            self.disk = Some(disk);
            // Only what is in sight can be ticked.
            self.ticked.clear();
            self.sum = 0;
            self.freed = None;
            (self.cursor, self.anchor) = (0, 0);
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        }
    }

    fn order(&mut self, old_first: bool, cx: &mut Context<Self>) {
        if self.old_first != old_first {
            self.old_first = old_first;
            (self.cursor, self.anchor) = (0, 0);
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        }
    }

    /// What is ticked, with what speaks against it: for the question.
    fn picked(&self, m: &AppModel) -> Picked {
        let mut p = Picked { n: self.ticked.len(), bytes: self.sum, ..Default::default() };
        let list = m.snap.as_deref().map_or(&[][..], |s| &s.torrents);
        for t in list.iter().filter(|t| self.ticked.contains(&t.info_hash)) {
            p.private += usize::from(t.private);
            p.owing += usize::from(facts::owes(t).is_some());
        }
        p
    }

    /// What the guard keeps free of the downloads.
    fn keep(m: &AppModel) -> u64 {
        let app = m.app.as_ref().filter(|a| a.disk_guard);
        app.map_or(0, |a| u64::from(a.disk_guard_min_gb) << 30)
    }

    /// The one question; «Удалить» goes through the same call as the list's own removal.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let (picked, bin) = (self.picked(m), remove::to_bin(m));
        if picked.n == 0 || self.busy() {
            return;
        }
        let only = (picked.n == 1)
            .then(|| self.rows.iter().find(|r| self.ticked.contains(&r.hash)))
            .flatten();
        let [title, text] = facts::question_words(picked, only.map(|r| r.name.as_str()), bin);
        let view = cx.entity().downgrade();
        let question = Confirm {
            title,
            about: None,
            text,
            ok: L("Delete", "Удалить").to_owned(),
            danger: !bin,
            other: None,
            run: Rc::new(move |_, cx| {
                let view = view.clone();
                // The model is being changed now: the view reads it once that is over.
                cx.defer(move |cx| {
                    let _ = view.update(cx, |v, cx| v.delete(cx));
                });
            }),
        };
        self.model.update(cx, |m, cx| session_ctl::ask(m, question, cx));
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let model = self.model.clone();
        let going: Vec<String> = self
            .rows
            .iter()
            .filter(|r| self.ticked.contains(&r.hash) && self.free_to_tick(&r.hash))
            .map(|r| r.hash.clone())
            .collect();
        let sizes: HashMap<String, u64> =
            self.rows.iter().map(|r| (r.hash.clone(), r.size)).collect();
        let disk = self.disk.clone().unwrap_or_default();
        if going.is_empty() || self.busy() {
            return;
        }
        self.deleting = Some(going.len());
        cx.notify();
        let bin = remove::to_bin(model.read(cx));
        let call = model.read(cx).backend().remove_many(going, true);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = call.await;
            let left: HashSet<String> = result
                .as_ref()
                .map(|b| b.left.iter().map(|(h, _)| h.clone()).collect())
                .unwrap_or_default();
            let done = result.as_ref().map(|b| b.done.clone()).unwrap_or_default();
            let gone: Vec<String> = done.into_iter().filter(|h| !left.contains(h)).collect();
            let freed: u64 = gone.iter().filter_map(|h| sizes.get(h)).sum();
            model.update(cx, |m, cx| {
                report_batch(m, L("Couldn't remove", "Не удалось убрать"), result, None, cx);
                // The window says itself what it gave: a toast would lie over those very words.
                if m.space_open && freed > 0 && !bin {
                    return;
                }
                if gone.is_empty() {
                    return;
                }
                let text = remove::deleted_text(gone.len(), bin);
                let open = bin.then(|| ToastAction::new(L("Open the Recycle Bin", "Открыть корзину"), |m, cx| {
                    let call = m.backend().open_bin();
                    let what = L("Couldn't open the Recycle Bin", "Не удалось открыть корзину");
                    m.act(what, call, cx).detach();
                }));
                m.toast(text, ToastTone::Ok, bin.then_some(10), open, cx);
            });
            let Ok(asked) = this.update(cx, |v, cx| {
                v.deleting = None;
                v.ticked.clear();
                v.sum = 0;
                v.freed = (freed > 0 && !bin).then_some(freed);
                v.moved_to = None;
                v.owed = (freed > 0).then_some(disk);
                cx.notify();
                v.ask_rooms(cx)
            }) else {
                return;
            };
            asked.await;
            let _ = this.update(cx, |v, cx| v.go_on(cx));
        })
        .detach();
    }

    /// The downloads that stopped for lack of room on the disk something was removed from start
    /// again, once there is enough for all it still has to take.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        let Some(disk) = self.owed.as_deref() else { return };
        let m = self.model.read(cx);
        let Some(room) = self.rooms.get(disk).copied().flatten() else { return };
        if lacking(m, disk, room.free) > 0 {
            return;
        }
        let list = m.snap.as_deref().map_or(&[][..], |s| &s.torrents);
        let stopped: Vec<String> = list
            .iter()
            .filter(|t| !t.finished && disk_full(t))
            .filter(|t| crate::views::fixes::disk_of(&t.folder) == disk)
            .map(|t| t.info_hash.clone())
            .collect();
        self.owed = None;
        if stopped.is_empty() {
            return;
        }
        let what = L("Couldn't resume", "Не удалось продолжить");
        self.model.update(cx, |m, cx| {
            let call = m.backend().set_paused(stopped, false);
            cx.after(call, move |m, result, cx| report_batch(m, what, result, None, cx));
        });
    }

    // ---- drawing --------------------------------------------------------------------------------

    /// What the disk answered, in words.
    fn room_words(&self, d: &Disk) -> String {
        match self.rooms.get(&d.name) {
            None => "…".to_owned(),
            Some(None) => L("not answering", "не отвечает").to_owned(),
            Some(Some(r)) => Lf!(
                "{size} free of {size2}",
                "свободно {size} из {size2}",
                size = bytes(r.free),
                size2 = bytes(r.total),
            ),
        }
    }

    /// A disk; `words_w`: how wide the words of the widest are, so that the bars end in one line.
    fn disk_line(
        &self,
        i: usize,
        d: &Disk,
        words_w: f32,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let several = self.disks.len() > 1;
        let on = several && self.disk.as_ref() == Some(&d.name);
        let room = self.rooms.get(&d.name).copied().flatten();
        let said = self.room_words(d);
        // Ours, what else is there, and what is free.
        let part = |of: u64| room.map_or(0., |r| (of as f64 / r.total.max(1) as f64).clamp(0., 1.) as f32);
        let used = room.map_or(0, |r| r.total.saturating_sub(r.free));
        let ours = d.ours.min(used);
        let bar = div()
            .flex_1()
            .min_w(px(40.))
            .h(px(6.))
            .rounded(px(3.))
            .overflow_hidden()
            .bg(p.piece_miss)
            .flex()
            .child(div().h_full().w(relative(part(ours))).rounded_l(px(3.)).bg(p.text))
            .child(div().h_full().w(relative(part(used - ours))).bg(p.text.opacity(0.36)));
        let hint = room.map(|_| {
            let (a, b) = (bytes(ours), bytes(used - ours));
            Lf!("BoltTorrent's files {a}, everything else {b}", "Файлы BoltTorrent {a}, всё остальное {b}")
        });
        let (name, folder) = (d.name.clone(), d.folder.clone());
        let hover = p.raise;
        div()
            .id(SharedString::from(format!("space-disk-{i}")))
            .debug_selector(move || format!("space-disk-{i}"))
            .relative()
            .min_h(theme::ctl(36.))
            .pl(px(12.))
            .pr(px(6.))
            .rounded(theme::r(8.))
            .overflow_hidden()
            .row(12.)
            .when(on, |s| {
                s.bg(p.raise_2)
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(8.))
                            .bottom(px(8.))
                            .w(px(3.))
                            .rounded_r(px(2.))
                            .bg(p.k),
                    )
            })
            .when(several && !on, |s| {
                s.cursor_pointer().hover(move |s| s.bg(hover)).key_stop()
            })
            .when_some(hint, |s, hint| s.tooltip(tip(hint)))
            .child(theme::svg_icon("hard-drive", 16., p.text_2))
            .child(
                div()
                    .min_w(theme::fs(28.))
                    .max_w(relative(0.4))
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(d.name.clone()),
            )
            .child(bar)
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(words_w))
                    .flex()
                    .justify_end()
                    .whitespace_nowrap()
                    .text_size(theme::fs(13.))
                    .font_features(theme::tnum())
                    .text_color(if room.is_some() { p.text_2 } else { p.text_3 })
                    .child(said),
            )
            .child(
                icon_button(
                    format!("space-open-{i}"),
                    theme::svg_icon_inherit("folder-open", 16.),
                    24.,
                    32.,
                    6.,
                    p.text_3,
                    p.text,
                    p,
                )
                .tooltip(tip(L("Open the folder", "Открыть папку")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.model.update(cx, |m, cx| {
                        let call = m.backend().reveal(&folder);
                        m.act(L("Couldn't open the folder", "Не удалось открыть папку"), call, cx)
                            .detach();
                    });
                })),
            )
            .when(several, |s| {
                s.on_click(cx.listener(move |this, _, _, cx| this.choose(name.clone(), cx)))
            })
            .into_any_element()
    }

    fn row(&self, i: usize, r: &Row, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let on = self.ticked.contains(&r.hash);
        let used = self.used.get(&r.hash);
        let can = self.free_to_tick(&r.hash) && !self.busy();
        let m = self.model.read(cx);
        let line = div().text(12., 16.).text_color(p.text_3);
        let line = match (used, m.torrent(&r.hash)) {
            (Some(u), _) if u.air => line.child(L("Air seeds these files too", "эти файлы раздаёт и\u{a0}Эфир")),
            (Some(u), _) => line
                .flex()
                .gap(px(4.))
                .child(div().flex_shrink_0().child(L("also needed by", "эти файлы нужны и\u{a0}раздаче")))
                .child(div().min_w_0().truncate().child(u.by.clone())),
            (None, Some(t)) => {
                line.truncate().child(facts::row_words(t, r.last, self.last.since_unix, now_unix()))
            }
            (None, None) => line,
        };
        let private = used.is_none() && m.torrent(&r.hash).is_some_and(|t| t.private);
        let keys_here = self.cursor == i;
        let hover = p.raise;
        div()
            .id(SharedString::from(format!("space-row-{i}")))
            .debug_selector(move || format!("space-row-{i}"))
            .relative()
            .w_full()
            .h(px(row_h()))
            .px(px(12.))
            .row(12.)
            .when(i > 0, |d| d.border_t_1().border_color(p.line))
            .when(on, |d| d.bg(p.raise_2))
            .when(can, |d| {
                d.cursor_pointer().hover(move |s| s.bg(hover)).on_click(cx.listener(
                    move |this, e: &ClickEvent, _, cx| this.tick(i, e.modifiers().shift, cx),
                ))
            })
            .when(used.is_some(), |d| {
                d.tooltip(tip(L(
                    "Another torrent uses the same files, so they stay",
                    "Эти же файлы нужны другой раздаче, поэтому они останутся",
                )))
            })
            .child(div().when(!can, |d| d.opacity(0.4)).child(theme::check_box(on, false, p)))
            .child(
                div()
                    .rest()
                    .child(
                        div()
                            .row(8.)
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text(13., 18.)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if used.is_some() { p.text_3 } else { p.text })
                                    .child(r.name.clone()),
                            )
                            .when(private, |d| {
                                d.child(tag_pill(L("private tracker", "закрытый трекер"), false, p))
                            }),
                    )
                    .child(line),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_size(theme::fs(13.))
                    .font_features(theme::tnum())
                    .text_color(if used.is_some() { p.text_3 } else { p.text })
                    .child(bytes(r.size)),
            )
            .children(theme::list_wash(keys_here && self.list_has_keys))
            .into_any_element()
    }

    /// The rows, or why there are none.
    fn list(&self, d: &Disk, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let frame = div()
            .relative()
            .flex_shrink(1.)
            .rounded(theme::r(10.))
            .border_1()
            .border_color(p.line)
            .overflow_hidden();
        let away = self.rooms.get(&d.name) == Some(&None);
        if away || self.rows.is_empty() {
            let text = match away {
                true => Lf!(
                    "{name} is not answering. Connect it to delete files there.",
                    "Диск {name} не отвечает. Подключите его, чтобы удалить файлы.",
                    name = d.name,
                ),
                false => Lf!(
                    "No finished downloads on {name}",
                    "На\u{a0}{name} нет скачанных раздач",
                    name = d.name,
                ),
            };
            return frame
                .h(px(row_h() * 2.5))
                .middle()
                .px(px(24.))
                .text_center()
                .text_size(theme::fs(13.))
                .text_color(p.text_2)
                .child(text)
                .into_any_element();
        }
        let n = self.rows.len();
        let pal = *p;
        let rows = self.rows.clone();
        let list = uniform_list(
            "space-list",
            n,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                range
                    .filter_map(|i| Some(this.row(i, rows.get(i)?, &pal, cx)))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let thumb = scroll_thumb(&self.scroll.0.borrow().base_handle, p.line_2);
        frame
            .named("space-rows")
            .track_focus(&self.list_focus)
            .key_spot()
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key(e, cx)))
            .h(px(row_h() * (n as f32).min(ROWS) + 2.))
            .min_h(px(row_h() * (n as f32).min(2.5)))
            .child(list)
            .children(thumb)
            .into_any_element()
    }

    fn body(
        &self,
        d: &Disk,
        short: u64,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = &d.name;
        let warn = (short > 0).then(|| {
            let short = bytes(short);
            let text = Lf!(
                "Downloads on {name} are {short} short",
                "Загрузкам на\u{a0}{name} не хватает {short}",
            );
            div()
                .mt(px(6.))
                .px(px(12.))
                .row(12.)
                .text(13., 18.)
                .text_color(p.amber)
                .child(theme::svg_icon_as("triangle-alert", 16., p.amber, true))
                .child(div().rest().child(text))
        });
        let all = format!(
            "{} · {}",
            count(self.rows.len() as u64, ["torrent", "torrents"], ["раздача", "раздачи", "раздач"]),
            bytes(self.total)
        );
        let sort = |old: bool, label: &str, p: &Palette, cx: &mut Context<Self>| {
            let id = if old { "space-old" } else { "space-big" };
            parts::seg_button(id, label, self.old_first == old, p)
                .debug_selector(move || id.into())
                .flex_none()
                .px(px(12.))
                .on_click(cx.listener(move |this, _, _, cx| this.order(old, cx)))
        };
        // One row has no order.
        let head = (self.rows.len() > 1).then(|| {
            div()
                .mt(px(16.))
                .mb(px(8.))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    parts::seg(p)
                        .flex_shrink_0()
                        .child(sort(false, L("Biggest first", "Сначала большие"), p, cx))
                        .child(sort(true, L("Longest without uploads", "Давно не раздаются"), p, cx)),
                )
                .child(
                    div()
                        .text_size(theme::fs(12.))
                        .font_features(theme::tnum())
                        .text_color(p.text_3)
                        .child(all),
                )
        });
        let air = (d.air.0 > 0 && self.model.read(cx).air_on()).then(|| {
            let (n, size) = (d.air.0 as u64, bytes(d.air.1));
            let text = Lf!(
                "Air seeds {torrents} from here ({size}). BoltTorrent never deletes their files.",
                "Эфир раздаёт отсюда {torrents} ({size}). Их файлы BoltTorrent не\u{a0}удаляет.",
                torrents = count(n, ["torrent", "torrents"], ["раздачу", "раздачи", "раздач"]),
            );
            div()
                .mt(px(8.))
                .text(12., 17.)
                .text_color(p.text_3)
                .child(text)
        });
        div()
            .flex_shrink(1.)
            .min_h_0()
            .col()
            .px(px(24.))
            .pt(px(10.))
            .pb(px(16.))
            .map(|b| {
                let widths = self.disks.iter().map(|d| {
                    figures_width(window, &self.room_words(d), theme::fs(13.), FontWeight::NORMAL)
                });
                let words_w = widths.fold(0f32, f32::max).ceil();
                let lines: Vec<_> = self
                    .disks
                    .iter()
                    .enumerate()
                    .map(|(i, d)| self.disk_line(i, d, words_w, p, cx))
                    .collect();
                b.child(
                    div()
                        .id("space-disks")
                        .flex_shrink_0()
                        .max_h(theme::ctl(36.) * 4.5)
                        .overflow_y_scroll()
                        .col()
                        .gap(px(2.))
                        .children(lines),
                )
            })
            .children(warn)
            .map(|b| match head {
                Some(head) => b.child(head),
                None => b.child(div().flex_shrink_0().h(px(14.))),
            })
            .child(self.list(d, p, cx))
            .children(air)
            .into_any_element()
    }

    /// What removing the ticked ones gives, and the button.
    fn foot(&self, d: &Disk, short: u64, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let m = self.model.read(cx);
        let bin = remove::to_bin(m);
        let picked = Picked { n: self.ticked.len(), bytes: self.sum, ..Default::default() };
        let room = self.rooms.get(&d.name).copied().flatten();
        let other = facts::other_disk(&self.disks, &self.rooms, &d.name, Self::keep(m));
        let [first, second] = match (self.deleting, self.freed) {
            _ if self.moving.is_some() => self.moving_words(),
            (Some(n), _) => {
                let n = n as u64;
                let what = Lf!(
                    "Deleting {torrents}…",
                    "Удаляем {torrents}…",
                    torrents = count(n, ["torrent", "torrents"], ["раздачу", "раздачи", "раздач"]),
                );
                [what, String::new()]
            }
            (None, Some(freed)) if picked.n == 0 => {
                let said = match &self.moved_to {
                    Some(to) => Lf!(
                        "{size} moved to {to}",
                        "Перенесли {size} на\u{a0}{to}",
                        size = bytes(freed),
                    ),
                    None => Lf!("{size} freed", "Освободилось {size}", size = bytes(freed)),
                };
                let now = room.map_or_else(String::new, |r| Lf!(
                    "{size} free now",
                    "Теперь свободно {size}",
                    size = bytes(r.free),
                ));
                [said, now]
            }
            _ if other.is_some() => facts::sum_with_move(picked, &d.name, room, short, bin),
            _ => facts::sum_words(picked, &d.name, room, short, bin),
        };
        // Beside a second button there is no room for how many: the words say it.
        let label = match picked.n {
            _ if other.is_some() => L("Delete…", "Удалить…").to_owned(),
            0 => L("Delete…", "Удалить…").to_owned(),
            n => Lf!(
                "Delete {torrents}…",
                "Удалить {torrents}…",
                torrents = count(n as u64, ["torrent", "torrents"], ["раздачу", "раздачи", "раздач"]),
            ),
        };
        let off = picked.n == 0 || self.busy();
        let words = div()
            .rest()
            .col()
            .child(
                div()
                    .debug_selector(|| "space-sum".into())
                    .row(8.)
                    .text(14., 20.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(theme::tnum())
                    .text_color(if picked.n == 0 && self.freed.is_none() { p.text_2 } else { p.text })
                    .when(self.busy(), |d| d.child(spinner("space-spin", 16., p)))
                    .child(first),
            )
            // Always two lines high: the button does not move as rows are ticked.
            .child(
                div()
                    .min_h(theme::fs(17.))
                    .text(12., 17.)
                    .font_features(theme::tnum())
                    .text_color(p.text_3)
                    .child(second),
            );
        let go = svg_btn("space-go", Btn::Caution, Size::Md, "trash", label, off, p)
            .when(!off, |b| b.on_click(cx.listener(|this, _, _, cx| this.ask(cx))));
        let mut foot = vec![words.into_any_element()];
        foot.extend(other.map(|(i, takes)| self.move_button(&self.disks[i], takes, picked, off, p, cx)));
        foot.push(go.into_any_element());
        foot
    }

    /// Files are being deleted or moved: nothing is ticked meanwhile.
    fn busy(&self) -> bool {
        self.deleting.is_some() || self.moving.is_some()
    }
}

impl Render for SpaceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.read(cx).space_open;
        if self.focus.sync(open, window, cx) {
            self.begin(cx);
        }
        if open {
            self.refresh(cx);
        }
        let Some(at) = self.shown.tick_open(open, window, cx) else {
            self.poll = None;
            return div().into_any_element();
        };
        let at: At = at;
        let p = theme::colors(cx);
        self.list_has_keys = self.list_focus.is_focused(window);
        let d = self.disks.iter().find(|d| Some(&d.name) == self.disk.as_ref()).cloned();
        let d = d.unwrap_or_default();
        let room = self.rooms.get(&d.name).copied().flatten();
        let short = room.map_or(0, |r| facts::short(&d, r, Self::keep(self.model.read(cx))));
        let body = self.body(&d, short, &p, window, cx);
        // Nothing to tick, nothing to say of it.
        let footer = (!self.rows.is_empty() || self.freed.is_some() || self.busy())
            .then(|| self.foot(&d, short, &p, cx));
        dialog(
            Frame {
                id: "space",
                width: super::LIST_W,
                title: L("Free up space", "Освободить место").into(),
                sub: None,
                body,
                footer,
                at,
                body_scrolls: true,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}
