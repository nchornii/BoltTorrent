//! Issue #37: which finished downloads seed when there are more of them than places
//! (Connections, under "Seed at once"): the ones the swarm needs most, and how often that
//! changes (the engine's `ShareSettings::rotation`; `bolttorrent_core::rotation`).

use bolttorrent_core::rotation::{MAX_MINS, RotationSettings};
use gpui_kit::{Context, StatefulInteractiveElement as _, Window};

use super::{
    Key, Num, SettingsView,
    advice::{Advice, advices},
    defaults, fmt_num,
    help::Term,
    ui,
};
use crate::{
    api::EngineSettings,
    i18n::{L, Lf},
    theme::Palette,
};

/// The range of both boxes, and what to say outside it.
pub(super) fn spec() -> (u32, u32, String) {
    let max = fmt_num(u64::from(MAX_MINS));
    let text = Lf!(
        "Enter whole minutes from 1 to {max} (a week), or leave it empty for the default.",
        "Целое число минут от 1 до {max} (неделя). Пусто: по умолчанию",
    );
    (1, MAX_MINS, text)
}

impl SettingsView {
    /// Saves one of the two boxes; empty is the default.
    pub(super) fn save_rotation_number(&mut self, key: Key, v: Option<u32>, cx: &mut Context<Self>) {
        let d = RotationSettings::default();
        self.save_share(cx, |x| match key {
            Key::RotationInterval => x.rotation.interval_mins = v.unwrap_or(d.interval_mins),
            _ => x.rotation.min_active_mins = v.unwrap_or(d.min_active_mins),
        });
    }

    pub(super) fn rotation_rows(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let d = defaults::engine().share.rotation;
        let now = s.share.rotation;
        let capped = s.max_active_seeds.is_some() || s.share.max_active_torrents.is_some();
        // Without a limit every finished download seeds and there is nothing to choose from.
        let waits = (!capped).then(|| {
            let set = ui::button("set-rotation-cap", None, L("Set the number", "Указать число"), p).on_click(
                cx.listener(|this, _, window, cx| this.focus_field(Key::Seeds, "set-num-Seeds", window, cx)),
            );
            Advice::calm(L(
                "Works once “Seed at once” has a number: without it every finished download seeds",
                "Заработает, когда в\u{a0}«Раздавать одновременно» будет число: без него раздаются все готовые загрузки",
            ))
            .act(set)
        });
        let switch = ui::switch_row(
            "set-rotation",
            now.enabled,
            L("Rarest downloads first", "Сначала самые редкие"),
            p,
            window,
            cx,
        )
        .hint(L(
            "Places go to finished downloads with the fewest seeds per downloading peer.",
            "Места получают те готовые загрузки, где меньше всего сидов на\u{a0}каждого, кто качает",
        ))
        .below_all(advices(waits.into_iter().collect(), p))
        .help(Term::Rotation)
        .keywords("rotation rare queue seeds scrape ротация редкие очередь сиды")
        .flips(now.enabled, d.enabled, cx, |this, cx, to| this.save_share(cx, |x| to(&mut x.rotation.enabled)));
        let minutes = |key, label, value: u32, default: u32| {
            Num::new(key, label, Some(value))
                .unit(L("min", "мин"))
                .empty(default.to_string())
                .sub(now.enabled)
                .default(Some(default))
        };
        let interval = minutes(
            Key::RotationInterval,
            L("Compare them again every", "Сравнивать заново каждые"),
            now.interval_mins,
            d.interval_mins,
        );
        let least = minutes(
            Key::RotationMinActive,
            L("Each one seeds for at least", "Каждая раздаётся не\u{a0}меньше"),
            now.min_active_mins,
            d.min_active_mins,
        )
        .hint(L(
            "After that it stops only for one that needs seeds clearly more.",
            "Потом она остановится, только если другой сиды нужны заметно больше",
        ));
        vec![
            switch,
            self.num_row(interval, p, window, cx),
            self.num_row(least, p, window, cx),
        ]
    }
}
