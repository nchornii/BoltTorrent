//! «Скорость» (Speed): the caps of the full mode, Quiet mode's own caps, the schedule (other caps
//! at a time of the week) and what the caps apply to. Groups of rows (`ui`); the Quiet mode and
//! rate-rule rows are in `limits.rs`. Connections moved to `connections.rs`.

use gpui_kit::{
    Context, Div, Focusable as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::{Key, Num, SettingsView, defaults, ui};
use crate::theme::Words as _;
use crate::{
    api::{AppSettings, EngineSettings},
    format::{speed, weekday_short},
    i18n::{L, Lf},
    theme::Palette,
};

/// The schedule's quick choices of days: id, label, the days (0 is Sunday).
fn day_sets() -> [(&'static str, &'static str, Vec<u8>); 3] {
    [
        ("every", L("Every day", "Каждый день"), (0..7).collect()),
        ("weekdays", L("Weekdays", "Будни"), vec![1, 2, 3, 4, 5]),
        ("weekends", L("Weekends", "Выходные"), vec![0, 6]),
    ]
}

/// The speed limits' words for the settings search: qBittorrent's «limit» and the everyday
/// ones (the titles say «Отдача», «Загрузка»).
pub(super) const LIMIT_WORDS: &str =
    "limit limits rate bandwidth speed throttle лимит лимиты ограничение ограничить скорость";

/// While the schedule's hours are on: the limits that act now and until when. The boxes hold the
/// ones that come back after that.
fn scheduled_now(s: &EngineSettings) -> Option<String> {
    let now = s.schedule_now.as_ref()?;
    let (up, down) = s.limits_now();
    let show = |k: Option<u32>| {
        k.map_or_else(
            || L("no limit", "без предела").to_owned(),
            |k| speed(u64::from(k) * 1024),
        )
    };
    let (up, down) = (show(up), show(down));
    Some(match &now.until {
        Some(t) => Lf!(
            "Until {t} the schedule's limits apply: ↑ {up}, ↓ {down}. Then the limits in these boxes return.",
            "До\u{a0}{t} действуют пределы расписания: ↑\u{a0}{up}, ↓\u{a0}{down}. Потом вернутся пределы из этих полей",
        ),
        None => Lf!(
            "Today the schedule's limits apply: ↑ {up}, ↓ {down}. Then the limits in these boxes return.",
            "Сегодня действуют пределы расписания: ↑\u{a0}{up}, ↓\u{a0}{down}. Потом вернутся пределы из этих полей",
        ),
    })
}

impl SettingsView {
    pub(super) fn speed(
        &mut self,
        app: &AppSettings,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let d = defaults::engine();
        let kbs = L("KB/s", "КБ/с");
        let (normal_up, normal_down) = s.normal_limits();
        let up = self.num_row(
            Num::new(Key::Up, L("Upload limit", "Предел отдачи"), normal_up)
            .hint(L(
                "For all torrents together. 1,000 KB/s ≈ 8 Mbit/s.",
                "На все раздачи вместе. 1 000 КБ/с\u{a0}≈ 8 Мбит/с",
            ))
            .unit(kbs)
            .default(d.upload_limit_kib),
            p,
            window,
            cx,
        )
        .warn(scheduled_now(s))
        .keywords(LIMIT_WORDS);
        let down = self.num_row(
            Num::new(Key::Down, L("Download limit", "Предел приёма"), normal_down)
                .hint(L(
                    "For all downloads together.",
                    "На все загрузки вместе",
                ))
                .unit(kbs)
                .default(d.download_limit_kib),
            p,
            window,
            cx,
        )
        .keywords(LIMIT_WORDS);
        let global = ui::Group::new(L("Full speed", "Полная скорость"))
            .icon("rocket")
            .about(L(
                "Caps for all torrents together while Quiet mode is off",
                "Общие пределы для всех раздач, пока тихий режим выключен",
            ))
            .row(up)
            .row(down);
        let quiet = ui::Group::new(L("Quiet mode", "Тихий режим"))
            .icon("feather")
            .about(L(
                "Spare limits for when torrents must keep out of the way: calls, games, a slow connection",
                "Запасные пределы на время, когда торренты не должны мешать: звонки, игры, медленный интернет",
            ))
            .rows(self.quiet_rows(s, p, window, cx));
        let (switch, hours) = self.schedule_rows(app, p, window, cx);
        let schedule = ui::Group::new(L("Schedule", "Расписание"))
            .icon("calendar-clock")
            .about(L(
                "Other limits at the hours and on the days you pick",
                "Другие пределы в выбранные часы и дни",
            ))
            .row(switch)
            .rows(hours);
        let rules = ui::Group::new(L("What the limits count", "Что считать в\u{a0}пределах"))
            .icon("calculator")
            .about(L(
                "Which traffic the limits count. Usually left alone",
                "Какой трафик учитывают пределы. Обычно не трогают",
            ))
            .rows(self.rate_rules(s, p, window, cx));

        div()
            .col()
            .child(global.build(p))
            .child(quiet.build(p))
            .child(schedule.build(p))
            .child(rules.build(p))
    }

    /// The schedule: its switch; then, for while it is on, the time, the days and the limits of
    /// that time.
    fn schedule_rows(
        &mut self,
        app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (ui::Row, [ui::Row; 4]) {
        let s = app.schedule.clone();
        let d = &defaults::window().schedule;
        let on = s.enabled;
        let kbs = L("KB/s", "КБ/с");

        let switch = ui::switch_row(
            "set-sch-on",
            on,
            L(
                "Other limits on a schedule",
                "Другие пределы по расписанию",
            ),
            p,
            window,
            cx,
        )
        .hint(ui::and_air(
            self.air_on(cx),
            L(
                "In those hours they replace the full-speed limits.",
                "В\u{a0}эти часы они заменяют пределы полной скорости",
            ),
            L(
                "Quiet mode still caps the upload through the VPN.",
                "Тихий режим по-прежнему ограничивает отдачу через VPN",
            ),
        ))
        .keywords("calendar hours календарь часы")
        .flips(on, d.enabled, cx, |this, cx, to| this.edit_app(cx, |a| to(&mut a.schedule.enabled)));

        // ---- the time of day ----------------------------------------------------------------
        let (from, from_err, from_focus) = self.time_box(Key::SchFrom, &s.from, !on, p, window, cx);
        let (to, to_err, _) = self.time_box(Key::SchTo, &s.to, !on, p, window, cx);
        let time_hint = if s.from > s.to {
            Lf!(
                "Overnight: from {from} until {to} the next day.",
                "Через полночь: с\u{a0}{from} до {to} следующего дня",
                from = s.from,
                to = s.to,
            )
        } else {
            L(
                "Such as 07:30 to 18:00. If it ends before it starts, it runs overnight.",
                "Например, с\u{a0}07:30 до 18:00. Если конец раньше начала, время идёт через полночь",
            )
            .to_owned()
        };
        let dash = div().text_color(p.text_3).child("—");
        let time_changed = s.from != d.from || s.to != d.to;
        let time = ui::Row::new("set-sch-time", L("Hours", "Часы"))
            .hint(time_hint)
            .error(from_err.or(to_err))
            .focus_on_label(from_focus)
            .control(
                div()
                    .row(8.)
                    .child(from)
                    .child(dash)
                    .child(to),
            )
            .sub(on)
            .changed(
                time_changed,
                cx.listener(|this, _, window, cx| {
                    let d = defaults::window().schedule.clone();
                    // The boxes show the default times at once, without an error left over.
                    this.reset(Key::SchFrom, d.from.clone(), window, cx);
                    this.reset(Key::SchTo, d.to.clone(), window, cx);
                    this.edit_app(cx, move |a| {
                        a.schedule.from = d.from;
                        a.schedule.to = d.to;
                    })
                }),
            );

        // ---- the days: each one, or a set of them at once ----------------------------------
        let mut days = ui::segmented(p);
        // The week starts on Monday in both languages; 0 is Sunday.
        for day in [1u8, 2, 3, 4, 5, 6, 0] {
            let picked = s.days.contains(&day);
            days = days.child(
                ui::segment(
                    SharedString::from(format!("set-day-{day}")),
                    weekday_short(day as usize),
                    picked,
                    p,
                )
                .min_w(px(38.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_app(cx, |a| {
                        let days = &mut a.schedule.days;
                        if picked {
                            days.retain(|x| *x != day);
                        } else {
                            days.push(day);
                            days.sort_unstable();
                        }
                    })
                })),
            );
        }
        let mut sets = ui::segmented(p);
        for (id, label, set) in day_sets() {
            let picked = s.days == set;
            let item = ui::segment(SharedString::from(format!("set-days-{id}")), label, picked, p);
            sets = sets.child(if picked {
                item
            } else {
                item.on_click(cx.listener(move |this, _, _, cx| {
                    let set = set.clone();
                    this.edit_app(cx, move |a| a.schedule.days = set);
                }))
            });
        }
        let no_days = s.days.is_empty();
        let days_row = ui::Row::new("set-sch-days", L("Days", "Дни"))
            .hint(L(
                "Tick days one by one or pick a set on the right.",
                "Отметьте дни по одному или выберите набор справа",
            ))
            .error(no_days.then_some(L(
                "Choose at least one day, or the schedule never starts.",
                "Выберите хотя бы один день, иначе расписание не включится",
            )))
            .keywords("weekdays weekends every day будни выходные каждый день")
            .wide()
            .control(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(12.))
                    .gap_y(px(8.))
                    .child(days)
                    .child(sets),
            )
            .sub(on)
            .changed(
                s.days != d.days,
                cx.listener(|this, _, _, cx| {
                    let days = defaults::window().schedule.days.clone();
                    this.edit_app(cx, move |a| a.schedule.days = days)
                }),
            );

        // ---- the limits of that time --------------------------------------------------------
        let up = self.num_row(
            Num::new(Key::SchUp, L("Upload on the schedule", "Отдача по расписанию"), s.up_kib)
                .unit(kbs)
                .sub(on)
                .default(d.up_kib),
            p,
            window,
            cx,
        );
        let down = self.num_row(
            Num::new(
                Key::SchDown,
                L("Download on the schedule", "Приём по расписанию"),
                s.down_kib,
            )
            .unit(kbs)
            .sub(on)
            .default(d.down_kib),
            p,
            window,
            cx,
        );
        (switch, [time, days_row, up, down])
    }

    /// A time of day ("HH:MM") as a box of the schedule's time row: saved on Enter or when the
    /// box is left (`commit_time`); what is wrong with the typed time; its focus. `inert`: the
    /// schedule is off.
    fn time_box(
        &mut self,
        key: Key,
        value: &str,
        inert: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, Option<String>, gpui_kit::FocusHandle) {
        let state = self.field(key, Some(value.to_owned()), "00:00", window, cx);
        self.titles.insert(key, L("Time", "Время").into());
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let error = self.fields.get(&key).and_then(|f| f.error.clone());
        let boxed = ui::text_box_inert(
            &state,
            focus.clone(),
            focused,
            error.is_some(),
            Some(72.),
            inert,
            p,
        );
        (boxed, error, focus)
    }
}
