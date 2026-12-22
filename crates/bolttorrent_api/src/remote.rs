//! The engine of another computer: what the window in a browser runs on.

use std::sync::Arc;

use parking_lot::Mutex;

use super::{
    wire::{Ear, News, Now, RuleChange, calls},
    *,
};

/// How the window reaches the server, and what only the page around it can do.
pub trait Line: Send + Sync + 'static {
    /// Sends `body` to the server's `path`. An answer that is not a success is the error the
    /// call ended with.
    fn send(&self, path: &str, body: Vec<u8>) -> Call<Vec<u8>>;
    /// Ready while somebody can see the window: no news is asked for until then.
    fn watched(&self) -> BoxFuture<'static, ()>;
    fn sleep(&self, millis: u32) -> BoxFuture<'static, ()>;
    /// Gives the user a file (a browser's download).
    fn hand_over(&self, name: &str, bytes: Vec<u8>);
}

/// The window knows its Russian (`engine_ru.rs`).
const ON_SERVER: &str = "This is on the server's disk, a browser cannot open it";

pub struct Remote {
    line: Arc<dyn Line>,
    client: String,
    state: Mutex<State>,
    tx: async_channel::Sender<BackendEvent>,
    rx: async_channel::Receiver<BackendEvent>,
}

struct State {
    got: u64,
    snapshot: Option<Arc<Snapshot>>,
    now: Now,
}

impl Remote {
    /// Asks for the first news: the window opens on them. `client`: this window's own name.
    pub async fn connect(line: Arc<dyn Line>, client: String) -> anyhow::Result<Arc<Self>> {
        let first = listen(&*line, &client, 0).await?;
        let (tx, rx) = async_channel::unbounded();
        let remote = Arc::new(Self {
            line,
            client,
            state: Mutex::new(State {
                got: 0,
                snapshot: None,
                now: first.now.clone(),
            }),
            tx,
            rx,
        });
        remote.take(first);
        Ok(remote)
    }

    /// Passes the news on for as long as the page is open. `settings_changed` runs when
    /// somebody else changed the app's settings (true: the window's own too, from a file), `online` when the server is lost or back.
    pub async fn follow(self: Arc<Self>, settings_changed: impl Fn(bool), online: impl Fn(bool)) {
        let mut failed = 0u32;
        loop {
            self.line.watched().await;
            let got = self.state.lock().got;
            match listen(&*self.line, &self.client, got).await {
                Ok(news) => {
                    if failed > 1 {
                        online(true);
                    }
                    failed = 0;
                    if news.settings_changed || news.settings_imported || news.fresh {
                        settings_changed(news.settings_imported);
                    }
                    self.take(news);
                }
                Err(_) => {
                    failed += 1;
                    // A single one is a hiccup of the network, or the page waking up.
                    if failed == 2 {
                        online(false);
                    }
                    self.line.sleep(1000 * failed.min(5)).await;
                }
            }
        }
    }

    fn take(&self, news: News) {
        let mut state = self.state.lock();
        state.got = news.batch;
        state.now = news.now;
        let mut events = news.events;
        if news.fresh {
            state.snapshot = None;
            events.push(BackendEvent::RssChanged);
        }
        if let Some(step) = news.snapshot {
            let next = step.onto(state.snapshot.as_deref()).map(Arc::new);
            match &next {
                Some(s) => events.push(BackendEvent::Snapshot(s.clone())),
                // Not from the one we have: the server sends all of it again.
                None => state.got = 0,
            }
            state.snapshot = next;
        }
        drop(state);
        for e in events {
            let _ = self.tx.try_send(e);
        }
    }

    /// A call that is not one of the window's trait (`hub::Hub::call`).
    pub fn ask<A, T>(&self, name: &str, args: &A) -> Call<T>
    where
        A: serde::Serialize + ?Sized,
        T: serde::de::DeserializeOwned + Send + 'static,
    {
        let body = match serde_json::to_vec(args) {
            Ok(body) => body,
            Err(e) => return ready(Err(e.into())),
        };
        let answer = self.line.send(&format!("call/{name}"), body);
        Box::pin(async move { Ok(serde_json::from_slice(&answer.await?)?) })
    }

    /// Sends a file of the user's to the server; the answer is its path there.
    pub fn upload(&self, name: &str, bytes: Vec<u8>) -> Call<String> {
        let name: String = name.bytes().map(|b| format!("{b:02x}")).collect();
        let answer = self.line.send(&format!("upload/{name}"), bytes);
        Box::pin(async move { Ok(serde_json::from_slice(&answer.await?)?) })
    }

    /// The window's own settings (`window.json`) as they are, after `changed` was written.
    pub fn prefs(
        &self,
        changed: Option<bolttorrent_services::WindowKeys>,
    ) -> Call<serde_json::Map<String, serde_json::Value>> {
        let body = match serde_json::to_vec(&changed) {
            Ok(body) => body,
            Err(e) => return ready(Err(e.into())),
        };
        let answer = self.line.send("prefs", body);
        Box::pin(async move { Ok(serde_json::from_slice(&answer.await?)?) })
    }

    pub fn line(&self) -> &Arc<dyn Line> {
        &self.line
    }

    fn fetch_file(&self, call: &str, hash: &str, to: &str) -> Call<()> {
        let answer = self.line.send(&format!("{call}/{hash}"), Vec::new());
        let (line, to) = (self.line.clone(), to.to_owned());
        Box::pin(async move {
            let name = to.rsplit(['/', '\\']).next().unwrap_or(&to);
            line.hand_over(name, answer.await?);
            Ok(())
        })
    }
}

async fn listen(line: &dyn Line, client: &str, got: u64) -> anyhow::Result<News> {
    let ear = Ear {
        client: client.to_owned(),
        got,
    };
    let answer = line.send("news", serde_json::to_vec(&ear)?).await?;
    Ok(serde_json::from_slice(&answer)?)
}

macro_rules! ask_the_server {
    ($($name:ident($($arg:ident[$($t:tt)*]),*) -> [$r:ty];)*) => {
        $(fn $name(&self, $($arg: $($t)*),*) -> Call<$r> {
            self.ask(stringify!($name), &(0u8, $(&$arg,)*))
        })*
    };
}

impl Backend for Remote {
    calls!(ask_the_server);

    fn is_demo(&self) -> bool {
        false
    }

    fn events(&self) -> async_channel::Receiver<BackendEvent> {
        self.rx.clone()
    }

    fn set_webui(&self, settings: WebUiSettings, password: Option<String>) -> Call<()> {
        let dyndns = settings.dyndns_password.clone();
        self.ask("set_webui", &(settings, password, dyndns))
    }

    fn rss_set_rules(&self, rules: Vec<RssRule>) -> Call<()> {
        let rules: RuleChange = rules
            .into_iter()
            .map(|r| {
                let take_state = r.take_state;
                (r, take_state)
            })
            .collect();
        self.ask("rss_set_rules", &rules)
    }

    fn reveal(&self, path: &str) -> Call<()> {
        ready(Err(anyhow::anyhow!("{ON_SERVER}: {path}")))
    }

    fn open_in_player(&self, _hash: &str, _file_index: Option<u32>) -> Call<()> {
        ready(Err(anyhow::anyhow!(ON_SERVER)))
    }

    /// The server's disk is not this computer's: the file comes to the user as a download.
    fn save_torrent(&self, hash: &str, to: String) -> Call<()> {
        self.fetch_file("torrent", hash, &to)
    }

    fn save_cached_torrent(&self, info_hash: &str, to: String) -> Call<()> {
        self.fetch_file("cached", info_hash, &to)
    }

    fn remote(&self) -> Arc<dyn RemoteApi> {
        Arc::new(other::NoRemote)
    }

    fn damaged_settings(&self) -> Option<String> {
        self.state.lock().now.damaged_settings.clone()
    }

    fn qb_progress(&self) -> Option<(usize, usize)> {
        self.state.lock().now.qb_progress
    }

    fn session_paused(&self, kind: Option<Kind>) -> bool {
        let now = &self.state.lock().now;
        match kind {
            Some(Kind::Air) => now.air_paused,
            Some(Kind::Intake) => now.intake_paused,
            None => now.air_paused || now.intake_paused,
        }
    }

    fn update_view(&self) -> UpdateView {
        self.state.lock().now.update.clone()
    }
}
