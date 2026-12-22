//! The way of BoltTorrent's own web requests: feeds, indexers, search plugins, updates, DynDNS.
//! Straight out, or through the proxies of the environment (HTTP_PROXY, HTTPS_PROXY) with "Use
//! the system proxy" (`NetExtras::system_proxy`); never Air's adapter. The engine says which at
//! each request (`Engine::app_http_route`), so a change of the setting needs no restart.

use std::sync::{Arc, Weak};

use bolttorrent_core::HttpRoute;
#[cfg(not(target_family = "wasm"))]
use bolttorrent_core::Engine;
use parking_lot::Mutex;

/// Where the way is read.
#[derive(Clone)]
pub struct Route(Arc<dyn Fn() -> HttpRoute + Send + Sync>);

impl Route {
    /// The engine's word, as long as there is an engine.
    #[cfg(not(target_family = "wasm"))]
    pub fn of(engine: &Arc<Engine>) -> Self {
        let engine: Weak<Engine> = Arc::downgrade(engine);
        Self(Arc::new(move || {
            engine
                .upgrade()
                .map_or(HttpRoute::Direct, |e| e.app_http_route())
        }))
    }

    /// Always this way.
    pub fn fixed(way: HttpRoute) -> Self {
        Self(Arc::new(move || way.clone()))
    }

    pub fn now(&self) -> HttpRoute {
        (self.0)()
    }
}

impl Default for Route {
    /// Straight out.
    fn default() -> Self {
        Self::fixed(HttpRoute::Direct)
    }
}

#[cfg(not(target_family = "wasm"))]
type Make = dyn Fn(&HttpRoute) -> reqwest::Client + Send + Sync;

/// A client made for the way it goes, and made again when the way changes.
#[cfg(not(target_family = "wasm"))]
pub struct Client {
    route: Route,
    make: Box<Make>,
    made: Mutex<Option<(HttpRoute, reqwest::Client)>>,
}

#[cfg(not(target_family = "wasm"))]
impl Client {
    /// `make` gives a client the way (`HttpRoute::apply`) and everything else it needs.
    pub fn new(
        route: Route,
        make: impl Fn(&HttpRoute) -> reqwest::Client + Send + Sync + 'static,
    ) -> Self {
        Self {
            route,
            make: Box::new(make),
            made: Mutex::new(None),
        }
    }

    pub fn get(&self) -> reqwest::Client {
        let way = self.route.now();
        let mut made = self.made.lock();
        match made.as_ref() {
            Some((was, client)) if *was == way => client.clone(),
            _ => {
                let client = (self.make)(&way);
                *made = Some((way, client.clone()));
                client
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use bolttorrent_core::EnvProxy;

    use super::*;

    #[test]
    fn a_client_is_made_again_only_when_the_way_changes() {
        let way = Arc::new(Mutex::new(HttpRoute::Direct));
        let w = way.clone();
        let route = Route(Arc::new(move || w.lock().clone()));
        let made = Arc::new(AtomicUsize::new(0));
        let m = made.clone();
        let client = Client::new(route, move |_| {
            m.fetch_add(1, Ordering::SeqCst);
            crate::feed::straight()
        });
        client.get();
        client.get();
        assert_eq!(made.load(Ordering::SeqCst), 1);
        *way.lock() = HttpRoute::Env(EnvProxy {
            http: Some("http://127.0.0.1:9".into()),
            ..Default::default()
        });
        client.get();
        client.get();
        assert_eq!(made.load(Ordering::SeqCst), 2);
        *way.lock() = HttpRoute::Direct;
        client.get();
        assert_eq!(made.load(Ordering::SeqCst), 3);
        assert_eq!(Route::default().now(), HttpRoute::Direct);
    }
}
