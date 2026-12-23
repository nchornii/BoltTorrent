//! The pieces every Settings page is built from.
//!
//! In `ui/`: `group` and `row` (what a page is made of), `controls` (switches, buttons, boxes),
//! `help_card` («?»), `pass` (shown, searched, combed for changes: what the frame asks of a page).
//!
//! # «Группы» (round 11): how to build a page
//!
//! The «Группы» look. A page
//! is a column of **groups**. A group is a plain semibold heading (15.5 px, no caps, no dot), with
//! an optional scope tag such as «↓ Обычная сеть», over **one rounded card** that holds the group's
//! **rows**, one under another with hairlines between them. A row is a title (14 px medium), an
//! optional hint under it (12.5 px, quiet) and its control on the right. There is one row system for
//! everything: switches, numbers, folders, choices, lists, text areas.
//!
//! Everything saves the moment it changes. The frame (`mod.rs`) then shows «Сохранено: <title of
//! the row> · Отменить» at the bottom for 6 s; «Отменить» puts back what was there before.
//!
//! ## A page, step by step
//!
//! ```ignore
//! use super::{Key, Num, SettingsView, ui};
//!
//! pub(super) fn my_page(&mut self, s: &EngineSettings, p: &Palette, window: &mut Window,
//!                       cx: &mut Context<Self>) -> Div {
//!     let a = s.adding.clone();
//!     // The REAL defaults (bolttorrent_core / bolttorrent_services, see `defaults.rs`), never a
//!     // derive(Default) of a UI struct: they decide the «changed» marks.
//!     let d = AddingSettings::default();
//!
//!     // A switch: the whole row is the button.
//!     let paused = ui::switch_row("set-dl-paused", a.start_paused,
//!             L("Don't start downloads automatically", "Не начинать загрузку сразу"), p, window, cx)
//!         .hint(L("New downloads are added paused.", "Новые загрузки добавляются на паузе."))
//!         // A press turns it round. Not as installed, it has a dot after the title and «Вернуть как было».
//!         .flips(a.start_paused, d.start_paused, cx, |this, cx, to| {
//!             this.save_adding(cx, |a| to(&mut a.start_paused))
//!         });
//!
//!     // A number: «без предела» (or what empty means) and the unit sit inside the box; the
//!     // error replaces the hint in red; a click on the title puts the caret in the box.
//!     let queue = self.num_row(
//!         Num::new(Key::Downloads, L("Downloads at once", "Качать одновременно"),
//!                  Some(s.max_active_downloads))
//!             .hint(L("The rest wait in the queue.", "Остальные ждут в очереди."))
//!             .empty("3")
//!             .default(Some(3)),
//!         p, window, cx);
//!
//!     div().flex().flex_col()
//!         .child(ui::Group::new(L("When adding", "При добавлении")).row(paused).build(p))
//!         .child(ui::Group::new(L("Download queue", "Очередь загрузок")).intake(air)
//!             .row(queue).build(p))
//! }
//! ```
//!
//! ## The blocks
//!
//! * [`Group::new`]`(title)` → `.scope(tag)` / `.intake(air)` (the «↓ Обычная сеть» tag, only
//!   while Air is on; never write it into a heading), `.icon(name)` (16 px before the heading; never on rows),
//!   `.about(text)` (round 12, «Подписи»: one quiet line under the heading saying what the group
//!   is for, in plain words, no full stop; search finds it too), `.row(r)`, `.rows(iter)`,
//!   then `.build(p)`. Put the groups in order of how often they are
//!   needed. Nothing is folded away (round 26, the owner: «зачем какие-то разделы скрывать, если
//!   и так места достаточно?»): the rare rows come last in their group, the dependents of a
//!   switch that is off are dimmed (`.sub(false)`). A page that draws a group without [`Group`]
//!   uses [`group_frame`] inside [`part`] and, if a «Часто нужно» link points into it,
//!   [`jump_anchor`].
//! * [`part`]: every group is a part of its page, listed beside it («На этой странице», drawn by
//!   the frame where there is room): the part being read is lit there, a press goes to one.
//! * [`Row::new`]`(id, title)` → `.hint(..)`, `.error(Some(..))` (red, instead of the hint),
//!   `.warn(Some(..))` (amber, instead of the hint: a state to watch out for), `.control(el)`
//!   (right side), `.lead(el)` (before the title: a square check box),
//!   `.below(el)` (under the hint: a line of options), `.wide()` (the control under the text, the
//!   whole width: lists, text areas, grids, long choices), `.sub(parent_on)` (a dependent row:
//!   indented 40 px with a ⌐ connector; dimmed and inert while `parent_on` is false — keep it
//!   drawn, do not hide it), `.on_click(..)` (the whole row is a button), `.changed(is, reset)`,
//!   `.keywords("…")` (more words search finds it by), `.focus_on_label(handle)`, `.mono()` (a
//!   path as the title), `.link()` (a row that goes somewhere: hover shade), `.help(term)`
//!   (round 12, «Справка рядом»: a «?» after the title for a word people may not know; it opens a
//!   card with what it is, an example and when to change it, from `help.rs`; several terms in one
//!   card. A row with a «?» shows only the first sentence of its hint; the rest goes to the card).
//! * Ready rows: [`switch_row`] (on/off), [`check_row`] (a SQUARE tick box before the title, for
//!   items of a list: which notifications, which columns), `SettingsView::num_row`
//!   ([`super::Num`]: a number box with its unit and «без предела» inside), and
//!   `SettingsView::folder_row` (the one folder control: a path field with a folder icon, × inside
//!   it while there is a folder that may be cleared, and «Обзор…»; empty it reads «Не выбрана»).
//!   A control never keeps room for a button that is not there: the last thing of every row ends
//!   on the card's one right edge ([`acts`] for a row of quiet icon buttons).
//! * Controls for `.control(..)`: [`choice`] (segmented, content-sized), [`button`] (`.c-btn`),
//!   [`x_btn`] (a quiet × or other icon), [`folder_control`] ([`folder_control_open`]: one that
//!   is always set, opened by its tail), [`file_control`] (the same for a file: a python.exe),
//!   [`num_box`], [`text_box`] ([`text_box_inert`] in a dependent row), [`text_area`] (the frame
//!   of a `Textarea`), [`check_square`], [`switch_at`].
//!
//! ## Search
//!
//! The settings search finds **rows**, not sections. While it is active, `found.rs` builds every
//! page listed in `row_search()` in a search pass: [`Group::build`] then hands over all its rows
//! ([`Family`]: a row with its dependents) instead of drawing them, and `ask` says which answer
//! what was typed and how well: a wish of `sayings`, the title, the keywords, what stands over the
//! row, its hint. The best are shown first, live, under a crumb («Передача › Загрузки»), counted in
//! the menu; the sections without hits are dimmed. So: build the whole page from groups and rows
//! (what is not in a group is not searchable), and once it is, add its section to `row_search()` in
//! `mod.rs`. A page that needs data loaded on entry must load it in `load_for_search()` too. When
//! people call a row something its title does not say, give it a line in `sayings.rs`.
//! Pages not yet listed are found by section (a link row to the section).
//!
//! ## «Изменено вами» and «Часто нужно»
//!
//! The menu item «Изменено вами» runs a changed pass over the same pages: [`Group::build`] hands
//! over every row given a reset by `.changed(true, reset)`, and the frame lists them by section,
//! each with «Вернуть», plus «Вернуть всё» (undone by the toast). So `.changed(..)` is all a row
//! needs to be listed. «Часто нужно» (`section_often` in `mod.rs`) names 2–4 row ids a page
//! shows first as links; a link scrolls to the row and flashes it once.
//!
//! ## The toast and «Отменить»
//!
//! A saver calls `self.saved(undo, cx)` after it sent a change: `undo` puts the struct from
//! before the change back (only the fields that changed; `carry` / `carry_app` do that). The
//! central savers do it already: `edit_app`, `save_engine`, `save_adding`, `save_share`,
//! `save_rules`, the disk options, categories, the queue size, the ratio, the speed limits. A row
//! records its title when it is pressed (and `num_row` for its box), so the toast can name it.
//!
//! ## Rules
//!
//! Texts as `L("English", "Русский")`; sizes via `theme::fs(..)`, radii via `theme::r(..)`,
//! colours from the palette. No animation besides the switch knob, the toast's entrance, the
//! help card's short fade and the flash of a row «Часто нужно» brought into view. Pages are drawn
//! in both looks (Tablo, Classic), light and dark, 960×640 at 125 % text.

mod pass;
mod help_card;
mod group;
mod row;
mod controls;
#[cfg(test)]
mod tests;

use crate::theme::KeyStop as _;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight,
    HighlightStyle, Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, StyledText,
    Window, anchored, canvas, deferred, div, prelude::FluentBuilder, px,
};

use super::{
    sayings,
    ask::{ABOUT_IT, Ask, Said},
    help::{self, Term},
};
use crate::{
    i18n::L,
    motion,
    theme::{self, Palette},
    views::dialogs::{tip},
};

// ---- «Справка рядом»: the «?» of a row and its card --------------------------------------------

#[cfg(test)]
use crate::text_match::word_at;

use pass::{Mode, families, in_card, pass_ask};
pub use pass::{
    box_left, Family, Hit, Part, Spot, changed_begin, changed_end, draw_changed, draw_found, flash,
    page_begin, page_end, page_jump, part, part_id, parts_begin, parts_end, said, search_begin,
    search_end, searching, take_touched, touch, touched, untouch,
};
pub use help_card::{FocusPool, HelpCtx, HelpPress, help_begin};
use help_card::help_button;
pub(in crate::views) use help_card::help_card;
pub use group::{Group, card, crumb_words, group_frame, line_frame, GROUP_GAP};
pub use row::{Reset, Row, and_air, check_row, jump_anchor, switch_row};
pub use controls::{
    acts, button, button_if, check_square, chevron, chip, choice, cs, empty, field_btn,
    file_control, folder_control, folder_control_open, kbd_chord, none, num_box, num_box_saying,
    segment, segmented, switch_at, text_area, text_box, text_box_inert, text_scale, warn_color,
    with_btn, x_btn,
};

/// What a press on a row or on one of its buttons does: a page's `cx.listener(…)`.
pub type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The room between a card's edge and what is in its rows.
pub const ROW_X: f32 = 20.;

/// The width a hint wraps at: about 85 characters, so most of them take one line.
pub fn hint_width() -> Pixels {
    px(47. * f32::from(theme::fs(12.5)))
}

/// `--field`: the background of a box (a number, a path, a text area).
pub fn field_bg(p: &Palette) -> Hsla {
    if p.dark {
        p.raise_2
    } else if p.look == crate::prefs::Look::Classic {
        gpui_kit::white()
    } else {
        p.raise
    }
}
