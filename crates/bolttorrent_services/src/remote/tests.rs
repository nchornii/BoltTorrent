//! The remote client against servers on 127.0.0.1 only: BoltTorrent's own qBittorrent-compatible
//! Web UI over an engine without network (`webui::tests::start`), and a small made-up
//! qBittorrent for what differs in 4.x and 5.x. Nothing leaves the computer.

use std::{convert::Infallible, sync::Mutex as StdMutex, time::Duration};

use http_body_util::{BodyExt as _, Full};
use hyper::{Request, Response, body::Bytes, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use serde_json::json;

use super::{
    session::{STOP_START_API, api_level, cookies_of, short},
    *,
};
use crate::webui::tests::{PASS, make_torrent, start};

fn remote(dir: &Path) -> Remote {
    Remote::new(dir, Route::default())
}

fn login(url: &str, password: Option<&str>) -> RemoteEdit {
    RemoteEdit {
        url: url.to_owned(),
        username: "admin".to_owned(),
        secret: password.map(str::to_owned),
        ..Default::default()
    }
}

fn with_key(url: &str, key: &str) -> RemoteEdit {
    RemoteEdit {
        url: url.to_owned(),
        auth: RemoteAuth::Key,
        secret: Some(key.to_owned()),
        ..Default::default()
    }
}

#[test]
fn addresses_are_cleaned_and_credentials_refused() {
    let n = |s: &str| normalize_url(s).map(|u| u.to_string());
    assert_eq!(n("nas.local:8080").unwrap(), "http://nas.local:8080/");
    assert_eq!(n(" https://box.example ").unwrap(), "https://box.example/");
    assert_eq!(n("https://box.example/qbt").unwrap(), "https://box.example/qbt/");
    assert_eq!(
        n("https://box.example/qbt/index.html?x=1#y").unwrap(),
        "https://box.example/qbt/"
    );
    assert_eq!(n("http://10.0.0.2:8080/api/v2/").unwrap(), "http://10.0.0.2:8080/");
    assert_eq!(n("ftp://box.example"), Err(RemoteFault::BadUrl));
    assert_eq!(n(""), Err(RemoteFault::BadUrl));
    assert_eq!(n("https://"), Err(RemoteFault::BadUrl));
    assert_eq!(
        n("https://admin:secret@box.example"),
        Err(RemoteFault::CredentialsInUrl)
    );
    assert_eq!(n("https://admin@box.example"), Err(RemoteFault::CredentialsInUrl));
}

#[test]
fn plain_http_is_told_apart_at_home_and_on_the_internet() {
    for safe in [
        "https://box.example",
        "http://127.0.0.1:8080",
        "localhost:8080",
        "http://[::1]:8080",
        "http://[::ffff:127.0.0.1]",
        "not a url at all ::",
    ] {
        assert_eq!(remote_way(safe), RemoteWay::Safe, "{safe}");
    }
    for home in [
        "192.168.1.10:8080",
        "10.8.0.1",
        "http://172.16.5.5",
        "nas",
        "nas.local:8080",
        "nas.lan",
        "nas.home.arpa.",
        "http://[fd00::5]:8080",
        "http://[fe80::1]",
    ] {
        assert_eq!(remote_way(home), RemoteWay::PlainLocal, "{home}");
    }
    for far in ["box.example", "http://203.0.113.5:8080", "http://[2001:db8::1]", "172.32.0.1"] {
        assert_eq!(remote_way(far), RemoteWay::PlainInternet, "{far}");
    }
}

#[test]
fn states_versions_and_cookies() {
    assert_eq!(RemoteStatus::of("stoppedDL", 0.3), RemoteStatus::Stopped);
    assert_eq!(RemoteStatus::of("pausedDL", 0.3), RemoteStatus::Stopped);
    assert_eq!(RemoteStatus::of("pausedUP", 1.), RemoteStatus::Completed);
    assert_eq!(RemoteStatus::of("stalledUP", 1.), RemoteStatus::Seeding);
    assert_eq!(RemoteStatus::of("metaDL", 0.), RemoteStatus::Metadata);
    assert_eq!(RemoteStatus::of("missingFiles", 0.), RemoteStatus::Missing);
    assert_eq!(RemoteStatus::of("somethingNew", 1.), RemoteStatus::Seeding);
    assert!(RemoteStatus::Completed.stopped() && !RemoteStatus::Seeding.stopped());

    assert_eq!(api_level("2.11.2"), Some((2, 11)));
    assert_eq!(api_level("2.9"), Some((2, 9)));
    assert_eq!(api_level("v2"), None);
    assert!(api_level("2.9.3").unwrap() < STOP_START_API);
    assert!(api_level("2.16.2").unwrap() >= STOP_START_API);

    let mut h = reqwest::header::HeaderMap::new();
    h.append("set-cookie", "QBT_SID_8080=abc; HttpOnly; path=/".parse().unwrap());
    h.append("set-cookie", "other = x ; Secure".parse().unwrap());
    h.append("set-cookie", "=nameless".parse().unwrap());
    assert_eq!(
        cookies_of(&h),
        [("QBT_SID_8080".into(), "abc".into()), ("other".into(), "x".into())]
    );
}

#[test]
fn the_password_never_shows_in_debug_or_errors() {
    let l = login("https://box.example", Some("hunter2-secret"));
    assert!(!format!("{l:?}").contains("hunter2"));
    assert_eq!(format!("{:?}", Secret("hunter2".into())), "…");
    for f in [
        RemoteFault::WrongLogin,
        RemoteFault::Unreachable("refused".into()),
        RemoteFault::Refused(409, "Air".into()),
        RemoteFault::Refused(500, String::new()),
    ] {
        assert!(!f.to_string().is_empty());
    }
    assert_eq!(short("<html><body>oops</body></html>"), "");
    assert_eq!(short(" Torrent file is not valid. "), "Torrent file is not valid.");
}

#[tokio::test(flavor = "multi_thread")]
async fn against_bolttorrents_own_web_api() {
    let t = start(|s| s.session_timeout_secs = 2).await;
    let base = format!("http://127.0.0.1:{}", t.port);
    let dir = tempfile::tempdir().unwrap();
    let r = remote(dir.path());

    assert_eq!(
        r.connect(login(&base, Some("wrong")), None).await.unwrap_err(),
        RemoteFault::WrongLogin
    );
    assert_eq!(r.connect(login(&base, None), None).await.unwrap_err(), RemoteFault::NoSecret);
    assert!(r.connected().is_none() && r.servers().is_empty(), "nothing saved after a failure");
    assert_eq!(r.refresh("x").await.unwrap_err(), RemoteFault::NotConnected);

    let c = r.connect(login(&base, Some(PASS)), None).await.unwrap();
    assert_eq!(c.unsaved, None);
    let view = c.view;
    let id = view.server.id.clone();
    assert_eq!((view.version.as_str(), view.api.as_str()), ("v5.3.1", "2.16.2"));
    assert!(view.can.tags && view.torrents.is_empty());
    // the address and the user are kept, the password is not
    let saved = r.servers();
    assert_eq!((saved.len(), &saved[0]), (1, &view.server));
    assert_eq!(saved[0].url, format!("{base}/"));
    assert!(!saved[0].has_secret && !id.is_empty());
    assert_eq!(r.last().as_ref(), Some(&id));
    let file = std::fs::read_to_string(dir.path().join("remotes.json")).unwrap();
    assert!(!file.contains(PASS), "{file}");

    // a category, then a .torrent file of this computer into it, stopped, with tags
    r.server_act(
        &id,
        RemoteServerAct::NewCategory(RemoteCategory {
            name: "films".into(),
            save_path: String::new(),
        }),
    )
    .await
    .unwrap();
    let (bytes, hash) = make_torrent("remote-one.bin", &[7u8; 40_000], "http://127.0.0.1:1/announce");
    let torrent = dir.path().join("remote-one.torrent");
    std::fs::write(&torrent, &bytes).unwrap();
    let added = r
        .add(
            &id,
            RemoteAdd {
                files: vec![torrent.clone()],
                stopped: true,
                category: Some("films".into()),
                tags: vec!["one".into(), "two".into()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(added, RemoteAdded { added: 1, failed: 0 });
    let view = r.refresh(&id).await.unwrap();
    let find = |v: &RemoteView| v.torrents.iter().find(|x| x.hash == hash).cloned();
    let one = find(&view).expect("listed");
    assert_eq!(one.name, "remote-one.bin");
    assert!(one.status.stopped(), "{:?}", one.status);
    assert_eq!((one.size, one.category.as_str()), (40_000, "films"));
    assert_eq!(one.tags, ["one", "two"]);
    assert!(view.categories.iter().any(|c| c.name == "films"));

    // start, then stop again
    let all = || vec![hash.clone()];
    r.act(&id, all(), RemoteAct::Start).await.unwrap();
    let runs = find(&r.refresh(&id).await.unwrap()).unwrap();
    assert!(!runs.status.stopped() && runs.stop_reason != "user", "{runs:?}");
    r.act(&id, all(), RemoteAct::Stop).await.unwrap();
    let stands = find(&r.refresh(&id).await.unwrap()).unwrap();
    assert!(stands.status.stopped());
    assert_eq!(stands.stop_reason, "user", "BoltTorrent says what qBittorrent cannot (issue #39)");

    // limits, tags, category
    r.act(&id, all(), RemoteAct::Limits { down: 512_000, up: 102_400 }).await.unwrap();
    r.act(
        &id,
        all(),
        RemoteAct::Tags {
            add: vec!["three".into()],
            remove: vec!["one".into()],
        },
    )
    .await
    .unwrap();
    r.act(&id, all(), RemoteAct::Category(String::new())).await.unwrap();
    let one = find(&r.refresh(&id).await.unwrap()).unwrap();
    assert_eq!((one.down_limit, one.up_limit), (512_000, 102_400));
    assert_eq!(one.category, "");
    assert!(one.tags.contains(&"three".to_owned()) && !one.tags.contains(&"one".to_owned()));
    r.server_act(&id, RemoteServerAct::Limits { down: 2_048_000, up: 1_024_000 }).await.unwrap();
    let t2 = r.refresh(&id).await.unwrap().transfer;
    assert_eq!((t2.down_limit, t2.up_limit), (2_048_000, 1_024_000));
    // the alternative limits are set, not flipped: twice on is still on
    for on in [true, true, false] {
        r.server_act(&id, RemoteServerAct::AltLimits(on)).await.unwrap();
        assert_eq!(r.refresh(&id).await.unwrap().transfer.alt_limits, on);
    }

    // the details of each tab
    let RemoteDetails::General(p) = r.details(&id, &hash, RemoteTab::General).await.unwrap() else {
        panic!()
    };
    assert_eq!(p.total_size, 40_000);
    let RemoteDetails::Files(f) = r.details(&id, &hash, RemoteTab::Files).await.unwrap() else {
        panic!()
    };
    assert_eq!((f.len(), f[0].path.as_str(), f[0].size), (1, "remote-one.bin", 40_000));
    let RemoteDetails::Trackers(tr) = r.details(&id, &hash, RemoteTab::Trackers).await.unwrap() else {
        panic!()
    };
    assert!(tr.iter().any(|x| x.url == "http://127.0.0.1:1/announce" && x.tier.is_some()), "{tr:?}");
    let RemoteDetails::Peers(peers) = r.details(&id, &hash, RemoteTab::Peers).await.unwrap() else {
        panic!()
    };
    assert!(peers.is_empty());
    let nobody = "f".repeat(40);
    assert_eq!(
        r.details(&id, &nobody, RemoteTab::Files).await.unwrap_err(),
        RemoteFault::Gone
    );

    // a magnet link is taken (it waits for its metadata on the server)
    let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=remote-two";
    let added = r
        .add(
            &id,
            RemoteAdd {
                links: vec![magnet.into(), "  ".into()],
                stopped: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(added.added, 1);

    // not a .torrent file: refused here, before anything is sent
    let junk = dir.path().join("junk.torrent");
    std::fs::write(&junk, b"<html>").unwrap();
    let e = r
        .add(
            &id,
            RemoteAdd {
                files: vec![junk],
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e, RemoteFault::TorrentFile("junk.torrent".into()));
    assert_eq!(
        r.add(&id, RemoteAdd::default()).await.unwrap_err(),
        RemoteFault::NothingAdded
    );

    // the server forgets the session: signed in again on the next call
    tokio::time::sleep(Duration::from_millis(3_200)).await;
    assert!(r.refresh(&id).await.is_ok());

    // removed from the server (its files there stay)
    r.act(&id, all(), RemoteAct::Remove { files: false }).await.unwrap();
    let mut gone = false;
    for _ in 0..50 {
        if find(&r.refresh(&id).await.unwrap()).is_none() {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(gone, "still listed after delete");

    r.disconnect();
    assert_eq!(r.refresh(&id).await.unwrap_err(), RemoteFault::NotConnected);
    assert_eq!(r.servers().len(), 1, "the server stays saved");
    r.forget(&id).unwrap();
    assert!(r.servers().is_empty());
}

#[cfg(any(windows, target_os = "macos"))]
#[tokio::test(flavor = "multi_thread")]
async fn a_remembered_password_is_used_again() {
    let t = start(|_| {}).await;
    let base = format!("http://127.0.0.1:{}", t.port);
    let dir = tempfile::tempdir().unwrap();
    let r = remote(dir.path());
    let remember = |e: RemoteEdit| RemoteEdit { remember: true, ..e };
    let server = r
        .connect(remember(login(&base, Some(PASS))), None)
        .await
        .unwrap()
        .view
        .server;
    assert!(server.has_secret);
    r.disconnect();
    // after a start, an empty box: the remembered one
    let again = remote(dir.path());
    let server = again.connect((&server).into(), None).await.unwrap().view.server;
    assert_eq!(again.servers().len(), 1, "the same server, not another one");
    // another user on the same server gets no password of the first
    let other = RemoteEdit {
        username: "someone".into(),
        ..(&server).into()
    };
    assert_eq!(again.connect(other, None).await.unwrap_err(), RemoteFault::NoSecret);
    assert_eq!(again.connected().unwrap().id, server.id, "the open session stays");
    // a new name while it is open: the session goes on, under the new name
    again
        .save(RemoteEdit {
            name: "Box".into(),
            ..(&server).into()
        })
        .unwrap();
    assert_eq!(again.refresh(&server.id).await.unwrap().server.name, "Box");
    // «remember» off forgets it, and ticked again takes it from the session
    let off = again.save(RemoteEdit { remember: false, ..(&server).into() }).unwrap();
    assert!(!off.has_secret);
    let on = again.save(remember((&off).into())).unwrap();
    assert!(on.has_secret);
    assert!(remote(dir.path()).connect((&on).into(), None).await.is_ok());
    // another address ends the session
    again
        .save(RemoteEdit {
            url: "http://127.0.0.1:1".into(),
            ..(&on).into()
        })
        .unwrap();
    assert!(again.connected().is_none());
}

/// An HTTPS server with a certificate of its own, its fingerprint.
async fn own_https(dir: &Path, name: &str) -> (crate::webui::tests::T, String) {
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".into(), "127.0.0.1".into()])
        .unwrap();
    let (cert, key) = (dir.join(format!("{name}.pem")), dir.join(format!("{name}.key")));
    std::fs::write(&cert, ck.cert.pem()).unwrap();
    std::fs::write(&key, ck.key_pair.serialize_pem()).unwrap();
    let t = start(|s| {
        s.https = true;
        s.cert_path = cert.display().to_string();
        s.key_path = key.display().to_string();
    })
    .await;
    (t, cert::fingerprint(ck.cert.der()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_certificate_of_its_own_is_asked_about_and_only_that_one_taken() {
    let dir = tempfile::tempdir().unwrap();
    let (t, print) = own_https(dir.path(), "one").await;
    let r = remote(dir.path());
    let url = format!("https://localhost:{}", t.port);
    let e = r.connect(login(&url, Some(PASS)), None).await.unwrap_err();
    let RemoteFault::Certificate(c) = e else {
        panic!("{e:?}")
    };
    assert_eq!((c.fingerprint.as_str(), c.changed), (print.as_str(), false));
    assert_eq!(c.trouble, CertTrouble::Unknown);
    assert_eq!(c.names, ["localhost", "127.0.0.1"]);
    assert!(c.may_accept() && c.until > c.from);
    assert!(r.connected().is_none() && r.servers().is_empty());
    // agreeing to another one does not let this one in
    let other = "ab".repeat(32);
    let e = r.connect(login(&url, Some(PASS)), Some(other)).await.unwrap_err();
    assert!(matches!(e, RemoteFault::Certificate(_)), "{e:?}");
    // agreed: it works, and is remembered with the server
    let v = r.connect(login(&url, Some(PASS)), Some(print.clone())).await.unwrap().view;
    assert_eq!(v.server.pinned.as_ref(), Some(&print));
    assert!(r.refresh(&v.server.id).await.is_ok());
    let edit = RemoteEdit {
        secret: Some(PASS.into()),
        ..(&v.server).into()
    };
    let again = remote(dir.path());
    assert!(again.connect(edit.clone(), None).await.is_ok(), "not asked twice");

    // the server's certificate changes: asked again, and told that it changed
    let (t2, print2) = own_https(dir.path(), "two").await;
    assert_ne!(print, print2);
    let port = format!("https://localhost:{}", t2.port);
    // the same saved server, now at the other one's port, with the first one's certificate
    let c = profiles::check(login(&port, None)).unwrap();
    let (moved, _) = again.profiles.save(&c, None, Some(print)).unwrap();
    let e = again
        .connect(RemoteEdit { secret: Some(PASS.into()), ..(&moved).into() }, None)
        .await
        .unwrap_err();
    let RemoteFault::Certificate(c) = e else {
        panic!("{e:?}")
    };
    assert_eq!((c.fingerprint, c.changed), (print2, true));

    // plain HTTP to the HTTPS port is no qBittorrent
    let e = r
        .connect(login(&format!("http://127.0.0.1:{}", t.port), Some(PASS)), None)
        .await
        .unwrap_err();
    assert!(!matches!(e, RemoteFault::WrongLogin | RemoteFault::Certificate(_)), "{e:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_listens_or_nobody_answers() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let dir = tempfile::tempdir().unwrap();
    let e = remote(dir.path())
        .connect(login(&format!("http://127.0.0.1:{port}"), Some("x")), None)
        .await
        .unwrap_err();
    assert!(matches!(e, RemoteFault::Unreachable(_)), "{e:?}");
    assert!(e.passing() && !e.ends_session());
    // https to a server that speaks plain http
    let fake = Fake::start(Kind::V5).await;
    let e = remote(dir.path())
        .connect(login(&fake.base.replace("http://", "https://"), Some("right")), None)
        .await
        .unwrap_err();
    assert!(matches!(e, RemoteFault::Handshake(_)), "{e:?}");
}

/// Which qBittorrent is made up.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// 3.3: another WebAPI altogether.
    V3,
    /// 4.6: `pause` and `resume`, "Fails." with 200.
    V4,
    /// 5.3: `stop` and `start`, a wrong password is 401, an API key, counts after an add.
    V5,
    /// 5.x behind a name it does not answer to.
    Host,
    /// Something else with a web page.
    Page,
    /// A proxy that asks for a password of its own.
    Proxy,
}

#[derive(Default)]
struct State {
    calls: Vec<String>,
    /// The session is dropped before the next call.
    expire: bool,
    banned: bool,
    logins: u32,
    /// Every torrent call answers this.
    fail: Option<u16>,
    /// The next maindata takes this long.
    slow: Option<Duration>,
}

const COOKIE: &str = "QBT_SID_9999=s3ss";
const KEY: &str = "qbt_abcdefghijklmnopqrstuvwxyz01";

/// qBittorrent as far as the client cares.
struct Fake {
    base: String,
    state: Arc<StdMutex<State>>,
}

impl Fake {
    async fn start(kind: Kind) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(StdMutex::new(State::default()));
        let shared = state.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                let state = shared.clone();
                tokio::spawn(async move {
                    let service = service_fn(move |req: Request<hyper::body::Incoming>| {
                        let state = state.clone();
                        async move { Ok::<_, Infallible>(answer(kind, &state, req).await) }
                    });
                    let _ = http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                });
            }
        });
        Self {
            base: format!("http://127.0.0.1:{port}"),
            state,
        }
    }

    fn calls(&self) -> Vec<String> {
        self.state.lock().unwrap().calls.clone()
    }

    fn called(&self, call: &str) -> bool {
        self.calls().iter().any(|c| c == call)
    }
}

type Page = Response<Full<Bytes>>;

fn reply(status: u16, text: impl Into<Bytes>) -> Page {
    Response::builder()
        .status(status)
        .body(Full::new(text.into()))
        .unwrap()
}

async fn answer(kind: Kind, state: &StdMutex<State>, req: Request<hyper::body::Incoming>) -> Page {
    let path = req.uri().path().to_owned();
    let query = req.uri().query().unwrap_or("").to_owned();
    let header = |name: &str| {
        let v = req.headers().get(name).and_then(|c| c.to_str().ok());
        v.unwrap_or("").to_owned()
    };
    let (cookie, bearer) = (header("cookie"), header("authorization"));
    let gzip = header("accept-encoding").contains("gzip");
    let body = req.into_body().collect().await.unwrap().to_bytes();
    let body = String::from_utf8_lossy(&body).into_owned();
    let slow = {
        let mut s = state.lock().unwrap();
        s.calls.push(format!("{path}?{query} {body}"));
        if path.ends_with("sync/maindata") { s.slow.take() } else { None }
    };
    if let Some(slow) = slow {
        tokio::time::sleep(slow).await;
    }
    let mut s = state.lock().unwrap();
    match kind {
        Kind::V3 => {
            return match path.as_str() {
                "/version/api" => reply(200, "17"),
                "/version/qbittorrent" => reply(200, "v3.3.16"),
                _ => reply(404, "Not Found"),
            };
        }
        Kind::Host => return reply(401, "Unauthorized"),
        Kind::Page => return reply(200, "<!doctype html><html>a router</html>"),
        Kind::Proxy => {
            let mut r = reply(401, "<html>401</html>");
            r.headers_mut()
                .insert("www-authenticate", "Basic realm=\"x\"".parse().unwrap());
            return r;
        }
        Kind::V4 | Kind::V5 => {}
    }
    if let Some(rest) = path.strip_prefix("/moved/") {
        let mut r = reply(301, "");
        r.headers_mut().insert(
            "location",
            format!("https://elsewhere.example/box/{rest}?a=1").parse().unwrap(),
        );
        return r;
    }
    let new = kind == Kind::V5;
    // behind a reverse proxy at /qbt/ just as well
    let path = path.strip_prefix("/qbt").unwrap_or(&path);
    let Some(call) = path.strip_prefix("/api/v2/") else {
        return reply(404, "Not Found");
    };
    if s.banned {
        return reply(403, "Your IP address has been banned after too many failed authentication attempts.");
    }
    if call == "auth/login" {
        if body.contains("password=right") {
            s.logins += 1;
            s.expire = false;
            let mut r = reply(200, if new { "" } else { "Ok." });
            r.headers_mut()
                .insert("set-cookie", format!("{COOKIE}; HttpOnly; path=/").parse().unwrap());
            return r;
        }
        return if new { reply(401, "Unauthorized") } else { reply(200, "Fails.") };
    }
    let keyed = !bearer.is_empty();
    if keyed && (!new || bearer != format!("Bearer {KEY}")) {
        return reply(if new { 401 } else { 403 }, "");
    }
    if !keyed && (!cookie.contains(COOKIE) || s.expire) {
        return reply(403, "Forbidden");
    }
    if let (true, Some(status)) = (call.starts_with("torrents/"), s.fail) {
        return reply(status, "Not now");
    }
    match call {
        "app/version" => reply(200, if new { "v5.3.1" } else { "v4.6.7" }),
        "app/webapiVersion" => reply(200, if new { "2.17.0" } else { "2.9.3" }),
        "sync/maindata" if query == "rid=0" => {
            let text = json!({
                "rid": 5, "full_update": true,
                "torrents": {
                    "cc": {"name": "Gamma", "state": if new { "stoppedDL" } else { "pausedDL" }, "progress": 0.1},
                    "dd": {"name": "Delta", "state": "uploading", "progress": 1}
                },
                "server_state": {"up_info_speed": 7, "alltime_ul": 99}
            })
            .to_string();
            if !gzip {
                return reply(200, text);
            }
            use std::io::Write as _;
            let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            z.write_all(text.as_bytes()).unwrap();
            let mut r = reply(200, z.finish().unwrap());
            r.headers_mut().insert("content-encoding", "gzip".parse().unwrap());
            r
        }
        "sync/maindata" => reply(200, json!({"rid": 6, "torrents": {"dd": {"upspeed": 11}}}).to_string()),
        "torrents/pause" | "torrents/resume" if !new => reply(200, ""),
        "torrents/stop" | "torrents/start" if new => reply(200, ""),
        "torrents/setCategory" => reply(409, "Incorrect category name"),
        "torrents/setForceStart" | "torrents/recheck" | "torrents/reannounce" | "torrents/delete"
        | "torrents/topPrio" | "torrents/filePrio" => reply(200, ""),
        "torrents/add" if new => reply(
            200,
            json!({"success_count": 1, "pending_count": 1, "failure_count": 1, "added_torrent_ids": []})
                .to_string(),
        ),
        "torrents/add" => reply(200, "Fails."),
        "auth/logout" => reply(200, ""),
        _ => reply(404, "Not Found"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn qbittorrent_4_pauses_resumes_and_signs_in_again() {
    let fake = Fake::start(Kind::V4).await;
    let dir = tempfile::tempdir().unwrap();
    let r = remote(dir.path());
    assert_eq!(
        r.connect(login(&fake.base, Some("wrong")), None).await.unwrap_err(),
        RemoteFault::WrongLogin
    );
    // 4.x knows no API keys
    assert_eq!(
        r.connect(with_key(&fake.base, KEY), None).await.unwrap_err(),
        RemoteFault::WrongKey
    );
    let view = r.connect(login(&fake.base, Some("right")), None).await.unwrap().view;
    let id = view.server.id.clone();
    assert_eq!((view.version.as_str(), view.api.as_str()), ("v4.6.7", "2.9.3"));
    let named = |v: &RemoteView, n: &str| v.torrents.iter().find(|t| t.name == n).cloned().unwrap();
    assert_eq!(named(&view, "Gamma").status, RemoteStatus::Stopped);
    assert_eq!(view.transfer.all_time_up, Some(99));
    // the first maindata asked for everything
    assert!(fake.called("/api/v2/sync/maindata?rid=0 "));
    r.act(&id, vec!["cc".into(), "dd".into()], RemoteAct::Start).await.unwrap();
    r.act(&id, vec!["cc".into()], RemoteAct::Stop).await.unwrap();
    assert!(fake.called("/api/v2/torrents/resume? hashes=cc%7Cdd"), "{:?}", fake.calls());
    assert!(fake.called("/api/v2/torrents/pause? hashes=cc"));
    assert!(!fake.calls().iter().any(|c| c.contains("torrents/stop") || c.contains("torrents/start")));
    // an empty or an all-embracing list never goes out
    let before = fake.calls().len();
    r.act(&id, vec![], RemoteAct::Remove { files: true }).await.unwrap();
    r.act(&id, vec!["all".into()], RemoteAct::Remove { files: true }).await.unwrap();
    assert_eq!(fake.calls().len(), before);
    // the session expired: one more sign-in for all the calls that found out, and they go through
    fake.state.lock().unwrap().expire = true;
    let (a, b, c) = tokio::join!(
        r.refresh(&id),
        r.act(&id, vec!["cc".into()], RemoteAct::Stop),
        r.act(&id, vec!["dd".into()], RemoteAct::Stop),
    );
    let view = a.unwrap();
    b.unwrap();
    c.unwrap();
    assert_eq!((view.torrents.len(), named(&view, "Delta").up_speed), (2, 11));
    assert_eq!(fake.state.lock().unwrap().logins, 2);
    assert!(
        fake.called("/api/v2/sync/maindata?rid=5 "),
        "the next maindata asks only for what changed"
    );
    // "Fails." to an add
    let add = RemoteAdd {
        links: vec!["magnet:?xt=urn:btih:ff".into()],
        ..Default::default()
    };
    assert_eq!(r.add(&id, add).await.unwrap_err(), RemoteFault::NothingAdded);
    // the password went nowhere but the sign-in
    for c in fake.calls() {
        if !c.starts_with("/api/v2/auth/login") {
            assert!(!c.contains("right"), "{c}");
        }
    }
    // the password was changed on the server: said once, not tried again and again
    {
        let mut s = fake.state.lock().unwrap();
        s.expire = true;
        s.banned = true;
    }
    assert_eq!(r.refresh(&id).await.unwrap_err(), RemoteFault::Banned);
    let calls = fake.calls().len();
    assert_eq!(r.refresh(&id).await.unwrap_err(), RemoteFault::NotConnected);
    assert_eq!(fake.calls().len(), calls, "the session is over, nothing is asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn qbittorrent_5_stops_starts_and_takes_a_key() {
    let fake = Fake::start(Kind::V5).await;
    let dir = tempfile::tempdir().unwrap();
    let r = remote(dir.path());
    assert_eq!(
        r.connect(login(&fake.base, Some("wrong")), None).await.unwrap_err(),
        RemoteFault::WrongLogin
    );
    assert_eq!(
        r.connect(login(&fake.base, None), None).await.unwrap_err(),
        RemoteFault::NoSecret
    );
    assert_eq!(
        r.connect(with_key(&fake.base, "qbt_not_this_one"), None).await.unwrap_err(),
        RemoteFault::WrongKey
    );
    // a password; the server says nothing but 200. Under a path, as behind a reverse proxy.
    let under = format!("{}/qbt/", fake.base);
    let v = r.connect(login(&under, Some("right")), None).await.unwrap().view;
    assert_eq!(v.server.url, under);
    r.disconnect();
    // a key, pasted with a line's end; no sign-in at all
    let logins = fake.state.lock().unwrap().logins;
    let v = r.connect(with_key(&fake.base, &format!(" {KEY}\n")), None).await.unwrap().view;
    let id = v.server.id.clone();
    assert_eq!((v.server.auth, v.server.username.as_str()), (RemoteAuth::Key, ""));
    assert_eq!(fake.state.lock().unwrap().logins, logins);
    let hashes = || vec!["cc".to_owned(), "dd".to_owned()];
    r.act(&id, hashes(), RemoteAct::Start).await.unwrap();
    r.act(&id, hashes(), RemoteAct::Stop).await.unwrap();
    r.act(&id, hashes(), RemoteAct::Force(true)).await.unwrap();
    r.act(&id, hashes(), RemoteAct::Recheck).await.unwrap();
    r.act(&id, hashes(), RemoteAct::Reannounce).await.unwrap();
    r.act(&id, hashes(), RemoteAct::Queue(RemoteQueue::Top)).await.unwrap();
    r.act(&id, hashes(), RemoteAct::Remove { files: true }).await.unwrap();
    let act = RemoteAct::Files {
        files: vec![0, 3],
        priority: RemotePriority::Max,
    };
    r.act(&id, vec!["cc".into()], act).await.unwrap();
    for call in [
        "torrents/start? hashes=cc%7Cdd",
        "torrents/stop? hashes=cc%7Cdd",
        "torrents/setForceStart? hashes=cc%7Cdd&value=true",
        "torrents/recheck? hashes=cc%7Cdd",
        "torrents/reannounce? hashes=cc%7Cdd",
        "torrents/topPrio? hashes=cc%7Cdd",
        "torrents/delete? hashes=cc%7Cdd&deleteFiles=true",
        "torrents/filePrio? hash=cc&id=0%7C3&priority=7",
    ] {
        assert!(fake.called(&format!("/api/v2/{call}")), "{call}: {:?}", fake.calls());
    }
    // the server's own words of a refusal
    assert_eq!(
        r.act(&id, hashes(), RemoteAct::Category("x".into())).await.unwrap_err(),
        RemoteFault::Refused(409, "Incorrect category name".into())
    );
    assert_eq!(
        r.act(&id, hashes(), RemoteAct::Queue(RemoteQueue::Up)).await.unwrap_err(),
        RemoteFault::Unsupported
    );
    // how an add went, as 5.x counts it
    let add = RemoteAdd {
        links: vec!["magnet:?a".into(), "magnet:?b".into(), "https://c/d".into()],
        ..Default::default()
    };
    assert_eq!(r.add(&id, add).await.unwrap(), RemoteAdded { added: 2, failed: 1 });
    // a server in trouble: said, and the session goes on
    fake.state.lock().unwrap().fail = Some(503);
    let e = r.act(&id, hashes(), RemoteAct::Stop).await.unwrap_err();
    assert_eq!(e, RemoteFault::Refused(503, "Not now".into()));
    assert!(e.passing() && r.connected().is_some());
    // the key never shows in a call's address or body
    assert!(!fake.calls().iter().any(|c| c.contains(KEY)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_list_does_not_hold_an_action() {
    let fake = Fake::start(Kind::V5).await;
    let dir = tempfile::tempdir().unwrap();
    let r = Arc::new(remote(dir.path()));
    let id = r.connect(login(&fake.base, Some("right")), None).await.unwrap().view.server.id;
    fake.state.lock().unwrap().slow = Some(Duration::from_secs(3));
    let (slow, id2) = (r.clone(), id.clone());
    let refresh = tokio::spawn(async move { slow.refresh(&id2).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    r.act(&id, vec!["cc".into()], RemoteAct::Stop).await.unwrap();
    assert!(!refresh.is_finished(), "the action was answered while the list was on its way");
    // another server meanwhile: the late list of the first one is not shown
    r.disconnect();
    assert_eq!(refresh.await.unwrap().unwrap_err(), RemoteFault::NotConnected);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_a_usable_server_is_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let r = remote(dir.path());
    for (kind, fault) in [
        (Kind::V3, RemoteFault::TooOld("v3.3.16".into())),
        (Kind::Host, RemoteFault::HostRefused),
        (Kind::Page, RemoteFault::NotQbittorrent),
        (Kind::Proxy, RemoteFault::ProxyLogin),
    ] {
        let fake = Fake::start(kind).await;
        let e = r.connect(login(&fake.base, Some("right")), None).await.unwrap_err();
        assert_eq!(e, fault, "{kind:?}");
        // without a password too
        let e = r.connect(login(&fake.base, None), None).await.unwrap_err();
        assert_eq!(e, fault, "{kind:?} without a password");
    }
    let fake = Fake::start(Kind::V5).await;
    fake.state.lock().unwrap().banned = true;
    assert_eq!(
        r.connect(login(&fake.base, Some("right")), None).await.unwrap_err(),
        RemoteFault::Banned
    );
    assert!(r.servers().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_is_reported_and_not_followed() {
    let fake = Fake::start(Kind::V5).await;
    let dir = tempfile::tempdir().unwrap();
    let e = remote(dir.path())
        .connect(login(&format!("{}/moved/", fake.base), Some("right")), None)
        .await
        .unwrap_err();
    // the address itself, ready to be typed
    assert_eq!(e, RemoteFault::Redirected("https://elsewhere.example/box/".into()));
    assert_eq!(fake.calls().len(), 1, "one request, no second one elsewhere");
}

#[tokio::test(flavor = "multi_thread")]
async fn giving_up_while_connecting_leaves_nothing_open() {
    let fake = Fake::start(Kind::V5).await;
    fake.state.lock().unwrap().slow = Some(Duration::from_millis(800));
    let dir = tempfile::tempdir().unwrap();
    let r = Arc::new(remote(dir.path()));
    let (r2, e) = (r.clone(), login(&fake.base, Some("right")));
    let connecting = tokio::spawn(async move { r2.connect(e, None).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    r.disconnect();
    assert_eq!(connecting.await.unwrap().unwrap_err(), RemoteFault::NotConnected);
    assert!(r.connected().is_none() && r.servers().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn giving_up_a_second_server_keeps_the_first() {
    let (first, second) = (Fake::start(Kind::V5).await, Fake::start(Kind::V5).await);
    let dir = tempfile::tempdir().unwrap();
    let r = Arc::new(remote(dir.path()));
    let id = r.connect(login(&first.base, Some("right")), None).await.unwrap().view.server.id;
    second.state.lock().unwrap().slow = Some(Duration::from_millis(800));
    let (r2, e) = (r.clone(), login(&second.base, Some("right")));
    let connecting = tokio::spawn(async move { r2.connect(e, None).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    r.give_up();
    assert_eq!(connecting.await.unwrap().unwrap_err(), RemoteFault::NotConnected);
    assert_eq!(r.connected().map(|s| s.id), Some(id.clone()));
    assert_eq!(r.servers().len(), 1, "the one given up is not saved");
    assert!(r.refresh(&id).await.is_ok());
}

#[test]
fn a_fault_goes_through_anyhow_as_it_is() {
    let e: anyhow::Error = RemoteFault::Banned.into();
    assert_eq!(e.downcast_ref::<RemoteFault>(), Some(&RemoteFault::Banned));
}
