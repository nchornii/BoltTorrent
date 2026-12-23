//! «Оформление»'s live preview: a small drawing of the window in one theme. Tablo is the title
//! bar with the tabs, the tiles, the filters with «Добавить» and the rows with their bars; Classic is
//! the menu, the tool bar, the side bar and the table. A change of the window's own rows, tiles or
//! head is drawn here too. The torrents are made up and nothing in it moves or reads live data, so it
//! costs one plain layout when the page is drawn. It takes the palette to show (the chosen
//! theme, or the one under the pointer) and the window's own fonts, text size, corners and
//! density, which `theme` already holds for every view. It is as wide as the column it stands in
//! (`appearance::aside_width`, 288 to 380 px), so it shows only what a narrow window would.

use gpui_kit::{
    AnyElement, Div, FontWeight, Hsla, IntoElement as _, ParentElement as _, Styled as _, div,
    point, prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    brand,
    i18n::L,
    prefs::Look,
    tabs::TabId,
    theme::{self, Palette},
    views::tablo::meters::{ink_soft, meter},
};

/// A made-up torrent of the drawing.
struct Row {
    name: &'static str,
    /// What it does: its icon, in both looks.
    icon: &'static str,
    line: (&'static str, &'static str),
    speed: (&'static str, &'static str),
    /// How much of it is here; of a finished one, how far the bar of what it gives has come.
    done: f32,
    seeds: bool,
}

const DOWN: &str = "circle-arrow-down";
const UP: &str = "circle-arrow-up";

const ROWS: [Row; 7] = [
    Row {
        name: "Arch Linux 2026.12.01",
        icon: DOWN,
        line: ("861 MB of 1.3 GB", "861 МБ из 1,3 ГБ"),
        speed: ("↓ 5.1 MB/s", "↓ 5,1 МБ/с"),
        done: 0.64,
        seeds: false,
    },
    Row {
        name: "OpenStreetMap, Europe",
        icon: DOWN,
        line: ("882 MB of 3.9 GB", "882 МБ из 3,9 ГБ"),
        speed: ("↓ 1.8 MB/s", "↓ 1,8 МБ/с"),
        done: 0.22,
        seeds: false,
    },
    Row {
        name: "Kdenlive lessons",
        icon: DOWN,
        line: ("447 MB of 6.2 GB", "447 МБ из 6,2 ГБ"),
        speed: ("↓ 1.0 MB/s", "↓ 1,0 МБ/с"),
        done: 0.07,
        seeds: false,
    },
    Row {
        name: "Godot 4.5, demo projects",
        icon: UP,
        line: ("downloaded", "скачано"),
        speed: ("↑ 249 KB/s", "↑ 249 КБ/с"),
        done: 0.08,
        seeds: true,
    },
    Row {
        name: "Sintel 4K",
        icon: UP,
        line: ("downloaded", "скачано"),
        speed: ("↑ 639 KB/s", "↑ 639 КБ/с"),
        done: 0.35,
        seeds: true,
    },
    Row {
        name: "Freesound, nature sounds",
        icon: "circle-pause",
        line: ("378 MB of 922 MB", "378 МБ из 922 МБ"),
        speed: ("", ""),
        done: 0.41,
        seeds: false,
    },
    Row {
        name: "Fedora Workstation 43",
        icon: "clock",
        line: ("2.4 GB", "2,4 ГБ"),
        speed: ("", ""),
        done: 0.,
        seeds: false,
    },
];

impl Row {
    fn works(&self) -> bool {
        self.icon == DOWN || self.icon == UP
    }
}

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
    let wide = w >= 316. * super::ui::text_scale();
    // What stands over the rows: Tablo's title bar, tiles and filters, Classic's menu, tools and
    // header.
    let (over, row) = match look {
        Look::Tablo => (163., row_h(42.)),
        Look::Classic => (79., row_h(42. * 0.74)),
    };
    let n = (((room - over) / row) as usize).clamp(3, ROWS.len());
    let root = div()
        .flex_shrink_0()
        .w(px(w))
        .col()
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
        .text(11., 14.)
        .text_color(q.text)
        .whitespace_nowrap();
    match look {
        Look::Tablo => root
            .child(tablo_title(q, wide))
            .child(tablo_tiles(q))
            .child(tablo_filters(q, wide))
            .child(tablo_list(q, n, wide)),
        Look::Classic => root
            .child(classic_menu(q))
            .child(classic_tools(q))
            .child(classic_split(q, n, wide)),
    }
}

// ---- Tablo -------------------------------------------------------------------------------------

/// `words`: there is room for the second tab's name, not for its icon alone.
fn tablo_title(q: &Palette, words: bool) -> Div {
    let tab = |icon: &str, name: &str, n: &str, on: bool| {
        div()
            .h(px(20.))
            .px(px(8.))
            .row(4.)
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
        .row(7.)
        .child(brand::name(9.5, q.text, q.k))
        .child(
            div()
                .ml(px(6.))
                .p(px(2.))
                .flex()
                .gap(px(2.))
                .rounded(theme::r(7.))
                .bg(q.raise_2)
                .child(tab(TabId::All.icon(), TabId::All.default_name(), "3", true))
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
            .when(w.is_none(), |d| d.rest())
            .py(px(7.))
            .px(px(9.))
            .rounded(theme::r(10.))
            .bg(q.bg_2)
            .border_1()
            .border_color(q.line)
            .col()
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
                    .text(22., 23.)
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
                .child(small(L("Download", "Приём")))
                .child(fig(L("7.9", "7,9"), L("MB/s", "МБ/с")))
                .child(bars),
        )
        .child(
            tile(Some(92.))
                .child(small(L("Queue", "Очередь")))
                .child(fig("28", L("min", "мин")))
                .child(div().flex_1())
                .child(meter(0.16, 4., q.text, q.piece_miss).w_full()),
        )
}

/// The filters over the list, and «Добавить» at their end.
fn tablo_filters(q: &Palette, wide: bool) -> Div {
    let chip = |name: &'static str, n: &'static str, on: bool| {
        div()
            .flex_shrink_0()
            .h(px(20.))
            .px(px(if on { 9. } else { 5. }))
            .row(4.)
            .rounded_full()
            .text_size(theme::fs(10.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { q.bg } else { q.text_2 })
            .when(on, |d| d.bg(q.text))
            .child(name)
            .child(div().text_color(if on { q.bg } else { q.text_3 }).child(n))
    };
    div()
        .flex_shrink_0()
        .h(px(20.))
        .mx(px(10.))
        .mb(px(8.))
        .row(3.)
        .child(chip(L("All", "Все"), "7", true))
        .child(chip(L("Active", "Активные"), "5", false))
        .when(wide, |d| d.child(chip(L("Completed", "Завершены"), "2", false)))
        .child(
            div()
                .ml_auto()
                .flex_shrink_0()
                .h(px(20.))
                .px(px(9.))
                .row(3.)
                .rounded_full()
                .bg(q.k)
                .text_size(theme::fs(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(q.k_ink)
                .child(theme::svg_icon("plus", 10., q.k_ink))
                .child(L("Add", "Добавить")),
        )
}

fn tablo_list(q: &Palette, n: usize, wide: bool) -> Div {
    let h = row_h(42.);
    let mut list = div()
        .mx(px(10.))
        .mb(px(10.))
        .overflow_hidden()
        .rounded(theme::r(10.))
        .bg(q.bg_2)
        .border_1()
        .border_color(q.line)
        .col();
    for (i, r) in ROWS.iter().take(n).enumerate() {
        let sel = i == 0;
        let row = div()
            .relative()
            .flex_shrink_0()
            .h(px(h))
            .px(px(9.))
            .row(8.)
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
                    .child(theme::svg_icon_as(
                        r.icon,
                        12.,
                        if r.works() { q.text } else { q.text_3 },
                        r.works(),
                    )),
            )
            .child(
                div()
                    .rest()
                    .col()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(r.name),
                    )
                    .child(
                        div()
                            .truncate()
                            .text(9.5, 12.)
                            .text_color(q.text_3)
                            .child(l(r.line)),
                    ),
            )
            .when(wide, |d| {
                // The white is what it gives over what it has, the soft one what a paused one has.
                let (on, rest) = match r.seeds {
                    true => (q.text, ink_soft(q)),
                    false => (if r.works() { q.text } else { ink_soft(q) }, q.piece_miss),
                };
                d.child(meter(r.done, 4., on, rest).flex_shrink_0().w(px(56.)))
            })
            .child(
                div()
                    .flex_shrink_0()
                    .min_w(px(62.))
                    .flex()
                    .justify_end()
                    .font_weight(FontWeight::MEDIUM)
                    .child(l(r.speed)),
            );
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
        .row(10.)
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
            .row(4.)
            .text_color(q.text_2)
            .child(theme::svg_icon(icon, 10., q.text_2))
            .child(text.to_owned())
    };
    div()
        .flex_shrink_0()
        .h(px(30.))
        .px(px(9.))
        .row(10.)
        .border_b_1()
        .border_color(q.line)
        .child(
            div()
                .flex_shrink_0()
                .h(px(21.))
                .px(px(8.))
                .row(4.)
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
                .rest()
                .h(px(21.))
                .px(px(8.))
                .row(4.)
                .overflow_hidden()
                .rounded(theme::r(5.))
                .border_1()
                .border_color(q.line_2)
                .text_color(q.text_3)
                .child(theme::svg_icon("search", 10., q.text_3))
                .child(L("Filter", "Фильтр")),
        )
}

fn classic_split(q: &Palette, n: usize, wide: bool) -> Div {
    let item = |icon: &str, color: Hsla, name: &str, n: &str, on: bool| {
        div()
            .flex_shrink_0()
            .h(px(row_h(20.)))
            .px(px(6.))
            .row(5.)
            .rounded(theme::r(5.))
            .text_color(if on { q.text } else { q.text_2 })
            .when(on, |d| d.bg(q.raise_3))
            .when(wide, |d| d.child(theme::svg_icon_as(icon, 10., color, on)))
            .child(div().rest().child(name.to_owned()))
            .child(div().text_color(q.text_3).child(n.to_owned()))
    };
    let side = div()
        .flex_shrink_0()
        .w(px(108.))
        .p(px(6.))
        .col()
        .gap(px(1.))
        .bg(q.bg_2)
        .border_r_1()
        .border_color(q.line)
        .child(
            div()
                .px(px(6.))
                .pt(px(2.))
                .pb(px(3.))
                .text(8.5, 11.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(q.text_3)
                .child(L("STATUS", "СТАТУС")),
        )
        .child(item("layers", q.text, L("All", "Все"), "7", true))
        .child(item(DOWN, q.blue, L("Downloading", "Качаются"), "3", false))
        .child(item(UP, q.green, L("Seeding", "Раздаются"), "2", false))
        .child(item("circle-check", q.green, L("Completed", "Завершены"), "2", false));

    // The columns: the name takes what is left.
    let cols = |d: Div, a: AnyElement, b: AnyElement| {
        d.px(px(9.))
            .row(8.)
            .child(div().rest().truncate().child(a))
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
    let mut table = div().rest().col().child(head);
    let h = row_h(42. * 0.74);
    for (i, r) in ROWS.iter().take(n).enumerate() {
        // Classic's bar is thin and has its figure beside it.
        let (share, fill) = match (r.seeds, r.works()) {
            (true, _) => (1., q.green),
            (_, true) => (r.done, q.blue),
            _ => (r.done, q.gray),
        };
        let pct = (share * 100.).round() as u32;
        let bar = div()
            .row(6.)
            .child(meter(share, 4., fill, q.piece_miss).flex_1())
            .child(
                div()
                    .flex_shrink_0()
                    .w(theme::fs(10.) * 3.4)
                    .flex()
                    .justify_end()
                    .text_size(theme::fs(10.))
                    .child(format!("{pct}\u{a0}%")),
            );
        table = table.child(cols(
            div()
                .flex_shrink_0()
                .h(px(h))
                .border_b_1()
                .border_color(q.line)
                .relative()
                .when(i == 0, |d| {
                    d.bg(q.sel).child(
                        div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(q.select),
                    )
                }),
            text(r.name),
            bar.into_any_element(),
        ));
    }
    div().flex().child(side).child(table)
}
