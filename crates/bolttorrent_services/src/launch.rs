//! The one BoltTorrent of a data folder, and what later starts of it hand over: files, links and
//! `--do quit`. The window and the server (`server_mode`) both listen here.

use std::{io, path::Path, time::Duration};

use anyhow::{Context as _, bail, ensure};
use tokio::{
    io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _},
    time::{Instant, sleep, timeout},
};

use bolttorrent_lang::{L, Lf};

/// Between a start of BoltTorrent and the open one: a named pipe.
#[cfg(windows)]
mod wire {
    use std::io;

    use anyhow::{Context as _, bail};
    use tokio::net::windows::named_pipe::{
        ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
    };
    use windows_sys::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_LISTENING};

    use bolttorrent_lang::L;

    pub type Address = String;

    pub fn address(key: &str) -> Address {
        format!(r"\\.\pipe\{key}")
    }

    pub struct Listener {
        options: ServerOptions,
        pipe: Address,
        waiting: Option<NamedPipeServer>,
    }

    impl Listener {
        pub fn new(pipe: &Address) -> io::Result<Self> {
            let options = ServerOptions::new().reject_remote_clients(true).to_owned();
            let first = options.clone().first_pipe_instance(true).create(pipe)?;
            Ok(Self {
                options,
                pipe: pipe.clone(),
                waiting: Some(first),
            })
        }

        pub async fn accept(&mut self) -> io::Result<NamedPipeServer> {
            self.ready()?;
            let Some(pipe) = &self.waiting else {
                return Err(io::Error::other("no pipe"));
            };
            pipe.connect().await?;
            self.waiting.take().ok_or_else(|| io::Error::other("no pipe"))
        }

        /// The next one can come.
        pub fn ready(&mut self) -> io::Result<()> {
            if self.waiting.is_none() {
                self.waiting = Some(self.options.create(&self.pipe)?);
            }
            Ok(())
        }
    }

    impl super::Waits for NamedPipeServer {
        /// "Waiting for a process to open the other end" (issue #49). mio reads from a pipe the
        /// moment it is made, before anybody is there. Windows refuses that read at once, and mio
        /// forgets it; but something that watches pipes (an antivirus, a session of Remote Desktop)
        /// can make the refusal come later, and then mio keeps it and hands it out as the answer to
        /// the first read from the one who came. The read after it is a true one.
        fn nobody_yet(e: &io::Error) -> bool {
            e.raw_os_error() == Some(ERROR_PIPE_LISTENING as i32)
        }

        async fn wait(&mut self) -> io::Result<()> {
            // At once when somebody is there.
            self.connect().await
        }
    }

    /// None when nobody listens there now.
    pub async fn connect(pipe: &Address) -> anyhow::Result<Option<NamedPipeClient>> {
        match ClientOptions::new().open(pipe) {
            Ok(client) => Ok(Some(client)),
            Err(e)
                if e.kind() == io::ErrorKind::NotFound
                    || e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) =>
            {
                Ok(None)
            }
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => bail!(L(
                "BoltTorrent is already open as administrator. Use that window, or close it and \
                 start BoltTorrent again.",
                "BoltTorrent уже открыт от имени администратора. Работайте в том окне или закройте \
                 его и запустите BoltTorrent снова.",
            )),
            Err(e) => Err(e).context("Could not contact the open BoltTorrent window"),
        }
    }
}

/// Between a start of BoltTorrent and the open one: a socket in the user's own folder.
#[cfg(unix)]
mod wire {
    use std::{
        io,
        path::{Path, PathBuf},
    };

    use anyhow::Context as _;
    use tokio::net::{UnixListener, UnixStream};

    pub type Address = PathBuf;

    /// macOS takes no longer path for a socket.
    const LONGEST: usize = 103;

    pub fn address(key: &str) -> Address {
        // The hash alone: every letter of the path counts.
        let hash = key.rsplit('-').next().unwrap_or(key);
        let usual = crate::sys::run_dir().join(format!("ipc-{hash}.sock"));
        if usual.as_os_str().len() <= LONGEST {
            return usual;
        }
        in_temp(&std::env::temp_dir(), hash)
    }

    /// A folder of our own (`0700`) in the one for temporary files. Everybody may write there, and the name can be
    /// guessed: one that another user has made is passed by, for the start of BoltTorrent and for whoever calls it alike.
    fn in_temp(temp: &Path, hash: &str) -> Address {
        let dir = |n: u32| temp.join(format!("bt-{hash}-{n}"));
        let free = (0..50).map(dir).find(|d| d.symlink_metadata().is_err() || safe(d));
        free.unwrap_or_else(|| dir(0)).join("ipc.sock")
    }

    /// What lies in `dir` nobody else has put there: it is a true folder of this user, or it stands where not everybody
    /// may make one (the usual folder; with `sudo` that may be another user's, and it is right all the same).
    fn safe(dir: &Path) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        let open = dir.parent().and_then(|p| p.metadata().ok()).is_none_or(|m| m.mode() & 0o002 != 0);
        !open || crate::sys::own_folder(dir)
    }

    pub struct Listener {
        socket: UnixListener,
        path: Address,
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    impl Listener {
        /// The lock of the one instance is held: a socket still there is of one that crashed.
        pub fn new(path: &Address) -> io::Result<Self> {
            use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
            if let Some(dir) = path.parent() {
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(dir)?;
                if !safe(dir) {
                    let why = format!("{} belongs to another user", dir.display());
                    return Err(io::Error::new(io::ErrorKind::PermissionDenied, why));
                }
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
            let _ = std::fs::remove_file(path);
            let socket = UnixListener::bind(path)?;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
            Ok(Self {
                socket,
                path: path.clone(),
            })
        }

        pub async fn accept(&mut self) -> io::Result<UnixStream> {
            Ok(self.socket.accept().await?.0)
        }

        pub fn ready(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A socket is taken with somebody on it.
    impl super::Waits for UnixStream {
        fn nobody_yet(_: &io::Error) -> bool {
            false
        }

        async fn wait(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// None when nobody listens there now. In somebody else's folder it is not BoltTorrent who listens.
    pub async fn connect(path: &Path) -> anyhow::Result<Option<UnixStream>> {
        if !path.parent().is_some_and(safe) {
            return Ok(None);
        }
        match UnixStream::connect(path).await {
            Ok(client) => Ok(Some(client)),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(e).context("Could not contact the open BoltTorrent window"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A name in `/tmp` can be taken before BoltTorrent comes: by a link, a file or another user's folder.
        #[tokio::test]
        async fn a_folder_of_somebody_else_is_passed_by() {
            let t = std::env::temp_dir().join(format!("bolttorrent-temp-{}", std::process::id()));
            let other = t.join("other");
            std::fs::create_dir_all(&other).unwrap();
            let mode = |m| std::fs::set_permissions(&t, std::os::unix::fs::PermissionsExt::from_mode(m)).unwrap();
            mode(0o1777);
            let at = |n: u32| t.join(format!("bt-abc-{n}"));
            assert_eq!(in_temp(&t, "abc"), at(0).join("ipc.sock"));
            // A link leads where its owner wants, even to a folder of ours.
            std::os::unix::fs::symlink(&other, at(0)).unwrap();
            std::fs::write(at(1), "").unwrap();
            let path = in_temp(&t, "abc");
            assert_eq!(path, at(2).join("ipc.sock"));
            let _socket = Listener::new(&path).unwrap();
            assert_eq!(in_temp(&t, "abc"), path, "whoever calls it finds the same");
            assert!(connect(&path).await.unwrap().is_some());

            // Somebody listens behind the link: nothing is handed over there, and no socket is made.
            let _theirs = UnixListener::bind(other.join("ipc.sock")).unwrap();
            let bait = at(0).join("ipc.sock");
            assert!(UnixStream::connect(&bait).await.is_ok() && connect(&bait).await.unwrap().is_none());
            assert_eq!(Listener::new(&bait).err().unwrap().kind(), io::ErrorKind::PermissionDenied);
            // Where only we may write, a link is our own doing.
            mode(0o755);
            assert!(connect(&bait).await.unwrap().is_some());
            std::fs::remove_dir_all(&t).unwrap();
        }
    }
}

/// Bounds each request.
const MAX_REQUEST: usize = 256 * 1024;
const REQUEST_WAIT: Duration = Duration::from_secs(2);
/// How long a start waits for a BoltTorrent that does not listen: it is still starting, or it is
/// closing (then this start takes its place).
pub const START_WAIT: Duration = Duration::from_secs(30);
/// The same for `--do quit`: one that does not listen is closing as it is.
pub const QUIT_WAIT: Duration = Duration::from_secs(5);
/// What `--do quit` sends to the open BoltTorrent.
pub const QUIT_ITEM: &str = "bolttorrent:do/quit";
/// How every task a start hands over begins; anything else is a file or a link.
const TASK: &str = "bolttorrent:do/";

/// The open BoltTorrent's end of a connection, whose first read may tell of the time before
/// anybody came.
trait Waits {
    /// That error: nobody has opened the other end yet.
    fn nobody_yet(e: &io::Error) -> bool;
    /// Until somebody has.
    async fn wait(&mut self) -> io::Result<()>;
}

/// What a start hands over. An error of the time before it came is not its own (issue #49):
/// taken for one, every start was turned away for as long as BoltTorrent was open.
async fn receive<C: Waits + AsyncRead + Unpin>(client: &mut C) -> anyhow::Result<Vec<String>> {
    let len = loop {
        match client.read_u32().await {
            Ok(len) => break len as usize,
            Err(e) if C::nobody_yet(&e) => client.wait().await?,
            Err(e) => return Err(e.into()),
        }
    };
    ensure!(len <= MAX_REQUEST, "Launch arguments are too large");
    let mut bytes = vec![0; len];
    client.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// How a start got on with the open BoltTorrent.
enum Told {
    Taken,
    /// It does not listen now.
    NotThere,
    /// It listens, and did not take what it was handed.
    NotTaken,
}

pub struct LaunchServer {
    address: wire::Address,
    _lock: crate::sys::InstanceLock,
}

/// The name of the lock of `dir` and where its BoltTorrent listens. The folder is made if needed.
fn place(dir: &Path) -> anyhow::Result<(String, wire::Address)> {
    std::fs::create_dir_all(dir).with_context(|| format!("Could not create {}", dir.display()))?;
    let path = dir.canonicalize()?;
    // Keep this prefix distinct from `"bolttorrent"` used by `crate::sys::take_folder`.
    let key = crate::sys::instance_key("bolttorrent-ipc", &path.to_string_lossy().to_lowercase());
    let address = wire::address(&key);
    Ok((key, address))
}

impl LaunchServer {
    /// The place of the one BoltTorrent on this data folder, or None when another one still has it
    /// after `wait`. Asks nothing of that other one: a server's start brings no window up.
    pub fn claim(dir: &Path, wait: Duration) -> anyhow::Result<Option<Self>> {
        let (key, address) = place(dir)?;
        let until = Instant::now() + wait;
        loop {
            if let Some(lock) = crate::sys::claim_lock(&key)? {
                return Ok(Some(Self { address, _lock: lock }));
            }
            if Instant::now() >= until {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The place of the one BoltTorrent on this data folder, or None when the open one took
    /// `items` over.
    pub async fn claim_or_forward(
        dir: &Path,
        items: &[String],
        wait: Duration,
    ) -> anyhow::Result<Option<Self>> {
        let (key, address) = place(dir)?;
        let until = Instant::now() + wait;
        // When the open one last listened and did not take them: between two such tries it may
        // not listen for a moment.
        let mut turned_away: Option<Instant> = None;
        loop {
            // Looked at every time: the other one may have just ended.
            if let Some(lock) = crate::sys::claim_lock(&key)? {
                return Ok(Some(Self { address, _lock: lock }));
            }
            match forward(&address, items).await? {
                Told::Taken => return Ok(None),
                Told::NotTaken => turned_away = Some(Instant::now()),
                Told::NotThere => {}
            }
            if Instant::now() >= until {
                if turned_away.is_some_and(|at| at.elapsed() < REQUEST_WAIT) {
                    bail!(not_taken(items));
                }
                bail!(L(
                    "BoltTorrent is still starting or closing. It may be finishing a file move. \
                     Wait a minute and start it again.",
                    "BoltTorrent ещё запускается или закрывается. Возможно, он заканчивает перенос \
                     файлов. Подождите минуту и запустите его снова.",
                ));
            }
            sleep(Duration::from_millis(50)).await;
        }
    }

    pub fn listen(
        &self,
        rt: &tokio::runtime::Handle,
        on_launch: impl Fn(Vec<String>) + Send + Sync + 'static,
    ) -> anyhow::Result<tokio::task::JoinHandle<()>> {
        let mut listener = {
            let _enter = rt.enter();
            wire::Listener::new(&self.address)?
        };
        Ok(rt.spawn(async move {
            loop {
                let mut client = match listener.accept().await {
                    Ok(client) => client,
                    Err(e) => {
                        tracing::warn!("Could not accept a BoltTorrent launch: {e}");
                        break;
                    }
                };
                let result = timeout(REQUEST_WAIT, async {
                    on_launch(receive(&mut client).await?);
                    client.write_u8(1).await?;
                    // Keep the connection alive until the sender reads the acknowledgement.
                    let _ = client.read_u8().await;
                    Ok::<_, anyhow::Error>(())
                })
                .await;
                match result {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => tracing::warn!("Could not receive a BoltTorrent launch: {e}"),
                    Err(_) => tracing::warn!("A BoltTorrent launch did not finish sending"),
                }
                if let Err(e) = listener.ready() {
                    tracing::warn!("Could not reopen the BoltTorrent launch pipe: {e}");
                    break;
                }
                // Dropping the old connection, now that the next one can come, discards any
                // unread bytes from that sender.
                drop(client);
            }
        }))
    }
}

/// Said when the open BoltTorrent listens and still did not take what was opened: nothing of it
/// is lost, and there is another way in.
fn not_taken(items: &[String]) -> String {
    /// A magnet link can be longer than a screen.
    const LONGEST: usize = 200;
    let opened = |item: &&String| !item.starts_with(TASK);
    match items.iter().find(opened) {
        Some(item) => {
            let mut what: String = item.chars().take(LONGEST).collect();
            if what.len() < item.len() {
                what.push('…');
            }
            Lf!(
                "The open BoltTorrent did not take this:\n\n{what}\n\nAdd it in its window: Ctrl+O.",
                "Открытый BoltTorrent это не принял:\n\n{what}\n\nДобавьте в его окне: Ctrl+O.",
            )
        }
        None => L(
            "The open BoltTorrent did not answer. Try again, or use its window.",
            "Открытый BoltTorrent не ответил. Попробуйте ещё раз или откройте его окно.",
        )
        .to_owned(),
    }
}

/// Hands `items` to the open BoltTorrent.
async fn forward(address: &wire::Address, items: &[String]) -> anyhow::Result<Told> {
    let bytes = serde_json::to_vec(items)?;
    ensure!(bytes.len() <= MAX_REQUEST, "Launch arguments are too large");
    let Some(mut client) = wire::connect(address).await? else {
        return Ok(Told::NotThere);
    };
    let exchange = async {
        client.write_u32(bytes.len() as u32).await?;
        client.write_all(&bytes).await?;
        client.read_u8().await
    };
    match timeout(REQUEST_WAIT, exchange).await {
        Ok(Ok(answer)) => {
            ensure!(answer == 1, "The open BoltTorrent window rejected the launch");
            Ok(Told::Taken)
        }
        Ok(Err(_)) | Err(_) => Ok(Told::NotTaken),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    }

    /// A folder of this test's own, removed at the end.
    struct Dir(std::path::PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let dir = std::env::temp_dir()
                .join(format!("bolttorrent-launch-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const SHORT: Duration = Duration::from_millis(200);

    /// A connection whose first read says that nobody has come yet, `late` times over.
    struct Late {
        late: usize,
        waited: usize,
        said: std::io::Cursor<Vec<u8>>,
    }

    impl AsyncRead for Late {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<io::Result<()>> {
            if self.late > 0 {
                self.late -= 1;
                return std::task::Poll::Ready(Err(io::Error::from_raw_os_error(536)));
            }
            std::pin::Pin::new(&mut self.said).poll_read(cx, buf)
        }
    }

    impl Waits for Late {
        fn nobody_yet(e: &io::Error) -> bool {
            e.raw_os_error() == Some(536)
        }

        async fn wait(&mut self) -> io::Result<()> {
            self.waited += 1;
            Ok(())
        }
    }

    /// Issue #49: the open BoltTorrent turned every start away for its whole life.
    #[test]
    fn an_error_from_before_anybody_came_loses_no_launch() {
        let items = ["C:\\Downloads\\linux.torrent".to_owned()];
        let bytes = serde_json::to_vec(&items).unwrap();
        let mut said = (bytes.len() as u32).to_be_bytes().to_vec();
        said.extend(bytes);
        let mut client = Late { late: 1, waited: 0, said: io::Cursor::new(said) };
        assert_eq!(rt().block_on(receive(&mut client)).unwrap(), items);
        assert_eq!(client.waited, 1);
        // Any other error is this start's own.
        let mut gone = Late { late: 0, waited: 0, said: io::Cursor::new(vec![0, 0]) };
        assert!(rt().block_on(receive(&mut gone)).is_err());
        assert_eq!(gone.waited, 0);
    }

    /// Issue #49: it said "still starting or closing" of one that was simply open.
    #[test]
    fn a_launch_the_open_one_does_not_take_is_named() {
        let (rt, dir) = (rt(), Dir::new("deaf"));
        rt.block_on(async {
            let first = LaunchServer::claim_or_forward(&dir.0, &[], SHORT)
                .await
                .unwrap()
                .expect("the first one");
            // It lets everybody in and hears nobody out.
            let mut listener = wire::Listener::new(&first.address).unwrap();
            let deaf = tokio::spawn(async move {
                while let Ok(client) = listener.accept().await {
                    listener.ready().unwrap();
                    drop(client);
                }
            });
            let items = ["magnet:?xt=1".to_owned()];
            let e = LaunchServer::claim_or_forward(&dir.0, &items, SHORT).await;
            let e = e.err().expect("not taken").to_string();
            assert!(e.contains("magnet:?xt=1"), "{e}");
            deaf.abort();
        });
    }

    #[test]
    fn a_start_while_the_other_one_closes_takes_its_place() {
        let (rt, dir) = (rt(), Dir::new("closing"));
        rt.block_on(async {
            let claim = |wait| LaunchServer::claim_or_forward(&dir.0, &[], wait);
            let closing = claim(SHORT).await.unwrap().expect("the first one");
            // it holds its place and listens to nobody: first for too long, then it ends
            let e = claim(SHORT).await.err().expect("no place yet").to_string();
            assert!(e.contains("starting or closing") || e.contains("закрывается"), "{e}");
            let ends = async move {
                sleep(Duration::from_millis(400)).await;
                drop(closing);
            };
            let (_, next) = tokio::join!(ends, claim(Duration::from_secs(20)));
            assert!(next.unwrap().is_some(), "it starts in place of the one that closed");
        });
    }

    #[test]
    fn a_start_while_the_other_one_starts_waits_for_it() {
        let (rt, dir) = (rt(), Dir::new("starting"));
        let got: Arc<Mutex<Vec<String>>> = Arc::default();
        rt.block_on(async {
            let first = LaunchServer::claim_or_forward(&dir.0, &[], SHORT)
                .await
                .unwrap()
                .expect("the first one");
            let (seen, handle) = (got.clone(), tokio::runtime::Handle::current());
            let mut task = None;
            let listens = async {
                sleep(Duration::from_millis(300)).await;
                let on_launch = move |items| seen.lock().unwrap().extend(items);
                task = Some(first.listen(&handle, on_launch).unwrap());
            };
            let items = ["magnet:?xt=1".to_owned()];
            let ((), second) = tokio::join!(
                listens,
                LaunchServer::claim_or_forward(&dir.0, &items, Duration::from_secs(20))
            );
            assert!(second.unwrap().is_none(), "the open one took it over");
            task.expect("it listens").abort();
        });
        assert_eq!(*got.lock().unwrap(), ["magnet:?xt=1"]);
    }
}
