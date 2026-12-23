//! D-Bus: how a program asks a Linux desktop for anything. One connection to the user's session and
//! one to the system for the whole program. They live on a thread of their own, so every thread
//! may ask: the window's, a job's, one with a runtime and one without.

use std::{
    future::Future,
    sync::{OnceLock, mpsc},
    time::Duration,
};

use anyhow::Context as _;
use tokio::runtime::Handle;
use zbus::{Connection, Message, connection::Builder};

/// How long the one asked may take: a service that is not there yet is started first.
const ANSWER: Duration = Duration::from_secs(25);

pub struct Bus {
    kind: Kind,
    open: tokio::sync::Mutex<Option<Connection>>,
}

enum Kind {
    Session,
    System,
    #[cfg(test)]
    At(String),
}

/// The user's desktop.
pub static SESSION: Bus = Bus::new(Kind::Session);
/// The computer: power, other users.
pub static SYSTEM: Bus = Bus::new(Kind::System);

impl Bus {
    const fn new(kind: Kind) -> Self {
        Self { kind, open: tokio::sync::Mutex::const_new(None) }
    }

    /// The open connection, or a new one when there was none or the bus was started again.
    pub async fn connection(&self) -> zbus::Result<Connection> {
        let mut open = self.open.lock().await;
        if let Some(open) = open.as_ref().filter(|c| !c.is_closed()) {
            return Ok(open.clone());
        }
        let builder = match &self.kind {
            Kind::Session => Builder::session()?,
            Kind::System => Builder::system()?,
            #[cfg(test)]
            Kind::At(address) => Builder::address(address.as_str())?,
        };
        let new = builder.method_timeout(ANSWER).build().await?;
        *open = Some(new.clone());
        Ok(new)
    }

    /// Calls a method of `name`'s object. The interface and, as desktops do, the name are one.
    pub async fn call<B>(
        &self,
        name: &str,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> zbus::Result<Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        self.connection().await?.call_method(Some(name), path, Some(interface), method, body).await
    }

    /// Whether a program answers under this name now. Nothing is started to find out.
    pub async fn has(&self, name: &str) -> bool {
        let bus = "org.freedesktop.DBus";
        self.call(bus, "/org/freedesktop/DBus", bus, "NameHasOwner", &(name,))
            .await
            .is_ok_and(|m| m.body().deserialize().unwrap_or(false))
    }
}

/// The runtime of the connections, on the thread "bolttorrent-dbus". What runs here must not wait:
/// a callback of ours goes to `spawn_blocking`.
pub fn runtime() -> &'static Handle {
    static RUNTIME: OnceLock<Handle> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the system gives no thread its timers");
        let handle = rt.handle().clone();
        std::thread::Builder::new()
            .name("bolttorrent-dbus".into())
            .spawn(move || rt.block_on(std::future::pending::<()>()))
            .expect("the system gives no thread");
        handle
    })
}

/// Runs a request there and waits for its end, at most `limit`.
pub fn wait<T: Send + 'static>(
    limit: Duration,
    request: impl Future<Output = anyhow::Result<T>> + Send + 'static,
) -> anyhow::Result<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    runtime().spawn(async move {
        let _ = tx.send(tokio::time::timeout(limit, request).await);
    });
    rx.recv()
        .context("The request to the desktop was dropped")?
        .context("The desktop did not answer")?
}

#[cfg(test)]
pub mod testing {
    use std::{
        io::{BufRead as _, BufReader},
        process::{Child, Command, Stdio},
    };

    use super::*;

    /// A bus of a test's own: nobody is on it but who the test puts there.
    pub struct Private {
        daemon: Child,
        pub bus: &'static Bus,
        _dir: tempfile::TempDir,
    }

    impl Private {
        pub fn start() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let config = dir.path().join("bus.conf");
            let text = format!(
                "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \
                 \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\
                 <busconfig><type>session</type><listen>unix:path={}/bus</listen>\
                 <auth>EXTERNAL</auth><policy context=\"default\">\
                 <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                 <allow own=\"*\"/></policy></busconfig>",
                dir.path().display()
            );
            std::fs::write(&config, text).unwrap();
            let mut daemon = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--print-address=1"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon is needed for this test (package dbus-daemon or dbus)");
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
            let bus = Box::leak(Box::new(Bus::new(Kind::At(address.trim().to_owned()))));
            Self { daemon, bus, _dir: dir }
        }

        /// A program of the desktop: `name` with one object at `path`. It is gone when dropped.
        pub fn serve<I: zbus::object_server::Interface>(
            &self,
            name: &str,
            path: &str,
            object: I,
        ) -> Connection {
            let Kind::At(address) = &self.bus.kind else { unreachable!() };
            let (address, name, path) = (address.clone(), name.to_owned(), path.to_owned());
            wait(ANSWER, async move {
                let builder = Builder::address(address.as_str())?;
                Ok(builder.serve_at(path, object)?.name(name)?.build().await?)
            })
            .unwrap()
        }
    }

    impl Drop for Private {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    struct Echo;

    #[zbus::interface(name = "dev.bolttorrent.Echo")]
    impl Echo {
        fn say(&self, text: String) -> String {
            text
        }
    }

    #[tokio::test]
    async fn any_thread_may_ask_and_a_missing_service_is_an_error() {
        let home = Private::start();
        let bus = home.bus;
        let name = "dev.bolttorrent.Echo";
        let ask = move || {
            wait(Duration::from_secs(5), async move {
                let answer = bus.call(name, "/echo", name, "Say", &("hello",)).await?;
                Ok(answer.body().deserialize::<String>()?)
            })
        };
        let error = ask().unwrap_err();
        assert!(error.to_string().contains("ServiceUnknown"), "{error}");
        assert!(!wait(ANSWER, async move { Ok(bus.has(name).await) }).unwrap());
        let _service = home.serve(name, "/echo", Echo);
        assert!(wait(ANSWER, async move { Ok(bus.has(name).await) }).unwrap());
        // From inside a runtime, from one of its blocking threads and from a plain one.
        assert_eq!(ask().unwrap(), "hello");
        assert_eq!(tokio::task::spawn_blocking(ask).await.unwrap().unwrap(), "hello");
        assert_eq!(std::thread::spawn(ask).join().unwrap().unwrap(), "hello");
    }

    #[test]
    fn no_bus_at_all_is_an_error_too() {
        let bus = Box::leak(Box::new(Bus::new(Kind::At("unix:path=/nowhere/bus".into()))));
        assert!(wait(ANSWER, async { Ok(bus.connection().await?) }).is_err());
    }
}
