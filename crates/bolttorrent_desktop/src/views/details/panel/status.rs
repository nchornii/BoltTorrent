//! The state of a torrent at the top of the panel: its sign, its colour, its words.

use super::*;
use crate::theme::Words as _;

/// The big figure and its unit.
const BIG: f32 = 40.;

/// The status line under the name: its dot, and the gap after the dot and after the word.
pub(super) const STATUS_DOT: f32 = 8.;

pub(super) const STATUS_GAP: f32 = 7.;

pub(super) fn content_word(c: ContentHint) -> &'static str {
    match c {
        ContentHint::Video => L("video", "видео"),
        ContentHint::Audio => L("audio", "аудио"),
        ContentHint::Image => L("images", "картинки"),
        ContentHint::Archive => L("archive", "архив"),
        ContentHint::Disk => L("disk image", "образ"),
        ContentHint::Book => L("book", "книга"),
        ContentHint::App => L("app", "программа"),
        ContentHint::Other => L("files", "файлы"),
    }
}

fn peers_n(n: u32) -> String {
    count(u64::from(n), ["peer", "peers"], ["пир", "пира", "пиров"])
}

/// The panel's status line of `t` (no place in the line of the queued): its word, and what goes
/// after it.
#[cfg(test)]
pub(crate) fn status_words(t: &Torrent, p: &Palette) -> (String, String) {
    let (_, _, word, rest) = status(t, None, p);
    (word, rest)
}

/// The state in a line: the dot's colour (and whether it glows), the word, and what goes after.
/// `place` is the place in line among the queued torrents, as the list counts it.
pub(super) fn status(t: &Torrent, place: Option<u32>, p: &Palette) -> (Hsla, bool, String, String) {
    let air = t.kind == Kind::Air;
    if let Some(e) = t.error.as_ref().filter(|_| t.asked.is_none()) {
        let word = if air {
            L("Not sharing", "Не отдаёт")
        } else {
            L("Error", "Ошибка")
        };
        return (p.red, false, word.into(), crate::present::engine_text(e));
    }
    // Issue #9: a check that reads nothing now, waiting its turn or paused midway.
    if let Some((word, rest)) = crate::present::check_aside(t) {
        return (p.text_3, false, word.into(), rest.into());
    }
    // Issue #42: a file somebody asked about is read now, whatever the torrent does.
    if t.file_check.is_some()
        && let Some((word, what)) = crate::present::check_now(t)
    {
        return (p.text_2, false, word.into(), what);
    }
    if let Some(r) = t.direct.as_ref().and_then(|d| d.retry.as_ref()) {
        let word = L("The connection broke", "Связь прервалась");
        return (p.amber, false, word.into(), crate::present::asked_again(r));
    }
    match t.state {
        // The cause and what goes with it (issue #39). Its share is the big figure right under
        // the line.
        StateName::Paused | StateName::Done => {
            let stop = Stop::of(t).unwrap_or(Stop::ByHand);
            (p.text_3, false, stop.word().into(), stop.aside(t))
        }
        // Issue #9: the file it reads now and how far into it (the big figure is the percent).
        StateName::Checking => match crate::present::check_now(t) {
            Some((word, what)) => (p.text_2, false, word.into(), what),
            None => (
                p.text_2,
                false,
                L("Checking the files", "Проверка файлов").into(),
                percent(f64::from(t.check_fraction.unwrap_or(0.))),
            ),
        },
        StateName::Moving => (
            p.text_2,
            false,
            L("Moving the files", "Перенос файлов").into(),
            percent(f64::from(t.check_fraction.unwrap_or(0.))),
        ),
        StateName::WaitingAdapter => (
            p.amber,
            false,
            L("Waiting for the VPN adapter", "Ждёт адаптер VPN").into(),
            L("seeding goes on once it is back", "вернётся — раздача продолжится").into(),
        ),
        StateName::WaitingNetwork => (
            p.amber,
            false,
            L("Waiting for the network", "Ждёт сеть").into(),
            String::new(),
        ),
        // A big list loads in steps at a start: nothing of it is lost meanwhile.
        StateName::Loading => (
            p.text_2,
            false,
            L("Waiting to load", "Ещё не открыта").into(),
            L("the list loads in steps", "список открывается по частям").into(),
        ),
        StateName::Queued => (
            p.text_3,
            false,
            L("Queued", "В очереди").into(),
            place
                .map(|q| Lf!("number {q}", "№ {q}"))
                .unwrap_or_default(),
        ),
        StateName::Downloading => {
            let mut rest = if t.down_bps > 0 {
                format!("↓ {}", speed(t.down_bps))
            } else {
                L("nothing is coming", "ничего не приходит").to_owned()
            };
            // Issue #32: its files on the disk are not checked yet.
            if let Some(unread) = crate::present::rest_words(t) {
                rest += &format!(" · {unread}");
            }
            (
                p.k,
                t.down_bps > 0,
                L("Downloading", "Качается").into(),
                rest,
            )
        }
        StateName::Seeding | StateName::Error => {
            let word = if air {
                L("Sharing", "Отдаёт")
            } else {
                L("Seeding", "Раздаётся")
            };
            if t.up_bps > 0 {
                (
                    p.k,
                    true,
                    word.into(),
                    format!("↑ {} · {}", speed(t.up_bps), peers_n(t.peers_connected)),
                )
            } else if t.peers_connected > 0 {
                (
                    p.text_3,
                    false,
                    L("Connected", "На связи").into(),
                    Lf!(
                        "{peers}, nobody is downloading now",
                        "{peers}, сейчас никто не качает",
                        peers = peers_n(t.peers_connected),
                    ),
                )
            } else {
                (
                    p.text_3,
                    false,
                    L("Waiting for peers", "Ждёт пиров").into(),
                    L("nobody is connected", "никто не подключён").into(),
                )
            }
        }
    }
}

/// The big figure of the panel's head with its unit, and the facts beside it: value over label.
/// They go from the right when the column has no room for them (125 % text in a 300 px column ran
/// them together).
#[allow(clippy::too_many_arguments)]
pub(in crate::views::details) fn head_figures(
    digits: String,
    unit: String,
    ink: Hsla,
    facts: Vec<(String, String)>,
    room: Option<f32>,
    p: &Palette,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Div {
    let side = |v: String, label: String| {
        div()
            .col()
            .pb(px(1.))
            .min_w_0()
            .child(
                div()
                    .text(14., 18.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .font_features(theme::tnum())
                    .whitespace_nowrap()
                    .child(v),
            )
            .child(
                div()
                    .text(11.5, 14.)
                    .text_color(p.text_3)
                    .whitespace_nowrap()
                    .child(label),
            )
    };
    let mut used = figures_width(window, &digits, theme::fs(BIG), FontWeight::SEMIBOLD)
        + 4.
        + text_width(window, &unit, theme::fs(UNIT), FontWeight::MEDIUM)
        + 6.;
    let mut sides = Vec::new();
    for (v, label) in facts {
        let w = figures_width(window, &v, theme::fs(14.), FontWeight::SEMIBOLD)
            .max(figures_width(window, &label, theme::fs(11.5), FontWeight::NORMAL));
        if used + 18. + w > room.unwrap_or(f32::MAX) {
            break;
        }
        used += 18. + w;
        sides.push(side(v, label));
    }
    let fig = with_unit(
        figure("panel-fig", &digits, BIG, ink, window, cx),
        BIG,
        unit,
        UNIT,
        p.text_2,
    );
    div().flex().items_end().gap(px(18.)).child(fig).children(sides)
}
