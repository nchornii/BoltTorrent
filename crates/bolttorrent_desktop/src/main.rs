//! bolttorrent: BoltTorrent's window on GPUI + GPUI Kit.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// The kit's own words for what the macros of GPUI write (`#[derive(Action)]`).
extern crate gpui_kit as gpui;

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
mod linux_texts;
mod mac_texts;
mod mark;
mod miles;
mod model;
mod model_chart;
mod model_folders;
mod model_gate;
mod model_toasts;
mod model_undo;
mod model_update;
mod motion;
mod own_texts;
mod prefs;
#[path = "../../recover_list.rs"]
mod recover_list;
mod present;
mod prof;
mod shell;
mod smooth;
mod stops;
mod sys;
mod tabs;
mod text_match;
mod theme;
mod tray;
mod trouble;
mod views;
mod why;

#[cfg(test)]
mod input_tests;

use std::{ffi::OsString, path::Path, sync::Arc, time::Duration};

use anyhow::Context as _;
use bolttorrent_core::{Config, SystemProbe};
use bolttorrent_services::{Logging, Services, update::Relaunch};

use api::{
    demo::{DemoBackend, DemoOptions},
    live::LiveBackend,
};
use tray::WindowAction;

fn main() {
    // An update's last steps are done by the program itself, once BoltTorrent has quit.
    #[cfg(target_os = "linux")]
    if let Some(code) = bolttorrent_services::update::linux::helper(std::env::args_os()) {
        std::process::exit(code);
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(code) = bolttorrent_services::update::mac::helper(std::env::args_os()) {
            std::process::exit(code);
        }
        sys::path_of_a_shell();
    }
    // `--server`: the engine and the Web UI without a window; GPUI is never started.
    let argv: Vec<OsString> = std::env::args_os().collect();
    if argv.iter().skip(1).take_while(|a| *a != "--").any(|a| a == "--server") {
        sys::attach_console();
        std::process::exit(bolttorrent_services::server_mode::main(argv));
    }
    let args = match cli::parse(argv) {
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
        if let Some(note) = bolttorrent_services::update::FOR_CHECKS {
            println!("\n{note}");
        }
        return;
    }
    #[cfg(target_os = "linux")]
    {
        if args.shot.is_some() {
            eprintln!("--shot takes no pictures on Linux; tools/linux/desktop.sh does");
            std::process::exit(2);
        }
        sys::start::prepare(args.offscreen);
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
    #[cfg(target_os = "linux")]
    if args.demo
        && let Err(e) = sys::start::need_a_desktop()
    {
        eprintln!("{e}");
        std::process::exit(1);
    }
    let code = if args.demo {
        let (scenario, reach_none) = (args.scenario, args.reach_none);
        let (update, awards) = (args.update, args.awards);
        let mut options = run_options(args, None);
        options.prefs.forget_use();
        let backend = DemoBackend::start(DemoOptions {
            scenario,
            reach_none,
            awards,
            theme: options.prefs.theme,
            update,
        });
        app::run(backend, options)
    } else {
        match run_live(args) {
            Ok(code) => code,
            Err(e) => {
                let text = keys::shown(&format!("{e:#}"));
                if silent {
                    eprintln!("{text}");
                } else {
                    sys::fatal(&text);
                }
                1
            }
        }
    };
    std::process::exit(code);
}

fn run_options(args: cli::Args, prefs_path: Option<std::path::PathBuf>) -> app::RunOptions {
    let mut prefs = prefs::Prefs::load_from(prefs_path.as_deref());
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
        live: None,
    }
}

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
    // An open BoltTorrent comes to the front by the leave of the one who started this one.
    #[cfg(target_os = "linux")]
    if let Some(token) = std::env::var("XDG_ACTIVATION_TOKEN").ok().filter(|t| !t.is_empty()) {
        items.push(format!("{LEAVE}{token}"));
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .thread_name("bolttorrent-rt")
        .enable_all()
        .build()?;
    // What is said before the window is there follows its language too.
    i18n::find_own(&data_dir);
    i18n::set_lang(args.lang.unwrap_or_else(|| {
        let saved = std::fs::read_to_string(data_dir.join("window.json"));
        prefs::Prefs::from_json(&saved.unwrap_or_default()).lang
    }));
    #[cfg(target_os = "macos")]
    if !args.offscreen {
        sys::speak(i18n::lang());
    }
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
    #[cfg(target_os = "linux")]
    sys::start::need_a_desktop()?;
    // A downloaded version waits: it goes in first and BoltTorrent is started again.
    #[cfg(target_os = "macos")]
    let unseen = bolttorrent_services::update::mac::at_login();
    #[cfg(not(target_os = "macos"))]
    let unseen = false;
    let again = if args.minimized || (unseen && !args.shown) {
        Relaunch::Hidden
    } else if args.shown {
        Relaunch::Shown
    } else {
        Relaunch::Plain
    };
    // From here on this is the open one, and GPUI takes its own leave out of the environment.
    #[cfg(target_os = "linux")]
    items.retain(|item| !item.starts_with(LEAVE));
    if items.is_empty()
        && rt.block_on(bolttorrent_services::update::install_at_start(
            &data_dir,
            &config_path,
            again,
            args.offscreen,
        ))
    {
        return Ok(0);
    }
    // The classic/Tauri windows and the server take this lock for the same seed list. One that has
    // just closed lets go of it a moment after it has given its place away.
    let _folder = bolttorrent_services::sys::take_folder(&data_dir, Duration::from_secs(5))
        .with_context(|| {
            format!(
                "{}: {}",
                i18n::L(
                    "Another BoltTorrent already uses this data folder",
                    "Эту папку данных уже использует другой BoltTorrent",
                ),
                data_dir.display()
            )
        })?;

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
        Some(i18n::lang()))? else { return Ok(0) };
    let engine = Arc::new(engine);
    let offscreen = args.offscreen;
    let mode = if offscreen {
        bolttorrent_services::RunMode::Check
    } else {
        bolttorrent_services::RunMode::Window
    };
    let services = Services::new(engine, handle.clone(), &config_path, logging, mode);
    let (win_tx, win_rx) = async_channel::unbounded::<WindowAction>();
    let backend = LiveBackend::new(services.clone(), handle.clone(), win_tx.clone());
    let starts_minimized =
        !offscreen
            && !args.shown
            && (args.minimized || services.app_settings().start_minimized);
    let mut options = run_options(args, Some(data_dir.join("window.json")));

    let result = (|| {
        rt.block_on(services.start())?;
        // Queued commands are consumed once the window opens.
        route_launch(items, &services, &win_tx, false);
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
                    // macOS ends the program right after this.
                    rt.block_on(services.install_update_on_exit());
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
        #[cfg(any(windows, target_os = "linux"))]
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

/// Before the token with which a Linux desktop lets a window come to the front.
#[cfg(target_os = "linux")]
const LEAVE: &str = "bolttorrent-leave:";

fn route_launch(
    items: Vec<String>,
    services: &Services,
    window: &async_channel::Sender<WindowAction>,
    show: bool,
) {
    #[cfg(target_os = "linux")]
    let items = {
        let (leave, items): (Vec<_>, Vec<_>) =
            items.into_iter().partition(|item| item.starts_with(LEAVE));
        if let Some(token) = leave.first().and_then(|l| l.strip_prefix(LEAVE)) {
            let _ = window.try_send(WindowAction::Leave(token.to_owned()));
        }
        items
    };
    let mut files = Vec::new();
    let empty_launch = items.is_empty();
    for item in items {
        if let Some(task) = shell::Task::from_launch_item(&item) {
            let _ = window.try_send(WindowAction::Do(task));
        } else {
            files.push(item);
        }
    }
    // For files and links the model brings up the window they are asked about in, which may be a
    // small one of their own (`AppModel::opened_with`).
    if show && empty_launch {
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
