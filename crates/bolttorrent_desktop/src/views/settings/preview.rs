//! «Оформление»'s live preview: a small drawing of the window in one theme. Tablo is the title
//! bar with the tabs, the tiles and the list; Classic is the menu, the tool bar, the side bar
//! and the table. The torrents are made up and nothing in it moves or reads live data, so it
//! costs one plain layout when the page is drawn. It takes the palette to show (the chosen
//! theme, or the one under the pointer) and the window's own fonts, text size, corners and
//! density, which `theme` already holds for every view. It is as wide as the column it stands in
//! (`appearance::aside_width`, 288 to 380 px), so it shows only what a narrow window would.

use gpui_kit::{
    AnyElement, Div, FontWeight, Hsla, IntoElement as _, ParentElement as _, Styled as _, div,
    point, prelude::FluentBuilder as _, px, relative,
};

use crate::{
    brand,
    i18n::L,
    prefs::Look,
    tabs::TabId,
    theme::{self, Palette},
};

/// A made-up torrent of the drawing.
struct Row {
    name: &'static str,
    line: (&'static str, &'static str),
    ratio: (&'static str, &'static str),
    up: (&'static str, &'static str),
    done: f32,
}

// `done` never ends under the figure in the middle of Classic's bar: the figure has one colour.
const ROWS: [Row; 7] = [
    Row {
        name: "Blender Open Movies 4K",
        line: ("230 GB uploaded · 5 peers", "отдано 230 ГБ · 5 пиров"),
        ratio: ("3.6×", "3,6×"),
        up: ("1.7 MB/s", "1,7 МБ/с"),
        done: 0.72,
    },
    Row {
        name: "Ubuntu 24.04.1 Desktop amd64",
        line: ("70.8 GB uploaded · 4 peers", "отдано 70,8 ГБ · 4 пира"),
        ratio: ("12×", "12×"),
        up: ("316 KB/s", "316 КБ/с"),
        done: 0.95,
    },
    Row {
        name: "MIT 18.01 Calculus lectures, 2024",
        line: ("32.8 GB uploaded · 3 peers", "отдано 32,8 ГБ · 3 пира"),
        ratio: ("1.4×", "1,4×"),
        up: ("1.0 MB/s", "1,0 МБ/с"),
        done: 0.28,
    },
    Row {
        name: "Arch Linux 2026.12.01",
        line: ("1.9 GB uploaded · 2 peers", "отдано 1,9 ГБ · 2 пира"),
        ratio: ("1.2×", "1,2×"),
        up: ("84 KB/s", "84 КБ/с"),
        done: 0.22,
    },
    Row {
        name: "Sintel 4K",
        line: ("14.2 GB uploaded · 6 peers", "отдано 14,2 ГБ · 6 пиров"),
        ratio: ("2.7×", "2,7×"),
        up: ("640 KB/s", "640 КБ/с"),
        done: 0.95,
    },
    Row {
        name: "Fedora Workstation 43",
        line: ("5.1 GB uploaded · 2 peers", "отдано 5,1 ГБ · 2 пира"),
        ratio: ("2.2×", "2,2×"),
        up: ("210 KB/s", "210 КБ/с"),
        done: 0.81,
    },
    Row {
        name: "LibriVox audiobooks, 2025",
        line: ("3.4 GB uploaded · 1 peer", "отдано 3,4 ГБ · 1 пир"),
        ratio: ("0.8×", "0,8×"),
        up: ("48 KB/s", "48 КБ/с"),
        done: 0.3,
    },
];

fn l(pair: (&'static str, &'static str)) -> &'static str {
    L(pair.0, pair.1)
}

/// How much the user's text size enlarges small text (1 at 100 %).
fn scale() -> f32 {
    f32::from(theme::fs(11.)) / 11.
}

/// A row height of the design at the user's density and text size.
fn row_h(h: f32) -> f32 {
    (h * theme::density() * scale()).round()
}

/// The panel colour of a picked segment or tab.
fn seg_on(q: &Palette) -> Hsla {
    if q.dark { q.raise_3 } else { gpui_kit::white() }
}

/// The window drawn in `q` as `look` shows it, `w` px wide and no higher than `room` px: as many
/// rows as fit, three at least.
pub(super) fn window(look: Look, q: &Palette, w: f32, room: f32) -> Div {
    // What stands over the rows: Tablo's title bar and tiles, Classic's menu, tools and header.
    let (over, row) = match look {
        Look::Tablo => (130., row_h(42.)),
        Look::Classic => (79., row_h(42. * 0.74)),
    };
    let n = (((room - over) / row) as usize).clamp(3, ROWS.len());
    let root = div()
        .flex_shrink_0()
        .w(px(w))
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(theme::r(10.))
        .bg(q.bg)
        .border_1()
        .border_color(q.line_2)
        .shadow(vec![gpui_kit::BoxShadow {
            color: gpui_kit::black().opacity(if q.dark { 0.28 } else { 0.12 }),
            offset: point(px(0.), px(6.)),
            blur_radius: px(18.),
            spread_radius: px(0.),
            inset: false,
        }])
        .font_family(theme::font_text())
        .text_size(theme::fs(11.))
        .line_height(theme::fs(14.))
        .text_color(q.text)
        .whitespace_nowrap();
    match look {
        Look::Tablo => root
            .child(tablo_title(q, w >= 316. * super::ui::text_scale()))
            .child(tablo_tiles(q))
            .child(tablo_list(q, n)),
        Look::Classic => root
            .child(classic_menu(q))
            .child(classic_tools(q))
            .child(classic_split(q, n)),
    }
}

// ---- Tablo -------------------------------------------------------------------------------------

/// `words`: there is room for the second tab's name, not for its icon alone.
fn tablo_title(q: &Palette, words: bool) -> Div {
    let tab = |icon: &str, name: &str, n: &str, on: bool| {
        div()
            .h(px(20.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(theme::r(5.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { q.text } else { q.text_2 })
            .when(on, |d| d.bg(seg_on(q)).border_1().border_color(q.line))
            .child(theme::svg_icon(
                icon,
                10.,
                if on { q.text } else { q.text_2 },
            ))
            .child(name.to_owned())
            .when(!n.is_empty(), |d| {
                d.child(div().text_color(q.text_3).child(n.to_owned()))
            })
    };
    div()
        .flex_shrink_0()
        .h(px(30.))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(7.))
        .child(brand::name(9.5, q.text, q.k))
        .child(
            div()
                .ml(px(6.))
                .p(px(2.))
                .flex()
                .gap(px(2.))
                .rounded(theme::r(7.))
                .bg(q.raise_2)
                .child(tab(TabId::All.icon(), TabId::All.default_name(), "8", true))
                .child(tab(
                    TabId::Stats.icon(),
                    if words { TabId::Stats.default_name() } else { "" },
                    "",
                    false,
                )),
        )
        .child(div().ml_auto().flex_shrink_0().size(px(6.)).rounded_full().bg(q.k))
}

fn tablo_tiles(q: &Palette) -> Div {
    const BARS: [f32; 24] = [
        5., 7., 6., 9., 8., 6., 7., 10., 9., 7., 6., 8., 9., 7., 5., 6., 8., 9., 10., 8., 7., 6.,
        7., 9.,
    ];
    let tile = |w: Option<f32>| {
        div()
            .when_some(w, |d, w| d.flex_shrink_0().w(px(w)))
            .when(w.is_none(), |d| d.flex_1().min_w_0())
            .py(px(7.))
            .px(px(9.))
            .rounded(theme::r(10.))
            .bg(q.bg_2)
            .border_1()
            .border_color(q.line)
            .flex()
            .flex_col()
    };
    let small = |t: &str| {
        div()
            .text_size(theme::fs(10.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(t.to_owned())
    };
    let fig = |n: &str, unit: &str| {
        div()
            .mt(px(2.))
            .flex()
            .items_baseline()
            .gap(px(3.))
            .child(
                div()
                    .font_family(theme::font_display())
                    .text_size(theme::fs(22.))
                    .line_height(theme::fs(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(n.to_owned()),
            )
            .child(
                div()
                    .text_size(theme::fs(10.))
                    .text_color(q.text_2)
                    .child(unit.to_owned()),
            )
    };
    let mut bars = div().mt(px(4.)).h(px(20.)).flex().items_end().gap(px(2.));
    for (i, h) in BARS.iter().enumerate() {
        bars = bars.child(div().flex_1().h(px(h * 2.)).rounded(px(1.)).bg(if i == 18 {
            q.k
        } else {
            q.text_3
        }));
    }
    div()
        .flex_shrink_0()
        .px(px(10.))
        .pt(px(2.))
        .pb(px(8.))
        .flex()
        .gap(px(8.))
        .child(
            tile(None)
                .child(small(L("Upload", "Отдача")))
                .child(fig(L("4.9", "4,9"), L("MB/s", "МБ/с")))
                .child(bars),
        )
        .child(
            tile(Some(92.))
                .child(small(L("Copies", "Копии")))
                .child(fig(L("1.4", "1,4"), "×")),
        )
}

fn tablo_list(q: &Palette, n: usize) -> Div {
    let h = row_h(42.);
    let mut list = div()
        .mx(px(10.))
        .mb(px(10.))
        .overflow_hidden()
        .rounded(theme::r(10.))
        .bg(q.bg_2)
        .border_1()
        .border_color(q.line)
        .flex()
        .flex_col();
    for (i, r) in ROWS.iter().take(n).enumerate() {
        let sel = i == 0;
        let row = div()
            .relative()
            .flex_shrink_0()
            .h(px(h))
            .px(px(9.))
            .flex()
            .items_center()
            .gap(px(8.))
            .when(i > 0, |d| d.border_t_1().border_color(q.line))
            .when(sel, |d| {
                d.bg(q.raise_2).child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(2.))
                        .bg(q.k),
                )
            })
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(14.))
                    .flex()
                    .justify_center()
                    .child(theme::svg_icon("circle-arrow-up", 11., q.text_2)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(r.name),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(theme::fs(9.5))
                            .line_height(theme::fs(12.))
                            .text_color(q.text_3)
                            .child(l(r.line)),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(q.text_2)
                    .child(l(r.ratio)),
            )
            .child(if sel {
                div()
                    .flex_shrink_0()
                    .h(px(18.))
                    .px(px(9.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(q.k)
                    .text_size(theme::fs(9.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(q.k_ink)
                    .child(L("Paused", "Пауза"))
            } else {
                div()
                    .flex_shrink_0()
                    .min_w(px(54.))
                    .flex()
                    .justify_end()
                    .text_color(q.text_2)
                    .child(l(r.up))
            });
        list = list.child(row);
    }
    // The picked first row keeps the list's round corners.
    list.relative().child(crate::views::dialogs::round_corners(
        theme::r(10.),
        1.,
        Some(q.line),
        q.bg,
    ))
}

// ---- Classic -----------------------------------------------------------------------------------

fn classic_menu(q: &Palette) -> Div {
    let mut menu = div()
        .flex_shrink_0()
        .h(px(25.))
        .px(px(9.))
        .flex()
        .items_center()
        .gap(px(10.))
        .overflow_hidden()
        .child(
            brand::tile(15.),
        )
        .child(div().font_weight(FontWeight::SEMIBOLD).child("BoltTorrent"));
    for (en, ru) in [
        ("File", "Файл"),
        ("Edit", "Правка"),
        ("Torrent", "Раздача"),
        ("View", "Вид"),
    ] {
        menu = menu.child(div().text_color(q.text_2).child(L(en, ru)));
    }
    menu
}

fn classic_tools(q: &Palette) -> Div {
    let tool = |icon: &str, text: &str| {
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(4.))
            .text_color(q.text_2)
            .child(theme::svg_icon(icon, 10., q.text_2))
            .child(text.to_owned())
    };
    div()
        .flex_shrink_0()
        .h(px(30.))
        .px(px(9.))
        .flex()
        .items_center()
        .gap(px(10.))
        .border_b_1()
        .border_color(q.line)
        .child(
            div()
                .flex_shrink_0()
                .h(px(21.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .rounded(theme::r(5.))
                .bg(q.text)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(q.bg)
                .child(theme::svg_icon("plus", 11., q.bg))
                .child(L("Add torrent", "Добавить торрент")),
        )
        .child(tool("pause", L("Pause", "Пауза")))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h(px(21.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .overflow_hidden()
                .rounded(theme::r(5.))
                .border_1()
                .border_color(q.line_2)
                .text_color(q.text_3)
                .child(theme::svg_icon("search", 10., q.text_3))
                .child(L("Filter", "Фильтр")),
        )
}

fn classic_split(q: &Palette, n: usize) -> Div {
    let item = |name: &str, n: &str, on: bool| {
        div()
            .flex_shrink_0()
            .h(px(row_h(20.)))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_between()
            .rounded(theme::r(5.))
            .text_color(if on { q.text } else { q.text_2 })
            .when(on, |d| d.bg(q.card2).border_1().border_color(q.line))
            .child(name.to_owned())
            .child(div().text_color(q.text_3).child(n.to_owned()))
    };
    let side = div()
        .flex_shrink_0()
        .w(px(108.))
        .p(px(6.))
        .flex()
        .flex_col()
        .gap(px(1.))
        .bg(q.bg_2)
        .border_r_1()
        .border_color(q.line)
        .child(
            div()
                .px(px(6.))
                .pt(px(2.))
                .pb(px(3.))
                .text_size(theme::fs(8.5))
                .line_height(theme::fs(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(q.text_3)
                .child(L("STATUS", "СТАТУС")),
        )
        .child(item(L("All", "Все"), "8", true))
        .child(item(L("Downloading", "Качаются"), "3", false))
        .child(item(L("Seeding", "Раздаются"), "2", false))
        .child(item(L("Errors", "Ошибки"), "1", false));

    // The columns: the name takes what is left.
    let cols = |d: Div, a: AnyElement, b: AnyElement| {
        d.px(px(9.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w_0().truncate().child(a))
            .child(div().flex_shrink_0().w(px(84.)).child(b))
    };
    let text = |t: &'static str| div().child(t).into_any_element();
    let head = cols(
        div()
            .flex_shrink_0()
            .h(px(22.))
            .text_size(theme::fs(9.5))
            .text_color(q.text_3)
            .border_b_1()
            .border_color(q.line),
        text(L("Name", "Название")),
        text(L("Progress", "Прогресс")),
    );
    let mut table = div().flex_1().min_w_0().flex().flex_col().child(head);
    let h = row_h(42. * 0.74);
    for (i, r) in ROWS.iter().take(n).enumerate() {
        let fill = if r.done >= 0.95 {
            q.green
        } else {
            q.blue
        };
        let pct = (r.done * 100.).round() as u32;
        let bar = div()
            .relative()
            .h(theme::fs(13.))
            .overflow_hidden()
            .rounded(theme::r(3.))
            .bg(q.raise_2)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(relative(r.done.max(0.04)))
                    .bg(fill),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .justify_center()
                    .text_size(theme::fs(9.))
                    .line_height(theme::fs(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(r.done > 0.5, |d| d.text_color(theme::ink_for(fill)))
                    .child(format!("{pct}\u{a0}%")),
            );
        table = table.child(cols(
            div()
                .flex_shrink_0()
                .h(px(h))
                .border_b_1()
                .border_color(q.line)
                .when(i == 0, |d| d.bg(q.sel)),
            text(r.name),
            bar.into_any_element(),
        ));
    }
    div().flex().child(side).child(table)
}
