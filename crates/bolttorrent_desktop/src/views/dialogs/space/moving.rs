//! «Перенести на E:…» of «Освободить место»: another disk of the list has room for the ticked
//! ones. One question, which says the folder and lets another one be chosen, then their files go
//! there one after another, as «Перенести файлы…» of the list takes them. The window may be closed
//! meanwhile.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, AsyncApp, Context, InteractiveElement as _, IntoElement as _,
    StatefulInteractiveElement as _, WeakEntity,
};

use super::{SpaceView, facts::{self, Disk, Picked}};
use crate::{
    format::bytes,
    i18n::{L, Lf, count},
    model::{AppModel, ToastTone},
    theme::Palette,
    views::{
        dialogs::{Btn, Size, folder_prompt, picked_folder, svg_btn, tip},
        fixes::disk_of,
        list::actions::report,
        session_ctl::{self, Confirm},
    },
};

/// What an answer to the question does.
type Then = Rc<dyn Fn(&mut SpaceView, &mut Context<SpaceView>)>;

/// How far the moving is.
#[derive(Clone, Debug)]
pub(super) struct Moving {
    /// Which of them moves now, from 1.
    at: usize,
    n: usize,
    /// The disk they go to.
    to: String,
}

impl SpaceView {
    /// The button beside «Удалить…»; `takes`: how much the disk has room for.
    pub(super) fn move_button(
        &self,
        to: &Disk,
        takes: u64,
        picked: Picked,
        off: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fits = picked.bytes <= takes;
        let label = Lf!("Move to {name}…", "Перенести на\u{a0}{name}…", name = to.name);
        let hint = match fits {
            true => Lf!(
                "The files go to another disk of yours and seed on from there. It has room for {size}",
                "Файлы переедут на другой ваш диск, раздача продолжится оттуда. Там поместится {size}",
                size = bytes(takes),
            ),
            false => Lf!(
                "Too much for it: {name} has room for {size}",
                "Столько не поместится: на\u{a0}{name} есть место для {size}",
                name = to.name,
                size = bytes(takes),
            ),
        };
        let off = off || !fits;
        let (disk, folder) = (to.name.clone(), to.base.clone());
        let b = svg_btn("space-move", Btn::Ghost, Size::Md, "folder-input", label, off, p)
            .debug_selector(|| "space-move".into())
            .tooltip(tip(hint));
        if off {
            return b.into_any_element();
        }
        b.on_click(cx.listener(move |this, _, _, cx| this.ask_move(&disk, &folder, cx))).into_any_element()
    }

    /// The question: what goes, where to, or another folder.
    fn ask_move(&mut self, disk: &str, folder: &str, cx: &mut Context<Self>) {
        let picked = self.picked(self.model.read(cx));
        if picked.n == 0 || self.busy() {
            return;
        }
        let only = (picked.n == 1)
            .then(|| self.rows.iter().find(|r| self.ticked.contains(&r.hash)))
            .flatten();
        let [title, text] = facts::move_words(picked, only.map(|r| r.name.as_str()), disk, folder);
        // The model is being changed when a button is pressed: the view goes on after that.
        let then = |run: Then| {
            let view = cx.entity().downgrade();
            Rc::new(move |_: &mut AppModel, cx: &mut Context<AppModel>| {
                let (view, run) = (view.clone(), run.clone());
                cx.defer(move |cx| {
                    let _ = view.update(cx, |v, cx| run(v, cx));
                });
            })
        };
        let folder = folder.to_owned();
        let question = Confirm {
            title,
            about: None,
            text,
            ok: L("Move", "Перенести").to_owned(),
            danger: false,
            other: Some((
                L("Another folder…", "Другая папка…").to_owned(),
                then(Rc::new(|v, cx| v.pick_place(cx))),
            )),
            run: then(Rc::new(move |v, cx| v.move_to(folder.clone(), cx))),
        };
        self.model.update(cx, |m, cx| session_ctl::ask(m, question, cx));
    }

    fn pick_place(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(folder_prompt(None));
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Some(dir) = picked_folder(rx, &model, cx).await {
                let _ = this.update(cx, |v, cx| v.move_to(dir, cx));
            }
        })
        .detach();
    }

    /// Moves the ticked ones into `folder`, one after another.
    fn move_to(&mut self, folder: String, cx: &mut Context<Self>) {
        let going: Vec<(String, u64)> = self
            .rows
            .iter()
            .filter(|r| self.ticked.contains(&r.hash) && self.free_to_tick(&r.hash))
            .map(|r| (r.hash.clone(), r.size))
            .collect();
        if going.is_empty() || self.busy() {
            return;
        }
        let (from, to) = (self.disk.clone().unwrap_or_default(), disk_of(&folder));
        let n = going.len();
        self.moving = Some(Moving { at: 1, n, to: to.clone() });
        self.freed = None;
        cx.notify();
        let model = self.model.clone();
        let backend = model.read(cx).backend();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let (mut moved, mut errors) = (0, Vec::new());
            for (i, (hash, size)) in going.iter().enumerate() {
                let _ = this.update(cx, |v, cx| {
                    if let Some(m) = &mut v.moving {
                        m.at = i + 1;
                    }
                    cx.notify();
                });
                match backend.move_storage(hash, folder.clone()).await {
                    Ok(()) => moved += size,
                    Err(e) => errors.push(e),
                }
            }
            model.update(cx, |m, cx| {
                if moved > 0 {
                    m.note_folder(&folder, cx);
                }
                let what = L("Couldn't move the files", "Не удалось перенести файлы");
                report(m, what, n, &errors, None, cx);
                // The window says it itself; closed, a toast does.
                if moved > 0 && !m.space_open {
                    let of = n - errors.len();
                    let text = Lf!(
                        "Moved {torrents} to {folder}",
                        "Перенесено в\u{a0}{folder}: {of}",
                        torrents = count(of as u64, ["torrent", "torrents"], [""; 3]),
                    );
                    m.say(text, ToastTone::Ok, cx);
                }
            });
            let Ok(asked) = this.update(cx, |v, cx| {
                v.moving = None;
                v.ticked.clear();
                v.sum = 0;
                // On the same disk nothing became free.
                let left = moved > 0 && to != from;
                v.freed = left.then_some(moved);
                v.owed = left.then_some(from);
                v.moved_to = Some(to);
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

    /// The two lines at the foot meanwhile.
    pub(super) fn moving_words(&self) -> [String; 2] {
        let Some(Moving { at, n, to }) = &self.moving else { return Default::default() };
        let first = match n {
            1 => Lf!("Moving to {to}…", "Переносим на\u{a0}{to}…"),
            _ => Lf!("Moving {at} of {n} to {to}", "Переносим {at} из {n} на\u{a0}{to}"),
        };
        // One line: the buttons do not move.
        [first, L("You can close this window", "Окно можно закрыть").to_owned()]
    }
}
