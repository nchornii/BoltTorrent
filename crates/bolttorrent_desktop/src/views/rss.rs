//! RSS (components/Rss.tsx): feeds, their items and the rules that add matching items to
//! Intake. Feeds, items and rules are read again when `AppModel::rss_rev` changes; a rule being
//! written survives closing the window.
//!
//! The parts it shares with Search (`.fx-*`, `.empty`, `.btn-tint`) are here too.
//!
//! In `rss/`: `draw` (the window), `feeds`, `items`, `rules`, `rule_editor`, `matches`, `more_like`,
//! `parts` (its buttons and tables), `text` (addresses and words).

mod parts;
mod text;
#[cfg(test)]
mod tests;
mod lists;
mod acts;

use std::{cell::RefCell, rc::Rc, time::UNIX_EPOCH};

use chrono::{Datelike as _, Timelike as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, ClipboardItem, Context, Div, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Call, DirLook, FeedOp, Kind, RssFeed, RssItem, RssOptions, RssRule, Source},
    format::local,
    i18n::{L, Lc, Lf},
    model::{AppModel, Gate, ToastAction, ToastTone},
    theme::{self, KeyStop as _, Palette},
    views::{
        dialogs::{DialogFocus, Menus, Shown, glyph_el, input_frame, tip},
        have::Have,
        list::viewport::Lines,
        offers::Walk,
        popup::Popup,
    },
};

pub(crate) use parts::{cell, empty_state, ibtn, text_box, text_scale, th, thead, trow};
use parts::{ed_field, episode_error, expr_error, fx_tab, seg_btn};
pub(crate) use text::{
    full_date, is_hidden, is_web, no_source, open_web, source_error, source_of, unix_now,
};
use text::{bad_address, clone_rule, intervals, is_feed_url, new_rule};

use lists::{
    Entry, Field, Menu, Order, Renaming, Tab, folder_name, follow_feeds, in_folder, tree,
    without_folder,
};
use acts::UNDO_FOR;

// ---- the rules ----------------------------------------------------------------------------

/// Why a rule with chosen feeds takes nothing: none is chosen, or none of them is in the list.
fn feeds_note(r: &RssRule, feeds: &[RssFeed]) -> Option<&'static str> {
    if r.has_no_feeds() {
        return Some(L(
            "No feeds are chosen, so this rule takes nothing. Choose a feed or pick All feeds.",
            "Ленты не выбраны, поэтому правило ничего не берёт. Отметьте ленту или выберите «Все ленты».",
        ));
    }
    (!r.feeds.iter().any(|id| feeds.iter().any(|f| &f.id == id))).then(|| {
        L(
            "None of the selected feeds are available. Add one back or choose another feed.",
            "Выбранных лент нет в списке. Верните ленту или выберите другую.",
        )
    })
}

// ---- the view -----------------------------------------------------------------------------

struct Inputs {
    add_url: Entity<InputState>,
    /// A part of an article's title.
    filter: Entity<InputState>,
    name: Entity<InputState>,
    must: Entity<InputState>,
    not: Entity<InputState>,
    episodes: Entity<InputState>,
    /// The season and the episode a rule starts from.
    season: Entity<InputState>,
    first: Entity<InputState>,
    /// The name in «Качать новые серии».
    like: Entity<InputState>,
    days: Entity<InputState>,
    tags: Entity<InputState>,
    rename: Entity<InputState>,
    new_folder: Entity<InputState>,
    _subs: Vec<Subscription>,
}

pub struct RssView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    presence: Shown<()>,
    inputs: Option<Inputs>,
    shown: bool,
    /// Bumped when the window closes: late answers to an earlier opening are dropped.
    era: u64,
    /// The `rss_rev` the feeds were last read at.
    rev: u64,
    feeds: Option<Vec<RssFeed>>,
    items: Vec<RssItem>,
    rules: Option<Vec<RssRule>>,
    /// The feed whose items are shown; None: all.
    feed: Option<String>,
    tab: Tab,
    /// The rule being written, or read closely: a page of its own over both others.
    draft: Option<Draft>,
    /// Counts the pages opened: the boxes are filled anew for each.
    page: u64,
    /// The folder a rule saves to and what the disk says of it, for the page it was asked on.
    disk: RefCell<(u64, String, Option<DirLook>)>,
    filled: u64,
    /// A refresh under way: Some(None) for all feeds.
    refreshing: Option<Option<String>>,
    /// The feed whose removal is being confirmed.
    confirm: Option<String>,
    /// What the draft takes now: the rule as it was asked about, and the ids.
    matches: Option<(RssRule, Vec<String>)>,
    /// Counts the changes of the draft: only the answer to the last one is taken.
    asked: u64,
    /// Rules read from qBittorrent's file, until it is said how they are added.
    imported: Option<Vec<RssRule>>,
    /// The settings that stop every rule.
    options: Option<RssOptions>,
    failed: bool,
    add_err: Option<String>,
    adding: bool,
    /// The box for a new feed's address is open.
    add_open: bool,
    /// What the box starts with, put in on the next frame.
    pending_url: Option<String>,
    /// A feed was added: its box is emptied on the next frame.
    clear_add: bool,
    focus_next: Option<Field>,
    menus: Menus,
    ed_scroll: ScrollHandle,
    rules_scroll: ScrollHandle,
    feeds_scroll: ScrollHandle,
    items_scroll: ScrollHandle,
    item_lines: Lines,
    /// Every folder of the feed list, in the user's order.
    folders: Vec<String>,
    /// The folder whose items are shown (then `feed` is None).
    folder: Option<String>,
    renaming: Option<Renaming>,
    /// The box for a new folder is open.
    adding_folder: bool,
    /// The name the rename box starts with, put in on the next frame.
    pending_rename: Option<String>,
    /// A folder was made: its box is emptied on the next frame.
    clear_folder_box: bool,
    /// A box in the feed list went away (renamed, made, cancelled): the dialog takes the focus
    /// back on the next frame, so Esc and the keys keep reaching it.
    focus_dialog: bool,
    /// A folder «Убрать папку» was pressed on: drawn as gone (its feeds a level up), removed
    /// when its toast's «Вернуть» has had its time, and the number of that press.
    folder_going: Option<(String, u64)>,
    goings: u64,
    /// The feed or folder under the pointer: it shows the button of its menu.
    hovered_feed: Option<String>,
    /// The chosen article and the one under the pointer.
    walk: Walk,
    popup: Option<Popup>,
    menu: Menu,
    /// Where it was opened: a second menu comes in its place.
    menu_at: Point<Pixels>,
    /// The torrents of the list, to tell what is there already.
    have: Have,
    order: Order,
    /// Counts the readings of `items`.
    items_rev: u64,
    /// The window has just opened: once the feeds are read, the articles get the keys.
    greet: bool,
    /// `--rss more`.
    like_first: bool,
    /// The page was opened from a search result: leaving it leads back there.
    from_search: bool,
}

impl RssView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        // A folder that only waits for its «Undo» to pass goes before the app does.
        cx.on_app_quit(|this, cx| {
            let call = this.folder_going.take().map(|(path, _)| {
                let b = this.model.read(cx).backend();
                b.rss_feed_op(FeedOp::RemoveFolder(path))
            });
            async move {
                if let Some(call) = call {
                    let _ = call.await;
                }
            }
        })
        .detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            presence: Shown::default(),
            inputs: None,
            shown: false,
            era: 0,
            rev: 0,
            feeds: None,
            items: Vec::new(),
            rules: None,
            feed: None,
            tab: Tab::Items,
            draft: None,
            page: 0,
            disk: RefCell::default(),
            filled: 0,
            refreshing: None,
            confirm: None,
            matches: None,
            asked: 0,
            imported: None,
            options: None,
            failed: false,
            add_err: None,
            adding: false,
            add_open: false,
            pending_url: None,
            clear_add: false,
            focus_next: None,
            menus: Menus::default(),
            ed_scroll: ScrollHandle::new(),
            rules_scroll: ScrollHandle::new(),
            feeds_scroll: ScrollHandle::new(),
            items_scroll: ScrollHandle::new(),
            item_lines: Lines::default(),
            folders: Vec::new(),
            folder: None,
            renaming: None,
            adding_folder: false,
            pending_rename: None,
            clear_folder_box: false,
            focus_dialog: false,
            folder_going: None,
            goings: 0,
            hovered_feed: None,
            walk: Walk::new(cx),
            popup: None,
            menu: Menu::Item(0),
            menu_at: Point::default(),
            have: Have::default(),
            order: Order::default(),
            items_rev: 0,
            greet: false,
            like_first: false,
            from_search: false,
        }
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.is_some() {
            return;
        }
        let add_url = cx.new(|cx| InputState::new(window, cx).placeholder("https://\u{2026}/rss"));
        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L("Filter by name", "Фильтр по названию"))
        });
        let name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L(
                "For example, Fedora releases",
                "Например, выпуски Fedora",
            ))
        });
        let must = cx.new(|cx| InputState::new(window, cx).placeholder("fedora workstation"));
        let not = cx.new(|cx| InputState::new(window, cx).placeholder("beta|rc"));
        let episodes = cx.new(|cx| InputState::new(window, cx).placeholder("1x2;8-15;5;30-;"));
        let number = |window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .validate(|s, _| s.len() <= 4 && s.chars().all(|c| c.is_ascii_digit()))
            })
        };
        let season = number(window, cx);
        let first = number(window, cx);
        let like = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L("Part of the name", "Часть названия"))
        });
        // Whole days only: a letter typed or pasted here is refused instead of reading as 0.
        let days = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("0")
                .validate(|s, _| s.len() <= 5 && s.chars().all(|c| c.is_ascii_digit()))
        });
        let tags =
            cx.new(|cx| InputState::new(window, cx).placeholder(L("series, hd", "сериал, hd")));
        let rename = cx.new(|cx| InputState::new(window, cx));
        let new_folder = cx
            .new(|cx| InputState::new(window, cx).placeholder(L("Folder name", "Название папки")));
        let subs = vec![
            cx.subscribe(&episodes, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().to_string();
                    this.edit_rule(cx, move |r| {
                        let changed = r.episode_filter != v;
                        r.episode_filter = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&days, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().trim().parse::<u32>().unwrap_or(0);
                    this.edit_rule(cx, move |r| {
                        let changed = r.ignore_days != v;
                        r.ignore_days = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&tags, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v: Vec<String> = s
                        .read(cx)
                        .value()
                        .split(',')
                        .map(|t| t.trim().to_owned())
                        .filter(|t| !t.is_empty())
                        .collect();
                    this.edit_rule(cx, move |r| {
                        let changed = r.tags != v;
                        r.tags = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&rename, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::PressEnter { .. } => {
                    this.commit_rename(cx);
                    this.focus_dialog = true;
                }
                InputEvent::Blur => {
                    this.renaming = None;
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe(&new_folder, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::PressEnter { .. } => {
                    this.commit_new_folder(cx);
                    this.focus_dialog = true;
                }
                InputEvent::Blur => {
                    this.adding_folder = false;
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe(&add_url, |this, s, ev: &InputEvent, cx| match ev {
                InputEvent::PressEnter { .. } => this.submit_feed(cx),
                InputEvent::Change if this.add_err.take().is_some() => cx.notify(),
                // Left empty, the box goes back to its button.
                InputEvent::Blur if !this.adding && s.read(cx).value().trim().is_empty() => {
                    this.add_open = false;
                    this.add_err = None;
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe(&season, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    this.start_typed(cx);
                }
            }),
            cx.subscribe(&first, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    this.start_typed(cx);
                }
            }),
            cx.subscribe(&like, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    this.like_changed(cx);
                }
            }),
            cx.subscribe(&filter, |_, _, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    cx.notify();
                }
            }),
            cx.subscribe(&name, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().to_string();
                    this.edit_rule(cx, move |r| {
                        let changed = r.name != v;
                        r.name = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&must, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().to_string();
                    this.edit_rule(cx, move |r| {
                        let changed = r.must_contain != v;
                        r.must_contain = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&not, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().to_string();
                    this.edit_rule(cx, move |r| {
                        let changed = r.must_not_contain != v;
                        r.must_not_contain = v;
                        changed
                    });
                }
            }),
        ];
        self.inputs = Some(Inputs {
            add_url,
            filter,
            name,
            must,
            not,
            episodes,
            season,
            first,
            like,
            days,
            tags,
            rename,
            new_folder,
            _subs: subs,
        });
    }
}

mod draw;
mod feeds;
mod items;
mod matches;
mod more_like;
mod rule_editor;
mod rules;
#[cfg(test)]
pub(crate) mod ui_tests;

use rules::Draft;
