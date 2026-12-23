//! «Почему медленно?» in the details: the sentence of `crate::why` over a download's overview,
//! with the one button that helps. The same plate in Tablo's panel and in Classic's pane.

use std::time::Instant;

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    api::{SessionStats, StateName, Torrent},
    i18n::L,
    model::SettingsSection,
    theme::{self, Palette},
    trouble,
    views::{
        list::{actions as row_actions, menu::RowAct, sort::queue_numbers},
        session_ctl,
    },
    why::{Act, Steady, Why, World, why},
};

use super::{
    DetailsTab, DetailsView,
    ui::{Variant, button},
};

/// The cause shown and what it is worked out from besides the snapshot.
#[derive(Default)]
pub(super) struct Cause {
    steady: Steady,
    disk: bolttorrent_core::slow::DiskWait,
    disk_wait_ms: Option<u32>,
    /// «Изменить» led to Options: the box of the download limit takes the focus there.
    pub to_limit: bool,
}

impl Cause {
    /// What the session wrote of its downloads of late. How long the reads for uploads wait is no
    /// reason for a slow download (issue #66).
    pub fn note_disk(&mut self, s: &SessionStats) {
        self.disk_wait_ms = self.disk.look(s.io_written_jobs, s.io_write_us_total);
    }

    /// Nobody asks about the disk now: the next look begins anew.
    pub fn forget_disk(&mut self) {
        self.disk.forget();
        self.disk_wait_ms = None;
    }
}

impl DetailsView {
    /// Whether the disk's figures are worth asking for: only a download that runs slowly.
    pub(super) fn wants_disk(&self, cx: &Context<Self>) -> bool {
        let t = self.hash.as_deref().and_then(|h| self.model.read(cx).torrent(h));
        t.is_some_and(|t| {
            t.state == StateName::Downloading && t.down_bps > 0 && t.down_bps < bolttorrent_core::slow::SLOW_BPS
        })
    }

    /// Why `t` is slow or stands, as it is shown now.
    pub(super) fn cause(&mut self, t: &Torrent, cx: &Context<Self>) -> Option<Why> {
        let m = self.model.read(cx);
        let s = m.snap.as_deref()?;
        let place = (t.state == StateName::Queued).then(|| {
            let of = queue_numbers(&m.list_torrents()).into_iter();
            of.into_iter().find(|(h, _)| *h == t.info_hash).map(|(_, n)| n)
        });
        let w = World {
            place: place.flatten(),
            guard_gb: m.app.as_ref().map_or(
                bolttorrent_services::DEFAULT_DISK_GUARD_MIN_GB,
                |a| a.disk_guard_min_gb,
            ),
            disk_wait_ms: self.why.disk_wait_ms,
            now: crate::model::unix_now(),
        };
        let new = why(t, s, &w);
        self.why.steady.settle(&t.info_hash, new, Instant::now())
    }

    /// The plate. `wide`: the button stands at its right end, not under the words.
    pub(super) fn why_plate(
        &self,
        t: &Torrent,
        cause: &Why,
        wide: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let grave = cause.grave(t);
        let sign = theme::svg_icon_as(
            cause.icon(),
            16.,
            if grave { p.amber } else { p.text_2 },
            grave,
        );
        let button = cause.act().map(|act| {
            let hash = t.info_hash.clone();
            button("why-act", Variant::Ghost, true, None, act.label(), false, p)
                .debug_selector(|| "why-act".into())
                .on_click(cx.listener(move |this, _, _, cx| this.help(&act, &hash, cx)))
        });
        let words = div()
            .debug_selector(|| "why-words".into())
            .text(12.5, 17.)
            .text_color(p.text)
            .font_features(theme::tnum())
            .child(cause.text());
        div()
            .debug_selector(|| "why-plate".into())
            .py(px(9.))
            .px(px(12.))
            .rounded(theme::r(10.))
            .bg(p.raise)
            .border_1()
            .border_color(p.line)
            .flex()
            .gap(px(8.))
            .when(wide, |d| d.items_center())
            // As high as the first line, so the sign stands in its middle.
            .child(div().flex_shrink_0().h(theme::fs(17.)).flex().items_center().child(sign))
            .map(|d| {
                if wide {
                    d.child(words.rest()).children(button)
                } else {
                    d.child(
                        div()
                            .rest()
                            .col()
                            .items_start()
                            .gap(px(9.))
                            .child(words)
                            .children(button),
                    )
                }
            })
            .into_any_element()
    }

    /// Does what the plate's button says.
    fn help(&mut self, act: &Act, hash: &str, cx: &mut Context<Self>) {
        let h = hash.to_owned();
        let model = self.model.clone();
        let settings = |section, row: &str, cx: &mut Context<Self>| {
            model.update(cx, |m, cx| m.open_settings_at(section, row, cx));
        };
        match act {
            Act::NetworkSettings => settings(SettingsSection::Network, "set-in-port-row", cx),
            Act::CommonLimit => settings(SettingsSection::Speed, "set-num-Down", cx),
            Act::ScheduleLimit => settings(SettingsSection::Speed, "set-num-SchDown", cx),
            Act::CategoryLimit(name) => model.update(cx, |m, cx| {
                m.settings_start = Some(format!("cat:{name}@set-catrule-down-row"));
                m.open_settings(true, Some(SettingsSection::Downloads), cx);
            }),
            Act::OwnLimit => {
                self.why.to_limit = true;
                self.turn_to(DetailsTab::Options, cx);
            }
            Act::ResumeAll => row_actions::pause_all(&model, false, cx),
            Act::ResumeSession => session_ctl::pause(&model, false, cx),
            Act::MoveFiles => self.move_files(h, cx),
            Act::CheckFirst => row_actions::run(&model, RowAct::CheckFirst, Some(hash), cx),
            Act::StartNow => self.fire(
                L("Couldn't start it", "Не удалось начать загрузку"),
                move |b| b.set_forced(&h, true),
                cx,
            ),
            Act::FullSpeed => model.update(cx, |m, cx| m.toggle_quiet(cx)),
            Act::FindAnother => {
                let name = model.read(cx).torrent(hash).map(|t| words_of(&t.name));
                model.update(cx, |m, cx| m.search_for(name.unwrap_or_default(), cx));
            }
            Act::AskTrackers => model.update(cx, |m, cx| trouble::ask_again(m, vec![h], cx)),
        }
    }
}

/// A torrent's name as words to search by: «The.Film.2026.1080p» has dots where a person types
/// spaces.
fn words_of(name: &str) -> String {
    if name.contains(' ') {
        name.to_owned()
    } else {
        name.replace(['.', '_'], " ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_is_judged_by_what_moved_between_two_looks() {
        let demo = crate::api::demo::DemoBackend::without_clock(Default::default());
        let mut s =
            futures::executor::block_on(crate::api::Backend::session_stats(&demo)).unwrap();
        let mut c = Cause::default();
        (s.io_written_jobs, s.io_write_us_total) = (1000, 900_000_000);
        c.note_disk(&s);
        assert_eq!(c.disk_wait_ms, None, "one look tells nothing of now");
        (s.io_written_jobs, s.io_write_us_total) = (1100, 940_000_000);
        c.note_disk(&s);
        assert_eq!(c.disk_wait_ms, Some(400));
        // Uploads that wait for the disk hold up no download.
        s.io_written_jobs += 100;
        s.io_started_jobs += 5000;
        s.io_wait_us_total += 5000 * 1_300_000;
        c.note_disk(&s);
        assert_eq!(c.disk_wait_ms, Some(0));
        // A new session counts from zero.
        (s.io_written_jobs, s.io_write_us_total) = (50, 1000);
        c.note_disk(&s);
        assert_eq!(c.disk_wait_ms, None);
    }

    #[test]
    fn a_name_with_dots_is_searched_by_its_words() {
        assert_eq!(words_of("The.Film.2026.1080p"), "The Film 2026 1080p");
        assert_eq!(words_of("Arch Linux 2026.12.01"), "Arch Linux 2026.12.01");
    }
}
