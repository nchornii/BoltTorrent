//! «Картинка месяца»: the picture of «Итоги месяца» as it will be, to copy or to save as a PNG. The
//! name of the best torrent is not on it until its tick is set, and the tick is off at every
//! opening: a picture is made to be shown to others.

use std::{rc::Rc, sync::Arc, time::Duration};

use chrono::NaiveDate;
use gpui_kit::{
    AsyncApp, ClipboardItem, Context, Entity, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, RenderImage, StatefulInteractiveElement as _,
    Styled as _, Task, WeakEntity, Window, div, img, prelude::FluentBuilder as _, px,
};

use crate::views::after::After as _;
use crate::theme::Words as _;
use crate::{
    i18n::{L, Lf},
    model::{AppModel, ToastTone},
    theme,
    views::dialogs::{
        Btn, DialogFocus, Frame, Shown, Size, check, dialog, downloads_dir, svg_btn, tip,
    },
};

use super::{
    data::History,
    month,
    picture::{self, H, Ink, Sheet, W},
};

/// The picture's width in the dialog.
const WIDE: f32 = 592.;

#[cfg(test)]
thread_local! {
    /// How many pictures were let go of the graphics memory.
    pub(crate) static DROPPED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub struct MonthPictureView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<()>,
    named: bool,
    /// The month's sheets without the name and with it (None: nothing to name), made when the
    /// dialog opens.
    sheets: Option<(NaiveDate, Sheet, Option<Sheet>)>,
    /// Whether there is a name the picture's letters cannot write.
    unwritable: bool,
    /// What is drawn, for which sheet, colours and width.
    drawn: Option<(Drawn, Arc<RenderImage>)>,
    drawing: Option<(Drawn, Task<()>)>,
    /// «Скопировано» on the button, for a moment.
    copied: Option<Task<()>>,
}

#[derive(Clone, PartialEq)]
struct Drawn {
    sheet: Sheet,
    ink: Ink,
    width: u32,
}

impl MonthPictureView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |this: &mut Self, model, cx| {
            if model.read(cx).month_picture.is_some() != this.sheets.is_some() {
                cx.notify();
            }
        })
        .detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            named: false,
            sheets: None,
            unwritable: false,
            drawn: None,
            drawing: None,
            copied: None,
        }
    }

    /// Puts a picture in the place of the last one, which leaves the graphics memory: it would stay
    /// there until the window closes.
    fn show(&mut self, new: Option<(Drawn, Arc<RenderImage>)>, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if let Some((_, old)) = std::mem::replace(&mut self.drawn, new) {
            cx.drop_image(old, window);
            #[cfg(test)]
            DROPPED.set(DROPPED.get() + 1);
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_month_picture(None, cx));
    }

    /// The facts of the month as they are now: they stay so while the dialog is open.
    fn read(&mut self, wanted: NaiveDate, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let now = crate::clock::local();
        let clock = f64::from(chrono::Timelike::num_seconds_from_midnight(&now)) / 3600.;
        let h = History::new(&m.daily, &m.daily_archive, now.date_naive()).at(clock);
        let torrents = m.snap.as_deref().map_or(&[][..], |s| s.torrents.as_slice());
        let facts = month::facts(&h, &m.given.months, torrents, wanted);
        let name = facts.top.as_ref().ok().map(|t| t.name.as_str());
        self.unwritable = name.is_some_and(|name| picture::drawable(name).is_none());
        let named = (name.is_some() && !self.unwritable).then(|| Sheet::new(&facts, true));
        self.sheets = Some((wanted, Sheet::new(&facts, false), named));
        self.named = false;
        self.copied = None;
    }

    fn sheet(&self) -> Option<&Sheet> {
        let (_, plain, named) = self.sheets.as_ref()?;
        Some(named.as_ref().filter(|_| self.named).unwrap_or(plain))
    }

    /// Has the picture drawn off the window's thread, as wide as the screen's pixels want it.
    fn draw(&mut self, ink: Ink, window: &Window, cx: &mut Context<Self>) {
        let width = (WIDE * window.scale_factor()).round() as u32;
        let Some(sheet) = self.sheet().cloned() else {
            return;
        };
        let want = Drawn { sheet, ink, width };
        if self.drawn.as_ref().is_some_and(|(is, _)| *is == want)
            || self.drawing.as_ref().is_some_and(|(is, _)| *is == want)
        {
            return;
        }
        let made = want.clone();
        let job = cx.background_executor().spawn(async move {
            let (bytes, w, h) = picture::bgra(&made.sheet, &made.ink, made.width)?;
            let buffer = image::RgbaImage::from_raw(w, h, bytes)?;
            Some((made, Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))))
        });
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let made = job.await;
            let _ = this.update(cx, |this, cx| {
                this.drawing = None;
                if made.is_some() {
                    this.show(made, None, cx);
                }
                cx.notify();
            });
        });
        self.drawing = Some((want, task));
    }

    fn copy(&mut self, ink: Ink, cx: &mut Context<Self>) {
        let Some(png) = self.sheet().and_then(|s| picture::png(s, &ink)) else {
            return;
        };
        let image = Image::from_bytes(ImageFormat::Png, png);
        cx.write_to_clipboard(ClipboardItem::new_image(&image));
        self.copied = Some(cx.after_time(Duration::from_millis(1800), move |this, cx| {
            this.copied = None;
            cx.notify();
        }));
        cx.notify();
    }

    fn save(&mut self, ink: Ink, cx: &mut Context<Self>) {
        let Some(sheet) = self.sheet().cloned() else {
            return;
        };
        let rx = cx.prompt_for_new_path(&downloads_dir(), Some(&sheet.file_name()));
        let model = self.model.clone();
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            let what = L("Couldn't save the picture", "Не удалось сохранить картинку");
            let path = match rx.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(e)) => {
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let shown = path.to_string_lossy().into_owned();
            let written = cx
                .background_executor()
                .spawn(async move {
                    let png = picture::png(&sheet, &ink)
                        .ok_or_else(|| anyhow::anyhow!("no memory for the picture"))?;
                    std::fs::write(&path, png)?;
                    anyhow::Ok(())
                })
                .await;
            model.update(cx, |m, cx| match written {
                Ok(()) => {
                    let text = Lf!("Saved: {shown}", "Сохранено: {shown}");
                    m.say(text, ToastTone::Ok, cx);
                }
                Err(e) => m.failed(what, &e, cx),
            });
        })
        .detach();
    }
}

impl Render for MonthPictureView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wanted = self.model.read(cx).month_picture;
        self.focus.sync(wanted.is_some(), window, cx);
        if let Some(wanted) = wanted
            && self.sheets.as_ref().is_none_or(|(made, ..)| *made != wanted)
        {
            self.read(wanted, cx);
        }
        let Some(at) = self.shown.tick_open(wanted.is_some(), window, cx) else {
            (self.sheets, self.drawing) = (None, None);
            self.show(None, Some(window), cx);
            return div().into_any_element();
        };
        let p = theme::colors(cx);
        let ink = Ink::of(&p);
        self.draw(ink, window, cx);
        let nameable = self.sheets.as_ref().is_some_and(|s| s.2.is_some());
        let named = self.named;
        let picture = div()
            .debug_selector(|| "month-picture".into())
            .w_full()
            // Its shape before it is drawn too: nothing moves when it comes.
            .h(px(WIDE * H as f32 / W as f32))
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(8.))
            .overflow_hidden()
            .children(self.drawn.as_ref().map(|(_, image)| {
                img(image.clone()).size_full().rounded(theme::r(7.))
            }));
        let words = |text: &'static str| {
            div()
                .text(13., 18.)
                .text_color(p.text_2)
                .child(text)
        };
        let under = if nameable {
            Some(
                check(
                    "month-named",
                    named,
                    false,
                    words(L("Show the torrent's name", "Показать название раздачи")),
                    &p,
                )
                .debug_selector(|| "month-named".into())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.named = !this.named;
                    cx.notify();
                }))
                .into_any_element(),
            )
        } else {
            self.unwritable.then(|| {
                words(L(
                    "The torrent's name has letters this picture cannot write, so it is left out.",
                    "В названии раздачи есть буквы, которых нет в шрифте картинки, поэтому его здесь нет.",
                ))
                .into_any_element()
            })
        };
        let body = div()
            .col()
            .gap(px(14.))
            .child(picture)
            .children(under);
        let copied = self.copied.is_some();
        let footer = vec![
            div().flex_1().into_any_element(),
            svg_btn(
                "month-save",
                Btn::Ghost,
                Size::Md,
                "arrow-down-to-line",
                L("Save…", "Сохранить…"),
                false,
                &p,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.save(ink, cx)))
            .into_any_element(),
            svg_btn(
                "month-copy",
                Btn::Primary,
                Size::Md,
                if copied { "check" } else { "copy" },
                if copied { L("Copied", "Скопировано") } else { L("Copy", "Скопировать") },
                false,
                &p,
            )
            .when(!copied, |d| {
                d.tooltip(tip(L(
                    "Paste it into a message with Ctrl+V",
                    "Вставьте её в сообщение: Ctrl+V",
                )))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.copy(ink, cx)))
            .into_any_element(),
        ];
        dialog(
            Frame {
                id: "month-picture-dialog",
                width: WIDE + 48.,
                title: L("Share the month", "Поделиться итогами месяца").into(),
                sub: nameable.then(|| {
                    L(
                        "No names of torrents are on the picture until you add them.",
                        "На картинке нет названий раздач, пока вы их не добавите.",
                    )
                    .into()
                }),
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
