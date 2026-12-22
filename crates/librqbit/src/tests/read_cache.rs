//! Issue #37: whole downloads over the loopback interface with the read cache on at both ends.

use std::{
    net::{Ipv4Addr, SocketAddr},
    path::Path,
    sync::Arc,
    time::Duration,
};

use crate::{
    AddTorrent, AddTorrentOptions, ConnectionOptions, CreateTorrentOptions, ListenerMode,
    ListenerOptions, ReadCache, ReadCacheConfig, ReadMode, Session, SessionOptions, TorrentFormat,
    tests::test_util::create_new_file_with_random_content,
};

async fn session(dir: &Path, cache: &Arc<ReadCache>) -> Arc<Session> {
    Session::new_with_opts(
        dir.to_owned(),
        SessionOptions {
            dht: None,
            disable_trackers: true,
            disable_local_service_discovery: true,
            listen: Some(ListenerOptions {
                mode: ListenerMode::TcpOnly,
                listen_addr: (Ipv4Addr::LOCALHOST, 0).into(),
                ipv4_only: true,
                ..Default::default()
            }),
            connect: Some(ConnectionOptions::default()),
            ipv4_only: true,
            read_cache: Some(cache.clone()),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

const FILES: [&str; 3] = ["a.bin", "b.bin", "c.bin"];

/// One seeder and three downloaders that also give each other what they have, so pieces are
/// written and read at the same time. All of them share one small cache, as Air and Intake do.
async fn swarm(mode: ReadMode, format: TorrentFormat) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Release");
    std::fs::create_dir_all(&root).unwrap();
    create_new_file_with_random_content(&root.join(FILES[0]), 3_000_077);
    create_new_file_with_random_content(&root.join(FILES[1]), 200);
    create_new_file_with_random_content(&root.join(FILES[2]), 5_000_000);
    let cache = Arc::new(ReadCache::new(ReadCacheConfig {
        mode,
        capacity: 2 << 20,
        window: 256 * 1024,
    }));
    let seeder = session(dir.path(), &cache).await;
    let (torrent, handle) = seeder
        .create_and_serve_torrent(
            &root,
            CreateTorrentOptions {
                piece_length: Some(256 * 1024),
                format,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    handle.wait_until_initialized().await.unwrap();

    let mut sessions = Vec::new();
    let mut peers: Vec<SocketAddr> = vec![seeder.listen_addr().unwrap()];
    for i in 0..3 {
        let s = session(&dir.path().join(format!("s{i}")), &cache).await;
        let out = dir.path().join(format!("out{i}"));
        let h = s
            .add_torrent(
                AddTorrent::from_bytes(torrent.as_bytes().unwrap()),
                Some(AddTorrentOptions {
                    output_folder: Some(out.to_str().unwrap().to_owned()),
                    initial_peers: Some(peers.clone()),
                    overwrite: true,
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .into_handle()
            .unwrap();
        peers.push(s.listen_addr().unwrap());
        sessions.push((s, h, out));
    }
    for (_, h, out) in &sessions {
        tokio::time::timeout(Duration::from_secs(60), h.wait_until_completed())
            .await
            .unwrap_or_else(|_| panic!("{mode:?} {format:?}: {}", h.stats()))
            .unwrap();
        for f in FILES {
            assert_eq!(
                std::fs::read(out.join(f)).unwrap(),
                std::fs::read(root.join(f)).unwrap(),
                "{mode:?} {format:?} {f}"
            );
        }
    }
    let s = cache.stats();
    assert!(s.requested_bytes >= 3 * 8_000_277, "{s:?}");
    assert!(s.hits > s.misses, "{mode:?}: {s:?}");
    for (s, ..) in &sessions {
        s.stop().await;
    }
    seeder.stop().await;
    // Every connection is gone: no room is left taken, and nothing of a stopped torrent stays.
    drop((sessions, seeder, handle));
    for _ in 0..100 {
        let s = cache.stats();
        if (s.resident_bytes, s.reserved_bytes) == (0, 0) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{:?}", cache.stats());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_swarm_with_the_read_cache_gets_every_byte_right() {
    swarm(ReadMode::Asked, TorrentFormat::V1).await;
    swarm(ReadMode::Ahead, TorrentFormat::Hybrid).await;
    swarm(ReadMode::Whole, TorrentFormat::V2).await;
}
