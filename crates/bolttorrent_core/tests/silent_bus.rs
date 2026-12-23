//! A system D-Bus that takes connections and never says a word: downloads tied to an adapter start,
//! and no command waits for it.
//!
//! The only test in this file on purpose: which D-Bus is asked is the whole process's.
#![cfg(target_os = "linux")]

mod common;

use std::time::{Duration, Instant};

use bolttorrent_core::Engine;
use common::*;

/// The threads that ask about adapters now.
fn asking() -> usize {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .flatten()
        .filter(|t| std::fs::read_to_string(t.path().join("comm")).is_ok_and(|c| c.trim() == "adapter-dns"))
        .count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_silent_bus_holds_up_nobody() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("bus");
    let _bus = std::os::unix::net::UnixListener::bind(&path).unwrap();
    // SAFETY: nothing else of this process reads the environment yet.
    unsafe { std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", format!("unix:path={}", path.display())) };

    let mut cfg = test_config(tmp.path());
    let loopback = std::mem::replace(&mut cfg.interface, "Air test adapter".to_owned());
    let probe = FakeProbe::new(&cfg.interface, false);
    let engine = Engine::start(cfg, probe, tokio::runtime::Handle::current()).unwrap();
    wait_until("Intake up without an adapter", 10, || engine.snapshot().intake_link.is_up()).await;

    let choosing = tokio::spawn({
        let engine = engine.clone();
        async move { engine.set_intake_adapter(Some(loopback)).await }
    });
    let (mut longest, mut threads) = (Duration::ZERO, 0);
    for round in 0u32.. {
        // While D-Bus is asked: a session on its way out holds a command up as well, before and after.
        let (begun, waits) = (Instant::now(), asking());
        engine.set_encryption(bolttorrent_core::Kind::Air, Default::default()).await.unwrap();
        threads = threads.max(waits);
        if waits > 0 {
            longest = longest.max(begun.elapsed());
        }
        if choosing.is_finished() && round > 20 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    choosing.await.unwrap().unwrap();
    wait_until("Intake up on the adapter", 10, || engine.snapshot().intake_link.is_up()).await;
    println!("the longest command: {longest:?}, threads at once: {threads}");
    assert_eq!(threads, 1, "one question at a time");
    assert!(longest < Duration::from_millis(500), "a command waited for D-Bus: {longest:?}");
    // The failure is remembered: nobody is asked again for a while, and no thread stays.
    for _ in 0..20 {
        assert_eq!(asking(), 0);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    engine.shutdown().await;
}
