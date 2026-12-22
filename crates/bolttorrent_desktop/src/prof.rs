//! A tiny render profiler for performance work: `BOLTTORRENT_PROFILE=<file>` makes the views
//! count their renders and the time they take, and every 5 s a line per view is appended to
//! the file (renders per second, milliseconds per second). Off, it costs one relaxed load.
//!
//! ```ignore
//! let _p = crate::prof::probe("hero");   // at the top of a render
//! ```

use std::{
    collections::BTreeMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU8, Ordering},
},
    time::Duration,
};
use web_time::Instant;

/// 0 not decided yet, 1 off, 2 on.
static STATE: AtomicU8 = AtomicU8::new(0);
static TABLE: OnceLock<Mutex<BTreeMap<&'static str, (u64, Duration)>>> = OnceLock::new();

fn on() -> bool {
    match STATE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let Some(path) = std::env::var_os("BOLTTORRENT_PROFILE") else {
                STATE.store(1, Ordering::Relaxed);
                return false;
            };
            STATE.store(2, Ordering::Relaxed);
            TABLE.get_or_init(Default::default);
            std::thread::spawn(move || dump(path.into()));
            true
        }
    }
}

fn dump(path: std::path::PathBuf) {
    use std::io::Write as _;
    let every = Duration::from_secs(5);
    loop {
        std::thread::sleep(every);
        let Some(table) = TABLE.get() else { return };
        let taken = std::mem::take(&mut *table.lock().unwrap_or_else(|e| e.into_inner()));
        let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        else {
            continue;
        };
        let secs = every.as_secs_f64();
        let _ = writeln!(f, "--");
        for (name, (n, t)) in taken {
            let _ = writeln!(
                f,
                "{name:<14} {:>6.1}/s {:>7.2} ms/s",
                n as f64 / secs,
                t.as_secs_f64() * 1000. / secs
            );
        }
    }
}

pub struct Probe {
    name: &'static str,
    at: Instant,
}

/// Counts one render of `name` and its time, until the probe drops.
pub fn probe(name: &'static str) -> Option<Probe> {
    on().then(|| Probe {
        name,
        at: Instant::now(),
    })
}

impl Drop for Probe {
    fn drop(&mut self) {
        if let Some(table) = TABLE.get() {
            let mut t = table.lock().unwrap_or_else(|e| e.into_inner());
            let e = t.entry(self.name).or_default();
            e.0 += 1;
            e.1 += self.at.elapsed();
        }
    }
}
