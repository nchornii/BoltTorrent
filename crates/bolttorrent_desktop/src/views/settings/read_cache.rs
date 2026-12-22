//! Issue #37: how blocks are read from the disk for peers (Advanced): the mode, the RAM it may
//! take and its longest read (the engine's `Behaviour::read_mode`, `read_cache_mib`,
//! `longest_read_kib`; `librqbit::read_cache`).

use bolttorrent_core::ReadMode;
use gpui_kit::{Context, ParentElement as _, Styled as _, Window, div};

use super::{Key, Num, SettingsView, behaviour, defaults, ui};
use crate::{
    api::{AppSettings, EngineSettings},
    i18n::L,
    theme::Palette,
};

/// What a mode does, said under the choice while it is the chosen one.
fn mode_hint(mode: ReadMode) -> &'static str {
    match mode {
        ReadMode::Off => L(
            "Each 16 KB block a peer asks for is read from the disk on its own. An SSD needs nothing more. If you seed from a hard disk to many peers and it cannot keep up, choose “Read ahead”.",
            "Каждый блок в\u{a0}16\u{a0}КБ, который просит пир, читается с\u{a0}диска отдельно. Для SSD этого достаточно. Если вы раздаёте с\u{a0}жёсткого диска многим пирам и\u{a0}он не\u{a0}успевает, выберите «Наперёд».",
        ),
        ReadMode::Asked => L(
            "Blocks a peer has already asked for are read together. Nothing else is read.",
            "Блоки, которые пир уже запросил, читаются вместе. Ничего другого не\u{a0}читается",
        ),
        ReadMode::Ahead => L(
            "When a peer takes a piece in order, the blocks that follow are read before it asks: twice as many each time.",
            "Когда пир берёт кусок по порядку, следующие блоки читаются до его запроса, с\u{a0}каждым разом вдвое больше",
        ),
        ReadMode::Whole => L(
            "The rest of the piece is read in one go. A hard disk works least this way, but what was read is wasted when the peer leaves.",
            "Остаток куска читается за один раз. Так жёсткий диск работает меньше всего, но если пир ушёл, прочитанное пропадает",
        ),
    }
}

impl SettingsView {
    pub(super) fn read_cache_group(
        &mut self,
        app: &AppSettings,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let de = &defaults::engine().behaviour;
        let mode = s.behaviour.read_mode;
        let default = de.read_mode;
        let on = mode != ReadMode::Off;
        let choice = ui::choice(
            "set-read-mode",
            &[
                (ReadMode::Off, L("Off", "Выключен")),
                (ReadMode::Asked, L("Asked blocks", "Запрошенное")),
                (ReadMode::Ahead, L("Read ahead", "Наперёд")),
                (ReadMode::Whole, L("Whole pieces", "Кусок целиком")),
            ],
            mode,
            p,
            |v| {
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.edit_engine_behaviour(cx, move |b| b.read_mode = v)
                }))
            },
        );
        let row = ui::Row::new("set-read-mode-row", L("Read cache", "Кэш чтения"))
            .hint(ui::and_air(
                self.air_on(cx),
                mode_hint(mode),
                L(
                    "Seeding through the VPN uses the same cache.",
                    "Раздача через VPN пользуется этим же кэшем.",
                ),
            ))
            .keywords("hdd ssd disk cache ahead memory ram кэш чтение наперёд память жёсткий диск")
            .wide()
            .control(div().flex().child(choice))
            .changed(
                mode != default,
                cx.listener(move |this, _, _, cx| {
                    this.edit_engine_behaviour(cx, move |b| b.read_mode = default)
                }),
            );
        let memory = self.num_row(
            Num::new(
                Key::ReadCacheMib,
                L("Memory for it", "Памяти под него"),
                behaviour::value(Key::ReadCacheMib, s, app),
            )
            .hint(L(
                "One amount for all torrents. What was read stays there for a minute at most.",
                "Одна на все торренты. Прочитанное лежит в\u{a0}ней не\u{a0}дольше минуты",
            ))
            .unit(L("MB", "МБ"))
            .empty("64")
            .sub(on)
            .default(Some(de.read_cache_mib)),
            p,
            window,
            cx,
        );
        let longest = self.num_row(
            Num::new(
                Key::LongestReadKib,
                L("Longest read", "Читать за раз не больше"),
                behaviour::value(Key::LongestReadKib, s, app),
            )
            .hint(L(
                "A read also stops at the end of the piece.",
                "Чтение останавливается и\u{a0}на конце куска",
            ))
            .unit(L("KB", "КБ"))
            .empty("1024")
            .sub(on)
            .default(Some(de.longest_read_kib)),
            p,
            window,
            cx,
        );
        ui::Group::new(L("Reading for upload", "Чтение для отдачи"))
            .icon("hard-drive")
            .about(L(
                "Fewer and longer disk reads when many peers download from you. To see what it saves, click the session totals at the bottom of the window",
                "Меньше чтений с\u{a0}диска, и\u{a0}они длиннее, когда у\u{a0}вас качают многие. Что это даёт, видно по щелчку на итогах сессии внизу окна",
            ))
            .row(row)
            .row(memory)
            .row(longest)
    }
}
