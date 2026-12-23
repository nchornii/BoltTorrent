//! What the tests of the checks of chosen files need inside; the tests are in
//! `rest_tests/chosen.rs`, with the program's own storage and a peer.

use std::sync::LazyLock;

use tokio::sync::Semaphore;

use super::*;

/// Checks that wait before each look at their pieces, by torrent.
static GATES: LazyLock<Mutex<HashMap<String, Arc<Semaphore>>>> = LazyLock::new(Default::default);

pub(super) async fn wait_at_gate(hash: &str, stop: &CancellationToken) {
    let gate = GATES.lock().get(hash).cloned();
    if let Some(gate) = gate {
        tokio::select! {
            _ = gate.acquire() => {}
            _ = stop.cancelled() => {}
        }
    }
}

/// Holds the check of chosen files of this torrent once it has its turn, until it is dropped.
pub(in crate::engine) struct Gate(String, Arc<Semaphore>);

pub(in crate::engine) fn hold(hash: &str) -> Gate {
    let gate = Arc::new(Semaphore::new(0));
    GATES.lock().insert(hash.to_owned(), gate.clone());
    Gate(hash.to_owned(), gate)
}

impl Drop for Gate {
    fn drop(&mut self) {
        GATES.lock().remove(&self.0);
        self.1.add_permits(1000);
    }
}
