//! The window of the news: what a newer version brings, and the button that puts it in; or what
//! the version that runs brought («Что нового»). `AppModel::news` says which is open. It never
//! opens by itself, and only its own button restarts BoltTorrent.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, RenderImage, ScrollHandle, StatefulInteractiveElement as _,
    Styled as _, Window, div, point, px,
};

use crate::theme::Words as _;
use crate::{
    api::{Call, News, Picture, UpdateView},
    i18n::{L, Lf, Lang, lang},
    model::AppModel,
    theme::{self, KeyStop as _},
    views::dialogs::{
        Btn, DIALOG_EDGE, DialogFocus, Frame, Shown, Size, dialog, scroll_thumb, svg_btn,
    },
};

use super::{
    page,
    pictures::{Shelf, Shelved},
    text::Read,
    viewer::{Shot, Spots, Viewer},
};

/// The window's width, and the padding of its page.
const WIDE: f32 = 840.;
const PAD: f32 = 24.;

/// Which news the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewsOf {
    /// Of the newer version, and of those between it and this one.
    Update,
    /// Of the version that runs.
    Current,
}

pub struct NewsView {
    pub(super) model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<NewsOf>,
    pub(super) scroll: ScrollHandle,
    pub(super) shelf: Shelf,
    /// What the page was drawn from last: a snapshot of the engine changes nothing in it.
    seen: Option<(Option<NewsOf>, UpdateView)>,
    /// The pictures that open, in their order; where they stand, and those of them on the page.
    pub(super) shots: Vec<Shot>,
    pub(super) spots: Spots,
    pub(super) small: HashMap<String, Arc<RenderImage>>,
    pub(super) films: HashSet<String>,
    pub(super) viewer: Viewer,
    /// The texts of `told`, read.
    pub(super) read: Read,
    told: Arc<News>,
}

impl Shelved for NewsView {
    fn shelf(&mut self) -> &mut Shelf {
        &mut self.shelf
    }

    fn fetch(&self, picture: &Picture, cx: &mut Context<Self>) -> Call<PathBuf> {
        self.model.read(cx).backend().update_picture(picture)
    }
}

impl NewsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |this: &mut Self, model, cx| {
            let m = model.read(cx);
            let same = match &this.seen {
                Some((news, v)) => *news == m.news && (m.news.is_none() || *v == m.update),
                None => m.news.is_none(),
            };
            if !same {
                this.seen = Some((m.news, m.update.clone()));
                cx.notify();
            }
        })
        .detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            scroll: ScrollHandle::new(),
            shelf: Shelf::default(),
            seen: None,
            shots: Vec::new(),
            spots: Spots::default(),
            small: HashMap::new(),
            films: HashSet::new(),
            viewer: Viewer::new(cx),
            read: Read::default(),
            told: Arc::default(),
        }
    }

    pub(super) fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.close_news(cx));
    }

    /// The news to show, the newest version first.
    fn told(&mut self, news: NewsOf, cx: &gpui_kit::App) -> Arc<News> {
        let v = &self.model.read(cx).update;
        let now = match news {
            NewsOf::Update => v.found.as_ref().map(|f| f.news.clone()).unwrap_or_default(),
            NewsOf::Current => v.news.clone(),
        };
        if !Arc::ptr_eq(&self.told, &now) {
            self.read.clear();
            self.told = now.clone();
        }
        now
    }

    /// The page moves with the keys at once, whatever in it has them.
    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.viewer.is_open() || self.model.read(cx).news.is_none() {
            return;
        }
        let k = &e.keystroke;
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return;
        }
        let view = self.scroll.bounds().size.height.as_f32();
        let page = (view - page::line(cx)).max(page::line(cx));
        let by = match k.key.as_str() {
            "down" => -page::line(cx),
            "up" => page::line(cx),
            "pagedown" => -page,
            "pageup" => page,
            // A button that has the keys is pressed by it.
            "space" if self.focus.handle.is_focused(window) => {
                if k.modifiers.shift { page } else { -page }
            }
            "home" => f32::MAX,
            "end" => f32::MIN,
            _ => return,
        };
        let at = self.scroll.offset();
        let most = self.scroll.max_offset().y.as_f32();
        let y = (at.y.as_f32() + by).clamp(-most, 0.);
        self.scroll.set_offset(point(at.x, px(y)));
        cx.stop_propagation();
        cx.notify();
    }

    /// The window is gone: its pictures leave the memory.
    fn put_away(&mut self, cx: &mut Context<Self>) {
        if self.shots.is_empty() && self.small.is_empty() {
            return;
        }
        self.viewer.shut(cx);
        self.shelf.clear(cx);
        self.shots.clear();
        self.small.clear();
        self.read.clear();
        self.told = Arc::default();
        self.spots.borrow_mut().clear();
    }
}

impl Render for NewsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let news = self.model.read(cx).news;
        if self.focus.sync(news.is_some(), window, cx) {
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        if news.is_none() && self.viewer.is_open() {
            self.viewer.shut(cx);
        }
        let Some((news, at)) = self.shown.tick(news, window, cx) else {
            self.put_away(cx);
            return div().into_any_element();
        };
        let p = theme::colors(cx);
        let told = self.told(news, cx);
        let versions = told.list(lang() == Lang::Ru);
        self.shots = versions
            .first()
            .into_iter()
            .flat_map(|v| &v.highlights)
            .filter_map(|h| {
                Some(Shot {
                    picture: h.picture.clone()?,
                    title: h.title.clone(),
                    text: h.text.clone(),
                })
            })
            .collect();
        let m = self.model.read(cx);
        let current = m.update.current.clone();
        let version = match news {
            NewsOf::Update => m.update.found.as_ref().map(|f| f.version.clone()),
            NewsOf::Current => None,
        }
        .unwrap_or_else(|| current.clone());
        let first = versions.first();
        let date = first.and_then(|v| page::day(&v.date));
        // The cover says it in English; here it is in the language of the window.
        let about = first.map(|v| v.tagline.clone()).filter(|t| !t.is_empty());
        let yours = match news {
            NewsOf::Update => Lf!("you have {current}", "у\u{a0}вас {current}"),
            NewsOf::Current => L("the version you have now", "эта версия у\u{a0}вас сейчас").into(),
        };
        let sub = about.into_iter().chain(date).chain([yours]).collect::<Vec<_>>().join(" · ");

        let wide = WIDE.min(crate::chrome::room(window).width.as_f32() - 2. * DIALOG_EDGE);
        // Inside the card's hairlines and the page's padding.
        let column = wide - 2. - 2. * PAD;
        let release = bolttorrent_services::update::release_page(&version);
        let link = svg_btn(
            "news-github",
            Btn::Quiet,
            Size::Md,
            "external-link",
            L("This version on GitHub", "Эта версия на\u{a0}GitHub"),
            false,
            &p,
        )
        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&release)));
        let page = if versions.is_empty() {
            page::untold(&version, column, &p)
        } else {
            self.page(versions, column, &p, window, cx)
        };
        let page = page
            .child(div().mt(px(24.)).ml(px(-12.)).flex().child(link));
        let body = div()
            .relative()
            .flex_shrink(1.)
            .min_h_0()
            .col()
            .child(
                div()
                    .named("news-page-scroll")
                    .track_scroll(&self.scroll)
                    .key_scroll(&self.scroll)
                    .flex_shrink(1.)
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(PAD))
                    .pt(px(14.))
                    .pb(px(24.))
                    .child(page),
            )
            .children(scroll_thumb(&self.scroll, p.line_2));
        let footer = (news == NewsOf::Update).then(|| self.foot(&p, window, cx)).filter(|f| !f.is_empty());
        let card = dialog(
            Frame {
                id: "news",
                width: wide,
                title: format!("BoltTorrent {version}").into(),
                sub: Some(sub.into()),
                body: body.into_any_element(),
                footer,
                at,
                body_scrolls: true,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        );
        let viewer = self.draw_viewer(&p, window, cx);
        div()
            .cover()
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.key(e, window, cx)))
            .child(card)
            .children(viewer)
            .into_any_element()
    }
}
