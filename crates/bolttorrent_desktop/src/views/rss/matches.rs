//! What the rule being written takes of the items there are: beside its page, while it is written.

use std::time::Duration;

use gpui_kit::{
    AsyncApp, Context, Div, FontWeight, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, div, prelude::FluentBuilder as _, px,
};

use super::{
    RssView,
    items::offer,
    rules::{Look, validate},
};
use crate::{
    api::RssItem,
    format::duration,
    i18n::{L, Lf, count},
    theme::{self, KeyStop as _, Words as _, Palette, glyph},
    views::{
        dialogs::{Btn, Size, btn, glyph_el, scroll_thumb, spinner, tip},
        have,
    },
};

/// The rule is asked about this long after its last change.
const AFTER: Duration = Duration::from_millis(250);
/// Lines drawn; the number over them counts all.
const LINES: usize = 60;
/// So many at once is more likely a slip in the words than a wish.
pub(super) const MANY: usize = 20;

/// What becomes of an item the rule takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fate {
    /// Downloaded as soon as the rule is kept.
    Now,
    Had,
    InList,
    /// Its feed is not checked, or the rule is off.
    Not,
}

impl RssView {
    /// Asks what the draft takes: at once, or when it has not changed for a moment.
    pub(super) fn ask_matches(&mut self, now: bool, cx: &mut Context<Self>) {
        self.asked += 1;
        let n = self.asked;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if !now {
                cx.background_executor().timer(AFTER).await;
            }
            let call = this.update(cx, |this, cx| {
                let d = this.draft.as_ref().filter(|_| this.asked == n)?;
                let feeds = if d.search.is_some() { vec!["new".into()] } else { d.rule.feeds.clone() };
                let bad = validate(&crate::api::RssRule { enabled: true, name: "x".into(), feeds, ..d.rule.clone() });
                // What cannot be read, and what would take everything, is not asked.
                if bad.any() || d.nameless() {
                    this.matches = Some((d.rule.clone(), Vec::new()));
                    cx.notify();
                    return None;
                }
                // Its feed is not made yet: what it was seen to have is what it will begin with.
                if let Some(s) = &d.search {
                    let items: Vec<bolttorrent_services::PreviewItem> = s
                        .items()?
                        .iter()
                        .map(|x| bolttorrent_services::PreviewItem {
                            id: &x.id,
                            feed_id: &x.feed_id,
                            title: &x.title,
                            when: x.pub_unix.unwrap_or(0),
                        })
                        .collect();
                    let rule = crate::api::RssRule { feeds: Vec::new(), ..d.rule.clone() };
                    let options = this.options.clone().unwrap_or_default();
                    let ids = bolttorrent_services::rule_preview(&rule, &options, &items).unwrap_or_default();
                    this.matches = Some((d.rule.clone(), ids));
                    cx.notify();
                    return None;
                }
                Some((d.rule.clone(), this.model.read(cx).backend().rss_test_rule(d.rule.clone())))
            });
            let Ok(Some((rule, call))) = call else { return };
            let ids = call.await;
            let _ = this.update(cx, |this, cx| {
                if this.asked == n {
                    this.matches = Some((rule, ids.unwrap_or_default()));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn fate(&self, x: &RssItem, cx: &Context<Self>) -> Fate {
        let on = self.draft.as_ref().is_some_and(|d| d.rule.enabled)
            && self.options.as_ref().is_none_or(|o| o.auto_download)
            && (self.draft.as_ref().is_some_and(|d| d.search.is_some())
                || self.feeds.iter().flatten().any(|f| f.id == x.feed_id && f.enabled));
        if x.downloaded {
            Fate::Had
        } else if self.have.find(offer(x), self.model.read(cx)).is_some() {
            Fate::InList
        } else if on {
            Fate::Now
        } else {
            Fate::Not
        }
    }

    /// The items the draft takes, newest first, and whether the answer is to the draft as it is.
    fn matched(&self) -> (Vec<&RssItem>, bool) {
        let Some((rule, ids)) = &self.matches else {
            return (Vec::new(), false);
        };
        let fresh = self.draft.as_ref().is_some_and(|d| d.rule == *rule);
        let search = self.draft.as_ref().and_then(|d| d.search.as_ref());
        let items = search.map_or(self.items.as_slice(), |s| s.items().unwrap_or_default());
        let of = |id: &String| items.iter().find(|x| x.id == *id);
        (ids.iter().filter_map(of).collect(), fresh)
    }

    /// How many downloads keeping the draft starts at once.
    pub(super) fn at_once(&self, cx: &Context<Self>) -> usize {
        self.matched().0.into_iter().filter(|x| self.fate(x, cx) == Fate::Now).count()
    }

    pub(super) fn matches_pane(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let (items, fresh) = self.matched();
        let n = items.len();
        let now = self.at_once(cx);
        let look = self.draft.as_ref().and_then(|d| d.search.as_ref()).map(|s| &s.look);
        let bad = self.draft.as_ref().is_some_and(|d| {
            let e = match d.search {
                _ if d.nameless() => return true,
                Some(_) => return false,
                None => validate(&d.rule),
            };
            e.must.is_some() || e.not.is_some() || e.episodes.is_some()
        });
        let head = div()
            .flex_shrink_0()
            .row(8.)
            .h(px(28.))
            .child(
                div()
                    .text_size(theme::fs(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(theme::tnum())
                    .text_color(p.text)
                    .child(match look {
                        Some(Look::Has(_)) | None => Lf!("Fits now: {n}", "Подходит сейчас: {n}"),
                        Some(_) => L("Fits now", "Подходит сейчас").to_owned(),
                    }),
            )
            .when(!matches!(look, Some(Look::Failed(_))) && (self.matches.is_none() || !fresh && self.matches.is_some() && !bad), |d| {
                d.child(spinner("rr-asking", 12., p))
            });
        // The source of a search is asked first: without its answer nobody can say what the button does.
        let look = match look {
            Some(Look::Failed(why)) => Some(
                super::rules::note(
                    p.amber,
                    glyph::WARNING,
                    L(
                        "The source didn't answer, so what would download is unknown.",
                        "Источник не ответил. Что скачается, пока неизвестно.",
                    ),
                    p,
                )
                .debug_selector(|| "rr-silent".into())
                .child(
                    btn("rr-look", Btn::Ghost, Size::Sm, Some(glyph::REFRESH), L("Try again", "Повторить"), false, p)
                        .tooltip(tip(why.clone()))
                        .on_click(cx.listener(|this, _, _, cx| this.look(cx))),
                )
                .mt(px(8.)),
            ),
            Some(Look::Not | Look::Asked) => Some(
                div()
                    .debug_selector(|| "rr-looking".into())
                    .pt(px(8.))
                    .text(12., 17.)
                    .text_color(p.text_3)
                    .child(L("Asking the source what it has\u{2026}", "Спрашиваем источник, что у него есть\u{2026}")),
            ),
            Some(Look::Has(_)) | None => None,
        };
        let many = (now > MANY).then(|| {
            super::rules::note(
                p.amber,
                glyph::WARNING,
                Lf!(
                    "{now} items will download at once. Check the words.",
                    "Сразу скачается записей: {now}. Проверьте условия.",
                ),
                p,
            )
            .mt(px(8.))
            .mb_0()
        });
        let mut list = div()
            .id("rr-fits")
            .track_scroll(&self.rules_scroll)
            .key_scroll(&self.rules_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .col();
        for (i, x) in items.iter().take(LINES).enumerate() {
            let fate = self.fate(x, cx);
            let (words, color) = match fate {
                Fate::Now => (L("will download", "скачается").to_owned(), p.k_text()),
                Fate::Had => (L("downloaded before", "уже скачано").to_owned(), p.text_3),
                Fate::InList => (
                    self.have
                        .find(offer(x), self.model.read(cx))
                        .map_or(String::new(), |t| have::words(t).to_lowercase()),
                    p.text_3,
                ),
                Fate::Not => (L("won't download now", "сейчас не скачается").to_owned(), p.text_3),
            };
            list = list.child(
                div()
                    .debug_selector(move || format!("rr-fit-{i}"))
                    .flex_shrink_0()
                    .row(10.)
                    .py(px(6.))
                    .border_b_1()
                    .border_color(p.line)
                    .text(12., 16.)
                    .child(
                        div()
                            .id(("rr-fit-t", i))
                            .rest()
                            .line_clamp(2)
                            .text_ellipsis()
                            .text_color(if fate == Fate::Now { p.text } else { p.text_2 })
                            .child(x.title.clone())
                            .when(x.title.chars().count() > 50, |d| d.tooltip(tip(x.title.clone()))),
                    )
                    .child(div().flex_shrink_0().text_color(color).child(words)),
            );
        }
        if n > LINES {
            let more = n - LINES;
            list = list.child(
                div()
                    .py(px(6.))
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(Lf!("and {more} more", "и ещё {more}")),
            );
        }
        if n == 0 && self.matches.is_some() {
            list = list.child(
                div()
                    .pt(px(4.))
                    .text(12., 17.)
                    .text_color(p.text_3)
                    .child(match bad {
                        true => L("First put right what is marked red.", "Сначала исправьте отмеченное красным."),
                        false => L(
                            "Nothing fits right now. The rule will wait for new items.",
                            "Сейчас ничего не подходит. Правило подождёт новых записей.",
                        ),
                    }),
            );
        }
        let every = duration(u64::from(self.mins(cx)) * 60);
        let after = div()
            .flex_shrink_0()
            .pt(px(8.))
            .flex()
            .gap(px(8.))
            .text(12., 17.)
            .text_color(p.text_3)
            .child(div().pt(px(1.)).child(glyph_el(glyph::REFRESH, 16.)))
            .child(div().rest().child(Lf!(
                "New ones come by themselves: feeds are checked every {every}.",
                "Дальше всё само: ленты проверяются раз в {every}.",
            )));
        div()
            .rest()
            .min_h_0()
            .pl(px(20.))
            .border_l_1()
            .border_color(p.line)
            .col()
            .child(head)
            .children(look)
            .children(many)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .mt(px(4.))
                    .col()
                    .child(list)
                    .children(scroll_thumb(&self.rules_scroll, p.line_2)),
            )
            .child(after)
    }

    /// The words of the page's button: what pressing it does.
    pub(super) fn save_words(&self, cx: &Context<Self>) -> String {
        let n = self.at_once(cx) as u64;
        let Some(d) = &self.draft else {
            return String::new();
        };
        if let Some(l) = &d.like {
            return super::more_like::next_words(l.release.is_series()).to_owned();
        }
        match n {
            0 => L("Save", "Сохранить").to_owned(),
            n => {
                let what = count(n, ["item", "items"], ["запись", "записи", "записей"]);
                Lf!("Save and download {what}", "Сохранить и скачать {what}")
            }
        }
    }
}
