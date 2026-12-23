//! The end of the session: a signal (`systemctl stop`, `kill`, Ctrl+C), the computer going off, or
//! GNOME and its kin signing the user out. BoltTorrent quits as from its menu, faster when the
//! system does not wait: the list is saved and the trackers are told.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use futures::StreamExt as _;
use parking_lot::Mutex;
use tokio::signal::unix::{SignalKind, signal};
use zbus::{MatchRule, MessageStream};

use super::{
    bus::{self, Bus, SESSION, SYSTEM},
    power,
};

static ENDING: AtomicBool = AtomicBool::new(false);

/// The system ends the session: a few seconds are left, and nothing new should be started.
pub fn is_ending() -> bool {
    ENDING.load(Ordering::SeqCst)
}

type Quit = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

/// Calls `quit` once when the program should end. `ending` says that the session ends.
fn end(quit: &Quit, ending: &AtomicBool, why: &str) {
    ending.store(true, Ordering::SeqCst);
    ask(quit, why);
}

/// False when it was asked before.
fn ask(quit: &Quit, why: &str) -> bool {
    let Some(quit) = quit.lock().take() else {
        return false;
    };
    tracing::info!("Quitting: {why}");
    // It may wait for the window: not on this thread.
    tokio::task::spawn_blocking(quit);
    true
}

/// Calls `quit` once when somebody asks this process to end (`winint::quit::listen` on Windows).
pub fn listen(quit: impl FnOnce() + Send + 'static) -> bool {
    let quit: Quit = Arc::new(Mutex::new(Some(Box::new(quit))));
    let rt = bus::runtime();
    let signals = {
        let _in = rt.enter();
        [SignalKind::terminate(), SignalKind::hangup(), SignalKind::interrupt()].map(signal)
    };
    let [Ok(mut term), Ok(mut hup), Ok(mut int)] = signals else {
        return false;
    };
    let to = quit.clone();
    rt.spawn(async move {
        loop {
            tokio::select! {
                _ = term.recv() => {
                    end(&to, &ENDING, "SIGTERM");
                    // The window's own loop may be gone with the desktop: the list is on the
                    // drive, and a shutdown does not wait a minute and a half for this process.
                    tokio::spawn(async {
                        tokio::time::sleep(Duration::from_secs(10)).await;
                        tracing::warn!("The system is closing: BoltTorrent did not finish in 10 s");
                        std::process::exit(0);
                    });
                }
                _ = hup.recv() => { ask(&to, "SIGHUP"); }
                _ = int.recv() => {
                    if !ask(&to, "SIGINT") {
                        // Pressed again: at once.
                        std::process::exit(130);
                    }
                }
            }
        }
    });
    rt.spawn(shutdown(&SYSTEM, quit.clone(), &ENDING));
    rt.spawn(sign_out(&SESSION, quit, &ENDING));
    true
}

/// logind tells that the computer goes off or restarts, before it ends anybody.
async fn shutdown(system: &'static Bus, quit: Quit, ending: &'static AtomicBool) {
    let told = async {
        let conn = system.connection().await?;
        MessageStream::for_match_rule(power::login_signal("PrepareForShutdown")?, &conn, None).await
    };
    let Ok(mut told) = told.await else {
        return;
    };
    // Kept until this process ends.
    let _held = power::delay_shutdown(system).await;
    while let Some(signal) = told.next().await {
        if signal.is_ok_and(|s| s.body().deserialize().unwrap_or(false)) {
            end(&quit, ending, "the computer is shutting down");
            std::future::pending::<()>().await;
        }
    }
}

/// GNOME, Cinnamon, MATE and Budgie tell the programs that registered with them.
async fn sign_out(session: &'static Bus, quit: Quit, ending: &'static AtomicBool) {
    let _ = sign_out_told(session, quit, ending).await;
}

async fn sign_out_told(
    session: &'static Bus,
    quit: Quit,
    ending: &'static AtomicBool,
) -> zbus::Result<()> {
    const NAME: &str = "org.gnome.SessionManager";
    const CLIENT: &str = "org.gnome.SessionManager.ClientPrivate";
    if !session.has(NAME).await {
        return Ok(());
    }
    let conn = session.connection().await?;
    let rule = MatchRule::builder().msg_type(zbus::message::Type::Signal).interface(CLIENT)?.build();
    let mut told = MessageStream::for_match_rule(rule, &conn, None).await?;
    let id = std::env::var("DESKTOP_AUTOSTART_ID").unwrap_or_default();
    let answer = session
        .call(NAME, "/org/gnome/SessionManager", NAME, "RegisterClient", &(super::APP, id))
        .await?;
    let own: zbus::zvariant::OwnedObjectPath = answer.body().deserialize()?;
    while let Some(signal) = told.next().await {
        let Ok(signal) = signal else { continue };
        let header = signal.header();
        if header.path().is_some_and(|p| p.as_str() != own.as_str()) {
            continue;
        }
        match header.member().map(|m| m.as_str()) {
            Some("QueryEndSession") => {
                session
                    .call(NAME, own.as_str(), CLIENT, "EndSessionResponse", &(true, ""))
                    .await?;
            }
            // The answer is the end of this process: the session waits for it.
            Some("EndSession" | "Stop") => end(&quit, ending, "the session ends"),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use zbus::{object_server::SignalEmitter, zvariant::OwnedObjectPath};

    use super::{
        super::{bus::testing::Private, power::testing::{Login, is_held}},
        *,
    };

    const LIMIT: Duration = Duration::from_secs(5);

    fn quit() -> (Quit, mpsc::Receiver<()>) {
        let (tx, rx) = mpsc::channel();
        (Arc::new(Mutex::new(Some(Box::new(move || tx.send(()).unwrap())))), rx)
    }

    #[test]
    fn a_shutdown_waits_until_the_program_has_quit() {
        let home = Private::start();
        let login = Login::default();
        let (asked, given) = (login.asked.clone(), login.given.clone());
        let server = login.serve(&home);
        let ending: &'static AtomicBool = Box::leak(Box::new(AtomicBool::new(false)));
        let (quit, asked_to) = quit();
        let task = bus::runtime().spawn(shutdown(home.bus, quit, ending));
        while given.lock().is_empty() {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(*asked.lock(), ["Inhibit shutdown delay"]);
        let end = given.lock().pop().unwrap();
        let tell = |start: bool| {
            let server = server.clone();
            bus::wait(LIMIT, async move {
                let to = SignalEmitter::new(&server, "/org/freedesktop/login1")?;
                Ok(Login::prepare_for_shutdown(&to, start).await?)
            })
            .unwrap();
        };
        tell(false); // one that was called off
        assert!(asked_to.recv_timeout(Duration::from_millis(200)).is_err());
        assert!(!ending.load(Ordering::SeqCst));
        tell(true);
        asked_to.recv_timeout(LIMIT).unwrap();
        assert!(ending.load(Ordering::SeqCst) && is_held(&end), "held until the process ends");
        task.abort();
    }

    struct Gnome(mpsc::Sender<String>);

    #[zbus::interface(name = "org.gnome.SessionManager")]
    impl Gnome {
        fn register_client(&self, app: String, _startup: String) -> OwnedObjectPath {
            self.0.send(app).unwrap();
            OwnedObjectPath::try_from("/org/gnome/SessionManager/Client7").unwrap()
        }
    }

    struct Client(mpsc::Sender<String>);

    #[zbus::interface(name = "org.gnome.SessionManager.ClientPrivate")]
    impl Client {
        fn end_session_response(&self, ok: bool, _why: String) {
            self.0.send(format!("ends: {ok}")).unwrap();
        }
        #[zbus(signal)]
        async fn query_end_session(to: &SignalEmitter<'_>, flags: u32) -> zbus::Result<()>;
        #[zbus(signal)]
        async fn end_session(to: &SignalEmitter<'_>, flags: u32) -> zbus::Result<()>;
    }

    #[test]
    fn gnome_is_answered_and_its_end_quits() {
        let home = Private::start();
        let (tx, said) = mpsc::channel();
        let server = home.serve("org.gnome.SessionManager", "/org/gnome/SessionManager", Gnome(tx.clone()));
        let client = "/org/gnome/SessionManager/Client7";
        let ending: &'static AtomicBool = Box::leak(Box::new(AtomicBool::new(false)));
        let (quit, asked_to) = quit();
        let s = server.clone();
        bus::wait(LIMIT, async move { Ok(s.object_server().at(client, Client(tx)).await?) }).unwrap();
        bus::runtime().spawn(sign_out(home.bus, quit, ending));
        assert_eq!(said.recv_timeout(LIMIT).unwrap(), "bolttorrent");
        // The answer with the path of our client is on its way.
        std::thread::sleep(Duration::from_millis(200));
        let tell = |end: bool, path: &'static str| {
            let server = server.clone();
            bus::wait(LIMIT, async move {
                let to = SignalEmitter::new(&server, path)?;
                if end {
                    Client::end_session(&to, 0).await?;
                } else {
                    Client::query_end_session(&to, 0).await?;
                }
                Ok(())
            })
            .unwrap();
        };
        tell(true, "/org/gnome/SessionManager/Client8");
        tell(false, client);
        assert_eq!(said.recv_timeout(LIMIT).unwrap(), "ends: true");
        assert!(asked_to.try_recv().is_err() && !ending.load(Ordering::SeqCst), "only asked so far");
        tell(true, client);
        asked_to.recv_timeout(LIMIT).unwrap();
        assert!(ending.load(Ordering::SeqCst));
    }
}
