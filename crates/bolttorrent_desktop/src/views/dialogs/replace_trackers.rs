//! «Заменить адрес трекера» (issue #28): one start of the tracker addresses becomes another in
//! every chosen torrent, `http://tracker.example` → `https://tracker.example`. What follows the
//! start (the path and each torrent's own key) stays; the window never sees the keys, the engine
//! puts the new start in front of them and writes the list once for all the torrents.

use std::rc::Rc;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AppContext as _, AsyncApp, Context, Entity, Focusable as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Torrent, TrackerReplace},
    i18n::{L, Lang, lang},
    model::{AppModel, ToastTone},
    theme::{self, glyph},
    views::dialogs::{
        Btn, DialogFocus, Frame, Shown, Size, btn, dialog, field, field_err, hint, input_frame,
    },
};

/// The menu line and the dialog's title.
pub fn label() -> &'static str {
    L("Replace tracker address…", "Заменить адрес трекера…")
}

/// What is wrong with the two starts, if anything. Each is a whole scheme and host at least;
/// «…» stands for a hidden key and is never a part of an address.
pub fn check(from: &str, to: &str) -> Result<(), String> {
    let whole = |s: &str| {
        let lower = s.to_ascii_lowercase();
        !s.contains('…')
            && !s.chars().any(char::is_whitespace)
            && ["http://", "https://", "udp://"]
                .iter()
                .any(|p| lower.strip_prefix(p).is_some_and(|host| !host.is_empty() && !host.starts_with('/')))
    };
    let bad = |which: &str| match lang() {
        Lang::En => format!("{which} must start with http://, https:// or udp:// and the tracker's host."),
        Lang::Ru => format!("{which} должно начинаться с http://, https:// или udp:// и сайта трекера."),
    };
    if !whole(from) {
        return Err(bad(L("The old start", "Старое начало")));
    }
    if !whole(to) {
        return Err(bad(L("The new start", "Новое начало")));
    }
    if from == to {
        return Err(L("The new start is the same as the old one.", "Новое начало совпадает со старым.").into());
    }
    Ok(())
}

/// The trackers' hosts of the chosen torrents, the commonest first: what the old start may be.
pub fn hosts(targets: &[Torrent]) -> Vec<String> {
    let mut seen: Vec<(String, usize)> = Vec::new();
    for t in targets {
        let mut mine: Vec<&str> = t.trackers.iter().map(|x| x.host.as_str()).collect();
        mine.sort_unstable();
        mine.dedup();
        for h in mine {
            match seen.iter_mut().find(|(x, _)| x == h) {
                Some((_, n)) => *n += 1,
                None => seen.push((h.to_owned(), 1)),
            }
        }
    }
    seen.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    seen.into_iter().map(|(h, _)| h).collect()
}

/// The toast after the change: how many addresses in how many torrents, and the torrents that
/// kept theirs with the reason, by name. None when nothing started with the old start.
pub fn outcome(r: &TrackerReplace) -> Option<(String, ToastTone)> {
    if r.torrents == 0 && r.failed.is_empty() {
        return None;
    }
    let mut text = match lang() {
        Lang::En => format!("Addresses replaced: {} in {} torrents.", r.trackers, r.torrents),
        Lang::Ru => format!("Заменено адресов: {}, раздач: {}.", r.trackers, r.torrents),
    };
    if !r.failed.is_empty() {
        let few: Vec<String> = r
            .failed
            .iter()
            .take(3)
            .map(|f| {
                let name = if f.name.is_empty() { &f.hash } else { &f.name };
                format!("{name}: {}", crate::present::engine_text(&f.error))
            })
            .collect();
        let more = r.failed.len().saturating_sub(few.len());
        let tail = match (lang(), more) {
            (_, 0) => String::new(),
            (Lang::En, n) => format!(" And {n} more."),
            (Lang::Ru, n) => format!(" И ещё {n}."),
        };
        text.push_str(&match lang() {
            Lang::En => format!(" Left as they were: {}.{tail}", few.join("; ")),
            Lang::Ru => format!(" Остались как были: {}.{tail}", few.join("; ")),
        });
    }
    let tone = if r.failed.is_empty() { ToastTone::Ok } else { ToastTone::Error };
    Some((text, tone))
}

pub struct ReplaceTrackersView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<Vec<Torrent>>,
    boxes: Option<(Entity<InputState>, Entity<InputState>)>,
    _subs: Vec<Subscription>,
    error: Option<String>,
    /// The hashes the dialog was opened for: a new set empties the boxes.
    for_hashes: Option<Vec<String>>,
    busy: bool,
}

impl ReplaceTrackersView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            boxes: None,
            _subs: Vec::new(),
            error: None,
            for_hashes: None,
            busy: false,
        }
    }

    fn ensure_boxes(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Entity<InputState>) {
        if let Some(b) = &self.boxes {
            return b.clone();
        }
        let mut make = |placeholder: &'static str, cx: &mut Context<Self>| {
            let s = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            self._subs.push(cx.subscribe(&s, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change if this.error.take().is_some() => cx.notify(),
                InputEvent::PressEnter { .. } => this.submit(cx),
                _ => {}
            }));
            s
        };
        let b = (make("http://tracker.example", cx), make("https://tracker.example", cx));
        self.boxes = Some(b.clone());
        b
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.ask_replace_trackers(None, cx));
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let (Some(hashes), Some((a, b))) = (self.for_hashes.clone(), self.boxes.clone()) else {
            return;
        };
        if self.busy {
            return;
        }
        let from = a.read(cx).value().trim().to_owned();
        let to = b.read(cx).value().trim().to_owned();
        if let Err(e) = check(&from, &to) {
            self.error = Some(e);
            cx.notify();
            return;
        }
        let model = self.model.clone();
        let task = model.update(cx, |m, cx| {
            let call = m.backend().replace_trackers(hashes, from.clone(), to);
            m.act(L("Couldn't replace the addresses", "Не удалось заменить адреса"), call, cx)
        });
        // One request at a time: a second Enter while the first is on its way sends nothing.
        self.busy = true;
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let report = task.await;
            let said = report.as_ref().map(outcome);
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                // Nothing started with it: the boxes stay, to be put right.
                if let Some(None) = said {
                    this.error = Some(match lang() {
                        Lang::En => format!("No tracker address of these torrents starts with {from}."),
                        Lang::Ru => format!("Ни один адрес трекера этих раздач не начинается с {from}."),
                    });
                }
                cx.notify();
            });
            if let Some(Some((text, tone))) = said {
                model.update(cx, |m, cx| {
                    m.ask_replace_trackers(None, cx);
                    m.toast(text, tone, None, None, cx);
                });
            }
        })
        .detach();
    }
}

impl Render for ReplaceTrackersView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let hashes = m.replacing_trackers.clone();
        let targets: Option<Vec<Torrent>> = hashes.as_ref().map(|hs| {
            hs.iter().filter_map(|h| m.torrent(h)).cloned().collect()
        });
        let targets = targets.filter(|t| !t.is_empty());
        let open = targets.is_some();
        let opened = self.focus.sync(open, window, cx);
        let (from, to) = self.ensure_boxes(window, cx);
        if open && (opened || hashes != self.for_hashes) {
            self.for_hashes = hashes;
            self.error = None;
            from.update(cx, |s, cx| s.set_value("", window, cx));
            to.update(cx, |s, cx| s.set_value("", window, cx));
            super::focus_later(from.focus_handle(cx), window, cx);
        }
        let Some((targets, at)) = self.shown.tick(targets, window, cx) else {
            self.for_hashes = None;
            return div().into_any_element();
        };
        let boxed = |s: &Entity<InputState>, bad: bool, window: &Window, cx: &Context<Self>| {
            let focused = s.focus_handle(cx).is_focused(window);
            input_frame(focused, bad, &p).font_family(theme::font_mono()).child(
                Input::new(s)
                    .appearance(false)
                    .bordered(false)
                    .h(px(32.))
                    .px(px(10.))
                    .text_size(theme::fs(13.)),
            )
        };
        let bad = self.error.is_some();
        let found = hosts(&targets);
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(field(
                L("Old start of the address", "Старое начало адреса"),
                boxed(&from, bad, window, cx),
                &p,
            ))
            .child(field(
                L("New start", "Новое начало"),
                boxed(&to, false, window, cx),
                &p,
            ));
        body = match &self.error {
            Some(e) => body.child(field_err(e.clone(), &p)),
            None => body.child(hint(
                L(
                    "Only the start changes. The rest of each address, with the torrent's own key, stays as it is.",
                    "Меняется только начало. Остальная часть каждого адреса вместе с ключом раздачи остаётся прежней.",
                ),
                &p,
            )),
        };
        if !found.is_empty() {
            let few = found.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
            body = body.child(
                div()
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(match (lang(), targets.len()) {
                        (Lang::En, 1) => format!("Its trackers: {few}"),
                        (Lang::En, _) => format!("Their trackers: {few}"),
                        (Lang::Ru, 1) => format!("Трекеры раздачи: {few}"),
                        (Lang::Ru, _) => format!("Трекеры этих раздач: {few}"),
                    }),
            );
        }
        let sub = match (targets.len(), lang()) {
            (1, _) => targets[0].name.clone(),
            (n, Lang::En) => format!("{n} torrents"),
            (n, Lang::Ru) => format!("Раздач: {n}"),
        };
        let footer = vec![
            btn("rt-cancel", Btn::Ghost, Size::Md, None, L("Cancel", "Отмена"), false, &p)
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .into_any_element(),
            btn(
                "rt-go",
                Btn::Primary,
                Size::Md,
                Some(glyph::ANNOUNCE),
                L("Replace", "Заменить"),
                self.busy,
                &p,
            )
            .when(!self.busy, |b| b.on_click(cx.listener(|this, _, _, cx| this.submit(cx))))
            .into_any_element(),
        ];
        dialog(
            Frame {
                id: "replace-trackers",
                width: 520.,
                title: label().trim_end_matches('…').into(),
                sub: Some(sub.into()),
                body: body.into_any_element(),
                footer: Some(footer),
                at,
                body_scrolls: false,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bolttorrent_core::TrackerReplaceFailure;

    use crate::api::{Kind, StateName};
    use crate::views::list::sort::tests::torrent;

    #[test]
    fn both_starts_are_a_scheme_and_a_host() {
        assert!(check("http://plab.site", "https://plab.site").is_ok());
        assert!(check("HTTP://plab.site/ann", "udp://plab.site:6969").is_ok());
        for (from, to) in [
            ("plab.site", "https://plab.site"),
            ("http://", "https://plab.site"),
            ("http://plab.site/ann?…", "https://plab.site"),
            ("http://plab.site", "https://plab .site"),
            ("http://plab.site", "magnet:?xt=1"),
            ("http://plab.site", "http://plab.site"),
        ] {
            assert!(check(from, to).is_err(), "{from} → {to}");
        }
    }

    #[test]
    fn the_hosts_of_the_targets_come_commonest_first() {
        let mut a = torrent("a", Kind::Intake, StateName::Seeding);
        let mut b = torrent("b", Kind::Intake, StateName::Seeding);
        let tr = |h: &str| crate::api::Tracker { host: h.into(), ..Default::default() };
        a.trackers = vec![tr("x.example"), tr("plab.site"), tr("plab.site")];
        b.trackers = vec![tr("plab.site")];
        assert_eq!(hosts(&[a, b]), ["plab.site", "x.example"]);
    }

    /// A mix: some torrents changed, others kept their list. The toast names those by name and
    /// says why, and shows no key.
    #[test]
    fn the_toast_counts_what_changed_and_names_what_did_not() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let fail = |n: usize| TrackerReplaceFailure {
            hash: format!("h{n}"),
            name: format!("Torrent {n}"),
            error: "The new address udp://plab.site:x/ann?… would not be valid".into(),
        };
        let none = TrackerReplace::default();
        assert!(outcome(&none).is_none(), "nothing matched: the dialog stays");
        let ok = TrackerReplace { torrents: 2580, trackers: 2581, failed: vec![] };
        let (text, tone) = outcome(&ok).unwrap();
        assert_eq!(tone, ToastTone::Ok);
        assert!(text.contains("2581") && text.contains("2580"), "{text}");
        let mixed = TrackerReplace { torrents: 3, trackers: 3, failed: (1..=5).map(fail).collect() };
        let (text, tone) = outcome(&mixed).unwrap();
        assert_eq!(tone, ToastTone::Error);
        assert!(text.contains("Torrent 1") && text.contains("Torrent 3"), "{text}");
        assert!(!text.contains("Torrent 4"), "three by name, then a count: {text}");
        assert!(text.contains('2'), "{text}");
    }
}
