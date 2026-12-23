//! Sizes, motion, and a theme as a file.

use super::*;
use crate::theme::Words as _;

impl SettingsView {
    /// «Размер и плотность»: text size, density and corners.
    pub(super) fn sizes_group(&mut self, a: &Appearance, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let d = Appearance::default();
        // A size between the choices (from an imported file) lights the nearest one.
        let near = TEXT_SIZES
            .iter()
            .copied()
            .min_by_key(|n| (i64::from(*n) - i64::from(a.text_size)).abs())
            .unwrap_or(a.text_size);
        let labels: Vec<String> = TEXT_SIZES.iter().map(|n| format!("{n}\u{a0}%")).collect();
        let sizes: Vec<(u32, &str)> = TEXT_SIZES
            .iter()
            .copied()
            .zip(labels.iter().map(String::as_str))
            .collect();
        let text =
            ui::Row::new("set-text-row", L("Text size", "Размер текста"))
                .keywords("scale zoom масштаб")
                .control(ui::choice("set-text", &sizes, near, p, |n| {
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.edit_appearance(cx, |a| a.text_size = n)
                    }))
                }))
                .changed(
                    a.text_size != d.text_size,
                    cx.listener(move |this, _, _, cx| {
                        this.edit_appearance(cx, |a| a.text_size = d.text_size)
                    }),
                );
        let densities = Density::ALL.map(|v| {
            (
                v,
                match v {
                    Density::Compact => L("Compact", "Плотно"),
                    Density::Normal => L("Normal", "Обычно"),
                    Density::Comfortable => L("Roomy", "Просторно"),
                },
            )
        });
        let density = ui::Row::new("set-density-row", L("Density", "Плотность"))
            .hint(L(
                "The height of the rows in the list and the table.",
                "Высота строк в\u{a0}списке и таблице",
            ))
            .control(ui::choice("set-density", &densities, a.density, p, |v| {
                Box::new(
                    cx.listener(move |this, _, _, cx| this.edit_appearance(cx, |a| a.density = v)),
                )
            }))
            .changed(
                a.density != d.density,
                cx.listener(move |this, _, _, cx| {
                    this.edit_appearance(cx, |a| a.density = d.density)
                }),
            );
        let corner_items = Corners::ALL.map(|v| {
            (
                v,
                match v {
                    Corners::Rounded => L("Rounded", "Круглые"),
                    Corners::Soft => L("Soft", "Мягкие"),
                    Corners::Square => L("Square", "Прямые"),
                },
            )
        });
        let corners = ui::Row::new("set-corners-row", L("Corners", "Углы"))
            .keywords("radius rounded скругление")
            .control(ui::choice(
                "set-corners",
                &corner_items,
                a.corners,
                p,
                |v| {
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.edit_appearance(cx, |a| a.corners = v)
                    }))
                },
            ))
            .changed(
                a.corners != d.corners,
                cx.listener(move |this, _, _, cx| {
                    this.edit_appearance(cx, |a| a.corners = d.corners)
                }),
            );
        ui::Group::new(L("Size and density", "Размер и плотность"))
            .icon("ruler")
            .row(text)
            .row(density)
            .row(corners)
            .build(p)
    }

    /// «Движение и окно»: motion, smooth scrolling and Mica.
    pub(super) fn motion_group(
        &mut self,
        a: &Appearance,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let d = Appearance::default();
        let motions = MotionPref::ALL.map(|v| {
            (
                v,
                match v {
                    MotionPref::System => L("As Windows", "Как в Windows"),
                    MotionPref::Full => L("All", "Вся"),
                    MotionPref::Reduced => L("Less", "Меньше"),
                },
            )
        });
        let motion = ui::Row::new("set-motion-row", L("Motion", "Анимация"))
            .hint(L(
                "«As Windows» follows «Show animations». «Less» keeps the fades and drops the movement.",
                "«Как в Windows»: по настройке «Показывать анимацию». «Меньше»: без движения, только плавная смена",
            ))
            .keywords("animation animations анимации движение")
            .control(ui::choice("set-motion", &motions, a.motion, p, |v| {
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.edit_appearance(cx, |a| a.motion = v)
                }))
            }))
            .changed(
                a.motion != d.motion,
                cx.listener(move |this, _, _, cx| this.edit_appearance(cx, |a| a.motion = d.motion)),
            );
        // With less motion (the choice above, or Windows') the wheel steps at once whatever
        // this says (app.rs, `sync_theme`).
        let smooth = ui::switch_row(
            "set-smooth-scroll",
            a.smooth_scroll,
            L("Smooth scrolling", "Плавная прокрутка"),
            p,
            window,
            cx,
        )
        .hint(if cx.reduce_motion() {
            L(
                "Not now: with less motion (above, or Windows' «Show animations» off) the wheel moves a step at once.",
                "Сейчас не действует: при сокращённой анимации (выше или «Показывать анимацию» в\u{a0}Windows) колесо прокручивает сразу на шаг",
            )
        } else {
            L(
                "The mouse wheel glides to its place instead of jumping a notch at a time.",
                "Колесо мыши плавно доводит список до места, а не прыгает на щелчок",
            )
        })
        .keywords("wheel scroll колесо")
        .flips(a.smooth_scroll, d.smooth_scroll, cx, |this, cx, to| this.edit_appearance(cx, |a| to(&mut a.smooth_scroll)));
        let has_mica = crate::sys::windows_build() >= crate::app::MICA_BUILD;
        let mica = if has_mica {
            ui::switch_row(
                "set-mica",
                a.mica,
                L("Mica backdrop", "Фон Mica"),
                p,
                window,
                cx,
            )
            .hint(L(
                "Windows 11's backdrop shows a hint of the wallpaper's colour through the window.",
                "Фон Windows 11: сквозь окно чуть проступает цвет обоев",
            ))
            .flips(a.mica, d.mica, cx, |this, cx, to| this.edit_appearance(cx, |a| to(&mut a.mica)))
        } else {
            // Nothing to switch here: the switch stands off and dimmed, the row takes no press.
            ui::Row::new("set-mica", L("Mica backdrop", "Фон Mica"))
                .hint(L(
                    "This version of Windows has no Mica; the window stays opaque.",
                    "В этой версии Windows нет Mica, окно остаётся непрозрачным",
                ))
                .control(
                    div()
                        .opacity(0.5)
                        .child(ui::switch_at("set-mica", false, p, window, cx)),
                )
        };
        ui::Group::new(L("Motion and window", "Движение и окно"))
            .icon("sparkles")
            .row(motion)
            .row(smooth)
            // Windows' own backdrop: no other system has such a row.
            .rows(
                cfg!(windows).then(|| {
                    mica.keywords("transparent backdrop прозрачность фон").help(Term::Mica)
                }),
            )
            .build(p)
    }

    /// «Экспорт…», «Импорт…» and «Сбросить оформление»: under the preview (`column`: the last one
    /// on a line of its own) or under the groups, with the reset at the right.
    pub(super) fn look_foot(
        &mut self,
        a: &Appearance,
        column: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let changed = *a != Appearance::default();
        let (text, quiet) = (p.text, p.text_3);
        div()
            .mt(px(if column { 16. } else { 20. }))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(8.))
            .gap_y(px(12.))
            .child(
                ui::button(
                    "set-look-export",
                    Some("file-up"),
                    L("Export…", "Экспорт…"),
                    p,
                )
                .tooltip(tip(L(
                    "Save the appearance as a .json file",
                    "Сохранить оформление в файл .json",
                )))
                .on_click(cx.listener(|this, _, _, cx| this.export_appearance(cx))),
            )
            .child(
                ui::button(
                    "set-look-import",
                    Some("file-down"),
                    L("Import…", "Импорт…"),
                    p,
                )
                .tooltip(tip(L(
                    "Load an appearance saved with Export",
                    "Загрузить оформление, сохранённое кнопкой «Экспорт»",
                )))
                .on_click(cx.listener(|this, _, _, cx| this.import_appearance(cx))),
            )
            .child(if column { div().w_full() } else { div().flex_1() })
            .child(
                div()
                    .id("set-look-reset")
                    .text(12.5, 17.)
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .map(|d| {
                        if changed {
                            d.text_color(p.text_2)
                                .underline()
                                .cursor_pointer()
                                .key_stop()
                                .hover(move |s| s.text_color(text))
                                .on_click(cx.listener(|this, _, _, cx| this.reset_appearance(cx)))
                        } else {
                            // Already the default: nothing to reset.
                            d.text_color(quiet)
                        }
                    })
                    .child(L("Reset appearance", "Сбросить оформление")),
            )
    }

    fn export_appearance(&mut self, cx: &mut Context<Self>) {
        let a = self.model.read(cx).prefs.appearance.clone();
        let dir = std::env::home_dir()
            .map(|h| h.join("Documents"))
            .filter(|d| d.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some("bolttorrent-theme.json"));
        let model = self.model.clone();
        cx.spawn(async move |_: WeakEntity<Self>, cx: &mut AsyncApp| {
            let path = match rx.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(e)) => {
                    let what = L(
                        "Couldn't open the save dialog",
                        "Не удалось открыть сохранение",
                    );
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let written = serde_json::to_string_pretty(&a)
                .map_err(anyhow::Error::from)
                .and_then(|text| std::fs::write(&path, text).map_err(anyhow::Error::from));
            model.update(cx, |m, cx| match written {
                Ok(()) => {
                    let text = Lf!(
                        "Appearance saved to {path}",
                        "Оформление сохранено в {path}",
                        path = path.display(),
                    );
                    m.say(text, ToastTone::Info, cx);
                }
                Err(e) => m.failed(
                    L(
                        "Couldn't save the appearance",
                        "Не удалось сохранить оформление",
                    ),
                    &e,
                    cx,
                ),
            });
        })
        .detach();
    }

    fn import_appearance(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let path = match rx.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(p) => p,
                    None => return,
                },
                Ok(Err(e)) => {
                    let what = L(
                        "Couldn't open the file picker",
                        "Не удалось открыть выбор файла",
                    );
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let read = std::fs::read_to_string(&path)
                .map_err(anyhow::Error::from)
                .and_then(|t| Appearance::from_json(&t).map_err(anyhow::Error::msg));
            match read {
                // Loaded: the Settings toast says so, and «Отменить» brings the old one back.
                Ok(a) => {
                    let _ = this.update(cx, |this, cx| {
                        this.look_page.picking = None;
                        this.look_page.hex_bad = false;
                        let name = L("the appearance from the file", "оформление из файла");
                        this.undoable(Some(name.to_owned()), cx, |this, cx| {
                            this.model.update(cx, |m, cx| m.set_appearance(a, cx))
                        });
                    });
                }
                Err(e) => model.update(cx, |m, cx| {
                    m.failed(
                        L(
                            "Couldn't load the appearance",
                            "Не удалось загрузить оформление",
                        ),
                        &e,
                        cx,
                    )
                }),
            }
        })
        .detach();
    }
}
