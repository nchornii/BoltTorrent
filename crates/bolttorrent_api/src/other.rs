//! The calls of the page of a qBittorrent on another computer (issue #16, `views::remote`): the
//! real ones go to `bolttorrent_services::Remote`, the demo's are made up (`demo_remote`). None of
//! them touches this computer's torrents. A call that fails says why as a `RemoteFault`.

use std::{pin::Pin, sync::Arc};

use bolttorrent_services::{
    RemoteAct, RemoteAdd, RemoteAdded, RemoteConnected, RemoteDetails, RemoteEdit, RemoteFault,
    RemoteServer, RemoteServerAct, RemoteTab, RemoteView,
};
#[cfg(not(target_family = "wasm"))]
use bolttorrent_services::Services;

pub type RemoteCall<T> = Pin<Box<dyn Future<Output = Result<T, RemoteFault>> + Send>>;

pub trait RemoteApi: Send + Sync + 'static {
    /// The saved servers, and the id of the one that was open last.
    fn servers(&self) -> (Vec<RemoteServer>, Option<String>);
    /// The server of the open session.
    fn connected(&self) -> Option<RemoteServer>;
    /// Signs in and saves the server. `accept`: the fingerprint of the certificate the person
    /// just agreed to.
    fn connect(&self, edit: RemoteEdit, accept: Option<String>) -> RemoteCall<RemoteConnected>;
    /// Gives up a sign-in that is under way; the open session stays.
    fn give_up(&self);
    /// Signs out, and gives up a sign-in that is under way.
    fn disconnect(&self) -> RemoteCall<()>;
    /// Saves a server without connecting.
    fn save(&self, edit: RemoteEdit) -> RemoteCall<RemoteServer>;
    fn forget(&self, id: String) -> RemoteCall<()>;
    fn refresh(&self, id: String) -> RemoteCall<RemoteView>;
    fn details(&self, id: String, hash: String, tab: RemoteTab) -> RemoteCall<RemoteDetails>;
    fn add(&self, id: String, req: RemoteAdd) -> RemoteCall<RemoteAdded>;
    fn act(&self, id: String, hashes: Vec<String>, act: RemoteAct) -> RemoteCall<()>;
    fn server_act(&self, id: String, act: RemoteServerAct) -> RemoteCall<()>;
}

#[cfg(not(target_family = "wasm"))]
pub struct LiveRemote {
    services: Services,
    rt: tokio::runtime::Handle,
}

#[cfg(not(target_family = "wasm"))]
impl LiveRemote {
    pub fn new(services: Services, rt: tokio::runtime::Handle) -> Arc<Self> {
        Arc::new(Self { services, rt })
    }

    /// Runs a call on the services' threads: the window never waits for the network.
    fn call<T, F>(&self, f: impl FnOnce(Services) -> F + Send + 'static) -> RemoteCall<T>
    where
        T: Send + 'static,
        F: Future<Output = Result<T, RemoteFault>> + Send + 'static,
    {
        let services = self.services.clone();
        let task = self.rt.spawn(async move { f(services).await });
        Box::pin(async move { task.await.unwrap_or(Err(RemoteFault::NotConnected)) })
    }
}

#[cfg(not(target_family = "wasm"))]
impl RemoteApi for LiveRemote {
    fn servers(&self) -> (Vec<RemoteServer>, Option<String>) {
        let r = self.services.remote();
        (r.servers(), r.last())
    }

    fn connected(&self) -> Option<RemoteServer> {
        self.services.remote().connected()
    }

    fn connect(&self, edit: RemoteEdit, accept: Option<String>) -> RemoteCall<RemoteConnected> {
        self.call(async move |s| s.remote().connect(edit, accept).await)
    }

    fn give_up(&self) {
        self.services.remote().give_up();
    }

    fn disconnect(&self) -> RemoteCall<()> {
        // At once, not from a thread of the services: a sign-in that follows must not be the one
        // it gives up. Its goodbye to the server goes out in the background.
        let _rt = self.rt.enter();
        self.services.remote().disconnect();
        Box::pin(async { Ok(()) })
    }

    fn save(&self, edit: RemoteEdit) -> RemoteCall<RemoteServer> {
        self.call(async move |s| s.remote().save(edit))
    }

    fn forget(&self, id: String) -> RemoteCall<()> {
        self.call(async move |s| s.remote().forget(&id))
    }

    fn refresh(&self, id: String) -> RemoteCall<RemoteView> {
        self.call(async move |s| s.remote().refresh(&id).await)
    }

    fn details(&self, id: String, hash: String, tab: RemoteTab) -> RemoteCall<RemoteDetails> {
        self.call(async move |s| s.remote().details(&id, &hash, tab).await)
    }

    fn add(&self, id: String, req: RemoteAdd) -> RemoteCall<RemoteAdded> {
        self.call(async move |s| s.remote().add(&id, req).await)
    }

    fn act(&self, id: String, hashes: Vec<String>, act: RemoteAct) -> RemoteCall<()> {
        self.call(async move |s| s.remote().act(&id, hashes, act).await)
    }

    fn server_act(&self, id: String, act: RemoteServerAct) -> RemoteCall<()> {
        self.call(async move |s| s.remote().server_act(&id, act).await)
    }
}

/// In a browser: the page of another server is not there, as the browser's window is itself one
/// server's. Nothing is saved and nothing connects.
pub struct NoRemote;

fn none<T: Send + 'static>() -> RemoteCall<T> {
    Box::pin(async { Err(RemoteFault::NotConnected) })
}

impl RemoteApi for NoRemote {
    fn servers(&self) -> (Vec<RemoteServer>, Option<String>) {
        (Vec::new(), None)
    }

    fn connected(&self) -> Option<RemoteServer> {
        None
    }

    fn connect(&self, _: RemoteEdit, _: Option<String>) -> RemoteCall<RemoteConnected> {
        none()
    }

    fn give_up(&self) {}

    fn disconnect(&self) -> RemoteCall<()> {
        Box::pin(async { Ok(()) })
    }

    fn save(&self, _: RemoteEdit) -> RemoteCall<RemoteServer> {
        none()
    }

    fn forget(&self, _: String) -> RemoteCall<()> {
        none()
    }

    fn refresh(&self, _: String) -> RemoteCall<RemoteView> {
        none()
    }

    fn details(&self, _: String, _: String, _: RemoteTab) -> RemoteCall<RemoteDetails> {
        none()
    }

    fn add(&self, _: String, _: RemoteAdd) -> RemoteCall<RemoteAdded> {
        none()
    }

    fn act(&self, _: String, _: Vec<String>, _: RemoteAct) -> RemoteCall<()> {
        none()
    }

    fn server_act(&self, _: String, _: RemoteServerAct) -> RemoteCall<()> {
        none()
    }
}
