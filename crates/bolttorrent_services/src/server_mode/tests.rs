use std::{collections::HashMap, net::IpAddr, path::Path, time::Duration};

use super::{
    args::{self, Password, ServerArgs},
    setup::{Given, read_password_file, web_setup},
    *,
};
use crate::webui::{WebUiSettings, password};

fn with_env(args: &[&str], env: &[(&str, &str)]) -> Result<ServerArgs, String> {
    let env: HashMap<_, _> = env.iter().copied().collect();
    args::parse(
        std::iter::once("bolttorrent-server")
            .chain(args.iter().copied())
            .map(Into::into),
        |name| env.get(name).map(Into::into),
    )
}

fn p(args: &[&str]) -> Result<ServerArgs, String> {
    with_env(args, &[])
}

#[test]
fn the_command_line_never_carries_a_password() {
    let a = p(&[
        "--server",
        "--data-dir",
        "C:\\srv",
        "--webui-password-file",
        "C:\\secrets\\pw",
        "--webui-address",
        "*",
        "--webui-port",
        "8081",
        "--offline",
    ])
    .unwrap();
    assert_eq!(a.data_dir, Some("C:\\srv".into()));
    assert!(a.password == Some(Password::File("C:\\secrets\\pw".into())));
    assert_eq!(a.address.as_deref(), Some("*"));
    assert_eq!(a.port, Some(8081));
    assert!(a.offline && !a.help && !a.restore_list);
    for typed in ["--webui-password", "--password", "--webui-password=s3cret-pass"] {
        let e = p(&[typed, "s3cret-pass"]).err().unwrap();
        assert!(e.contains("never from the command line") && !e.contains("s3cret-pass"), "{e}");
    }
    assert!(p(&["--webui-port", "80"]).is_err());
    assert!(p(&["--webui-port"]).is_err());
    assert!(p(&["magnet:?xt=urn:btih:00"]).is_err(), "links go through the Web UI");
    assert!(p(&["--demo"]).is_err());
    assert!(p(&["--help"]).unwrap().help);
    assert!(p(&["--version"]).unwrap().version);
}

#[test]
fn a_container_is_set_up_by_its_environment() {
    let env = [
        (args::DATA_DIR, "C:\\data"),
        (args::DOWNLOAD_DIR, "C:\\downloads"),
        (args::PASSWORD, "s3cret-pass"),
        (args::USERNAME, "me"),
        (args::ADDRESS, "*"),
        (args::PORT, "9090"),
    ];
    let a = with_env(&[], &env).unwrap();
    assert_eq!(a.data_dir, Some("C:\\data".into()));
    assert_eq!(a.download_dir, Some("C:\\downloads".into()));
    assert!(a.password == Some(Password::Given("s3cret-pass".into())));
    assert_eq!((a.username.as_deref(), a.address.as_deref()), (Some("me"), Some("*")));
    assert_eq!(a.port, Some(9090));
    // the command line wins
    let a = with_env(&["--data-dir", "D:\\bt", "--webui-password-file", "pw"], &env).unwrap();
    assert_eq!(a.data_dir, Some("D:\\bt".into()));
    assert!(a.password == Some(Password::File("pw".into())));
    // `${NAME:-}` of a compose file is an empty variable
    let a = with_env(&[], &[(args::PASSWORD, ""), (args::PORT, ""), (args::DATA_DIR, "")]).unwrap();
    assert!(a == ServerArgs::default());
    assert!(with_env(&[], &[(args::PORT, "http")]).is_err());
    let both = [(args::PASSWORD, "s3cret-pass"), (args::PASSWORD_FILE, "pw")];
    assert!(with_env(&[], &both).is_err(), "which one is meant?");
}

#[test]
fn the_help_names_both_folders() {
    let help = args::help();
    assert!(help.contains(&args::default_dir().display().to_string()));
    assert!(help.contains(&Config::default_dir().display().to_string()));
    assert_ne!(args::default_dir(), Config::default_dir(), "never the window's by default");
    assert!(!help.contains('{'), "{help}");
}

#[test]
fn the_folder_is_the_one_that_was_named() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    let text = |p: &Path| p.display().to_string();

    // a new folder gets a config.toml with Air off
    let (file, cfg) = config_of(&p(&["--data-dir", &text(&at("new"))]).unwrap(), true).unwrap();
    assert_eq!((file, cfg.data_dir()), (at("new").join("config.toml"), at("new")));
    assert_eq!(cfg.interface, "");
    // the same by that file
    let by_file = p(&["--config", &text(&at("new").join("config.toml"))]).unwrap();
    assert_eq!(config_of(&by_file, true).unwrap().1.data_dir(), at("new"));
    // a file that names no folder means its own one, not the window's
    std::fs::write(at("mine.toml"), "interface = \"wg0\"\n").unwrap();
    let mine = p(&["--config", &text(&at("mine.toml"))]).unwrap();
    let (_, cfg) = config_of(&mine, true).unwrap();
    assert_eq!((cfg.interface.as_str(), cfg.data_dir().as_path()), ("wg0", dir.path()));
    // the option wins over the file
    std::fs::write(at("far.toml"), "data_dir = \"elsewhere\"\n").unwrap();
    let far = ["--config", &text(&at("far.toml")), "--data-dir", &text(&at("here"))];
    assert_eq!(config_of(&p(&far).unwrap(), true).unwrap().1.data_dir(), at("here"));
    // a mistyped file is not made anew
    let e = config_of(&p(&["--config", &text(&at("none.toml"))]).unwrap(), true).unwrap_err();
    assert!(e.to_string().contains("--data-dir"), "{e}");
    assert!(!at("none.toml").exists());
}

#[test]
fn a_password_file_gives_one_line() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("pw");
    let read = |bytes: &[u8]| {
        std::fs::write(&f, bytes).unwrap();
        read_password_file(&f)
    };
    assert_eq!(read("\u{feff}s3cret-pass\r\n".as_bytes()).unwrap(), "s3cret-pass");
    assert_eq!(read(b"s3cret pass with spaces \n").unwrap(), "s3cret pass with spaces ");
    let utf16: Vec<u8> = "\u{feff}пароль-1\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(read(&utf16).unwrap(), "пароль-1", "as PowerShell's > writes it");
    assert!(read(b"short\n").is_err(), "qBittorrent's six characters");
    assert!(read(b"").is_err());
    assert!(read(b"first-line\nsecond-line\n").is_err());
    assert!(read(&[b'x'; 5000]).is_err());
    assert!(read_password_file(&dir.path().join("none")).is_err());
    assert!(read_password_file(dir.path()).is_err());
}

fn set(cur: &WebUiSettings, args: &[&str], pw: Option<&str>, given: &mut Given) -> WebUiSettings {
    let web = web_setup(cur, &p(args).unwrap(), pw, given, &[]).unwrap();
    assert!(web.one_time.is_none(), "there is a password");
    web.settings
}

#[test]
fn the_server_publishes_nothing_until_asked() {
    let off = WebUiSettings::default();
    assert_eq!(off.address, "*", "what the window offers");
    let given = &mut Given::default();
    // switched on by the server: loopback only
    let on = set(&off, &[], Some("s3cret-pass"), given);
    assert!(on.enabled && on.address == "127.0.0.1" && on.port == 8080);
    assert!(password::verify("s3cret-pass", &on.password_hash));
    assert!(!on.upnp && !on.bypass_local_auth && on.csrf && on.host_validation);
    // what the user chose in the window stays
    let lan = WebUiSettings {
        address: "192.168.1.10".into(),
        ..on.clone()
    };
    assert_eq!(set(&lan, &[], None, given).address, "192.168.1.10");
    // the network only when asked
    let all = ["--webui-address", "0.0.0.0", "--webui-port", "9090", "--webui-username", "seeder"];
    let n = set(&on, &all, None, given);
    assert_eq!((n.address.as_str(), n.port, n.username.as_str()), ("*", 9090, "seeder"));
    let checks = p(&["--offline", "--webui-address", "*"]).unwrap();
    assert!(web_setup(&on, &checks, None, &mut Given::default(), &[]).is_err());
    let bad = p(&["--webui-address", "nas.local"]).unwrap();
    assert!(web_setup(&on, &bad, None, &mut Given::default(), &[]).is_err());
}

/// The options stay in a compose file or a task for good: they must not undo, at every start,
/// what was changed in the Web UI since.
#[test]
fn an_option_acts_when_it_is_new_or_another() {
    let given = &mut Given::default();
    let options = ["--webui-port", "9090", "--webui-address", "*"];
    let first = set(&WebUiSettings::default(), &options, Some("s3cret-pass"), given);
    assert_eq!((first.port, first.address.as_str()), (9090, "*"));
    // the same start again keeps even the hash, and with it nothing is written
    assert_eq!(set(&first, &options, Some("s3cret-pass"), given), first);
    // changed in the Web UI: it stays
    let changed = WebUiSettings {
        port: 9191,
        password_hash: password::hash("my-own-pass"),
        ..first.clone()
    };
    assert_eq!(set(&changed, &options, Some("s3cret-pass"), given), changed);
    // another option, or another password in the file: that one is meant
    let next = set(&changed, &["--webui-port", "9292"], Some("newer-pass"), given);
    assert_eq!((next.port, next.address.as_str()), (9292, "*"));
    assert!(password::verify("newer-pass", &next.password_hash));
    // `webui.json` was lost: all of them count again
    let anew = set(&WebUiSettings::default(), &["--webui-port", "9292"], Some("newer-pass"), given);
    assert_eq!((anew.port, anew.address.as_str()), (9292, "127.0.0.1"));
    assert!(password::verify("newer-pass", &anew.password_hash));
}

#[test]
fn without_a_password_one_is_made_for_the_run() {
    let make = || {
        web_setup(&WebUiSettings::default(), &ServerArgs::default(), None, &mut Given::default(), &[])
            .unwrap()
    };
    let (a, b) = (make(), make());
    let (one, other) = (a.one_time.unwrap(), b.one_time.unwrap());
    assert_ne!(one, other);
    assert!(one.len() == 19 && one.split('-').all(|g| g.len() == 4), "{one}");
    assert!(password::verify(&one, &a.settings.password_hash));
    assert_eq!(a.settings.address, "127.0.0.1");

    // and it never gets into webui.json, whatever else is saved in this run
    let dir = tempfile::tempdir().unwrap();
    let web = crate::webui::WebUi::load(dir.path());
    let hash = a.settings.password_hash.clone();
    web.keep_for_this_run(&hash);
    web.store_settings(a.settings.clone()).unwrap();
    assert!(password::verify(&one, &web.settings.lock().password_hash), "it signs in now");
    let text = std::fs::read_to_string(dir.path().join("webui.json")).unwrap();
    assert!(text.contains("\"enabled\": true") && !text.contains(&hash), "{text}");
    let mut own = a.settings;
    own.password_hash = password::hash("my-own-pass");
    web.store_settings(own).unwrap();
    let saved = crate::webui::WebUi::load(dir.path());
    assert!(password::verify("my-own-pass", &saved.settings.lock().password_hash));
}

#[test]
fn never_on_airs_address() {
    let on = set(&WebUiSettings::default(), &[], Some("s3cret-pass"), &mut Given::default());
    let air: Vec<IpAddr> = vec!["10.8.0.2".parse().unwrap()];
    let there = p(&["--webui-address", "10.8.0.2"]).unwrap();
    let e = web_setup(&on, &there, None, &mut Given::default(), &air).err().unwrap();
    assert!(format!("{e:#}").contains("Air"));
    // every address is allowed: the listener turns away what comes in on Air
    let all = p(&["--webui-address", "*"]).unwrap();
    assert!(web_setup(&on, &all, None, &mut Given::default(), &air).is_ok());
}

#[test]
fn what_stands_in_a_compose_file_reaches_the_server() {
    let env = [
        (args::PROXY, "172.16.0.0/12, 10.0.0.5"),
        (args::PEER_PORT, "51413"),
        (args::STOP_TIMEOUT, "50"),
    ];
    let a = with_env(&[], &env).unwrap();
    assert_eq!((a.peer_port, a.stop_timeout), (Some(51413), Some(Duration::from_secs(50))));
    let web = web_setup(&WebUiSettings::default(), &a, Some("s3cret-pass"), &mut Given::default(), &[]).unwrap();
    assert!(web.settings.reverse_proxy, "{:?}", web.settings.trusted_proxies);
    assert!(crate::webui::auth::in_list(&web.settings.trusted_proxies, "172.18.0.3".parse().unwrap()));
    let wrong = with_env(&[], &[(args::PROXY, "traefik")]).unwrap();
    assert!(web_setup(&WebUiSettings::default(), &wrong, None, &mut Given::default(), &[]).is_err(), "not a name");
    assert!(with_env(&[], &[(args::STOP_TIMEOUT, "0")]).is_err());
    assert!(with_env(&[], &[(args::PEER_PORT, "80")]).is_err());
    let mask = |v| with_env(&[], &[(args::UMASK, v)]).map(|a| a.umask);
    if cfg!(unix) {
        assert_eq!((mask("002"), mask("0022"), mask("77")), (Ok(Some(0o002)), Ok(Some(0o022)), Ok(Some(0o077))));
    }
    assert!(mask("rw").is_err() && mask("1777").is_err() && mask("9").is_err());
    assert!(system_wait(None) < Duration::from_secs(10), "Docker ends it after ten");
}

/// What `--help` of each system says is what that system takes.
#[test]
fn the_help_has_every_variable() {
    let help = args::help();
    for name in [
        args::DATA_DIR, args::DOWNLOAD_DIR, args::PASSWORD_FILE, args::PASSWORD, args::USERNAME, args::ADDRESS,
        args::PORT, args::PROXY, args::PEER_PORT, args::STOP_TIMEOUT,
    ] {
        assert!(help.contains(name), "{name}");
    }
    assert_eq!(help.contains(args::UMASK), cfg!(unix));
    assert_eq!(help.contains("\n  --umask"), cfg!(unix), "{help}");
}

#[test]
fn the_health_check_asks_the_server_that_is_there() {
    use std::io::{Read as _, Write as _};
    let dir = tempfile::tempdir().unwrap();
    let said = |r: anyhow::Result<String>| r.map_err(|e| format!("{e:#}"));
    assert!(said(health::check(dir.path())).unwrap_err().contains("no server has run"));
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = door.local_addr().unwrap().port();
    let settings = |https: bool| {
        let s = WebUiSettings { enabled: true, address: "*".into(), port, https, ..Default::default() };
        let json = serde_json::json!({ "settings": s, "tags": [] });
        std::fs::write(dir.path().join("webui.json"), json.to_string()).unwrap();
    };
    settings(false);
    let answer = |text: &'static str| {
        let door = door.try_clone().unwrap();
        std::thread::spawn(move || {
            let (mut c, _) = door.accept().unwrap();
            // The whole question, which comes in pieces: what is left unread when the door closes takes the answer with it.
            let (mut asked, mut piece) = (Vec::new(), [0; 512]);
            while !asked.ends_with(b"\r\n\r\n") {
                match c.read(&mut piece) {
                    Ok(n) if n > 0 => asked.extend_from_slice(&piece[..n]),
                    _ => break,
                }
            }
            c.write_all(text.as_bytes()).unwrap();
        })
    };
    for (text, good) in [
        ("HTTP/1.1 403 Forbidden\r\n\r\n", true),
        ("HTTP/1.1 500 Internal Server Error\r\n\r\n", false),
        ("SSH-2.0-OpenSSH_9.6\r\n", false),
    ] {
        let one = answer(text);
        assert_eq!(health::check(dir.path()).is_ok(), good, "{text}");
        one.join().unwrap();
    }
    settings(true);
    assert!(health::check(dir.path()).unwrap().contains("HTTPS"));
    drop(door);
    // Kept without listening on it: a port that is free goes to the next test that asks for one.
    let shut = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
    let _ = shut.bind(&std::net::SocketAddr::from(([127, 0, 0, 1], port)).into());
    let refused = || said(health::check(dir.path())).is_err_and(|e| e.contains("nothing listens"));
    // Windows may close the door a moment after it was dropped.
    assert!((0..20).any(|_| refused() || { std::thread::sleep(std::time::Duration::from_millis(250)); false }));
    drop(shut);
    let missing = p(&["--health", "--data-dir", &dir.path().join("none").display().to_string()]).unwrap();
    assert!(config_of(&missing, false).is_err() && !dir.path().join("none").exists(), "it makes nothing");
}

/// The one mistake everybody makes with a mounted folder: the answer is in the message.
#[cfg(unix)]
#[test]
fn a_folder_of_another_user_is_named_with_both() {
    let text = cannot_write(Path::new("/proc/1/not/there"));
    // SAFETY: only asks for a number.
    let me = unsafe { libc::geteuid() };
    if me != 0 {
        assert!(text.contains(&format!("runs as user {me}:")) && text.contains("chown"), "{text}");
    }
    let own = tempfile::tempdir().unwrap();
    assert!(cannot_write(&own.path().join("x")).contains("cannot be written"));
}

/// A server on a folder of its own in this process, off the network.
struct Server {
    dir: tempfile::TempDir,
    port: u16,
    options: Vec<String>,
}

impl Server {
    fn new(options: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pw.txt"), "server-pass-1\n").unwrap();
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        let at = |name: &str| dir.path().join(name).display().to_string();
        let mut all = vec!["--data-dir".to_owned(), at("data"), "--offline".to_owned()];
        all.extend(["--webui-password-file".to_owned(), at("pw.txt")]);
        all.extend(["--webui-port".to_owned(), port.to_string()]);
        all.extend(["--download-dir".to_owned(), at("downloads")]);
        all.extend(options.iter().map(ToString::to_string));
        Self {
            dir,
            port,
            options: all,
        }
    }

    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    fn args(&self) -> ServerArgs {
        p(&self.options.iter().map(String::as_str).collect::<Vec<_>>()).unwrap()
    }

    fn start(&self) -> std::thread::JoinHandle<anyhow::Result<()>> {
        let args = self.args();
        std::thread::spawn(move || serve(&args))
    }

    async fn call(&self, sid: &str, path: &str, body: &str) -> reqwest::Response {
        reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .post(format!("http://127.0.0.1:{}/api/v2/{path}", self.port))
            .header("content-type", "application/x-www-form-urlencoded")
            .header("cookie", sid)
            .body(body.to_owned())
            .send()
            .await
            .unwrap()
    }

    /// Waits for the Web UI, signs in; the cookie.
    async fn sign_in(&self) -> String {
        for _ in 0..600 {
            if tokio::net::TcpStream::connect(("127.0.0.1", self.port)).await.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let r = self.call("", "torrents/info", "").await;
        assert_eq!(r.status().as_u16(), 403, "nothing without signing in");
        let r = self.call("", "auth/login", "username=admin&password=wrong-pass").await;
        assert_eq!(r.text().await.unwrap(), "Fails.");
        let r = self.call("", "auth/login", "username=admin&password=server-pass-1").await;
        let sid = r.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_owned();
        assert_eq!(r.text().await.unwrap(), "Ok.");
        sid
    }
}

fn block_on<T>(f: impl Future<Output = T>) -> T {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(f)
}

/// The whole run: an offline engine in a temporary folder, the Web UI on 127.0.0.1 with the
/// password from a file, a second start on the folder, a sign-in, `app/shutdown`; the list and
/// the settings are saved and the password is nowhere in the data folder.
#[test]
fn a_server_starts_signs_in_and_stops_from_the_web_ui() {
    let s = Server::new(&[]);
    let run = s.start();
    block_on(async {
        let sid = s.sign_in().await;
        let list = s.call(&sid, "torrents/info", "").await;
        assert_eq!(list.status().as_u16(), 200);
        assert_eq!(list.text().await.unwrap(), "[]");
        let save = s.call(&sid, "app/defaultSavePath", "").await;
        assert!(save.text().await.unwrap().ends_with("downloads"));

        // the folder is taken, also when it is written in another way
        let mut other = s.args();
        other.data_dir = Some(s.data().join("..").join("DATA"));
        if cfg!(windows) {
            let e = tokio::task::spawn_blocking(move || serve(&other)).await.unwrap().unwrap_err();
            assert!(format!("{e:#}").contains("already uses this data folder"), "{e:#}");
        }
        let again = s.args();
        let e = tokio::task::spawn_blocking(move || serve(&again)).await.unwrap().unwrap_err();
        assert!(format!("{e:#}").contains("already uses this data folder"), "{e:#}");

        let bye = s.call(&sid, "app/shutdown", "").await;
        assert_eq!(bye.status().as_u16(), 200);
    });
    run.join().unwrap().unwrap();
    let gone = std::net::TcpStream::connect(("127.0.0.1", s.port)).is_err();
    assert!(gone, "the Web UI is gone");
    assert!(s.data().join("seeds.json").exists(), "the list is saved");
    let web = std::fs::read(s.data().join("webui.json")).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&web).unwrap();
    assert_eq!(saved["settings"]["address"], "127.0.0.1");
    assert_eq!(saved["settings"]["enabled"], true);
    for entry in std::fs::read_dir(s.data()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let bytes = std::fs::read(&path).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains("server-pass-1"), "{} holds the password", path.display());
        }
    }
}

/// `--do quit --config <config.toml>` and the shortcut of the app reach a server as a window.
#[test]
fn a_later_launch_reaches_the_server() {
    let s = Server::new(&[]);
    let run = s.start();
    block_on(async {
        s.sign_in().await;
        let hand_over = |items: Vec<String>| {
            let dir = s.data();
            async move {
                LaunchServer::claim_or_forward(&dir, &items, Duration::from_secs(20))
                    .await
                    .unwrap()
                    .is_none()
            }
        };
        assert!(hand_over(vec![]).await, "the server has it");
        assert!(hand_over(vec!["bolttorrent:do/compact".into()]).await);
        assert!(!run.is_finished(), "nothing of that ends it");
        assert!(hand_over(vec![QUIT_ITEM.into()]).await);
    });
    run.join().unwrap().unwrap();
}

/// The owner's rule for `seeds.json`: a damaged list is never written over and nobody is asked.
#[test]
fn a_damaged_list_stops_the_start_and_stays() {
    let s = Server::new(&[]);
    std::fs::create_dir_all(s.data()).unwrap();
    let (list, copy) = (s.data().join("seeds.json"), s.data().join("seeds.json.bak"));
    let zeros = vec![0u8; 700];
    std::fs::write(&list, &zeros).unwrap();
    let e = format!("{:#}", serve(&s.args()).unwrap_err());
    assert!(e.contains("nothing was changed"), "{e}");
    assert_eq!(std::fs::read(&list).unwrap(), zeros);
    assert!(!s.data().join("webui.json").exists(), "nothing else was begun");

    // with a good copy beside it the way out is named, and taken only when asked for
    let good = serde_json::to_vec(&bolttorrent_core::store::Store::default()).unwrap();
    std::fs::write(&copy, &good).unwrap();
    let e = format!("{:#}", serve(&s.args()).unwrap_err());
    assert!(e.contains("--restore-list") && e.contains("0 torrents"), "{e}");
    assert_eq!(std::fs::read(&list).unwrap(), zeros);
    assert_eq!(std::fs::read(&copy).unwrap(), good);

    let mut restore = s.args();
    restore.restore_list = true;
    let run = std::thread::spawn(move || serve(&restore));
    block_on(async {
        let sid = s.sign_in().await;
        s.call(&sid, "app/shutdown", "").await;
    });
    run.join().unwrap().unwrap();
    let kept = std::fs::read_dir(s.data()).unwrap().any(|e| {
        let e = e.unwrap();
        e.file_name().to_string_lossy().starts_with("seeds.json.damaged-")
            && std::fs::read(e.path()).unwrap() == zeros
    });
    assert!(kept, "the damaged one is kept");
    assert!(serde_json::from_slice::<serde_json::Value>(&std::fs::read(&list).unwrap()).is_ok());
}
