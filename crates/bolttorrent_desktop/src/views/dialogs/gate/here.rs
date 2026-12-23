//! A torrent that is in the list already: the dialog says how far along it is and leads to it, and
//! can give it the trackers it does not have yet. Nothing about a folder or files: they were chosen
//! when it came.

use gpui_kit::{
    AsyncApp, Context, Div, FontWeight, InteractiveElement as _, ParentElement as _, Styled as _,
    WeakEntity, div, px,
};

use super::{GateView, one::One};
use crate::{
    api::{Kind, Preview, Source, Torrent},
    format::percent,
    i18n::{L, Lf},
    model::{AppModel, ToastAction, ToastTone},
    present::state_word,
    theme::{self, Palette, glyph},
    views::{dialogs::links, have},
};

/// The button that leads to a torrent of the list.
pub fn show_action(hash: String) -> ToastAction {
    ToastAction {
        label: L("Show", "Показать").to_owned(),
        run: std::rc::Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
            have::show(m, hash.clone(), cx)
        }),
    }
}

/// Says that `name` is in the list already, with the way to it.
pub fn tell_it_is_here(m: &mut AppModel, name: &str, hash: String, cx: &mut Context<AppModel>) {
    let text = Lf!("“{name}” is already in the list", "«{name}» уже в списке");
    m.tell_unseen(&text);
    m.toast(text, ToastTone::Info, None, Some(show_action(hash)), cx);
}

/// How far along the torrent of the list is: «качается, 64 %», «раздаётся через VPN».
pub fn how_it_is(t: &Torrent) -> String {
    if t.kind == Kind::Air {
        return L("seeding through the VPN", "раздаётся через VPN").to_owned();
    }
    let word = state_word(t);
    if t.finished || t.selected_bytes == 0 {
        return word.to_owned();
    }
    let done = percent(t.progress_bytes as f64 / t.selected_bytes as f64);
    if word.is_empty() { done } else { format!("{word}{comma}{done}", comma = crate::i18n::comma()) }
}

/// Whether what is offered brings trackers the torrent of the list does not have. Never for a
/// private one, nor across the two networks.
pub fn brings_trackers(offered: &Preview, link: &str, t: &Torrent) -> bool {
    let known = |host: &str| t.trackers.iter().any(|x| x.host.eq_ignore_ascii_case(host));
    t.kind == Kind::Intake
        && !offered.private
        && (offered.tracker_hosts.iter().any(|h| !known(h))
            || links::tracker_hosts(link).iter().any(|h| !known(h)))
}

impl GateView {
    /// The torrent of the list that this one is.
    pub(super) fn twin<'m>(&self, m: &'m AppModel) -> Option<&'m Torrent> {
        self.twin_of(&self.one, m)
    }

    /// The torrent of the list `one` is already. It is asked for with every frame, so the place it
    /// was found at is looked at first.
    pub(super) fn twin_of<'m>(&self, one: &One, m: &'m AppModel) -> Option<&'m Torrent> {
        let hash = &one.preview.as_ref().filter(|p| p.already.is_some())?.info_hash;
        let all = &m.snap.as_deref()?.torrents;
        let there = all.get(one.twin_at.get()).filter(|t| t.info_hash.eq_ignore_ascii_case(hash));
        there.or_else(|| {
            let t = have::by_hash(m, hash)?;
            one.twin_at.set(all.iter().position(|x| std::ptr::eq(x, t))?);
            Some(t)
        })
    }

    pub(super) fn show_twin(&mut self, cx: &mut Context<Self>) {
        let Some(hash) = self.twin(self.model.read(cx)).map(|t| t.info_hash.clone()) else {
            return;
        };
        let done: Vec<Source> = self.one.source.iter().cloned().collect();
        let apart = self.apart;
        self.model.update(cx, |m, cx| {
            // What else was opened with it stays.
            m.leave_gate(&done, cx);
            if m.gate.is_none() {
                have::show(m, hash, cx);
                if apart {
                    cx.defer(crate::views::mini::show_main);
                }
            }
        });
    }

    /// Its trackers go to the torrent of the list, whatever the settings say of such doubles.
    pub(super) fn give_trackers(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.one.preview.clone().filter(|_| !self.busy) else {
            return;
        };
        let Some(mut req) = self.request(&self.one, cx) else { return };
        let done = req.source.clone();
        req.opts.merge_trackers = Some(true);
        self.busy = true;
        cx.notify();
        let model = self.model.clone();
        let call = model.read(cx).backend().add(req);
        let what = L("Couldn't add the trackers", "Не удалось добавить трекеры");
        let task = self.act(what, call, cx);
        let apart = self.apart;
        let gate_gen = self.gate_gen;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let hash = task.await;
            let same = this
                .update(cx, |this, cx| {
                    let same = this.gate_gen == gate_gen;
                    this.busy &= !same;
                    cx.notify();
                    same
                })
                .unwrap_or(false);
            let Some(hash) = hash else { return };
            model.update(cx, |m, cx| {
                let text = crate::views::dialogs::quick::merged_text(&p.name);
                if !apart || m.shown {
                    m.toast(text, ToastTone::Ok, None, Some(show_action(hash)), cx);
                }
                if same {
                    m.leave_gate(&[done], cx);
                }
            });
        })
        .detach();
    }

    /// In place of the folder and the files.
    pub(super) fn render_twin(&self, p: &Palette, cx: &Context<Self>) -> Option<Div> {
        let m = self.model.read(cx);
        let t = self.twin(m)?;
        let line = format!("{} · {}", how_it_is(t), t.folder);
        Some(
            div()
                .debug_selector(|| "g-twin".into())
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .py(px(10.))
                .rounded(theme::r(8.))
                .border_1()
                .border_color(p.line_2)
                .child(theme::icon(glyph::INFO, 20., p.text_2))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text)
                                .child(L("Already in the list", "Уже в списке")),
                        )
                        .child(
                            div()
                                .text_size(theme::fs(12.))
                                .line_height(theme::fs(16.))
                                .font_features(theme::tnum())
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis_middle()
                                .text_color(p.text_3)
                                .child(line),
                        ),
                ),
        )
    }
}
