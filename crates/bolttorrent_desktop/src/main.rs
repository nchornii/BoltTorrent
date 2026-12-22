//! bolttorrent: BoltTorrent's window on GPUI + GPUI Kit.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod api;
mod app;
mod appearance;
mod brand;
mod chrome;
mod cli;
mod clock;
mod engine_ru;
mod film;
mod format;
mod i18n;
mod icons;
mod health;
mod keys;
mod layout;
mod mac_texts;
mod mark;
mod miles;
mod model;
mod model_chart;
mod model_update;
mod motion;
mod prefs;
#[cfg(not(target_family = "wasm"))]
#[path = "../../recover_list.rs"]
mod recover_list;
mod present;
mod prof;
mod shell;
mod smooth;
mod stops;
mod sys;
mod tabs;
mod theme;
mod tray;
mod trouble;
mod views;
#[cfg(target_family = "wasm")]
mod web;

#[cfg(test)]
mod input_tests;

use std::{ffi::OsString, path::Path, sync::Arc, time::Duration};

#[cfg(not(target_family = "wasm"))]
use bolttorrent_core::{Config, SystemProbe};
#[cfg(not(target_family = "wasm"))]
use bolttorrent_services::{Logging, Services};

#[cfg(not(target_family = "wasm"))]
use api::{
    demo::{DemoBackend, DemoOptions},
    live::{Ask, LiveBackend},
};
#[cfg(not(target_family = "wasm"))]
use tray::WindowAction;

#[cfg(target_family = "wasm")]
mod page;
#[cfg(any(test, target_family = "wasm"))]
mod web_texts;
mod pick;

#[cfg(target_family = "wasm")]
fn main() {
    web::main();
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    #[cfg(target_os = "macos")]
    sys::path_of_a_shell();
    let args = match cli::parse(std::env::args_os()) {
        Ok(a) => a,
        Err(e) => {
            sys::attach_console();
            eprintln!("{e}\n\n{}", cli::help());
            std::process::exit(2);
        }
    };
    if args.help {
        sys::attach_console();
        println!("{}", cli::help());
        return;
    }
    if let Some(x) = args.slow {
        motion::set_slow(x);
    }
    if args.shot.is_some() || args.film.is_some() || args.offscreen {
        // Checks print what they did.
        sys::attach_console();
    }

    // `--do quit` is run by the installer and by scripts: nobody is there to close a message box,
    // and an open box keeps the exe in use. The exit code says enough.
    let silent = args.offscreen || args.task == Some(shell::Task::Quit);
    // The services' own texts (program warnings, notifications) follow the window's language in
    // the demo too, so its pictures show what the real window shows.
    bolttorrent_services::set_notification_localizer(i18n::L);
    let code = if args.demo {
        let (scenario, reach_none) = (args.scenario, args.reach_none);
        let mut options = run_options(args, None);
        options.prefs.forget_use();
        let backend = DemoBackend::start(DemoOptions {
            scenario,
            reach_none,
            theme: options.prefs.theme,
        });
        app::run(backend, options)
    } else {
        match run_live(args) {
            Ok(code) => code,
            Err(e) => {
                if silent {
                    eprintln!("{e:#}");
                } else {
                    sys::fatal(&format!("{e:#}"));
                }
                1
            }
        }
    };
    std::process::exit(code);
}

fn run_options(args: cli::Args, prefs_path: Option<std::path::PathBuf>) -> app::RunOptions {
    let prefs = prefs::Prefs::load_from(prefs_path.as_deref());
    run_options_with(args, prefs, prefs_path)
}

fn run_options_with(
    args: cli::Args,
    mut prefs: prefs::Prefs,
    prefs_path: Option<std::path::PathBuf>,
) -> app::RunOptions {
    // `--lang` and `--theme` are for this run: the saved choice changes only in Settings.
    if let Some(l) = args.lang {
        prefs.lang = l;
    }
    if let Some(t) = args.theme {
        prefs.theme = t;
    }
    if let Some(l) = args.look {
        prefs.look = Some(l);
    }
    if let Some(l) = args.layout.as_deref() {
        prefs.layout = layout::from_arg(l);
    }
    // `--appearance` and `--preset` are for this run too; a preset brings its look and mode.
    if let Some(a) = args.appearance {
        prefs.appearance = a;
    }
    if let Some(p) = args.preset.as_deref().and_then(theme::preset) {
        prefs.appearance.set_preset(p.look, p.dark, p.key);
        prefs.look = Some(args.look.unwrap_or(p.look));
        if args.theme.is_none() {
            prefs.theme = if p.dark {
                api::ThemePref::Dark
            } else {
                api::ThemePref::Light
            };
        }
    }
    i18n::set_lang(prefs.lang);

    app::RunOptions {
        prefs,
        prefs_path,
        start: args.start,
        offscreen: args.offscreen,
        size: args.size.unwrap_or(theme::size::window_default()),
        shot: args.shot,
        film: args.film.map(|dir| crate::film::Film {
            dir,
            from: args.film_span.0,
            to: args.film_span.1,
            acts: args.acts,
        }),
        shot_delay: Duration::from_millis(args.shot_delay_ms),
        #[cfg(not(target_family = "wasm"))]
        live: None,
    }
}

#[cfg(not(target_family = "wasm"))]
fn run_live(mut args: cli::Args) -> anyhow::Result<i32> {
    let config_path = args
        .config
        .take()
        .unwrap_or_else(|| Config::default_dir().join("config.toml"));
    let cfg = Config::load_or_create(&config_path)?;
    let data_dir = cfg.data_dir();
    let mut items = items_of(std::mem::take(&mut args.items), &std::env::current_dir()?);
    if let Some(task) = args.task {
        items.push(task.launch_item());
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .thread_name("bolttorrent-rt")
        .enable_all()
        .build()?;
    // What is said before the window is there follows its language too.
    i18n::set_lang(args.lang.unwrap_or_else(|| {
        std::fs::read_to_string(data_dir.join("window.json"))
            .map_or_else(|_| prefs::Prefs::default(), |t| prefs::Prefs::from_json(&t))
            .lang
    }));
    #[cfg(target_os = "macos")]
    if !args.offscreen {
        sys::speak(i18n::lang());
    }
    #[cfg(any(windows, target_os = "macos"))]
    let Some(server) = rt.block_on(sys::LaunchServer::claim_or_forward(
        &data_dir,
        &items,
        if args.task == Some(shell::Task::Quit) {
            sys::QUIT_WAIT
        } else {
            sys::START_WAIT
        },
    ))?
    else {
        return Ok(0);
    };
    // `--do quit` reached the open BoltTorrent above; with none open there is nothing to start for it
    if args.task == Some(shell::Task::Quit) {
        return Ok(0);
    }
    // Started into the tray (with Windows) with a downloaded version waiting: the installer puts
    // it in first and starts BoltTorrent again.
    if args.minimized
        && !args.offscreen
        && items.is_empty()
        && rt.block_on(bolttorrent_services::update::install_at_start(
            &data_dir,
            &config_path,
        ))
    {
        return Ok(0);
    }
    // The classic/Tauri windows use this lock for the same seed list. One that has just closed lets
    // go of it a moment after it has given its place away.
    let key = data_dir.to_string_lossy().into_owned();
    let alone = (0..50).any(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        bolttorrent_services::sys::single_instance(&key)
    });
    anyhow::ensure!(
        alone,
        "{}: {}",
        i18n::L(
            "Another BoltTorrent window already uses this data folder",
            "Эту папку данных уже использует другое окно BoltTorrent",
        ),
        data_dir.display()
    );

    let logging = Logging::install(&bolttorrent_services::saved_log_level(&data_dir));
    if !args.offscreen {
        shell::set_app_id();
    }
    tracing::info!(
        "BoltTorrent {}, data folder: {}",
        bolttorrent_services::update::VERSION,
        data_dir.display()
    );
    let handle = rt.handle();
    let probe = Arc::new(SystemProbe::new(cfg.interface.clone()));
    let Some(engine) = recover_list::start(cfg, probe, handle.clone(), !args.offscreen,
        args.lang.map(|l| l == i18n::Lang::Ru))? else { return Ok(0) };
    let engine = Arc::new(engine);
    let offscreen = args.offscreen;
    let services = Services::new(engine, handle.clone(), &config_path, logging, offscreen);
    let (win_tx, win_rx) = async_channel::unbounded::<WindowAction>();
    let backend = LiveBackend::new(
        services.clone(),
        handle.clone(),
        {
            let win_tx = win_tx.clone();
            move |ask| {
                let _ = win_tx.try_send(match ask {
                    Ask::Show => WindowAction::Show,
                    Ask::SettingsChanged => WindowAction::SettingsChanged,
                    Ask::SettingsImported => WindowAction::SettingsImported,
                    Ask::Exit => WindowAction::Exit,
                });
            }
        },
        views::settings::updates::fault_words,
    );
    let starts_minimized =
        cfg!(any(windows, target_os = "macos"))
            && !offscreen
            && !args.shown
            && (args.minimized || services.app_settings().start_minimized);
    let mut options = run_options(args, Some(data_dir.join("window.json")));

    let result = (|| {
        rt.block_on(services.start())?;
        // Queued commands are consumed once the window opens.
        route_launch(items, &services, &win_tx, false);
        #[cfg(any(windows, target_os = "macos"))]
        let listener = server.listen(handle, {
            let services = services.clone();
            let win_tx = win_tx.clone();
            move |items| {
                route_launch(items, &services, &win_tx, !offscreen);
            }
        })?;
        // The installer asks this very process, whatever config it runs with.
        let quit_tx = win_tx.clone();
        bolttorrent_services::quit::listen(move || {
            let _ = quit_tx.try_send(WindowAction::Do(shell::Task::Quit));
        });
        #[cfg(target_os = "macos")]
        let (open, at_exit) = {
            let (to, tx) = (services.clone(), win_tx.clone());
            let (services, rt) = (services.clone(), handle.clone());
            (
                std::rc::Rc::new(move |items| route_launch(items, &to, &tx, true)) as _,
                Some(Box::new(move || {
                    listener.abort();
                    let _ = rt.block_on(listener);
                    rt.block_on(services.shutdown());
                }) as _),
            )
        };
        options.live = Some(app::LiveRun {
            services: services.clone(),
            rt: handle.clone(),
            win_tx,
            win_rx,
            starts_minimized,
            #[cfg(target_os = "macos")]
            open,
            #[cfg(target_os = "macos")]
            at_exit,
        });
        let code = app::run(backend, options);
        #[cfg(windows)]
        {
            listener.abort();
            let _ = rt.block_on(listener);
        }
        Ok(code)
    })();
    rt.block_on(services.shutdown());
    // Everything is saved and closed: a downloaded version goes in on the way out.
    rt.block_on(services.install_update_on_exit());
    result
}

#[cfg(not(target_family = "wasm"))]
fn route_launch(
    items: Vec<String>,
    services: &Services,
    window: &async_channel::Sender<WindowAction>,
    show: bool,
) {
    let mut files = Vec::new();
    let empty_launch = items.is_empty();
    for item in items {
        if let Some(task) = shell::Task::from_launch_item(&item) {
            let _ = window.try_send(WindowAction::Do(task));
        } else {
            files.push(item);
        }
    }
    if show && (empty_launch || !files.is_empty()) {
        let _ = window.try_send(WindowAction::Show);
    }
    services.open_items(files);
}

fn items_of(items: Vec<OsString>, cwd: &Path) -> Vec<String> {
    items
        .into_iter()
        .map(|item| {
            let path = Path::new(&item);
            let text = item.to_string_lossy();
            let lower = text.to_ascii_lowercase();
            if path.is_absolute()
                || lower.starts_with("magnet:")
                || lower.starts_with("http://")
                || lower.starts_with("https://")
            {
                text.into_owned()
            } else {
                cwd.join(path).to_string_lossy().into_owned()
            }
        })
        .collect()
}
