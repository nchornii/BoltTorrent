//! The Options tab: what is changed about one torrent, by use. The category, the tags and the name;
//! the speed; what happens after the download; its order; where the files are.
//!
//! Everything saves by itself (December 2026): a choice at once, a box on Enter or when it is
//! left, by going to another torrent too, and a tick says so. Esc puts back what was there. Only
//! what moves the files, or takes the torrent off the list (`share.rs`), waits for a word.

use std::{path::PathBuf, rc::Rc, time::Duration};

use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, App, AsyncApp, Context, Div, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, LimitChoice, StateName, TmmChange, Torrent},
    format::bytes,
    i18n::{L, Lf},
    theme::{self, KeyStop as _, Words as _, Palette, glyph},
    views::speed_menu,
};

use super::{
    DetailsView, OnPick, Popup,
    panel::{label_w, rows, sec, text_scale},
    share::Which,
    ui::{self, Variant, button},
};

/// "" and 0 mean "no limit", as in "Category, tags, limits"; what is no number, or below zero, is
/// invalid.
pub fn num(s: &str) -> Result<Option<u32>, ()> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    match s.parse::<f64>() {
        Ok(0.) => Ok(None),
        // Less than a half is still a limit: the smallest there is, not "none".
        Ok(n) if n.is_finite() && n > 0. => {
            Ok(Some(n.round().clamp(1., u32::MAX as f64) as u32))
        }
        _ => Err(()),
    }
}

/// Tags as typed: comma separated, blanks and repeats dropped (as the engine keeps them).
pub fn tag_list(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in s.split(',').map(str::trim).filter(|x| !x.is_empty()) {
        if !out.iter().any(|t| t == tag) {
            out.push(tag.to_owned());
        }
    }
    out
}

/// What the boxes of Options say for a torrent as it is now.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Filled {
    pub name: String,
    pub tags: String,
    pub up: String,
    pub down: String,
    pub peers: String,
    pub seed_time: String,
    pub ratio: String,
    pub idle: String,
}

impl Filled {
    pub fn of(t: &Torrent) -> Self {
        let num = |n: Option<u32>| n.map(|v| v.to_string()).unwrap_or_default();
        Self {
            name: t.display_name.clone().unwrap_or_default(),
            tags: t.tags.join(", "),
            up: num(t.up_limit_kib),
            down: num(t.down_limit_kib),
            peers: num(t.peer_limit),
            seed_time: match t.share.seed_time_mins {
                LimitChoice::Own(m) => m.to_string(),
                _ => String::new(),
            },
            ratio: match t.share.ratio {
                LimitChoice::Own(r) => super::share::ratio_digits(r),
                _ => String::new(),
            },
            idle: match t.share.inactive_mins {
                LimitChoice::Own(m) => m.to_string(),
                _ => String::new(),
            },
        }
    }
}

/// Whether two texts of a box mean the same.
pub(super) fn same_text(a: &str, b: &str) -> bool {
    a.trim() == b.trim()
}

pub(super) fn same_tags(a: &str, b: &str) -> bool {
    tag_list(a) == tag_list(b)
}

pub(super) fn same_num(a: &str, b: &str) -> bool {
    a.trim() == b.trim() || matches!((num(a), num(b)), (Ok(a), Ok(b)) if a == b)
}

/// What a box or a select of Options changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Category,
    Tags,
    Name,
    Down,
    Up,
    Peers,
}

/// The boxes among them.
pub(super) const BOXES: [Field; 5] =
    [Field::Name, Field::Tags, Field::Down, Field::Up, Field::Peers];

/// The name in the list, the category and the tags, which the engine takes together.
type Meta = (Option<String>, Option<String>, Vec<String>);
/// Download and upload in KiB/s and peers, which it takes together too.
type Limits = (Option<u32>, Option<u32>, Option<u32>);

/// A change that would move the files, waiting for a word.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Category(Option<String>),
    /// Automatic management switched on.
    Auto,
}

/// What is under way in Options, for the torrent shown.
#[derive(Default)]
pub(super) struct Edit {
    ask: Option<Ask>,
    /// Sent to the engine and not in its snapshot yet: the next change builds on them, or it
    /// would put back what the one before it changed.
    meta: Option<Meta>,
    limits: Option<Limits>,
    /// What was saved last: its tick stands for a moment.
    saved: Option<Field>,
    /// How many changes were sent.
    turn: usize,
}

impl Edit {
    /// For another torrent; a change of the last one that is still on its way is not taken for
    /// one of the new.
    pub(super) fn begin(&mut self) {
        *self = Self { turn: self.turn + 1, ..Self::default() };
    }
}

fn meta_of(t: &Torrent) -> Meta {
    (t.display_name.clone(), t.category.clone(), t.tags.clone())
}

fn limits_of(t: &Torrent) -> Limits {
    (t.down_limit_kib, t.up_limit_kib, t.peer_limit)
}

/// The folder of `category` for a download that follows it; None: its files stay where they are.
fn follows_to(
    t: &Torrent,
    category: Option<&str>,
    s: &crate::api::EngineSettings,
) -> Option<PathBuf> {
    // In the folder for unfinished files it moves only once it is finished.
    if t.kind == Kind::Air || t.folder_by_hand || !t.finished && t.final_folder.is_some() {
        return None;
    }
    let own: Vec<_> = s.categories.iter().map(crate::api::Category::to_core).collect();
    let save = s.adding.save_path.as_deref();
    let base = match category {
        Some(c) => bolttorrent_core::adding::category_folder(&own, c, save)?,
        None => save?.to_owned(),
    };
    let to = t.root.as_ref().map_or_else(|| base.clone(), |root| base.join(root));
    let same = |a: &str, b: &str| {
        a.trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.trim_end_matches(['\\', '/']))
    };
    (!same(&to.to_string_lossy(), &t.folder)).then_some(base)
}

/// A switch beside its words; the whole row takes the press.
#[allow(clippy::too_many_arguments)]
pub(super) fn switch_row(
    id: &'static str,
    on: bool,
    title: &str,
    text: &str,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .py(px(8.))
        .border_b_1()
        .border_color(p.line)
        .row(12.)
        .cursor_pointer()
        .key_stop()
        .child(
            div()
                .rest()
                .col()
                .gap(px(1.))
                .child(
                    div()
                        .text(12.5, 17.)
                        .text_color(p.text)
                        .child(title.to_owned()),
                )
                .child(small(text, p)),
        )
        .child(crate::views::settings::ui::switch_at(id, on, p, window, cx))
}

/// A quiet line under a control.
fn small(text: &str, p: &Palette) -> Div {
    div()
        .text(12., 16.)
        .text_color(p.text_3)
        .child(text.to_owned())
}

fn row() -> Div {
    div().py(px(4.)).min_h(px(40.)).row(12.)
}

/// «Saved», for a moment.
fn tick(p: &Palette) -> Div {
    div()
        .debug_selector(|| "to-saved".into())
        .flex_shrink_0()
        .row(4.)
        .whitespace_nowrap()
        .text_size(theme::fs(11.5))
        .text_color(p.text_3)
        .child(theme::svg_icon("check", 12., p.green))
        .child(L("saved", "сохранено"))
}

impl DetailsView {
    /// The torrent the boxes were filled for, as it is now.
    pub(super) fn boxes_torrent(&self, cx: &Context<Self>) -> Option<Torrent> {
        let hash = self.hash.as_deref()?;
        let ours = self.inputs_for.as_ref().is_some_and(|(h, _)| h == hash);
        ours.then(|| self.model.read(cx).torrent(hash).cloned())?
    }

    fn box_of(&self, f: Field) -> Option<&Entity<InputState>> {
        let i = self.inputs.as_ref()?;
        Some(match f {
            Field::Name => &i.name,
            Field::Tags => &i.tags,
            Field::Down => &i.down,
            Field::Up => &i.up,
            Field::Peers => &i.peers,
            Field::Category => return None,
        })
    }

    /// What the box says and what it was filled with, when they are not the same.
    fn typed(&self, f: Field, cx: &App) -> Option<String> {
        let text = self.box_of(f)?.read(cx).value().to_string();
        let b = &self.filled;
        let same = match f {
            Field::Name => same_text(&text, &b.name),
            Field::Tags => same_tags(&text, &b.tags),
            Field::Down => same_num(&text, &b.down),
            Field::Up => same_num(&text, &b.up),
            Field::Peers => same_num(&text, &b.peers),
            Field::Category => true,
        };
        (!same).then_some(text)
    }

    /// Saves a box as it is typed, if it says something new and it is valid.
    pub(super) fn save_box(&mut self, t: &Torrent, f: Field, cx: &mut Context<Self>) {
        let Some(text) = self.typed(f, cx) else { return };
        match f {
            Field::Name | Field::Tags => {
                let mut m = self.edit.meta.clone().unwrap_or_else(|| meta_of(t));
                if f == Field::Name {
                    // The engine keeps no name of its own for the torrent's.
                    let own = |n: &String| !n.is_empty() && *n != t.original_name;
                    m.0 = Some(text.trim().to_owned()).filter(own);
                } else {
                    m.2 = tag_list(&text);
                }
                self.send_meta(t, m, f, cx);
            }
            Field::Down | Field::Up | Field::Peers => {
                let Ok(v) = num(&text) else { return };
                let mut l = self.edit.limits.unwrap_or_else(|| limits_of(t));
                *match f {
                    Field::Down => &mut l.0,
                    Field::Up => &mut l.1,
                    _ => &mut l.2,
                } = v;
                self.send_limits(t, l, f, cx);
            }
            Field::Category => {}
        }
    }

    /// What was typed and not saved yet is saved: the box is left by going to another torrent,
    /// another tab or away.
    pub(super) fn save_boxes(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.boxes_torrent(cx) else { return };
        for f in BOXES {
            self.save_box(&t, f, cx);
        }
        for w in [Which::Ratio, Which::Time, Which::Idle] {
            self.save_own_limit(&t, w, cx);
        }
    }

    /// A box of Options lost the focus. Not when only the window went to the back.
    pub(super) fn left_box(&mut self, f: Field, window: &Window, cx: &mut Context<Self>) {
        if window.is_window_active()
            && let Some(t) = self.boxes_torrent(cx)
        {
            self.save_box(&t, f, cx);
        }
    }

    fn send_meta(&mut self, t: &Torrent, m: Meta, f: Field, cx: &mut Context<Self>) {
        if m == self.edit.meta.clone().unwrap_or_else(|| meta_of(t)) {
            return;
        }
        self.edit.meta = Some(m.clone());
        let h = t.info_hash.clone();
        let task = self.call(
            L("Couldn't save the change", "Не удалось сохранить изменение"),
            move |b| b.set_torrent_meta(&h, m.0, m.1, m.2),
            cx,
        );
        self.when_saved(t, f, task, cx);
    }

    fn send_limits(&mut self, t: &Torrent, l: Limits, f: Field, cx: &mut Context<Self>) {
        if l == self.edit.limits.unwrap_or_else(|| limits_of(t)) {
            return;
        }
        self.edit.limits = Some(l);
        let h = t.info_hash.clone();
        let task = self.call(
            L("Couldn't set the limits", "Не удалось задать пределы"),
            move |b| b.set_torrent_limits(&h, l.1, l.0, l.2),
            cx,
        );
        self.when_saved(t, f, task, cx);
    }

    /// The tick of `f` once the engine has it; a refusal (its toast says why) forgets what was
    /// sent, so the next change builds on what is there.
    fn when_saved(
        &mut self,
        t: &Torrent,
        f: Field,
        task: gpui_kit::Task<Option<()>>,
        cx: &mut Context<Self>,
    ) {
        let hash = t.info_hash.clone();
        self.edit.turn += 1;
        let turn = self.edit.turn;
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let done = task.await.is_some();
            let ours = this.update(cx, |this, cx| {
                let ours = this.hash.as_deref() == Some(hash.as_str());
                if ours {
                    this.edit.saved = done.then_some(f);
                    if !done {
                        (this.edit.meta, this.edit.limits) = (None, None);
                    }
                    cx.notify();
                }
                ours && done
            });
            if !ours.unwrap_or(false) {
                return;
            }
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let _ = this.update(cx, |this, cx| {
                if this.edit.turn == turn {
                    this.edit.saved = None;
                    // The list has it by now, in the engine's own words if they differ.
                    (this.edit.meta, this.edit.limits) = (None, None);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The category picked: saved at once, unless the files would move after it.
    fn pick_category(&mut self, to: Option<String>, cx: &mut Context<Self>) {
        let Some(t) = self.boxes_torrent(cx) else { return };
        self.edit.ask = None;
        if t.auto_tmm && self.would_move(&t, to.as_deref(), cx).is_some() {
            self.edit.ask = Some(Ask::Category(to));
            cx.notify();
            return;
        }
        self.save_category(&t, to, cx);
    }

    fn save_category(&mut self, t: &Torrent, to: Option<String>, cx: &mut Context<Self>) {
        let mut m = self.edit.meta.clone().unwrap_or_else(|| meta_of(t));
        m.1 = to;
        self.send_meta(t, m, Field::Category, cx);
    }

    /// Where the files of `t` would go if it followed `category`, by the settings as they are.
    fn would_move(&self, t: &Torrent, category: Option<&str>, cx: &App) -> Option<PathBuf> {
        let s = &self.model.read(cx).snap.as_deref()?.settings;
        // Settings may say to leave them, and automatic management goes off instead.
        if t.auto_tmm && s.adding.on_category_change != TmmChange::Relocate {
            return None;
        }
        follows_to(t, category, s)
    }

    fn set_auto(&mut self, t: &Torrent, on: bool, cx: &mut Context<Self>) {
        let h = t.info_hash.clone();
        self.fire(
            L(
                "Couldn't switch automatic management",
                "Не удалось переключить автоуправление",
            ),
            move |b| b.set_auto_tmm(&h, on),
            cx,
        );
    }

    /// «Файлы переедут в …»: under what was chosen, until «Перенести» or «Отмена».
    fn ask_line(&self, t: &Torrent, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let ask = self.edit.ask.clone()?;
        let category = match &ask {
            Ask::Category(c) => c.clone(),
            Ask::Auto => t.category.clone(),
        };
        let to = self.would_move(t, category.as_deref(), cx)?.display().to_string();
        let size = bytes(t.progress_bytes);
        let yes = button("to-move-yes", Variant::Primary, true, None, L("Move", "Перенести"), false, p)
            .debug_selector(|| "to-move-yes".into())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit.ask = None;
                let Some(t) = this.boxes_torrent(cx) else { return };
                match ask.clone() {
                    Ask::Category(c) => this.save_category(&t, c, cx),
                    Ask::Auto => this.set_auto(&t, true, cx),
                }
                cx.notify();
            }));
        let no = button("to-move-no", Variant::Ghost, true, None, L("Cancel", "Отмена"), false, p)
            .debug_selector(|| "to-move-no".into())
            .on_click(cx.listener(|this, _, _, cx| {
                this.edit.ask = None;
                cx.notify();
            }));
        Some(
            div()
                .debug_selector(|| "to-move-ask".into())
                .pb(px(8.))
                .col()
                .gap(px(8.))
                .child(small(
                    &Lf!("The files will move to {to} ({size}).", "Файлы переедут в {to} ({size})."),
                    p,
                )
                .text_color(p.text))
                .child(div().flex().gap(px(8.)).child(yes).child(no)),
        )
    }

    pub(super) fn render_options(
        &mut self,
        t: &Torrent,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.inputs.is_none() {
            return div().into_any_element();
        }
        // The snapshot has what was sent.
        if self.edit.meta.as_ref() == Some(&meta_of(t)) {
            self.edit.meta = None;
        }
        if self.edit.limits == Some(limits_of(t)) {
            self.edit.limits = None;
        }
        if t.direct.is_some() {
            // A file from a link (issue #46) has a name and a category, and no limits of its own.
            return div()
                .px(px(16.))
                .pt(px(14.))
                .pb(px(20.))
                .max_w(px(600.))
                .child(self.name_and_category(t, window, p, cx))
                .into_any_element();
        }
        let downloading = t.kind == Kind::Intake && !t.finished;
        let mut body = div()
            .px(px(16.))
            .pt(px(14.))
            .pb(px(20.))
            .max_w(px(600.))
            .col()
            .child(self.name_and_category(t, window, p, cx))
            .child(self.speed_options(t, downloading, window, p, cx))
            .child(self.render_share(t, window, p, cx));
        body = body.children(self.order_options(t, downloading, window, p, cx));
        body.child(self.file_options(t, window, p, cx)).into_any_element()
    }

    /// A box of text under its name: label, the box and the tick over its end.
    fn text_row(
        &self,
        f: Field,
        label: &str,
        control: AnyElement,
        tight: bool,
        p: &Palette,
    ) -> Div {
        let label = div()
            .flex_shrink_0()
            .text_size(theme::fs(12.5))
            .text_color(p.text_2)
            .child(label.to_owned());
        // Over the end of the box: a select keeps its arrow in sight.
        let at = if f == Field::Category { 30. } else { 8. };
        let saved = (self.edit.saved == Some(f)).then(|| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(px(at))
                .flex()
                .items_center()
                .child(tick(p).pl(px(6.)).bg(p.raise_2))
        });
        let boxed = div().relative().rest().child(control).children(saved);
        if tight {
            div().py(px(4.)).col().gap(px(4.)).child(label).child(boxed)
        } else {
            row().child(label.w(px(self.option_label()))).child(boxed)
        }
    }

    fn option_label(&self) -> f32 {
        if self.room.is_some() { label_w() } else { 150. * text_scale() }
    }

    fn name_and_category(
        &mut self,
        t: &Torrent,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let tight = self.tight();
        // The engine's list, and the torrent's own if it is not in it.
        let shown = match &self.edit.ask {
            Some(Ask::Category(c)) => c.clone(),
            _ => self.edit.meta.as_ref().map_or_else(|| t.category.clone(), |m| m.1.clone()),
        };
        let mut cats: Vec<String> = self.model.read(cx).snap.as_deref().map_or_else(Vec::new, |s| {
            s.settings.categories.iter().map(|c| c.name.clone()).collect()
        });
        if let Some(own) = shown.as_ref().filter(|c| !cats.contains(c)) {
            cats.push(own.clone());
        }
        let none = L("No category", "Без категории");
        let mut choices = vec![(none.to_owned(), shown.is_none())];
        choices.extend(cats.iter().map(|c| (c.clone(), Some(c) == shown.as_ref())));
        let pick: OnPick = Rc::new(move |this: &mut Self, i: usize, cx: &mut Context<Self>| {
            this.pick_category(i.checked_sub(1).and_then(|i| cats.get(i).cloned()), cx);
        });
        let width = match self.room {
            Some(r) if tight => r,
            Some(r) => r - self.option_label() - 12.,
            None => 260.,
        };
        let select = self.select_with_popup(
            "to-cat",
            shown.as_deref().unwrap_or(none),
            false,
            false,
            width,
            Popup::Category,
            choices,
            pick,
            window,
            p,
            cx,
        );
        let asks = matches!(self.edit.ask, Some(Ask::Category(_)));
        let mut items = vec![
            div()
                .border_b_1()
                .border_color(p.line)
                .child(self.text_row(Field::Category, L("Category", "Категория"), select, tight, p))
                .children(asks.then(|| self.ask_line(t, p, cx)).flatten())
                .into_any_element(),
        ];
        for (f, label) in [
            (Field::Tags, L("Tags", "Метки")),
            // The files keep theirs: the word says whose name it is.
            (Field::Name, L("Name in list", "Имя в списке")),
        ] {
            let Some(s) = self.box_of(f) else { continue };
            let focused = s.read(cx).focus_handle(cx).is_focused(window);
            let boxed = ui::input(s, focused, p).into_any_element();
            items.push(
                div()
                    .border_b_1()
                    .border_color(p.line)
                    .child(self.text_row(f, label, boxed, tight, p))
                    .into_any_element(),
            );
        }
        sec(L("Category and name", "Категория и название"), None, 0., p).child(rows(items, p))
    }

    /// Its own limits: small boxes with their unit. The download's is for a download only.
    fn speed_options(
        &self,
        t: &Torrent,
        downloading: bool,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let unit = L("KB/s", "КБ/с");
        let mut items = Vec::new();
        for (f, label, unit) in [
            (Field::Down, L("Download up to", "Приём до"), unit),
            (Field::Up, L("Upload up to", "Отдача до"), unit),
            (Field::Peers, L("Peers up to", "Пиров до"), ""),
        ] {
            if f == Field::Down && !downloading {
                continue;
            }
            let Some(s) = self.box_of(f) else { continue };
            let focused = s.read(cx).focus_handle(cx).is_focused(window);
            let bad = num(&s.read(cx).value()).is_err();
            let line = row()
                .child(
                    div()
                        .rest()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .text_size(theme::fs(12.5))
                        .text_color(p.text_2)
                        .child(label)
                        .children((self.edit.saved == Some(f)).then(|| tick(p))),
                )
                .child(div().w(px(76.)).flex_shrink_0().child(ui::input(s, focused, p)))
                .child(
                    div()
                        .w(px(30. * text_scale()))
                        .ml(px(-6.))
                        .flex_shrink_0()
                        .text_size(theme::fs(12.))
                        .text_color(p.text_3)
                        .child(unit),
                );
            items.push(
                div()
                    .border_b_1()
                    .border_color(p.line)
                    .child(line)
                    .children(bad.then(|| {
                        small(
                            L(
                                "A whole number, or empty for no limit.",
                                "Целое число или пусто, если предела нет.",
                            ),
                            p,
                        )
                        .debug_selector(|| "to-bad".into())
                        .text_color(p.red)
                        .pb(px(6.))
                    }))
                    .into_any_element(),
            );
        }
        sec(L("Speed", "Скорость"), None, 20., p)
            .child(rows(items, p))
            .children(self.other_limits(t, cx).map(|s| small(&s, p)))
    }

    /// The limits that hold it besides its own: its category's while it has none, and the one of
    /// all torrents together.
    fn other_limits(&self, t: &Torrent, cx: &App) -> Option<String> {
        let s = &self.model.read(cx).snap.as_deref()?.settings;
        let arrows = |down: Option<u32>, up: Option<u32>| {
            let of = |sign: &str, k: Option<u32>| {
                k.map(|k| format!("{sign}\u{a0}{}", speed_menu::kib(k)))
            };
            let all: Vec<String> = [of("↓", down), of("↑", up)].into_iter().flatten().collect();
            (!all.is_empty()).then(|| all.join(crate::i18n::comma()))
        };
        let category = t.category.as_ref().and_then(|n| s.categories.iter().find(|c| c.name == *n));
        let of_category = category.and_then(|c| {
            let own = arrows(
                c.rules.down_limit_kib.filter(|_| t.down_limit_kib.is_none()),
                c.rules.up_limit_kib.filter(|_| t.up_limit_kib.is_none()),
            )?;
            Some(Lf!(
                "While a box is empty, the category “{name}” limits it: {own}.",
                "Пока поле пустое, действует предел категории «{name}»: {own}.",
                name = c.name,
            ))
        });
        let (up, down) = s.limits_now();
        let of_all = arrows(down, up).map(|limits| {
            Lf!(
                "All torrents together are limited too: {limits}.",
                "Общий предел на все раздачи тоже действует: {limits}.",
            )
        });
        let said: Vec<String> = [of_category, of_all].into_iter().flatten().collect();
        (!said.is_empty()).then(|| said.join(" "))
    }

    /// The order of the pieces while it downloads, and its place before the queue where a queue
    /// may hold it.
    fn order_options(
        &self,
        t: &Torrent,
        downloading: bool,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if t.kind == Kind::Air {
            return None;
        }
        let mut items: Vec<AnyElement> = Vec::new();
        let queued = self.model.read(cx).snap.as_deref().is_some_and(|s| {
            s.settings.max_active_seeds.is_some() || s.settings.share.max_active_torrents.is_some()
        });
        if downloading || t.forced || queued {
            let (h, on) = (t.info_hash.clone(), t.forced);
            items.push(
                switch_row(
                    "to-force",
                    on,
                    L("Force start", "Запускать вне очереди"),
                    L("Runs even when the queue is full.", "Работает, даже если очередь занята."),
                    p,
                    window,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(
                        L(
                            "Couldn't change forced start",
                            "Не удалось изменить принудительный запуск",
                        ),
                        move |b| b.set_forced(&h, !on),
                        cx,
                    );
                }))
                .into_any_element(),
            );
        }
        if downloading {
            let what = L("Couldn't change the download order", "Не удалось сменить порядок загрузки");
            let (h, on) = (t.info_hash.clone(), t.sequential);
            items.push(
                switch_row(
                    "to-seq",
                    on,
                    crate::views::list::menu::sequential_label(),
                    L("You can watch while it downloads.", "Можно смотреть, пока качается."),
                    p,
                    window,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(what, move |b| b.set_sequential(&h, !on), cx);
                }))
                .into_any_element(),
            );
            let (h, on) = (t.info_hash.clone(), t.first_last_pieces);
            items.push(
                switch_row(
                    "to-ends",
                    on,
                    crate::views::list::menu::first_last_label(),
                    L("A player opens the file sooner.", "Плеер откроет файл раньше."),
                    p,
                    window,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(what, move |b| b.set_first_last_pieces(&h, !on), cx);
                }))
                .into_any_element(),
            );
        }
        let title = if downloading {
            L("Download order", "Порядок загрузки")
        } else {
            L("Queue", "Очередь")
        };
        (!items.is_empty()).then(|| sec(title, None, 20., p).child(rows(items, p)))
    }

    /// Where the files are: another folder for them, the name of the only one, and whether they
    /// follow the category.
    fn file_options(
        &mut self,
        t: &Torrent,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let intake = t.kind == Kind::Intake;
        let mut col = sec(L("Files on the disk", "Файлы на диске"), None, 20., p);
        if !intake {
            // Air seeds where its files are: it is pointed at another folder, never moved.
            return col
                .child(folder_box(&t.folder, p).pr(px(12.)))
                .child(self.use_folder_line(t, p, cx));
        }
        let moving = self.moving;
        let mut mv = button(
            "to-move",
            Variant::Ghost,
            true,
            Some(glyph::MOVE),
            if moving { L("Moving…", "Переносим…") } else { L("Move…", "Перенести…") },
            moving,
            p,
        );
        if !moving {
            let h = t.info_hash.clone();
            mv = mv.on_click(cx.listener(move |this, _, _, cx| this.move_files(h.clone(), cx)));
        }
        col = col.child(folder_box(&t.folder, p).child(mv)).child(self.use_folder_line(t, p, cx));
        // A one-file download has no Files tab in Tablo's panel: its file is renamed here.
        if let Some([file]) = self.files.as_deref() {
            let path = file.path.clone();
            let line = match self.rename_field(&path, window, p, cx) {
                Some(field) => field,
                None => div()
                    .row(8.)
                    .py(px(2.))
                    .pl(px(12.))
                    .pr(px(4.))
                    .rounded(theme::r(7.))
                    .bg(p.raise_2)
                    .text_size(theme::fs(12.))
                    .child(
                        div()
                            .rest()
                            .truncate()
                            .child(path.join(std::path::MAIN_SEPARATOR_STR)),
                    )
                    .child(self.rename_button("to-rename", path, false, p, cx))
                    .into_any_element(),
            };
            col = col.child(small(super::rename::file_name_label(), p)).child(line);
        }
        if let Some(to) = &t.final_folder {
            // Kept in the folder for incomplete downloads until it is complete.
            col = col.child(small(
                &Lf!("When it is complete, it moves to {to}", "Когда загрузится, переедет в {to}"),
                p,
            ));
        }
        // qBittorrent's Automatic Torrent Management, one download at a time. A folder chosen by
        // hand is never moved by a category, so it has none (the engine refuses).
        if !t.folder_by_hand {
            let on = t.auto_tmm;
            let asks = self.edit.ask == Some(Ask::Auto);
            col = col
                .child(
                    switch_row(
                        "to-tmm",
                        on || asks,
                        L("Automatic management", "Автоуправление"),
                        L(
                            "The folder follows the category, and the files move after it.",
                            "Папка следует за категорией, файлы переезжают за ней.",
                        ),
                        p,
                        window,
                        cx,
                    )
                    .border_t_1()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(t) = this.boxes_torrent(cx) else { return };
                        if this.edit.ask.take() == Some(Ask::Auto) {
                            cx.notify();
                        } else if !on && this.would_move(&t, t.category.as_deref(), cx).is_some() {
                            this.edit.ask = Some(Ask::Auto);
                            // The question comes under the last row of the page: into sight.
                            this.scroll.scroll_to_bottom();
                            cx.notify();
                        } else {
                            this.set_auto(&t, !on, cx);
                        }
                    })),
                )
                .children(asks.then(|| self.ask_line(t, p, cx)).flatten());
        }
        col
    }

    /// "Use existing folder…" under the folder's line (issue #14); its hint says what it does.
    fn use_folder_line(&self, t: &Torrent, p: &Palette, cx: &mut Context<Self>) -> Div {
        use crate::views::dialogs::use_folder;
        let busy = self.moving || t.state == StateName::Checking;
        let mut b = button(
            "to-use-folder",
            Variant::Ghost,
            true,
            Some(glyph::FOLDER_OPEN),
            use_folder::label(),
            busy,
            p,
        )
        .debug_selector(|| "to-use-folder".into())
        .tooltip(ui::tip(L(
            "Choose a folder that already has the files. They are checked there; nothing is moved.",
            "Если файлы уже лежат в\u{a0}другой папке, укажите её: BoltTorrent проверит их там и\u{a0}ничего не\u{a0}перенесёт.",
        )));
        if !busy {
            let h = t.info_hash.clone();
            b = b.on_click(cx.listener(move |this, _, _, cx| {
                use_folder::use_folder_dialog(this.model.clone(), vec![h.clone()], cx);
            }));
        }
        div().col().items_start().gap(px(6.)).child(b).when(t.folder_by_hand, |d| {
            d.child(small(
                L(
                    "This folder was chosen by hand: neither the folder for completed downloads nor a category moves its files.",
                    "Эту папку указали вручную: ни папка для завершённых, ни категория её файлы не переносят.",
                ),
                p,
            ))
        })
    }

    /// Asks for a folder and moves the files there.
    pub(super) fn move_files(&mut self, hash: String, cx: &mut Context<Self>) {
        crate::views::dialogs::move_storage_dialog(
            self.model.clone(),
            hash,
            |this, busy, cx| {
                this.moving = busy;
                cx.notify();
            },
            cx,
        );
    }
}

/// The folder's line: its path, cut short with the whole in a tooltip.
fn folder_box(folder: &str, p: &Palette) -> Div {
    div()
        .row(8.)
        .py(px(6.))
        .pl(px(12.))
        .pr(px(4.))
        .rounded(crate::theme::r(7.))
        .bg(p.raise_2)
        .text_size(crate::theme::fs(12.))
        .child(
            div()
                .id("to-folder")
                .rest()
                .truncate()
                .child(folder.to_owned())
                .tooltip(ui::tip(folder.to_owned())),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_means_no_limit_and_bad_numbers_are_rejected() {
        assert_eq!(num(""), Ok(None));
        assert_eq!(num("  "), Ok(None));
        assert_eq!(num("0"), Ok(None), "as the dialog of the same limits takes it");
        assert_eq!(num("-5"), Err(()));
        assert_eq!(num("abc"), Err(()));
        assert_eq!(num("12.6"), Ok(Some(13)));
        assert_eq!(num("0.4"), Ok(Some(1)), "a limit, not its absence");
        assert_eq!(num(" 500 "), Ok(Some(500)));
    }

    #[test]
    fn tags_split_on_commas() {
        assert_eq!(tag_list(" linux, iso ,, "), vec!["linux", "iso"]);
        assert!(tag_list("").is_empty());
        assert_eq!(tag_list("iso, linux, iso"), vec!["iso", "linux"]);
        assert!(same_tags("iso,linux,", "iso, linux") && !same_tags("iso", "linux"));
        assert!(same_num(" 13", "12.6") && same_num("", " ") && !same_num("x", "1"));
    }
}
