//! Command Palette (`Ctrl+P`): instant keyboard-first launcher for actions, torrents, and
//! settings, modeled after Raycast / Linear / Zed.
//!
//! It opens with what is likely, a screenful at most: the commands run last, a few for the
//! selected torrent as it stands now, the common ones. Everything else comes when it is typed
//! for, the best answer first (`rank`), in either language, in the wrong keyboard layout, with a
//! letter wrong. A setting found opens with its row in sight.
//!
//! The lines are built when what is typed or what the window shows changes, not with every frame:
//! the arrows and the pointer only move the highlight, which there is one of.
//!
//! In `palette/`: `commands` (every command there is), `chosen` (those for the selected torrents),
//! `answers` (what is shown for what is typed), `rank` (in what order).

mod commands;
mod chosen;
mod answers;

use std::rc::Rc;

use gpui_kit::component::input::{Input, InputEvent, InputState};

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent,
    ParentElement as _, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, point, prelude::FluentBuilder as _, px,
};

/// How well a line answers.
mod rank;

use crate::theme::Words as _;
use crate::{
    api::{AfterDone, ChartSpan, Kind, SpeedMode, StateName, Torrent},
    format::{bytes, speed},
    i18n::{L, Lf, Lang, in_other, lang, count},
    layout::Tile,
    model::{AppModel, Gate, SettingsSection, ViewMode},
    model_chart::ChartAt,
    prefs::{Flow, Look},
    present::{content_glyph, state_word},
    tabs::TabId,
    theme::{self, Palette, glyph, size as sz},
    views::{
        list::{
            dht_search::can_search_dht,
            actions as row_actions,
            sort::{pauses, starts},
            menu::{RowAct, can_force, can_super_seed, force_label, playable, super_seed_label},
        },
        settings::{self, SettingsView, found::Found},
        smoke,
        update::say::Say,
    },
};

use commands::{Command, Group, PaletteAction, PaletteItem};
pub(crate) use chosen::selection_commands;
use answers::torrents;

/// The most rows of Settings listed for what was typed.
const ROWS_MAX: usize = 5;

/// As many of each are listed for what was typed.
const COMMANDS_MAX: usize = 8;
const TORRENTS_MAX: usize = 6;
/// When it opens: the last ones run, and those for the selected torrent.
const RECENT_MAX: usize = 3;
const HERE_MAX: usize = 4;
/// As many of the last ones run are remembered (some are of no use at times).
const RECENT_KEPT: usize = 8;
/// So many lines a press of Page Down goes.
const PAGE: usize = 8;

pub struct PaletteView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    back: Option<FocusHandle>,
    input: Option<Entity<InputState>>,
    query: String,
    _sub: Option<Subscription>,
    was_open: bool,
    selected: usize,
    scroll: ScrollHandle,
    /// The language of the box's placeholder.
    input_lang: Option<Lang>,
    /// Settings, whose pages are searched for rows.
    settings: Option<Entity<SettingsView>>,
    /// The rows found for `found_for` (the query and the language): looked for again when it
    /// changes, and when Settings or the engine's state does.
    found: Vec<Found>,
    found_for: Option<(String, Lang)>,
    _settings_sub: Option<Subscription>,
    /// The lines on screen, and whether something they tell of has changed since.
    items: Rc<Vec<PaletteItem>>,
    stale: bool,
    /// Every command there is, in the language they are in. A letter only chooses among them: they
    /// are made again when the window changes, not for each letter.
    commands: Option<(Lang, Rc<Vec<PaletteItem>>)>,
    /// What is selected, over its commands.
    here: String,
    /// Where the pointer was last: a list that scrolls under it picks nothing.
    pointer: Option<gpui_kit::Point<gpui_kit::Pixels>>,
    /// How often the lines were built.
    #[cfg(test)]
    pub built: usize,
    /// How often the commands were made.
    #[cfg(test)]
    pub made: usize,
}

impl PaletteView {
    /// The settings it finds the rows of.
    pub fn with_settings(mut self, of: Entity<SettingsView>, cx: &mut Context<Self>) -> Self {
        self._settings_sub = Some(cx.observe(&of, |this, _, cx| {
            if this.was_open && this.found_for.take().is_some() {
                this.stale = true;
                cx.notify();
            }
        }));
        self.settings = Some(of);
        self
    }

    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |this, _, cx| {
            this.stale = true;
            this.commands = None;
            cx.notify();
        })
        .detach();
        Self {
            model,
            focus: cx.focus_handle(),
            back: None,
            input: None,
            query: String::new(),
            _sub: None,
            was_open: false,
            selected: 0,
            scroll: ScrollHandle::new(),
            input_lang: None,
            settings: None,
            found: Vec::new(),
            found_for: None,
            _settings_sub: None,
            items: Rc::default(),
            stale: true,
            commands: None,
            here: String::new(),
            pointer: None,
            #[cfg(test)]
            built: 0,
            #[cfg(test)]
            made: 0,
        }
    }

    fn ensure_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let ph = L(
            "A command, a setting or a torrent",
            "Команда, настройка или раздача",
        );
        let relabel = self.input_lang.replace(lang()) != Some(lang());
        if let Some(inp) = &self.input {
            if relabel {
                inp.update(cx, |s, cx| s.set_placeholder(ph, window, cx));
            }
            return inp.clone();
        }
        let inp = cx.new(|cx| InputState::new(window, cx).placeholder(ph));
        let sub = cx.subscribe_in(&inp, window, |this, state, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                let was = std::mem::replace(&mut this.query, state.read(cx).value().to_string());
                if was.is_empty()
                    && !this.query.is_empty()
                    && let Some(s) = &this.settings
                {
                    s.update(cx, |s, cx| s.ready_for_palette(cx));
                }
                this.selected = 0;
                this.stale = true;
                this.scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            }
        });
        self._sub = Some(sub);
        self.input = Some(inp.clone());
        inp
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_palette(false, cx));
        if let Some(back) = self.back.take() {
            window.focus(&back, cx);
        }
    }

    /// The line under the highlight or the pointer does what it says.
    fn run_line(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(action) = self.items.get(i).map(|i| i.action.clone()) {
            self.execute(action, window, cx);
        }
    }

    /// The lines on screen.
    #[cfg(test)]
    pub fn shown_titles(&self) -> Vec<String> {
        self.items.iter().map(|i| i.title.clone()).collect()
    }

    /// Every command as it reads, those too that come only when typed for.
    #[cfg(test)]
    pub fn every(&self, cx: &App) -> Vec<String> {
        answers::said(self.commands(cx))
    }

    /// The lines under their headings.
    #[cfg(test)]
    pub fn lines(&self, cx: &App) -> Vec<(String, String)> {
        let (items, here) = self.build_items(&self.commands(cx), &crate::theme::colors(cx), cx);
        items.into_iter().map(|i| (i.group.label(&here), i.title)).collect()
    }
}

impl gpui_kit::Render for PaletteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.read(cx).palette_open;
        let inp = self.ensure_input(window, cx);
        if open && !self.was_open {
            self.back = window.focused(cx);
            self.query.clear();
            self.selected = 0;
            self.stale = true;
            self.pointer = Some(window.mouse_position());
            self.scroll.set_offset(point(px(0.), px(0.)));
            inp.update(cx, |s, cx| s.set_value("", window, cx));
            let fh = inp.focus_handle(cx);
            window.focus(&fh, cx);
            self.commands = None;
        } else if !open
            && self.was_open
            && let Some(back) = self.back.take()
        {
            window.focus(&back, cx);
        }
        self.was_open = open;

        if !open {
            return div().into_any_element();
        }

        let p = theme::colors(cx);
        self.find_rows(window, cx);
        if std::mem::take(&mut self.stale) {
            // The highlight stays on its line when what is around it changes.
            let on = self.items.get(self.selected).map(|i| format!("{:?}", i.action));
            let all = match self.commands.take().filter(|c| c.0 == lang()) {
                Some((_, all)) => all,
                None => {
                    #[cfg(test)]
                    {
                        self.made += 1;
                    }
                    Rc::new(self.commands(cx))
                }
            };
            self.commands = Some((lang(), all.clone()));
            let (items, here) = self.build_items(&all, &p, cx);
            #[cfg(test)]
            {
                self.built += 1;
            }
            let again = |i: &PaletteItem| Some(format!("{:?}", i.action)) == on;
            if self.selected > 0
                && let Some(at) = items.iter().position(again)
            {
                self.selected = at;
            }
            (self.items, self.here) = (Rc::new(items), here);
        }
        let items = self.items.clone();
        let found = items.len();
        self.selected = self.selected.min(found.saturating_sub(1));
        let selected_idx = self.selected;

        let search_row = div()
            .px(px(16.))
            .py(px(12.))
            .border_b_1()
            .border_color(p.line)
            .row(10.)
            .child(theme::svg_icon("search", 16., p.k))
            .child(
                div().rest().child(
                    Input::new(&inp)
                        .appearance(false)
                        .bordered(false)
                        .h(px(28.))
                        .px_0()
                        .text_size(theme::fs(15.)),
                ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(theme::r(5.))
                    .bg(p.raise_2)
                    .border_1()
                    .border_color(p.line)
                    .font_family(theme::font_mono())
                    .text_size(theme::fs(10.))
                    .text_color(p.text_3)
                    .child("Esc"),
            );

        let mut list = div()
            .id("palette-list")
            .track_scroll(&self.scroll)
            // The box stands 80 px from the top; its head takes some 60 more.
            .max_h((crate::chrome::room(window).height - px(80. + 60. + 16.)).min(px(540.)))
            .overflow_y_scroll()
            .p(px(8.))
            .col()
            .gap(px(1.));

        // Where each item sits among the list's children (group titles come between them), for
        // the arrow keys to scroll the right row into view.
        let mut child_ix: Vec<usize> = Vec::with_capacity(found);
        if items.is_empty() {
            list = list.child(
                div()
                    .py(px(36.))
                    .col()
                    .items_center()
                    .gap(px(6.))
                    .text_color(p.text_3)
                    .child(theme::svg_icon("search", 20., p.text_3))
                    .child(
                        div()
                            .text_size(theme::fs(13.))
                            .text_color(p.text_2)
                            .child(L("Nothing found", "Ничего не нашлось")),
                    ),
            );
        } else {
            let mut last_group: Option<Group> = None;
            let press_bg = p.raise_3;
            let mut children = 0;
            for (idx, item) in items.iter().enumerate() {
                if last_group != Some(item.group) {
                    last_group = Some(item.group);
                    children += 1;
                    list = list.child(
                        div()
                            .mt(px(if idx == 0 { 2. } else { 8. }))
                            .mb(px(2.))
                            .px(px(10.))
                            .truncate()
                            .text_size(theme::fs(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_3)
                            .child(item.group.label(&self.here)),
                    );
                }
                child_ix.push(children);
                children += 1;
                let active = idx == selected_idx;
                let color = match item.accent {
                    Some(c) => c,
                    None if active => p.text,
                    None => p.text_2,
                };
                // The chosen line's icon is solid.
                let icon_el = match item.svg {
                    Some(svg) => theme::svg_icon_as(svg, 16., color, active),
                    None => {
                        theme::icon_as(item.glyph.unwrap_or(glyph::DOCUMENT), 16., color, active)
                    }
                };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("pal-item-{idx}")))
                        .debug_selector(move || format!("pal-item-{idx}"))
                        .relative()
                        .flex_shrink_0()
                        .h(theme::fs(13.) * 2.6)
                        .px(px(10.))
                        .rounded(theme::r(8.))
                        .row(12.)
                        .cursor_pointer()
                        .when(active, |d| {
                            d.bg(if p.dark { p.raise_2 } else { p.menu }).child(
                                div()
                                    .absolute()
                                    .left(px(3.))
                                    .top(px(8.))
                                    .bottom(px(8.))
                                    .w(px(2.5))
                                    .rounded_full()
                                    .bg(p.k),
                            )
                        })
                        .active(move |s| s.bg(press_bg))
                        // One highlight: the pointer takes it along when it moves, and leaves it
                        // to the keys when it stands still.
                        .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                            if this.pointer.replace(e.position) != Some(e.position)
                                && this.selected != idx
                            {
                                this.selected = idx;
                                cx.notify();
                            }
                        }))
                        .child(div().flex_shrink_0().child(icon_el))
                        .child(
                            // One weight for every line: the title never reflows as the
                            // highlight moves.
                            div()
                                .rest()
                                .truncate()
                                .text_size(theme::fs(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text)
                                .child(item.title.clone()),
                        )
                        .when_some(item.subtitle.clone(), |this, sub| {
                            this.child(
                                div()
                                    .min_w_0()
                                    .max_w(gpui_kit::relative(0.5))
                                    .truncate()
                                    .text_size(theme::fs(12.))
                                    .text_color(p.text_3)
                                    .child(sub),
                            )
                        })
                        .when_some(item.shortcut, |this, sc| {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(theme::fs(12.))
                                    .text_color(p.text_3)
                                    .child(crate::keys::shown(match sc {
                                        "Space" => L("Space", "Пробел"),
                                        sc => sc,
                                    })),
                            )
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.run_line(idx, window, cx);
                        })),
                );
            }
        }

        if self.scroll.bounds().size.height <= px(0.) {
            window.request_animation_frame();
        }
        let list = div()
            .relative()
            .col()
            .child(list)
            .children(crate::views::dialogs::scroll_thumb(&self.scroll, p.line_2));

        let card = div()
            .id("palette-dlg")
            .track_focus(&self.focus)
            .occlude()
            .w(px(580.))
            .max_w(crate::chrome::room(window).width - px(48.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(14.))
            .shadow(p.shadow())
            .overflow_hidden()
            .col()
            .on_action(
                cx.listener(|this, _: &crate::app::CloseTop, window, cx| this.close(window, cx)),
            )
            // The highlight moves at once: keyboard moves never animate.
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, window, cx| {
                let n = this.items.len();
                if n == 0 {
                    return;
                }
                let last = n - 1;
                let to = match e.keystroke.key.as_str() {
                    "down" if this.selected == last => 0,
                    "down" => this.selected + 1,
                    "up" if this.selected == 0 => last,
                    "up" => this.selected - 1,
                    "pagedown" => (this.selected + PAGE).min(last),
                    "pageup" => this.selected.saturating_sub(PAGE),
                    "enter" => {
                        cx.stop_propagation();
                        return this.run_line(this.selected, window, cx);
                    }
                    _ => return,
                };
                cx.stop_propagation();
                this.selected = to;
                // Back at the first line its heading is in sight too.
                match to {
                    0 => this.scroll.set_offset(point(px(0.), px(0.))),
                    to => this.scroll.scroll_to_item(child_ix.get(to).copied().unwrap_or(to)),
                }
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(search_row)
            .child(list);

        let caps = crate::chrome::captions();
        // A command menu is opened many times a day: it opens and closes at once, with no
        // motion to wait for (the `emil-animations` rule for things used a hundred times a day).
        div()
            .cover()
            .child(
                smoke("palette", &p)
                    .child(
                        div()
                            .id("palette-out-bar")
                            .absolute()
                            .top_0()
                            .left(px(crate::chrome::captions_left()))
                            .right(px(caps))
                            .h(px(sz::title_bar()))
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    )
                    .child(
                        div()
                            .id("palette-out")
                            .absolute()
                            .top(px(sz::title_bar()))
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    ),
            )
            .child(
                div()
                    .cover()
                    .flex()
                    .items_start()
                    .justify_center()
                    .pt(px(80.))
                    .px(px(24.))
                    // Tab stays in the box: nothing of the window under the palette takes it.
                    .child(gpui_kit::base::FocusTrapElement::focus_trap(
                        card,
                        "palette-dlg",
                        &self.focus,
                    )),
            )
            .into_any_element()
    }
}
