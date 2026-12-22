//! Issue #37: the journal and the DHT search by hand in a running session, against a DHT node
//! and a tracker on this computer. Nothing here leaves it.

use std::{
    net::{Ipv4Addr, SocketAddr},
    path::Path,
    sync::Arc,
    time::Duration,
};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::{
    AddTorrent, AddTorrentOptions, DhtSessionConfig, JournalEvent, JournalQuery,
    ManagedTorrent, Session, SessionOptions,
    dht::{DhtConfig, DhtState, Id20, SearchNow},
};

/// A one-piece torrent nobody has the data of.
fn torrent(name: &str, private: bool, tracker: Option<&str>) -> Vec<u8> {
    let mut out = b"d".to_vec();
    if let Some(t) = tracker {
        out.extend(format!("8:announce{}:{t}", t.len()).bytes());
    }
    out.extend(
        format!(
            "4:infod6:lengthi4e4:name{}:{name}12:piece lengthi16384e6:pieces20:{}",
            name.len(),
            "x".repeat(20)
        )
        .bytes(),
    );
    if private {
        out.extend(b"7:privatei1e");
    }
    out.extend(b"ee");
    out
}

async fn add(session: &Arc<Session>, dir: &Path, bytes: Vec<u8>) -> Arc<ManagedTorrent> {
    let handle = session
        .add_torrent(
            AddTorrent::from_bytes(bytes),
            Some(AddTorrentOptions {
                output_folder: Some(dir.to_str().unwrap().to_owned()),
                overwrite: true,
                ..Default::default()
            }),
        )
        .await
        .unwrap()
        .into_handle()
        .unwrap();
    until("live", || handle.live().is_some()).await;
    handle
}

async fn until(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !f() {
        assert!(std::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn events(session: &Session, hash: Id20) -> Vec<JournalEvent> {
    let q = JournalQuery {
        torrent: Some(hash),
        ..Default::default()
    };
    let lines = session.journal().query(&q);
    lines.into_iter().map(|e| e.event).collect()
}

/// A bootstrap node that knows one other: whatever it is asked, it names `node`. (A node gets into
/// a routing table by being named, not by answering.)
async fn bootstrap_to(node: SocketAddr, id: Id20) -> SocketAddr {
    let SocketAddr::V4(v4) = node else {
        panic!("{node}")
    };
    let socket = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = socket.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        loop {
            // On Windows an answer to a socket closed since comes back as an error.
            let Ok((n, from)) = socket.recv_from(&mut buf).await else {
                continue;
            };
            const TID: &[u8] = b"1:t2:";
            let Some(at) = buf[..n].windows(TID.len()).position(|w| w == TID) else {
                continue;
            };
            let mut out = b"d1:rd2:id20:".to_vec();
            out.extend([9; 20]);
            out.extend(b"5:nodes26:");
            out.extend(id.0);
            out.extend(v4.ip().octets());
            out.extend(v4.port().to_be_bytes());
            out.extend(b"e1:t2:");
            out.extend(&buf[at + TID.len()..][..2]);
            out.extend(b"1:y1:re");
            let _ = socket.send_to(&out, from).await;
        }
    });
    addr
}

/// A search by hand asks the node on this computer again and tells how many peers it found and
/// how many of them are new; a private torrent in the same session never gets to the DHT.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_search_by_hand_tells_what_it_found_and_a_private_torrent_never_searches() {
    let dir = tempfile::tempdir().unwrap();
    let loopback: SocketAddr = (Ipv4Addr::LOCALHOST, 0).into();
    let public = torrent("public", false, None);
    let hash = crate::torrent_from_bytes(&public).unwrap().info_hash;
    // The node keeps the hash as its own id: the nearest there is, so peers announce to it.
    let node = DhtState::with_config(DhtConfig {
        peer_id: Some(hash),
        listen_addr: Some(loopback),
        bootstrap_addrs: Some(Vec::new()),
        ..Default::default()
    })
    .await
    .unwrap();
    let entry = bootstrap_to(node.listen_addr(), hash).await.to_string();
    let session = Session::new_with_opts(
        dir.path().join("out"),
        SessionOptions {
            dht: Some(DhtSessionConfig {
                bootstrap_addrs: Some(vec![entry.clone()]),
                port: None,
                persistence: None,
            }),
            disable_trackers: true,
            disable_local_service_discovery: true,
            listen: None,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let handle = add(&session, dir.path(), public).await;
    let private = add(&session, dir.path(), torrent("private", true, None)).await;

    // The search it runs by itself finds nobody at first, and says so.
    let own_rounds = |found: u32| {
        let of = |e: &JournalEvent| *e == JournalEvent::DhtAsked { found };
        events(&session, hash).iter().filter(|e| of(e)).count()
    };
    until("its own round", || own_rounds(0) > 0).await;

    // Somebody else announces a peer to the node.
    let other = DhtState::with_config(DhtConfig {
        listen_addr: Some(loopback),
        bootstrap_addrs: Some(vec![entry.clone()]),
        ..Default::default()
    })
    .await
    .unwrap();
    let _announcing = other.get_peers(hash, Some(4321));
    let probe = DhtState::with_config(DhtConfig {
        listen_addr: Some(loopback),
        bootstrap_addrs: Some(vec![entry]),
        ..Default::default()
    })
    .await
    .unwrap();
    let mut seen = probe.get_peers(hash, None);
    tokio::time::timeout(
        Duration::from_secs(30),
        futures::StreamExt::next(&mut seen),
    )
    .await
    .expect("the node has the peer")
    .unwrap();

    let started = loop {
        // Its own rounds may be asking at this moment.
        let search = session.search_dht_now(&handle).unwrap();
        match search.result {
            SearchNow::Started { .. } => break search,
            SearchNow::Running => tokio::time::sleep(Duration::from_millis(20)).await,
            other => panic!("{other:?}"),
        }
    };
    let after = JournalQuery {
        after: started.line,
        torrent: Some(hash),
        ..Default::default()
    };
    let ended = || {
        session
            .journal()
            .query(&after)
            .into_iter()
            .find_map(|e| match e.event {
                JournalEvent::DhtSearchEnded { found, new } => Some((found, new)),
                _ => None,
            })
    };
    until("its end", || ended().is_some()).await;
    // Its own round may have found the peer a moment before: then it is not new.
    let known = own_rounds(1) > 0;
    assert!(ended() == Some((1, 1)) || known && ended() == Some((1, 0)), "{:?}", ended());
    assert!(events(&session, hash).contains(&JournalEvent::DhtSearchStarted));
    assert!(matches!(
        session.search_dht_now(&handle).unwrap().result,
        SearchNow::TooSoon { .. } | SearchNow::Running
    ));

    // The private one runs beside it all the time and never had a search in the DHT.
    let refused = session.search_dht_now(&private).unwrap_err().to_string();
    assert!(refused.contains("private"), "{refused}");
    let stats = session.get_dht().unwrap().stats();
    assert_eq!(stats.searched_hashes, 1);
    assert_eq!(events(&session, private.info_hash()), [JournalEvent::Started]);
    // Stopped: no search to wake, and the DHT forgets it.
    session.pause(&handle).await.unwrap();
    assert!(session.search_dht_now(&handle).is_err());
    until("its lookups gone", || {
        session.get_dht().unwrap().stats().searched_hashes == 0
    })
    .await;
    session.stop().await;
}

/// A private tracker's address holds the user's key, and its answers and errors may repeat it:
/// the journal has the tracker's host and its words without the key.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_trackers_key_never_reaches_the_journal() {
    const KEY: &str = "0123456789abcdef0123456789abcdef";
    let server = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let url = format!("http://{}/{KEY}/announce?passkey={KEY}", server.local_addr().unwrap());
    let said = format!("Unregistered torrent, see {url}\nyour key is {KEY}");
    let answer = format!("d14:failure reason{}:{said}e", said.len());
    let serving = tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = server.accept().await else {
                return;
            };
            let _ = s.read(&mut [0; 4096]).await;
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", answer.len());
            let _ = s.write_all(head.as_bytes()).await;
            let _ = s.write_all(answer.as_bytes()).await;
            let _ = s.shutdown().await;
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let session = Session::new_with_opts(
        dir.path().join("out"),
        SessionOptions {
            dht: None,
            disable_local_service_discovery: true,
            listen: None,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let handle = add(&session, dir.path(), torrent("private", true, Some(&url))).await;
    let failed = |e: &JournalEvent| matches!(e, JournalEvent::TrackerFailed { .. });
    let hash = handle.info_hash();
    until("the refusal", || events(&session, hash).iter().any(failed)).await;
    let all = events(&session, hash);
    assert!(
        all.contains(&JournalEvent::TrackerAsked { host: "127.0.0.1".into() }),
        "{all:?}"
    );
    for event in &all {
        let (words, inside) = (event.text(), format!("{event:?}"));
        assert!(!words.contains(KEY) && !inside.contains(KEY), "{inside}");
    }
    let refusal = all.iter().find(|e| failed(e)).unwrap().text();
    assert!(refusal.contains("Unregistered torrent"), "{refusal}");
    serving.abort();
    session.stop().await;
}
