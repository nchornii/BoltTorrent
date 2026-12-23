//! The rules: a list where each says in words what it takes, with its switch; and the rule being
//! written, which has a page of its own (`rule_editor`, `more_like`) and is kept only with that
//! page's button: a rule that is kept starts downloading at once.

use bolttorrent_services::release::Release;
use gpui_kit::{
    AnyElement, AsyncApp, ClickEvent, Context, Div, FontWeight, InteractiveElement as _,
    IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _, PathPromptOptions,
    SharedString, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};
use std::rc::Rc;

use super::{
    Field, Menu, RssView, Tab, UNDO_FOR, clone_rule, empty_state, episode_error, expr_error, ibtn,
    more_like::{Like, takes}, new_rule, text_scale, unix_now,
};
use crate::views::after::After as _;
use crate::{
    api::{RssItem, RssOptions, RssRule},
    format::ago,
    i18n::{L, Lf},
    model::{AppModel, LikeFrom, NewFeed, ToastAction, ToastTone},
    theme::{self, KeyStop as _, Words as _, Palette, glyph},
    views::{
        dialogs::{Btn, Size, btn, glyph_el, scroll_thumb, wait},
        popup::{self, Item},
        settings::ui::switch_at,
    },
};

/// A rule being written.
pub(super) struct Draft {
    pub rule: RssRule,
    /// As it is kept now; None: a new one.
    pub base: Option<RssRule>,
    /// Made of a title: the page shows its parts instead of the rule's boxes.
    pub like: Option<Like>,
    pub err: RuleErr,
    /// How its series is chosen, whatever the filter says now.
    pub series: Series,
    /// Its feed is made when it is kept: a search of an indexer.
    pub search: Option<Search>,
    /// It is being kept.
    pub busy: bool,
}

/// A search that becomes the rule's feed, and what that feed has: read before the feed is made, so
/// that the page counts what the button downloads and not what the search for one episode found.
pub(super) struct Search {
    pub feed: NewFeed,
    pub look: Look,
}

pub(super) enum Look {
    /// Not asked yet.
    Not,
    Asked,
    Has(Vec<RssItem>),
    /// It did not answer, and why.
    Failed(String),
}

impl Search {
    /// What the feed has, once that is known.
    pub fn items(&self) -> Option<&[RssItem]> {
        match &self.look {
            Look::Has(items) => Some(items),
            _ => None,
        }
    }
}

/// Which episodes a rule takes, as its page asks it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Series {
    All,
    From,
    /// The filter as it is written: `1x2;8-15;`.
    Own,
}

impl Series {
    pub fn of(filter: &str) -> Series {
        match filter.trim() {
            "" => Series::All,
            f if starts_at(f).is_some() => Series::From,
            _ => Series::Own,
        }
    }
}

/// "1x5-;" → season 1, episode 5: the filter that only says where to start.
pub(super) fn starts_at(filter: &str) -> Option<(u32, u32)> {
    let (s, e) = filter.trim().split_once(['x', 'X'])?;
    Some((s.parse().ok()?, e.strip_suffix("-;")?.parse().ok()?))
}

impl Draft {
    pub fn new(rule: RssRule, base: Option<RssRule>) -> Self {
        let series = Series::of(&rule.episode_filter);
        Self { rule, base, like: None, err: RuleErr::default(), series, search: None, busy: false }
    }

    /// Made of a title, and the box of its name is empty: it would take any series.
    pub fn nameless(&self) -> bool {
        self.like.is_some() && self.rule.name.is_empty()
    }

    /// What it would download is not known: its feed has not said yet what it has.
    pub fn unread(&self) -> bool {
        self.search.as_ref().is_some_and(|s| s.items().is_none())
    }

    /// Something of the person's own is on the page.
    pub fn worth_keeping(&self) -> bool {
        self.changed() && self.like.as_ref().is_none_or(|l| l.touched)
    }

    pub fn changed(&self) -> bool {
        match &self.base {
            Some(b) => *b != self.rule,
            // A new one with nothing written yet.
            None => self.like.is_some() || !self.rule.name.trim().is_empty() || !self.rule.must_contain.trim().is_empty(),
        }
    }
}

/// What a rule's fields say is wrong (the red lines under them).
#[derive(Clone, Default, Debug, PartialEq)]
pub(super) struct RuleErr {
    pub name: Option<String>,
    pub must: Option<String>,
    pub not: Option<String>,
    pub episodes: Option<String>,
}

impl RuleErr {
    pub fn any(&self) -> bool {
        self.name.is_some() || self.must.is_some() || self.not.is_some() || self.episodes.is_some()
    }
}

/// What keeps a rule from being kept. One that is off may keep an expression that cannot be read
/// here (it came from qBittorrent): its box says so.
pub(super) fn validate(r: &RssRule) -> RuleErr {
    let wide = r.enabled && r.feeds.is_empty() && r.must_contain.trim().is_empty() && r.episode_filter.trim().is_empty();
    RuleErr {
        name: r.name.trim().is_empty().then(|| {
            L(
                "Name the rule, for example \u{201c}Fedora releases\u{201d}.",
                "Назовите правило, например «Выпуски Fedora».",
            )
            .to_owned()
        }),
        must: expr_error(&r.must_contain, r.use_regex).filter(|_| r.enabled).or_else(|| {
            wide.then(|| {
                L(
                    "Without words it would download everything from every feed. Write a word or choose the feeds.",
                    "Без слов оно скачает всё подряд из всех лент. Напишите слово или выберите ленты.",
                )
                .to_owned()
            })
        }),
        not: expr_error(&r.must_not_contain, r.use_regex).filter(|_| r.enabled),
        episodes: episode_error(&r.episode_filter).filter(|_| r.enabled),
    }
}

/// An expression or an episode filter of the rule cannot be read here.
fn unreadable(r: &RssRule) -> bool {
    expr_error(&r.must_contain, r.use_regex).is_some()
        || expr_error(&r.must_not_contain, r.use_regex).is_some()
        || episode_error(&r.episode_filter).is_some()
}

/// Imported rules laid over the list: one of the same name is replaced (keeping its id), the
/// others are added at the end.
fn merge_imported(list: &mut Vec<RssRule>, imported: Vec<RssRule>) {
    for mut r in imported {
        match list.iter_mut().find(|x| x.name == r.name) {
            Some(old) => {
                r.id = old.id.clone();
                *old = r;
            }
            None => list.push(r),
        }
    }
}

/// What a rule looks for, for people: a name kept in one piece (`"Open Movie"`, `Open?Movie?s??e`)
/// reads as it is written, one who wrote his own words sees them.
fn words_of(must: &str) -> String {
    static MARK: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)(?:[?*]+s[?*]+e?|[?*]+x|\[0-9\]|\[!0-9\]|[?*])+$").expect("a fixed pattern"));
    let must = must.trim();
    if must.contains('|') || !must.contains(['?', '*', '"']) {
        return must.to_owned();
    }
    let plain = |w: &str| {
        if let Some((name, _)) = bolttorrent_services::rule_name_of(w) {
            return name.to_owned();
        }
        let w = MARK.replace(w, "");
        let w = w.trim_start_matches("[!0-9]");
        w.split(['?', '*']).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
    };
    let words = bolttorrent_services::rule_words(must).into_iter().map(plain);
    // What is left of a number alone ("S[0-9][0-9]", "-?[0-9][0-9]") says nothing.
    words.filter(|w| !matches!(w.as_str(), "" | "S" | "s" | "-" | "\u{2013}")).collect::<Vec<_>>().join(" \u{b7} ")
}

/// The second line of a rule in the list: what it takes, in words.
pub(super) fn rule_line(r: &RssRule) -> String {
    let mut parts = Vec::new();
    if r.has_no_feeds() {
        parts.push(L("no feeds chosen", "ленты не выбраны").to_owned());
    }
    parts.push(match words_of(&r.must_contain) {
        w if w.is_empty() => L("every item", "все записи").to_owned(),
        w => w,
    });
    match starts_at(&r.episode_filter) {
        Some((s, 0)) => parts.push(Lf!("from season {s}", "с сезона {s}")),
        Some((s, e)) => parts.push(Lf!("from S{s:02}E{e:02}", "с S{s:02}E{e:02}")),
        None if !r.episode_filter.trim().is_empty() => {
            parts.push(Lf!(
                "episodes {episode_filter}",
                "серии {episode_filter}",
                episode_filter = r.episode_filter.trim(),
            ))
        }
        None => {}
    }
    let not = r.must_not_contain.trim();
    if !not.is_empty() && not != "s??e" {
        let not = not.replace('|', ", ");
        parts.push(Lf!("without {not}", "кроме {not}"));
    }
    parts.extend(r.category.clone());
    parts.join(" \u{b7} ")
}

impl RssView {
    pub(super) fn load_rules(&mut self, cx: &mut Context<Self>) {
        let start = self.model.update(cx, |m, _| m.rss_start.take());
        let b = self.model.read(cx).backend();
        let call = Box::pin(futures::future::try_join(b.rss_rules(), b.rss_options()));
        let era = self.era;
        self.run(L("Couldn't read the rules", "Не удалось прочитать правила"), call, cx, move |this, r, cx| {
            let Some((rules, options)) = r else { return };
            if this.era != era {
                return;
            }
            let first = rules.first().cloned();
            this.rules = Some(rules);
            this.options = Some(options);
            // The demo opens on the feeds, on the rules (`--rss rules`), on the first of them
            // (`--rss test`), on «Качать новые серии» for the first episode (`--rss more`), or on that of
            // a search result (`--rss found`; `unanswered`: its source is silent).
            if start.is_some() {
                this.draft = None;
                this.tab = Tab::Items;
            }
            match (start.as_deref(), first) {
                (Some("rules"), _) => this.tab = Tab::Rules,
                (Some("test"), Some(r)) => {
                    this.tab = Tab::Rules;
                    this.open_draft(Draft::new(r.clone(), Some(r)), None, cx);
                }
                (Some("more"), _) => this.like_first = true,
                (Some(way @ ("found" | "unanswered")), _) => this.model.update(cx, |m, _| {
                    m.rss_like = Some(LikeFrom {
                        title: "The Lighthouse S01E04 1080p WEB".into(),
                        search: Some(NewFeed {
                            url: format!("http://127.0.0.1:9117/{way}?t=search&q=The+Lighthouse"),
                            name: L("Search: The Lighthouse", "Поиск: The Lighthouse").into(),
                        }),
                        ..Default::default()
                    });
                }),
                _ => {}
            }
        });
    }

    /// Keeps `next` as the rules; `then` runs when that went well. The engine applies them to the
    /// items there are at once.
    pub(super) fn put_rules(
        &mut self,
        next: Vec<RssRule>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let call = self.model.read(cx).backend().rss_set_rules(next.clone());
        self.run(L("Couldn't save the rules", "Не удалось сохранить правила"), call, cx, move |this, ok, cx| {
            if ok.is_none() {
                this.draft.iter_mut().for_each(|d| d.busy = false);
                return this.load_rules(cx);
            }
            // The engine took the episodes it was given; later it keeps its own.
            let kept = next.into_iter().map(|r| RssRule { take_state: false, ..r });
            this.rules = Some(kept.collect());
            then(this, cx);
        });
        cx.notify();
    }

    fn change_rule(&mut self, id: &str, cx: &mut Context<Self>, f: impl FnOnce(&mut RssRule)) {
        let Some(mut next) = self.rules.clone() else { return };
        let Some(r) = next.iter_mut().find(|r| r.id == id) else { return };
        f(r);
        // At once on screen: a switch does not wait for the disk.
        self.rules = Some(next.clone());
        self.put_rules(next, cx, |_, _| {});
    }

    /// The switch of a rule. One that would take everything, or cannot be read, opens instead with
    /// what is wrong: switched on it would download at once.
    fn turn_rule(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        let Some(r) = self.rule_by(id) else { return };
        let next = RssRule { enabled: on, ..r.clone() };
        let err = validate(&next);
        if on && err.any() {
            let mut d = Draft::new(next, Some(r));
            d.err = err;
            return self.open_draft(d, None, cx);
        }
        self.change_rule(id, cx, |r| r.enabled = on);
    }

    pub(super) fn rule_by(&self, id: &str) -> Option<RssRule> {
        self.rules.iter().flatten().find(|r| r.id == id).cloned()
    }

    // ---- the page of a rule --------------------------------------------------------------

    pub(super) fn open_draft(&mut self, d: Draft, focus: Option<Field>, cx: &mut Context<Self>) {
        self.draft = Some(d);
        self.page += 1;
        self.matches = None;
        self.focus_next = focus;
        self.focus_dialog = focus.is_none();
        self.popup = None;
        self.ed_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        self.look(cx);
        self.ask_matches(true, cx);
        cx.notify();
    }

    /// Reads the feed the draft's search will be, unless that is done.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.draft.as_mut().and_then(|d| d.search.as_mut()) else { return };
        if s.items().is_some() {
            return;
        }
        s.look = Look::Asked;
        let url = s.feed.url.clone();
        let call = self.model.read(cx).backend().rss_look(url.clone());
        cx.after(call, move |this, had, cx| {
            let search = this.draft.as_mut().and_then(|d| d.search.as_mut());
            let Some(s) = search.filter(|s| s.feed.url == url && matches!(s.look, Look::Asked)) else {
                return;
            };
            s.look = match had {
                Ok(items) => Look::Has(items),
                Err(e) => Look::Failed(crate::present::human_error(&format!("{e:#}"))),
            };
            this.like_looked();
            this.ask_matches(true, cx);
            cx.notify();
        });
        cx.notify();
    }

    pub(super) fn add_rule(&mut self, cx: &mut Context<Self>) {
        let feed = self.feed.clone().filter(|_| self.tab == Tab::Items);
        self.tab = Tab::Rules;
        self.open_draft(Draft::new(new_rule(feed.as_deref()), None), Some(Field::Name), cx);
    }

    /// The rule being written.
    #[cfg(test)]
    pub(super) fn rule(&self) -> Option<&RssRule> {
        self.draft.as_ref().map(|d| &d.rule)
    }

    /// Changes the rule being written; `f` says whether anything changed (the boxes echo their own
    /// value when a page opens).
    pub(super) fn edit_rule(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut RssRule) -> bool) {
        // The boxes still hold the words of the page before.
        if self.filled != self.page {
            return;
        }
        let Some(d) = self.draft.as_mut() else { return };
        if f(&mut d.rule) {
            d.err = RuleErr::default();
            self.ask_matches(false, cx);
            cx.notify();
        }
    }

    /// The page was opened from a search result: the results come back.
    fn back_to_search(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.from_search) {
            self.model.update(cx, |m, cx| {
                m.open_rss(false, cx);
                m.open_search(true, cx);
            });
        }
    }

    /// «Отмена» and Esc: the rule stays as it was; what was written can be taken back.
    pub(super) fn leave_draft(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.draft.take() else { return };
        self.focus_dialog = true;
        self.back_to_search(cx);
        // Nothing is lost with an untouched page.
        if d.worth_keeping() {
            let weak = cx.entity().downgrade();
            let d = Rc::new(std::cell::RefCell::new(Some(d)));
            let back = ToastAction::new(L("Bring back", "Вернуть"), move |m, cx| {
                let Some(d) = d.borrow_mut().take() else { return };
                m.open_rss(true, cx);
                later(weak.clone(), cx, |this, cx| this.open_draft(d, None, cx));
            });
            self.model.update(cx, |m, cx| {
                let said = L("The rule stays as it was", "Правило осталось как было").to_owned();
                m.toast(said, ToastTone::Info, Some(UNDO_FOR), Some(back), cx);
            });
        }
        cx.notify();
    }

    /// The page's button: the rule is kept, and what it takes now is downloaded.
    pub(super) fn save_draft(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.draft.as_mut() else { return };
        d.err = validate(&d.rule);
        // Without a name nothing else of the page counts, and its box is on it.
        if d.err.name.is_some() && d.like.is_some() {
            self.focus_next = Some(Field::Like);
            return cx.notify();
        }
        if d.err.any() {
            self.focus_next = Some(match &d.err {
                e if e.name.is_some() => Field::Name,
                e if e.must.is_some() => Field::Must,
                e if e.not.is_some() => Field::Not,
                _ => Field::Episodes,
            });
            // The parts of a title have no box for what is wrong: the whole rule has.
            if d.like.take().is_some() {
                self.page += 1;
            }
            return cx.notify();
        }
        if d.unread() || d.busy {
            return;
        }
        d.busy = true;
        let rule = RssRule { name: d.rule.name.trim().to_owned(), ..d.rule.clone() };
        let Some(s) = &d.search else {
            return self.keep_draft(rule, None, cx);
        };
        // The search it was found with becomes its feed first, unless it is one already.
        if let Some(f) = self.feeds.iter().flatten().find(|f| f.url == s.feed.url) {
            return self.keep_draft(RssRule { feeds: vec![f.id.clone()], ..rule }, None, cx);
        }
        let call = self.model.read(cx).backend().rss_add_feed(s.feed.url.clone(), Some(s.feed.name.clone()));
        self.run(L("Couldn't add the feed", "Не удалось добавить ленту"), call, cx, move |this, id, cx| match id {
            Some(id) => this.keep_draft(RssRule { feeds: vec![id.clone()], ..rule }, Some(id), cx),
            None => this.draft.iter_mut().for_each(|d| d.busy = false),
        });
        cx.notify();
    }

    /// The draft's rule goes into the list, and the page is left. `made`: the feed made for it, which
    /// «Отменить» takes along.
    fn keep_draft(&mut self, rule: RssRule, made: Option<String>, cx: &mut Context<Self>) {
        let Some(d) = self.draft.as_ref() else { return };
        let (new, like) = (d.base.is_none(), d.like.is_some());
        let mut next = self.rules.clone().unwrap_or_default();
        match next.iter_mut().find(|r| r.id == rule.id) {
            Some(r) => *r = rule.clone(),
            None => next.push(rule.clone()),
        }
        self.put_rules(next, cx, move |this, cx| {
            this.draft = None;
            this.focus_dialog = true;
            this.back_to_search(cx);
            let name = rule.name.clone();
            let said = match (new, like) {
                (_, true) => Lf!(
                    "\u{201c}{name}\u{201d}: new ones will download by themselves",
                    "«{name}»: новые скачаются сами",
                ),
                (true, _) => Lf!("Rule \u{201c}{name}\u{201d} added", "Правило «{name}» добавлено"),
                _ => Lf!("Rule \u{201c}{name}\u{201d} saved", "Правило «{name}» сохранено"),
            };
            let undo = new.then(|| this.undo(rule.id.clone(), made, cx));
            this.model.update(cx, |m, cx| m.toast(said, ToastTone::Ok, None, undo, cx));
        });
    }

    /// «Отменить» for a rule just made: it goes, and the feed made with it; what it has added stays
    /// in the list.
    fn undo(&self, id: String, made: Option<String>, cx: &mut Context<Self>) -> ToastAction {
        let weak = cx.entity().downgrade();
        ToastAction::undo(move |_, cx| {
            let (id, made) = (id.clone(), made.clone());
            later(weak.clone(), cx, move |this, cx| {
                let mut next = this.rules.clone().unwrap_or_default();
                next.retain(|r| r.id != id);
                this.put_rules(next, cx, move |this, cx| {
                    // Another rule may read it by now.
                    let Some(feed) = made.filter(|f| !this.rules.iter().flatten().any(|r| r.feeds.contains(f))) else {
                        return;
                    };
                    let call = this.model.read(cx).backend().rss_remove_feed(&feed);
                    this.run(L("Couldn't remove the feed", "Не удалось удалить ленту"), call, cx, |_, _, _| {});
                });
            });
        })
    }

    /// The rule goes at once; its toast gives it back in its place, with what it remembers.
    fn delete_rule(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(mut next) = self.rules.clone() else { return };
        let Some(i) = next.iter().position(|r| r.id == id) else { return };
        let gone = RssRule { take_state: true, ..next.remove(i) };
        let name = gone.name.clone();
        let weak = cx.entity().downgrade();
        let back = ToastAction::new(L("Bring back", "Вернуть"), move |_, cx| {
            let gone = gone.clone();
            later(weak.clone(), cx, move |this, cx| {
                let mut next = this.rules.clone().unwrap_or_default();
                if !next.iter().any(|r| r.id == gone.id) {
                    next.insert(i.min(next.len()), gone);
                    this.put_rules(next, cx, |_, _| {});
                }
            });
        });
        self.rules = Some(next.clone());
        self.put_rules(next, cx, move |this, cx| {
            let said = Lf!("Rule \u{201c}{name}\u{201d} removed", "Правило «{name}» удалено");
            this.model.update(cx, |m, cx| m.toast(said, ToastTone::Info, Some(UNDO_FOR), Some(back), cx));
        });
    }

    fn clone_of(&mut self, id: &str, cx: &mut Context<Self>) {
        let (Some(r), Some(rules)) = (self.rule_by(id), &self.rules) else { return };
        let copy = clone_rule(&r, rules);
        self.open_draft(Draft::new(copy, None), Some(Field::Name), cx);
    }

    // ---- qBittorrent's file --------------------------------------------------------------

    /// Saves the rules as qBittorrent's `download_rules.json`.
    fn export_rules(&mut self, cx: &mut Context<Self>) {
        let Some(rules) = self.rules.clone() else { return };
        let dir = crate::views::dialogs::downloads_dir();
        let rx = cx.prompt_for_new_path(&dir, Some("download_rules.json"));
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let what = L("Couldn't export the rules", "Не удалось сохранить правила");
            let to = match rx.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(e)) => {
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let task = model.update(cx, |m, cx| {
                let call = m.backend().rss_rules_to_qb(rules);
                m.act(what, call, cx)
            });
            let Some(text) = task.await else { return };
            match std::fs::write(&to, text) {
                Ok(()) => {
                    let _ = this.update(cx, |this, cx| {
                        let shown = to.display().to_string();
                        this.toast(
                            Lf!(
                                "Rules saved for qBittorrent: {shown}",
                                "Правила сохранены для qBittorrent: {shown}",
                            ),
                            cx,
                        );
                    });
                }
                Err(e) => {
                    let e = anyhow::Error::from(e);
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                }
            }
        })
        .detach();
    }

    /// Reads a qBittorrent rules file; how its rules are added is asked over the list.
    fn import_rules(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let what = L("Couldn't import the rules", "Не удалось загрузить правила");
            let path = match rx.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(p) => p,
                    None => return,
                },
                Ok(Err(e)) => {
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    let e = anyhow::Error::from(e);
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
            };
            let task = model.update(cx, |m, cx| {
                let call = m.backend().rss_rules_from_qb(text);
                m.act(what, call, cx)
            });
            let Some(rules) = task.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.tab = Tab::Rules;
                this.imported = Some(rules);
                cx.notify();
            });
        })
        .detach();
    }

    fn take_imported(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(mut rules) = self.imported.take() else { return };
        for r in &mut rules {
            let whole = !validate(&RssRule { enabled: true, ..r.clone() }).any();
            r.enabled &= on && whole;
        }
        let mut next = self.rules.clone().unwrap_or_default();
        merge_imported(&mut next, rules);
        self.put_rules(next, cx, |_, _| {});
    }

    fn set_options(&mut self, next: RssOptions, cx: &mut Context<Self>) {
        let call = self.model.read(cx).backend().set_rss_options(next.clone());
        self.options = Some(next);
        self.run(L("Couldn't save the settings", "Не удалось сохранить настройки"), call, cx, |this, ok, cx| {
            if ok.is_none() {
                this.load_rules(cx);
            }
        });
        cx.notify();
    }

    // ---- drawing --------------------------------------------------------------------------

    /// Settings → RSS stop every rule: it is said where the rules are, with the way out.
    pub(super) fn stopped_note(&self, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let o = self.options.as_ref()?;
        let text = match (o.auto_download, o.fetching) {
            (true, true) => return None,
            (false, _) => L(
                "No rule downloads now: that is switched off in Settings \u{2192} RSS.",
                "Сейчас правила ничего не качают: это выключено в настройках RSS.",
            ),
            _ => L(
                "Feeds aren't checked by themselves, so rules see only what you check by hand.",
                "Ленты сами не проверяются, поэтому правила видят только то, что вы проверили вручную.",
            ),
        };
        let on = RssOptions { auto_download: true, fetching: true, ..o.clone() };
        Some(
            note(p.amber, glyph::WARNING, text, p).child(
                btn("rr-on", Btn::Ghost, Size::Sm, None, L("Switch on", "Включить"), false, p)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_options(on.clone(), cx))),
            ),
        )
    }

    pub(super) fn render_rules(&self, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(rules) = &self.rules else {
            return wait("rss-rwait", L("Reading the rules\u{2026}", "Читаем правила\u{2026}"), p).into_any_element();
        };
        let asked = self.imported.as_ref().map(|new| {
            let n = new.len();
            note(
                p.k,
                glyph::IMPORT,
                Lf!(
                    "Rules in the file: {n}. Those that are on start downloading at once.",
                    "Правил в файле: {n}. Включённые начнут качать сразу.",
                ),
                p,
            )
            .child(
                btn("rr-imp-on", Btn::Primary, Size::Sm, None, L("Add", "Добавить"), false, p)
                    .on_click(cx.listener(|this, _, _, cx| this.take_imported(true, cx))),
            )
            .child(
                btn("rr-imp-off", Btn::Ghost, Size::Sm, None, L("Add switched off", "Добавить выключенными"), false, p)
                    .on_click(cx.listener(|this, _, _, cx| this.take_imported(false, cx))),
            )
            .child(
                btn("rr-imp-no", Btn::Quiet, Size::Sm, None, L("Cancel", "Отмена"), false, p).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.imported = None;
                        cx.notify();
                    },
                )),
            )
        });
        if rules.is_empty() && asked.is_none() {
            let ways = div()
                .flex()
                .gap(px(8.))
                .child(
                    btn("rr-empty-add", Btn::Primary, Size::Md, Some(glyph::ADD), L("New rule", "Новое правило"), false, p)
                        .on_click(cx.listener(|this, _, _, cx| this.add_rule(cx))),
                )
                .child(
                    btn(
                        "rr-empty-import",
                        Btn::Ghost,
                        Size::Md,
                        Some(glyph::IMPORT),
                        L("From qBittorrent\u{2026}", "Из qBittorrent\u{2026}"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.import_rules(cx))),
                );
            return empty_state(
                glyph::FILTER,
                L("No rules yet", "Правил пока нет"),
                L(
                    "A rule downloads new items by itself. The easiest way to make one: in Items, press the right button on an episode and choose \u{201c}Download new episodes\u{201d}.",
                    "Правило само качает новинки. Проще всего так: в «Записях» нажмите на серию правой кнопкой и выберите «Качать новые серии».",
                ),
                Some(ways.into_any_element()),
                p,
            )
            .into_any_element();
        }
        let head = div()
            .flex_shrink_0()
            .h(px(32.))
            .mb(px(8.))
            .row(8.)
            .child(
                div()
                    .rest()
                    .text(12., 16.)
                    .text_color(p.text_3)
                    .child(L(
                        "Rules download new items by themselves while BoltTorrent runs. The first that fits takes the item.",
                        "Правила сами качают новинки, пока BoltTorrent работает. Запись берёт первое подходящее.",
                    )),
            )
            .child(
                btn("rr-add", Btn::Ghost, Size::Sm, Some(glyph::ADD), L("New rule", "Новое правило"), false, p)
                    .debug_selector(|| "rr-add".into())
                    .on_click(cx.listener(|this, _, _, cx| this.add_rule(cx))),
            )
            .child(
                ibtn("rr-more", glyph::MORE, 28., L("Import and export", "Импорт и экспорт"), false, p).on_click(
                    cx.listener(|this, e: &ClickEvent, window, cx| {
                        this.open_menu(Menu::Rules, e.position(), false, window, cx)
                    }),
                ),
            );
        let mut list = div()
            .id("rr-list")
            .track_scroll(&self.rules_scroll)
            .key_scroll(&self.rules_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .col()
            .border_t_1()
            .border_color(p.line);
        for (i, r) in rules.iter().enumerate() {
            list = list.child(self.rule_row(i, r, window, p, cx));
        }
        div()
            .flex_1()
            .min_h_0()
            .col()
            .children(self.stopped_note(p, cx))
            .children(asked)
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .col()
                    .child(list)
                    .children(scroll_thumb(&self.rules_scroll, p.line_2)),
            )
            .into_any_element()
    }

    fn rule_row(&self, i: usize, r: &RssRule, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let (a, b, c, d) = (r.id.clone(), r.id.clone(), r.id.clone(), r.id.clone());
        let (on, broken) = (r.enabled, unreadable(r));
        let (hover, press) = (p.raise, p.raise_3);
        let name = match r.name.trim() {
            "" => L("Unnamed rule", "Правило без названия").to_owned(),
            n => n.to_owned(),
        };
        let last = match r.last_match {
            Some(t) => Lf!("last download {when}", "последняя загрузка {when}", when = ago(t, unix_now())),
            None => L("nothing downloaded yet", "ещё ничего не скачало").to_owned(),
        };
        let line = if broken {
            L("One of its expressions can't be read", "Одно из его условий не читается").to_owned()
        } else {
            rule_line(r)
        };
        div()
            .id(("rr-item", i))
            .debug_selector(move || format!("rr-item-{i}"))
            .flex_shrink_0()
            .row(14.)
            .px(px(10.))
            .py(px(8.))
            .border_b_1()
            .border_color(p.line)
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(press))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(r) = this.rule_by(&a) {
                    this.open_draft(Draft::new(r.clone(), Some(r)), None, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.open_menu(Menu::Rule(b.clone()), e.position, false, window, cx)
                }),
            )
            .child(
                div()
                    .id(SharedString::from(format!("rr-on-{i}")))
                    .debug_selector(move || format!("rr-on-{i}"))
                    .rounded_full()
                    .cursor_pointer()
                    .key_stop()
                    .child(switch_at(format!("rr-{}", r.id), on, p, window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.turn_rule(&c, !on, cx)
                    })),
            )
            .child(
                div()
                    .rest()
                    .col()
                    .child(
                        div()
                            .truncate()
                            .text(13., 18.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if on { p.text } else { p.text_3 })
                            .child(name),
                    )
                    .child(
                        div()
                            .truncate()
                            .text(12., 16.)
                            .text_color(if broken { p.amber } else { p.text_3 })
                            .child(line),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(px(200. * text_scale()))
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(last),
            )
            .child(
                ibtn(SharedString::from(format!("rr-m-{i}")), glyph::MORE, 28., L("More", "Ещё"), false, p).on_click(
                    cx.listener(move |this, e: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_menu(Menu::Rule(d.clone()), e.position(), false, window, cx)
                    }),
                ),
            )
            .into_any_element()
    }

    pub(super) fn rule_menu(&self, id: &str) -> Vec<Option<Item<Self>>> {
        let Some(r) = self.rule_by(id) else {
            return Vec::new();
        };
        let (a, b, c, d) = (id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned());
        let on = r.enabled;
        let (g, words) = if on {
            (glyph::PAUSE, L("Switch off", "Выключить"))
        } else {
            (glyph::PLAY, L("Switch on", "Включить"))
        };
        vec![
            Some(popup::item("rr-m-edit", glyph::EDIT, L("Change\u{2026}", "Изменить\u{2026}"), move |t: &mut Self, _, cx| {
                if let Some(r) = t.rule_by(&a) {
                    t.open_draft(Draft::new(r.clone(), Some(r)), None, cx);
                }
            })),
            Some(popup::item("rr-m-on", g, words, move |t: &mut Self, _, cx| t.turn_rule(&b, !on, cx))),
            Some(popup::item("rr-m-clone", glyph::COPY, L("Make a copy\u{2026}", "Сделать копию\u{2026}"), move |t: &mut Self, _, cx| {
                t.clone_of(&c, cx)
            })),
            None,
            Some(popup::item("rr-m-del", glyph::DELETE, L("Remove the rule", "Удалить правило"), move |t: &mut Self, _, cx| {
                t.delete_rule(&d, cx)
            })
            .danger()),
        ]
    }

    pub(super) fn rules_menu(&self) -> Vec<Option<Item<Self>>> {
        let none = self.rules.as_ref().is_none_or(Vec::is_empty);
        vec![
            Some(popup::item(
                "rr-m-import",
                glyph::IMPORT,
                L("Import qBittorrent's rules\u{2026}", "Загрузить правила qBittorrent\u{2026}"),
                |t: &mut Self, _, cx| t.import_rules(cx),
            )),
            Some(popup::item(
                "rr-m-export",
                glyph::EXPORT,
                L("Save them for qBittorrent\u{2026}", "Сохранить для qBittorrent\u{2026}"),
                |t: &mut Self, _, cx| t.export_rules(cx),
            )
            .off(none)),
        ]
    }

    /// The release the first item with an episode is (`--rss more`).
    pub(super) fn like_first_item(&mut self, cx: &mut Context<Self>) {
        let free = |x: &&crate::api::RssItem| {
            let episode = matches!(release(&x.title).kind, bolttorrent_services::release::Kind::Episodes { .. });
            let feeds = [x.feed_id.clone()];
            episode && !x.downloaded && !self.rules.iter().flatten().any(|r| takes(r, &x.title, &feeds))
        };
        let found = self.items.iter().find(free);
        if let Some(id) = found.map(|x| x.id.clone()) {
            self.more_like(&id, cx);
        }
    }
}

/// What a toast's button does to the window: once the model that runs it is let go, as the window
/// asks the model in its turn.
fn later(
    view: WeakEntity<RssView>,
    cx: &mut Context<AppModel>,
    f: impl FnOnce(&mut RssView, &mut Context<RssView>) + 'static,
) {
    cx.defer(move |cx| {
        let _ = view.update(cx, f);
    });
}

pub(super) fn release(title: &str) -> Release {
    bolttorrent_services::release::parse(title)
}

/// A line over a page: an icon, words, and room for buttons after them.
pub(super) fn note(color: gpui_kit::Hsla, g: char, text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(8.))
        .mb(px(10.))
        .rounded(theme::r(8.))
        .bg(color.opacity(0.12))
        .text(12., 17.)
        .text_color(color)
        .child(glyph_el(g, 16.))
        .child(div().flex_1().min_w(px(200.)).text_color(p.text).child(text.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    fn rule(name: &str, must: &str, not: &str) -> RssRule {
        RssRule {
            id: format!("r-{name}"),
            name: name.into(),
            must_contain: must.into(),
            must_not_contain: not.into(),
            ..new_rule(None)
        }
    }

    #[test]
    fn a_rule_needs_a_name_words_or_feeds_and_expressions_that_read() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        assert!(!validate(&rule("Fedora", "fedora", "beta")).any());
        assert!(validate(&rule("  ", "x", "")).name.is_some());
        let broken = rule("Bad", "/(/", "/[/");
        let e = validate(&broken);
        assert!(e.must.is_some() && e.not.is_some());
        // Everything of every feed is never what one wants; everything of a chosen feed may be.
        assert!(validate(&rule("All", "", "")).must.is_some());
        assert!(!validate(&RssRule { feeds: vec!["f".into()], ..rule("Mine", "", "") }).any());
        // Switched off, it keeps its expression.
        let off = RssRule { enabled: false, ..broken };
        assert!(!validate(&off).any() && unreadable(&off));
        assert!(validate(&RssRule { episode_filter: "s1e2".into(), ..rule("E", "x", "") }).episodes.is_some());
    }

    #[test]
    fn a_rule_says_what_it_takes() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let line = |must: &str, not: &str, eps: &str| {
            rule_line(&RssRule { episode_filter: eps.into(), category: Some("Series".into()), ..rule("R", must, not) })
        };
        assert_eq!(line("Open?Movie?S??E 1080p", "", "1x5-;"), "Open Movie · 1080p · from S01E05 · Series");
        assert_eq!(line("Open?Movie??x?? 720p", "", "2x0-;"), "Open Movie · 720p · from season 2 · Series");
        assert_eq!(line(r#""Open Movie" 1080p"#, "", "1x5-;"), "Open Movie · 1080p · from S01E05 · Series");
        assert_eq!(line(r#""Mr. Lamp"S[0-9][0-9] WEB?DL"#, "s??e", ""), "Mr. Lamp · WEB DL · Series");
        assert_eq!(line(r#""Тед" S[0-9][0-9] 720p"#, "s??e", ""), "Тед · 720p · Series");
        assert_eq!(line("fedora workstation", "beta|rc", ""), "fedora workstation · without beta, rc · Series");
        assert_eq!(line("Fedora?Workstation?[0-9] x86_64", "", ""), "Fedora Workstation · x86_64 · Series");
        assert_eq!(line("Открытое?кино Сезон??1[!0-9]", "", ""), "Открытое кино · Сезон 1 · Series");
        assert_eq!(line("Open?Movie?S??", "s??e", ""), "Open Movie · Series", "a pack's own condition is not said");
        assert_eq!(line("", "", "1x2;8-15;"), "every item · episodes 1x2;8-15; · Series");
        let none = RssRule { feeds: vec![bolttorrent_services::NO_FEEDS.into()], ..rule("R", "x", "") };
        assert_eq!(rule_line(&none), "no feeds chosen · x");
    }

    #[test]
    fn where_a_series_starts_is_read_from_the_filter() {
        assert_eq!(starts_at("1x5-;"), Some((1, 5)));
        assert_eq!(starts_at(" 12x0-; "), Some((12, 0)));
        for other in ["", "1x5;", "1x5-8;", "1x2;5-;", "x-;"] {
            assert_eq!(starts_at(other), None, "{other}");
        }
        assert_eq!(Series::of(""), Series::All);
        assert_eq!(Series::of("1x5-;"), Series::From);
        assert_eq!(Series::of("1x5;"), Series::Own);
    }

    #[test]
    fn imported_rules_replace_those_of_their_name() {
        let a = rule("Show", "show", "");
        let mut list = vec![a.clone()];
        let imported = RssRule { id: "new".into(), ..rule("Show", "other", "") };
        merge_imported(&mut list, vec![imported, rule("New", "x", "")]);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].id.as_str(), list[0].must_contain.as_str()), (a.id.as_str(), "other"));
    }
}
