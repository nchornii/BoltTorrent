//! «Награды» on the Statistics screen, a card over the whole width: the trophy earned last,
//! large, with what it was given for; those before it; and what is next, standing in the shade
//! and coloured as high as one has come. A press opens the gallery at that award, «Все награды →»
//! opens it at the start. What is shown is chosen in `stats::shelf`, the trophies play on
//! `stats::stage`, the rules live in bolttorrent_services.

use crate::theme::{KeyStop as _, Words as _};
use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    Bounds, Div, Entity, FontWeight, InteractiveElement as _, ParentElement as _, Pixels, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, canvas, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Award, AwardState},
    i18n::{L, Lf, count},
    model::AppModel,
    theme,
    views::{
        achievements::{accent, art::Place, copy, tier_color},
        tip::tip_under,
    },
};

use super::{
    shelf::{Ahead, Now, Shelf},
    stage::{Dress, Stage},
    ui::Skin,
};

/// «Марафон»: 30 days of upload in a row (the statistics' tests check their streak by it).
#[cfg(test)]
pub(super) fn marathon_earned(longest_upload_streak: u32) -> bool {
    u64::from(longest_upload_streak) >= Award::Streak30.rule().target
}

/// How the card shares its width: the large trophy and its words, then as many places for the
/// small ones as stand there without being cramped. In a narrow window they have a line of
/// their own under it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    large: f32,
    words: f32,
    places: usize,
    small: f32,
    under: bool,
}

/// Between a trophy and the words beside it, and between the groups.
const BESIDE: f32 = 18.;
const GROUPS: f32 = 28.;
/// Round the trophy and the words of a place: the shade under the pointer reaches there.
const PAD: f32 = 6.;

impl Plan {
    /// `w`: the width inside the card; `k`: the size of the text beside that of the design.
    fn of(w: f32, k: f32) -> Plan {
        let large = match w {
            w if w >= 1500. => 200.,
            w if w >= 1000. => 180.,
            _ => 160.,
        };
        let words = (w * 0.17).clamp(190., 250.) * k;
        // A name of two words, and a date.
        let place = if w >= 1500. { 124. } else { 104. } * k.max(1.);
        let beside = w - large - BESIDE - words - 2. * GROUPS;
        let places = (beside / place).floor().max(0.) as usize;
        let under = places < 4;
        let (places, room) = if under {
            (((w - GROUPS) / place).floor() as usize, w - GROUPS)
        } else {
            (places, beside)
        };
        let places = places.clamp(2, 9);
        let small = (room / places as f32 - 2. * PAD).min(if w >= 1500. { 108. } else { 92. });
        Plan {
            large,
            words,
            places,
            small: small.floor(),
            under,
        }
    }
}

/// Everything the card needs to know of the page around it.
pub(super) struct Page<'a> {
    pub list: &'a [AwardState],
    pub now: Now,
    pub model: &'a Entity<AppModel>,
    pub stage: &'a Entity<Stage>,
    /// On the main window's Statistics; in the Statistics window of its own the gallery opens in
    /// the main window, which comes forward to show it.
    pub docked: bool,
    /// The width of the card.
    pub width: f32,
}

impl Page<'_> {
    /// Opens the gallery, at `at` or where it chooses.
    fn opens(&self, at: Option<Award>) -> impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static {
        let (model, docked) = (self.model.clone(), self.docked);
        move |_, _, cx| {
            model.update(cx, |m, cx| m.open_achievements(true, at, cx));
            if !docked {
                crate::views::mini::show_main(cx);
            }
        }
    }

    /// What answers the pointer and the keyboard, whatever is inside: it wakes the trophy, a
    /// press opens the gallery at it.
    /// `foot`: where it stands, for what is said under it.
    fn spot(&self, id: String, place: Place, at: Option<Award>, foot: &Foot, skin: &Skin) -> Stateful<Div> {
        let (hover, press) = (skin.p.raise_2, skin.p.raise_3);
        let stage = self.stage.clone();
        let note = foot.clone();
        div()
            .id(SharedString::from(id.clone()))
            .relative()
            .debug_selector(move || id.clone())
            .rounded(theme::r(if skin.classic { 6. } else { 12. }))
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(press))
            .on_hover(move |over, _, cx| {
                stage.update(cx, |s, cx| s.hover(place, *over, cx));
            })
            .on_click(self.opens(at))
            .child(
                canvas(move |b, _, _| note.set(b), |_, _, _, _| {})
                    .cover(),
            )
    }

    /// The large one with its words. `next`: nothing is earned yet, and this is the nearest.
    fn large(&self, s: &AwardState, next: Option<&Ahead>, plan: Plan, skin: &Skin, cx: &gpui_kit::App) -> Stateful<Div> {
        let p = &skin.p;
        let dress = next.map_or(Dress::Earned, |a| Dress::Rising(a.level()));
        let mut kicker = vec![copy::group_name(s.group)];
        if let Some(t) = s.tier {
            kicker.insert(0, copy::tier_name(t));
        }
        let kicker = match next {
            Some(_) => L("Your first award", "Первая награда").to_owned(),
            None => kicker.join(" · "),
        };
        let line = |size: f32, height: f32| {
            div().text(size, height)
        };
        let foot = match (next, s.earned_unix) {
            (Some(a), _) => line(12.5, 17.)
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text)
                .child(copy::left(a.state, a.value)),
            (None, at) => line(12., 16.)
                .text_color(p.text_3)
                .children(at.map(copy::earned_on)),
        };
        let stage = self.stage.read(cx);
        self.spot("stats-ach-latest".into(), stage.large, Some(s.award), &Foot::default(), skin)
            .flex()
            .items_center()
            .gap(px(BESIDE))
            // The shade reaches a little past what it lies under, and the row stays in place.
            .m(px(-PAD))
            .p(px(PAD))
            .when(plan.under, |d| d.w_full())
            .child(stage.slots.slot(stage.large, s.award, dress, plan.large))
            .child(
                div()
                    .map(|d| if plan.under { d.rest() } else { d.w(px(plan.words)).flex_shrink_0() })
                    .col()
                    .gap(px(4.))
                    .child(
                        line(12., 16.)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(match s.tier {
                                Some(t) if next.is_none() => tier_color(t, p),
                                _ => p.text_3,
                            })
                            .child(kicker),
                    )
                    .child(
                        line(21., 26.)
                            .font_family(theme::font_display())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(copy::name(s)),
                    )
                    .child(line(13., 18.).text_color(p.text_2).child(copy::rule_text(s)))
                    .child(foot.pt(px(4.))),
            )
    }

    /// One of the row: the trophy, its name, and when it was earned or what is left.
    fn small(&self, s: &AwardState, ahead: Option<&Ahead>, w: f32, skin: &Skin, cx: &gpui_kit::App) -> Stateful<Div> {
        let p = &skin.p;
        let a = s.award;
        let place = Place::Shelf(a);
        let dress = ahead.map_or(Dress::Earned, |a| Dress::Rising(a.level()));
        let foot = match ahead {
            Some(a) => copy::left(s, a.value),
            None => s.earned_unix.map(copy::earned_on).unwrap_or_default(),
        };
        let mut more: Vec<String> = Vec::new();
        match ahead {
            // Of what runs now the record would say another number.
            Some(a) if a.is_record() => more.extend(copy::progress(s)),
            Some(_) => {}
            None => {
                let kind = s.tier.map_or(copy::group_name(s.group), copy::tier_name);
                more.push(kind.to_owned());
            }
        }
        let at = Foot::default();
        self.spot(format!("stats-ach-{}", a.rule().key), place, Some(a), &at, skin)
            .map(cell)
            .tooltip(tip_under(at, says(copy::rule_text(s).to_owned(), more)))
            .child(self.stage.read(cx).slots.slot(place, a, dress, w))
            .child(words(copy::name(s), foot, ahead.is_some(), skin))
            .text_color(p.text)
    }

    /// Nothing but secrets is left there: one covered trophy for all of them.
    fn covered(&self, n: usize, w: f32, skin: &Skin, cx: &gpui_kit::App) -> Option<Stateful<Div>> {
        let a = self.list.iter().find(|s| copy::hidden(s))?.award;
        let place = Place::Shelf(a);
        let left = count(n as u64, ["secret", "secrets"], ["секрет", "секрета", "секретов"]);
        let text = Lf!("{left} to find", "Ещё {left}");
        let hint = L(
            "Each has a hint in the gallery",
            "В окне наград у каждой есть подсказка",
        );
        let at = Foot::default();
        Some(
            self.spot("stats-ach-secrets".into(), place, Some(a), &at, skin)
                .map(cell)
                .tooltip(tip_under(at, says(hint.to_owned(), Vec::new())))
                .child(self.stage.read(cx).slots.slot(place, a, Dress::Covered, w))
                .child(words(L("Secret ones", "Секретные"), text, true, skin)),
        )
    }
}

/// Where a place stood in the last layout.
type Foot = Rc<Cell<Bounds<Pixels>>>;

fn cell(d: Stateful<Div>) -> Stateful<Div> {
    d.rest()
        .col()
        .items_center()
        .gap(px(5.))
        .p(px(PAD))
        .text_center()
}

/// The words under a small one. `ahead`: what is left matters more than its name.
fn words(name: &'static str, foot: String, ahead: bool, skin: &Skin) -> Div {
    let p = &skin.p;
    let (name_ink, foot_ink) = if ahead { (p.text_2, p.text) } else { (p.text, p.text_3) };
    div()
        .w_full()
        .col()
        .gap(px(1.))
        .text(12., 15.)
        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(name_ink).child(name))
        .child(
            skin.tnum()
                .text_size(theme::fs(11.5))
                .when(ahead, |d| d.font_weight(FontWeight::MEDIUM))
                .text_color(foot_ink)
                .child(foot),
        )
}

/// What the pointer is told: what it is given for, and a quieter line under that.
fn says(
    rule: String,
    more: Vec<String>,
) -> impl Fn(&mut gpui_kit::Window, &mut gpui_kit::App) -> Div + Clone + 'static {
    move |_, cx| {
        let p = theme::colors(cx);
        div()
            .max_w(super::ui::em(12., 22.))
            .col()
            .gap(px(2.))
            .child(rule.clone())
            .children(more.iter().map(|m| div().text_color(p.text_2).child(m.clone())))
    }
}

pub(super) fn card(page: &Page, skin: &Skin, cx: &gpui_kit::App) -> Div {
    let p = &skin.p;
    let shelf = Shelf::of(page.list, page.now);
    let pad = if skin.classic { 14. } else { theme::pad(14.).as_f32() };
    let plan = Plan::of(page.width - 2. * (pad + 1.), theme::fs(10.).as_f32() / 10.);

    let (lit, press) = (accent(p), p.raise_3);
    let all = div()
        .named("stats-ach-all")
        .px(px(8.))
        .py(px(3.))
        .mr(px(-8.))
        .rounded(theme::r(6.))
        .text_size(theme::fs(12.))
        .text_color(p.text_2)
        .whitespace_nowrap()
        .cursor_pointer()
        .key_stop()
        .hover(move |s| s.text_color(lit))
        .active(move |s| s.text_color(lit).bg(press))
        .child(L("All awards →", "Все награды →"))
        .on_click(page.opens(None));
    let earned = page.list.iter().filter(|s| s.earned()).count();
    let of = match page.list.len() {
        // The list is on its way.
        0 => None,
        all => Some(Lf!("{earned} of {all}", "{earned} из {all}")),
    };
    let head = skin.head(L("Awards", "Награды"), of, Some(div().child(all)));

    // The large one: earned last, or the nearest while there is none.
    let first = shelf.latest.is_none();
    let large = match (shelf.latest, shelf.ahead.first()) {
        (Some(s), _) => Some(page.large(s, None, plan, skin, cx)),
        (None, Some(a)) => Some(page.large(a.state, Some(a), plan, skin, cx)),
        (None, None) => None,
    };
    let mut rest = Shelf {
        ahead: shelf.ahead.iter().skip(usize::from(first)).copied().collect(),
        ..shelf
    };
    let (before, ahead) = rest.share(plan.places);
    let covered = (ahead > rest.ahead.len()).then(|| page.covered(rest.secrets, plan.small, skin, cx)).flatten();
    rest.before.truncate(before);
    rest.ahead.truncate(ahead);

    let group = |label: &'static str, cells: Vec<Stateful<Div>>| {
        div()
            .flex_grow(cells.len() as f32)
            .flex_basis(px(0.))
            .min_w_0()
            .col()
            .gap(px(2.))
            .child(
                div()
                    .px(px(PAD))
                    .text(11.5, 15.)
                    .text_color(p.text_3)
                    .child(label),
            )
            .child(div().flex().items_start().children(cells))
    };
    let earned: Vec<_> = rest.before.iter().map(|s| page.small(s, None, plan.small, skin, cx)).collect();
    let next: Vec<_> = (rest.ahead.iter())
        .map(|a| page.small(a.state, Some(a), plan.small, skin, cx))
        .chain(covered)
        .collect();
    let row = div()
        .flex()
        .items_start()
        .gap(px(GROUPS))
        // On a line of its own its words begin under the title.
        .map(|d| if plan.under { d.w_full().ml(px(-PAD)) } else { d.rest() })
        .when(!earned.is_empty(), |d| d.child(group(L("Earlier", "Раньше"), earned)))
        .when(!next.is_empty(), |d| d.child(group(L("Ahead", "Впереди"), next)));
    skin.panel()
        .debug_selector(|| "stats-awards".to_owned())
        .flex_shrink_0()
        .child(head)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(if plan.under { 14. } else { GROUPS }))
                .when(plan.under, |d| d.flex_col().items_start())
                // As high before the list has come as with it.
                .min_h(px(plan.large))
                .children(large)
                .child(row),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The large one is large everywhere, the small ones are never cramped, and all of it fits.
    #[test]
    fn the_card_fills_its_width() {
        for (w, k, places, under) in [
            (1246., 1., 7, false),
            (906., 1., 4, false),
            (1846., 1., 9, false),
            (1246., 1.25, 5, false),
            (906., 1.25, 6, true),
            (666., 1., 6, true),
            (666., 1.25, 4, true),
        ] {
            let plan = Plan::of(w, k);
            assert_eq!((plan.places, plan.under), (places, under), "{w} at {k}: {plan:?}");
            assert!(plan.large >= 160. && plan.small >= 80., "{w} at {k}: {plan:?}");
            let row = plan.places as f32 * (plan.small + 2. * PAD) + GROUPS;
            let used = if plan.under { row } else { plan.large + BESIDE + plan.words + GROUPS + row };
            assert!(used <= w, "{used} of {w} at {k}");
        }
    }
}
