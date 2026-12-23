//! The speed menu, one for both looks: Quiet mode, the ready-made limits of the download and the
//! upload, which are the user's to edit (issue #60), and the way to Settings → Speed. Classic hangs
//! it from the limits of its toolbar, Tablo from those of the title bar ([`SpeedMenu`] keeps it on
//! screen there). The lists of one torrent's limits take their speeds and words from here too.

use std::{cell::Cell, rc::Rc};

use gpui_kit::component::menu::PopupMenu;
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Context, DismissEvent, Entity, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Styled as _, Subscription, Window, anchored, canvas, deferred, div, point,
    prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use bolttorrent_core::{LEAST_LIMIT_KIB, MOST_LIMIT_KIB};

use crate::{
    api::{EngineSettings, SpeedLists, SpeedMode},
    format::{decimal, per_second, units},
    i18n::{L, Lf},
    model::{AppModel, SettingsSection, SpeedList},
    theme,
    views::tablo::anim,
};

/// The speeds the menus offer, as they were edited (`views::dialogs::speeds`).
pub fn lists(m: &AppModel) -> SpeedLists {
    m.app.as_ref().map(|a| a.behaviour.speeds.clone()).unwrap_or_default()
}

/// A limit as people say it: «2 МБ/с», «1,5 МБ/с», «750 КБ/с». Two limits never read the same
/// unless they are nearly one: 1000 KB/s is not 1 MB/s here, and hundredths are written.
pub fn kib(k: u32) -> String {
    let (n, unit) = match k {
        0..1024 => (f64::from(k), 1),
        1024..0x10_0000 => (f64::from(k) / 1024., 2),
        _ => (f64::from(k) / 1024. / 1024., 3),
    };
    let text = format!("{n:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
    format!("{}\u{a0}{}{}", decimal(text), units()[unit], per_second())
}

/// A speed as people type it, in KiB/s: «15 MB/s», «1,5 мб», «750k». A unit has to be there: 15
/// alone could be both. Else what is wrong with it, in words.
pub fn typed(text: &str) -> Result<u32, String> {
    let text: String = text.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let at = text.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ','))).unwrap_or(text.len());
    let (number, unit) = text.split_at(at);
    let said = || L(
        "Write a speed such as 15 MB/s or 750 KB/s.",
        "Напишите скорость так: 15 МБ/с или 750 КБ/с.",
    ).to_owned();
    if !number.contains(|c: char| c.is_ascii_digit()) {
        return Err(said());
    }
    if unit.is_empty() {
        return Err(Lf!(
            "Add the unit: {number} MB/s or {number} KB/s.",
            "Добавьте единицу: {number} МБ/с или {number} КБ/с.",
        ));
    }
    // What is after the unit can only be "a second".
    let (unit, rest) = unit.split_once('/').map_or((unit, None), |(u, rest)| (u, Some(rest)));
    let own = per_second().trim_start_matches('/').to_lowercase();
    if rest.is_some_and(|r| !"s|sec|с|сек".split('|').any(|w| w == r) && r != own) {
        return Err(said());
    }
    // In one text each: two literals side by side, English and Russian, are for the translators.
    let words = [
        ("k|kb|kib|к|кб|киб", 1.),
        ("m|mb|mib|м|мб|миб", 1024.),
        ("g|gb|gib|г|гб|гиб", 1024. * 1024.),
    ];
    let of = |(i, (names, times)): (usize, &(&str, f64))| {
        (names.split('|').any(|n| n == unit) || units()[i + 1].to_lowercase() == unit).then_some(*times)
    };
    let times = words.iter().enumerate().find_map(of).ok_or_else(said)?;
    // «1,500 KB/s» is fifteen hundred: nobody means a thousandth of a kilobyte.
    let thousands = times == 1. && number.rsplit_once([',', '.']).is_some_and(|(_, end)| end.len() == 3);
    let number = if thousands { number.replace([',', '.'], "") } else { number.replace(',', ".") };
    let kib = (number.parse::<f64>().map_err(|_| said())? * times).round();
    if kib < f64::from(LEAST_LIMIT_KIB) {
        return Err(Lf!("The slowest limit is {speed}.", "Самый низкий предел: {speed}.", speed = self::kib(LEAST_LIMIT_KIB)));
    }
    if kib > f64::from(MOST_LIMIT_KIB) {
        return Err(Lf!("The fastest limit is {speed}.", "Самый высокий предел: {speed}.", speed = self::kib(MOST_LIMIT_KIB)));
    }
    Ok(kib as u32)
}

/// The limits in effect: «↓ 2 МБ/с · ↑ 512 КБ/с», only the one there is, or none.
pub fn limits_text(s: &EngineSettings) -> Option<String> {
    let (up, down) = s.limits_now();
    let parts: Vec<String> = [("↓", down), ("↑", up)]
        .into_iter()
        .filter_map(|(sign, k)| k.map(|k| format!("{sign} {}", kib(k))))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// What Quiet mode holds the speeds to.
fn quiet_text(s: &EngineSettings) -> String {
    let up = kib(s.quiet_up_kib());
    match s.alt.down_kib {
        None => Lf!("Quiet mode: upload up to {up}", "Тихий режим: отдача до {up}"),
        Some(d) => Lf!(
            "Quiet mode: ↓ {down} · ↑ {up}",
            "Тихий режим: ↓ {down} · ↑ {up}",
            down = kib(d),
        ),
    }
}

/// The choices of one direction: no limit, the speeds of its list, and the limit set now when it is
/// not among them. `now` is none while none of them is in effect: Quiet mode holds this direction,
/// or the torrents differ.
pub fn choices(now: Option<Option<u32>>, steps: &[u32]) -> Vec<(String, Option<u32>, bool)> {
    let mut all = steps.to_vec();
    if let Some(Some(n)) = now
        && !steps.contains(&n)
    {
        all.push(n);
        all.sort_unstable();
    }
    std::iter::once(None)
        .chain(all.into_iter().map(Some))
        .map(|k| {
            let label = k.map_or_else(|| L("No limit", "Без предела").to_owned(), kib);
            (label, k, now == Some(k))
        })
        .collect()
}

/// The word of a speed that is typed once, at the end of a list's title.
pub fn other() -> &'static str {
    L("Other…", "Другая…")
}

pub fn edit_label() -> &'static str {
    L("Edit speeds…", "Изменить скорости…")
}

/// The menu, and how many lines and rules it has; none before the engine said its settings.
pub fn build(
    model: &Entity<AppModel>,
    window: &mut Window,
    cx: &mut App,
) -> Option<(Entity<PopupMenu>, (usize, usize))> {
    let s = model.read(cx).engine_now()?;
    let own = lists(model.read(cx));
    let quiet = s.speed_mode == SpeedMode::Quiet;
    let down = (!(quiet && s.alt.down_kib.is_some())).then_some(s.download_limit_kib);
    let up = (!quiet).then_some(s.upload_limit_kib);
    let lists = [
        (L("Download", "Приём"), false, choices(down, &own.down)),
        (L("Upload", "Отдача"), true, choices(up, &own.up)),
    ];
    let lines = 3 + lists.iter().map(|(_, _, c)| c.len() + 1).sum::<usize>();
    let model = model.clone();
    // Whole while the window has room for it: a long menu of gpui-component's stops halfway.
    let high = crate::chrome::room(window).height - px(16.);
    let menu = PopupMenu::build(window, cx, move |menu, _, _| {
        let m = model.clone();
        // First, under the pointer that opened the menu: what is switched every evening.
        let mut menu = menu
            .max_h(high)
            .scrollable(true)
            .item(
                theme::menu_hinted(quiet_text(&s), "Ctrl+Shift+Q", false)
                    .checked(quiet)
                    .icon(theme::menu_icon(None, quiet))
                    .on_click(move |_, _, cx| m.update(cx, |m, cx| m.toggle_quiet(cx))),
            )
            .separator();
        for (title, up, choices) in lists {
            let m = model.clone();
            menu = menu.item(theme::menu_title_with(title, other()).on_click(move |_, _, cx| {
                m.update(cx, |m, cx| m.ask_speed(up, Vec::new(), cx))
            }));
            for (label, k, on) in choices {
                let m = model.clone();
                menu = menu.item(
                    theme::menu_item(label)
                        .checked(on)
                        .icon(theme::menu_icon(None, on))
                        .on_click(move |_, _, cx| {
                            m.update(cx, |m, cx| m.set_speed_limit(up, k, cx))
                        }),
                );
            }
            menu = menu.separator();
        }
        let (m, edits) = (model.clone(), model.clone());
        menu.item(
            theme::menu_item(edit_label())
                .icon(theme::menu_icon(Some("pencil"), false))
                .on_click(move |_, _, cx| {
                    edits.update(cx, |m, cx| m.edit_speeds(SpeedList::Down, cx))
                }),
        )
        .item(
            theme::menu_item(L("Speed settings…", "Настройки скорости…"))
                .icon(theme::menu_icon(Some("gauge"), false))
                .on_click(move |_, _, cx| {
                    m.update(cx, |m, cx| {
                        m.open_settings(true, Some(SettingsSection::Speed), cx)
                    })
                }),
        )
        .min_w(px(232.))
    });
    Some((menu, (lines, 3)))
}

/// What takes a speed that was pressed; none: no limit.
pub type OnSpeed = Rc<dyn Fn(Option<u32>, &mut Window, &mut App)>;

/// The speeds of one torrent's list for a box of the dialogs: «No limit», the speeds, the way to
/// edit them. `pick` takes the one pressed.
pub fn for_box(
    model: &Entity<AppModel>,
    now: Option<Option<u32>>,
    pick: OnSpeed,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PopupMenu> {
    let choices = choices(now, &lists(model.read(cx)).torrent);
    let model = model.clone();
    let high = crate::chrome::room(window).height - px(16.);
    PopupMenu::build(window, cx, move |menu, _, _| {
        let mut menu = menu.max_h(high).scrollable(true);
        for (label, k, on) in choices {
            let pick = pick.clone();
            menu = menu.item(
                theme::menu_item(label)
                    .checked(on)
                    .icon(theme::menu_icon(None, on))
                    .on_click(move |_, window, cx| pick(k, window, cx)),
            );
        }
        menu.separator().item(
            theme::menu_item(edit_label())
                .icon(theme::menu_icon(Some("pencil"), false))
                .on_click(move |_, _, cx| {
                    model.update(cx, |m, cx| m.edit_speeds(SpeedList::Torrent, cx))
                }),
        )
    })
}

/// The speed menu of Tablo's title bar: where its button is, the menu while it is open, and
/// the one on its way out.
#[derive(Default)]
pub struct SpeedMenu {
    /// Its button, as it was drawn last.
    button: Rc<Cell<Bounds<Pixels>>>,
    open: Option<(Entity<PopupMenu>, Point<Pixels>, Subscription)>,
    gone: Option<(Entity<PopupMenu>, Point<Pixels>)>,
    /// What had the focus before the menu took it.
    back: Option<FocusHandle>,
}

impl SpeedMenu {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// For the button: says where it is drawn.
    pub fn probe(&self) -> impl IntoElement + use<> {
        let at = self.button.clone();
        canvas(move |b, _, _| at.set(b), |_, _, _, _| {})
            .cover()
    }

    /// A press on the button: the menu opens under it, or goes when it was there (the press itself
    /// has closed it by then).
    pub fn press<V: 'static>(
        view: &mut V,
        of: fn(&mut V) -> &mut SpeedMenu,
        model: &Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        let model = model.clone();
        let menu = move |window: &mut Window, cx: &mut App| build(&model, window, cx).map(|(menu, _)| menu);
        Self::press_for(view, of, menu, window, cx);
    }

    /// The same for another menu that hangs from a button of its own.
    pub fn press_for<V: 'static>(
        view: &mut V,
        of: impl Fn(&mut V) -> &mut SpeedMenu + Copy + 'static,
        make: impl FnOnce(&mut Window, &mut App) -> Option<Entity<PopupMenu>>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        let me = of(view);
        if me.gone.is_some() {
            return;
        }
        if let Some((menu, _, _)) = &me.open {
            let menu = menu.clone();
            menu.update(cx, |_, cx| cx.emit(DismissEvent));
            return;
        }
        let b = me.button.get();
        let Some(menu) = make(window, cx) else {
            return;
        };
        let at = point(b.right(), b.bottom() + px(4.));
        let sub = cx.subscribe_in(&menu, window, move |view, _, _: &DismissEvent, window, cx| {
            let me = of(view);
            // It leaves as it was drawn; the subscription goes with it.
            me.gone = me.open.take().map(|(menu, at, _)| (menu, at));
            if let Some(back) = me.back.take() {
                window.focus(&back, cx);
            }
            cx.notify();
        });
        let fh = menu.read(cx).focus_handle(cx);
        let back = window.focused(cx);
        window.focus(&fh, cx);
        let me = of(view);
        me.back = back;
        me.open = Some((menu, at, sub));
        cx.notify();
    }

    /// Esc reaches the bar as the window's own key: it closes the menu. True when it was open.
    pub fn close(&self, cx: &mut App) -> bool {
        let Some((menu, _, _)) = &self.open else {
            return false;
        };
        menu.clone().update(cx, |_, cx| cx.emit(DismissEvent));
        true
    }

    /// The menu this frame, over everything; none once it has left.
    pub fn draw(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let v = anim::pop(window, cx, id, self.open.is_some());
        if v.is_none() {
            self.gone = None;
        }
        let open = self.open.as_ref().map(|(m, at, _)| (m.clone(), *at, true));
        let gone = self.gone.clone().map(|(m, at)| (m, at, false));
        let (v, (menu, at, live)) = v.zip(open.or(gone))?;
        let card = div()
            .relative()
            .debug_selector(|| "speed-menu".into())
            .child(menu)
            // On its way out it is only a picture: it takes no clicks.
            .when(!live, |d| d.child(div().absolute().inset_0().occlude()));
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(anim::popped(card, v, false)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    #[test]
    fn a_whole_limit_has_no_tenths() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let said = |k| kib(k).replace('\u{a0}', " ");
        assert_eq!(said(20 * 1024), "20 МБ/с");
        assert_eq!(said(1536), "1,5 МБ/с");
        assert_eq!(said(512), "512 КБ/с");
        assert_eq!(said(1280), "1,25 МБ/с");
        set_lang(Lang::En);
        let said = |k| kib(k).replace('\u{a0}', " ");
        assert_eq!((said(1024), said(1000), said(1023)), ("1 MB/s".into(), "1000 KB/s".into(), "1023 KB/s".into()));
        // As it was typed: 1.3 MB is no whole number of KB.
        assert_eq!((said(1331), said(100), said(MOST_LIMIT_KIB)), ("1.3 MB/s".into(), "100 KB/s".into(), "4 GB/s".into()));
    }

    #[test]
    fn a_speed_is_read_as_people_write_it() {
        let _g = TEST_LOCK.lock();
        for lang in [Lang::En, Lang::Ru] {
            set_lang(lang);
            for (text, want) in [
                ("15 MB/s", 15 * 1024),
                ("15mb", 15 * 1024),
                ("  40 m ", 40 * 1024),
                ("750 KB/s", 750),
                ("750k", 750),
                ("1.5 MB/s", 1536),
                ("1,5 МБ/с", 1536),
                ("1,5мб", 1536),
                ("0,75 Мб/сек", 768),
                ("512 КБ/с", 512),
                ("1 500 КБ/с", 1500),
                ("1,500 KB/s", 1500),
                ("1\u{a0}000 KiB/s", 1000),
                ("1 GB/s", 1024 * 1024),
                ("4 ГБ/с", MOST_LIMIT_KIB),
                ("16 kb/s", LEAST_LIMIT_KIB),
            ] {
                assert_eq!(typed(text), Ok(want), "{text}");
            }
            for text in ["", "fast", "MB/s", "15 Mbit/s", "15 Mbps", "100 мбит/с", "15 MB/h", "1.2.3 MB/s", ".", ", KB/s", "-5 MB/s", "5 B/s"] {
                assert!(typed(text).is_err(), "{text}");
            }
            // What the menus say can be typed back.
            for k in [16, 750, 1000, 1023, 1024, 1280, 1331, 1536, 15360, 40960, 153_600, MOST_LIMIT_KIB] {
                assert_eq!(typed(&kib(k)), Ok(k), "{}", kib(k));
            }
        }
        set_lang(Lang::En);
        assert_eq!(typed("15").unwrap_err(), "Add the unit: 15 MB/s or 15 KB/s.");
        assert_eq!(typed("15 KB/s").unwrap_err().replace('\u{a0}', " "), "The slowest limit is 16 KB/s.");
        assert_eq!(typed("5 GB/s").unwrap_err().replace('\u{a0}', " "), "The fastest limit is 4 GB/s.");
    }

    #[test]
    fn a_limit_of_ones_own_stands_among_the_steps() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let list = SpeedLists::default().up;
        let on = |now| {
            choices(now, &list)
                .into_iter()
                .filter(|(_, _, on)| *on)
                .map(|(label, k, _)| (label, k))
                .collect::<Vec<_>>()
        };
        assert_eq!(on(Some(None)), [("No limit".to_owned(), None)]);
        assert_eq!(on(Some(Some(512))), [(kib(512), Some(512))]);
        let own = choices(Some(Some(700)), &list);
        let order: Vec<_> = own.iter().map(|(_, k, _)| *k).collect();
        assert_eq!(
            order,
            [None, Some(256), Some(512), Some(700), Some(1024), Some(2048), Some(5120)]
        );
        // Quiet mode holds it: none of these is in effect.
        assert!(on(None).is_empty());
    }
}
