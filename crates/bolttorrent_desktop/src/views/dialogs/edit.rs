//! "Category, tags, limits": one dialog for one torrent or many (qBittorrent's limit and
//! category dialogs in one). It shows what is set now, and what the torrents do not share as
//! «разные»; only what the user changes is sent, to each torrent on top of its own values. In
//! sight are the two things people come for, the category and the tags; the limits stand on one
//! line that says them until it is opened. The foot says what will change.
//!
//! Tags are chips: a tag of all, a tag of some («у 2 из 5», + gives it to the rest), a tag typed.
//! Tags are added and taken off, not replaced, so the torrents keep those they do not share.

#[cfg(test)]
mod tests;

use std::{collections::HashMap, rc::Rc};

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Div, Entity, EntityId, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::views::after::After as _;
use crate::{
    api::{Kind, LimitChoice, SeedLimits, Torrent, TorrentMeta, TorrentTry},
    format::{ratio, speed},
    i18n::{L, Lf, count},
    model::AppModel,
    theme::{self, Words as _, Palette, glyph},
    views::{
        dialogs::{
            Btn, DialogFocus, Frame, Menus, Shown, Size, btn, chip_sign, dialog, field, field_err, hint,
            icon_button, input_frame, more_line, select,
        },
        list::actions::report,
        removals,
        speed_menu::{self, SpeedMenu},
        tip::tip,
    },
};

/// The ratio choices, besides one of the torrents' own that is not among them.
const RATIOS: [LimitChoice<f32>; 6] = [
    LimitChoice::Global,
    LimitChoice::Own(1.0),
    LimitChoice::Own(1.5),
    LimitChoice::Own(2.0),
    LimitChoice::Own(3.0),
    LimitChoice::Unlimited,
];

/// A number box's whole number, if it is one.
fn number(s: &str) -> Result<u32, ()> {
    s.parse().map_err(|_| ())
}

/// What one number box asks for, `was` being what it showed: `Ok(None)` leaves the value,
/// `Ok(Some(None))` (empty, or 0) removes the torrent's own limit, `Ok(Some(Some(n)))` sets it;
/// anything else is an error. A box the torrents do not agree on opens empty: left so it changes
/// nothing.
pub fn change(s: &str, was: &str) -> Result<Option<Option<u32>>, ()> {
    match s.trim() {
        s if s == was => Ok(None),
        "" => Ok(Some(None)),
        s => number(s).map(|n| Some(Some(n).filter(|n| *n > 0))),
    }
}

/// The same for the seeding time, which can follow Settings (empty) or have no end (0).
fn time_change(s: &str, was: &str) -> Result<Option<LimitChoice<u32>>, ()> {
    match s.trim() {
        s if s == was => Ok(None),
        "" => Ok(Some(LimitChoice::Global)),
        s => number(s).map(|n| {
            Some(if n == 0 { LimitChoice::Unlimited } else { LimitChoice::Own(n) })
        }),
    }
}

/// The value all of them have; None when they differ.
fn shared<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

/// Tags as typed: comma separated, blanks dropped.
fn tag_list(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The tags of the torrents in the order they are met, each with how many have it.
fn tags_of(targets: &[Torrent]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for tag in targets.iter().flat_map(|t| &t.tags) {
        match out.iter_mut().find(|(x, _)| x == tag) {
            Some((_, n)) => *n += 1,
            None => out.push((tag.clone(), 1)),
        }
    }
    out
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
}

/// The category choice: leave it, none, or one by name.
#[derive(Clone, Debug, PartialEq)]
pub enum CatChoice {
    Keep,
    None,
    Named(String),
}

/// Everything the dialog asks for, read from its boxes.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub category: CatChoice,
    pub add_tags: Vec<String>,
    pub remove_tags: Vec<String>,
    pub up: Option<Option<u32>>,
    pub down: Option<Option<u32>>,
    pub peers: Option<Option<u32>>,
    /// Intake only.
    pub ratio: Option<LimitChoice<f32>>,
    pub seed_mins: Option<LimitChoice<u32>>,
}

impl Change {
    /// What will change, in words, for the foot of the dialog; nothing when nothing does.
    fn words(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let mut say = |on: bool, what| {
            if on {
                out.push(what);
            }
        };
        say(self.category != CatChoice::Keep, L("category", "категория"));
        say(!(self.add_tags.is_empty() && self.remove_tags.is_empty()), L("tags", "метки"));
        say(self.up.is_some(), L("upload limit", "предел отдачи"));
        say(self.down.is_some(), L("download limit", "предел приёма"));
        say(self.peers.is_some(), L("peers", "число пиров"));
        say(self.ratio.is_some(), L("ratio", "рейтинг"));
        say(self.seed_mins.is_some(), L("seeding time", "время раздачи"));
        out
    }
}

/// The calls one torrent needs for a change, as the values they send.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Meta {
        name: Option<String>,
        category: Option<String>,
        tags: Vec<String>,
    },
    Limits {
        up: Option<u32>,
        down: Option<u32>,
        peers: Option<u32>,
    },
    /// All the share limits: those not changed stay as they were, "as in Settings" too.
    Share(SeedLimits),
}

/// What has to be sent to `t` for `c`; nothing for what it already has.
pub fn steps(t: &Torrent, c: &Change) -> Vec<Step> {
    let mut out = Vec::new();
    let category = match &c.category {
        CatChoice::Keep => t.category.clone(),
        CatChoice::None => None,
        CatChoice::Named(n) => Some(n.clone()),
    };
    let mut tags: Vec<String> = t
        .tags
        .iter()
        .filter(|x| !c.remove_tags.iter().any(|r| r.eq_ignore_ascii_case(x)))
        .cloned()
        .collect();
    for a in &c.add_tags {
        if !tags.iter().any(|x| x.eq_ignore_ascii_case(a)) {
            tags.push(a.clone());
        }
    }
    if category != t.category || tags != t.tags {
        out.push(Step::Meta {
            name: t.display_name.clone(),
            category,
            tags,
        });
    }
    let intake = t.kind == Kind::Intake;
    let up = c.up.unwrap_or(t.up_limit_kib);
    let down = if intake {
        c.down.unwrap_or(t.down_limit_kib)
    } else {
        t.down_limit_kib
    };
    let peers = c.peers.unwrap_or(t.peer_limit);
    if (up, down, peers) != (t.up_limit_kib, t.down_limit_kib, t.peer_limit) {
        out.push(Step::Limits { up, down, peers });
    }
    if intake {
        let mut share = t.share;
        if let Some(r) = c.ratio {
            share.ratio = r;
        }
        if let Some(m) = c.seed_mins {
            share.seed_time_mins = m;
        }
        if share != t.share {
            out.push(Step::Share(share));
        }
    }
    out
}

/// The text boxes, made on the first draw (an input needs the window).
struct Boxes {
    tag: Entity<InputState>,
    up: Entity<InputState>,
    down: Entity<InputState>,
    peers: Entity<InputState>,
    seed: Entity<InputState>,
}

pub struct EditView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<(Vec<Torrent>, Vec<String>)>,
    boxes: Option<Boxes>,
    subs: Vec<Subscription>,
    /// The hashes the dialog was opened for: a new set starts afresh.
    for_hashes: Option<Vec<String>>,
    category: CatChoice,
    /// Tags to give to all of them, and to take off all of them.
    give: Vec<String>,
    take: Vec<String>,
    /// The ratio picked; None leaves it as it is.
    ratio: Option<LimitChoice<f32>>,
    /// What the number boxes opened with: upload, download, peers, seeding time.
    was: [String; 4],
    /// The limits are unfolded.
    more: bool,
    menus: Menus,
    /// The ready-made speeds under the boxes of the upload and the download.
    speeds: [SpeedMenu; 2],
    busy: bool,
    /// The placeholder each box shows.
    placeholders: HashMap<EntityId, String>,
}

impl EditView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            boxes: None,
            subs: Vec::new(),
            for_hashes: None,
            category: CatChoice::Keep,
            give: Vec::new(),
            take: Vec::new(),
            ratio: None,
            was: Default::default(),
            more: false,
            menus: Menus::default(),
            speeds: Default::default(),
            busy: false,
            placeholders: HashMap::new(),
        }
    }

    fn ensure_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.boxes.is_some() {
            return;
        }
        let tag = cx.new(|cx| InputState::new(window, cx));
        let mut make = |cx: &mut Context<Self>| {
            let s = cx.new(|cx| InputState::new(window, cx));
            self.subs
                .push(cx.subscribe(&s, |this, _, ev: &InputEvent, cx| match ev {
                    InputEvent::Change => cx.notify(),
                    // Enter in any box applies, as the button does.
                    InputEvent::PressEnter { .. } => this.apply_open(cx),
                    _ => {}
                }));
            s
        };
        let boxes = Boxes {
            tag,
            up: make(cx),
            down: make(cx),
            peers: make(cx),
            seed: make(cx),
        };
        // The box of a new tag: a comma or Enter makes a chip of what is typed, Enter in the
        // empty box applies.
        let sub = cx.subscribe_in(&boxes.tag, window, |this, s, ev: &InputEvent, window, cx| {
            let typed = s.read(cx).value().to_string();
            match ev {
                InputEvent::Change if typed.contains(',') => this.tag_typed(window, cx),
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } if !typed.trim().is_empty() => {
                    this.tag_typed(window, cx)
                }
                InputEvent::PressEnter { .. } => this.apply_open(cx),
                _ => {}
            }
        });
        self.subs.push(sub);
        self.boxes = Some(boxes);
    }

    /// What is typed in the box of a new tag becomes chips.
    fn tag_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &self.boxes else { return };
        let typed = b.tag.read(cx).value().to_string();
        b.tag.clone().update(cx, |s, cx| s.set_value("", window, cx));
        for tag in tag_list(&typed) {
            self.give_tag(tag);
        }
        cx.notify();
    }

    fn give_tag(&mut self, tag: String) {
        self.take.retain(|t| !same(t, &tag));
        if !self.give.iter().any(|t| same(t, &tag)) {
            self.give.push(tag);
        }
    }

    fn take_tag(&mut self, tag: String) {
        self.give.retain(|t| !same(t, &tag));
        if !self.take.iter().any(|t| same(t, &tag)) {
            self.take.push(tag);
        }
    }

    /// The tag stays as each torrent has it.
    fn leave_tag(&mut self, tag: &str) {
        self.give.retain(|t| !same(t, tag));
        self.take.retain(|t| !same(t, tag));
    }

    /// Afresh for these torrents: nothing is changed yet, the boxes show what is set.
    fn start(&mut self, targets: &[Torrent], more: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.category = CatChoice::Keep;
        self.give.clear();
        self.take.clear();
        self.ratio = None;
        self.more = more;
        self.busy = false;
        self.menus.close();
        let own = |v: Option<Option<u32>>| v.flatten().map(|n| n.to_string()).unwrap_or_default();
        let time = shared(downloads(targets).map(|t| t.share.seed_time_mins));
        self.was = [
            own(shared(targets.iter().map(|t| t.up_limit_kib))),
            own(shared(downloads(targets).map(|t| t.down_limit_kib))),
            own(shared(targets.iter().map(|t| t.peer_limit))),
            match time {
                Some(LimitChoice::Own(n)) => n.to_string(),
                Some(LimitChoice::Unlimited) => "0".to_owned(),
                _ => String::new(),
            },
        ];
        if let Some(b) = &self.boxes {
            b.tag.clone().update(cx, |s, cx| s.set_value("", window, cx));
            for (s, was) in [&b.up, &b.down, &b.peers, &b.seed].into_iter().zip(&self.was) {
                s.clone().update(cx, |s, cx| s.set_value(was.clone(), window, cx));
            }
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.ask_edit(None, cx));
    }

    /// The change the boxes ask for, or the first box that is wrong.
    fn read(&self, cx: &Context<Self>) -> Result<Change, &'static str> {
        let Some(b) = &self.boxes else {
            return Err("");
        };
        let v = |s: &Entity<InputState>| s.read(cx).value().to_string();
        let num = |s: &Entity<InputState>, i: usize, which: &'static str| {
            change(&v(s), &self.was[i]).map_err(|()| which)
        };
        // A tag typed and not entered counts too.
        let mut give = self.give.clone();
        for tag in tag_list(&v(&b.tag)) {
            if !give.iter().any(|t| same(t, &tag)) {
                give.push(tag);
            }
        }
        Ok(Change {
            category: self.category.clone(),
            add_tags: give,
            remove_tags: self.take.clone(),
            up: num(&b.up, 0, "up")?,
            down: num(&b.down, 1, "down")?,
            peers: num(&b.peers, 2, "peers")?,
            ratio: self.ratio,
            seed_mins: time_change(&v(&b.seed), &self.was[3]).map_err(|()| "seed")?,
        })
    }

    /// "Apply" for the torrents the dialog is open for (Enter in a box).
    fn apply_open(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let targets: Vec<Torrent> = {
            let m = self.model.read(cx);
            let Some(hashes) = m.editing.as_ref() else {
                return;
            };
            m.snap
                .as_deref()
                .map(|s| {
                    s.torrents
                        .iter()
                        .filter(|t| hashes.contains(&t.info_hash))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        };
        if !targets.is_empty() {
            self.apply(targets, cx);
        }
    }

    fn apply(&mut self, targets: Vec<Torrent>, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Ok(c) = self.read(cx) else { return };
        let plan: Vec<(String, Vec<Step>)> = targets
            .iter()
            .map(|t| (t.info_hash.clone(), steps(t, &c)))
            .filter(|(_, s)| !s.is_empty())
            .collect();
        if plan.is_empty() {
            self.model.update(cx, |m, cx| m.ask_edit(None, cx));
            return;
        }
        self.busy = true;
        cx.notify();
        // A limit they are past already may take some of them off the list, with their files.
        let limits = plan.iter().filter_map(|(hash, steps)| {
            let share = steps.iter().find_map(|s| match s {
                Step::Share(limits) => Some(*limits),
                _ => None,
            })?;
            let category = steps.iter().find_map(|s| match s {
                Step::Meta { category, .. } => Some(category.clone()),
                _ => None,
            });
            let t = targets.iter().find(|t| t.info_hash == *hash)?;
            let next = removals::with_limits(t, share);
            Some(TorrentTry { category: category.unwrap_or(next.category), ..next })
        });
        let limits: Vec<TorrentTry> = limits.collect();
        let asked = self.model.update(cx, |m, cx| removals::ask_for(m, limits, cx));
        cx.after(asked, move |this, go, cx| match go {
            true => this.send(plan, cx),
            false => {
                this.busy = false;
                cx.notify();
            }
        });
    }

    fn send(&mut self, mut plan: Vec<(String, Vec<Step>)>, cx: &mut Context<Self>) {
        let model = self.model.clone();
        let b = model.read(cx).backend();
        let total = plan.len();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let mut errors = Vec::new();
            // Names, categories and tags of all of them in one change of the list.
            let metas = take_metas(&mut plan);
            if !metas.is_empty() {
                let hashes: Vec<String> = metas.iter().map(|e| e.hash.clone()).collect();
                let failed = match b.set_torrents_meta(metas).await {
                    Ok(batch) => batch.failed,
                    Err(e) => hashes.into_iter().map(|h| (h, format!("{e:#}"))).collect(),
                };
                plan.retain(|(h, _)| !failed.iter().any(|(f, _)| f == h));
                errors.extend(failed.into_iter().map(|(_, why)| anyhow::anyhow!(why)));
            }
            for (h, steps) in plan {
                for s in steps {
                    let r = match s {
                        Step::Meta { .. } => continue,
                        Step::Limits { up, down, peers } => {
                            b.set_torrent_limits(&h, up, down, peers).await
                        }
                        Step::Share(limits) => b.set_share_limits(&h, limits).await,
                    };
                    if let Err(e) = r {
                        errors.push(e);
                        break;
                    }
                }
            }
            let done = total - errors.len();
            let ok = if total == 1 {
                L("Saved", "Сохранено").to_owned()
            } else {
                Lf!("Saved for {done} torrents", "Сохранено для раздач: {done}")
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                cx.notify();
            });
            model.update(cx, |m, cx| {
                m.ask_edit(None, cx);
                report(
                    m,
                    L(
                        "Couldn't save the changes",
                        "Не удалось сохранить изменения",
                    ),
                    total,
                    &errors,
                    Some(ok),
                    cx,
                );
            });
        })
        .detach();
    }

    /// A box in its frame; `placeholder` says what is there now. The placeholder is set only
    /// when it changes: setting it redraws the box, and the box redraws this view.
    fn text_box(
        &mut self,
        s: &Entity<InputState>,
        placeholder: String,
        bad: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        p: &crate::theme::Palette,
    ) -> gpui_kit::Div {
        let id = s.entity_id();
        if self.placeholders.get(&id) != Some(&placeholder) {
            self.placeholders.insert(id, placeholder.clone());
            s.update(cx, |s, cx| s.set_placeholder(placeholder, window, cx));
        }
        let focused = s.focus_handle(cx).is_focused(window);
        input_frame(focused, bad, p).child(
            Input::new(s)
                .appearance(false)
                .bordered(false)
                .h(px(32.))
                .px(px(10.))
                .text_size(theme::fs(13.)),
        )
    }
}

impl EditView {
    /// The box of a speed with the way to the ready-made ones at its end: `i` is 0 for the upload, 1
    /// for the download.
    #[allow(clippy::too_many_arguments)]
    fn with_speeds(
        &mut self,
        i: usize,
        boxed: Div,
        s: &Entity<InputState>,
        agree: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        p: &Palette,
    ) -> AnyElement {
        let id = ["ed-up-speeds", "ed-down-speeds"][i];
        let input = s.clone();
        let button = icon_button(id, theme::svg_icon_inherit("chevron-down", 12.), 24., 32., 6., p.text_2, p.text, p)
            .debug_selector(move || id.into())
            .tooltip(tip(L("Ready-made speeds", "Готовые скорости")))
            .on_click(cx.listener(move |this, _, window, cx| {
                let typed = input.read(cx).value().trim().to_owned();
                // An empty box the torrents do not agree on is none of the choices.
                let now = match typed.parse::<u32>() {
                    Ok(k) => Some(Some(k).filter(|k| *k > 0)),
                    Err(_) => (typed.is_empty() && agree).then_some(None),
                };
                let (model, input) = (this.model.clone(), input.clone());
                let make = move |window: &mut Window, cx: &mut App| {
                    let pick = Rc::new(move |k: Option<u32>, window: &mut Window, cx: &mut App| {
                        // Emptied, a box the torrents do not agree on would leave them as they are.
                        let none = if agree { "" } else { "0" };
                        let text = k.map_or_else(|| none.to_owned(), |k| k.to_string());
                        input.update(cx, |s, cx| s.set_value(text, window, cx));
                    });
                    Some(speed_menu::for_box(&model, now, pick, window, cx))
                };
                SpeedMenu::press_for(this, move |v: &mut Self| &mut v.speeds[i], make, window, cx);
            }));
        let menu = self.speeds[i].draw(id, window, cx);
        let probe = self.speeds[i].probe();
        boxed
            .relative()
            .flex()
            .items_center()
            .child(div().flex_shrink_0().mr(px(6.)).child(button))
            .child(probe)
            .children(menu)
            .into_any_element()
    }
}

/// Takes the changes of name, category and tags out of the plan.
fn take_metas(plan: &mut [(String, Vec<Step>)]) -> Vec<TorrentMeta> {
    let mut metas = Vec::new();
    for (hash, steps) in plan {
        steps.retain(|s| {
            let Step::Meta {
                name,
                category,
                tags,
            } = s
            else {
                return true;
            };
            metas.push(TorrentMeta {
                hash: hash.clone(),
                name: name.clone(),
                category: category.clone(),
                tags: tags.clone(),
            });
            false
        });
    }
    metas
}

fn downloads(targets: &[Torrent]) -> impl Iterator<Item = &Torrent> {
    targets.iter().filter(|t| t.kind == Kind::Intake)
}

fn differ() -> &'static str {
    L("differ", "разные")
}

/// A choice of the ratio in words; `of`: what «как в настройках» comes to now.
fn ratio_words(c: LimitChoice<f32>, of: Option<Option<f32>>) -> String {
    match c {
        LimitChoice::Global => {
            let as_set = L("As in Settings", "Как в настройках");
            match of {
                Some(Some(r)) if r > 0. => format!("{as_set} ({})", ratio(f64::from(r))),
                _ => as_set.to_owned(),
            }
        }
        LimitChoice::Unlimited => L("No limit", "Без предела").to_owned(),
        LimitChoice::Own(r) if r <= 0. => L("Don't seed", "Не раздавать").to_owned(),
        LimitChoice::Own(r) => ratio(f64::from(r)),
    }
}

/// The limits on one line while they are folded, the usual left out: «скорость без предела ·
/// раздавать до 2,0×», «отдача 700 КБ/с · пиры: разные».
fn said(targets: &[Torrent], of: Option<Option<f32>>) -> Vec<String> {
    let mut out = Vec::new();
    let mut say = |what: &str, v: Option<Option<u32>>, show: &dyn Fn(u32) -> String| match v {
        None => out.push(format!("{what} {}", differ())),
        Some(Some(n)) => out.push(format!("{what} {}", show(n))),
        Some(None) => {}
    };
    let kib = |n: u32| speed(u64::from(n) * 1024);
    let some = downloads(targets).next().is_some();
    say(L("upload", "отдача"), shared(targets.iter().map(|t| t.up_limit_kib)), &kib);
    if some {
        let down = shared(downloads(targets).map(|t| t.down_limit_kib));
        say(L("download", "приём"), down, &kib);
    }
    let peers = shared(targets.iter().map(|t| t.peer_limit));
    say(L("peers", "пиры"), peers, &|n| n.to_string());
    if out.is_empty() {
        out.push(L("no speed limits", "скорость без предела").to_owned());
    }
    if some {
        let upto = L("seed to", "раздавать до");
        out.push(match shared(downloads(targets).map(|t| t.share.ratio)) {
            None => Lf!("ratio {limit}", "рейтинг {limit}", limit = differ()),
            Some(LimitChoice::Own(r)) if r <= 0. => L("don't seed", "не раздавать").to_owned(),
            Some(LimitChoice::Own(r)) => format!("{upto} {}", ratio(f64::from(r))),
            Some(LimitChoice::Global) => match of.flatten() {
                Some(r) if r > 0. => format!("{upto} {}", ratio(f64::from(r))),
                _ => L("ratio as in Settings", "рейтинг как в настройках").to_owned(),
            },
            Some(LimitChoice::Unlimited) => {
                L("seed without a limit", "раздавать без предела").to_owned()
            }
        });
    }
    out
}

/// What becomes of a tag as the dialog stands now.
#[derive(Clone, Copy, PartialEq)]
enum Chip {
    /// All have it, or get it.
    All,
    /// So many of them have it.
    Some(usize),
    /// It goes from all.
    Gone,
}

impl EditView {
    /// The torrents' tags and the new ones, then the box for one more.
    fn tag_row(
        &mut self,
        targets: &[Torrent],
        box_: AnyElement,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let now = tags_of(targets);
        let mut chips: Vec<(String, Chip)> = Vec::new();
        for (tag, n) in &now {
            let chip = if self.take.iter().any(|t| same(t, tag)) {
                Chip::Gone
            } else if *n == targets.len() || self.give.iter().any(|t| same(t, tag)) {
                Chip::All
            } else {
                Chip::Some(*n)
            };
            chips.push((tag.clone(), chip));
        }
        for tag in &self.give {
            if !now.iter().any(|(t, _)| same(t, tag)) {
                chips.push((tag.clone(), Chip::All));
            }
        }
        let mut row = div().flex().flex_wrap().items_center().gap(px(6.));
        for (i, (tag, chip)) in chips.into_iter().enumerate() {
            let had = now.iter().any(|(t, _)| same(t, &tag));
            row = row.child(self.chip(i, tag, chip, had, targets.len(), p, cx));
        }
        row.child(box_)
    }

    #[allow(clippy::too_many_arguments)]
    fn chip(
        &self,
        i: usize,
        tag: String,
        chip: Chip,
        had: bool,
        n: usize,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let words = match chip {
            Chip::Some(k) => Some(Lf!("{k} of {n}", "у {k} из {n}")),
            _ => None,
        };
        let (a, b) = (tag.clone(), tag.clone());
        div()
            .flex_shrink_0()
            .max_w_full()
            .h(theme::fs(13.) * 2.)
            .pl(px(10.))
            .pr(px(4.))
            .rounded_full()
            .border_1()
            .border_color(if chip == Chip::All { gpui_kit::transparent_black() } else { p.line_2 })
            .when(chip == Chip::All, |d| d.bg(p.raise_2))
            .row(4.)
            .text_size(theme::fs(13.))
            .text_color(if chip == Chip::All { p.text } else { p.text_2 })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(chip == Chip::Gone, |d| d.line_through().text_color(p.text_3))
                    .child(tag),
            )
            .children(words.map(|w| {
                div().flex_shrink_0().ml(px(2.)).text_size(theme::fs(12.)).text_color(p.text_3).child(w)
            }))
            .when(matches!(chip, Chip::Some(_)), |d| {
                d.child(
                    chip_sign(format!("ed-tag-give-{i}"), "plus", L("Add to all", "Добавить всем"), p)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.give_tag(a.clone());
                            cx.notify();
                        })),
                )
            })
            .child(if chip == Chip::Gone {
                chip_sign(format!("ed-tag-back-{i}"), "undo-2", L("Keep", "Оставить"), p).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.leave_tag(&b);
                        cx.notify();
                    }),
                )
            } else {
                chip_sign(format!("ed-tag-take-{i}"), "x", L("Remove", "Снять"), p).on_click(
                    cx.listener(move |this, _, _, cx| {
                        // A tag nobody had is only not given.
                        if had {
                            this.take_tag(b.clone());
                        } else {
                            this.leave_tag(&b);
                        }
                        cx.notify();
                    }),
                )
            })
    }
}

impl Render for EditView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let (hashes, limits) = (m.editing.clone(), m.edit_limits);
        let targets: Vec<Torrent> = m
            .snap
            .as_deref()
            .map(|s| {
                s.torrents
                    .iter()
                    .filter(|t| hashes.as_ref().is_some_and(|h| h.contains(&t.info_hash)))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let categories: Vec<String> = m
            .snap
            .as_deref()
            .map(|s| {
                s.settings
                    .categories
                    .iter()
                    .map(|c| c.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        let open = hashes.is_some() && !targets.is_empty();
        let opened = self.focus.sync(open, window, cx);
        self.ensure_boxes(window, cx);
        if opened && let Some(b) = &self.boxes {
            // The cursor waits in the box of a new tag, or in the first of the limits it is for.
            let first = if limits { &b.up } else { &b.tag };
            super::focus_later(first.focus_handle(cx), window, cx);
        }
        // A snapshot can remove part of a group during editing. Keep the draft and any
        // in-flight Apply while the remaining targets still belong to this dialog.
        let changed = hashes != self.for_hashes;
        let shrank = changed
            && self.for_hashes.as_ref().is_some_and(|old| {
                hashes
                    .as_ref()
                    .is_some_and(|now| now.len() < old.len() && now.iter().all(|h| old.contains(h)))
            });
        if open && changed {
            self.for_hashes = hashes;
        }
        if open && (opened || (changed && !shrank)) {
            self.start(&targets, limits, window, cx);
        }
        if !open {
            self.menus.close();
        }
        // On its way out it shows the torrents and the values it was editing.
        let Some(((targets, categories), at)) =
            self.shown
                .tick(open.then_some((targets, categories)), window, cx)
        else {
            self.for_hashes = None;
            return div().into_any_element();
        };
        let kind = targets[0].kind;
        let mut p = p;
        (p.k, p.k_ink) = p.accent(kind);
        let intake = targets.iter().any(|t| t.kind == Kind::Intake);
        let n = targets.len();
        let read = self.read(cx);
        let bad = |which: &str| matches!(&read, Err(w) if *w == which);
        let Some(b) = &self.boxes else {
            return div().into_any_element();
        };
        let (b_up, b_down, b_peers, b_seed, b_tag) =
            (b.up.clone(), b.down.clone(), b.peers.clone(), b.seed.clone(), b.tag.clone());

        // The category: what they have now, «разные» only while that is left alone.
        let now = shared(targets.iter().map(|t| t.category.clone()));
        let mut names = categories;
        if let Some(Some(c)) = &now
            && !names.contains(c)
        {
            names.insert(0, c.clone());
        }
        let mut choices: Vec<(CatChoice, String)> = Vec::new();
        if now.is_none() {
            choices.push((CatChoice::Keep, L("Different", "Разные").to_owned()));
        }
        choices.push((CatChoice::None, L("No category", "Без категории").to_owned()));
        choices.extend(names.into_iter().map(|c| (CatChoice::Named(c.clone()), c)));
        let as_now = match &now {
            None => CatChoice::Keep,
            Some(None) => CatChoice::None,
            Some(Some(c)) => CatChoice::Named(c.clone()),
        };
        let picked = if self.category == CatChoice::Keep { &as_now } else { &self.category };
        let chosen = choices.iter().position(|(c, _)| c == picked).unwrap_or(0);
        let labels: Vec<String> = choices.iter().map(|(_, l)| l.clone()).collect();
        let cat_select = select(
            "ed-cat",
            &labels,
            chosen,
            32.,
            &p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(move |this: &mut Self, i, _, cx| {
                let Some((c, _)) = choices.get(i) else { return };
                this.category = if *c == as_now { CatChoice::Keep } else { c.clone() };
                cx.notify();
            }),
            self.menus.open == Some("ed-cat"),
        );

        let tag_box = self
            .text_box(&b_tag, L("add a tag", "добавить метку").to_owned(), false, window, cx, &p)
            .flex_1()
            .min_w(theme::fs(13.) * 11.)
            .into_any_element();
        let tags = self.tag_row(&targets, tag_box, &p, cx);
        let mut body = div()
            .col()
            .child(field(L("Category", "Категория"), div().flex().child(cat_select), &p))
            .child(field(L("Tags", "Метки"), tags, &p));

        let of = shared(
            downloads(&targets).filter(|t| t.share.ratio.is_global()).map(|t| t.ratio_limit),
        );
        body = body.child(
            more_line("ed-more", self.more, &said(&targets, of), &p).on_click(cx.listener(
                |this, _, _, cx| {
                    this.more = !this.more;
                    cx.notify();
                },
            )),
        );
        if self.more {
            // A box keeps room for its placeholder: with bigger text a row of three wraps rather
            // than cutting it mid-word.
            let cell = |label: &str, control: AnyElement| {
                div()
                    .flex_1()
                    .min_w(theme::fs(13.) * 11.5)
                    .child(field(label.to_owned(), control, &p))
            };
            // What an empty box stands for.
            let empty = |agree: bool, none: &str| if agree { none } else { differ() }.to_owned();
            let none = L("no limit", "без предела");
            let agree = [
                shared(targets.iter().map(|t| t.up_limit_kib)).is_some(),
                shared(downloads(&targets).map(|t| t.down_limit_kib)).is_some(),
                shared(targets.iter().map(|t| t.peer_limit)).is_some(),
                shared(downloads(&targets).map(|t| t.share.seed_time_mins)).is_some(),
            ];
            let up = self.text_box(&b_up, empty(agree[0], none), bad("up"), window, cx, &p);
            let up = self.with_speeds(0, up, &b_up, agree[0], window, cx, &p);
            let mut limits = div()
                .flex()
                .flex_wrap()
                .gap_x(px(12.))
                .child(cell(L("Upload, KB/s", "Отдача, КБ/с"), up));
            if intake {
                let ph = empty(agree[1], none);
                let down = self.text_box(&b_down, ph, bad("down"), window, cx, &p);
                let down = self.with_speeds(1, down, &b_down, agree[1], window, cx, &p);
                limits = limits.child(cell(L("Download, KB/s", "Приём, КБ/с"), down));
            }
            let peers = self.text_box(&b_peers, empty(agree[2], none), bad("peers"), window, cx, &p);
            let label = L("Peers at most", "Пиров не больше");
            body = body.child(limits.child(cell(label, peers.into_any_element())));
            if intake {
                let now = shared(downloads(&targets).map(|t| t.share.ratio));
                let mut choices: Vec<Option<LimitChoice<f32>>> = RATIOS.into_iter().map(Some).collect();
                match now {
                    None => choices.insert(0, None),
                    Some(c) if !RATIOS.contains(&c) => choices.insert(1, Some(c)),
                    _ => {}
                }
                let shown = self.ratio.or(now);
                let chosen = choices.iter().position(|c| *c == shown).unwrap_or(0);
                let labels: Vec<String> = choices
                    .iter()
                    .map(|c| c.map_or_else(|| L("Different", "Разные").to_owned(), |c| ratio_words(c, of)))
                    .collect();
                let ratio = select(
                    "ed-ratio",
                    &labels,
                    chosen,
                    32.,
                    &p,
                    window,
                    cx,
                    |this: &mut Self| &mut this.menus,
                    Rc::new(move |this: &mut Self, i, _, cx| {
                        this.ratio = choices.get(i).copied().flatten().filter(|c| Some(*c) != now);
                        cx.notify();
                    }),
                    self.menus.open == Some("ed-ratio"),
                );
                let ph = empty(agree[3], L("as in Settings", "как в настройках"));
                let time = self.text_box(&b_seed, ph, bad("seed"), window, cx, &p);
                body = body.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x(px(12.))
                        .child(cell(L("Seed up to a ratio of", "Раздавать до рейтинга"), ratio))
                        .child(cell(
                            L("Seed at most, minutes", "Раздавать не дольше, минут"),
                            // The time alone can follow Settings: to the speeds and the peers an
                            // empty box and 0 are the same.
                            div()
                                .col()
                                .child(time)
                                .child(
                                    hint(
                                        L(
                                            "Empty: as in Settings. 0: no limit.",
                                            "Пусто: как в настройках. 0: без предела.",
                                        ),
                                        &p,
                                    )
                                    .debug_selector(|| "ed-time-hint".into()),
                                )
                                .into_any_element(),
                        )),
                );
            }
            if read.as_ref().is_err_and(|w| !w.is_empty()) {
                body = body.child(field_err(
                    L("Whole numbers only.", "Здесь нужно целое число."),
                    &p,
                ));
            }
        }
        // The last row keeps the room the header leaves above the first (with the dialog's own
        // 8 px, 20 px) from the footer's line.
        let body = body.pb(px(12.));

        let news = read.as_ref().map(Change::words).unwrap_or_default();
        let can = !news.is_empty() && !self.busy;
        let go_targets = targets.clone();
        let foot = if news.is_empty() {
            String::new()
        } else {
            Lf!("Changes: {news}", "Изменится: {news}", news = news.join(crate::i18n::comma()))
        };
        let footer = vec![
            div()
                .rest()
                .text(12., 16.)
                .text_color(p.text_2)
                .child(foot)
                .into_any_element(),
            btn("ed-cancel", Btn::Ghost, Size::Md, None, L("Cancel", "Отмена"), false, &p)
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .into_any_element(),
            btn(
                "ed-go",
                Btn::Primary,
                Size::Md,
                Some(glyph::CHECK),
                L("Apply", "Применить"),
                !can,
                &p,
            )
            .when(can, |b| {
                b.on_click(cx.listener(move |this, _, _, cx| this.apply(go_targets.clone(), cx)))
            })
            .into_any_element(),
        ];
        let names: Vec<&str> = targets.iter().take(3).map(|t| t.name.as_str()).collect();
        let sub = format!("{}{}", names.join(crate::i18n::comma()), if n > 3 { "…" } else { "" });
        let title = if n == 1 {
            L("Category, tags, limits", "Категория, метки, пределы").to_owned()
        } else {
            let many =
                count(n as u64, ["torrent", "torrents"], ["раздачу", "раздачи", "раздач"]);
            Lf!("Change {many}", "Изменить {many}")
        };
        dialog(
            Frame {
                id: "edit",
                width: super::FORM_W,
                title: title.into(),
                sub: Some(sub.into()),
                body: body.into_any_element(),
                footer: Some(footer),
                at,
                body_scrolls: false,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| {
                if this.menus.close() {
                    cx.notify();
                } else {
                    this.close(window, cx)
                }
            }),
        )
    }
}
