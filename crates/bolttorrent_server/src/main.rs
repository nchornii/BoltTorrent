//! BoltTorrent for a server: the engine and its services without a window, used through the Web
//! UI. It is what the Docker image runs (`docker/`).
//!
//! Its settings are the app's own files in the data folder. The environment gives what a
//! container has to know from outside, and wins over the files at every start:
//!
//! - `WEBUI_PORT`, `WEBUI_USERNAME`, `WEBUI_PASSWORD`
//! - `TORRENTING_PORT`: the port for peers (6881 unless config.toml names one)
//! - `DOWNLOAD_DIR`: where downloads go until the settings name another folder
//! - `WINDOW_DIR`: the files of the app's window for browsers (`docker/window.sh` builds them);
//!   without them the Web UI is the small page

use std::{ffi::OsString, path::PathBuf, str::FromStr, sync::Arc, time::Duration};

use anyhow::Context as _;
use bolttorrent_api::{door::Door, hub::Hub};
use bolttorrent_core::{Config, Engine, SystemProbe};
use bolttorrent_services::{
    Logging, ServiceEvent, Services, saved_log_level, sys, update, update::UpdateMode,
    update_window_json,
};

const HELP: &str = "\
bolttorrent-server [--config <config.toml>]   run until SIGTERM or Ctrl+C
bolttorrent-server --health                   0 when the Web UI on WEBUI_PORT answers
bolttorrent-server --version";

/// The port for peers when neither the environment nor config.toml names one: a random one
/// could not be published from a container.
const PEER_PORT: u16 = 6881;

fn main() -> anyhow::Result<()> {
    let mut config = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--config") => {
                config = Some(PathBuf::from(args.next().context("--config needs a file")?));
            }
            Some("--health") => return health(),
            Some("--version") => {
                println!("{}", update::VERSION);
                return Ok(());
            }
            Some("--help" | "-h") => {
                println!("{HELP}");
                return Ok(());
            }
            _ => anyhow::bail!("unknown option {}\n{HELP}", arg.display()),
        }
    }
    let config = config.unwrap_or_else(|| Config::default_dir().join("config.toml"));
    let rt = tokio::runtime::Builder::new_multi_thread()
        .thread_name("bolttorrent-rt")
        .enable_all()
        .build()?;
    run(&rt, &config)
}

/// A variable that is set and not empty: compose files often pass empty ones on.
fn var(name: &str) -> anyhow::Result<Option<String>> {
    text_of(name, std::env::var_os(name))
}

fn text_of(name: &str, value: Option<OsString>) -> anyhow::Result<Option<String>> {
    value
        .filter(|v| !v.is_empty())
        .map(|v| v.into_string().map_err(|_| anyhow::anyhow!("{name} is not valid text")))
        .transpose()
}

fn port_of(name: &str, value: Option<String>) -> anyhow::Result<Option<u16>> {
    value
        .map(|v| {
            u16::from_str(v.trim())
                .ok()
                .filter(|p| *p > 0)
                .with_context(|| format!("{name} is not a port: {v}"))
        })
        .transpose()
}

fn run(rt: &tokio::runtime::Runtime, config: &std::path::Path) -> anyhow::Result<()> {
    let web_port = port_of("WEBUI_PORT", var("WEBUI_PORT")?)?;
    let peer_port = port_of("TORRENTING_PORT", var("TORRENTING_PORT")?)?;
    let (username, password) = (var("WEBUI_USERNAME")?, var("WEBUI_PASSWORD")?);

    let mut cfg = Config::load_or_create(config)?;
    if let Some(port) = peer_port {
        cfg.intake_listen_port = port;
    } else if cfg.intake_listen_port == 0 {
        cfg.intake_listen_port = PEER_PORT;
    }
    let data_dir = cfg.data_dir();
    anyhow::ensure!(
        sys::single_instance(&data_dir.to_string_lossy()),
        "Another BoltTorrent already uses {}, or the folder cannot be written",
        data_dir.display()
    );
    if let Some(dir) = var("DOWNLOAD_DIR")? {
        update_window_json(&data_dir.join("window.json"), |saved| {
            saved.entry("download_dir").or_insert(serde_json::Value::String(dir));
        })?;
    }

    let logging = Logging::install_printing(&saved_log_level(&data_dir));
    tracing::info!(
        "BoltTorrent {} (server), data folder: {}",
        update::VERSION,
        data_dir.display()
    );
    let peer_port = cfg.intake_listen_port;
    let probe = Arc::new(SystemProbe::new(cfg.interface.clone()));
    let engine = Arc::new(Engine::start(cfg, probe, rt.handle().clone())?);
    let services = Services::new(engine, rt.handle().clone(), config, logging, false);
    if let Some(files) = var("WINDOW_DIR")? {
        let hub = Hub::new(services.clone(), rt.handle().clone(), |_| String::new());
        match Door::open(hub, files.clone().into(), &data_dir)? {
            Some(door) => services.set_window_door(Arc::new(door)),
            None => tracing::warn!("WINDOW_DIR has no window in it: {files}"),
        }
    }
    let result = rt.block_on(serve(&services, peer_port, web_port, username, password));
    tracing::info!("Stopping: saving the list of torrents");
    rt.block_on(services.shutdown());
    tracing::info!("Stopped");
    result
}

async fn serve(
    services: &Services,
    peer_port: u16,
    web_port: Option<u16>,
    username: Option<String>,
    password: Option<String>,
) -> anyhow::Result<()> {
    // From the first moment on: a container may be stopped while it still starts.
    let mut stop = std::pin::pin!(stop_asked()?);
    let mut events = services.subscribe();
    // New versions come as a new image.
    services
        .edit_app_settings(|now| {
            let mut next = now.clone();
            next.behaviour.updates = UpdateMode::Off;
            Ok(next)
        })
        .await?;
    let opened = async {
        services.start().await?;
        services.open_webui(web_port, username, password).await
    };
    let made_up = tokio::select! {
        opened = opened => opened?,
        () = &mut stop => return Ok(()),
    };
    let settings = services.webui().settings;
    if let Some(p) = made_up {
        // Past the log: that one is kept, shown in the Web UI and may go to a file.
        println!(
            "\n  The Web UI has no password yet, so one was made up. It is shown only now:\n\
             \n    user name: {}\n    password:  {p}\n\
             \n  Change it in the Web UI's settings, or set WEBUI_PASSWORD.\n",
            settings.username
        );
    }
    tracing::info!("Ready: the Web UI is on port {}, peers on port {peer_port}", settings.port);
    loop {
        tokio::select! {
            () = &mut stop => return Ok(()),
            event = events.recv() => match event {
                Ok(ServiceEvent::ExitRequested) => return Ok(()),
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return Ok(()),
            },
        }
    }
}

/// Ends when the system or the user asks the program to stop.
#[cfg(unix)]
fn stop_asked() -> anyhow::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};
    let (mut term, mut int) = (
        signal(SignalKind::terminate())?,
        signal(SignalKind::interrupt())?,
    );
    Ok(async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
    })
}

#[cfg(not(unix))]
fn stop_asked() -> anyhow::Result<impl Future<Output = ()>> {
    Ok(async {
        let _ = tokio::signal::ctrl_c().await;
    })
}

/// For the image's HEALTHCHECK: the Web UI accepts connections.
fn health() -> anyhow::Result<()> {
    let port = port_of("WEBUI_PORT", var("WEBUI_PORT")?)?.unwrap_or(8080);
    std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(3))
        .with_context(|| format!("The Web UI does not answer on port {port}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_variables_count_as_not_set() {
        assert_eq!(text_of("X", None).unwrap(), None);
        assert_eq!(text_of("X", Some("".into())).unwrap(), None);
        assert_eq!(text_of("X", Some("a".into())).unwrap().as_deref(), Some("a"));
    }

    #[test]
    fn a_port_is_a_number_above_zero() {
        assert_eq!(port_of("X", None).unwrap(), None);
        assert_eq!(port_of("X", Some(" 8080 ".into())).unwrap(), Some(8080));
        for bad in ["0", "65536", "web"] {
            assert!(port_of("X", Some(bad.into())).is_err(), "{bad}");
        }
    }
}
