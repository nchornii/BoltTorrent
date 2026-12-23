//! «Клавиши» (F1, or «?» outside a text box): the shortcuts that work here and now, on one card
//! over the window. For the selected torrent as it stands (its queue keys only while it is in the
//! queue), for the list, and for what this look has; in a dialog the few a dialog has. It is one
//! screen: where not all of them fit, the rare ones come after the others, to scroll to. The whole
//! list is in Settings → «Клавиши», and no key stands here that is not there
//! (`settings::key_groups`).
//!
//! Any key closes it. A plain one does nothing else; one with Ctrl or Alt closes it and works,
//! because whoever has just read it wants to press it.

use gpui_kit::{
    App, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement, KeystrokeEvent,
    ParentElement as _, Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    i18n::L,
    model::AppModel,
    prefs::Look,
    theme::{self, Palette},
    views::{
        list::{actions as row_actions, menu::can_force, sort::starts},
        settings, smoke,
    },
};

/// A column's width at 100 % text: a line and its keys side by side.
const COLUMN: f32 = 288.;
const GAP: f32 = 36.;
/// A line's height at 100 % text; a heading with the air over it takes about two.
const ROW: f32 = 26.;

pub struct KeysCard {
    model: Entity<AppModel>,
    scroll: ScrollHandle,
    _keys: Subscription,
}

/// One shortcut: the keys, what they do, and whether it comes after the others where room is short.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub keys: &'static str,
    pub what: String,
    rare: bool,
}

type Lines = Vec<Line>;

impl KeysCard {
    pub fn new(model: Entity<AppModel>, window: &Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        // Before any shortcut or text box has the key.
        let (of, here) = (model.clone(), window.window_handle());
        let keys = cx.intercept_keystrokes(move |e: &KeystrokeEvent, window, cx| {
            if window.window_handle() != here || !of.read(cx).keys_open {
                return;
            }
            of.update(cx, |m, cx| m.open_keys(false, cx));
            let m = &e.keystroke.modifiers;
            if !(m.control || m.alt || m.platform) {
                cx.stop_propagation();
            }
        });
        KeysCard { model, scroll: ScrollHandle::new(), _keys: keys }
    }
}

/// The words of Settings' list, or shorter ones where those explain more than is needed here.
fn words(keys: &str, table: &[(&'static str, Vec<settings::KeyLine>)]) -> String {
    let short = match keys {
        "F2" => L("Rename", "Переименовать"),
        "Ctrl+Shift+U" => L("Announce now", "Обновить трекеры"),
        "Ctrl+Shift+C" => L("Copy the link", "Скопировать ссылку"),
        "Ctrl+Alt+P" => L("Pause all", "Приостановить все"),
        "Ctrl+Alt+R" => L("Resume all", "Продолжить все"),
        "Alt+↑ / Alt+↓" => L("Up, down the queue", "Выше, ниже в очереди"),
        "Alt+Home / Alt+End" => L("First or last in the queue", "Первой или последней в очереди"),
        "Ctrl+O / Ctrl+N" => L("Add a torrent", "Добавить торрент"),
        "Ctrl+V" => L("Paste a link", "Вставить ссылку"),
        "Ctrl+Shift+O" => L("Add several links", "Добавить ссылки"),
        "Ctrl+1 / 2" | "Ctrl+1 / 2 / 3" => L("Tabs", "Вкладки"),
        "Ctrl+H" => L("Fold the tiles", "Свернуть плитки"),
        "Ctrl+J" => L("Show or hide the details", "Показать подробности"),
        "Ctrl+Shift+J" => L("Details below or beside", "Подробности сбоку"),
        "Ctrl+Shift+Q" => L("Quiet mode", "Тихий режим"),
        "Ctrl+Shift+T" => L("Next theme", "Сменить тему"),
        "Shift+Del" => L("Delete with the files", "Удалить с файлами"),
        "Ctrl+Z" => L("Bring back", "Вернуть убранное"),
        "↑ / ↓" => L("Next torrent", "Соседняя раздача"),
        "Shift+↑ / Shift+↓" => L("Select several", "Выбрать несколько"),
        _ => {
            let line = table.iter().flat_map(|(_, lines)| lines).find(|(k, _)| *k == keys);
            line.map_or("", |(_, what)| *what)
        }
    };
    short.to_owned()
}

/// What the keys do now, a group for each thing they are about.
pub fn groups(m: &AppModel, cx: &App) -> Vec<(String, Lines)> {
    if m.modal_open_under_keys() {
        let line = |keys, what: &str| Line { keys, what: what.to_owned(), rare: false };
        let dialog = vec![
            line("Enter", L("Press the main button", "Нажать главную кнопку")),
            line("Esc", L("Close", "Закрыть")),
            line("Tab / Shift+Tab", L("Next, previous field", "Следующее поле, предыдущее")),
            line(L("Space", "Пробел"), L("Tick, or press a button", "Отметить, нажать кнопку")),
        ];
        return vec![(L("In this window", "В этом окне").to_owned(), dialog)];
    }
    let tabs = m.tabs_by_keys();
    let table = settings::key_groups(tabs);
    // Whether it works now, whether it is rare, the keys.
    let some = |of: &[(bool, bool, &'static str)]| -> Lines {
        (of.iter().filter(|(now, ..)| *now))
            .map(|(_, rare, keys)| Line { keys, what: words(keys, &table), rare: *rare })
            .collect()
    };
    let classic = m.look() == Look::Classic;
    let list = !m.stats_open;
    let (now, often, rare) = (true, false, true);
    let mut out: Vec<(String, Lines)> = Vec::new();
    let targets = row_actions::targets(m, None);
    if let (true, Some(t)) = (list, targets.first()) {
        let heading = match targets.as_slice() {
            [one] => one.name.clone(),
            _ => L("Selected torrents", "Выбранные раздачи").to_owned(),
        };
        let one = targets.len() == 1;
        let queued = one && t.queue_pos.is_some() && !t.finished;
        let mut lines = some(&[
            (one, often, "Enter"),
            (now, often, "Ctrl+E"),
            (now, often, "Alt+Enter"),
            (one, often, "F2"),
            (now, rare, "Ctrl+Shift+R"),
            (now, rare, "Ctrl+Shift+U"),
            (can_force(t), rare, "Ctrl+Shift+F"),
            (queued, rare, "Alt+↑ / Alt+↓"),
            (queued, rare, "Alt+Home / Alt+End"),
            (now, rare, "Ctrl+C"),
            (now, rare, "Ctrl+Shift+C"),
            (now, rare, "Ctrl+S"),
            (now, often, "Del"),
            (classic, rare, "Shift+Del"),
        ]);
        let what = if targets.iter().all(starts) {
            L("Resume", "Продолжить")
        } else {
            L("Pause", "Пауза")
        };
        lines.insert(0, Line { keys: L("Space", "Пробел"), what: what.to_owned(), rare: false });
        out.push((heading, lines));
    }
    if list {
        out.push((
            L("The list", "Список").to_owned(),
            some(&[
                (m.last_gone(cx).is_some(), often, "Ctrl+Z"),
                (now, often, "Ctrl+F"),
                (now, often, "↑ / ↓"),
                (now, rare, "Shift+↑ / Shift+↓"),
                (now, often, "Ctrl+A"),
                (now, rare, "Shift+F10"),
                (now, rare, "Ctrl+Alt+P"),
                (now, rare, "Ctrl+Alt+R"),
            ]),
        ));
    }
    out.push((
        L("Add and open", "Добавить и открыть").to_owned(),
        some(&[
            (now, often, "Ctrl+O / Ctrl+N"),
            (now, often, "Ctrl+V"),
            (now, rare, "Ctrl+Shift+N"),
            (now, often, "Ctrl+K"),
            (now, rare, "Ctrl+R"),
            (now, rare, "Ctrl+Shift+E"),
            (now, often, "Ctrl+,"),
        ]),
    ));
    out.push((
        L("The window", "Окно").to_owned(),
        some(&[
            (now, often, "Ctrl+P"),
            (now, often, settings::tab_keys(tabs)),
            (!classic, rare, "Ctrl+H"),
            (classic, rare, "Ctrl+J"),
            (classic, rare, "Ctrl+Shift+J"),
            (now, often, "Ctrl+Shift+Q"),
            (now, rare, "Ctrl+Shift+T"),
            (now, rare, "Ctrl+Shift+M"),
            (now, rare, "Ctrl+Alt+L"),
        ]),
    ));
    out
}

fn tall(g: &(String, Lines)) -> usize {
    g.1.len() + 2
}

/// The groups in `n` columns none of which is higher than `room` lines; when all of them do not
/// fit so, the rare lines come after them, to scroll to.
fn fitting(
    groups: Vec<(String, Lines)>,
    n: usize,
    room: usize,
) -> (Vec<Vec<(String, Lines)>>, Lines) {
    let all = columns(groups.clone(), n);
    if all.iter().all(|c| c.iter().map(tall).sum::<usize>() <= room) {
        return (all, Vec::new());
    }
    let mut rest = Vec::new();
    let mut often = groups;
    for (_, lines) in &mut often {
        rest.extend(lines.extract_if(.., |l| l.rare));
    }
    (columns(often, n), rest)
}

/// The groups in `n` columns of about one height, in their order.
fn columns(groups: Vec<(String, Lines)>, n: usize) -> Vec<Vec<(String, Lines)>> {
    let whole: usize = groups.iter().map(tall).sum();
    let mut out: Vec<Vec<(String, Lines)>> = vec![Vec::new()];
    let (mut in_this, mut before) = (0, 0);
    for g in groups {
        let h = tall(&g);
        // The next column begins where this one has its share, nearer to it than not.
        let share = (whole - before).div_ceil(n + 1 - out.len());
        if in_this > 0 && out.len() < n && in_this + h / 2 > share {
            before += in_this;
            in_this = 0;
            out.push(Vec::new());
        }
        in_this += h;
        if let Some(c) = out.last_mut() {
            c.push(g);
        }
    }
    out
}

fn heading(title: String, p: &Palette) -> Div {
    div()
        .mb(px(4.))
        .truncate()
        .text_size(theme::fs(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text_3)
        .child(title)
}

fn group((title, lines): (String, Lines), p: &Palette) -> Div {
    div().col().child(heading(title, p)).child(list(lines, p))
}

fn list(lines: Lines, p: &Palette) -> Div {
    let mut out = div().col();
    for Line { keys, what, .. } in lines {
        out = out.child(
            div()
                .min_h(theme::fs(ROW))
                .row(12.)
                .text(13., 16.)
                .child(div().rest().text_color(p.text).child(what))
                // As the palette writes them: a wall of keycaps is harder to read than words.
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(p.text_2)
                        .font_weight(FontWeight::MEDIUM)
                        .child(crate::keys::chord(keys)),
                ),
        );
    }
    out
}

impl Render for KeysCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.model.read(cx).keys_open {
            return div().into_any_element();
        }
        let p = theme::colors(cx);
        let groups = groups(self.model.read(cx), cx);
        let vp = crate::chrome::room(window);
        // As many columns as fit, and no more than there are groups for.
        let col = theme::fs(COLUMN).as_f32();
        let fits = ((vp.width.as_f32() - 48. - 48. + GAP) / (col + GAP)).floor() as usize;
        let n = fits.clamp(1, 3).min(groups.len());
        let max_h = vp.height.as_f32() - super::dialogs::dialog_top() - super::dialogs::DIALOG_EDGE;
        let around = theme::fs(26. + 16.).as_f32() + 18. + 10. + 16. + 20. + 3.;
        let room = ((max_h - around) / theme::fs(ROW).as_f32()).floor() as usize;
        let (columns, rest) = fitting(groups, n, room);
        let column = || div().w(px(col)).min_w_0().col().gap(px(16.));
        let row = || div().flex_shrink_0().flex().items_start().gap(px(GAP));
        let shut = cx.listener(|this, _: &gpui_kit::MouseDownEvent, _, cx| {
            this.model.update(cx, |m, cx| m.open_keys(false, cx));
        });
        let card = div()
            .named("keys-card")
            .occlude()
            .max_h(px(max_h))
            .max_w_full()
            .bg(p.surface)
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(14.))
            .shadow(p.shadow())
            .overflow_hidden()
            .col()
            .text_color(p.text)
            .child(
                div()
                    .flex_shrink_0()
                    .pt(px(18.))
                    .px(px(24.))
                    .pb(px(10.))
                    .font_family(theme::font_display())
                    .text(20., 26.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(L("Shortcuts here", "Клавиши, которые работают здесь")),
            )
            .child(
                div()
                    .relative()
                    .min_h_0()
                    .col()
                    .child(
                        div()
                            .id("keys-card-c")
                            .track_scroll(&self.scroll)
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(24.))
                            .pb(px(16.))
                            .col()
                            .gap(px(16.))
                            .child(row().children(
                                columns.into_iter().map(|c| column().children(c.into_iter().map(|g| group(g, &p)))),
                            ))
                            .when(!rest.is_empty(), |d| {
                                let each = rest.len().div_ceil(n);
                                let parts = rest.chunks(each).map(|c| column().child(list(c.to_vec(), &p)));
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .child(heading(L("Used less often", "Нужны реже").to_owned(), &p))
                                        .child(row().children(parts)),
                                )
                            }),
                    )
                    .children(super::dialogs::scroll_thumb(&self.scroll, p.line_2)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(24.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(p.line)
                    .text(12., 16.)
                    .text_color(p.text_3)
                    .child(L(
                        "Any key closes this. The whole list is in Settings → Shortcuts.",
                        "Любая клавиша закроет. Весь список: Настройки → Клавиши.",
                    )),
            );
        // Asked for with a key, it is there at once (keyboard moves do not animate).
        div()
            .cover()
            .child(smoke("keys-card", &p))
            .child(
                div()
                    .cover()
                    .middle()
                    .pt(px(super::dialogs::dialog_top()))
                    .px(px(super::dialogs::DIALOG_EDGE))
                    .pb(px(super::dialogs::DIALOG_EDGE))
                    .on_any_mouse_down(shut)
                    .child(card),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_are_about_one_height_and_keep_the_order() {
        let line = |rare| Line { keys: "X", what: String::new(), rare };
        let of = |n: usize| (n.to_string(), vec![line(false); n]);
        let shape = |g: Vec<usize>, n| -> Vec<Vec<usize>> {
            let c = columns(g.into_iter().map(of).collect(), n);
            c.iter().map(|c| c.iter().map(|g| g.1.len()).collect()).collect()
        };
        assert_eq!(shape(vec![13, 8, 8, 9], 3), [vec![13], vec![8, 8], vec![9]]);
        assert_eq!(shape(vec![13, 8, 8, 9], 2), [vec![13, 8], vec![8, 9]]);
        assert_eq!(shape(vec![4], 1), [[4]]);
        for n in 1..=3 {
            let flat: Vec<usize> = shape(vec![13, 8, 8, 8], n).concat();
            assert_eq!(flat, [13, 8, 8, 8]);
            assert!(shape(vec![13, 8, 8, 8], n).len() <= n);
        }
        // Too many for the room: the rare ones come after, all of them.
        let half = (String::new(), vec![line(true), line(false), line(true), line(false)]);
        let lines = |room| {
            let (often, rest) = fitting(vec![half.clone(), half.clone()], 1, room);
            (often[0].iter().map(|g| g.1.len()).sum::<usize>(), rest.len())
        };
        assert_eq!((lines(12), lines(11)), ((8, 0), (4, 4)));
    }
}
