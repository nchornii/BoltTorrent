//! What time it is. The window asks here and not the system, so a test can stop the clock: the
//! layout check (`input_tests/fit.rs`) would otherwise see other dates, and other widths, every day.

use web_time::SystemTime;

use chrono::{DateTime, Local};

#[cfg(test)]
thread_local! {
    /// The time the tests of this thread have, once they stopped it.
    static STOPPED: std::cell::Cell<Option<SystemTime>> = const { std::cell::Cell::new(None) };
}

/// Stops the clock of this thread's tests at a time of the day as the computer's own zone has it.
#[cfg(test)]
pub fn stop(at: chrono::NaiveDateTime) {
    let at = at.and_local_timezone(Local).earliest().expect("a time this zone has");
    STOPPED.set(Some(at.into()));
}

pub fn now() -> SystemTime {
    #[cfg(test)]
    if let Some(at) = STOPPED.get() {
        return at;
    }
    SystemTime::now()
}

pub fn local() -> DateTime<Local> {
    #[cfg(target_family = "wasm")]
    return Local::now();
    #[cfg(not(target_family = "wasm"))]
    now().into()
}
