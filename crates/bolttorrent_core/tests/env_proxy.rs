//! A proxy that the system gives every program (HTTP_PROXY, HTTPS_PROXY): Intake goes through it
//! only with "Use the system proxy", and never to a local indexer. Alone in its own test program:
//! the environment is the whole process's, and the other tests must not go through the proxy
//! set here.

mod common;

use common::*;
use bolttorrent_core::{AddRequest, Engine, EnvProxy, HttpRoute, Source};
use tokio::runtime::Handle;

/// The proxy is a server of this computer that serves the .torrent for a far address no name
/// lookup finds (`.invalid`): a link to it opens only through the proxy, and the proxy's log
/// says which requests went through it. Intake has no proxy of its own in the settings.
#[test]
fn intake_takes_the_proxy_of_the_environment_only_when_asked() {
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
    // SAFETY: the only thread of this program that runs yet; the runtime starts below.
    unsafe {
        for name in ["HTTP_PROXY", "http_proxy", "HTTPS_PROXY", "https_proxy"] {
            std::env::set_var(name, &proxy_url);
        }
        for name in ["ALL_PROXY", "all_proxy", "NO_PROXY", "no_proxy", "REQUEST_METHOD"] {
            std::env::remove_var(name);
        }
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        init_logs();
        let tmp = tempfile::tempdir().unwrap();
        let tracker = FakeTracker::start().await;
        let tor = make_single(tmp.path(), 1, &tracker).await;
        let bytes = std::fs::read(&tor.torrent_file).unwrap();
        let far = "http://far.invalid/dl/1.torrent";
        let http = FakeHttp::start_on(
            proxy,
            vec![
                ("/dl/1.torrent", HttpReply::Body(bytes.clone())),
                ("/dl/2.torrent", HttpReply::Body(bytes.clone())),
                (far, HttpReply::Body(bytes.clone())),
            ],
        )
        .await;
        let through = || {
            http.hits
                .lock()
                .iter()
                .filter(|(path, _)| path.starts_with("http://"))
                .count()
        };
        let cfg = test_config(tmp.path());
        let engine = Engine::start(
            cfg.clone(),
            FakeProbe::new(&cfg.interface, true),
            Handle::current(),
        )
        .unwrap();
        wait_link(&engine).await;
        wait_until("Intake is up", 15, || engine.snapshot().intake_link.is_up()).await;

        // Off, the default: the variables are there, BoltTorrent does not go through them.
        assert_eq!(engine.app_http_route(), HttpRoute::Direct);
        let got = engine.fetch_over_intake(far, 1 << 20).await;
        assert_eq!(through(), 0, "went through the proxy: {got:?}");

        // On: Intake's links and BoltTorrent's own requests go through it.
        let mut net = engine.net_extras().settings;
        net.system_proxy = true;
        engine.set_net_extras(net).await.unwrap();
        wait_until("Intake is up again", 15, || engine.snapshot().intake_link.is_up()).await;
        let env = EnvProxy {
            http: Some(proxy_url.clone()),
            https: Some(proxy_url.clone()),
            ..Default::default()
        };
        assert_eq!(engine.app_http_route(), HttpRoute::Env(env));
        let body = engine.fetch_over_intake(far, 1 << 20).await.unwrap();
        assert_eq!((body.as_ref(), through()), (bytes.as_slice(), 1));

        // Never between two programs of this computer: a local indexer's link is fetched
        // directly, by the session's client and when it is added.
        let local = format!("http://{}/dl/2.torrent", http.addr);
        engine.fetch_over_intake(&local, 1 << 20).await.unwrap();
        let hash = engine
            .add_request(AddRequest {
                start_paused: true,
                ..intake(
                    Source::Url(format!("http://{}/dl/1.torrent", http.addr)),
                    tmp.path().join("dl"),
                )
            })
            .await
            .unwrap();
        assert_eq!(hash, tor.hash);
        assert_eq!(through(), 1);
        let direct: Vec<String> = http.hits.lock().iter().map(|(p, _)| p.clone()).collect();
        assert!(direct.contains(&"/dl/1.torrent".to_owned()), "{direct:?}");
        assert!(direct.contains(&"/dl/2.torrent".to_owned()), "{direct:?}");
        engine.shutdown().await;
    });
}
