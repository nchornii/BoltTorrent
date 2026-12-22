//! "Add links": several magnet or http(s) links to .torrent files at once, one per line, all
//! downloaded in Intake into one folder (qBittorrent's "Add torrent links"). Each link is
//! resolved and added in turn; what could not be added stays in the box with its reason, so it
//! can be fixed and tried again. A single torrent with a choice of files goes through the add
//! dialog instead.

use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::{
    AppContext as _, AsyncApp, Context, Entity, Focusable as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _, Subscription,
    WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{AddRequest, Kind, Preview, Source},
    i18n::{L, Lang, count, lang},
    model::{AppModel, Gate, ToastAction, ToastTone},
    theme::{self, glyph},
    views::dialogs::{
        Btn, DialogFocus, Frame, Menus, Shown, Size, btn, check, dialog, field, field_err,
        folder_box,
        gate::{link_source, opts, remember_folder_check},
        hint, input_frame, note, select, wait,
    },
};

const PLACEHOLDER: &str = "magnet:?xt=urn:btih:…\nhttps://example.org/release.torrent";

/// The links in the box, each once, in order; and the words that are not links. Links are
/// split at spaces and new lines (neither has one inside).
pub fn parse_links(text: &str) -> (Vec<Source>, Vec<String>) {
    let mut links: Vec<Source> = Vec::new();
    let mut bad = Vec::new();
    for word in text.split_whitespace() {
        match link_source(word) {
            Some(s) if !links.contains(&s) => links.push(s),
            Some(_) => {}
            None => bad.push(word.to_owned()),
        }
    }
    (links, bad)
}

/// The name a magnet carries (`dn=`), with its `+` and `%20` read.
pub fn name_in(link: &str) -> Option<String> {
    let dn = link
        .split(['?', '&'])
        .find_map(|p| p.strip_prefix("dn="))
        .filter(|d| !d.is_empty())?;
    let (bytes, mut out, mut i) = (dn.as_bytes(), Vec::new(), 0);
    while let Some(&b) = bytes.get(i) {
        let hex = (b == b'%')
            .then(|| dn.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        i += if hex.is_some() { 3 } else { 1 };
        out.push(hex.unwrap_or(if b == b'+' { b' ' } else { b }));
    }
    Some(String::from_utf8_lossy(&out).trim().to_owned()).filter(|s| !s.is_empty())
}

/// A link shortened for a line of text: the name of a magnet (`dn=`), else its start.
pub fn short(link: &str) -> String {
    if let Some(name) = name_in(link) {
        return name;
    }
    if link.chars().count() > 60 {
        let head: String = link.chars().take(57).collect();
        format!("{head}…")
    } else {
        link.to_owned()
    }
}

/// Whether a torrent whose files were found may be added: one already here only when its
/// trackers are to be merged (`merge`), never across the two networks.
fn may_add(p: &Preview, merge: bool) -> anyhow::Result<()> {
    if let Some(k) = p.already.filter(|k| !merge || *k == Kind::Air) {
        anyhow::bail!(
            "{}",
            match (lang(), k) {
                (Lang::En, Kind::Air) => "already seeded through the VPN",
                (Lang::En, Kind::Intake) => "already in the list",
                (Lang::Ru, Kind::Air) => "уже раздаётся через VPN",
                (Lang::Ru, Kind::Intake) => "уже есть в списке",
            }
        );
    }
    Ok(())
}

/// "Merge trackers" lets a link to a download already here add its trackers to it.
fn merges(m: &AppModel) -> bool {
    m.snap
        .as_deref()
        .is_some_and(|s| s.settings.adding.merge_trackers)
}

/// «Скачать» of the add dialog was pressed before the files of its link were found, and the
/// dialog is gone. Now the search is over (`found`): the torrent is added with all its files,
/// or a note says what went wrong and opens the link again. `said`: the toast that the search
/// goes on. True when a new torrent came in (not only trackers merged into one that was here).
pub async fn add_found(
    model: &Entity<AppModel>,
    (req, said): (AddRequest, u64),
    found: anyhow::Result<Preview>,
    cx: &mut AsyncApp,
) -> bool {
    let link = req.source.clone();
    let (b, merge) = model.read_with(cx, |m, _| (m.backend(), merges(m)));
    let result: anyhow::Result<(String, bool)> = async {
        let p = found?;
        may_add(&p, merge)?;
        b.add(req).await?;
        let already = p.already.is_some();
        Ok((super::quick::added_text(&p.name, already), !already))
    }
    .await;
    let added = matches!(result, Ok((_, true)));
    model.update(cx, |m, cx| {
        m.dismiss(said, cx);
        let e = match result {
            Ok((text, _)) => {
                m.toast(text, ToastTone::Ok, None, None, cx);
                return;
            }
            Err(e) => e,
        };
        let why = crate::present::after_colon(&crate::present::engine_text(&format!("{e:#}")));
        let (name, why) = (short(link.key()), why.trim_end_matches('.'));
        let text = match lang() {
            Lang::En => format!("Couldn't add “{name}”: {why}"),
            Lang::Ru => format!("Не удалось добавить «{name}»: {why}"),
        };
        // The add dialog with the link in it, which looks for the files again.
        let again = ToastAction {
            label: L("Retry", "Повторить").to_owned(),
            run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                let source = link.clone();
                if m.gate.is_some() {
                    // It waits behind what is open.
                    return m.receive_as(Kind::Intake, vec![source], cx);
                }
                let gate = Gate {
                    kind: Kind::Intake,
                    source: Some(source),
                };
                m.open_gate(Some(gate), cx);
            }),
        };
        m.toast(text, ToastTone::Error, None, Some(again), cx);
    });
    added
}

pub struct LinksView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<()>,
    text: Option<Entity<TextareaState>>,
    _sub: Option<Subscription>,
    /// Whether the dialog was open last frame: a new opening takes the model's text.
    was_open: bool,
    /// The opening it is: a run of "Add" that outlived its own leaves this one alone.
    opening: u64,
    folder: String,
    /// The folder was chosen with «Изменить…»: a category does not move it, nor does automatic
    /// management.
    by_hand: bool,
    category: String,
    start_now: bool,
    menus: Menus,
    /// What is wrong with the links in the box.
    error: Option<String>,
    /// "Add" was pressed with no folder: the folder's box says so, not the links' box.
    folder_error: bool,
    /// (done, all) while adding, and the link being added.
    busy: Option<(usize, usize, String)>,
    stop: bool,
    /// The links that failed last time, with their reasons.
    failed: Vec<(String, String)>,
    /// Text the box gets on the next draw (it needs the window).
    refill: Option<String>,
}

impl LinksView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            text: None,
            _sub: None,
            was_open: false,
            opening: 0,
            folder: String::new(),
            by_hand: false,
            category: String::new(),
            start_now: true,
            menus: Menus::default(),
            error: None,
            folder_error: false,
            busy: None,
            stop: false,
            failed: Vec::new(),
            refill: None,
        }
    }

    fn ensure_text(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if let Some(t) = &self.text {
            return t.clone();
        }
        // One link a line, never wrapped: a magnet would break after its "?" and read as two
        // links. A long one runs on past the edge and the box scrolls sideways.
        let t = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(7)
                .soft_wrap(false)
                .placeholder(PLACEHOLDER)
        });
        self._sub = Some(cx.subscribe(&t, |this, _, ev: &InputEvent, cx| match ev {
            InputEvent::Change => {
                this.error = None;
                cx.notify();
            }
            // Enter starts a new line; Ctrl+Enter adds, as the button does.
            InputEvent::PressEnter {
                secondary: true, ..
            } => this.submit(cx),
            _ => {}
        }));
        self.text = Some(t.clone());
        t
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.stop = true;
        self.model.update(cx, |m, cx| m.open_links(None, cx));
    }

    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        let rx = crate::pick::paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        }, cx);
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Some(dir) = super::picked_folder(rx, &model, cx).await {
                let _ = this.update(cx, |this, cx| {
                    this.folder = dir;
                    this.by_hand = true;
                    this.folder_error = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let text = self
            .text
            .as_ref()
            .map(|t| t.read(cx).value().to_string())
            .unwrap_or_default();
        let (links, bad) = parse_links(&text);
        if links.is_empty() || !bad.is_empty() {
            self.error = Some(if bad.is_empty() {
                L(
                    "Paste at least one magnet link or http(s) link to a .torrent file.",
                    "Вставьте хотя бы одну magnet-ссылку или http(s)-ссылку на .torrent.",
                )
                .to_owned()
            } else {
                let few = bad.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                match lang() {
                    Lang::En => format!("Not a link: {few}. Use magnet:? or http(s)://."),
                    Lang::Ru => format!("Не ссылка: {few}. Нужны magnet:? или http(s)://."),
                }
            });
            cx.notify();
            return;
        }
        if self.folder.trim().is_empty() {
            self.folder_error = true;
            cx.notify();
            return;
        }
        let m = self.model.read(cx);
        let b = m.backend();
        let ratio = m
            .snap
            .as_deref()
            .and_then(|s| s.settings.default_ratio_limit);
        let folder = self.folder.trim().to_owned();
        let category = (!self.category.is_empty()).then(|| self.category.clone());
        let start_paused = !self.start_now;
        // A folder chosen here holds; else the default of Settings, as the folder shown says.
        let auto_tmm = self.by_hand.then_some(false);
        let merge = merges(m);
        // A folder chosen by hand is kept for the next time once a link went in there.
        let keep = self.by_hand && m.prefs.remembers_download_folder();
        let total = links.len();
        let opening = self.opening;
        self.busy = Some((0, total, String::new()));
        self.stop = false;
        self.failed.clear();
        self.error = None;
        cx.notify();
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let mut added = 0usize;
            let mut failed: Vec<(String, String)> = Vec::new();
            let mut rest: Vec<String> = Vec::new();
            for (i, source) in links.into_iter().enumerate() {
                let key = source.key().to_owned();
                let go_on = this
                    .update(cx, |this, cx| {
                        if this.opening != opening {
                            return false;
                        }
                        this.busy = Some((i, total, short(&key)));
                        cx.notify();
                        !this.stop
                    })
                    .unwrap_or(false);
                if !go_on {
                    rest.push(key);
                    continue;
                }
                let result: anyhow::Result<()> = async {
                    let p = b.preview(source.clone(), None, Kind::Intake).await?;
                    may_add(&p, merge)?;
                    b.add(AddRequest {
                        source,
                        kind: Kind::Intake,
                        folder: folder.clone(),
                        only_files: None,
                        start_paused,
                        ratio_limit: ratio,
                        opts: crate::api::AddOptions {
                            category: category.clone(),
                            auto_tmm,
                            ..Default::default()
                        },
                    })
                    .await?;
                    Ok(())
                }
                .await;
                match result {
                    Ok(()) => added += 1,
                    Err(e) => failed.push((key, format!("{e:#}"))),
                }
            }
            let left: Vec<String> = failed.iter().map(|f| f.0.clone()).chain(rest).collect();
            let text = match lang() {
                Lang::En => format!("Added: {added} of {total}"),
                Lang::Ru => format!("Добавлено: {added} из {total}"),
            };
            let done_all = left.is_empty();
            // Closed meanwhile (and maybe opened again for other links): that one is not touched.
            let here = this
                .update(cx, |this, cx| {
                    if this.opening != opening {
                        return false;
                    }
                    this.busy = None;
                    this.failed = failed;
                    if !done_all {
                        this.refill = Some(left.join("\n"));
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            model.update(cx, |m, cx| {
                if done_all && here {
                    m.open_links(None, cx);
                }
                if added > 0 {
                    if keep {
                        m.remember_add_folder(&folder, cx);
                    }
                    if here && m.mode != Kind::Intake {
                        m.set_mode(Kind::Intake, cx);
                    }
                    m.toast(text, ToastTone::Ok, None, None, cx);
                }
                if !here && !done_all {
                    left_out(m, left, cx);
                }
            });
        })
        .detach();
    }
}

/// The dialog was closed before every link was added: which did not make it can be opened again.
fn left_out(m: &mut AppModel, left: Vec<String>, cx: &mut Context<AppModel>) {
    let links = count(
        left.len() as u64,
        ["link", "links"],
        ["ссылка", "ссылки", "ссылок"],
    );
    let text = match lang() {
        Lang::En => format!("Not added: {links}"),
        Lang::Ru => format!("Не добавлено: {links}"),
    };
    let left = left.join("\n");
    let open = ToastAction {
        label: L("Show", "Показать").to_owned(),
        run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
            m.open_links(Some(left.clone()), cx)
        }),
    };
    m.toast(text, ToastTone::Info, Some(12), Some(open), cx);
}

impl Render for LinksView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let wanted = m.links.clone();
        let open = wanted.is_some();
        let categories = m
            .snap
            .as_deref()
            .map(|s| s.settings.categories.clone())
            .unwrap_or_default();
        let (add_stopped, auto, layout) = m.snap.as_deref().map_or_else(
            || (false, false, Default::default()),
            |s| {
                let a = &s.settings.adding;
                (a.start_paused, a.auto_tmm, a.content_layout)
            },
        );
        self.focus.sync(open, window, cx);
        let text = self.ensure_text(window, cx);
        if open && !self.was_open {
            // A new opening: the text it was opened with, the folder last chosen by hand in the
            // add dialogs (else the download folder, `AppModel::add_folder`), no leftovers.
            let start = wanted.clone().unwrap_or_default();
            text.update(cx, |s, cx| s.set_value(start, window, cx));
            self.folder = self.model.read(cx).add_folder(auto);
            self.by_hand = false;
            self.busy = None;
            self.refill = None;
            self.category.clear();
            // "Do not start the download automatically" (Settings → Downloads).
            self.start_now = !add_stopped;
            self.error = None;
            self.folder_error = false;
            self.failed.clear();
            self.menus.close();
            // The cursor waits in the box: Ctrl+V pastes the links at once.
            super::focus_later(text.focus_handle(cx), window, cx);
        }
        if !open && self.was_open {
            self.opening += 1;
        }
        self.was_open = open;
        if !open {
            self.menus.close();
        }
        // The box keeps its links until the dialog has gone; the next opening refills it.
        let Some(at) = self.shown.tick_open(open, window, cx) else {
            return div().into_any_element();
        };
        if let Some(t) = self.refill.take() {
            text.update(cx, |s, cx| s.set_value(t, window, cx));
        }
        // Intake's colour: the links download there.
        let p = super::tinted(&p, Kind::Intake);
        let busy = self.busy.clone();
        let (links, _) = parse_links(&text.read(cx).value());
        let n = links.len();

        let focused = text.focus_handle(cx).contains_focused(window, cx);
        let area = input_frame(focused, self.error.is_some(), &p)
            // A long link is cut short of the border, not under it.
            .pr(px(10.))
            .font_family(theme::font_mono())
            .child(
                Textarea::new(&text)
                    .appearance(false)
                    .bordered(false)
                    .font_family(theme::font_mono())
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(19.))
                    .h(px(7. * 19. + 16.)),
            );
        let mut body = div().flex().flex_col().child(field(
            L(
                "Links, one per line or separated by spaces",
                "Ссылки — по одной в строке или через пробел",
            ),
            area,
            &p,
        ));
        body = match &self.error {
            Some(e) => body.child(field_err(e.clone(), &p)),
            None => body.child(hint(
                if n == 0 {
                    L(
                        "Magnet links and http(s) links to .torrent files. Each is checked, then added with all its files.",
                        "Magnet-ссылки и http(s)-ссылки на .torrent. Каждая проверяется и добавляется со всеми файлами.",
                    )
                    .to_owned()
                } else {
                    let links = count(
                        n as u64,
                        ["link", "links"],
                        ["ссылка", "ссылки", "ссылок"],
                    );
                    match lang() {
                        Lang::En => format!("{links} ready. Each is checked, then added with all its files."),
                        Lang::Ru => format!("Готово: {links}. Каждая проверяется и добавляется со всеми файлами."),
                    }
                },
                &p,
            )),
        };

        let change = btn(
            "ln-folder",
            Btn::Ghost,
            Size::Sm,
            None,
            L("Change…", "Изменить…"),
            busy.is_some(),
            &p,
        )
        .when(busy.is_none(), |b| {
            b.on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx)))
        })
        .into_any_element();
        let no_folder = self.folder_error && self.folder.trim().is_empty();
        body = body.child(field(
            L("Download to", "Куда скачивать"),
            folder_box(
                no_folder.then_some(false),
                if self.folder.is_empty() {
                    L("No folder chosen", "Папка не выбрана").to_owned()
                } else {
                    self.folder.clone()
                },
                Some(
                    if no_folder {
                        L(
                            "Choose the folder to download into.",
                            "Выберите папку для загрузки.",
                        )
                    } else {
                        opts::layout_hint(layout)
                    }
                    .into(),
                ),
                vec![remember_folder_check("ln-remember-folder", &self.model, &p, cx), change],
                &p,
            ),
            &p,
        ));

        let mut opts = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .gap_y(px(8.))
            .mt(px(4.))
            .text_size(theme::fs(13.))
            .child(
                check(
                    "ln-start-now",
                    self.start_now,
                    false,
                    L(
                        "Start now (in queue order)",
                        "Начать сразу (в порядке очереди)",
                    ),
                    &p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.start_now = !this.start_now;
                    cx.notify();
                })),
            );
        if !categories.is_empty() {
            let mut choices = vec![L("None", "Без категории").to_owned()];
            choices.extend(categories.iter().map(|c| c.name.clone()));
            let chosen = categories
                .iter()
                .position(|c| c.name == self.category)
                .map_or(0, |i| i + 1);
            let cats = categories.clone();
            let sel = select(
                "ln-cat",
                &choices,
                chosen,
                30.,
                &p,
                window,
                cx,
                |this: &mut Self| &mut this.menus,
                Rc::new(move |this: &mut Self, i, _, cx| {
                    if i == 0 {
                        this.category.clear();
                    } else if let Some(c) = cats.get(i - 1) {
                        this.category = c.name.clone();
                    }
                    // Its own folder, or the folder the dialog opened with again, as in the add
                    // dialog.
                    if !this.by_hand {
                        let dir = this.model.read(cx).add_folder(auto);
                        this.folder = opts::folder_of(auto, &cats, &this.category, &dir);
                    }
                    cx.notify();
                }),
                self.menus.open == Some("ln-cat"),
            );
            opts = opts.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(p.text_2)
                    .child(div().flex_shrink_0().child(L("Category", "Категория")))
                    .child(sel),
            );
        }
        body = body.child(opts);

        if let Some((done, all, now)) = &busy {
            let line = match lang() {
                Lang::En => format!("Adding {} of {all}: {now}", done + 1),
                Lang::Ru => format!("Добавляем {} из {all}: {now}", done + 1),
            };
            body = body.child(div().mt(px(6.)).child(wait("ln-wait", line, &p)));
        } else if !self.failed.is_empty() {
            let mut lines: Vec<String> = self
                .failed
                .iter()
                .take(4)
                .map(|(link, why)| format!("{}: {why}", short(link)))
                .collect();
            if self.failed.len() > 4 {
                lines.push(match lang() {
                    Lang::En => format!("and {} more", self.failed.len() - 4),
                    Lang::Ru => format!("и ещё {}", self.failed.len() - 4),
                });
            }
            let head = L(
                "These stayed in the box: fix them or try again.",
                "Эти ссылки остались в поле: исправьте их или повторите.",
            );
            body = body.child(div().mt(px(10.)).child(note(
                false,
                format!("{head}\n{}", lines.join("\n")),
                &p,
            )));
        }

        let footer = vec![
            btn(
                "ln-cancel",
                Btn::Ghost,
                Size::Md,
                None,
                if busy.is_some() {
                    L("Stop", "Остановить")
                } else {
                    L("Cancel", "Отмена")
                },
                false,
                &p,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                if this.busy.is_some() {
                    this.stop = true;
                    cx.notify();
                } else {
                    this.close(window, cx);
                }
            }))
            .into_any_element(),
            btn(
                "ln-go",
                Btn::Primary,
                Size::Md,
                Some(glyph::ADD),
                match lang() {
                    Lang::En if n > 1 => format!("Add {n}"),
                    Lang::Ru if n > 1 => format!("Добавить {n}"),
                    _ => L("Add", "Добавить").to_owned(),
                },
                busy.is_some() || n == 0,
                &p,
            )
            .when(busy.is_none() && n > 0, |b| {
                b.on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
            })
            .into_any_element(),
        ];
        dialog(
            Frame {
                id: "links",
                width: 620.,
                title: L("Add links", "Добавить ссылки").into(),
                sub: Some(
                    L(
                        "Several magnet or http(s) links at once, into one folder.",
                        "Несколько magnet- или http(s)-ссылок сразу, в одну папку.",
                    )
                    .into(),
                ),
                body: body.into_any_element(),
                footer: Some(footer),
                at,
                body_scrolls: false,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| {
                if this.menus.close() {
                    cx.notify();
                } else {
                    this.close(window, cx)
                }
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_split_at_spaces_and_lines_once_each() {
        let (links, bad) = parse_links(
            "magnet:?xt=urn:btih:aa&dn=One\n\n  https://x.org/a.torrent magnet:?xt=urn:btih:aa&dn=One\r\nhello",
        );
        assert_eq!(
            links,
            vec![
                Source::Magnet("magnet:?xt=urn:btih:aa&dn=One".into()),
                Source::Url("https://x.org/a.torrent".into()),
            ]
        );
        assert_eq!(bad, vec!["hello".to_owned()]);
        assert_eq!(parse_links("  \n").0.len(), 0);
    }

    #[test]
    fn a_magnet_is_shown_by_its_name() {
        assert_eq!(
            short("magnet:?xt=urn:btih:aa&dn=Big+Buck+Bunny"),
            "Big Buck Bunny"
        );
        assert_eq!(
            short("magnet:?dn=%D0%A4%D0%B8%D0%BB%D1%8C%D0%BC%20100%&xt=urn:btih:aa"),
            "Фильм 100%"
        );
        assert_eq!(name_in("magnet:?xt=urn:btih:aa"), None);
        assert_eq!(short("https://x.org/a.torrent"), "https://x.org/a.torrent");
        assert!(short(&format!("https://x.org/{}", "a".repeat(80))).ends_with('…'));
    }
}
