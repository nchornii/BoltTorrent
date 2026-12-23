//! The filters of Classic's side bar: the states of a torrent and what passes each.

use super::*;

/// A download counts as standing still after this long without a byte.
const STALLED_SECS: u64 = 60;

/// The status groups of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    All,
    /// Something moves right now, in or out.
    Active,
    Downloading,
    Seeding,
    Completed,
    Paused,
    Queued,
    /// Downloads that receive nothing.
    Stalled,
    Checking,
    Errors,
}

impl Status {
    pub const ALL: [Status; 10] = [
        Status::All,
        Status::Active,
        Status::Downloading,
        Status::Seeding,
        Status::Completed,
        Status::Paused,
        Status::Queued,
        Status::Stalled,
        Status::Checking,
        Status::Errors,
    ];

    /// Stays in the sidebar also when no torrent is in it.
    pub fn always(self) -> bool {
        matches!(
            self,
            Status::All
                | Status::Active
                | Status::Downloading
                | Status::Seeding
                | Status::Completed
                | Status::Paused
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::All => L("All", "Все"),
            Status::Active => L("Active", "Активные"),
            Status::Stalled => L("Stalled", "Застряли"),
            Status::Downloading => L("Downloading", "Качаются"),
            Status::Seeding => L("Seeding", "Раздаются"),
            Status::Completed => L("Completed", "Завершены"),
            // One stopped at its share limit is here too, and it is not paused.
            Status::Paused => L("Stopped", "Остановлены"),
            Status::Queued => L("Queued", "В очереди"),
            Status::Checking => L("Checking, moving", "Проверка, перенос"),
            Status::Errors => L("Errors", "Ошибки"),
        }
    }

    pub fn passes(self, t: &Torrent) -> bool {
        use StateName as S;
        match self {
            Status::All => true,
            Status::Active => t.down_bps > 0 || t.up_bps > 0,
            Status::Stalled => {
                t.state == S::Downloading && t.down_bps == 0 && t.stalled_secs >= STALLED_SECS
            }
            Status::Downloading => t.state == S::Downloading || (t.state == S::Moving && !t.finished),
            Status::Seeding => t.state == S::Seeding,
            // Issue #24: not one still to be opened or checked in this run, whatever the list
            // said of it last time: «Проверка, перенос» holds those.
            Status::Completed => complete(t) && !unverified(t),
            Status::Paused => matches!(t.state, S::Paused | S::Done),
            Status::Queued => matches!(t.state, S::Queued | S::WaitingAdapter | S::WaitingNetwork),
            // Not loaded yet at a start: qBittorrent shows that under "Checking" too.
            Status::Checking => matches!(t.state, S::Checking | S::Moving | S::Loading),
            Status::Errors => t.state == S::Error,
        }
    }
}

/// All of it is on disk (qBittorrent's "Completed"): finished downloads and Air's own files.
pub fn complete(t: &Torrent) -> bool {
    t.finished
        || (t.selected_bytes > 0
            && t.progress_bytes >= t.selected_bytes
            && !t.state.on_files()
            && t.state != StateName::Error)
}

/// What is on disk is not confirmed in this run yet: the torrent is not opened at a start, its
/// check waits or runs, or was paused midway. Its files may be whole by the list, not by a look.
pub fn unverified(t: &Torrent) -> bool {
    matches!(t.state, StateName::Loading | StateName::Checking) || crate::present::check_paused(t)
}

/// The site of a tracker host, the way a sidebar groups them: "bt4.example.net" → "example.net".
pub fn site(host: &str) -> String {
    let host = host.split(':').next().unwrap_or(host);
    if host.parse::<std::net::Ipv4Addr>().is_ok() {
        return host.to_owned();
    }
    let parts: Vec<&str> = host.split('.').filter(|s| !s.is_empty()).collect();
    // "co.uk", "com.ua": a country's ending of two words, not a site.
    const HALF: [&str; 9] = ["co", "com", "net", "org", "ac", "gov", "edu", "or", "ne"];
    let n = match parts[..] {
        [_, .., half, country] if country.len() == 2 && HALF.contains(&half) => 3,
        _ => 2,
    };
    parts[parts.len().saturating_sub(n)..].join(".")
}
