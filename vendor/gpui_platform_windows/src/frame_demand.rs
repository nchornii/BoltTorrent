//! BoltTorrent's own file: which windows want a frame.
//!
//! The vsync thread used to invalidate every window at every refresh of the display, hidden ones
//! too: 143 empty WM_PAINT a second here, some 5 % of a core, for a window on which nothing
//! moves. GPUI says when a window wants a frame (`PlatformWindow::frame_waker` and
//! `schedule_frame`, as the Mac's and the web's windows are driven), so the thread rests while
//! no window does, and looks round [`LOOK_EVERY`] all the same.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use parking_lot::{Condvar, Mutex};

/// For how many refreshes one demand invalidates the window: a frame that had to be put off (a
/// draw was under way) comes with one of the next.
const LINGER: u32 = 8;

/// How often the resting thread looks whether a window was shown or hidden and whether the
/// graphics device is lost. Every window is invalidated that often all the same: a demand nobody
/// told of waits this long at most.
pub(crate) const LOOK_EVERY: Duration = Duration::from_millis(100);

/// Where the vsync thread rests.
#[derive(Default)]
pub(crate) struct VsyncRest {
    called: Mutex<bool>,
    bell: Condvar,
}

impl VsyncRest {
    fn ring(&self) {
        *self.called.lock() = true;
        self.bell.notify_one();
    }

    /// Until a window wants a frame, [`LOOK_EVERY`] at most; at once if one asked since the last rest.
    /// Whether one asked.
    pub(crate) fn rest(&self) -> bool {
        let mut called = self.called.lock();
        if !*called {
            self.bell.wait_for(&mut called, LOOK_EVERY);
        }
        std::mem::take(&mut *called)
    }
}

/// How much longer a window wants frames.
pub(crate) struct FrameDemand {
    left: AtomicU32,
    rest: Arc<VsyncRest>,
}

impl FrameDemand {
    pub(crate) fn new(rest: Arc<VsyncRest>) -> Self {
        Self {
            left: AtomicU32::new(LINGER),
            rest,
        }
    }

    /// The window wants a frame with the next refresh.
    pub(crate) fn want(&self) {
        if self.left.swap(LINGER, Ordering::AcqRel) == 0 {
            self.rest.ring();
        }
    }

    /// One refresh of the demand, for the vsync thread: whether there was one. A window that
    /// cannot be seen draws nothing, so it has none; shown, it paints at once and asks anew.
    pub(crate) fn take(&self, presentable: bool) -> bool {
        if !presentable {
            self.left.store(0, Ordering::Release);
            return false;
        }
        self.left
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_demand_lasts_a_few_refreshes_and_ends() {
        let demand = FrameDemand::new(Arc::default());
        let took = (0..100).filter(|_| demand.take(true)).count();
        assert_eq!(took, LINGER as usize, "a new window is drawn");
        assert!(!demand.take(true));
        demand.want();
        demand.want();
        assert_eq!((0..100).filter(|_| demand.take(true)).count(), LINGER as usize);
        demand.want();
        assert!(!demand.take(false), "a hidden window draws nothing");
        assert!(!demand.take(true));
    }

    #[test]
    fn the_rest_ends_when_a_window_wants_a_frame() {
        let rest = Arc::new(VsyncRest::default());
        let demand = Arc::new(FrameDemand::new(rest.clone()));
        while demand.take(true) {}
        // Asked before the rest began: there is none.
        demand.want();
        assert!(rest.rest());
        // Nobody asks: it ends by itself.
        while demand.take(true) {}
        let at = Instant::now();
        assert!(!rest.rest());
        assert!(at.elapsed() >= LOOK_EVERY / 2);
        // Asked from the UI thread meanwhile. (A busy computer may be late with it by a rest.)
        let asked = std::thread::spawn({
            let demand = demand.clone();
            move || {
                std::thread::sleep(LOOK_EVERY / 10);
                demand.want();
            }
        });
        assert!((0..50).any(|_| rest.rest()));
        asked.join().unwrap();
        assert!(demand.take(true));
    }
}
