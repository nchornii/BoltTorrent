//! Notifications on Linux (`org.freedesktop.Notifications`), written like the Windows ones
//! (`tauri_winrt_notification::Toast`), so `notify` says everything once. All of them share one
//! listener for what is pressed; what a server cannot do (buttons, markup) it is not asked for.

use std::{
    collections::{BTreeMap, HashMap},
    convert::Infallible,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use futures::StreamExt as _;
use tokio::sync::Mutex;
use zbus::{MatchRule, MessageStream, names::OwnedUniqueName, zvariant::Value};

use super::bus::{self, Bus, SESSION};

type Activated = Arc<dyn Fn(Option<String>) -> Result<(), Infallible> + Send + Sync>;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// The action of a click on the notification itself.
const CLICK: &str = "default";
/// A server that never says that one is closed must not fill the memory.
const MOST_WAITING: usize = 128;

pub enum IconCrop {
    Square,
}

pub enum Duration {
    Long,
}

#[derive(Clone)]
pub struct Toast {
    title: String,
    text: String,
    icon: Option<PathBuf>,
    /// Stays in front until it is answered or its minute is over.
    long: bool,
    sound: bool,
    /// Label and id.
    buttons: Vec<(String, String)>,
    activated: Option<Activated>,
}

impl Toast {
    pub fn new(_app: &str) -> Self {
        Self {
            title: String::new(),
            text: String::new(),
            icon: None,
            long: false,
            sound: true,
            buttons: Vec::new(),
            activated: None,
        }
    }

    pub fn title(mut self, title: &str) -> Self {
        self.title = title.to_owned();
        self
    }

    pub fn text1(mut self, text: &str) -> Self {
        self.text = text.to_owned();
        self
    }

    pub fn icon(mut self, path: &Path, _: IconCrop, _: &str) -> Self {
        self.icon = Some(path.to_path_buf());
        self
    }

    pub fn sound(mut self, sound: bool) -> Self {
        self.sound = sound;
        self
    }

    pub fn duration(mut self, _: Duration) -> Self {
        self.long = true;
        self
    }

    pub fn add_button(mut self, label: &str, id: &str) -> Self {
        self.buttons.push((label.to_owned(), id.to_owned()));
        self
    }

    pub fn on_activated(
        mut self,
        f: impl Fn(Option<String>) -> Result<(), Infallible> + Send + Sync + 'static,
    ) -> Self {
        self.activated = Some(Arc::new(f));
        self
    }

    /// Hands it to the desktop. An error: nobody shows notifications there.
    pub fn show(self) -> anyhow::Result<()> {
        static DESK: Desk = Desk::new(&SESSION);
        DESK.show(self)
    }
}

static OPEN: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// What a click on a notification does: the window comes up, as on Windows.
pub fn on_click(open: impl Fn() + Send + Sync + 'static) {
    let _ = OPEN.set(Box::new(open));
}

/// What the notification server of the desktop can do.
#[derive(Clone, Copy)]
struct Can {
    actions: bool,
    markup: bool,
}

#[derive(Default)]
struct Shown {
    /// Our name on the bus while its signals are listened to.
    listening: Option<OwnedUniqueName>,
    can: Option<Can>,
    /// By the id the server gave each.
    waiting: BTreeMap<u32, Option<Activated>>,
}

struct Desk {
    bus: &'static Bus,
    /// Held while a notification is on its way: a press that comes with the answer waits until
    /// its id is known.
    shown: Mutex<Shown>,
}

impl Desk {
    const fn new(bus: &'static Bus) -> Self {
        Self {
            bus,
            shown: Mutex::const_new(Shown {
                listening: None,
                can: None,
                waiting: BTreeMap::new(),
            }),
        }
    }

    fn show(&'static self, toast: Toast) -> anyhow::Result<()> {
        bus::wait(std::time::Duration::from_secs(30), async move { Ok(self.send(toast).await?) })
    }

    async fn send(&'static self, toast: Toast) -> zbus::Result<()> {
        let mut shown = self.shown.lock().await;
        self.listen(&mut shown).await?;
        let can = match shown.can {
            Some(can) => can,
            None => {
                let answer = self.bus.call(NAME, PATH, NAME, "GetCapabilities", &()).await?;
                let list: Vec<String> = answer.body().deserialize()?;
                let has = |what: &str| list.iter().any(|c| c == what);
                *shown.can.insert(Can { actions: has("actions"), markup: has("body-markup") })
            }
        };
        let icon = toast.icon.as_deref().and_then(|p| url::Url::from_file_path(p).ok());
        let text = if can.markup { escaped(&toast.text) } else { toast.text };
        // Most servers show no name for it; those with a menu of actions do.
        let click = (crate::notify::localize("Open", "Открыть").to_owned(), CLICK.to_owned());
        let actions: Vec<&str> = std::iter::once(&click)
            .chain(&toast.buttons)
            .filter(|_| can.actions)
            .flat_map(|(label, id)| [id.as_str(), label.as_str()])
            .collect();
        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        hints.insert("desktop-entry", super::APP.into());
        if toast.sound {
            hints.insert("sound-name", "message-new-instant".into());
        } else {
            hints.insert("suppress-sound", true.into());
        }
        // Critical ones stay in front; the one that counts down has nothing to say after its minute.
        let stays_ms: i32 = if toast.long {
            hints.insert("urgency", 2u8.into());
            60_000
        } else {
            -1
        };
        let icon = icon.as_ref().map_or(super::APP, url::Url::as_str);
        let body = ("BoltTorrent", 0u32, icon, &toast.title, &text, actions, hints, stays_ms);
        let answer = self.bus.call(NAME, PATH, NAME, "Notify", &body).await?;
        shown.waiting.insert(answer.body().deserialize()?, toast.activated);
        // The oldest has the lowest number.
        while shown.waiting.len() > MOST_WAITING {
            shown.waiting.pop_first();
        }
        Ok(())
    }

    /// Begins to listen on this connection, once and before anything is sent over it.
    async fn listen(&'static self, shown: &mut Shown) -> zbus::Result<()> {
        let conn = self.bus.connection().await?;
        let own = conn.unique_name().cloned();
        if shown.listening.is_some() && shown.listening == own {
            return Ok(());
        }
        let signals = || MatchRule::builder().msg_type(zbus::message::Type::Signal);
        let presses = signals().interface(NAME)?.path(PATH)?.build();
        let presses = MessageStream::for_match_rule(presses, &conn, None).await?;
        let servers = signals()
            .interface("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .add_arg(NAME)?
            .build();
        let servers = MessageStream::for_match_rule(servers, &conn, None).await?;
        *shown = Shown { listening: own, ..Shown::default() };
        tokio::spawn(async move {
            let mut signals = futures::stream::select(presses, servers);
            while let Some(signal) = signals.next().await {
                let Ok(signal) = signal else { continue };
                self.heard(&signal).await;
            }
        });
        Ok(())
    }

    async fn heard(&self, signal: &zbus::Message) {
        let (header, body) = (signal.header(), signal.body());
        let mut shown = self.shown.lock().await;
        match header.member().map(|m| m.as_str()) {
            Some("ActionInvoked") => {
                let Ok((id, action)) = body.deserialize::<(u32, String)>() else { return };
                let Some(activated) = shown.waiting.get(&id).cloned() else { return };
                // Not on this thread: what was asked for may ask the desktop itself.
                tokio::task::spawn_blocking(move || {
                    let button = (action != CLICK).then_some(action);
                    if button.is_none()
                        && let Some(open) = OPEN.get()
                    {
                        open();
                    }
                    if let Some(activated) = activated {
                        let Ok(()) = activated(button);
                    }
                });
            }
            Some("NotificationClosed") => {
                if let Ok((id, _)) = body.deserialize::<(u32, u32)>() {
                    shown.waiting.remove(&id);
                }
            }
            // Another server, with abilities of its own and with none of our notifications.
            Some("NameOwnerChanged") => {
                shown.can = None;
                if body.deserialize::<(String, String, String)>().is_ok_and(|(_, old, _)| !old.is_empty()) {
                    shown.waiting.clear();
                }
            }
            _ => {}
        }
    }
}

/// A name with `<` or `&` in it is text, no markup.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver, Sender};

    use parking_lot::Mutex as Lock;
    use zbus::{Connection, object_server::SignalEmitter, zvariant::OwnedValue};

    use super::{super::bus::testing::Private, *};

    #[derive(Debug, Clone)]
    struct Got {
        icon: String,
        title: String,
        text: String,
        actions: Vec<String>,
        hints: Vec<String>,
        stays_ms: i32,
    }

    struct Server {
        can: Vec<&'static str>,
        next: u32,
        /// Pressed before the program knows the id of its notification.
        press_at_once: bool,
        got: Sender<Got>,
    }

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Server {
        fn get_capabilities(&self) -> Vec<&'static str> {
            self.can.clone()
        }

        #[expect(clippy::too_many_arguments)]
        async fn notify(
            &mut self,
            _app: String,
            _replaces: u32,
            icon: String,
            title: String,
            text: String,
            actions: Vec<String>,
            hints: HashMap<String, OwnedValue>,
            stays_ms: i32,
            #[zbus(signal_emitter)] to: SignalEmitter<'_>,
        ) -> u32 {
            self.next += 1;
            let mut hints: Vec<_> = hints.into_keys().collect();
            hints.sort();
            self.got.send(Got { icon, title, text, actions, hints, stays_ms }).unwrap();
            if self.press_at_once {
                Self::action_invoked(&to, self.next, "show").await.unwrap();
            }
            self.next
        }

        #[zbus(signal)]
        async fn action_invoked(to: &SignalEmitter<'_>, id: u32, action: &str) -> zbus::Result<()>;

        #[zbus(signal)]
        async fn notification_closed(to: &SignalEmitter<'_>, id: u32, why: u32)
        -> zbus::Result<()>;
    }

    fn server(home: &Private, can: &[&'static str], press_at_once: bool) -> (Connection, Receiver<Got>) {
        let (got, seen) = mpsc::channel();
        let server = Server { can: can.to_vec(), next: 0, press_at_once, got };
        (home.serve(NAME, PATH, server), seen)
    }

    fn press(server: &Connection, id: u32, action: &'static str) {
        let server = server.clone();
        bus::wait(std::time::Duration::from_secs(5), async move {
            let to = SignalEmitter::new(&server, PATH)?;
            Server::action_invoked(&to, id, action).await?;
            Ok(Server::notification_closed(&to, id, 2).await?)
        })
        .unwrap();
    }

    fn toast(pressed: &Arc<Lock<Vec<String>>>) -> Toast {
        let pressed = pressed.clone();
        Toast::new("x").title("Done").text1("A <b> & c").add_button("Show", "show").on_activated(
            move |id| {
                pressed.lock().push(id.unwrap_or_else(|| "the notification".into()));
                Ok(())
            },
        )
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        for _ in 0..200 {
            if done() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("{what}: waited 5 s");
    }

    fn threads() -> usize {
        std::fs::read_dir("/proc/self/task").unwrap().count()
    }

    #[test]
    fn presses_reach_the_one_they_are_for_and_a_new_server_is_noticed() {
        let home = Private::start();
        let desk: &'static Desk = Box::leak(Box::new(Desk::new(home.bus)));
        let pressed = Arc::<Lock<Vec<String>>>::default();
        assert!(desk.show(toast(&pressed)).is_err(), "nobody shows notifications here");

        let (first, seen) = server(&home, &["actions", "body", "body-markup"], false);
        let icon = Path::new("/home/ann/My data/icon.png");
        desk.show(toast(&pressed).icon(icon, IconCrop::Square, "").sound(false)).unwrap();
        let got = seen.recv().unwrap();
        assert_eq!(got.icon, "file:///home/ann/My%20data/icon.png");
        assert_eq!((got.title.as_str(), got.text.as_str()), ("Done", "A &lt;b&gt; &amp; c"));
        assert_eq!(got.actions, ["default", "Open", "show", "Show"]);
        assert_eq!((got.stays_ms, got.hints), (-1, vec!["desktop-entry".into(), "suppress-sound".into()]));

        let other = Arc::<Lock<Vec<String>>>::default();
        desk.show(toast(&other).duration(Duration::Long)).unwrap();
        let got = seen.recv().unwrap();
        assert_eq!(got.stays_ms, 60_000);
        assert!(got.hints.contains(&"urgency".to_owned()) && got.hints.contains(&"sound-name".to_owned()));
        press(&first, 2, "show");
        until("the second is pressed", || *other.lock() == ["show"]);
        press(&first, 1, "default");
        until("the first is clicked", || *pressed.lock() == ["the notification"]);
        // Closed: a late press of it does nothing.
        press(&first, 1, "show");

        // Many that nobody closes hold no threads, and not all of them are remembered.
        let before = threads();
        for _ in 0..MOST_WAITING + 20 {
            desk.show(toast(&pressed)).unwrap();
        }
        // The tests beside this one have threads of their own, but not that many.
        assert!(threads() < before + MOST_WAITING, "{} threads after {before}", threads());
        assert_eq!(bus::wait(std::time::Duration::from_secs(5), async { Ok(desk.shown.lock().await.waiting.len()) }).unwrap(), MOST_WAITING);

        // The server is started again as another one: without buttons and markup.
        drop(first);
        until("the old one is gone", || {
            bus::wait(std::time::Duration::from_secs(5), async { Ok(desk.shown.lock().await.waiting.is_empty()) }).unwrap()
        });
        let (_second, seen) = server(&home, &["body"], false);
        until("the new one gets it", || desk.show(toast(&pressed)).is_ok());
        let got = seen.recv().unwrap();
        assert_eq!((got.text.as_str(), got.actions.len()), ("A <b> & c", 0));
        assert_eq!(*pressed.lock(), ["the notification"]);
    }

    /// The press may come before the answer that tells the notification's id.
    #[test]
    fn a_press_faster_than_the_answer_is_not_lost() {
        let home = Private::start();
        let desk: &'static Desk = Box::leak(Box::new(Desk::new(home.bus)));
        let (_server, _seen) = server(&home, &["actions"], true);
        let pressed = Arc::<Lock<Vec<String>>>::default();
        for n in 1..=20 {
            desk.show(toast(&pressed)).unwrap();
            until("it is pressed", || pressed.lock().len() == n);
        }
    }
}
