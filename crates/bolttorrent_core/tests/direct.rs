//! Issue #46: files from http(s) links, against a server that can cut a connection, forget how to
//! send a part of a file, change the file or refuse it.

mod common;

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use bolttorrent_core::{
    AddRequest, Engine, EventKind, Kind, PauseReason, SeedState, Source, TorrentRow,
    engine::NOT_A_TORRENT,
};
use common::*;
use parking_lot::Mutex;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    runtime::Handle,
};

/// How the server behaves now.
#[derive(Clone)]
struct Way {
    data: Arc<Vec<u8>>,
    /// Knows `Range`.
    ranges: bool,
    etag: &'static str,
    /// Drops the connection after so many bytes of an answer.
    cut: Option<usize>,
    /// Another status and nothing else.
    status: Option<&'static str>,
    /// Bytes a second, about.
    pace: Option<usize>,
    head: &'static str,
}

struct Server {
    base: String,
    way: Arc<Mutex<Way>>,
    /// The heads of the requests, small letters.
    asked: Arc<Mutex<Vec<String>>>,
}

impl Server {
    async fn start(data: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let way = Arc::new(Mutex::new(Way {
            data: Arc::new(data),
            ranges: true,
            etag: "\"one\"",
            cut: None,
            status: None,
            pace: None,
            head: "Content-Type: application/octet-stream\r\n",
        }));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (w, a) = (way.clone(), asked.clone());
        tokio::spawn(async move {
            while let Ok((conn, _)) = listener.accept().await {
                tokio::spawn(answer(conn, w.clone(), a.clone()));
            }
        });
        Self { base, way, asked }
    }

    fn set(&self, f: impl FnOnce(&mut Way)) {
        f(&mut self.way.lock());
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base)
    }

    /// The value of a header in the last request.
    fn last(&self, header: &str) -> Option<String> {
        let asked = self.asked.lock();
        let line = asked.last()?.lines().find(|l| l.starts_with(&format!("{header}: ")))?.to_owned();
        Some(line.split_once(": ")?.1.to_owned())
    }
}

async fn answer(mut conn: TcpStream, way: Arc<Mutex<Way>>, asked: Arc<Mutex<Vec<String>>>) {
    let (mut buf, mut chunk) = (Vec::new(), [0u8; 2048]);
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match conn.read(&mut chunk).await {
            Ok(n) if n > 0 => buf.extend_from_slice(&chunk[..n]),
            _ => return,
        }
    }
    let head = String::from_utf8_lossy(&buf).to_lowercase();
    asked.lock().push(head.clone());
    let w = way.lock().clone();
    if let Some(status) = w.status {
        let _ = conn.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await;
        return;
    }
    let value = |name: &str| {
        let line = head.lines().find(|l| l.starts_with(&format!("{name}: ")))?;
        Some(line.split_once(": ")?.1.trim().to_owned())
    };
    let from = value("range").and_then(|r| r.strip_prefix("bytes=")?.trim_end_matches('-').parse::<usize>().ok());
    let same = value("if-range").is_none_or(|v| v == w.etag);
    let (status, from, range) = match from {
        Some(from) if w.ranges && same && from < w.data.len() => {
            let all = w.data.len();
            ("206 Partial Content", from, format!("Content-Range: bytes {from}-{}/{all}\r\n", all - 1))
        }
        _ => ("200 OK", 0, String::new()),
    };
    let body = &w.data[from..];
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nETag: {}\r\n{}{range}Connection: close\r\n\r\n",
        body.len(),
        w.etag,
        w.head
    );
    if conn.write_all(head.as_bytes()).await.is_err() {
        return;
    }
    let body = &body[..w.cut.unwrap_or(body.len()).min(body.len())];
    match w.pace {
        None => {
            let _ = conn.write_all(body).await;
        }
        Some(pace) => {
            for part in body.chunks((pace / 20).max(1)) {
                if conn.write_all(part).await.is_err() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
    let _ = conn.shutdown().await;
}

async fn start(root: &Path) -> Engine {
    init_logs();
    let mut cfg = test_config(root);
    // Air stays away: the loopback adapter is free for downloads.
    cfg.interface = "Air test adapter".to_owned();
    let engine = Engine::start(cfg.clone(), FakeProbe::new(&cfg.interface, false), Handle::current()).unwrap();
    wait_until("Intake is up", 20, || engine.snapshot().intake_link.is_up()).await;
    engine
}

fn link(url: String, folder: &Path) -> AddRequest {
    AddRequest {
        source: Source::Url(url),
        kind: Kind::Intake,
        folder: folder.to_owned(),
        only_files: None,
        start_paused: false,
        ratio_limit: Some(2.0),
        opts: Default::default(),
    }
}

fn is(engine: &Engine, id: &str, f: impl Fn(&TorrentRow) -> bool) -> bool {
    engine.snapshot().torrents.iter().find(|t| t.info_hash == id).is_some_and(f)
}

async fn done(engine: &Engine, id: &str) {
    wait_until("it is here", 40, || is(engine, id, |t| t.finished)).await;
}

fn names(folder: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// From a link to the file: what the dialog is told, the row, the name, the journal; a .torrent
/// under a link stays a torrent, a page is neither, and rules and scripts get no files.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_link_to_a_file_brings_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let data = noise(1, 700_000);
    let server = Server::start(data.clone()).await;
    let engine = start(dir.path()).await;
    let folder = dir.path().join("in");
    let url = server.url("get/7?key=secret");
    server.set(|w| w.head = "Content-Type: application/zip\r\nContent-Disposition: attachment; filename=\"My file.zip\"\r\n");

    let look = engine.preview_any(Kind::Intake, Source::Url(url.clone()), None).await.unwrap();
    let direct = look.direct.expect("a file");
    assert_eq!((look.name.as_str(), look.total_bytes, look.already), ("My file.zip", 700_000, None));
    assert!(direct.size_known && direct.host == "127.0.0.1", "{direct:?}");
    let other = engine.preview_for(Kind::Intake, Source::Url(url.clone()), None).await.unwrap_err();
    assert!(format!("{other:#}").contains(NOT_A_TORRENT), "{other:#}");

    // A file of that name is there already: it stays as it is.
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("My file.zip"), b"mine").unwrap();
    let id = engine.add_any(link(url.clone(), &folder)).await.unwrap();
    done(&engine, &id).await;
    assert_eq!(std::fs::read(folder.join("My file (2).zip")).unwrap(), data);
    assert_eq!(std::fs::read(folder.join("My file.zip")).unwrap(), b"mine");
    assert_eq!(names(&folder).len(), 2, "nothing unfinished is left: {:?}", names(&folder));
    let row = row(&engine, &id);
    assert_eq!((row.state, row.kind, row.progress_bytes), (SeedState::Done, Kind::Intake, 700_000));
    assert!(row.direct.is_some_and(|d| d.resumes && d.retry.is_none()));
    assert_eq!(engine.magnet_link(&id).unwrap(), url, "the link it came from");
    let told = || -> Vec<EventKind> { engine.events().iter().filter(|e| e.info_hash.as_ref() == Some(&id)).map(|e| e.kind).collect() };
    // The file is there a moment before the journal says so.
    wait_until("the journal tells it", 20, || told().len() > 1).await;
    assert_eq!(told(), [EventKind::DownloadDone, EventKind::Added]);
    let said = engine.add_any(link(url.clone(), &folder)).await.unwrap_err();
    assert!(format!("{said:#}").contains("already in the list"), "{said:#}");
    wait_until("the day counts it", 5, || engine.daily().0.last().is_some_and(|(_, d)| d.down >= 700_000)).await;

    // A page is no file, and a .torrent is a torrent.
    server.set(|w| w.head = "Content-Type: text/html\r\n");
    let page = engine.preview_any(Kind::Intake, Source::Url(server.url("page")), None).await.unwrap_err();
    assert!(format!("{page:#}").contains(NOT_A_TORRENT), "{page:#}");
    let tracker = FakeTracker::start().await;
    let torrent = make_single(dir.path(), 1, &tracker).await;
    let bytes = std::fs::read(&torrent.torrent_file).unwrap();
    server.set(|w| w.data = Arc::new(bytes));
    let look = engine.preview_any(Kind::Intake, Source::Url(server.url("one")), None).await.unwrap();
    assert!(look.direct.is_none());
    let asked = server.asked.lock().len();
    engine.add_any(link(server.url("one"), &folder)).await.unwrap();
    assert_eq!(server.asked.lock().len(), asked, "a link that works once is asked once");
    engine.shutdown().await;
}

/// A connection that breaks is taken up where it was, and a server that cannot send the rest sends
/// all of it again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_broken_connection_goes_on_from_where_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let data = noise(2, 900_000);
    let server = Server::start(data.clone()).await;
    let engine = start(dir.path()).await;
    let folder = dir.path().join("in");
    server.set(|w| w.cut = Some(400_000));
    let id = engine.add_any(link(server.url("a.bin"), &folder)).await.unwrap();
    wait_until("it waits to ask again", 20, || {
        is(&engine, &id, |t| t.state == SeedState::Downloading && t.direct.as_ref().is_some_and(|d| d.retry.is_some()))
    })
    .await;
    assert_eq!(row(&engine, &id).progress_bytes, 400_000);
    assert_eq!(names(&folder), ["a.bin.!qB"]);
    server.set(|w| w.cut = None);
    done(&engine, &id).await;
    assert_eq!(server.last("range").as_deref(), Some("bytes=400000-"));
    assert_eq!(server.last("if-range").as_deref(), Some("\"one\""));
    assert_eq!(std::fs::read(folder.join("a.bin")).unwrap(), data);

    server.set(|w| (w.cut, w.ranges) = (Some(400_000), false));
    let id = engine.add_any(link(server.url("b.bin"), &folder)).await.unwrap();
    wait_until("it broke", 20, || is(&engine, &id, |t| t.direct.as_ref().is_some_and(|d| d.retry.is_some()))).await;
    assert!(!row(&engine, &id).direct.unwrap().resumes);
    server.set(|w| w.cut = None);
    done(&engine, &id).await;
    assert_eq!(std::fs::read(folder.join("b.bin")).unwrap(), data);
    engine.shutdown().await;
}

/// Taken off the list while it comes, and put back or removed for good: nothing starts it a second
/// time beside its own end. Two of them on one file cut a finished one short, and left a piece of a
/// deleted one behind.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_taken_off_the_list_is_not_started_beside_its_own_end() {
    let dir = tempfile::tempdir().unwrap();
    let data = noise(7, 1_500_000);
    let server = Server::start(data.clone()).await;
    let engine = start(dir.path()).await;
    engine.set_max_active(30).await.unwrap();
    let mut adding = engine.torrents_snapshot().settings.adding.clone();
    adding.remove_mode = bolttorrent_core::RemoveMode::Delete;
    engine.set_adding(adding).await.unwrap();
    let folder = dir.path().join("in");
    server.set(|w| w.pace = Some(500_000));
    let mut ids = Vec::new();
    for n in 0..16 {
        ids.push(engine.add_any(link(server.url(&format!("{n}.bin")), &folder)).await.unwrap());
    }
    wait_until("all come", 20, || ids.iter().all(|id| is(&engine, id, |t| t.progress_bytes > 50_000))).await;
    // Over more than a second, so that the engine's tick falls into some of them.
    let (back, gone) = ids.split_at(10);
    for id in back {
        assert_eq!(engine.remove_many(vec![id.clone()], false, true).await.unwrap().done.len(), 1);
        engine.bring_back(vec![id.clone()]).await.unwrap();
        tokio::time::sleep(Duration::from_millis(90)).await;
    }
    for id in gone {
        assert_eq!(engine.remove_many(vec![id.clone()], true, false).await.unwrap().done.len(), 1);
        tokio::time::sleep(Duration::from_millis(90)).await;
    }
    server.set(|w| w.pace = None);
    for id in back {
        done(&engine, id).await;
    }
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let mut want: Vec<String> = (0..10).map(|n| format!("{n}.bin")).collect();
    want.sort();
    assert_eq!(names(&folder), want);
    for name in want {
        let got = std::fs::read(folder.join(&name)).unwrap();
        assert!(got == data, "{name}: {} bytes of {}", got.len(), data.len());
    }
    engine.shutdown().await;
}

/// Paused, closed, started again: it goes on with what it has. When the file changed on the server
/// meanwhile, the new one comes whole and no half of the old is in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_goes_on_after_a_restart_and_never_mixes_two_files() {
    let dir = tempfile::tempdir().unwrap();
    let data = noise(3, 1_000_000);
    let server = Server::start(data.clone()).await;
    let engine = start(dir.path()).await;
    let folder = dir.path().join("in");
    server.set(|w| w.pace = Some(400_000));
    let a = engine.add_any(link(server.url("a.bin"), &folder)).await.unwrap();
    let b = engine.add_any(link(server.url("b.bin"), &folder)).await.unwrap();
    wait_until("both came a way", 20, || [&a, &b].iter().all(|id| is(&engine, id, |t| t.progress_bytes > 100_000))).await;
    engine.pause_all(None, true).await.unwrap();
    wait_until("both stand", 5, || {
        [&a, &b].iter().all(|id| is(&engine, id, |t| t.state == SeedState::Paused && t.pause_reason == Some(PauseReason::Manual)))
    })
    .await;
    engine.shutdown().await;

    let engine = start(dir.path()).await;
    let had = row(&engine, &a).progress_bytes;
    assert!(had > 100_000 && had < 1_000_000, "{had}");
    // What a power cut leaves after the saved bytes is not taken for the file.
    let part = folder.join("a.bin.!qB");
    let mut bytes = std::fs::read(&part).unwrap();
    bytes.extend([0; 5000]);
    std::fs::write(&part, bytes).unwrap();
    server.set(|w| w.pace = None);
    engine.set_paused(&a, false).await.unwrap();
    done(&engine, &a).await;
    assert_eq!(server.last("range"), Some(format!("bytes={had}-")));
    assert_eq!(std::fs::read(folder.join("a.bin")).unwrap(), data);

    let new = noise(4, 800_000);
    server.set(|w| (w.data, w.etag) = (Arc::new(new.clone()), "\"two\""));
    engine.pause_all(None, false).await.unwrap();
    done(&engine, &b).await;
    assert_eq!(std::fs::read(folder.join("b.bin")).unwrap(), new);
    engine.shutdown().await;
}

/// A refusal is said once and not asked again by itself; one place at a time is kept; what leaves
/// the list can come back, and with its files it leaves nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refusals_places_and_removal() {
    let dir = tempfile::tempdir().unwrap();
    let data = noise(5, 500_000);
    let server = Server::start(data.clone()).await;
    let engine = start(dir.path()).await;
    let folder = dir.path().join("in");
    let look = engine.preview_any(Kind::Intake, Source::Url(server.url("a.bin")), None).await;
    assert!(look.is_ok());
    server.set(|w| w.status = Some("404 Not Found"));
    let a = engine.add_any(link(server.url("a.bin"), &folder)).await.unwrap();
    wait_until("it is refused", 20, || is(&engine, &a, |t| t.state == SeedState::Error)).await;
    let asked = server.asked.lock().len();
    assert!(row(&engine, &a).error.unwrap().contains("404"));
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(server.asked.lock().len(), asked, "nobody asks again by itself");

    engine.set_max_active(1).await.unwrap();
    server.set(|w| (w.status, w.pace) = (None, Some(250_000)));
    engine.resume(vec![a.clone()]).await.unwrap();
    let b = engine.add_any(link(server.url("b.bin"), &folder)).await.unwrap();
    let c = engine.add_any(link(server.url("c.bin"), &folder)).await.unwrap();
    wait_until("one downloads, two wait", 10, || {
        is(&engine, &a, |t| t.state == SeedState::Downloading)
            && [&b, &c].iter().all(|id| is(&engine, id, |t| t.state == SeedState::Queued))
    })
    .await;
    engine.set_forced(&c, true).await.unwrap();
    wait_until("the forced one takes no place", 10, || is(&engine, &c, |t| t.state == SeedState::Downloading)).await;
    assert!(is(&engine, &b, |t| t.state == SeedState::Queued));
    // Out of the list and back, with what it has.
    wait_until("it has something", 10, || is(&engine, &c, |t| t.progress_bytes > 50_000)).await;
    let gone = engine.remove_many(vec![c.clone()], false, true).await.unwrap();
    assert_eq!(gone.done, std::slice::from_ref(&c));
    assert!(!engine.snapshot().torrents.iter().any(|t| t.info_hash == c));
    assert_eq!(engine.bring_back(vec![c.clone()]).await.unwrap().done, std::slice::from_ref(&c));
    assert!(row(&engine, &c).progress_bytes > 50_000);
    server.set(|w| w.pace = None);
    for id in [&a, &b, &c] {
        done(&engine, id).await;
    }
    assert_eq!(std::fs::read(folder.join("c.bin")).unwrap(), data);
    let mut adding = engine.snapshot().settings.adding.clone();
    adding.remove_mode = bolttorrent_core::RemoveMode::Delete;
    engine.set_adding(adding).await.unwrap();
    let gone = engine.remove_many(vec![a, b, c], true, true).await.unwrap();
    assert_eq!((gone.done.len(), gone.left.len(), names(&folder).len()), (3, 0, 0));
    engine.shutdown().await;
}

/// With an adapter chosen for downloads the file comes through it, and the download limit is
/// kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_goes_through_the_adapter_and_keeps_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let data = noise(6, 600_000);
    let server = Server::start(data.clone()).await;
    let engine = start(dir.path()).await;
    let folder = dir.path().join("in");
    engine.set_intake_adapter(Some(loopback_adapter_name())).await.unwrap();
    wait_until("Intake is bound", 20, || engine.snapshot().intake_link.is_up()).await;
    engine.set_limits(None, Some(200)).await.unwrap();
    let from = Instant::now();
    server.set(|w| w.cut = Some(300_000));
    let id = engine.add_any(link(server.url("a.bin"), &folder)).await.unwrap();
    wait_until("the first part came", 20, || is(&engine, &id, |t| t.direct.as_ref().is_some_and(|d| d.retry.is_some()))).await;
    server.set(|w| w.cut = None);
    done(&engine, &id).await;
    assert_eq!(std::fs::read(folder.join("a.bin")).unwrap(), data);
    assert_eq!(server.last("range").as_deref(), Some("bytes=300000-"));
    // 600 kB at 200 KiB/s, less the second the bucket holds, twice.
    assert!(from.elapsed() > Duration::from_secs(1), "{:?}", from.elapsed());

    // The adapter goes: nothing downloads around it.
    engine.set_paused(&id, true).await.unwrap();
    server.set(|w| w.pace = Some(100_000));
    let b = engine.add_any(link(server.url("b.bin"), &folder)).await.unwrap();
    wait_until("it downloads", 20, || is(&engine, &b, |t| t.progress_bytes > 0)).await;
    engine.set_intake_adapter(Some("Missing test adapter".to_owned())).await.ok();
    wait_until("it waits for the network", 20, || is(&engine, &b, |t| t.state == SeedState::WaitingNetwork)).await;
    let asked = server.asked.lock().len();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(server.asked.lock().len(), asked);
    engine.shutdown().await;
}

/// By hand, over the internet: `BT_LINK` downloads into `BT_FOLDER`, with a pause half way.
/// `cargo test -p bolttorrent-core --test direct -- --ignored a_real_link`
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "asks a server on the internet"]
async fn a_real_link() {
    let (url, folder) = (std::env::var("BT_LINK").unwrap(), std::env::var("BT_FOLDER").unwrap());
    let dir = tempfile::tempdir().unwrap();
    let engine = start(dir.path()).await;
    let look = engine.preview_any(Kind::Intake, Source::Url(url.clone()), None).await.unwrap();
    println!("{} {} {:?}", look.name, look.total_bytes, look.direct);
    let from = Instant::now();
    let id = engine.add_any(link(url, Path::new(&folder))).await.unwrap();
    let half = look.total_bytes / 2;
    wait_until("half of it", 120, || is(&engine, &id, |t| t.finished || t.progress_bytes > half)).await;
    if !row(&engine, &id).finished {
        engine.set_paused(&id, true).await.unwrap();
        tokio::time::sleep(Duration::from_secs(2)).await;
        println!("paused at {}, {:?}", row(&engine, &id).progress_bytes, row(&engine, &id).direct);
        engine.set_paused(&id, false).await.unwrap();
    }
    wait_until("the whole of it", 300, || is(&engine, &id, |t| t.finished || t.state == SeedState::Error)).await;
    println!("{:?} in {:?}: {:?}", row(&engine, &id).state, from.elapsed(), row(&engine, &id).error);
    engine.shutdown().await;
}
