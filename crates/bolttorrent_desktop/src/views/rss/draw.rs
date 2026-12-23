//! The RSS window: its two pages over the whole width, the articles beside the feeds and the rules.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::{Field, RssView, Tab, fx_tab, rules::starts_at};
use crate::theme::Words as _;
use crate::{
    api::Kind,
    app::{CloseTop, FindTorrent},
    i18n::L,
    theme::{self, Palette},
    views::{
        dialogs::{DIALOG_EDGE, Frame, WINDOW_W, dialog, dialog_top, enter::PressMain, tinted},
        have::Have,
        popup,
    },
};

impl Render for RssView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.read(cx).rss_open;
        let opened = self.focus.sync(open, window, cx);
        self.ensure_inputs(window, cx);
        if !open && self.shown {
            self.shown = false;
            self.from_search = false;
            self.era += 1;
            self.confirm = None;
            self.add_open = false;
            self.popup = None;
            self.menus.close();
        }
        // The feeds and rules stay as they were while the dialog leaves.
        let Some(at) = self.presence.tick_open(open, window, cx) else {
            self.have = Have::default();
            return div().into_any_element();
        };
        let rev = self.model.read(cx).rss_rev;
        if open && (opened || !self.shown) {
            self.shown = true;
            self.failed = false;
            self.greet = true;
            self.rev = rev;
            self.load(cx);
            // A rule being written survives closing the window: it is apart from the list. A page
            // nothing was changed on is not worth coming back to.
            if self.draft.as_ref().is_some_and(|d| !d.worth_keeping()) {
                self.draft = None;
            }
            self.load_rules(cx);
        } else if open && rev != self.rev {
            self.rev = rev;
            self.load(cx);
            // What the engine's rules took meanwhile is in them.
            self.load_rules(cx);
        }
        if self.like_first && self.feeds.is_some() && self.rules.is_some() {
            self.like_first = false;
            self.like_first_item(cx);
        }
        // «Качать новые серии» of a search result.
        if open && self.feeds.is_some() && self.rules.is_some() && self.model.read(cx).rss_like.is_some() {
            let from = self.model.update(cx, |m, _| m.rss_like.take());
            if let Some(f) = from {
                self.greet = false;
                self.from_search = true;
                self.more_like_title(&f.title, f.feeds, f.had, f.search, cx);
            }
        }
        self.have.follow(self.model.read(cx));
        self.fill_boxes(open, window, cx);

        let p = tinted(&theme::colors(cx), Kind::Intake);
        let footer = self.draft.is_some().then(|| self.page_footer(&p, cx));
        // The window's height less the dialog's header, footer and its room around it: the card
        // is as high with a footer as without one.
        let room = crate::chrome::room(window).height.as_f32() - dialog_top() - DIALOG_EDGE;
        let body_h = (room - if footer.is_some() { 184. } else { 122. })
            .clamp(340., if footer.is_some() { 580. } else { 642. });
        let main = self.page(window, &p, cx);
        if self.greet && self.feeds.is_some() {
            self.greet = false;
            self.focus_dialog = true;
            cx.notify();
        }
        let lines = self.menu_lines(cx);
        let menu = popup::layer(self.popup.as_ref(), lines, |v: &mut Self| &mut v.popup, &p, window, cx);
        let head = if self.draft.is_some() { self.page_head(&p, cx) } else { self.tabs(&p, cx) };
        let body = div()
            .h(px(body_h))
            .col()
            .child(head)
            .child(main)
            .children(menu);
        let card = dialog(
            Frame {
                id: "rss",
                width: WINDOW_W,
                title: L("RSS feeds", "RSS-ленты").into(),
                sub: None,
                body: body.into_any_element(),
                footer,
                at,
                body_scrolls: false,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        );
        // Ctrl+F: the part of a title to look for. Around the card, so it is heard wherever the
        // focus is in it.
        div()
            .absolute()
            .inset_0()
            // Esc leaves the page of a rule, not the window; an open list goes before it.
            .capture_action(cx.listener(|this, _: &CloseTop, _, cx| {
                if this.draft.is_some() && this.menus.open.is_none() && this.popup.is_none() {
                    cx.stop_propagation();
                    this.leave_draft(cx);
                }
            }))
            // Ctrl+Enter presses the page's button, and Enter on the page itself: with a title
            // taken apart well there is nothing more to say.
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let k = &e.keystroke;
                let page = this.focus.handle.is_focused(window) && !k.modifiers.modified();
                let like = this.draft.as_ref().is_some_and(|d| d.like.is_some());
                if this.draft.is_some() && k.key == "enter" && (k.modifiers.secondary(cx) || page && like) {
                    cx.stop_propagation();
                    this.save_draft(cx);
                }
            }))
            // Enter on a tick of the rule's page saves the rule.
            .on_action(cx.listener(|this, _: &PressMain, _, cx| {
                if this.draft.is_some() {
                    this.save_draft(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FindTorrent, window, cx| {
                if this.tab == Tab::Items
                    && let Some(i) = &this.inputs
                {
                    i.filter.update(cx, |s, cx| {
                        s.focus(window, cx);
                        s.select_all(window, cx);
                    });
                }
            }))
            .child(card)
            .into_any_element()
    }
}

impl RssView {
    /// The boxes follow the chosen rule and what was asked of them; then whatever asked for the
    /// focus gets it.
    fn fill_boxes(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.draft.as_ref().filter(|_| self.filled != self.page);
        let rule = draft.map(|d| d.rule.clone());
        let name = draft.and_then(|d| d.like.as_ref()).map(|l| l.name.clone());
        if let Some(i) = &self.inputs {
            if self.clear_add {
                self.clear_add = false;
                i.add_url.update(cx, |s, cx| s.set_value("", window, cx));
            }
            if let Some(v) = self.pending_url.take() {
                i.add_url.update(cx, |s, cx| s.set_value(v, window, cx));
            }
            let renamed = self.pending_rename.take();
            let whole = renamed.is_some();
            if let Some(v) = renamed {
                i.rename.update(cx, |s, cx| s.set_value(v, window, cx));
            }
            if self.clear_folder_box {
                self.clear_folder_box = false;
                i.new_folder.update(cx, |s, cx| s.set_value("", window, cx));
            }
            if let Some(r) = &rule {
                {
                    let days = match r.ignore_days {
                        0 => String::new(),
                        n => n.to_string(),
                    };
                    let (s, e) = starts_at(&r.episode_filter).unwrap_or((1, 1));
                    for (s, v) in [
                        (&i.name, r.name.clone()),
                        (&i.must, r.must_contain.clone()),
                        (&i.not, r.must_not_contain.clone()),
                        (&i.episodes, r.episode_filter.clone()),
                        (&i.days, days),
                        (&i.tags, r.tags.join(", ")),
                        (&i.season, s.to_string()),
                        (&i.first, e.to_string()),
                        (&i.like, name.unwrap_or_default()),
                    ] {
                        s.update(cx, |s, cx| s.set_value(v, window, cx));
                    }
                }
                // From here on the boxes speak for this rule.
                self.filled = self.page;
            }
            if let Some(f) = self.focus_next.take().filter(|_| open) {
                let h = match f {
                    Field::AddUrl => i.add_url.clone(),
                    Field::Name => i.name.clone(),
                    Field::Must => i.must.clone(),
                    Field::Not => i.not.clone(),
                    Field::Episodes => i.episodes.clone(),
                    Field::Like => i.like.clone(),
                    Field::Rename => i.rename.clone(),
                    Field::NewFolder => i.new_folder.clone(),
                };
                if f == Field::AddUrl {
                    self.feeds_scroll.scroll_to_bottom();
                }
                window.defer(cx, move |window, cx| {
                    h.update(cx, |s, cx| {
                        s.focus(window, cx);
                        if whole {
                            s.select_all(window, cx);
                        }
                    });
                });
                self.focus_dialog = false;
            }
        }
        if std::mem::take(&mut self.focus_dialog) && open {
            // The articles take the keys: the arrows walk them as soon as the window is open.
            let rows = self.tab == Tab::Items && self.draft.is_none() && !self.order.rows.is_empty();
            let h = if rows { self.walk.focus.clone() } else { self.focus.handle.clone() };
            window.defer(cx, move |window, cx| window.focus(&h, cx));
        }
    }

    /// The two pages.
    fn tabs(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let tab = |id, label, n, t: Tab, cx: &mut Context<Self>| {
            fx_tab(id, label, n, self.tab == t, p).on_click(cx.listener(move |this, _, _, cx| {
                this.tab = t;
                this.add_open = false;
                cx.notify();
            }))
        };
        div()
            .flex_shrink_0()
            .row(4.)
            .border_b_1()
            .border_color(p.line)
            .child(tab("rss-tab-items", L("Items", "Записи"), self.items.len(), Tab::Items, cx))
            .child(tab(
                "rss-tab-rules",
                L("Rules", "Правила"),
                self.rules.as_ref().map_or(0, Vec::len),
                Tab::Rules,
                cx,
            ))
    }

    fn page(&mut self, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let inner = (crate::chrome::room(window).width.as_f32() - 2. * DIALOG_EDGE).min(WINDOW_W) - 2. * 24.;
        if self.draft.is_some() {
            return self.rule_page(inner, window, p, cx);
        }
        match self.tab {
            Tab::Rules => div()
                .flex_1()
                .min_h_0()
                .col()
                .pt(px(12.))
                .child(self.render_rules(window, p, cx))
                .into_any_element(),
            Tab::Items => {
                if let Some(first) = self.instead(window, p, cx) {
                    return div().flex_1().min_h_0().col().pt(px(12.)).child(first).into_any_element();
                }
                let side_w = (232. * super::text_scale().sqrt()).round();
                let side = self.rail(side_w, window, p, cx);
                let main = self.items_pane(inner - side_w - 20., window, p, cx);
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(20.))
                    .child(side)
                    .child(main)
                    .into_any_element()
            }
        }
    }
}
