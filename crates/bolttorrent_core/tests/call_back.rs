//! Issue #51: after a restart of BoltTorrent a torrent calls the peers it had, with no tracker to
//! name them. Everything runs on the loopback pseudo-adapter and 127.0.0.1, like `seed.rs`.

mod common;

use std::num::NonZeroU32;

use common::*;
use librqbit::{
    AddTorrent, AddTorrentOptions, Session, SessionOptions, limits::LimitsConfig,
};
use bolttorrent_core::{Engine, SeedState};
use tokio::runtime::Handle;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_calls_the_peers_of_last_time() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let tor = make_single(tmp.path(), 1, &tracker).await;
    let cfg = test_config(tmp.path());
    let peers_json = cfg.data_dir().join("peers.json");
    let start = async || {
        let probe = FakeProbe::new(&cfg.interface, true);
        let engine = Engine::start(cfg.clone(), probe, Handle::current()).unwrap();
        wait_link(&engine).await;
        engine
    };
    let engine = start().await;
    engine.add(&tor.torrent_file, tmp.path()).await.unwrap();
    wait_until("seeding", 20, || row(&engine, &tor.hash).state == SeedState::Seeding).await;

    // A slow download that nobody told of us, nor us of it: only the user names it, once.
    let slow = Session::new_with_opts(
        tmp.path().join("slow"),
        SessionOptions {
            ratelimits: LimitsConfig {
                download_bps: NonZeroU32::new(16 * 1024),
                ..Default::default()
            },
            disable_trackers: true,
            ..local_peer_options()
        },
    )
    .await
    .unwrap();
    let torrent = AddTorrent::from_bytes(std::fs::read(&tor.torrent_file).unwrap());
    let options = AddTorrentOptions { overwrite: true, ..Default::default() };
    let download = slow.add_torrent(torrent, Some(options)).await.unwrap().into_handle().unwrap();
    download.wait_until_initialized().await.unwrap();
    let listens = slow.listen_addr().unwrap();
    let addr = listens.to_string();
    let gives = |engine: &Engine| {
        let peers = engine.peers(&tor.hash).unwrap();
        peers.iter().any(|p| p.addr == addr && p.state == "live" && p.uploaded_bytes > 0)
    };
    engine.add_peers(&tor.hash, vec![listens]).await.unwrap();
    wait_until("a block for it", 20, || gives(&engine)).await;
    engine.shutdown().await;
    drop(engine);
    let saved = std::fs::read_to_string(&peers_json).unwrap();
    assert!(saved.contains(&addr) && saved.contains(&tor.hash), "{saved}");

    let engine = start().await;
    wait_until("it to be called again", 20, || gives(&engine)).await;
    assert!(!download.stats().finished, "it needs us no more: the test says nothing");

    // Met another way to the network than the one there is at the next start: not called.
    engine.shutdown().await;
    drop(engine);
    let mut file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&peers_json).unwrap()).unwrap();
    assert!(file["air_way"].is_string() && file["air"][&tor.hash].is_array(), "{file}");
    file["air_way"] = "another".into();
    std::fs::write(&peers_json, file.to_string()).unwrap();
    let engine = start().await;
    wait_until("seeding", 20, || row(&engine, &tor.hash).state == SeedState::Seeding).await;
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    assert!(engine.peers(&tor.hash).unwrap().is_empty(), "called over another way");

    // Gone from the list, gone from the file.
    engine.add_peers(&tor.hash, vec![listens]).await.unwrap();
    wait_until("it to be met again", 20, || gives(&engine)).await;
    engine.remove(&tor.hash, false).await.unwrap();
    engine.shutdown().await;
    let saved = std::fs::read_to_string(&peers_json).unwrap();
    assert!(!saved.contains(&addr) && !saved.contains(&tor.hash), "{saved}");
    slow.stop().await;
}
