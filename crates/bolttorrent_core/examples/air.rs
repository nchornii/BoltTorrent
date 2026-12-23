//! BoltTorrent's engine without a window, for `tools/linux/leak-test.sh`: Air seeding on a real
//! adapter, a peer that downloads from it, and a session that keeps to no adapter (the leak the
//! test has to notice).
//!
//!     air make  <dir>                      a file of 2 MB, one.torrent and two.torrent of it
//!     air seed  <dir> <adapter> [ipv6] [plain]   the engine as the program runs it, until <dir>/quit
//!                                          is there; plain: DHT and uTP off, as after the first start;
//!                                          <dir>/yes answers the question whose VPN it is
//!     air fetch <dir> <own address> <peer> tcp|utp   downloads one.torrent from it again and again
//!     air loose <dir>                      seeds one.torrent past every adapter
//!     air adapters                         what the system says about each adapter
//!
//! What happens is printed a line at a time.

use std::{
    io::Write as _,
    net::SocketAddr,
    num::NonZeroU32,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, bail};
use bolttorrent_core::{
    AddRequest, Config, Engine, Kind, Link, Source, SystemProbe, store::Store,
};
use librqbit::{
    AddTorrent, AddTorrentOptions, ConnectionOptions, CreateTorrentOptions, ListenerMode,
    ListenerOptions, Session, SessionOptions, create_torrent, limits::LimitsConfig,
    spawn_utils::BlockingSpawner,
};

const PORT: u16 = 51413;

fn say(line: impl std::fmt::Display) {
    println!("{line}");
    let _ = std::io::stdout().flush();
}

async fn make(dir: &Path) -> anyhow::Result<()> {
    let data: Vec<u8> = (0u32..1 << 19).flat_map(|i| i.wrapping_mul(0x9E37_79B9).to_le_bytes()).collect();
    for (name, trackers) in [
        (
            "one",
            vec![
                "http://tracker.test:6969/announce",
                "udp://udp.test:6970/announce",
                // This name has an IPv6 address only.
                "http://tracker6.test:6969/announce",
            ],
        ),
        ("two", vec!["http://tracker.test:6969/announce"]),
    ] {
        let file = dir.join(format!("{name}.bin"));
        std::fs::write(&file, &data)?;
        let options = CreateTorrentOptions {
            trackers: trackers.into_iter().map(str::to_owned).collect(),
            piece_length: Some(64 * 1024),
            ..Default::default()
        };
        let torrent = create_torrent(&file, options, &BlockingSpawner::new(2)).await?;
        std::fs::write(dir.join(format!("{name}.torrent")), torrent.as_bytes()?)?;
    }
    Ok(())
}

/// Opens a link to a .torrent every two seconds, also while the adapter is gone: it goes through the
/// adapter or not at all.
async fn open_links(engine: Engine, dir: PathBuf) {
    loop {
        let request = AddRequest {
            source: Source::Url("http://files.test:6969/two.torrent".to_owned()),
            kind: Kind::Air,
            folder: dir.clone(),
            only_files: None,
            start_paused: false,
            ratio_limit: None,
            opts: Default::default(),
        };
        let added = engine.add_request(request).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let result = match added {
            Ok(hash) => engine.remove(&hash, false).await.map(|_| ()),
            Err(e) => Err(e),
        };
        match result {
            Ok(()) => say("link opened"),
            Err(e) => say(format!("link refused: {e:#}")),
        }
    }
}

async fn seed(dir: &Path, adapter: &str, words: &[&str]) -> anyhow::Result<()> {
    let udp = !words.contains(&"plain");
    let cfg = Config {
        interface: adapter.to_owned(),
        listen_port: PORT,
        dns: vec!["203.0.113.53".parse().map_err(anyhow::Error::msg)?],
        ipv6: words.contains(&"ipv6"),
        dht: udp,
        utp: udp,
        data_dir: Some(dir.join("data")),
        ..Default::default()
    };
    std::fs::create_dir_all(cfg.data_dir())?;
    // Intake runs too, as in the program, and keeps quiet: whatever goes past the adapter is Air's.
    let mut store = Store::load(cfg.data_dir().join("seeds.json"))?;
    store.settings.intake_dht = false;
    store.settings.intake_lsd = false;
    store.settings.intake_upnp = false;
    store.save()?;
    let probe = std::sync::Arc::new(SystemProbe::new(adapter));
    let engine = Engine::start(cfg, probe, tokio::runtime::Handle::current())?;
    engine.add(dir.join("one.torrent"), dir).await.context("one.torrent")?;

    let links = tokio::spawn(open_links(engine.clone(), dir.to_owned()));
    let (mut before, mut past, mut asked) = (String::new(), None, None);
    while !dir.join("quit").exists() {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let snapshot = engine.snapshot();
        if let Some(question) = &snapshot.air_question {
            if asked.replace(question.clone()).as_ref() != Some(question) {
                say(format!("asks: was {}, now {}", question.was.says(), question.now.says()));
            }
            if std::fs::remove_file(dir.join("yes")).is_ok() {
                engine.allow_air_vpn(question.now.clone()).await?;
            }
        }
        if snapshot.link.is_up() && past != Some(snapshot.air_reach.answers_past) {
            past = Some(snapshot.air_reach.answers_past);
            say(format!("the system's own answers leave past the adapter: {}", snapshot.air_reach.answers_past));
        }
        let now = match &snapshot.link {
            Link::Up { adapter, listen } => format!(
                "up {} listening on {}",
                adapter.addresses(),
                listen.map(|l| l.to_string()).unwrap_or_default()
            ),
            Link::Waiting { reason } => format!("waiting: {reason}"),
            Link::Starting { reason } => format!("starting: {reason}"),
        };
        if now != before {
            say(&now);
            before = now;
        }
    }
    links.abort();
    engine.shutdown().await;
    say("stopped");
    Ok(())
}

async fn fetch(dir: &Path, own: SocketAddr, peer: SocketAddr, utp: bool) -> anyhow::Result<()> {
    let torrent = std::fs::read(dir.join("one.torrent"))?;
    for round in 0u32.. {
        let to = dir.join(format!("fetched-{}-{round}", if utp { "utp" } else { "tcp" }));
        let session = Session::new_with_opts(
            to.clone(),
            SessionOptions {
                dht: None,
                disable_trackers: true,
                disable_local_service_discovery: true,
                listen: Some(ListenerOptions {
                    mode: if utp { ListenerMode::UtpOnly } else { ListenerMode::TcpOnly },
                    listen_addr: own,
                    ipv4_only: true,
                    ..Default::default()
                }),
                connect: Some(ConnectionOptions { enable_tcp: !utp, ..Default::default() }),
                ratelimits: LimitsConfig {
                    download_bps: NonZeroU32::new(1024 * 1024),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .await?;
        let handle = session
            .add_torrent(
                AddTorrent::from_bytes(torrent.clone()),
                Some(AddTorrentOptions { initial_peers: Some(vec![peer]), ..Default::default() }),
            )
            .await?
            .into_handle()
            .context("no torrent")?;
        match tokio::time::timeout(Duration::from_secs(10), handle.wait_until_completed()).await {
            Ok(done) => {
                done?;
                say("fetched");
            }
            Err(_) => say("not fetched in 10 s"),
        }
        session.stop().await;
        let _ = std::fs::remove_dir_all(&to);
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    Ok(())
}

async fn loose(dir: &Path) -> anyhow::Result<()> {
    let session = Session::new_with_opts(
        dir.to_owned(),
        SessionOptions {
            disable_local_service_discovery: true,
            listen: Some(ListenerOptions {
                mode: ListenerMode::TcpAndUtp,
                listen_addr: SocketAddr::from(([0, 0, 0, 0], PORT)),
                ipv4_only: true,
                ..Default::default()
            }),
            ..Default::default()
        },
    )
    .await?;
    let torrent = AddTorrent::from_bytes(std::fs::read(dir.join("one.torrent"))?);
    let options = AddTorrentOptions { overwrite: true, ..Default::default() };
    session.add_torrent(torrent, Some(options)).await?;
    say("seeding past every adapter");
    std::future::pending().await
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Quiet unless RUST_LOG asks.
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let dir = |d: &str| PathBuf::from(d);
    match args[..] {
        ["make", d] => make(&dir(d)).await,
        ["seed", d, adapter, ref words @ ..] => seed(&dir(d), adapter, words).await,
        ["fetch", d, own, peer, how @ ("tcp" | "utp")] => {
            fetch(&dir(d), own.parse()?, peer.parse()?, how == "utp").await
        }
        ["loose", d] => loose(&dir(d)).await,
        ["adapters"] => {
            for a in librqbit::dualstack::list_adapters()? {
                let (up, own) = (if a.up { "up" } else { "down" }, if a.internal { " · internal" } else { "" });
                say(format!("{} · {} · {up}{own} · {:?} · DNS {:?}", a.name, a.description, a.all_addresses, a.dns()));
            }
            Ok(())
        }
        _ => bail!("see the head of examples/air.rs"),
    }
}
