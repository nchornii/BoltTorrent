//! The real `bolttorrent-server` on a temporary folder, off the network, as a container or a task
//! starts it: what it prints, how one signs in the first time, and how it refuses and ends.
//! `tools/server_smoke.py` goes further (the console's close, a real transfer on this computer).

use std::{
    io::{BufRead as _, BufReader, Read as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

const PATIENCE: Duration = Duration::from_secs(60);

struct Server {
    child: Child,
    lines: mpsc::Receiver<String>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn command(data: &Path, port: u16) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bolttorrent-server"));
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("BOLTTORRENT_") {
            cmd.env_remove(name);
        }
    }
    // the way a container is set up
    cmd.env("BOLTTORRENT_DATA_DIR", data)
        .env("BOLTTORRENT_WEBUI_PORT", port.to_string())
        .arg("--offline")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    cmd
}

fn start(data: &Path, port: u16) -> Server {
    let mut child = command(data, port).spawn().unwrap();
    let out = BufReader::new(child.stdout.take().unwrap());
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in out.lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    Server { child, lines }
}

impl Server {
    /// Reads on until a line with `what`; the rest of that line.
    fn read_until(&self, what: &str) -> String {
        loop {
            let line = self.lines.recv_timeout(PATIENCE).expect(what);
            if let Some(i) = line.find(what) {
                return line[i + what.len()..].trim().to_owned();
            }
        }
    }

    fn end(&mut self) -> Option<i32> {
        for _ in 0..600 {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("it did not end");
    }
}

/// A start that must be refused: its exit code and what it said.
fn refused(data: &Path, port: u16) -> (Option<i32>, String) {
    let mut s = start(data, port);
    let code = s.end();
    let mut said = String::new();
    s.child.stderr.take().unwrap().read_to_string(&mut said).unwrap();
    (code, said)
}

struct Page {
    base: String,
    http: reqwest::Client,
    rt: tokio::runtime::Runtime,
    sid: String,
}

impl Page {
    fn new(port: u16) -> Self {
        Self {
            base: format!("http://127.0.0.1:{port}/api/v2"),
            http: reqwest::Client::builder()
                .no_proxy()
                .pool_max_idle_per_host(0)
                .build()
                .unwrap(),
            rt: tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap(),
            sid: String::new(),
        }
    }

    fn call(&self, path: &str, body: &str) -> (u16, String) {
        self.try_call(path, body).unwrap()
    }

    fn try_call(&self, path: &str, body: &str) -> reqwest::Result<(u16, String)> {
        self.rt.block_on(async {
            let r = self
                .http
                .post(format!("{}/{path}", self.base))
                .header("content-type", "application/x-www-form-urlencoded")
                .header("cookie", &self.sid)
                .body(body.to_owned())
                .send()
                .await?;
            Ok((r.status().as_u16(), r.text().await?))
        })
    }

    fn sign_in(&mut self, password: &str) -> bool {
        self.rt.block_on(async {
            let r = self
                .http
                .post(format!("{}/auth/login", self.base))
                .header("content-type", "application/x-www-form-urlencoded")
                .body(format!("username=admin&password={password}"))
                .send()
                .await
                .unwrap();
            if let Some(cookie) = r.headers().get("set-cookie") {
                let cookie = cookie.to_str().unwrap();
                self.sid = cookie.split(';').next().unwrap().to_owned();
            }
            r.text().await.unwrap() == "Ok."
        })
    }
}

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

fn holds(dir: &Path, text: &str) -> Vec<PathBuf> {
    let files = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    files
        .filter(|p| p.is_file())
        .filter(|p| std::fs::read(p).is_ok_and(|b| String::from_utf8_lossy(&b).contains(text)))
        .collect()
}

#[test]
fn the_first_sign_in_a_second_copy_and_a_clean_stop() {
    let dir = tempfile::tempdir().unwrap();
    let (data, port) = (dir.path().join("data"), free_port());

    // ---- nobody gave a password: one is printed, and it is asked for from the first moment
    let mut s = start(&data, port);
    assert_eq!(s.read_until("address  "), format!("http://127.0.0.1:{port}/"));
    let password = s.read_until("password  ");
    assert_eq!(password.len(), 19, "{password}");
    let mut page = Page::new(port);
    assert_eq!(page.call("torrents/info", "").0, 403);
    assert!(!page.sign_in("adminadmin"), "no password everybody knows");
    assert!(page.sign_in(&password));
    let prefs: serde_json::Value = serde_json::from_str(&page.call("app/preferences", "").1).unwrap();
    assert_eq!(prefs["bolttorrent_one_time_password"], true);
    assert_eq!(prefs["web_ui_address"], "127.0.0.1");
    assert_eq!(prefs["bolttorrent_locale_chosen"], false, "the page keeps the browser's language");

    // ---- one list, one BoltTorrent
    let (code, said) = refused(&data, free_port());
    assert_eq!(code, Some(1));
    assert!(said.contains("already uses this data folder"), "{said}");

    // ---- a password of one's own; everybody signs in again
    let own = "json=%7B%22web_ui_password%22%3A%22my-own-pass%22%7D";
    assert_eq!(page.call("app/setPreferences", own).0, 200);
    let again = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        // a call that is under way when everybody is signed out is cut off
        page.try_call("torrents/info", "").is_ok_and(|(status, _)| status == 403)
    });
    assert!(again, "the old sign-in is over");
    assert!(page.sign_in("my-own-pass"));
    assert_eq!(page.call("app/shutdown", "").0, 200);
    s.read_until("BoltTorrent server stopped");
    assert_eq!(s.end(), Some(0));
    assert!(data.join("seeds.json").exists());
    for secret in [password.as_str(), "my-own-pass"] {
        assert_eq!(holds(&data, secret), Vec::<PathBuf>::new());
    }

    // ---- the next start: that one stays, and no other is made
    let mut s = start(&data, port);
    s.read_until("Web UI: http://");
    assert!(!page.sign_in(&password), "it was good for one run");
    assert!(page.sign_in("my-own-pass"));
    let prefs: serde_json::Value = serde_json::from_str(&page.call("app/preferences", "").1).unwrap();
    assert_eq!(prefs["bolttorrent_one_time_password"], false);
    #[cfg(unix)]
    unsafe {
        libc::kill(s.child.id() as i32, libc::SIGTERM);
    }
    #[cfg(windows)]
    assert_eq!(page.call("app/shutdown", "").0, 200);
    s.read_until("BoltTorrent server stopped");
    assert_eq!(s.end(), Some(0));
}

/// `seeds.json` is somebody's whole list: a damaged one is never written over, and the reason is
/// said where the person looks.
#[test]
fn a_damaged_list_is_told_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let list = dir.path().join("seeds.json");
    std::fs::write(&list, vec![0u8; 512]).unwrap();
    let (code, said) = refused(dir.path(), free_port());
    assert_eq!(code, Some(1));
    assert!(said.contains("nothing was changed") && said.contains("seeds.json"), "{said}");
    assert_eq!(std::fs::read(&list).unwrap(), vec![0u8; 512]);
}
