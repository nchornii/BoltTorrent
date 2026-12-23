//! A torrent's share limits in its Options, as qBittorrent's Torrent Options has them: the ratio,
//! the seeding time and the inactive seeding time are each the general one (Settings), none or
//! its own value, and a choice of what happens at the limits. Air shows only its own limits and
//! the two actions that keep the files listed (stop, super seeding): the general limits never
//! apply to it and nothing of Air's is ever removed.

use std::rc::Rc;

use gpui_kit::Focusable as _;
use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    api::{Category, EngineSettings, Kind, LimitChoice, SeedLimits, ShareAction, Torrent},
    format::decimal,
    i18n::{L, Lf},
    theme::Palette,
    views::explain::{Explain, Term},
};

use super::{
    DetailsView, OnPick, Popup,
    options::num,
    ui::{self, Variant, button},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Which {
    Ratio,
    Time,
    Idle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Global,
    None,
    Own,
}

fn choice<T>(c: LimitChoice<T>) -> Choice {
    match c {
        LimitChoice::Global => Choice::Global,
        LimitChoice::Unlimited => Choice::None,
        LimitChoice::Own(_) => Choice::Own,
    }
}

/// `limits` with one limit changed; `own` is the value of an own limit.
fn with(mut l: SeedLimits, which: Which, c: Choice, own: f64) -> SeedLimits {
    let mins = |v: f64| v.round().clamp(1., u32::MAX as f64) as u32;
    match which {
        Which::Ratio => {
            l.ratio = match c {
                Choice::Global => LimitChoice::Global,
                Choice::None => LimitChoice::Unlimited,
                Choice::Own => LimitChoice::Own(own as f32),
            }
        }
        Which::Time | Which::Idle => {
            let v = match c {
                Choice::Global => LimitChoice::Global,
                Choice::None => LimitChoice::Unlimited,
                Choice::Own => LimitChoice::Own(mins(own)),
            };
            if which == Which::Time {
                l.seed_time_mins = v;
            } else {
                l.inactive_mins = v;
            }
        }
    }
    l
}

/// A ratio with the decimals it has, one at least: "2.0", "1.25".
pub fn ratio_digits(r: f32) -> String {
    let s = r.to_string();
    if s.contains('.') { s } else { format!("{r:.1}") }
}

/// Whether two texts of a ratio box mean the same.
pub(super) fn same_ratio(a: &str, b: &str) -> bool {
    a.trim() == b.trim() || matches!((ratio_num(a), ratio_num(b)), (Ok(a), Ok(b)) if a == b)
}

/// "2.0×" / "2,0×".
pub fn ratio_text(r: f32) -> String {
    decimal(format!("{}×", ratio_digits(r)))
}

/// A ratio as typed: "1.5" or "1,5", above zero.
pub fn ratio_num(s: &str) -> Result<f32, ()> {
    match s.trim().replace(',', ".").parse::<f32>() {
        Ok(r) if r.is_finite() && r > 0. && r <= 10_000. => Ok(r),
        _ => Err(()),
    }
}

/// Minutes as people say them: «7 дн», not «10080 мин».
fn mins_text(m: u32) -> String {
    crate::format::duration(u64::from(m) * 60)
}

/// A ratio limit in words: 0 is no seeding at all.
fn limit_text(r: f32) -> String {
    if r <= 0. { L("don't seed", "не раздавать").to_owned() } else { ratio_text(r) }
}

pub fn action_label(a: ShareAction) -> &'static str {
    match a {
        ShareAction::Stop => L("Stop seeding", "Остановить раздачу"),
        ShareAction::Remove => L("Remove from the list", "Убрать из списка"),
        ShareAction::RemoveWithFiles => L("Remove with its files", "Убрать вместе с файлами"),
        ShareAction::SuperSeed => L("Switch on super seeding", "Включить суперсид"),
    }
}

/// An own limit as typed: a ratio above zero, or whole minutes from 1.
fn own_typed(which: Which, text: &str) -> Result<f64, ()> {
    match which {
        Which::Ratio => ratio_num(text).map(f64::from),
        Which::Time | Which::Idle => match num(text) {
            Ok(Some(m)) => Ok(f64::from(m)),
            _ => Err(()),
        },
    }
}

/// The own limit the torrent has now, or `fallback` when it has none of its own.
fn own_saved(limits: SeedLimits, which: Which, fallback: f64) -> f64 {
    match which {
        Which::Ratio => match limits.ratio {
            LimitChoice::Own(r) => f64::from(r),
            _ => fallback,
        },
        Which::Time | Which::Idle => match if which == Which::Time {
            limits.seed_time_mins
        } else {
            limits.inactive_mins
        } {
            LimitChoice::Own(m) => f64::from(m),
            _ => fallback,
        },
    }
}

/// What an own limit starts from: the one in effect.
fn fallback_of(t: &Torrent, which: Which) -> f64 {
    match which {
        Which::Ratio => t.ratio_limit.unwrap_or(2.0) as f64,
        Which::Time => t.seed_time_limit_mins.unwrap_or(1440) as f64,
        Which::Idle => t.inactive_limit_mins.unwrap_or(60) as f64,
    }
}

/// What the "general" choice of a limit says: its category's value where the category has one
/// (issue #33: torrent → category → global), so the person sees where it comes from; else the
/// one of Settings. Air takes nothing from a category.
fn general_label(t: &Torrent, which: Which, s: &EngineSettings) -> String {
    let globals = (s.default_ratio_limit, s.default_seed_time_mins, s.share.inactive_mins);
    general_label_of(t, which, &s.categories, globals)
}

/// `general_label` from the categories and the global (ratio, seeding, inactive) limits.
fn general_label_of(
    t: &Torrent,
    which: Which,
    categories: &[Category],
    globals: (Option<f32>, Option<u32>, Option<u32>),
) -> String {
    let category = (t.kind != Kind::Air)
        .then_some(t.category.as_ref())
        .flatten()
        .and_then(|n| categories.iter().find(|c| &c.name == n));
    let none = || L("none", "нет").to_owned();
    let mins = |m: Option<u32>| m.map_or_else(none, mins_text);
    let (of_category, global) = match which {
        Which::Ratio => (
            category.map(|c| match c.rules.share.ratio {
                LimitChoice::Own(r) => LimitChoice::Own(limit_text(r)),
                LimitChoice::Unlimited => LimitChoice::Unlimited,
                LimitChoice::Global => LimitChoice::Global,
            }),
            globals.0.map_or_else(none, limit_text),
        ),
        Which::Time | Which::Idle => {
            let (of, global) = if which == Which::Time {
                (category.map(|c| c.rules.share.seed_time_mins), globals.1)
            } else {
                (category.map(|c| c.rules.share.inactive_mins), globals.2)
            };
            let of = of.map(|c| match c {
                LimitChoice::Own(m) => LimitChoice::Own(mins_text(m)),
                LimitChoice::Unlimited => LimitChoice::Unlimited,
                LimitChoice::Global => LimitChoice::Global,
            });
            (of, mins(global))
        }
    };
    match (category, of_category) {
        (Some(c), Some(LimitChoice::Own(v))) => Lf!(
            "Category {name}: {v}",
            "Категория «{name}»: {v}",
            name = c.name,
        ),
        (Some(c), Some(LimitChoice::Unlimited)) => Lf!(
            "Category {name}: none",
            "Категория «{name}»: нет",
            name = c.name,
        ),
        _ => Lf!("General: {global}", "Общий: {global}"),
    }
}

/// The choice the torrent has for a limit.
fn choice_of(limits: SeedLimits, which: Which) -> Choice {
    match which {
        Which::Ratio => choice(limits.ratio),
        Which::Time => choice(limits.seed_time_mins),
        Which::Idle => choice(limits.inactive_mins),
    }
}

/// Whether the torrent would be at its limits the moment one of them becomes `v`: what the
/// engine decides (`bolttorrent_core::share::reached`), from the numbers of its row.
fn at_once(t: &Torrent, which: Which, v: f64, match_all: bool) -> bool {
    if t.kind == Kind::Intake && !t.finished {
        return false;
    }
    let of = |w: Which, now: Option<f64>| if w == which { Some(v) } else { now };
    let set = [
        of(Which::Ratio, t.ratio_limit.map(f64::from)).map(|r| {
            t.selected_bytes > 0 && t.uploaded_bytes as f64 >= t.selected_bytes as f64 * r
        }),
        of(Which::Time, t.seed_time_limit_mins.map(f64::from))
            .map(|m| t.seeding_secs as f64 >= m * 60.),
        of(Which::Idle, t.inactive_limit_mins.map(f64::from))
            .map(|m| t.idle_secs as f64 >= m * 60.),
    ];
    let mut set = set.into_iter().flatten();
    if match_all { set.all(|on| on) } else { set.any(|on| on) }
}

fn removes(a: ShareAction) -> bool {
    matches!(a, ShareAction::Remove | ShareAction::RemoveWithFiles)
}

/// What confirming a limit the torrent is past already does to it.
fn at_once_text(a: ShareAction) -> &'static str {
    match a {
        ShareAction::Stop => L(
            "The torrent is past this limit already: seeding stops at once.",
            "Раздача уже за этим пределом и остановится сразу.",
        ),
        ShareAction::Remove => L(
            "The torrent is past this limit already: it leaves the list at once. Its files stay.",
            "Раздача уже за этим пределом и сразу уйдёт из списка. Файлы останутся.",
        ),
        ShareAction::RemoveWithFiles => L(
            "The torrent is past this limit already: it leaves the list at once, together with its files.",
            "Раздача уже за этим пределом и сразу уйдёт из списка вместе с файлами.",
        ),
        ShareAction::SuperSeed => L(
            "The torrent is past this limit already: super seeding switches on at once.",
            "Раздача уже за этим пределом: суперсид включится сразу.",
        ),
    }
}

/// The button that confirms an own limit: it names the removal that follows at once.
fn apply_label(now: Option<ShareAction>) -> &'static str {
    match now {
        Some(ShareAction::Remove) => L("Apply and remove", "Применить и убрать"),
        Some(ShareAction::RemoveWithFiles) => L(
            "Apply and remove with files",
            "Применить и убрать с файлами",
        ),
        _ => L("Apply", "Применить"),
    }
}

impl DetailsView {
    fn own_input(&self, which: Which) -> Option<Entity<InputState>> {
        let i = self.inputs.as_ref()?;
        Some(match which {
            Which::Ratio => i.ratio.clone(),
            Which::Time => i.seed_time.clone(),
            Which::Idle => i.idle.clone(),
        })
    }

    /// Whether the box of an own limit has the focus.
    pub(super) fn own_limit_focused(&self, window: &Window, cx: &App) -> bool {
        [Which::Ratio, Which::Time, Which::Idle]
            .into_iter()
            .filter_map(|w| self.own_input(w))
            .any(|s| s.read(cx).focus_handle(cx).is_focused(window))
    }

    fn match_all(&self, cx: &App) -> bool {
        let snap = self.model.read(cx).snap.clone();
        snap.is_some_and(|s| s.settings.share.match_all)
    }

    /// The box of an own limit lost the focus: a value typed there applies, as Enter would
    /// make it. Not one that takes the torrent off the list at once (its button says so and
    /// waits), and not when only the window went to the back.
    pub(super) fn left_own_limit(
        &mut self,
        which: Which,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if std::mem::take(&mut self.skip_blur) || !window.is_window_active() {
            return;
        }
        if let Some(t) = self.boxes_torrent(cx) {
            self.save_own_limit(&t, which, cx);
        }
    }

    /// Applies the value typed in the box of an own limit, unless it takes the torrent off the
    /// list at once.
    pub(super) fn save_own_limit(&mut self, t: &Torrent, which: Which, cx: &mut Context<Self>) {
        let Some(input) = self.own_input(which) else {
            return;
        };
        let text = input.read(cx).value().to_string();
        let start = self.own_open[which as usize].as_ref();
        if start.is_some_and(|s| *s == text) {
            return;
        }
        let Ok(v) = own_typed(which, &text) else {
            return;
        };
        if removes(t.share_action) && at_once(t, which, v, self.match_all(cx)) {
            return;
        }
        self.apply_own_limit(t, which, cx);
    }

    /// Applies an own share limit as its box has it (Enter, its Apply, or leaving the box), if
    /// it is valid and another than the one in effect.
    pub(super) fn apply_own_limit(&mut self, t: &Torrent, which: Which, cx: &mut Context<Self>) {
        let Some(input) = self.own_input(which) else {
            return;
        };
        let limits = t.share;
        let own = choice_of(limits, which) == Choice::Own;
        if !own && self.own_open[which as usize].is_none() {
            return;
        }
        let text = input.read(cx).value().to_string();
        let Ok(v) = own_typed(which, &text) else {
            return;
        };
        if own && (v - own_saved(limits, which, v)).abs() <= 1e-3 {
            return;
        }
        let h = t.info_hash.clone();
        let next = with(limits, which, Choice::Own, v);
        self.fire(
            L(
                "Couldn't change the share limits",
                "Не удалось сменить пределы раздачи",
            ),
            move |b| b.set_share_limits(&h, next),
            cx,
        );
    }

    /// 1×, 2×, 3× or ∞ of the overview and the panel.
    pub(super) fn set_ratio(&mut self, t: &Torrent, to: Option<f32>, cx: &mut Context<Self>) {
        let ratio = to.map_or(LimitChoice::Unlimited, LimitChoice::Own);
        let h = t.info_hash.clone();
        self.fire_limit(
            L("Couldn't change the ratio limit", "Не удалось сменить предел раздачи"),
            t,
            SeedLimits { ratio, ..t.share },
            move |b| b.set_ratio(&h, to),
            cx,
        );
    }

    pub(super) fn render_share(
        &mut self,
        t: &Torrent,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let air = t.kind == Kind::Air;
        let settings = self
            .model
            .read(cx)
            .snap
            .as_deref()
            .map(|s| s.settings.clone());
        let Some(settings) = settings else {
            return div();
        };
        let Some(i) = &self.inputs else {
            return div();
        };
        let (ratio_s, time_s, idle_s) = (i.ratio.clone(), i.seed_time.clone(), i.idle.clone());
        // With a single limit there is no first and no last of them.
        let several = [
            t.ratio_limit.is_some(),
            t.seed_time_limit_mins.is_some(),
            t.inactive_limit_mins.is_some(),
        ];
        let several = several.into_iter().filter(|on| *on).count() > 1;
        let note = if air {
            Some(L(
                "Air seeds until you say otherwise: the general limits do not apply here, and nothing of it is removed.",
                "Эфир раздаёт, пока вы не решите иначе: общие пределы здесь не действуют, и отсюда ничего не удаляется.",
            ))
        } else if several && settings.share.match_all {
            Some(L(
                "It happens once all of these limits are reached.",
                "Сработает, когда будут достигнуты все эти пределы.",
            ))
        } else {
            several.then(|| L("Whichever limit comes first.", "Сработает тот предел, что наступит раньше."))
        };
        let global_ratio = general_label(t, Which::Ratio, &settings);
        let global_time = general_label(t, Which::Time, &settings);
        let global_idle = general_label(t, Which::Idle, &settings);
        let mut items: Vec<AnyElement> = Vec::new();
        let rows = [
            (
                Which::Ratio,
                L("Ratio", "Рейтинг"),
                global_ratio,
                ratio_s,
                fallback_of(t, Which::Ratio),
            ),
            (
                Which::Time,
                L("Seeding time, minutes", "Время раздачи, минут"),
                global_time,
                time_s,
                fallback_of(t, Which::Time),
            ),
            (
                Which::Idle,
                L(
                    "Inactive seeding time, minutes",
                    "Раздача без отдачи, минут",
                ),
                global_idle,
                idle_s,
                fallback_of(t, Which::Idle),
            ),
        ];
        for (which, label, global, input, fallback) in rows {
            let row = self.limit_row(
                t, which, label, &global, &input, fallback, air, window, p, cx,
            );
            items.push(row.into_any_element());
        }
        items.push(self.action_row(t, air, &settings.share.action, window, p, cx).into_any_element());
        if air || t.finished {
            let (h, on) = (t.info_hash.clone(), t.super_seeding);
            items.push(
                super::options::switch_row(
                    "to-super",
                    on,
                    L("Super seeding", "Суперсид"),
                    L(
                        "For a new release with few seeds: a rare piece to each peer.",
                        "Для нового релиза, где мало раздающих: каждому пиру по редкому куску.",
                    ),
                    p,
                    window,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(
                        L("Couldn't switch super seeding", "Не удалось переключить суперсид"),
                        move |b| b.set_super_seeding(&h, !on),
                        cx,
                    );
                }))
                .into_any_element(),
            );
        }
        let title = if air || t.finished {
            L("Seeding", "Раздача")
        } else {
            L("After the download", "После загрузки")
        };
        super::panel::sec(title, None, 20., p)
            .child(super::panel::rows(items, p))
            .children(note.map(|n| ui::note(n, p).mt_0()))
    }

    #[allow(clippy::too_many_arguments)]
    fn limit_row(
        &mut self,
        t: &Torrent,
        which: Which,
        label: &str,
        global: &str,
        input: &Entity<InputState>,
        fallback: f64,
        air: bool,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let limits = t.share;
        let saved = choice_of(limits, which);
        // The value is in effect: its box is the torrent's own now.
        if saved == Choice::Own {
            self.own_open[which as usize] = None;
        }
        let opening = self.own_open[which as usize].is_some();
        // Air: the general limits never apply, so its "general" is none.
        let current = if opening {
            Choice::Own
        } else if air && saved == Choice::Global {
            Choice::None
        } else {
            saved
        };
        let id = match which {
            Which::Ratio => "ratio",
            Which::Time => "time",
            Which::Idle => "idle",
        };
        let mut options: Vec<(Choice, String)> = Vec::new();
        if !air {
            options.push((Choice::Global, global.to_owned()));
        }
        options.push((Choice::None, L("None", "Нет").to_owned()));
        options.push((Choice::Own, L("Own", "Свой").to_owned()));
        let mut seg = ui::seg(p).flex_shrink_0();
        for (c, text) in options {
            let of = t.clone();
            let input = input.clone();
            let on = c == current;
            let mut b = ui::seg_button(
                SharedString::from(format!("to-share-{id}-{text}")),
                &text,
                on,
                p,
            )
            // Three choices in the narrow column: large letters take some of the air between them.
            .when(super::pane::text_scale() > 1., |b| b.px(px(6.)))
            .debug_selector(move || {
                let c = match c {
                    Choice::Global => "general",
                    Choice::None => "none",
                    Choice::Own => "own",
                };
                format!("to-share-{id}-{c}")
            });
            if !on {
                // A press here takes the focus from the box: what is typed there is not meant.
                b = b.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.skip_blur = this.own_limit_focused(window, cx);
                    }),
                );
                b = b.on_click(cx.listener(move |this, _, window, cx| {
                    this.skip_blur = false;
                    if c == Choice::Own {
                        // Only the box opens, with the limit in effect to start from: the
                        // torrent may be past it, and the action on reaching it may remove
                        // the torrent. The value counts once it is confirmed.
                        let shown = if which == Which::Ratio {
                            ratio_digits(fallback as f32)
                        } else {
                            format!("{}", fallback.round() as u64)
                        };
                        this.own_open[which as usize] = Some(shown.clone());
                        input.update(cx, |s, cx| {
                            s.set_value(shown, window, cx);
                            s.focus(window, cx);
                            s.select_all(window, cx);
                        });
                        cx.notify();
                        return;
                    }
                    if this.own_open[which as usize].take().is_some() {
                        cx.notify();
                        if c == saved || (air && saved == Choice::Global) {
                            return;
                        }
                    }
                    let h = of.info_hash.clone();
                    let next = with(limits, which, c, fallback);
                    this.fire_limit(
                        L(
                            "Couldn't change the share limits",
                            "Не удалось сменить пределы раздачи",
                        ),
                        &of,
                        next,
                        move |b| b.set_share_limits(&h, next),
                        cx,
                    );
                }));
            }
            seg = seg.child(b);
        }
        let mut line = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(seg);
        let mut bad = false;
        // What confirming the typed value does at once, if the torrent is past it.
        let mut soon = None;
        if current == Choice::Own {
            let text = input.read(cx).value().to_string();
            let focused = input.read(cx).focus_handle(cx).is_focused(window);
            let typed = own_typed(which, &text);
            let saved = own_saved(limits, which, fallback);
            line = line.child(div().w(px(76.)).child(ui::input(input, focused, p)));
            // Minutes by the thousand say little: what they come to stands beside them.
            if let Ok(v) = typed
                && which != Which::Ratio
                && v >= 60.
            {
                line = line.child(
                    div()
                        .whitespace_nowrap()
                        .text_size(crate::theme::fs(12.))
                        .text_color(p.text_3)
                        .child(format!("= {}", mins_text(v as u32))),
                );
            }
            match typed {
                Ok(v) if opening || (v - saved).abs() > 1e-3 => {
                    soon = at_once(t, which, v, self.match_all(cx)).then_some(t.share_action);
                    line = line.child(
                        button(
                            SharedString::from(format!("to-share-{id}-apply")),
                            Variant::Primary,
                            true,
                            None,
                            apply_label(soon),
                            false,
                            p,
                        )
                        .debug_selector(move || format!("to-share-{id}-apply"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(t) = this.boxes_torrent(cx) {
                                this.apply_own_limit(&t, which, cx);
                            }
                        })),
                    );
                }
                Ok(_) => {}
                Err(()) => bad = true,
            }
        }
        div()
            .col()
            .gap(px(5.))
            .py(px(7.))
            .border_b_1()
            .border_color(p.line)
            .child(
                div()
                    .debug_selector(move || format!("to-share-{id}-label"))
                    .row(4.)
                    .text_size(crate::theme::fs(12.5))
                    .text_color(p.text_2)
                    .child(label.to_owned())
                    .when(which == Which::Ratio, |d| {
                        d.child(Explain::new("to-ratio", &[Term::Ratio], p))
                    }),
            )
            .child(line)
            .children(soon.map(|a| {
                div()
                    .debug_selector(move || format!("to-share-{id}-soon"))
                    .text_size(crate::theme::fs(12.))
                    .line_height(crate::theme::fs(16.))
                    .text_color(p.text_2)
                    .child(at_once_text(a))
            }))
            .when(bad, |d| {
                d.child(
                    div()
                        .text_size(crate::theme::fs(12.))
                        .text_color(p.red)
                        .child(if which == Which::Ratio {
                            L(
                                "Enter a ratio above zero, such as 1.5.",
                                "Введите рейтинг больше нуля, например 1,5.",
                            )
                        } else {
                            L(
                                "Enter a whole number of minutes from 1 up.",
                                "Введите целое число минут от 1.",
                            )
                        }),
                )
            })
    }

    fn action_row(
        &mut self,
        t: &Torrent,
        air: bool,
        global: &ShareAction,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let limits = t.share;
        // Air: only the actions that keep its files listed; its "general" is stopping.
        let options: Vec<Option<ShareAction>> = if air {
            vec![Some(ShareAction::Stop), Some(ShareAction::SuperSeed)]
        } else {
            vec![
                None,
                Some(ShareAction::Stop),
                Some(ShareAction::Remove),
                Some(ShareAction::RemoveWithFiles),
                Some(ShareAction::SuperSeed),
            ]
        };
        let current = if air {
            Some(t.share_action)
        } else {
            limits.action
        };
        // Its category's action where the category has one (issue #33).
        let category = t
            .category
            .as_ref()
            .and_then(|n| self.model.read(cx).snap.as_deref()?.settings.categories.iter().find(|c| &c.name == n).cloned());
        let of_category = category.as_ref().and_then(|c| Some((c.name.clone(), c.rules.share.action?)));
        let text = |a: Option<ShareAction>| match (a, &of_category) {
            (None, Some((name, a))) => Lf!(
                "As in category {name}: {action_label}",
                "Как в\u{a0}категории «{name}»: {action_label}",
                action_label = action_label(*a).to_lowercase(),
            ),
            (None, None) => Lf!(
                "As in Settings: {action_label}",
                "Как в настройках: {action_label}",
                action_label = action_label(*global).to_lowercase(),
            ),
            (Some(a), _) => action_label(a).to_owned(),
        };
        let choices: Vec<(String, bool)> =
            options.iter().map(|&a| (text(a), a == current)).collect();
        let of = t.clone();
        let options = Rc::new(options);
        let pick: OnPick = Rc::new(move |this: &mut Self, i: usize, cx: &mut Context<Self>| {
            let Some(&action) = options.get(i) else {
                return;
            };
            let h = of.info_hash.clone();
            let next = SeedLimits { action, ..limits };
            this.fire_limit(
                L(
                    "Couldn't change what happens at the limits",
                    "Не удалось сменить действие на пределе",
                ),
                &of,
                next,
                move |b| b.set_share_limits(&h, next),
                cx,
            );
        });
        let width = self.room.map_or(300., |r| r.min(300.)).max(200.);
        let select = self.select_with_popup(
            "to-share-action",
            &text(current),
            false,
            false,
            width,
            Popup::ShareAction,
            choices,
            pick,
            window,
            p,
            cx,
        );
        div()
            .col()
            .gap(px(5.))
            .py(px(7.))
            .border_b_1()
            .border_color(p.line)
            .child(
                div()
                    .text_size(crate::theme::fs(12.5))
                    .text_color(p.text_2)
                    .child(L("At the limit", "На пределе")),
            )
            .child(select)
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::Lang;
    use super::*;

    #[test]
    fn ratios_take_a_comma_or_a_point_and_limits_change_one_at_a_time() {
        assert_eq!(ratio_num("1,5"), Ok(1.5));
        assert_eq!(ratio_num(" 2.0 "), Ok(2.0));
        assert!(ratio_num("0").is_err() && ratio_num("").is_err() && ratio_num("x").is_err());
        let l = with(SeedLimits::default(), Which::Time, Choice::Own, 90.4);
        assert_eq!(l.seed_time_mins, LimitChoice::Own(90));
        assert_eq!(l.ratio, LimitChoice::Global);
        let l = with(l, Which::Ratio, Choice::None, 0.);
        assert_eq!(l.ratio, LimitChoice::Unlimited);
        let l = with(l, Which::Idle, Choice::Own, 0.);
        assert_eq!(l.inactive_mins, LimitChoice::Own(1), "at least a minute");
    }

    #[test]
    fn an_own_ratio_keeps_its_decimals() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::Ru);
        assert_eq!(ratio_digits(2.), "2.0");
        assert_eq!(ratio_digits(1.25), "1.25");
        assert_eq!(ratio_text(1.25), "1,25×");
        assert!(same_ratio("1,25", "1.25") && same_ratio("2", "2.0") && !same_ratio("", "2"));
        crate::i18n::set_lang(Lang::En);
    }

    /// Issue #33: "general" says where the value comes from: the category, else Settings.
    #[test]
    fn the_general_choice_names_the_category_it_comes_from() {
        use crate::{api::StateName, views::list::sort::tests::torrent};
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let mut serials = Category::new("serials", None);
        serials.rules.share.ratio = LimitChoice::Own(3.0);
        serials.rules.share.inactive_mins = LimitChoice::Unlimited;
        let cats = [serials];
        let g = (Some(2.0), Some(60), None);
        let mut t = torrent("t", Kind::Intake, StateName::Seeding);
        assert_eq!(general_label_of(&t, Which::Ratio, &cats, g), "General: 2.0×");
        t.category = Some("serials".into());
        assert_eq!(general_label_of(&t, Which::Ratio, &cats, g), "Category serials: 3.0×");
        assert_eq!(general_label_of(&t, Which::Time, &cats, g), "General: 1\u{a0}h");
        assert_eq!(general_label_of(&t, Which::Idle, &cats, g), "Category serials: none");
        t.kind = Kind::Air;
        assert_eq!(general_label_of(&t, Which::Ratio, &cats, g), "General: 2.0×");
    }

    #[test]
    fn a_limit_the_torrent_is_past_is_known_before_it_is_set() {
        use crate::{api::StateName, views::list::sort::tests::torrent};
        let mut t = torrent("t", Kind::Intake, StateName::Seeding);
        t.finished = true;
        t.selected_bytes = 100;
        t.uploaded_bytes = 150;
        t.seeding_secs = 600;
        t.idle_secs = 0;
        (t.ratio_limit, t.seed_time_limit_mins, t.inactive_limit_mins) = (None, None, None);
        assert!(at_once(&t, Which::Ratio, 1.5, false) && !at_once(&t, Which::Ratio, 1.6, false));
        assert!(at_once(&t, Which::Time, 10., false) && !at_once(&t, Which::Time, 11., false));
        assert!(!at_once(&t, Which::Idle, 1., false));
        // Every limit has to be reached: the other one holds it back.
        t.seed_time_limit_mins = Some(60);
        assert!(at_once(&t, Which::Ratio, 1., false) && !at_once(&t, Which::Ratio, 1., true));
        t.finished = false;
        assert!(!at_once(&t, Which::Ratio, 1., false), "limits are for finished downloads");
    }
}
