//! The sidebar (`.t-side`, 214 px unless the user drags its edge): the status groups, the two
//! networks (while seeding through a VPN is on), categories, tags, trackers and folders, each
//! with its count; the speeds with their graph at its foot. The chosen item of a section sits in
//! a framed highlight. Rows of the table dropped on a category or a tag are filed there; a right
//! click on one renames or removes it.
//!
//! The sections are the user's to arrange: a click on a section's name folds it, a drag moves
//! it among the others, a right click offers the same and hiding it (Settings → «Раскладка»
//! brings hidden ones back).

use crate::theme::KeyStop as _;
use std::rc::Rc;

use gpui_kit::{
    AnyElement, Bounds, Context, Div, DragMoveEvent, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, ParentElement as _, PathBuilder, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, Link, Torrent},
    format::speed,
    i18n::L,
    layout::Section,
    model::SettingsSection,
    tabs::TabId,
    theme::{self, Palette},
    views::{
        drag,
        list::find::{self, TrackerFilter},
    },
};

use super::{
    ClassicView, Frame, Pop, Status,
    labels::{self, NameOf, RowsMove},
    ui::{self, cat_color},
};

/// The folders the sidebar lists at most, the fullest first.
const FOLDERS: usize = 8;
/// The speed card at the sidebar's foot, and the window height it needs.
const CARD_H: f32 = 78.;
const CARD_ROOM: f32 = 700.;
/// How much of the history its graph shows, in samples.
const CARD_SPAN: usize = 180;

/// A section of the sidebar being dragged to another place.
#[derive(Clone, Copy)]
pub(super) struct SectionMove(Section);

fn section_name(s: Section) -> &'static str {
    s.name()
}

/// Height of an item and the step between items (`.t-f` and the 1 px gap of `.t-side`).
fn item_h() -> f32 {
    theme::grow(theme::fit().side_item)
}
fn pitch() -> f32 {
    theme::grow(theme::fit().side_pitch)
}

/// What an item shows on its left.
enum Mark {
    Icon(&'static str, Hsla),
    Dot(Hsla),
    Tag(Hsla),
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
    count: usize,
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
            count,
            on,
            click,
            pass: None,
        }
    }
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
fn short_path(path: &str) -> String {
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

fn status_mark(s: Status, p: &Palette) -> Mark {
    match s {
        Status::All => Mark::Icon("layers", p.text),
        Status::Active => Mark::Icon("arrow-up-down", p.blue),
        Status::Stalled => Mark::Icon("hourglass", p.amber),
        Status::Downloading => Mark::Icon("circle-arrow-down", p.blue),
        Status::Seeding => Mark::Icon("circle-arrow-up", p.green),
        Status::Completed => Mark::Icon("circle-check", p.green),
        Status::Paused => Mark::Icon("circle-pause", p.gray),
        Status::Queued => Mark::Icon("clock", p.gray),
        Status::Checking => Mark::Icon("scan-search", p.amber),
        Status::Errors => Mark::Icon("triangle-alert", p.red),
    }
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
            .flex()
            .items_center()
            .gap(px(4.))
            .pt(px(12.))
            .pb(px(5.))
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
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(section_name(s).to_uppercase()),
            )
            .children(right)
            .tooltip(ui::tip(if folded {
                L(
                    "Unfold · drag to move · right click for more",
                    "Развернуть · перетащите, чтобы переставить · правый щелчок — ещё",
                )
            } else {
                L(
                    "Fold · drag to move · right click for more",
                    "Свернуть · перетащите, чтобы переставить · правый щелчок — ещё",
                )
            }))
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
        let y = on.map_or(0., |i| i as f32 * pitch());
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
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(y))
                .h(px(item_h()))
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
            let zero = it.count == 0 && !it.on;
            list = list.child(
                div()
                    .id(SharedString::from(format!("cl-side-{id}-{i}")))
                    .debug_selector(|| format!("cl-side-{id}-{i}"))
                    .relative()
                    .h(px(item_h()))
                    .flex()
                    .items_center()
                    .gap(px(9.))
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
                    .child(div().flex_1().min_w_0().truncate().child(it.label))
                    .when_some(it.tip, |d, tip| d.tooltip(ui::tip(tip)))
                    .when_some(it.rows, |d, file| {
                        d.drag_over::<RowsMove>(move |s, _, _, _| s.bg(drop_bg))
                            .on_drop(cx.listener(move |this, r: &RowsMove, _, cx| {
                                let list = this.dragged(&r.0, cx);
                                file(this, &list, cx);
                                cx.notify();
                            }))
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(theme::fs(11.5))
                            .text_color(p.text_3)
                            .child(it.count.to_string()),
                    )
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

    pub(super) fn render_side(&self, f: &Frame, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let stats = f.stats_open;
        let l = self.layout(cx);
        let hide_empty = l.hide_empty;
        let naming = self.naming.as_ref().map(|n| &n.what);

        // Status.
        let statuses: Vec<Item> = Status::ALL
            .into_iter()
            .map(|s| Item {
                pass: Some(Rc::new(move |t: &Torrent| s.passes(t))),
                ..Item::new(
                    status_mark(s, &p),
                    s.label().to_owned(),
                    f.all.iter().filter(|t| s.passes(t)).count(),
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
            .filter(|(it, s)| !hide_empty || it.count > 0 || it.on || s.always())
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
                m.list_torrents().len(),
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
                m.torrents_of(k).len(),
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
        let cats = labels::categories(m);
        let any_cat = !cats.is_empty();
        let in_settings: Vec<String> = (m.snap.as_deref())
            .map(|s| s.settings.categories.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default();
        let mut cat_items: Vec<Item> = cats
            .into_iter()
            .map(|c| {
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
                        f.all
                            .iter()
                            .filter(|t| t.category.as_deref() == Some(c.as_str()))
                            .count(),
                        // Statistics in the main area: no filter of the list is lit, as above.
                        !stats && self.category.as_deref() == Some(c.as_str()),
                        toggling(|v| &mut v.category, c.clone()),
                    )
                }
            })
            .collect();
        let no_cat = f.all.iter().filter(|t| t.category.is_none()).count();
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
        let tags = labels::tags(f.all.iter().copied());
        let any_tag = !tags.is_empty();
        let mut tag_items: Vec<Item> = tags
            .into_iter()
            .map(|x| {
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
                        f.all.iter().filter(|t| t.tags.contains(&x)).count(),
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
                    f.all.iter().filter(|t| t.tags.is_empty()).count(),
                    !stats && self.tag.as_deref() == Some(""),
                    toggling(|v| &mut v.tag, String::new()),
                )
            });
        }

        // Folders, the fullest first; with one there is nothing to choose.
        let mut folders: Vec<(String, usize)> = Vec::new();
        {
            let mut n: std::collections::HashMap<&str, usize> = Default::default();
            for t in &f.all {
                *n.entry(super::groups::place(t)).or_default() += 1;
            }
            folders.extend(n.into_iter().map(|(a, b)| (a.to_owned(), b)));
            folders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        }
        let many = folders.len() > 1;
        let chosen = self.folder.as_ref();
        let folder_items: Vec<Item> = folders
            .into_iter()
            .enumerate()
            .filter(|(i, (path, _))| many && (*i < FOLDERS || chosen == Some(path)))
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

        // Trackers (qBittorrent's tracker filter): trackerless, tracker error, other error and
        // warning, then the sites, the busiest first. The groups show once a torrent has a
        // tracker; a group without torrents is faint but there, as in qBittorrent.
        let any_tracker = f.all.iter().any(|t| !t.trackers.is_empty());
        let tracker_items: Vec<Item> = match &m.snap {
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
                        lines: find::tracker_groups(&f.all, 8, self.tracker.as_ref()),
                    });
                }
                kept.as_ref().map(|s| s.lines.clone()).unwrap_or_default()
            }
            _ => Vec::new(),
        }
        .into_iter()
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
            .flex()
            .items_center()
            .justify_center()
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
                let hashes = this.targets(cx).into_iter().map(|t| t.info_hash).collect();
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
            .flex()
            .flex_col()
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
                    .flex()
                    .flex_col()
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
        let card = (l.speed_card && f.ready && self.tall).then(|| self.speed_card(&p, cx));
        div()
            .flex_shrink_0()
            .w(px(width))
            .h_full()
            .flex()
            .flex_col()
            .bg(p.bg_2)
            .border_r_1()
            .border_color(p.line)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(side)
                    .children(crate::views::dialogs::scroll_thumb(
                        &self.side_scroll,
                        p.line_2,
                    )),
            )
            .children(card)
            .into_any_element()
    }

    /// Whether a window `h` px high has room for the speed card under the filters.
    pub(super) fn tall_enough(h: f32) -> bool {
        h >= CARD_ROOM
    }

    /// The speeds now over their last minutes, at the sidebar's foot: a click opens Statistics,
    /// a right click puts the card away.
    fn speed_card(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let last = |v: &[u64]| v[v.len().saturating_sub(CARD_SPAN)..].to_vec();
        let (down, up) = m
            .history
            .as_ref()
            .map_or_else(Default::default, |h| (last(&h.down), last(&h.up)));
        let (d, u) = m.snap.as_deref().map_or((0, 0), |s| (s.down_bps, s.up_bps));
        let hover = p.raise_2;
        let value = |icon: &'static str, v: u64, c: Hsla| {
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(theme::svg_icon(icon, 12., c))
                .child(
                    div()
                        .text_size(theme::fs(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if v > 0 { p.text } else { p.text_3 })
                        .child(if v > 0 { speed(v) } else { L("0 B/s", "0 Б/с").to_owned() }),
                )
        };
        div()
            .id("cl-speed-card")
            .debug_selector(|| "cl-speed-card".to_owned())
            .flex_shrink_0()
            .h(px(CARD_H))
            .border_t_1()
            .border_color(p.line)
            .flex()
            .flex_col()
            .pt(px(8.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .font_features(theme::tnum())
            .tooltip(ui::tip(L(
                "Both speeds over the last minutes. Click for the statistics, right click to hide",
                "Обе скорости за последние минуты. Щелчок открывает статистику, правый — убирает график",
            )))
            .child(
                div()
                    .px(px(18.))
                    .flex()
                    .justify_between()
                    .child(value("arrow-down", d, p.blue))
                    .child(value("arrow-up", u, p.green)),
            )
            .child(div().flex_1().min_h_0().pt(px(4.)).child(graph(down, up, p)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| m.open_session_stats(true, cx))
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    let items = vec![Pop::item(
                        L("Hide the speed graph", "Убрать график скорости"),
                        Some("eye-off"),
                        |this, _, cx| this.edit_layout(cx, |l| l.speed_card = false),
                    )];
                    this.popup(ev.position, items, window, cx);
                }),
            )
            .into_any_element()
    }
}

/// Two small filled lines, each against the same scale.
fn graph(down: Vec<u64>, up: Vec<u64>, p: &Palette) -> impl IntoElement {
    let top = down.iter().chain(&up).copied().max().unwrap_or(0).max(64 * 1024) as f32 * 1.1;
    let (blue, green) = (p.blue, p.green);
    canvas(
        |_, _, _| (),
        move |b: Bounds<Pixels>, (), window, _| {
            let (x0, y0) = (b.origin.x.as_f32(), b.origin.y.as_f32());
            let (w, h) = (b.size.width.as_f32(), b.size.height.as_f32());
            for (list, c) in [(&down, blue), (&up, green)] {
                let n = list.len();
                if n < 2 {
                    continue;
                }
                let at = |i: usize| {
                    let x = x0 + i as f32 / (n - 1) as f32 * w;
                    let y = y0 + h - 1. - (list[i] as f32 / top).min(1.) * (h - 2.);
                    point(px(x), px(y))
                };
                let mut area = PathBuilder::fill();
                area.move_to(point(px(x0), px(y0 + h)));
                (0..n).for_each(|i| area.line_to(at(i)));
                area.line_to(point(px(x0 + w), px(y0 + h)));
                area.close();
                if let Ok(path) = area.build() {
                    window.paint_path(path, c.opacity(0.14));
                }
                let mut line = PathBuilder::stroke(px(1.25));
                line.move_to(at(0));
                (1..n).for_each(|i| line.line_to(at(i)));
                if let Ok(path) = line.build() {
                    window.paint_path(path, c);
                }
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_called_by_its_last_part() {
        assert_eq!(short_path("D:\\Torrents\\Films"), "Films");
        assert_eq!(short_path("/Volumes/Disk/Films/"), "Films");
        assert_eq!(short_path("D:\\"), "D:\\");
        assert_eq!(short_path(""), "");
    }
}
