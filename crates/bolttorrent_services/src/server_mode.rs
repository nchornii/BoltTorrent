//! BoltTorrent without a window (`--server`, issue #35): the engine, the services and the
//! qBittorrent-compatible Web UI on a computer that stays on, with no GPUI at all.
//!
//! * Started as `bolttorrent-server` (this crate's own small program, what a container runs) or
//!   as `bolttorrent --server` (the installed app).
//! * It has a data folder of its own, unless `--data-dir` or `--config` names the window's, and
//!   never runs on one that another BoltTorrent has open.
//! * The Web UI is the only way in, so it is switched on, and it always wants a sign-in. The
//!   password comes from a file or an environment variable (`args`), never from the command
//!   line, and only its PBKDF2 hash is kept in `webui.json`. Without one a password made for
//!   this run is printed, as qBittorrent does (`setup`).
//! * Nothing is published on the network unless asked: when the server switches the Web UI on,
//!   it listens on 127.0.0.1. The Web UI never listens on Air's adapter.
//! * Air is exactly what it is in the window: every Air socket is bound to the VPN adapter of
//!   `config.toml` (or the one chosen in Settings); where that adapter is not there, Air waits and
//!   sends nothing. A new server has none chosen, so its Air is off. In a container it takes a
//!   tunnel only (`air_probe`).
//! * Watched folders, RSS, the schedule, share limits, e-mail, the user's programs and the disk
//!   guard work as in the window (`RunMode::Server`). Nothing is shown and nothing asks: a
//!   damaged list stops the start.
//! * Ctrl+C, SIGTERM, closing the console, signing out, a system shutdown, `docker stop`, the Web
//!   UI's `app/shutdown`, `--do quit` and the installer's quit event all end it in one way: the
//!   list is saved and the trackers are told (`signals`, `stop`).

pub mod args;
mod health;
mod setup;
mod signals;
#[cfg(test)]
mod tests;
#[cfg(unix)]
mod unix;

use std::{
    ffi::OsString,
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context as _, ensure};
use bolttorrent_core::{
    AddOptions, AddRequest, Config, Engine, Kind, Link, Source, SystemProbe, store::recovery::Recovery,
};
use tokio::sync::{
    broadcast::error::RecvError,
    mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
};

use crate::{
    Logging, RunMode, ServiceEvent, Services,
    launch::{LaunchServer, QUIT_ITEM},
};
use args::ServerArgs;
use signals::Stop;

/// The server's whole run: parses `args` (the first one is the program), runs until it is asked
/// to stop, returns the exit code. Called first thing, before the program has other threads.
pub fn main(args: impl IntoIterator<Item = OsString>) -> i32 {
    let args = match args::parse(args, |name| std::env::var_os(name)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{}", args::help());
            return 2;
        }
    };
    // Before anything is there that another process would not have, threads above all.
    #[cfg(target_os = "linux")]
    if !(args.help || args.version || args.health) {
        unix::stand_behind_if_first();
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unix::keep_memory_together();
    // SAFETY: no other thread is there to read the environment.
    unsafe { std::env::remove_var(args::PASSWORD) };
    if args.help {
        print!("{}", args::help());
        return 0;
    }
    if args.version {
        println!("BoltTorrent server {}", crate::update::VERSION);
        return 0;
    }
    if args.health {
        let looked = config_of(&args, false).and_then(|(_, cfg)| health::check(&cfg.data_dir()));
        return match looked {
            Ok(said) => {
                println!("BoltTorrent server {said}");
                0
            }
            Err(e) => {
                eprintln!("BoltTorrent server: {e:#}");
                1
            }
        };
    }
    #[cfg(unix)]
    if let Some(mode) = args.umask {
        unix::set_umask(mode);
    }
    match serve(&args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("BoltTorrent server: {e:#}");
            1
        }
    }
}

/// The config.toml of this start and what is in it, `data_dir` always set. A first one is made
/// where there is none, with Air off, if this start may `make` it.
fn config_of(args: &ServerArgs, make: bool) -> anyhow::Result<(PathBuf, Config)> {
    let absolute = |p: &PathBuf| {
        std::path::absolute(p).with_context(|| format!("\"{}\" is not a folder", p.display()))
    };
    let given = args.data_dir.as_ref().map(absolute).transpose()?;
    let path = match &args.config {
        Some(file) => {
            ensure!(
                file.is_file(),
                "there is no {}. To start a server of its own, name a folder instead, \
                 --data-dir <folder>: its config.toml is made there",
                file.display()
            );
            absolute(file)?
        }
        None => given
            .clone()
            .unwrap_or_else(args::default_dir)
            .join("config.toml"),
    };
    let own = path.parent().context("config.toml has no folder")?.to_path_buf();
    if !path.exists() {
        ensure!(make, "there is no {}", path.display());
        Config::create_for_server(&path, &own)
            .map_err(|e| e.context(cannot_write(&own)))?;
    }
    let mut cfg = Config::load_or_create(&path)?;
    cfg.data_dir = Some(given.or(cfg.data_dir).unwrap_or(own));
    Ok((path, cfg))
}

/// Whose folder it is and who asks: with a folder of another user that is all there is to know.
fn cannot_write(folder: &Path) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        // SAFETY: only asks for two numbers.
        let (user, group) = unsafe { (libc::geteuid(), libc::getegid()) };
        let there = folder.ancestors().find_map(|p| Some((p, p.metadata().ok()?)));
        if let Some((at, meta)) = there
            && meta.uid() != user
        {
            return format!(
                "this server runs as user {user}:{group}, and {} belongs to {}:{}. Give the folder to \
                 that user (chown {user}:{group}), or start the server as its owner",
                at.display(),
                meta.uid(),
                meta.gid()
            );
        }
    }
    format!("{} cannot be written", folder.display())
}

/// How long a start waits for a BoltTorrent on the same folder that is closing just now.
const FOLDER_WAIT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });

fn serve(args: &ServerArgs) -> anyhow::Result<()> {
    let (config_path, cfg) = config_of(args, true)?;
    let data_dir = cfg.data_dir();
    bolttorrent_core::config::create_own(&data_dir).with_context(|| cannot_write(&data_dir))?;
    // A user of a service or a container has no home, or none to write into.
    #[cfg(unix)]
    crate::sys::run_dir_or(&data_dir);
    let logging = Logging::install(&crate::saved_log_level(&data_dir));
    logging.echo_to_stdout();
    // The e-mails, when it is the window's folder that is served.
    crate::set_notification_localizer(bolttorrent_lang::L);
    let saved = crate::state::saved_lang(&data_dir);
    bolttorrent_lang::set_lang(
        saved.and_then(|l| bolttorrent_lang::Lang::parse(&l)).unwrap_or(bolttorrent_lang::Lang::En),
    );

    // Both are held until the end. The first is where later launches of the app look for this
    // one, the second the lock every BoltTorrent takes before it opens the list.
    let taken = || {
        anyhow::anyhow!(
            "another BoltTorrent (a window or a server) already uses this data folder: {}",
            data_dir.display()
        )
    };
    let launches = LaunchServer::claim(&data_dir, FOLDER_WAIT)?.ok_or_else(taken)?;
    let _folder = crate::sys::take_folder(&data_dir, FOLDER_WAIT).ok_or_else(taken)?;
    tracing::info!(
        "BoltTorrent {} as a server, data folder: {}",
        crate::update::VERSION,
        data_dir.display()
    );
    if args.restore_list {
        restore_list(&data_dir)?;
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .thread_name("bolttorrent-server")
        .enable_all()
        .build()?;
    // From here on a stop is never a sudden end, also while the list is still being read.
    let (tx, mut rx) = unbounded_channel::<Stop>();
    rt.block_on(async { signals::listen(&tx) });

    let probe = Arc::new(air_probe(&cfg.interface));
    let handle = rt.handle().clone();
    // Nobody is there to ask: a damaged list stops the start and stays as it is.
    let engine = if args.offline {
        Engine::start_offline(cfg, probe, handle.clone())
    } else {
        Engine::start(cfg, probe, handle.clone())
    }
    .with_context(|| did_not_start(&data_dir))?;
    let services = Services::new(
        Arc::new(engine),
        handle,
        &config_path,
        logging,
        RunMode::Server,
    );
    let result = rt.block_on(async {
        let result = run(&services, args, &launches, &tx, &mut rx).await;
        // The list is saved and the sessions end, whatever went wrong before.
        stop(&services, *result.as_ref().unwrap_or(&Stop::Asked), args.stop_timeout, &mut rx).await;
        result.map(drop)
    });
    tracing::info!("BoltTorrent server stopped");
    // Blocking jobs (a check, a file listing) are not waited for once all is saved.
    rt.shutdown_timeout(Duration::from_secs(1));
    result
}

/// What to do about an engine that did not start: only a damaged list with a good copy can be
/// put right from here.
fn did_not_start(data_dir: &Path) -> String {
    match Recovery::inspect(data_dir) {
        Ok(Some(offer)) => format!(
            "the torrent list is damaged. Nothing was changed. seeds.json.bak in the same folder is \
             its last good copy ({}). Look at both, then start the server once with --restore-list \
             to go on with the copy; the damaged file is kept beside it",
            offer.summary()
        ),
        _ => format!(
            "the engine did not start, and nothing was changed in {}",
            data_dir.display()
        ),
    }
}

/// `--restore-list`: the last good copy in place of a damaged list. A good one stays as it is.
fn restore_list(data_dir: &Path) -> anyhow::Result<()> {
    match Recovery::inspect(data_dir).context("the list was not restored")? {
        Some(offer) => {
            let what = offer.summary();
            offer.restore().context("the list was not restored")?;
            tracing::warn!("The torrent list was restored from its copy: {what}");
        }
        None => tracing::info!(
            "--restore-list: there is nothing to restore, the list is readable or has no copy"
        ),
    }
    Ok(())
}

/// Everything between the engine's start and the stop. Returns why it stops.
async fn run(
    services: &Services,
    args: &ServerArgs,
    launches: &LaunchServer,
    tx: &UnboundedSender<Stop>,
    rx: &mut UnboundedReceiver<Stop>,
) -> anyhow::Result<Stop> {
    // There is no window to look at the list; the Web UI asks when it wants to know.
    services.state.engine.set_watched(false);
    say_how_air_is(services);
    let one_time = services.set_up_server(args).await?;
    warn_of_open_doors(services);
    #[cfg(target_os = "macos")]
    crate::mac::no_nap();

    let mut events = services.subscribe();
    services.start().await?;
    if !args.offline {
        crate::update::watch_as_a_server(&services.state);
    }
    let web = services.webui();
    match (&web.status.error, web.status.listening.is_empty()) {
        (Some(e), _) => {
            tracing::warn!("Web UI: not listening yet ({e}); it tries again every 15 s")
        }
        (None, false) => tracing::info!("Web UI: {}", web.url),
        (None, true) => tracing::warn!("Web UI: not listening"),
    }
    if web.plain_on_network && in_container() {
        tracing::info!(
            "Web UI: whoever reaches the port you publish gets the sign-in page, over plain HTTP. Fine at \
             home; from the internet only through a VPN or a reverse proxy with HTTPS"
        );
    } else if web.plain_on_network {
        tracing::warn!(
            "Web UI: it can be reached from the network without HTTPS, so its password and \
             cookies travel in plain text. Use HTTPS (its settings) or a reverse proxy"
        );
    }
    if let Some(password) = one_time {
        // On the console only: the log, its file and the Web UI's log page never hold it.
        tracing::info!("Web UI: a password for this run was printed on the console");
        say(&format!(
            "\n  The Web UI has no password yet, so here is one for this run:\n\n    \
             address    {}\n    user name  {}\n    password   {password}\n\n  \
             Sign in and set your own in the Web UI's settings, or start the server with\n  \
             {}. Until then every start makes a new one.\n",
            if in_container() {
                format!("http://<address of this computer>:{}/ (or the port you published)", web.settings.port)
            } else {
                web.url.clone()
            },
            web.settings.username,
            if in_container() { args::PASSWORD_FILE } else { "--webui-password-file" },
        ));
    }

    let listener = launches.listen(&services.state.rt, {
        let (services, tx) = (services.clone(), tx.clone());
        move |items| on_launch(&services, &tx, items)
    });
    // A folder shared from another system may take no sockets: the server does without.
    let listener = listener
        .inspect_err(|e| {
            tracing::warn!("`bolttorrent --do quit` will not find this server ({e:#}). Its other ways to stop work");
        })
        .ok();
    // The installer asks this very process (Windows: an event named by its id). On Linux the same
    // is a signal, and those are listened to already.
    #[cfg(not(target_os = "linux"))]
    {
        let asked = tx.clone();
        crate::quit::listen(move || {
            let _ = asked.send(Stop::Asked);
        });
    }

    let stop = loop {
        tokio::select! {
            stop = rx.recv() => break stop.unwrap_or(Stop::Asked),
            event = events.recv() => match event {
                Ok(ServiceEvent::ExitRequested) => {
                    // the call that asked gets its answer first
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    break Stop::Asked;
                }
                Ok(ServiceEvent::OpenItems(items)) => {
                    let services = services.clone();
                    // a magnet's file list can take minutes: the loop goes on
                    tokio::spawn(async move { add_items(&services, items).await });
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break Stop::Asked,
            },
        }
    };
    // A launch from now on waits for this one to end and then takes its place.
    if let Some(listener) = listener {
        listener.abort();
        let _ = listener.await;
    }
    Ok(stop)
}

/// How long a stop by the system may take. Windows waits some five seconds for a program, Docker ten and
/// systemd ninety, and after that it is killed: whoever gives it longer says so (`--stop-timeout`).
fn system_wait(asked: Option<Duration>) -> Duration {
    asked.unwrap_or(Duration::from_secs(if cfg!(windows) { 4 } else { 7 }))
}

/// The way out: the list is saved, the trackers are told, the sessions end.
async fn stop(
    services: &Services,
    why: Stop,
    limit: Option<Duration>,
    rx: &mut UnboundedReceiver<Stop>,
) {
    tracing::info!("BoltTorrent server is stopping ({why:?})");
    services.hold_new_moves();
    if why != Stop::System {
        if services.busy() {
            tracing::info!("Files are being moved: it stops when that is done");
        }
        let calm = async {
            services.state.webui.stop_listening().await;
            services.shutdown().await;
        };
        let hurry = async {
            while let Some(more) = rx.recv().await {
                if more != Stop::Asked {
                    return;
                }
            }
            std::future::pending().await
        };
        tokio::select! {
            () = calm => return,
            () = hurry => tracing::warn!("Asked again: stopping at once"),
        }
    }
    // The list goes first.
    services.shutdown_within(system_wait(limit)).await;
    let monitor = services.state.power.lock().take();
    if let Some(monitor) = monitor {
        let _ = tokio::time::timeout(Duration::from_millis(500), monitor.stop()).await;
    }
}

/// One line or more for the person at the console, not for the log.
fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
}

/// Set by the container image (`docker/Dockerfile`).
const CONTAINER: &str = "BOLTTORRENT_CONTAINER";

/// In our image, or in another container that says what it is: Docker's and podman's do.
pub(crate) fn in_container() -> bool {
    use std::sync::LazyLock;
    static INSIDE: LazyLock<bool> = LazyLock::new(|| {
        let marks = ["/.dockerenv", "/run/.containerenv"];
        std::env::var_os(CONTAINER).is_some()
            || cfg!(target_os = "linux") && marks.iter().any(|m| Path::new(m).exists())
    });
    *INSIDE
}

/// What Air is bound to. A container has a network of its own (`eth0`), and an adapter of Air's name
/// in there may be that one: Air's traffic would leave without any VPN. So in a container only a
/// tunnel will do, one of a VPN that runs in there or in a container it shares the network with; it
/// is looked at again every time Air asks, not only at the start.
fn air_probe(interface: &str) -> SystemProbe {
    #[cfg(target_os = "linux")]
    if in_container() {
        return SystemProbe::tunnels_only(interface);
    }
    SystemProbe::new(interface)
}

fn say_how_air_is(services: &Services) {
    let air = services.state.engine.air_adapter();
    let air = air.trim();
    if air.is_empty() {
        tracing::info!("Air (seeding through a VPN adapter) is off: no adapter is chosen for it");
        return;
    }
    // No window shows how Air is: the log says it, each time that changes.
    let mut snapshots = services.state.engine.subscribe();
    services.state.rt.spawn(async move {
        let mut said = String::new();
        loop {
            let now = match &snapshots.borrow_and_update().link {
                Link::Up { adapter, .. } => format!("goes through {} ({})", adapter.name, adapter.addresses()),
                Link::Waiting { reason } => format!("waits and sends nothing. {reason}"),
                Link::Starting { .. } => said.clone(),
            };
            if now != said {
                tracing::info!("Air {now}");
                said = now;
            }
            if snapshots.changed().await.is_err() {
                return;
            }
        }
    });
}

/// What a later launch of the app on this data folder hands over. There is no window to bring up:
/// the Web UI opens in the browser instead.
fn on_launch(services: &Services, tx: &UnboundedSender<Stop>, items: Vec<String>) {
    let url = services.webui().url;
    let bare = items.is_empty();
    let mut files = Vec::new();
    for item in items {
        if item == QUIT_ITEM {
            let _ = tx.send(Stop::Asked);
        } else if item.starts_with("bolttorrent:") {
            tracing::info!("BoltTorrent runs as a server: {item} needs a window. The Web UI: {url}");
        } else {
            files.push(item);
        }
    }
    if bare {
        tracing::info!("BoltTorrent was started again: it runs as a server, the Web UI is {url}");
        if !cfg!(test) {
            services.state.rt.spawn_blocking(move || {
                if let Err(e) = crate::sys::shell_open(Path::new(&url)) {
                    tracing::warn!("Could not open {url} in the browser: {e}");
                }
            });
        }
    }
    services.open_items(files);
}

/// Files and magnet links that a later launch handed over: added as a watch folder adds them,
/// to Intake, with the defaults of Settings (there is no dialog to ask).
async fn add_items(services: &Services, items: Vec<String>) {
    for item in items {
        let lower = item.to_ascii_lowercase();
        let source = if lower.starts_with("magnet:") {
            Source::Magnet(item)
        } else if lower.starts_with("http://") || lower.starts_with("https://") {
            Source::Url(item)
        } else {
            Source::File(PathBuf::from(item))
        };
        match services.add(services.default_request(source)).await {
            Ok(hash) => tracing::info!("Added {hash} from a launch"),
            Err(e) => tracing::warn!("Could not add what a launch handed over: {e:#}"),
        }
    }
}

/// What was chosen on purpose and still deserves a line in the log of a server.
fn warn_of_open_doors(services: &Services) {
    let web = services.state.webui.settings.lock().clone();
    if web.bypass_local_auth {
        tracing::warn!("Web UI: clients on this computer sign in without a password (its settings)");
    }
    if web.bypass_whitelist_enabled {
        tracing::warn!(
            "Web UI: clients in {} sign in without a password (its settings)",
            web.bypass_whitelist.replace('\n', ", ")
        );
    }
    if web.upnp {
        tracing::warn!("Web UI: its port is forwarded on the router with UPnP (its settings)");
    }
}

impl Services {
    /// What a file or a link is added with when there is no dialog: Intake, the download folder
    /// and the adding defaults of Settings.
    fn default_request(&self, source: Source) -> AddRequest {
        let snap = self.state.engine.snapshot();
        let settings = &snap.settings;
        AddRequest {
            source,
            kind: Kind::Intake,
            folder: PathBuf::from(self.state.settings.lock().download_dir.clone()),
            only_files: None,
            start_paused: settings.adding.start_paused,
            ratio_limit: settings.default_ratio_limit,
            opts: AddOptions::default(),
        }
    }
}
