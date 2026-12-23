//! The sidebar (`.t-side`, 214 px unless the user drags its edge): the status groups, the two
//! networks (while seeding through a VPN is on), categories, tags, trackers and folders, each
//! with its count; the speeds with their graph at its foot. The chosen item of a section sits in
//! a framed highlight. Rows of the table dropped on a category or a tag are filed there; a right
//! click on one renames or removes it.
//!
//! The sections are the user's to arrange: a click on a section's name folds it, a drag moves
//! it among the others, a right click offers the same and hiding it (Settings → «Раскладка»
//! brings hidden ones back).

use crate::theme::{KeyStop as _, Words as _};
use std::rc::Rc;

use gpui_kit::{
    AnyElement, AppContext as _, Context, Div, DragMoveEvent, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    Point, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{ChartSpan, Kind, Link, Torrent},
    i18n::{L, Lf},
    layout::{self, ClassicLayout, Section},
    model::SettingsSection,
    model_chart::{ChartAt, span_name},
    tabs::TabId,
    theme::{self, Palette},
    views::{
        drag,
        list::find::{self, TrackerFilter},
        speed_halves::{self, Dress, Halves},
    },
};

use super::{
    ClassicView, Frame, Pop, Status,
    labels::{NameOf, RowsMove},
    size,
    ui::{self, cat_color},
};

/// How many trackers and folders the sidebar lists, the fullest first, before «Ещё 12» opens the
/// rest; a rest shorter than that line is worth is listed at once.
const FIRST: usize = 8;
const REST: usize = 2;
/// The window height the speed graph at the sidebar's foot needs.
const CARD_ROOM: f32 = 700.;
/// How much of the history it shows until another time is chosen: three minutes, a sample a second.
const CARD_SPAN: usize = 180;
/// The most points of its lines: about as many as it is wide for.
const CARD_POINTS: usize = 200;
/// Its margins are those of the filters over it.
const CARD_PAD: f32 = 18.;

/// The upper edge of the speed graph being dragged.
#[derive(Clone, Copy)]
struct SpeedDrag;

/// A section of the sidebar being dragged to another place.
#[derive(Clone, Copy)]
pub(super) struct SectionMove(Section);

fn section_name(s: Section) -> &'static str {
    s.name()
}

/// What an item shows on its left.
enum Mark {
    Icon(&'static str, Hsla),
    Dot(Hsla),
    Tag(Hsla),
    /// In the ink of its words.
    Quiet(&'static str),
}

/// The tracker filter's lines as they were worked out, and what for.
pub(super) struct Sites {
    snap: std::sync::Arc<crate::api::Snapshot>,
    scope: Option<Kind>,
    chosen: Option<TrackerFilter>,
    lines: Vec<(TrackerFilter, usize)>,
}

type OnClick = Rc<dyn Fn(&mut ClassicView, &mut Context<ClassicView>)>;

/// What dropping rows of the table on an item does to them.
type OnRows = Rc<dyn Fn(&mut ClassicView, &[Torrent], &mut Context<ClassicView>)>;

struct Item {
    /// The whole of a label cut short (a folder's path).
    tip: Option<String>,
    /// The lines of its right-click menu over what it does to its torrents.
    more: Vec<Pop>,
    rows: Option<OnRows>,
    /// The name of it is being typed.
    naming: bool,
    mark: Mark,
    label: String,
    /// None: a line that is no filter («Ещё 12»).
    count: Option<usize>,
    on: bool,
    click: OnClick,
    /// The torrents of a filter, for its right-click menu (start, stop, remove them all).
    pass: Option<super::filter_acts::Pass>,
}

impl Item {
    fn new(mark: Mark, label: String, count: usize, on: bool, click: OnClick) -> Self {
        Item {
            tip: None,
            more: Vec::new(),
            rows: None,
            naming: false,
            mark,
            label,
            count: Some(count),
            on,
            click,
            pass: None,
        }
    }
}

/// The line that opens the rest of a long list, or closes it again.
fn more_line(rest: usize, open: bool, field: fn(&mut ClassicView) -> &mut bool) -> Item {
    let label = match open {
        true => L("Fewer", "Свернуть").to_owned(),
        false => Lf!("{rest} more", "Ещё {rest}"),
    };
    let icon = if open { "chevron-up" } else { "chevron-down" };
    let click: OnClick = Rc::new(move |this: &mut ClassicView, cx: &mut Context<ClassicView>| {
        let f = field(this);
        *f = !*f;
        cx.notify();
    });
    Item {
        count: None,
        ..Item::new(Mark::Quiet(icon), label, 0, false, click)
    }
}

/// How many lines of `n` a list shows, and whether it needs [`more_line`].
fn cut(n: usize, open: bool) -> (usize, bool) {
    let long = n > FIRST + REST;
    (if long && !open { FIRST } else { n }, long)
}

/// A filter of one value: a click puts it on, a second one lets it go; from Statistics (where
/// it is not lit) a click shows the list with it.
fn toggling(
    field: fn(&mut ClassicView) -> &mut Option<String>,
    value: String,
) -> OnClick {
    Rc::new(move |this: &mut ClassicView, cx: &mut Context<ClassicView>| {
        let stats = this.model.read(cx).stats_open;
        let f = field(this);
        let lit = !stats && f.as_ref() == Some(&value);
        *f = (!lit).then(|| value.clone());
        this.model.update(cx, |m, cx| m.close_stats(cx));
        cx.notify();
    })
}

/// The last part of a path, and the whole of a short one.
pub(super) fn short_path(path: &str) -> String {
    let last = path
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path);
    if last.is_empty() || last.ends_with(':') {
        path.to_owned()
    } else {
        last.to_owned()
    }
}

/// The icon of a status and its colour.
pub(super) fn status_icon(s: Status, p: &Palette) -> (&'static str, Hsla) {
    match s {
        Status::All => ("layers", p.text),
        Status::Active => ("arrow-up-down", p.blue),
        Status::Stalled => ("hourglass", p.amber),
        Status::Downloading => ("circle-arrow-down", p.blue),
        Status::Seeding => ("circle-arrow-up", p.green),
        Status::Completed => ("circle-check", p.green),
        Status::Paused => ("circle-pause", p.gray),
        Status::Queued => ("clock", p.gray),
        Status::Checking => ("scan-search", p.amber),
        Status::Errors => ("triangle-alert", p.red),
    }
}

fn status_mark(s: Status, p: &Palette) -> Mark {
    let (icon, color) = status_icon(s, p);
    Mark::Icon(icon, color)
}

impl ClassicView {
    /// `.t-lab`: a section's small upper-case name, with something on its right. A click
    /// folds the section, a drag moves it, a right click opens its menu.
    fn label(
        &self,
        s: Section,
        right: Option<AnyElement>,
        folded: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (hover, press) = (p.text_2, p.text);
        div()
            .id(SharedString::from(format!("cl-lab-{s:?}")))
            .flex_shrink_0()
            .row(4.)
            .pt(px(size::part(12., 9.)))
            .pb(px(size::part(5., 3.)))
            .px(px(10.))
            .text_size(theme::fs(10.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.text_3)
            .cursor_pointer()
            .key_stop()
            .hover(move |st| st.text_color(hover))
            .active(move |st| st.text_color(press))
            .child(theme::svg_icon_inherit(
                if folded {
                    "chevron-right"
                } else {
                    "chevron-down"
                },
                12.,
            ))
            .child(
                div()
                    .rest()
                    .truncate()
                    .child(section_name(s).to_uppercase()),
            )
            .children(right)
            // Not over the menu that a right click opened here.
            .when(self.row_menu.is_none(), |d| d.tooltip(ui::tip(if folded {
                L(
                    "Unfold · drag to move · right click for more",
                    "Развернуть · перетащите, чтобы переставить · правый щелчок — ещё",
                )
            } else {
                L(
                    "Fold · drag to move · right click for more",
                    "Свернуть · перетащите, чтобы переставить · правый щелчок — ещё",
                )
            })))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit_layout(cx, |l| l.toggle_fold(s));
            }))
            .on_drag(SectionMove(s), move |_, at, _, cx| {
                drag::Ghost::new(section_name(s), Some("grip-vertical"), at, cx)
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.section_menu(s, ev.position, window, cx);
                }),
            )
            .into_any_element()
    }

    fn section_menu(
        &mut self,
        s: Section,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let l = self.layout(cx);
        let i = l.sections.iter().position(|x| *x == s).unwrap_or(0);
        let last = l.sections.len().saturating_sub(1);
        let folded = l.folded(s);
        let items = vec![
            Pop::item(
                if folded {
                    L("Unfold", "Развернуть")
                } else {
                    L("Fold", "Свернуть")
                },
                Some(if folded {
                    "chevron-down"
                } else {
                    "chevron-right"
                }),
                move |this, _, cx| this.edit_layout(cx, |l| l.toggle_fold(s)),
            ),
            Pop::Item {
                label: L("Move up", "Выше").into(),
                icon: Some("circle-chevron-up"),
                checked: false,
                disabled: i == 0,
                run: Rc::new(move |this, _, cx| this.edit_layout(cx, |l| l.step_section(s, true))),
            },
            Pop::Item {
                label: L("Move down", "Ниже").into(),
                icon: Some("circle-chevron-down"),
                checked: false,
                disabled: i >= last,
                run: Rc::new(move |this, _, cx| this.edit_layout(cx, |l| l.step_section(s, false))),
            },
            Pop::item(
                L("Hide the section", "Скрыть раздел"),
                Some("eye-off"),
                move |this, _, cx| this.edit_layout(cx, |l| l.toggle_section(s)),
            ),
            Pop::Sep,
            Pop::check(
                L("Hide empty filters", "Прятать пустые фильтры"),
                l.hide_empty,
                false,
                |this, _, cx| this.edit_layout(cx, |l| l.hide_empty = !l.hide_empty),
            ),
            Pop::check(
                L("Speed graph", "График скорости"),
                l.speed_card,
                false,
                |this, _, cx| this.edit_layout(cx, |l| l.speed_card = !l.speed_card),
            ),
            Pop::item(
                L("Layout settings…", "Настроить раскладку…"),
                Some("layout-dashboard"),
                |this, _, cx| {
                    this.model.update(cx, |m, cx| {
                        m.open_settings(true, Some(SettingsSection::Layout), cx)
                    });
                },
            ),
        ];
        self.popup(at, items, window, cx);
    }

    /// While a section is dragged, the one under the pointer takes it before or after itself.
    fn section_drag_over(
        &mut self,
        s: Section,
        ev: &DragMoveEvent<SectionMove>,
        cx: &mut Context<Self>,
    ) {
        let b = ev.bounds;
        let at = ev.event.position;
        if !b.contains(&at) {
            return;
        }
        let after = at.y > b.center().y;
        if self.section_drop != Some((s, after)) {
            self.section_drop = Some((s, after));
            cx.notify();
        }
    }

    /// One section: its items over the highlight, which stands on the chosen one.
    /// One Tab stop: ↑ and ↓ choose the next item.
    fn section(
        &self,
        id: &str,
        items: Vec<Item>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<Div> {
        let drop_bg = p.k.opacity(0.18);
        let on = items.iter().position(|i| i.on);
        // The highlight stands on the chosen item at once: the filters are clicked all day long,
        // and a highlight sliding after every click only got in the way.
        let shown: f32 = if on.is_some() { 1. } else { 0. };
        let y = on.map_or(0., |i| i as f32 * size::side_pitch());
        let clicks: Vec<_> = items.iter().map(|i| i.click.clone()).collect();
        let keys = cx.listener(move |this, e: &gpui_kit::KeyDownEvent, _, cx| {
            let down = match e.keystroke.key.as_str() {
                "down" => true,
                "up" => false,
                _ => return,
            };
            if e.keystroke.modifiers.modified() {
                return;
            }
            cx.stop_propagation();
            let next = match on {
                None if down => 0,
                None => clicks.len().saturating_sub(1),
                Some(i) if down => i + 1,
                Some(i) => i.wrapping_sub(1),
            };
            if let Some(click) = clicks.get(next) {
                click(this, cx);
            }
        });
        let mut list = div()
            .id(SharedString::from(format!("cl-sec-{id}")))
            .debug_selector(|| format!("cl-sec-{id}"))
            .rounded(theme::r(7.))
            .key_stop()
            .on_key_down(keys)
            .relative()
            .col()
            .gap(px(1.))
            .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(y))
                .h(px(size::side_item()))
                .rounded(theme::r(7.))
                .bg(p.raise_3.opacity(shown)),
        );
        for (i, it) in items.into_iter().enumerate() {
            if it.naming {
                list = list.children(self.render_naming(p, cx));
                continue;
            }
            let (hover_bg, press_bg) = (p.raise_2, p.raise_3);
            let fg = if it.on { p.text } else { p.text_2 };
            let mark = match it.mark {
                // The chosen filter's icon is filled; dots and tags sit in the icons' 16 px.
                Mark::Icon(name, c) => theme::svg_icon_as(name, 16., c, it.on).into_any_element(),
                Mark::Quiet(name) => theme::svg_icon_inherit(name, 16.).into_any_element(),
                Mark::Dot(c) => div()
                    .flex_shrink_0()
                    .mx(px(4.))
                    .size(px(8.))
                    .rounded_full()
                    .bg(c)
                    .into_any_element(),
                Mark::Tag(c) => div()
                    .flex_shrink_0()
                    .mx(px(3.5))
                    .size(px(9.))
                    .rounded(theme::r(3.))
                    .bg(c)
                    .into_any_element(),
            };
            let click = it.click.clone();
            let pass = it.pass.clone();
            let more = it.more;
            let zero = !it.on && it.count.is_none_or(|n| n == 0);
            list = list.child(
                div()
                    .id(SharedString::from(format!("cl-side-{id}-{i}")))
                    .debug_selector(|| format!("cl-side-{id}-{i}"))
                    .relative()
                    .h(px(size::side_item()))
                    .row(9.)
                    .px(px(10.))
                    .rounded(theme::r(7.))
                    .text_color(fg)
                    .cursor_pointer()
                    .when(!it.on, |d| {
                        d.hover(move |s| s.bg(hover_bg))
                            .active(move |s| s.bg(press_bg))
                    })
                    .child(mark)
                    // Nothing passes it: there, but quiet.
                    .when(zero, |d| d.text_color(p.text_3))
                    .child(div().rest().truncate().child(it.label))
                    .when_some(it.tip, |d, tip| d.tooltip(ui::tip(tip)))
                    .when_some(it.rows, |d, file| {
                        d.drag_over::<RowsMove>(move |s, _, _, _| s.bg(drop_bg))
                            .on_drop(cx.listener(move |this, r: &RowsMove, _, cx| {
                                let list = this.dragged(&r.0, cx);
                                file(this, &list, cx);
                                cx.notify();
                            }))
                    })
                    .children(it.count.map(|n| {
                        div()
                            .flex_shrink_0()
                            .text_size(theme::fs(11.5))
                            .text_color(p.text_3)
                            .child(n.to_string())
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| click(this, cx)))
                    .when_some(pass, |d, pass| {
                        d.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.filter_menu(pass.clone(), more.clone(), ev.position, window, cx);
                            }),
                        )
                    }),
            );
        }
        list
    }

    pub(super) fn render_side(
        &self,
        f: &Frame,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let stats = f.stats_open;
        let l = self.layout(cx);
        let hide_empty = l.hide_empty;
        let naming = self.naming.as_ref().map(|n| &n.what);

        let Some(n) = self.tally(f.scope, &p, cx) else {
            return div().w(px(width)).h_full().bg(p.bg_2).into_any_element();
        };

        // Status.
        let statuses: Vec<Item> = Status::ALL
            .into_iter()
            .map(|s| Item {
                pass: Some(Rc::new(move |t: &Torrent| s.passes(t))),
                ..Item::new(
                    status_mark(s, &p),
                    s.label().to_owned(),
                    n.status(s),
                    !stats && self.status == s,
                    Rc::new(
                        move |this: &mut ClassicView, cx: &mut Context<ClassicView>| {
                            this.status = s;
                            this.model.update(cx, |m, cx| {
                                m.close_stats(cx);
                                m.set_picked(Vec::new(), cx);
                            });
                            cx.notify();
                        },
                    ),
                )
            })
            .zip(Status::ALL)
            .filter(|(it, s)| !hide_empty || it.count != Some(0) || it.on || s.always())
            .map(|x| x.0)
            .collect();

        // Networks: the tab switch.
        let vpn = match m.snap.as_deref().map(|s| &s.link) {
            Some(Link::Up { adapter, .. }) => adapter.clone(),
            _ => m
                .adapter_name()
                .unwrap_or_else(|| L("Adapter", "Адаптер").to_owned()),
        };
        // In the user's order and names; merged, «all» first and the networks filter it. «All»
        // is no third network: it has the merged tab's icon, as «Все» of the statuses has its
        // own, not a network's dot.
        let merged = m.merged();
        let net = self.net;
        let mut nets: Vec<Item> = Vec::new();
        if merged {
            nets.push(Item::new(
                Mark::Icon(TabId::All.icon(), p.text),
                L("Both", "Обе").to_owned(),
                n.net(None),
                !stats && net.is_none(),
                Rc::new(
                    move |this: &mut ClassicView, cx: &mut Context<ClassicView>| {
                        this.net = None;
                        this.model.update(cx, |m, cx| m.close_stats(cx));
                        cx.notify();
                    },
                ),
            ));
        }
        let order: Vec<Kind> = m.tabs().order.iter().filter_map(|t| t.kind()).collect();
        for k in order {
            let name = m.kind_name(k);
            nets.push(Item::new(
                Mark::Dot(if k == Kind::Intake { p.blue } else { p.green }),
                match k {
                    // No adapter was ever chosen: none to name.
                    Kind::Air if !m.needs_adapter() => format!("{name} · {vpn}"),
                    _ => name,
                },
                n.net(Some(k)),
                !stats && if merged { net == Some(k) } else { f.mode == k },
                Rc::new(
                    move |this: &mut ClassicView, cx: &mut Context<ClassicView>| {
                        if this.model.read(cx).merged() {
                            this.net = Some(k);
                        }
                        this.model.update(cx, |m, cx| m.set_mode(k, cx));
                        cx.notify();
                    },
                ),
            ));
        }

        // Categories: those of Settings, then those only torrents have.
        let edit_lines = |rename: NameOf, remove: OnClick, what: (&'static str, &'static str)| {
            vec![
                Pop::item(
                    L("Rename…", "Переименовать…"),
                    Some("pencil"),
                    move |this, window, cx| this.name(rename.clone(), window, cx),
                ),
                Pop::item(L(what.0, what.1), Some("x"), move |this, _, cx| remove(this, cx)),
            ]
        };
        let any_cat = !n.cats.is_empty();
        let in_settings: Vec<String> = (m.snap.as_deref())
            .map(|s| s.settings.categories.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default();
        let mut cat_items: Vec<Item> = n
            .cats
            .iter()
            .map(|(c, count)| {
                let (c, count) = (c.clone(), *count);
                let (of, to, gone) = (c.clone(), c.clone(), c.clone());
                let mut more = edit_lines(
                    NameOf::RenameCategory(c.clone()),
                    Rc::new(move |this, cx| this.remove_category(gone.clone(), cx)),
                    ("Remove the category", "Удалить категорию"),
                );
                if in_settings.contains(&c) {
                    // Its limits, folder for unfinished files and the names it takes, in
                    // Settings → Downloads, open under its row (issue #33).
                    let name = c.clone();
                    more.insert(
                        0,
                        Pop::item(L("Options…", "Параметры…"), Some("settings-2"), move |this, _, cx| {
                            let show = format!("cat:{name}");
                            this.model.update(cx, |m, cx| {
                                m.settings_start = Some(show);
                                m.open_settings(true, Some(SettingsSection::Downloads), cx)
                            });
                        }),
                    );
                }
                Item {
                    naming: naming == Some(&NameOf::RenameCategory(c.clone())),
                    pass: Some(Rc::new(move |t: &Torrent| {
                        t.category.as_deref() == Some(of.as_str())
                    })),
                    more,
                    rows: Some(Rc::new(move |this, list, cx| {
                        this.file_under(list, Some(&to), cx)
                    })),
                    ..Item::new(
                        Mark::Tag(cat_color(&c, &p)),
                        c.clone(),
                        count,
                        // Statistics in the main area: no filter of the list is lit, as above.
                        !stats && self.category.as_deref() == Some(c.as_str()),
                        toggling(|v| &mut v.category, c.clone()),
                    )
                }
            })
            .collect();
        let no_cat = n.no_cat;
        if any_cat && (no_cat > 0 || self.category.as_deref() == Some("")) {
            cat_items.push(Item {
                pass: Some(Rc::new(|t: &Torrent| t.category.is_none())),
                rows: Some(Rc::new(|this, list, cx| this.file_under(list, None, cx))),
                ..Item::new(
                    Mark::Icon("circle-dashed", p.text_3),
                    L("No category", "Без категории").to_owned(),
                    no_cat,
                    !stats && self.category.as_deref() == Some(""),
                    toggling(|v| &mut v.category, String::new()),
                )
            });
        }

        // Tags, by name; they live on the torrents.
        let any_tag = !n.tags.is_empty();
        let mut tag_items: Vec<Item> = n
            .tags
            .iter()
            .map(|(x, count)| {
                let (x, count) = (x.clone(), *count);
                let (of, to, gone) = (x.clone(), x.clone(), x.clone());
                Item {
                    naming: naming == Some(&NameOf::RenameTag(x.clone())),
                    pass: Some(Rc::new(move |t: &Torrent| t.tags.contains(&of))),
                    more: edit_lines(
                        NameOf::RenameTag(x.clone()),
                        Rc::new(move |this, cx| this.remove_tag(gone.clone(), cx)),
                        ("Remove the tag everywhere", "Снять метку со всех"),
                    ),
                    rows: Some(Rc::new(move |this, list, cx| {
                        this.set_tag(list, &to, true, cx)
                    })),
                    ..Item::new(
                        Mark::Icon("tag", p.text_3),
                        x.clone(),
                        count,
                        !stats && self.tag.as_ref() == Some(&x),
                        toggling(|v| &mut v.tag, x.clone()),
                    )
                }
            })
            .collect();
        if any_tag {
            tag_items.push(Item {
                pass: Some(Rc::new(|t: &Torrent| t.tags.is_empty())),
                ..Item::new(
                    Mark::Icon("circle-dashed", p.text_3),
                    L("No tags", "Без меток").to_owned(),
                    n.no_tag,
                    !stats && self.tag.as_deref() == Some(""),
                    toggling(|v| &mut v.tag, String::new()),
                )
            });
        }

        // Folders, the fullest first; with one there is nothing to choose.
        let folders = n.folders.clone();
        let many = folders.len() > 1;
        let chosen = self.folder.as_ref();
        let (first, long) = cut(folders.len(), self.all_folders);
        let rest = folders.len() - first.min(folders.len());
        let mut folder_items: Vec<Item> = folders
            .into_iter()
            .enumerate()
            .filter(|(i, (path, _))| many && (*i < first || chosen == Some(path)))
            .map(|(_, (path, n))| {
                let of = path.clone();
                Item {
                    tip: Some(path.clone()),
                    pass: Some(Rc::new(move |t: &Torrent| super::groups::place(t) == of)),
                    ..Item::new(
                        Mark::Icon("folder", p.text_3),
                        short_path(&path),
                        n,
                        !stats && chosen == Some(&path),
                        toggling(|v| &mut v.folder, path.clone()),
                    )
                }
            })
            .collect();
        if long {
            folder_items.push(more_line(rest, self.all_folders, |v| &mut v.all_folders));
        }

        // Trackers (qBittorrent's tracker filter): trackerless, tracker error, other error and
        // warning, then the sites, the busiest first. The groups show once a torrent has a
        // tracker; a group without torrents is faint but there, as in qBittorrent.
        let any_tracker = n.any_tracker;
        let lines: Vec<(TrackerFilter, usize)> = match &m.snap {
            Some(snap) if any_tracker => {
                let mut kept = self.sites.borrow_mut();
                let good = kept.as_ref().is_some_and(|s| {
                    std::sync::Arc::ptr_eq(&s.snap, snap)
                        && s.scope == f.scope
                        && s.chosen == self.tracker
                });
                if !good {
                    *kept = Some(Sites {
                        snap: snap.clone(),
                        scope: f.scope,
                        chosen: self.tracker.clone(),
                        lines: find::tracker_groups(&f.all, usize::MAX, self.tracker.as_ref()),
                    });
                }
                kept.as_ref().map(|s| s.lines.clone()).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        // The groups of trouble always; of the sites the busiest, and the chosen one wherever it is.
        let is_site = |tf: &TrackerFilter| matches!(tf, TrackerFilter::Site(_));
        let sites = lines.iter().filter(|x| is_site(&x.0)).count();
        let groups = lines.len() - sites;
        let (first, long) = cut(sites, self.all_sites);
        let mut tracker_items: Vec<Item> = lines
        .into_iter()
        .enumerate()
        .filter(|(i, (tf, _))| *i < groups + first || self.tracker.as_ref() == Some(tf))
        .map(|x| x.1)
        .filter(|(tf, n)| !hide_empty || *n > 0 || self.tracker.as_ref() == Some(tf))
        .map(|(tf, count)| {
            let color = match &tf {
                TrackerFilter::NotWorking
                | TrackerFilter::TrackerError
                | TrackerFilter::OtherError
                    if count > 0 =>
                {
                    p.red
                }
                TrackerFilter::Warning if count > 0 => p.amber,
                _ => p.text_3,
            };
            let (pick, of) = (tf.clone(), tf.clone());
            Item {
                pass: Some(Rc::new(move |t: &Torrent| of.passes(t))),
                ..Item::new(
                    Mark::Icon(tf.icon(), color),
                    tf.label(),
                    count,
                    !stats && self.tracker.as_ref() == Some(&tf),
                    Rc::new(
                        move |this: &mut ClassicView, cx: &mut Context<ClassicView>| {
                            let lit = !this.model.read(cx).stats_open
                                && this.tracker.as_ref() == Some(&pick);
                            this.tracker = if lit { None } else { Some(pick.clone()) };
                            this.model.update(cx, |m, cx| m.close_stats(cx));
                            cx.notify();
                        },
                    ),
                )
            }
        })
        .collect();
        if long {
            tracker_items.push(more_line(sites - first, self.all_sites, |v| &mut v.all_sites));
        }
        // A name the column cuts shows whole under the pointer: what is left of the width after
        // the paddings, the mark and the count.
        let room = width - 16. - 20. - 16. - 9. - 34. * ui::text_scale();
        let size = theme::fs(12.5).as_f32();
        for it in [&mut cat_items, &mut tag_items, &mut tracker_items].into_iter().flatten() {
            let long = it.label.chars().count() > 12;
            if long && it.tip.is_none() && ui::text_w(window, &it.label, size) > room {
                it.tip = Some(it.label.clone());
            }
        }

        let (hover, hover_bg, press_bg) = (p.text, p.raise_2, p.raise_3);
        // A 20 px target for a sign of a few pixels, as wide as the label line is high.
        let add = |id: &'static str, hint: &'static str| {
            div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .flex_shrink_0()
            .size(px(20.))
            .my(px(-4.))
            .mr(px(-4.))
            .rounded(theme::r(5.))
            .middle()
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.text_color(hover).bg(hover_bg))
            .active(move |s| s.text_color(hover).bg(press_bg))
            .child(theme::svg_icon_inherit("plus", 12.))
            .tooltip(ui::tip(hint))
        };
        let add_cat = add(
            "cl-side-add-cat",
            L(
                "New category; its folder is set in Settings → Downloads",
                "Новая категория; папка для неё задаётся в настройках, раздел «Загрузки»",
            ),
        )
        .on_click(cx.listener(|this, _, window, cx| {
            cx.stop_propagation();
            this.name(NameOf::Category(Vec::new()), window, cx);
        }))
        .into_any_element();
        // A tag lives on torrents: it is made for the picked ones.
        let has_rows = !m.picked.is_empty() || m.selected.get(m.mode).is_some();
        let add_tag = has_rows.then(|| {
            add(
                "cl-side-add-tag",
                L("New tag for the selected torrents", "Новая метка для выбранных раздач"),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                let hashes = this.targets(cx).into_iter().map(|t| t.info_hash.clone()).collect();
                this.name(NameOf::Tag(hashes), window, cx);
            }))
            .into_any_element()
        });

        let air = m.air_on();
        let naming_new = match naming {
            Some(NameOf::Category(_)) => Some(Section::Categories),
            Some(NameOf::Tag(_)) => Some(Section::Tags),
            _ => None,
        };
        let (mut statuses, mut nets, mut cat_items, mut tracker_items) = (
            Some(statuses),
            Some(nets),
            Some(cat_items),
            Some(tracker_items),
        );
        let (mut tag_items, mut folder_items) = (Some(tag_items), Some(folder_items));
        let (mut add_cat, mut add_tag) = (Some(add_cat), add_tag);
        let mut side = div()
            .id("cl-side")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.side_scroll)
            .key_scroll(&self.side_scroll)
            .px(px(8.))
            .pt(px(0.))
            .pb(px(12.))
            .col()
            .on_drop(cx.listener(|this, m: &SectionMove, _, cx| {
                if let Some((target, after)) = this.section_drop.take() {
                    let s = m.0;
                    this.edit_layout(cx, |l| l.move_section(s, Some(target), after));
                }
                cx.notify();
            }));
        for s in l.shown_sections() {
            let folded = l.folded(s);
            let body: Option<AnyElement> = match s {
                Section::Status => statuses
                    .take()
                    .map(|it| self.section("status", it, &p, cx).into_any_element()),
                // One network: nothing to choose between.
                Section::Network => nets
                    .take()
                    .filter(|_| air)
                    .map(|it| self.section("net", it, &p, cx).into_any_element()),
                Section::Tags => tag_items
                    .take()
                    .filter(|it| !it.is_empty() || naming_new == Some(Section::Tags))
                    .map(|it| self.section("tag", it, &p, cx).into_any_element()),
                Section::Folders => folder_items
                    .take()
                    .filter(|it| !it.is_empty())
                    .map(|it| self.section("dir", it, &p, cx).into_any_element()),
                Section::Categories => cat_items.take().map(|it| {
                    if it.is_empty() && naming_new == Some(Section::Categories) {
                        div().into_any_element()
                    } else if it.is_empty() {
                        div()
                            .px(px(10.))
                            .py(px(4.))
                            .text_size(theme::fs(11.5))
                            .text_color(p.text_3)
                            .child(L("None yet", "Пока нет"))
                            .into_any_element()
                    } else {
                        self.section("cat", it, &p, cx).into_any_element()
                    }
                }),
                Section::Trackers => tracker_items
                    .take()
                    .filter(|it| !it.is_empty())
                    .map(|it| self.section("trk", it, &p, cx).into_any_element()),
            };
            // Trackers show only once a torrent has one.
            let Some(body) = body else { continue };
            let right = match s {
                Section::Categories => add_cat.take(),
                Section::Tags => add_tag.take(),
                _ => None,
            };
            let typed = if naming_new == Some(s) && !folded {
                self.render_naming(&p, cx)
            } else {
                None
            };
            let marker = match self.section_drop {
                Some((t, after)) if t == s => Some(drag::marker(false, p.blue).map(|m| {
                    if after {
                        m.bottom(px(-1.))
                    } else {
                        m.top(px(3.))
                    }
                })),
                _ => None,
            };
            side = side.child(
                div()
                    .id(SharedString::from(format!("cl-sec-{s:?}")))
                    .relative()
                    .flex_shrink_0()
                    .col()
                    .on_drag_move(cx.listener(
                        move |this, ev: &DragMoveEvent<SectionMove>, _, cx| {
                            this.section_drag_over(s, ev, cx)
                        },
                    ))
                    .child(self.label(s, right, folded, &p, cx))
                    .when(!folded, |d| d.child(body))
                    .children(typed)
                    .children(marker),
            );
        }
        let card = (l.speed_card && f.ready && self.tall).then(|| self.speed_card(width, &p, window, cx));
        div()
            .flex_shrink_0()
            .w(px(width))
            .h_full()
            .col()
            .bg(p.bg_2)
            .border_r_1()
            .border_color(p.line)
            .on_drag_move(cx.listener(|this, ev: &DragMoveEvent<SpeedDrag>, _, cx| {
                this.drag_speed(ev, cx)
            }))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .col()
                    .child(side)
                    .children(crate::views::dialogs::scroll_thumb(
                        &self.side_scroll,
                        p.line_2,
                    )),
            )
            .children(card)
            .into_any_element()
    }

    /// Whether a window `h` px high has room for the speed graph under the filters.
    pub(super) fn tall_enough(h: f32) -> bool {
        h >= CARD_ROOM
    }

    /// How much higher than usual the speed graph may be in a window `h` px high: what is over
    /// goes to the filters and to it in halves.
    pub(super) fn speed_spare(h: f32) -> f32 {
        ((h - CARD_ROOM) / 2.).max(0.)
    }

    /// How high the speed graph is drawn, before the user's text size.
    fn speed_h(&self, l: &ClassicLayout) -> f32 {
        l.speed_h.min(layout::SPEED_H + self.speed_spare)
    }

    fn drag_speed(&mut self, ev: &DragMoveEvent<SpeedDrag>, cx: &mut Context<Self>) {
        let h = (ev.bounds.bottom() - ev.event.position.y).as_f32() / ui::text_scale();
        let most = layout::SPEED_MAX.min(layout::SPEED_H + self.speed_spare);
        let h = h.clamp(layout::SPEED_MIN, most);
        if (self.layout(cx).speed_h - h).abs() > 0.5 {
            self.edit_layout(cx, |l| l.speed_h = h);
        }
    }

    /// The speeds of the last minutes at the sidebar's foot, each direction in a half of its own
    /// (`speed_halves`). A click opens Statistics; a right click chooses the time or puts the
    /// graph away; its upper edge makes it higher.
    fn speed_card(&self, width: f32, p: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let span = m.prefs.charts.side;
        let steps = if span.is_none() { CARD_SPAN } else { usize::MAX };
        let now = m.snap.as_deref().map_or((0, 0), |s| (s.down_bps, s.up_bps));
        let limits = m.snap.as_deref().map_or((None, None), |s| s.settings.limits_now());
        let halves = m
            .history_of(span.unwrap_or_default())
            .map(|h| Halves::new(h, steps, CARD_POINTS, limits))
            .unwrap_or_default();
        let dress = Dress {
            id: "cl-speed",
            names: false,
            text: (11.5, 10.5),
            stroke: 1.25,
            room: width - 1. - 2. * CARD_PAD,
            span: span.unwrap_or_default(),
        };
        let height = self.speed_h(&m.prefs.layout.classic) * ui::text_scale();
        let hover = p.raise_2;
        let graph = speed_halves::draw(
            halves,
            now,
            self.speed_at,
            dress,
            Some(card_tip(span)),
            if self.speed_at.is_some() { p.raise_2 } else { p.bg_2 },
            p,
            window,
            |this: &mut Self, at, cx| {
                if this.speed_at != at {
                    this.speed_at = at;
                    cx.notify();
                }
            },
            cx,
        );
        let grip = drag::grip("cl-speed-grip", false, p.blue.opacity(0.6))
            .top(px(-4.))
            .on_drag(SpeedDrag, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
            .on_click(cx.listener(|this, ev: &gpui_kit::ClickEvent, _, cx| {
                // Not the click of the graph under it, which opens Statistics.
                cx.stop_propagation();
                if ev.click_count() == 2 {
                    this.edit_layout(cx, |l| l.speed_h = layout::SPEED_H);
                }
            }));
        div()
            .named("cl-speed-card")
            .relative()
            .flex_shrink_0()
            .h(px(height))
            .border_t_1()
            .border_color(p.line)
            .flex()
            .px(px(CARD_PAD))
            .pt(px(6.))
            .pb(px(5.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .child(graph.rest())
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| m.open_session_stats(true, cx))
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.speed_card_menu(ev.position, window, cx);
                    // The keys stay with the menu.
                    window.prevent_default();
                }),
            )
            .child(grip)
            .into_any_element()
    }

    /// How much time the graph shows, and the way to put it away.
    fn speed_card_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.model.read(cx).prefs.charts.side;
        let time = |span: Option<ChartSpan>| {
            let label = span.map_or(L("3 minutes", "3 минуты"), span_name);
            Pop::check(label, span == now, false, move |this, _, cx| {
                this.speed_at = None;
                this.model.update(cx, |m, cx| m.set_chart(ChartAt::Side, span, cx))
            })
        };
        let mut items: Vec<Pop> = CARD_TIMES.map(time).into();
        items.push(Pop::Sep);
        items.push(Pop::item(
            L("Hide the speed graph", "Убрать график скорости"),
            Some("eye-off"),
            |this, _, cx| this.edit_layout(cx, |l| l.speed_card = false),
        ));
        self.popup(at, items, window, cx);
    }
}

/// The times the graph can show, three minutes first.
const CARD_TIMES: [Option<ChartSpan>; 3] = [None, Some(ChartSpan::HalfHour), Some(ChartSpan::Day)];

/// The hint of the graph's words.
fn card_tip(span: Option<ChartSpan>) -> String {
    let time = match span {
        None => L("Speeds of the last 3 minutes", "Скорости за последние 3 минуты"),
        Some(ChartSpan::Day) => L("Speeds of the last 24 hours", "Скорости за последние сутки"),
        Some(_) => L("Speeds of the last 30 minutes", "Скорости за последние 30 минут"),
    };
    [
        time,
        L(
            "Download goes up from the middle line, upload goes down from it",
            "Приём идёт вверх от средней линии, отдача вниз",
        ),
        L(
            "Each has a scale of its own, its highest speed is written at the edge",
            "У каждого своя шкала, наибольшая скорость написана у края",
        ),
        L(
            "Click for the statistics, right click for another time or to hide the graph",
            "Щелчок открывает статистику, правый щелчок меняет время или убирает график",
        ),
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_opens_and_a_short_rest_is_listed_at_once() {
        assert_eq!(cut(3, false), (3, false));
        assert_eq!(cut(FIRST + REST, false), (FIRST + REST, false));
        assert_eq!(cut(FIRST + REST + 1, false), (FIRST, true));
        assert_eq!(cut(40, true), (40, true));
    }

    #[test]
    fn a_folder_is_called_by_its_last_part() {
        assert_eq!(short_path("D:\\Torrents\\Films"), "Films");
        assert_eq!(short_path("/Volumes/Disk/Films/"), "Films");
        assert_eq!(short_path("D:\\"), "D:\\");
        assert_eq!(short_path(""), "");
    }
}
