//! Sleep and shutdown on Linux: asking the computer not to fall asleep by itself while torrents
//! run, and putting it to sleep or turning it off when they are done.

use std::time::{Duration, Instant};

use anyhow::Context as _;
use zbus::zvariant::{ObjectPath, OwnedFd, OwnedObjectPath, Value};

use super::bus::{self, Bus, SESSION, SYSTEM};

const LOGIN: &str = "org.freedesktop.login1";
const LOGIN_PATH: &str = "/org/freedesktop/login1";
const LOGIN_MANAGER: &str = "org.freedesktop.login1.Manager";
const WHY: &str = "Torrents are being transferred";

/// The desktop's own service that puts an idle computer to sleep.
struct Service {
    name: &'static str,
    path: &'static str,
    interface: &'static str,
    undo: &'static str,
}

const GNOME: Service = Service {
    name: "org.gnome.SessionManager",
    path: "/org/gnome/SessionManager",
    interface: "org.gnome.SessionManager",
    undo: "Uninhibit",
};
const POWER: Service = Service {
    name: "org.freedesktop.PowerManagement",
    path: "/org/freedesktop/PowerManagement/Inhibit",
    interface: "org.freedesktop.PowerManagement.Inhibit",
    undo: "UnInhibit",
};
const PORTAL: &str = "org.freedesktop.portal.Desktop";

enum Held {
    Service { on: &'static Bus, by: &'static Service, cookie: u32 },
    /// Held for as long as the file is open.
    Login { _open: OwnedFd },
    Portal { on: &'static Bus, request: OwnedObjectPath },
}

/// While it lives, the computer does not go to sleep by itself. Its screen may, and the user may
/// send it to sleep, as with Windows' request.
pub struct NoSleep(Option<Held>);

impl NoSleep {
    pub fn new() -> anyhow::Result<Self> {
        Self::on(&SESSION, &SYSTEM)
    }

    fn on(session: &'static Bus, system: &'static Bus) -> anyhow::Result<Self> {
        bus::wait(Duration::from_secs(20), async move { Ok(Self(Some(ask(session, system).await?))) })
    }
}

/// GNOME, KDE, Xfce and their kin send the computer to sleep themselves and listen to their own
/// service. "idle" of systemd-logind is for the rest: KDE would keep the screen on for it, and
/// GNOME does not look at it.
async fn ask(session: &'static Bus, system: &'static Bus) -> anyhow::Result<Held> {
    /// GNOME: do not suspend.
    const SUSPEND: u32 = 4;
    let mut refused = Vec::new();
    for by in [&GNOME, &POWER] {
        if !session.has(by.name).await {
            continue;
        }
        let Service { name, path, interface, .. } = *by;
        let asked = if name == GNOME.name {
            let body = (super::APP, 0u32, WHY, SUSPEND);
            session.call(name, path, interface, "Inhibit", &body).await
        } else {
            session.call(name, path, interface, "Inhibit", &("BoltTorrent", WHY)).await
        };
        match asked.and_then(|m| m.body().deserialize::<u32>()) {
            Ok(cookie) => return Ok(Held::Service { on: session, by, cookie }),
            Err(e) => refused.push(format!("{name}: {e}")),
        }
    }
    let body = ("idle", "BoltTorrent", WHY, "block");
    let asked = system.call(LOGIN, LOGIN_PATH, LOGIN_MANAGER, "Inhibit", &body).await;
    match asked.and_then(|m| m.body().deserialize::<OwnedFd>()) {
        Ok(open) => return Ok(Held::Login { _open: open }),
        Err(e) => refused.push(format!("{LOGIN}: {e}")),
    }
    let options = std::collections::HashMap::from([("reason", Value::from(WHY))]);
    let (path, interface) = ("/org/freedesktop/portal/desktop", "org.freedesktop.portal.Inhibit");
    let asked = session.call(PORTAL, path, interface, "Inhibit", &("", SUSPEND, options)).await;
    match asked.and_then(|m| Ok(m.body().deserialize::<ObjectPath>()?.into())) {
        Ok(request) => Ok(Held::Portal { on: session, request }),
        Err(e) => {
            refused.push(format!("{PORTAL}: {e}"));
            anyhow::bail!(refused.join("; "))
        }
    }
}

impl Drop for NoSleep {
    fn drop(&mut self) {
        // A lost connection has given it back already.
        match self.0.take() {
            Some(Held::Service { on, by, cookie }) => {
                bus::runtime().spawn(async move {
                    let _ = on.call(by.name, by.path, by.interface, by.undo, &(cookie,)).await;
                });
            }
            Some(Held::Portal { on, request }) => {
                bus::runtime().spawn(async move {
                    let interface = "org.freedesktop.portal.Request";
                    let _ = on.call(PORTAL, request.as_str(), interface, "Close", &()).await;
                });
            }
            Some(Held::Login { .. }) | None => {}
        }
    }
}

/// `NoSleep` for as long as it is wanted. A computer that refuses is asked again after a minute:
/// it is said once.
#[derive(Default)]
pub struct Awake {
    held: Option<NoSleep>,
    refused: Option<Instant>,
}

impl Awake {
    pub fn set(&mut self, awake: bool) {
        self.set_by(awake, NoSleep::new);
    }

    fn set_by(&mut self, awake: bool, ask: impl Fn() -> anyhow::Result<NoSleep>) {
        if !awake {
            *self = Self::default();
            return;
        }
        let lately = |at: Instant| at.elapsed() < Duration::from_secs(60);
        if self.held.is_some() || self.refused.is_some_and(lately) {
            return;
        }
        match ask() {
            Ok(held) => *self = Self { held: Some(held), refused: None },
            Err(e) => {
                if self.refused.is_none() {
                    tracing::warn!("The computer may go to sleep while torrents run: {e:#}");
                }
                self.refused = Some(Instant::now());
            }
        }
    }
}

/// Sends the computer to sleep.
pub fn sleep() -> anyhow::Result<()> {
    ask_login(&SYSTEM, "Suspend")
}

/// Turns the computer off: every program is asked to end first.
pub fn shut_down() -> anyhow::Result<()> {
    ask_login(&SYSTEM, "PowerOff")
}

fn ask_login(bus: &'static Bus, what: &'static str) -> anyhow::Result<()> {
    bus::wait(Duration::from_secs(25), async move {
        // Not interactive: nobody is there to type a password.
        bus.call(LOGIN, LOGIN_PATH, LOGIN_MANAGER, what, &(false,))
            .await
            .with_context(|| format!("The system did not allow it ({what})"))?;
        Ok(())
    })
}

/// Holds a shutdown up for the few seconds the system allows (5 by default), so the list can be
/// saved first; None where there is no logind.
pub(super) async fn delay_shutdown(system: &'static Bus) -> Option<OwnedFd> {
    let body = ("shutdown", "BoltTorrent", "The list of torrents is being saved", "delay");
    let asked = system.call(LOGIN, LOGIN_PATH, LOGIN_MANAGER, "Inhibit", &body).await;
    asked.ok()?.body().deserialize().ok()
}

/// The signals of logind's manager with this name.
pub(super) fn login_signal(member: &'static str) -> zbus::Result<zbus::MatchRule<'static>> {
    Ok(zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(LOGIN_MANAGER)?
        .path(LOGIN_PATH)?
        .member(member)?
        .build())
}

#[cfg(test)]
pub(super) mod testing {
    use std::{
        io::Read as _,
        os::unix::net::UnixStream,
        sync::Arc,
    };

    use parking_lot::Mutex;
    use zbus::{Connection, object_server::SignalEmitter};

    use super::{super::bus::testing::Private, *};

    /// logind, which notes what it was asked and the other ends of what it gave out.
    #[derive(Default)]
    pub struct Login {
        pub asked: Arc<Mutex<Vec<String>>>,
        pub given: Arc<Mutex<Vec<UnixStream>>>,
    }

    #[zbus::interface(name = "org.freedesktop.login1.Manager")]
    impl Login {
        fn inhibit(&self, what: String, _who: String, _why: String, mode: String) -> OwnedFd {
            let (theirs, ours) = UnixStream::pair().unwrap();
            self.asked.lock().push(format!("Inhibit {what} {mode}"));
            self.given.lock().push(ours);
            OwnedFd::from(std::os::fd::OwnedFd::from(theirs))
        }

        fn suspend(&self, interactive: bool) -> zbus::fdo::Result<()> {
            self.asked.lock().push(format!("Suspend {interactive}"));
            Ok(())
        }

        fn power_off(&self, _interactive: bool) -> zbus::fdo::Result<()> {
            Err(zbus::fdo::Error::AccessDenied("not for you".into()))
        }

        #[zbus(signal)]
        pub async fn prepare_for_shutdown(to: &SignalEmitter<'_>, start: bool) -> zbus::Result<()>;
    }

    impl Login {
        pub fn serve(self, home: &Private) -> Connection {
            home.serve(LOGIN, LOGIN_PATH, self)
        }
    }

    /// Whether the other end is still held.
    pub fn is_held(end: &UnixStream) -> bool {
        end.set_nonblocking(true).unwrap();
        (&*end).read(&mut [0]).is_err()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use parking_lot::Mutex;

    use super::{
        super::bus::testing::Private,
        testing::{Login, is_held},
        *,
    };

    /// One type for the two services: what they were asked, and what is still held.
    struct Desktop(Arc<Mutex<Vec<String>>>);

    #[zbus::interface(name = "org.gnome.SessionManager")]
    impl Desktop {
        fn inhibit(&self, app: String, _window: u32, _why: String, flags: u32) -> u32 {
            self.0.lock().push(format!("{app} {flags}"));
            7
        }
        fn uninhibit(&self, cookie: u32) {
            self.0.lock().push(format!("undo {cookie}"));
        }
    }

    struct Xfce(Arc<Mutex<Vec<String>>>);

    #[zbus::interface(name = "org.freedesktop.PowerManagement.Inhibit")]
    impl Xfce {
        fn inhibit(&self, app: String, _why: String) -> u32 {
            self.0.lock().push(app);
            9
        }
        #[zbus(name = "UnInhibit")]
        fn un_inhibit(&self, cookie: u32) {
            self.0.lock().push(format!("undo {cookie}"));
        }
    }

    fn until(done: impl Fn() -> bool) {
        for _ in 0..200 {
            if done() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("waited 5 s");
    }

    #[test]
    fn the_desktop_is_asked_first_then_the_system() {
        let (session, system) = (Private::start(), Private::start());
        let error = NoSleep::on(session.bus, system.bus).err().unwrap().to_string();
        assert!(error.contains(LOGIN) && error.contains(PORTAL), "{error}");

        let login = Login::default();
        let (asked, given) = (login.asked.clone(), login.given.clone());
        let _login = login.serve(&system);
        let held = NoSleep::on(session.bus, system.bus).unwrap();
        assert_eq!(*asked.lock(), ["Inhibit idle block"]);
        let end = given.lock().pop().unwrap();
        assert!(is_held(&end));
        drop(held);
        until(|| !is_held(&end));

        for gnome in [false, true] {
            let said = Arc::<Mutex<Vec<String>>>::default();
            let _desktop = if gnome {
                session.serve(GNOME.name, GNOME.path, Desktop(said.clone()))
            } else {
                session.serve(POWER.name, POWER.path, Xfce(said.clone()))
            };
            let held = NoSleep::on(session.bus, system.bus).unwrap();
            let (asks, undoes) =
                if gnome { ("bolttorrent 4", "undo 7") } else { ("BoltTorrent", "undo 9") };
            assert_eq!(*said.lock(), [asks]);
            drop(held);
            until(|| *said.lock() == [asks, undoes]);
        }
        assert_eq!(asked.lock().len(), 1, "logind only where the desktop has no service");
    }

    #[test]
    fn a_refusal_is_not_asked_about_again_at_once() {
        let asked = std::cell::Cell::new(0);
        let no = || {
            asked.set(asked.get() + 1);
            anyhow::bail!("no")
        };
        let mut awake = Awake::default();
        for _ in 0..5 {
            awake.set_by(true, no);
        }
        assert_eq!(asked.get(), 1);
        awake.set_by(false, no);
        awake.set_by(true, no);
        assert_eq!(asked.get(), 2, "asked anew for the next download");
        awake.refused = None;
        awake.set_by(true, || Ok(NoSleep(None)));
        awake.set_by(true, no);
        assert!(awake.held.is_some() && asked.get() == 2);
    }

    #[test]
    fn sleep_is_asked_of_the_system_and_a_refusal_is_told() {
        let system = Private::start();
        assert!(ask_login(system.bus, "Suspend").is_err(), "no logind here");
        let login = Login::default();
        let asked = login.asked.clone();
        let _login = login.serve(&system);
        ask_login(system.bus, "Suspend").unwrap();
        assert_eq!(*asked.lock(), ["Suspend false"]);
        let error = format!("{:#}", ask_login(system.bus, "PowerOff").unwrap_err());
        assert!(error.contains("not for you"), "{error}");
    }
}
