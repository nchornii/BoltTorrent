//! bolttorrent-setup: BoltTorrent's installer. One exe, per user, no administrator rights: the app's
//! files travel inside it (`payload`). The engine is the library (`bolttorrent_setup`); this is the
//! command line, the quiet runner and the window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod cli;
mod ui;

use std::{ffi::OsString, path::PathBuf};

use bolttorrent_setup::{
    Action, Event, Request, SetupError,
    error::code,
    i18n::{self, L},
    payload::Payload,
    perform, perform_update, plan,
    selfremove::{self, Start},
    starting_options,
    state,
    sys::System,
};

/// DLLs loaded from here on come from System32 only: the setup runs in the Downloads folder, where a
/// web page can put a file. (For those loaded before `main` the linker does the same: build.rs.)
#[cfg(windows)]
fn dlls_from_system32_only() {
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
    };
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

fn main() {
    #[cfg(windows)]
    dlls_from_system32_only();
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let cli = match cli::parse(&args) {
        Ok(c) => c,
        Err(e) => {
            ui::wsys::attach_console();
            eprintln!("{e}\n\n{}", cli::HELP);
            std::process::exit(code::USAGE);
        }
    };
    if cli.help {
        ui::wsys::attach_console();
        println!("{}", cli::HELP);
        return;
    }
    if cli.list_screens {
        ui::wsys::attach_console();
        for (name, code, what) in ui::demo::SCREENS {
            println!("{name}\t{code}\t{what}");
        }
        return;
    }
    i18n::set_lang(cli.lang.unwrap_or_else(i18n::system_lang));
    if cli.quiet || cli.verify || cli.offscreen {
        ui::wsys::attach_console();
    }

    if let Some(x) = cli.slow {
        ui::motion::set_slow(x);
    }
    let film = match film(&cli) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("{e}\n\n{}", cli::HELP);
            std::process::exit(code::USAGE);
        }
    };
    // a picture or a film of a screen with sample data: nothing on the computer is looked at
    if let Some(screen) = &cli.screen
        && (cli.shot.is_some() || film.is_some())
    {
        let Some(state) = ui::demo::demo(screen) else {
            eprintln!("unknown screen: {screen}\n\n{}", cli::HELP);
            std::process::exit(code::USAGE);
        };
        std::process::exit(ui::run(ui::Launch {
            sys: None,
            payload: None,
            state,
            finish: ui::Finish::default(),
            dark: cli.dark,
            offscreen: true,
            shot: cli.shot.clone(),
            film,
            start: None,
        }));
    }

    let code = match run(&cli, &args, film) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            e.exit_code()
        }
    };
    std::process::exit(code);
}

fn film(cli: &cli::Cli) -> Result<Option<ui::Film>, String> {
    let Some(dir) = &cli.film else {
        return Ok(None);
    };
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let acts = ui::Film::parse_acts(cli.act.as_deref().unwrap_or(""))?;
    let (from, to) = cli.film_span.unwrap_or((0, 3000));
    Ok(Some(ui::Film {
        dir: dir.clone(),
        acts,
        from,
        to,
    }))
}

fn system(cli: &cli::Cli) -> Result<System, SetupError> {
    let sys = match &cli.root {
        Some(dir) => System::sandbox(dir),
        #[cfg(windows)]
        None => System::real(),
        #[cfg(not(windows))]
        None => System::sandbox(std::path::Path::new("bolttorrent-sandbox")),
    };
    let mut sys = sys.map_err(|e| SetupError::Other(e.to_string()))?;
    sys.ignore_pids = cli.wait_pid.into_iter().collect();
    Ok(sys)
}

fn run(cli: &cli::Cli, args: &[OsString], film: Option<ui::Film>) -> Result<i32, SetupError> {
    if cli.verify {
        // reads this exe only: no system is looked at
        let exe = std::env::current_exe().map_err(|e| SetupError::Other(e.to_string()))?;
        return Ok(verify(Payload::open(&exe)));
    }
    let sys = system(cli)?;
    let payload = Payload::open(&sys.paths.setup_exe);
    if !cli.relocated {
        selfremove::sweep_stale(&sys);
    }

    // the copy in the install folder never works on that folder: it moves out first
    let installed = state::detect(&sys);
    let dir = installed
        .as_ref()
        .map(|i| i.dir.clone())
        .unwrap_or_else(|| sys.paths.install.clone());
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    if let Start::Relocate { dir: temp, exe } = selfremove::decide(
        &sys.paths.setup_exe,
        &dir,
        cli.relocated,
        &sys.paths.temp,
        sys.procs.own_pid(),
        nonce,
    ) {
        match selfremove::relocate(&sys, &temp, &exe, &absolute_args(args)) {
            Ok(code) => return Ok(code),
            // could not move out: go on from here; what stays is removed at the next sign-in
            Err(e) => eprintln!("{e}"),
        }
    }

    let finish = ui::Finish {
        result: cli.result.clone(),
        wait_pid: cli.wait_pid,
    };
    let code = if cli.quiet {
        quiet(&sys, payload, cli, &finish, &dir)
    } else {
        window(&sys, payload, cli, installed.as_ref(), finish, &dir, film)
    };
    if cli.relocated {
        selfremove::schedule_own_cleanup(&sys);
    }
    Ok(code)
}

/// The arguments for the relocated copy with folder values made absolute: it starts in its own
/// temp folder (never in the install folder, which it could not remove while standing in it).
fn absolute_args(args: &[OsString]) -> Vec<OsString> {
    let mut out = Vec::with_capacity(args.len());
    let mut folder_next = false;
    for a in args {
        if folder_next {
            out.push(
                std::path::absolute(std::path::Path::new(a))
                    .map(PathBuf::into_os_string)
                    .unwrap_or_else(|_| a.clone()),
            );
            folder_next = false;
            continue;
        }
        folder_next = matches!(a.to_str(), Some("--root" | "--dir" | "/root" | "/dir"));
        out.push(a.clone());
    }
    out
}

fn verify(payload: Result<Option<Payload>, SetupError>) -> i32 {
    let p = match payload {
        Ok(Some(p)) => p,
        Ok(None) => {
            eprintln!("{}", SetupError::NoPayload);
            return code::DAMAGED;
        }
        Err(e) => {
            eprintln!("{e}");
            return e.exit_code();
        }
    };
    if let Err(e) = p.verify(&mut |_, _| {}) {
        eprintln!("{e}");
        return e.exit_code();
    }
    println!("{} {}: OK", p.manifest.product, p.manifest.version);
    for f in &p.manifest.files {
        println!("  {}  {} bytes  sha256 {}", f.name, f.size, f.sha256);
    }
    code::OK
}

fn request(sys: &System, cli: &cli::Cli, action: Action) -> Request {
    let mut req = Request::new(action, cli.options(starting_options(sys)));
    req.delete_data = cli.delete_data;
    req.force_downgrade = cli.force;
    req.force_close = cli.force_close;
    if cli.update {
        req.close_wait = plan::CLOSE_WAIT_UPDATE;
        req.leave_wait = plan::LEAVE_WAIT_UPDATE;
        req.unpack_first = true;
    }
    if cli.quiet {
        req.turn_wait = plan::TURN_WAIT_QUIET;
    }
    req.dir = cli.dir.clone();
    req
}

/// `--quiet`: progress lines on the console, the result in the exit code.
fn quiet(
    sys: &System,
    payload: Result<Option<Payload>, SetupError>,
    cli: &cli::Cli,
    finish: &ui::Finish,
    dir: &std::path::Path,
) -> i32 {
    let Some(action) = cli.action else {
        return code::USAGE;
    };
    let needs_files = matches!(action, Action::Install | Action::Repair);
    let payload = match payload {
        Ok(p) => p,
        Err(e) if needs_files => {
            eprintln!("{e}");
            let c = e.exit_code();
            selfremove::finalize(sys, finish.result.as_deref(), finish.wait_pid, c, &[], dir, action);
            return c;
        }
        Err(_) => None,
    };
    let req = request(sys, cli, action);
    let mut last_pct = u64::MAX;
    let perform = if cli.update { perform_update } else { perform };
    // The app that started an update quits once this file is there: everything is unpacked.
    let staged = finish.result.as_ref().filter(|_| cli.update).map(|r| r.with_extension("staged"));
    let result = perform(sys, payload.as_ref(), &req, &mut |e| match e {
        Event::Step { step, .. } => {
            println!("{}", step.label());
            if step == plan::Step::CloseApp
                && let Some(f) = &staged
            {
                let _ = std::fs::write(f, "");
            }
        }
        Event::Bytes { done, total } if total > 0 => {
            let pct = done * 100 / total;
            if pct / 10 != last_pct / 10 {
                println!("  {pct} %");
                last_pct = pct;
            }
        }
        Event::Note(n) => println!("  ! {n}"),
        Event::Undoing => println!("{}", L("Putting everything back", "Возвращаем всё как было")),
        _ => {}
    });
    let (c, leftovers, app) = match &result {
        Ok(o) => (code::OK, o.leftovers.clone(), Some(o.app.clone())),
        Err(e) => {
            eprintln!("{e}");
            (e.exit_code(), Vec::new(), None)
        }
    };
    for n in selfremove::finalize(sys, finish.result.as_deref(), finish.wait_pid, c, &leftovers, dir, action) {
        println!("  ! {n}");
    }
    if c == code::OK {
        println!("{}", L("Done.", "Готово."));
    }
    if let Some(app) = app_to_start(sys, cli, needs_files, app, dir)
        && let Err(e) = sys.shell.launch_with(&app, &cli.launch_args)
    {
        eprintln!("{}: {e}", app.display());
    }
    c
}

/// What `--launch` starts after a quiet run: the app just installed; after a failed update the
/// one that was there before (everything was put back), so an update never leaves BoltTorrent closed.
/// One that is still open needs no second start.
fn app_to_start(
    sys: &System,
    cli: &cli::Cli,
    needs_files: bool,
    installed: Option<PathBuf>,
    dir: &std::path::Path,
) -> Option<PathBuf> {
    if !cli.launch || !needs_files {
        return None;
    }
    installed.or_else(|| {
        let old = dir.join(state::APP_EXE);
        (cli.update && sys.fs.exists(&old) && state::open_copies(sys, dir).is_empty())
            .then_some(old)
    })
}

fn window(
    sys: &System,
    payload: Result<Option<Payload>, SetupError>,
    cli: &cli::Cli,
    installed: Option<&state::Installed>,
    finish: ui::Finish,
    dir: &std::path::Path,
    film: Option<ui::Film>,
) -> i32 {
    let (payload, payload_error) = match payload {
        Ok(p) => (p, None),
        Err(e) => (None, Some(e)),
    };
    let install_dir: PathBuf = match (installed, &cli.dir) {
        (None, Some(d)) => d.clone(),
        _ => dir.to_owned(),
    };
    let mut state = ui::state::State::blank(install_dir, sys.paths.data.clone());
    state.default_dir = sys.paths.install.clone();
    state.ours = payload.as_ref().map(|p| p.manifest.version.clone());
    state.size = payload.as_ref().map_or(0, |p| p.manifest.total());
    ui::read_facts(&mut state, sys);
    state.options = cli.options(if installed.is_some() {
        state.current
    } else {
        starting_options(sys)
    });
    state.delete_data = cli.delete_data && state.data_elsewhere.is_none();
    state.first_screen(
        cli,
        installed.is_some(),
        payload_error.as_ref(),
        (
            installed.and_then(|i| i.built),
            payload.as_ref().and_then(|p| p.manifest.built),
        ),
    );
    // --install / --repair in the window: straight to the progress page
    let start = match cli.action {
        Some(a @ (Action::Install | Action::Repair)) if state.problem.is_none() => {
            Some(request(sys, cli, a))
        }
        _ => None,
    };
    ui::run(ui::Launch {
        sys: Some(sys.clone()),
        payload,
        state,
        finish,
        dark: cli.dark,
        offscreen: cli.offscreen,
        shot: None,
        film,
        start,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_update_starts_the_old_app_again() {
        let t = tempfile::tempdir().unwrap();
        let sys = System::sandbox(t.path()).unwrap();
        let dir = sys.paths.install.clone();
        let old = dir.join(state::APP_EXE);
        let cli = |a: &[&str]| cli::parse(&a.iter().map(OsString::from).collect::<Vec<_>>()).unwrap();
        let update = cli(&["--update", "--launch"]);
        assert_eq!(app_to_start(&sys, &update, true, None, &dir), None, "nothing is there");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&old, b"old").unwrap();
        assert_eq!(app_to_start(&sys, &update, true, None, &dir), Some(old.clone()));
        assert_eq!(app_to_start(&sys, &update, true, Some(old.clone()), &dir), Some(old));
        // An install the user ran says what went wrong and starts nothing; so does an update on
        // the way out.
        let install = cli(&["--install", "--quiet", "--launch"]);
        assert_eq!(app_to_start(&sys, &install, true, None, &dir), None);
        assert_eq!(app_to_start(&sys, &cli(&["--update"]), true, None, &dir), None);
    }

    #[test]
    fn the_relocated_copy_gets_absolute_folders() {
        let args: Vec<OsString> = ["--root", "sandbox", "--uninstall", "--dir", "C:\\x"]
            .iter()
            .map(OsString::from)
            .collect();
        let out = absolute_args(&args);
        assert!(std::path::Path::new(&out[1]).is_absolute());
        assert!(out[1].to_string_lossy().ends_with("sandbox"));
        assert_eq!(out[2], "--uninstall");
        assert_eq!(out[4], "C:\\x");
    }
}
