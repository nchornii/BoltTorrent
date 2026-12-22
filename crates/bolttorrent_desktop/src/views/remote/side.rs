//! Classic's column of filters beside the remote list: states, categories and tags of the
//! server, each with how many torrents it has.

use gpui_kit::{
    AnyElement, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    i18n::L,
    theme::{self, KeyStop as _, Palette},
    views::{classic::ui, dialogs::scroll_thumb},
};

use super::{
    RemoteScreen,
    list::{Filter, State},
};

impl RemoteScreen {
    pub(super) fn render_side(&self, w: f32, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut col = div()
            .id("rq-side")
            .debug_selector(|| "rq-side".into())
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.side_scroll)
            .flex()
            .flex_col()
            .px(px(8.))
            .py(px(10.));
        col = col.child(self.head(L("Status", "Статус"), p));
        for (i, s) in State::ALL.into_iter().enumerate() {
            let n = self.derived.counts.states[i];
            let bad = s == State::Failed && n > 0;
            let color = match s {
                State::Downloading => p.blue,
                State::Seeding => p.green,
                State::Failed if bad => p.red,
                _ => p.text_2,
            };
            col = col.child(self.item(
                format!("rq-state-{i}"),
                (s.icon(), color),
                s.label().to_owned(),
                n,
                self.filter.state == s,
                move |f| f.state = s,
                p,
                cx,
            ));
        }
        let Some(v) = &self.view else {
            return col.into_any_element();
        };
        if !v.categories.is_empty() {
            col = col.child(self.head(L("Categories", "Категории"), p));
            let of = |name: &str| self.derived.counts.categories.get(name).copied().unwrap_or(0);
            let all = std::iter::once(None)
                .chain(v.categories.iter().map(|c| Some(c.name.clone())))
                .chain(std::iter::once(Some(String::new())));
            for (i, c) in all.enumerate() {
                let (label, n, mark) = match c.as_deref() {
                    None => (L("All", "Все").to_owned(), v.torrents.len(), ("layers", p.text_2)),
                    Some("") => (L("No category", "Без категории").to_owned(), of(""), ("circle-dashed", p.text_3)),
                    Some(x) => (x.to_owned(), of(x), ("folder", ui::cat_color(x, p))),
                };
                let on = self.filter.category == c;
                col = col.child(self.item(format!("rq-cat-{i}"), mark, label, n, on, move |f| f.category = c.clone(), p, cx));
            }
        }
        if !v.tags.is_empty() {
            col = col.child(self.head(L("Tags", "Метки"), p));
            let of = |name: &str| self.derived.counts.tags.get(name).copied().unwrap_or(0);
            let all = std::iter::once(None)
                .chain(v.tags.iter().cloned().map(Some))
                .chain(std::iter::once(Some(String::new())));
            for (i, t) in all.enumerate() {
                let (label, n, mark) = match t.as_deref() {
                    None => (L("All", "Все").to_owned(), v.torrents.len(), ("layers", p.text_2)),
                    Some("") => (L("No tags", "Без меток").to_owned(), of(""), ("circle-dashed", p.text_3)),
                    Some(x) => (x.to_owned(), of(x), ("tag", ui::cat_color(x, p))),
                };
                let on = self.filter.tag == t;
                col = col.child(self.item(format!("rq-tag-{i}"), mark, label, n, on, move |f| f.tag = t.clone(), p, cx));
            }
        }
        div()
            .relative()
            .flex_shrink_0()
            .w(px(w))
            .h_full()
            .border_r_1()
            .border_color(p.line)
            .child(col)
            .children(scroll_thumb(&self.side_scroll, p.line_2))
            .into_any_element()
    }

    fn head(&self, text: &'static str, p: &Palette) -> gpui_kit::Div {
        div()
            .flex_shrink_0()
            .px(px(8.))
            .pt(px(10.))
            .pb(px(4.))
            .text_size(theme::fs(11.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.text_3)
            .child(text)
    }

    #[allow(clippy::too_many_arguments)]
    fn item(
        &self,
        id: String,
        (icon, color): (&'static str, Hsla),
        label: String,
        n: usize,
        on: bool,
        set: impl Fn(&mut Filter) + 'static,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = ui::tok(p);
        let hover = t.hov;
        let name = id.clone();
        div()
            .id(SharedString::from(id))
            .debug_selector(move || name)
            .flex_shrink_0()
            .h(px(theme::grow(theme::fit().side_item)))
            .mb(px(1.))
            .px(px(8.))
            .rounded(theme::r(7.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(theme::fs(12.5))
            .text_color(if on { p.text } else { p.text_2 })
            .cursor_pointer()
            .key_stop()
            .map(|d| {
                if on {
                    d.bg(p.k.opacity(0.16)).font_weight(FontWeight::MEDIUM)
                } else {
                    d.hover(move |s| s.bg(hover))
                }
            })
            .child(theme::svg_icon(icon, 16., color))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(
                div()
                    .flex_shrink_0()
                    .font_features(theme::tnum())
                    .text_size(theme::fs(11.5))
                    .text_color(if n == 0 { p.faint } else { p.text_3 })
                    .child(n.to_string()),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.set_filter(|f| set(f), cx)))
            .into_any_element()
    }
}
