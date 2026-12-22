//! The window in a browser (wasm32). GPUI draws it on the page's canvas, with WebGPU or WebGL2.
//! There is one top-level window there: no mini window, no panels in windows of their own, no
//! tray. The page's address carries the options of the command line, `+` between them:
//! `?args=--scenario+troubles+--look+classic`.
//!
//! Its engine is the server the page comes from (`bolttorrent_api::remote`), or the demo one
//! with `--demo`. `page.rs` is the way to the page around it.

use std::{ffi::OsString, path::PathBuf, sync::Arc, time::Duration};

use gpui_kit::{AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, WindowOptions};

use crate::{
    api::{
        Backend,
        demo::{DemoBackend, DemoOptions},
        remote::Remote,
    },
    app::{AppView, RunOptions, add_pasted, bind_keys},
    cli,
    i18n::L,
    model::{AppModel, ToastTone, source_of},
    page, prefs, theme,
    views::{mini, popout},
};

/// The options in the page's address, as a command line would give them.
fn query() -> String {
    web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default()
}

fn args_of_page() -> Vec<OsString> {
    let args = url_args(&query());
    std::iter::once("bolttorrent".to_owned())
        .chain(args)
        .map(OsString::from)
        .collect()
}

fn url_args(query: &str) -> Vec<String> {
    query
        .trim_start_matches('?')
        .split('&')
        .find_map(|p| p.strip_prefix("args="))
        .map(|v| v.split(['+', ' ']).filter(|a| !a.is_empty()).map(str::to_owned).collect())
        .unwrap_or_default()
}

pub fn main() {
    let _ = gpui_kit::web::init_logging();
    let args = cli::parse(args_of_page()).unwrap_or_else(|e| {
        log(&format!("the page's address: {e}"));
        cli::parse([OsString::from("bolttorrent")]).unwrap_or_default()
    });
    bolttorrent_services::set_notification_localizer(crate::i18n::L);
    if !args.demo {
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(e) = live(args).await {
                page::failed(&format!("{e:#}"));
            }
        });
        return;
    }
    let (scenario, reach_none) = (args.scenario, args.reach_none);
    let mut options = crate::run_options(args, None);
    options.prefs.forget_use();
    let backend = DemoBackend::still(DemoOptions {
        scenario,
        reach_none,
        theme: options.prefs.theme,
    });
    // `&list=5000`: a long list, to see how the window scrolls it.
    if let Some(n) = query().split(['?', '&']).find_map(|p| p.strip_prefix("list=")) {
        backend.repeat(n.parse().unwrap_or(0));
    }
    gpui_kit::application()
        .with_assets(crate::icons::Assets)
        .run(move |cx: &mut App| {
            theme::init_kit(cx);
            theme::load_fonts(cx);
            bind_keys(cx);
            let clock = backend.clone();
            cx.spawn(async move |cx: &mut AsyncApp| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    clock.tick();
                }
            })
            .detach();
            open(backend, options, cx, |_, _| ());
        });
}

/// The window on the server's engine, with the window's own settings kept there too.
async fn live(args: cli::Args) -> anyhow::Result<()> {
    let client = format!("w{:016x}", (js_sys::Math::random() * 1e18) as u64);
    let remote = Remote::connect(Arc::new(page::Wire), client).await?;
    let saved: serde_json::Map<String, serde_json::Value> = remote.prefs(None).await?;
    let text = serde_json::to_string(&saved)?;
    let _ = page::REMOTE.set(remote.clone());
    let sender = remote.clone();
    bolttorrent_services::keep_window_json(saved, move |changed| {
        let sent = sender.prefs(Some(changed));
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(e) = sent.await {
                log(&format!("The window's settings were not saved: {e:#}"));
            }
        });
    });
    let options = crate::run_options_with(
        args,
        prefs::Prefs::from_json(&text),
        Some(PathBuf::from("window.json")),
    );
    gpui_kit::application()
        .with_assets(crate::icons::Assets)
        .run(move |cx: &mut App| {
            theme::init_kit(cx);
            theme::load_fonts(cx);
            bind_keys(cx);
            open(remote.clone(), options, cx, |model, cx| {
                follow(remote, model.clone(), cx);
                take_drops(model, cx);
            });
        });
    Ok(())
}

/// Keeps the server's news coming, and says when they stop.
fn follow(remote: Arc<Remote>, model: Entity<AppModel>, cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        let (m1, c1) = (model.clone(), cx.clone());
        let (m2, c2) = (model, cx.clone());
        let lost = std::cell::Cell::new(None);
        let server = remote.clone();
        remote
            .follow(
                move |imported| {
                    if !imported {
                        c1.clone().update(|cx| m1.update(cx, |m, cx| m.refresh_app_settings(cx)));
                        return;
                    }
                    // window.json is another one: it is read again before anything is shown.
                    let (model, saved) = (m1.clone(), server.prefs(None));
                    c1.clone().update(|cx| {
                        cx.spawn(async move |cx: &mut AsyncApp| {
                            let came = saved.await.and_then(|saved| {
                                let text = serde_json::to_string(&saved)?;
                                bolttorrent_services::renew_window_json(saved);
                                Ok(prefs::Prefs::from_json(&text))
                            });
                            cx.update(|cx| {
                                model.update(cx, |m, cx| m.settings_came(Some(came), cx))
                            });
                        })
                        .detach();
                    });
                },
                move |online| {
                    c2.clone().update(|cx| {
                        m2.update(cx, |m, cx| {
                            if let Some(id) = lost.take() {
                                m.dismiss(id, cx);
                            }
                            if online {
                                let text = L("The server is back", "Сервер снова на связи");
                                m.toast(text, ToastTone::Ok, None, None, cx);
                            } else {
                                let text = L(
                                    "No connection to the server. What you see may be out of date.",
                                    "Нет связи с сервером. То, что на экране, может быть устаревшим.",
                                );
                                lost.set(Some(m.toast(text, ToastTone::Error, None, None, cx)));
                            }
                        })
                    });
                },
            )
            .await;
    })
    .detach();
}

/// Links pasted outside the text boxes, which take their own.
fn take_pastes(window: AnyWindowHandle, model: Entity<AppModel>, cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        while let Some(text) = page::pasted_text().await {
            let _ = cx.update_window(window, |_, window, cx| {
                let typing = window.context_stack().iter().any(|c| c.contains("Input"));
                if !typing && !model.read(cx).modal_open() {
                    add_pasted(&model, &text, cx);
                }
            });
        }
    })
    .detach();
}

/// Files and links let go over the page.
fn take_drops(model: Entity<AppModel>, cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        loop {
            let items = page::next_drop().await;
            cx.update(|cx| {
                model.update(cx, |m, cx| match items {
                    Ok(items) if !m.win.locked => {
                        m.receive(items.iter().filter_map(|i| source_of(i)).collect(), cx);
                    }
                    Ok(_) => {}
                    Err(e) => m.failed(
                        L("Couldn't send the files", "Не удалось отправить файлы"),
                        &e,
                        cx,
                    ),
                })
            });
        }
    })
    .detach();
}

fn open(
    backend: Arc<dyn Backend>,
    o: RunOptions,
    cx: &mut App,
    then: impl FnOnce(Entity<AppModel>, &mut App) + 'static,
) {
    let made: std::rc::Rc<std::cell::OnceCell<_>> = std::rc::Rc::default();
    let model = made.clone();
    let opening = cx.open_window(WindowOptions::default(), move |window, cx| {
        let model: &gpui_kit::Entity<AppModel> = made.get_or_init(|| {
            cx.new(|cx| AppModel::new_with_prefs(backend, o.prefs, o.prefs_path, o.start, cx))
        });
        let view = cx.new(|cx| AppView::new(model.clone(), false, false, window, cx));
        let focus = view.read(cx).focus_handle();
        window.focus(&focus, cx);
        cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
    });
    cx.spawn(async move |cx: &mut AsyncApp| match opening.await {
        Ok(window) => cx.update(|cx| {
            let model = model.get().expect("an open window has its model").clone();
            mini::init(cx, window.into(), model.clone(), false);
            popout::init(cx, window.into(), model.clone(), false);
            take_pastes(window.into(), model.clone(), cx);
            page::ready();
            then(model, cx);
        }),
        Err(e) => page::failed(&format!("{e:#}")),
    })
    .detach();
}

fn log(text: &str) {
    web_sys::console::error_1(&text.into());
}
