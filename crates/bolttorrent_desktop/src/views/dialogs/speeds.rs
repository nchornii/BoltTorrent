//! The speeds the menus offer (issue #60). «Edit speeds…» shows the three lists there are, the
//! download's, the upload's and that of one torrent, as chips: a press on a speed changes it, its
//! cross takes it off, the box at the end adds one, and the list sorts itself. «Other…» is a box for
//! one speed that no list keeps.

use std::rc::Rc;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Div, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::SpeedLists,
    i18n::{L, Lf, count},
    model::{AppModel, SpeedAsk, SpeedList},
    theme::{self, KeyStop as _, Palette, Words as _, glyph},
    views::{
        dialogs::{
            Btn, DialogFocus, Frame, LIST_W, QUESTION_W, Shown, Size, btn, chip_sign, dialog, field,
            field_err, hint, input_frame,
        },
        speed_menu::{kib, typed},
        tip::tip,
    },
};

/// Which box an error is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Once,
    Add(SpeedList),
    Change,
}

/// A text that is no speed: the box it is in, and what is wrong with it.
struct Wrong {
    at: Place,
    text: String,
    why: String,
}

/// A speed of a list turned into a box.
struct Changing {
    list: SpeedList,
    was: u32,
    input: Entity<InputState>,
    _sub: Subscription,
}

struct Boxes {
    once: Entity<InputState>,
    add: [Entity<InputState>; 3],
}

pub struct SpeedsView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<(SpeedAsk, Option<SharedString>)>,
    /// What it was opened for: another question starts afresh.
    asked: Option<SpeedAsk>,
    boxes: Option<Boxes>,
    _subs: Vec<Subscription>,
    /// The lists as they are being edited.
    lists: SpeedLists,
    changing: Option<Changing>,
    error: Option<Wrong>,
}

fn of(lists: &mut SpeedLists, list: SpeedList) -> &mut Vec<u32> {
    match list {
        SpeedList::Down => &mut lists.down,
        SpeedList::Up => &mut lists.up,
        SpeedList::Torrent => &mut lists.torrent,
    }
}

/// Puts a speed in its place among the others; one that is there already stays single.
fn put(list: &mut Vec<u32>, k: u32) {
    list.push(k);
    list.sort_unstable();
    list.dedup();
}

fn title(list: SpeedList) -> &'static str {
    match list {
        SpeedList::Down => L("Download", "Приём"),
        SpeedList::Up => L("Upload", "Отдача"),
        SpeedList::Torrent => L("Limits of one torrent", "Пределы одной раздачи"),
    }
}

impl SpeedsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            asked: None,
            boxes: None,
            _subs: Vec::new(),
            lists: SpeedLists::default(),
            changing: None,
            error: None,
        }
    }

    fn ensure_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.boxes.is_some() {
            return;
        }
        let mut make = |place: Place, cx: &mut Context<Self>| {
            let s = cx.new(|cx| InputState::new(window, cx));
            self._subs.push(cx.subscribe_in(&s, window, move |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => this.changed(place, cx),
                InputEvent::PressEnter { .. } => match place {
                    Place::Add(list) if !this.typed_in(place, cx).is_empty() => {
                        this.take_added(list, window, cx);
                        cx.notify();
                    }
                    Place::Once => this.set(cx),
                    _ => this.save(window, cx),
                },
                _ => {}
            }));
            s
        };
        self.boxes = Some(Boxes {
            once: make(Place::Once, cx),
            add: SpeedList::ALL.map(|list| make(Place::Add(list), cx)),
        });
    }

    /// Another text in a box: what was wrong with the old one is not of it. (Enter tells of a change
    /// without one.)
    fn changed(&mut self, place: Place, cx: &mut Context<Self>) {
        let text = self.typed_in(place, cx);
        if self.error.as_ref().is_some_and(|e| e.at == place && e.text != text) {
            self.error = None;
        }
        cx.notify();
    }

    fn box_of(&self, place: Place) -> Option<&Entity<InputState>> {
        match place {
            Place::Once => self.boxes.as_ref().map(|b| &b.once),
            Place::Add(list) => self.boxes.as_ref().map(|b| &b.add[list as usize]),
            Place::Change => self.changing.as_ref().map(|c| &c.input),
        }
    }

    fn typed_in(&self, place: Place, cx: &gpui_kit::App) -> String {
        self.box_of(place).map(|s| s.read(cx).value().trim().to_owned()).unwrap_or_default()
    }

    /// The speed in a box, or none with what is wrong with it said under it.
    fn read(&mut self, place: Place, cx: &gpui_kit::App) -> Option<u32> {
        let text = self.typed_in(place, cx);
        match typed(&text) {
            Ok(k) => Some(k),
            Err(why) => {
                self.error = Some(Wrong { at: place, text, why });
                None
            }
        }
    }

    /// The speed in the box at the end of a list goes into it; false: it is none.
    fn take_added(&mut self, list: SpeedList, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let place = Place::Add(list);
        if self.typed_in(place, cx).is_empty() {
            return true;
        }
        let Some(k) = self.read(place, cx) else { return false };
        put(of(&mut self.lists, list), k);
        if let Some(s) = self.box_of(place).cloned() {
            s.update(cx, |s, cx| s.set_value("", window, cx));
        }
        true
    }

    /// Turns a speed into a box with it, all of it selected.
    fn change(&mut self, list: SpeedList, k: u32, window: &mut Window, cx: &mut Context<Self>) {
        // One at a time: a speed typed before is taken first, or stays to be put right.
        if !self.take_changed(cx) {
            return cx.notify();
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(kib(k)));
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => this.changed(Place::Change, cx),
            InputEvent::PressEnter { .. } => {
                let list = this.changing.as_ref().map(|c| c.list);
                if this.take_changed(cx) {
                    this.focus_on(list.map(Place::Add), window, cx);
                }
                cx.notify();
            }
            // A click elsewhere takes it too: nothing typed is lost without a word.
            InputEvent::Blur => {
                this.take_changed(cx);
                cx.notify();
            }
            _ => {}
        });
        input.update(cx, |s, cx| {
            let end = s.value().len();
            s.focus(window, cx);
            s.set_selected_range(0..end, cx);
        });
        self.changing = Some(Changing { list, was: k, input, _sub: sub });
        cx.notify();
    }

    /// The speed in the open box takes the place of the one it was; false: it is none.
    fn take_changed(&mut self, cx: &gpui_kit::App) -> bool {
        let Some((list, was)) = self.changing.as_ref().map(|c| (c.list, c.was)) else {
            return true;
        };
        let text = self.typed_in(Place::Change, cx);
        // As it stood: a speed of the file may be finer than its words.
        let k = if text == kib(was) {
            Some(Some(was))
        } else if text.is_empty() {
            Some(None)
        } else {
            self.read(Place::Change, cx).map(Some)
        };
        let Some(k) = k else { return false };
        let speeds = of(&mut self.lists, list);
        speeds.retain(|x| *x != was);
        k.into_iter().for_each(|k| put(speeds, k));
        self.changing = None;
        true
    }

    fn focus_on(&self, place: Option<Place>, window: &mut Window, cx: &mut Context<Self>) {
        let full = |list| self.of_draft(list).len() >= SpeedLists::MOST;
        let at = place.filter(|p| !matches!(p, Place::Add(list) if full(*list))).and_then(|p| self.box_of(p));
        let handle = at.map_or_else(|| self.focus.handle.clone(), |s| s.focus_handle(cx));
        super::focus_later(handle, window, cx);
    }

    fn of_draft(&self, list: SpeedList) -> &Vec<u32> {
        match list {
            SpeedList::Down => &self.lists.down,
            SpeedList::Up => &self.lists.up,
            SpeedList::Torrent => &self.lists.torrent,
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.close_speeds(cx));
    }

    /// «Save»: what is still in a box counts as typed.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ok = self.take_changed(cx)
            && SpeedList::ALL.into_iter().all(|list| self.take_added(list, window, cx));
        if !ok {
            let at = self.error.as_ref().map(|e| e.at);
            self.focus_on(at, window, cx);
            cx.notify();
            return;
        }
        let lists = self.lists.clone();
        self.model.update(cx, |m, cx| {
            m.save_speeds(lists, cx);
            m.close_speeds(cx);
        });
    }

    /// «Other…»: the speed holds from now on. An empty box is no limit, as in the other boxes of
    /// limits.
    fn set(&mut self, cx: &mut Context<Self>) {
        let Some(SpeedAsk::Once { up, torrents }) = self.asked.clone() else { return };
        let k = if self.typed_in(Place::Once, cx).is_empty() {
            None
        } else {
            match self.read(Place::Once, cx) {
                Some(k) => Some(k),
                None => return cx.notify(),
            }
        };
        self.model.update(cx, |m, cx| {
            if torrents.is_empty() {
                m.set_speed_limit(up, k, cx);
            } else {
                m.set_own_limit(torrents, up, k, cx);
            }
            m.close_speeds(cx);
        });
    }

    /// Afresh for what is asked: the lists as they are saved, the limit there is in its box.
    fn start(&mut self, ask: &SpeedAsk, window: &mut Window, cx: &mut Context<Self>) {
        self.changing = None;
        self.error = None;
        let m = self.model.read(cx);
        self.lists = crate::views::speed_menu::lists(m);
        let now = match ask {
            SpeedAsk::Once { up, torrents } => m.limit_of(*up, torrents),
            SpeedAsk::Lists(_) => None,
        };
        let Some(b) = &self.boxes else { return };
        for s in &b.add {
            s.clone().update(cx, |s, cx| {
                s.set_value("", window, cx);
                s.set_placeholder(L("add", "добавить"), window, cx);
            });
        }
        b.once.clone().update(cx, |s, cx| {
            let text = now.map(kib).unwrap_or_default();
            let end = text.len();
            s.set_value(text, window, cx);
            s.set_placeholder(L("no limit", "без предела"), window, cx);
            s.set_selected_range(0..end, cx);
        });
        self.focus_on(
            Some(match ask {
                SpeedAsk::Once { .. } => Place::Once,
                SpeedAsk::Lists(list) => Place::Add(*list),
            }),
            window,
            cx,
        );
    }

    fn text_box(&self, place: Place, p: &Palette, window: &Window, cx: &gpui_kit::App) -> Option<Div> {
        let s = self.box_of(place)?;
        let focused = s.focus_handle(cx).is_focused(window);
        let bad = self.error.as_ref().is_some_and(|e| e.at == place);
        Some(input_frame(focused, bad, p).child(
            Input::new(s)
                .appearance(false)
                .bordered(false)
                .h(px(32.))
                .px(px(10.))
                .text_size(theme::fs(13.)),
        ))
    }

    /// A list: its speeds, then the box for one more.
    fn row(&self, list: SpeedList, p: &Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let name = list.key();
        let mut row = div().flex().flex_wrap().items_center().gap(px(6.));
        for &k in self.of_draft(list) {
            if self.changing.as_ref().is_some_and(|c| (c.list, c.was) == (list, k)) {
                let boxed = self.text_box(Place::Change, p, window, cx);
                // About as wide as the chip it was: the others stay where they are.
                row = row.children(boxed.map(|b| b.w(theme::fs(13.) * 7.2)));
                continue;
            }
            let (id, off) = (format!("sp-{name}-{k}"), format!("sp-{name}-off-{k}"));
            let sel = id.clone();
            let hover = p.raise_3;
            row = row.child(
                div()
                    .flex_shrink_0()
                    .h(theme::fs(13.) * 2.)
                    .pr(px(4.))
                    .rounded_full()
                    .bg(p.raise_2)
                    .row(2.)
                    .text_size(theme::fs(13.))
                    .text_color(p.text)
                    .child(
                        div()
                            .id(SharedString::from(id))
                            .debug_selector(move || sel.clone())
                            .h_full()
                            .pl(px(10.))
                            .pr(px(4.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .key_stop()
                            .hover(move |s| s.bg(hover))
                            .child(kib(k))
                            .tooltip(tip(L("Change", "Изменить")))
                            .on_click(cx.listener(move |this, _, window, cx| this.change(list, k, window, cx))),
                    )
                    .child(chip_sign(off, "x", L("Remove", "Убрать"), p).on_click(cx.listener(
                        move |this, _, _, cx| {
                            of(&mut this.lists, list).retain(|x| *x != k);
                            cx.notify();
                        },
                    ))),
            );
        }
        if self.of_draft(list).len() >= SpeedLists::MOST {
            return row.child(
                div()
                    .px(px(6.))
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(Lf!("{n} at most", "не больше {n}", n = SpeedLists::MOST)),
            );
        }
        let add = self.text_box(Place::Add(list), p, window, cx);
        let sel = format!("sp-{name}-add");
        row.children(add.map(|b| {
            b.debug_selector(move || sel.clone()).w(theme::fs(13.) * 8.5)
        }))
    }

    /// The words about a box, when they are of one of `places`.
    fn said(&self, places: &[Place], p: &Palette) -> Option<Div> {
        let e = self.error.as_ref().filter(|e| places.contains(&e.at))?;
        Some(field_err(e.why.clone(), p).debug_selector(|| "sp-error".into()))
    }

    fn cancel(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        btn("sp-cancel", Btn::Ghost, Size::Md, None, L("Cancel", "Отмена"), false, p)
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
            .into_any_element()
    }

    fn once_body(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let said = self.said(&[Place::Once], p).unwrap_or_else(|| {
            hint(
                L(
                    "For example 15 MB/s or 750 KB/s. Empty: no limit.",
                    "Например, 15 МБ/с или 750 КБ/с. Пусто: без предела.",
                ),
                p,
            )
        });
        div()
            .col()
            .pt(px(12.))
            .pb(px(12.))
            .children(self.text_box(Place::Once, p, window, cx))
            .child(said)
            .into_any_element()
    }

    fn lists_body(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().col().pb(px(12.));
        for list in SpeedList::ALL {
            let changes = self.changing.as_ref().is_some_and(|c| c.list == list);
            let places = [Place::Add(list), if changes { Place::Change } else { Place::Add(list) }];
            body = body
                .child(field(title(list), self.row(list, p, window, cx), p))
                .children(self.said(&places, p));
        }
        body.into_any_element()
    }
}

impl Render for SpeedsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let ask = m.speeds.clone();
        // Whose limit it is.
        let whose: Option<SharedString> = match &ask {
            Some(SpeedAsk::Once { torrents, .. }) if torrents.len() > 1 => {
                let n = torrents.len() as u64;
                Some(count(n, ["torrent", "torrents"], ["раздача", "раздачи", "раздач"]).into())
            }
            Some(SpeedAsk::Once { torrents, .. }) => Some(match torrents.first() {
                Some(h) => m.torrent(h).map(|t| t.name.clone()).unwrap_or_default().into(),
                None => L("All torrents", "Все раздачи").into(),
            }),
            _ => None,
        };
        let opened = self.focus.sync(ask.is_some(), window, cx);
        self.ensure_boxes(window, cx);
        if let Some(ask) = &ask
            && (opened || self.asked.as_ref() != Some(ask))
        {
            self.asked = Some(ask.clone());
            self.start(ask, window, cx);
        }
        let Some(((ask, whose), at)) = self.shown.tick(ask.map(|a| (a, whose)), window, cx) else {
            self.asked = None;
            return div().into_any_element();
        };
        let frame = match ask {
            SpeedAsk::Once { up, .. } => Frame {
                id: "speed",
                width: QUESTION_W,
                title: if up { L("Upload limit", "Предел отдачи") } else { L("Download limit", "Предел приёма") }.into(),
                sub: whose,
                body: self.once_body(&p, window, cx),
                footer: Some(vec![
                    self.cancel(&p, cx),
                    btn("sp-set", Btn::Primary, Size::Md, Some(glyph::CHECK), L("Apply", "Применить"), false, &p)
                        .on_click(cx.listener(|this, _, _, cx| this.set(cx)))
                        .into_any_element(),
                ]),
                at,
                body_scrolls: false,
            },
            SpeedAsk::Lists(_) => {
                let usual = self.lists == SpeedLists::default() && self.changing.is_none();
                Frame {
                    id: "speeds",
                    width: LIST_W,
                    title: L("Speeds in the menus", "Скорости в меню").into(),
                    sub: Some(
                        L(
                            "“No limit” and “Other…” are always there.",
                            "«Без предела» и «Другая…» есть всегда.",
                        )
                        .into(),
                    ),
                    body: self.lists_body(&p, window, cx),
                    footer: Some(vec![
                        btn("sp-usual", Btn::Quiet, Size::Md, None, L("Back to defaults", "Вернуть обычные"), usual, &p)
                            .when(!usual, |b| {
                                b.on_click(cx.listener(|this, _, _, cx| {
                                    this.lists = SpeedLists::default();
                                    this.changing = None;
                                    this.error = None;
                                    cx.notify();
                                }))
                            })
                            .into_any_element(),
                        div().rest().into_any_element(),
                        self.cancel(&p, cx),
                        btn("sp-save", Btn::Primary, Size::Md, Some(glyph::CHECK), L("Save", "Сохранить"), false, &p)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))
                            .into_any_element(),
                    ]),
                    at,
                    body_scrolls: false,
                }
            }
        };
        dialog(
            frame,
            &self.focus.handle,
            &p,
            window,
            cx,
            // Esc leaves a speed as it was before it closes the dialog.
            Rc::new(|this: &mut Self, window, cx| {
                if let Some(c) = this.changing.take() {
                    this.error = None;
                    this.focus_on(Some(Place::Add(c.list)), window, cx);
                    cx.notify();
                } else {
                    this.close(cx);
                }
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speed_finds_its_place_and_stays_single() {
        let mut lists = SpeedLists::default();
        put(of(&mut lists, SpeedList::Up), 40 * 1024);
        put(of(&mut lists, SpeedList::Up), 750);
        put(of(&mut lists, SpeedList::Up), 1024);
        assert_eq!(lists.up, [256, 512, 750, 1024, 2048, 5120, 40 * 1024]);
        assert_eq!(lists.down, SpeedLists::default().down, "the others stay");
    }
}
