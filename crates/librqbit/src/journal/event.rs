//! BoltTorrent (issue #37): what a line of the journal tells, as a type.
//!
//! The words are made from it where they are read: `JournalEvent::text` in English for the Web
//! API, the window's own wording in the language of the window. So a kind of event without words
//! in both languages does not compile.

use std::io;

use serde::Serialize;

use crate::Error;

/// How bad an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalLevel {
    Error,
    Warning,
    Info,
    /// What happens all the time: attempts to connect that failed, announces on their way.
    Debug,
}

impl JournalLevel {
    pub const ALL: [Self; 4] = [Self::Error, Self::Warning, Self::Info, Self::Debug];

    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Debug => "debug",
        }
    }
}

/// What an entry is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalTopic {
    Tracker,
    Dht,
    Peer,
    Ban,
    Piece,
    Torrent,
}

impl JournalTopic {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tracker => "tracker",
            Self::Dht => "dht",
            Self::Peer => "peer",
            Self::Ban => "ban",
            Self::Piece => "piece",
            Self::Torrent => "torrent",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JournalEvent {
    /// Trackers by their host: the path and the query of an address may hold a personal key.
    TrackerAsked {
        host: Box<str>,
    },
    TrackerAnswered {
        host: Box<str>,
        peers: u32,
        /// The swarm as the tracker counts it, when it says so: seeds and leechers.
        swarm: Option<(u32, u32)>,
    },
    TrackerWarned {
        host: Box<str>,
        text: Box<str>,
    },
    /// `again`: the announce before this one failed too.
    TrackerFailed {
        host: Box<str>,
        error: Box<str>,
        again: bool,
    },
    /// A round of the DHT search every public torrent runs by itself.
    DhtAsked {
        found: u32,
    },
    /// Issue #53: a download gets less than its share of the channel (bytes a second), so it
    /// looks for more peers.
    LooksForPeers {
        bps: u64,
        share: u64,
    },
    /// The search started by hand, and what it brought: `new` were not known to the torrent.
    DhtSearchStarted,
    DhtSearchEnded {
        found: u32,
        new: u32,
    },
    PeerConnected {
        incoming: bool,
        over: JournalWire,
        encrypted: bool,
    },
    PeerClient {
        name: Box<str>,
    },
    PeerLeft {
        why: PeerEnd,
    },
    PeerNotReached {
        why: PeerEnd,
    },
    /// A banned address tried to come in (`incoming`), or was named by somebody and not asked.
    PeerBanned {
        incoming: bool,
    },
    /// The address keeps sending bad data: refused until the restart.
    PeerDistrusted,
    /// `mixed`: the piece's blocks came from several peers, so it is not known who spoiled it.
    PieceBad {
        piece: u32,
        mixed: bool,
    },
    Started,
    /// `peers`: the connections it closed.
    Stopped {
        peers: u32,
    },
    /// The files were checked: `have` of the `total` chosen bytes are here.
    FilesChecked {
        have: u64,
        total: u64,
    },
    /// The torrent's files went to another folder; `files`: only so many of them.
    FilesMoved {
        files: Option<u32>,
        to: Box<str>,
    },
    /// An event of the program around the session, in its own terms: `code` and `text` mean what
    /// the program says they mean.
    App {
        level: JournalLevel,
        topic: JournalTopic,
        code: u8,
        text: Box<str>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalWire {
    Tcp,
    Utp,
    I2p,
}

impl JournalWire {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Utp => "uTP",
            Self::I2p => "I2P",
        }
    }
}

/// Why a connection ended, or did not come to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerEnd {
    /// The peer closed it.
    Closed,
    /// It broke off.
    Reset,
    TimedOut,
    Refused,
    Unreachable,
    /// Neither side needs anything from the other.
    NothingToShare,
    /// The address is banned, on the blocklist or known for bad data.
    Banned,
    /// The peer has no such torrent.
    OtherTorrent,
    Ourselves,
    /// The torrent was stopped.
    Stopped,
    BadData,
    /// The peer sent what no client should.
    Protocol,
    Other(Box<str>),
}

impl PeerEnd {
    /// What an error of a peer's connection means for the person who reads about it. `refused`:
    /// whether the session refuses the address now; asked only when it matters.
    pub(crate) fn of(error: Option<&Error>, refused: &dyn Fn() -> bool) -> Self {
        // Asked to go: because its address is refused, or because neither side needs the other.
        let let_go = |refused: bool| {
            if refused { Self::Banned } else { Self::NothingToShare }
        };
        let Some(error) = error else {
            return let_go(refused());
        };
        match error {
            Error::Disconnect => let_go(refused()),
            Error::WrongInfoHash => Self::OtherTorrent,
            Error::ConnectingToOurselves => Self::Ourselves,
            Error::BadData => Self::BadData,
            Error::Timeout(_) => Self::TimedOut,
            Error::PeerDisconnected
            | Error::PeerDisconnectedReadingHandshake
            | Error::PeerTaskDead => Self::Closed,
            Error::TorrentIsNotLive
            | Error::ChunkTrackerEmpty
            | Error::FsFileIsNone
            | Error::SessionDestroyed => Self::Stopped,
            Error::DeserializeHandshake(_)
            | Error::Deserialize(_)
            | Error::ProtoSerialize(_)
            | Error::ReadBufFull { .. } => Self::Protocol,
            // Both ways failed. TCP's own error says more than the silence uTP ends with.
            Error::Connect { tcp, utp } => of_io(tcp)
                .or_else(|| of_utp(utp))
                .unwrap_or_else(|| Self::other(error)),
            Error::UtpConnect(utp) => of_utp(utp).unwrap_or_else(|| Self::other(error)),
            Error::Anyhow(e) | Error::ReadChunk(e) | Error::DisconnectWithSource(e) => {
                match e.downcast_ref::<Error>() {
                    Some(inner) => Self::of(Some(inner), refused),
                    None => {
                        of_io(e.as_ref()).unwrap_or_else(|| Self::Other(format!("{e:#}").into()))
                    }
                }
            }
            other => of_io(other).unwrap_or_else(|| Self::other(other)),
        }
    }

    fn other(error: &Error) -> Self {
        Self::Other(format!("{error:#}").into())
    }
}

fn of_utp(e: &librqbit_utp::Error) -> Option<PeerEnd> {
    if utp_timed_out(e) {
        return Some(PeerEnd::TimedOut);
    }
    match e {
        librqbit_utp::Error::StResetReceived => Some(PeerEnd::Reset),
        e => of_io(e),
    }
}

fn utp_timed_out(e: &librqbit_utp::Error) -> bool {
    matches!(
        e,
        librqbit_utp::Error::RemoteInactiveForTooLong
            | librqbit_utp::Error::MaxRetransmissionsReached
            | librqbit_utp::Error::MaxSynAckRetransmissionsReached
    )
}

/// The first error of the system in the chain of causes.
fn of_io(error: &(dyn std::error::Error + 'static)) -> Option<PeerEnd> {
    use librqbit_dualstack_sockets::Error as Dual;

    let mut next = Some(error);
    while let Some(e) = next {
        let io = e.downcast_ref::<io::Error>().or_else(|| {
            // Told in its words only, not as its source.
            match e.downcast_ref::<Dual>()? {
                Dual::Connect(e) | Dual::Send(e) => Some(e),
                _ => None,
            }
        });
        if let Some(io) = io {
            use io::ErrorKind as K;
            // uTP's own errors travel inside one of the system.
            if let Some(inner) = io.get_ref()
                && let Some(utp) = inner.downcast_ref::<librqbit_utp::Error>()
            {
                return of_utp(utp);
            }
            return Some(match io.kind() {
                K::ConnectionReset | K::ConnectionAborted => PeerEnd::Reset,
                K::BrokenPipe | K::UnexpectedEof | K::NotConnected => PeerEnd::Closed,
                K::ConnectionRefused => PeerEnd::Refused,
                K::TimedOut => PeerEnd::TimedOut,
                K::HostUnreachable
                | K::NetworkUnreachable
                | K::NetworkDown
                | K::AddrNotAvailable => PeerEnd::Unreachable,
                _ => PeerEnd::Other(io.to_string().into()),
            });
        }
        next = e.source();
    }
    None
}

impl JournalEvent {
    pub fn level(&self) -> JournalLevel {
        use JournalLevel::*;
        match self {
            Self::TrackerAsked { .. } | Self::PeerClient { .. } | Self::PeerNotReached { .. } => {
                Debug
            }
            // The first failure is worth a warning; the same tracker failing again is detail.
            Self::TrackerFailed { again, .. } => {
                if *again {
                    Debug
                } else {
                    Warning
                }
            }
            Self::DhtAsked { found } => {
                if *found > 0 {
                    Info
                } else {
                    Debug
                }
            }
            Self::TrackerWarned { .. }
            | Self::PeerBanned { .. }
            | Self::PeerDistrusted
            | Self::PieceBad { .. } => Warning,
            Self::TrackerAnswered { .. }
            | Self::DhtSearchStarted
            | Self::DhtSearchEnded { .. }
            | Self::LooksForPeers { .. }
            | Self::PeerConnected { .. }
            | Self::PeerLeft { .. }
            | Self::Started
            | Self::Stopped { .. }
            | Self::FilesChecked { .. }
            | Self::FilesMoved { .. } => Info,
            Self::App { level, .. } => *level,
        }
    }

    pub fn topic(&self) -> JournalTopic {
        match self {
            Self::TrackerAsked { .. }
            | Self::TrackerAnswered { .. }
            | Self::TrackerWarned { .. }
            | Self::TrackerFailed { .. } => JournalTopic::Tracker,
            Self::DhtAsked { .. } | Self::DhtSearchStarted | Self::DhtSearchEnded { .. } => {
                JournalTopic::Dht
            }
            Self::PeerConnected { .. }
            | Self::PeerClient { .. }
            | Self::PeerLeft { .. }
            | Self::PeerNotReached { .. } => JournalTopic::Peer,
            Self::PeerBanned { .. } | Self::PeerDistrusted => JournalTopic::Ban,
            Self::PieceBad { .. } => JournalTopic::Piece,
            Self::Started
            | Self::Stopped { .. }
            | Self::LooksForPeers { .. }
            | Self::FilesChecked { .. }
            | Self::FilesMoved { .. } => JournalTopic::Torrent,
            Self::App { topic, .. } => *topic,
        }
    }

    /// The line in plain English.
    pub fn text(&self) -> String {
        let peers = |n: u32| match n {
            1 => "1 peer".to_owned(),
            n => format!("{n} peers"),
        };
        match self {
            Self::TrackerAsked { host } => format!("Asking {host}"),
            Self::TrackerAnswered { host, peers: n, swarm } => match swarm {
                Some((seeds, leechers)) => format!(
                    "{host} answered: {}. In the swarm: {seeds} seeding, {leechers} downloading",
                    peers(*n)
                ),
                None => format!("{host} answered: {}", peers(*n)),
            },
            Self::TrackerWarned { host, text } => format!("{host} warns: {text}"),
            Self::TrackerFailed { host, error, .. } => format!("{host}: {error}"),
            Self::DhtAsked { found: 0 } => "DHT: no peers this time".to_owned(),
            Self::DhtAsked { found } => format!("DHT: {} found", peers(*found)),
            Self::DhtSearchStarted => "DHT search started by hand".to_owned(),
            Self::LooksForPeers { bps, share } => format!(
                "Slower than its share ({}/s of {}/s): looking for more peers",
                bytes(*bps),
                bytes(*share)
            ),
            Self::DhtSearchEnded { found: 0, .. } => {
                "DHT search finished: no peers found".to_owned()
            }
            Self::DhtSearchEnded { found, new } => {
                format!("DHT search finished: {} found, {new} new", peers(*found))
            }
            Self::PeerConnected { incoming, over, encrypted } => format!(
                "Connected: {}, {}{}",
                if *incoming { "incoming" } else { "outgoing" },
                over.name(),
                if *encrypted { ", encrypted" } else { "" }
            ),
            Self::PeerClient { name } => format!("Client: {name}"),
            Self::PeerLeft { why } => format!("Disconnected: {}", why.text()),
            Self::PeerNotReached { why } => format!("Could not connect: {}", why.text()),
            Self::PeerBanned { incoming: true } => {
                "A banned address tried to connect: refused".to_owned()
            }
            Self::PeerBanned { incoming: false } => {
                "The address is banned: not connecting to it".to_owned()
            }
            Self::PeerDistrusted => {
                "Keeps sending bad data: refused until BoltTorrent restarts".to_owned()
            }
            Self::PieceBad { piece, mixed: false } => {
                format!("Piece {piece} from this peer is damaged: downloading it again")
            }
            Self::PieceBad { piece, mixed: true } => format!(
                "Piece {piece}, put together from several peers, is damaged: downloading it again"
            ),
            Self::Started => "Started".to_owned(),
            Self::Stopped { peers: 0 } => "Stopped".to_owned(),
            Self::Stopped { peers: n } => {
                format!("Stopped: {} disconnected", peers(*n))
            }
            Self::FilesChecked { have, total } if have >= total => {
                format!("Files checked: everything is here ({})", bytes(*total))
            }
            Self::FilesChecked { have, total } => format!(
                "Files checked: {:.1}% is here, {} missing",
                // Rounded down: not all of it never reads as 100%.
                (*have as f64 / *total as f64 * 1000.0).floor() / 10.0,
                bytes(total - have)
            ),
            Self::FilesMoved { files: None, to } => format!("Files moved to {to}"),
            Self::FilesMoved { files: Some(1), to } => format!("1 finished file moved to {to}"),
            Self::FilesMoved { files: Some(n), to } => {
                format!("{n} finished files moved to {to}")
            }
            Self::App { text, .. } => text.to_string(),
        }
    }

    /// Every text that came from outside, for the journal to clean before it keeps the event.
    pub(super) fn free_texts(&mut self) -> Option<&mut Box<str>> {
        match self {
            Self::TrackerWarned { text, .. } | Self::App { text, .. } => Some(text),
            Self::TrackerFailed { error, .. } => Some(error),
            Self::FilesMoved { to, .. } => Some(to),
            Self::PeerClient { name } => Some(name),
            Self::PeerLeft { why: PeerEnd::Other(text) }
            | Self::PeerNotReached { why: PeerEnd::Other(text) } => Some(text),
            Self::TrackerAsked { .. }
            | Self::TrackerAnswered { .. }
            | Self::DhtAsked { .. }
            | Self::DhtSearchStarted
            | Self::DhtSearchEnded { .. }
            | Self::PeerConnected { .. }
            | Self::PeerLeft { .. }
            | Self::PeerNotReached { .. }
            | Self::PeerBanned { .. }
            | Self::PeerDistrusted
            | Self::PieceBad { .. }
            | Self::Started
            | Self::Stopped { .. }
            | Self::LooksForPeers { .. }
            | Self::FilesChecked { .. } => None,
        }
    }
}

/// "1.4 GiB", as the Web API's clients write sizes.
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut size = n as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit + 1 < UNITS.len() {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

impl PeerEnd {
    pub fn text(&self) -> &str {
        match self {
            Self::Closed => "the peer closed the connection",
            Self::Reset => "the connection was lost",
            Self::TimedOut => "no answer in time",
            Self::Refused => "the connection was refused",
            Self::Unreachable => "the address cannot be reached",
            Self::NothingToShare => "neither side needs anything from the other",
            Self::Banned => "the address is banned or blocked",
            Self::OtherTorrent => "the peer does not have this torrent",
            Self::Ourselves => "it is this BoltTorrent itself",
            Self::Stopped => "the torrent was stopped",
            Self::BadData => "it sent bad data",
            Self::Protocol => "the peer sent something no client should",
            Self::Other(text) => text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn io(kind: io::ErrorKind) -> io::Error {
        io::Error::from(kind)
    }

    #[test]
    fn a_check_that_found_less_never_says_everything() {
        let text = |have, total| JournalEvent::FilesChecked { have, total }.text();
        let gib = 1 << 30;
        assert_eq!(text(gib, gib), "Files checked: everything is here (1.0 GiB)");
        assert_eq!(text(gib - 1, gib), "Files checked: 99.9% is here, 1 B missing");
        assert_eq!(text(0, 3 << 20), "Files checked: 0.0% is here, 3.0 MiB missing");
        // a torrent whose files are all skipped
        assert_eq!(text(0, 0), "Files checked: everything is here (0 B)");
    }

    #[test]
    fn the_end_of_a_connection_is_told_in_plain_words() {
        let of = |e: Error| PeerEnd::of(Some(&e), &|| false);
        assert_eq!(of(Error::PeerDisconnected), PeerEnd::Closed);
        assert_eq!(of(Error::Timeout("reading")), PeerEnd::TimedOut);
        assert_eq!(of(Error::Read(io(io::ErrorKind::ConnectionReset))), PeerEnd::Reset);
        assert_eq!(of(Error::Write(io(io::ErrorKind::BrokenPipe))), PeerEnd::Closed);
        assert_eq!(of(Error::WrongInfoHash), PeerEnd::OtherTorrent);
        assert_eq!(
            of(Error::Connect {
                tcp: librqbit_dualstack_sockets::Error::Connect(io(io::ErrorKind::ConnectionRefused)),
                utp: librqbit_utp::Error::MaxRetransmissionsReached,
            }),
            PeerEnd::Refused
        );
        assert_eq!(
            of(Error::UtpConnect(librqbit_utp::Error::RemoteInactiveForTooLong)),
            PeerEnd::TimedOut
        );
        assert_eq!(
            of(Error::TcpConnect(librqbit_dualstack_sockets::Error::Connect(io(
                io::ErrorKind::HostUnreachable
            )))),
            PeerEnd::Unreachable
        );
        // the same error wrapped with a context keeps its meaning
        assert_eq!(
            of(Error::Anyhow(anyhow::Error::from(Error::TorrentIsNotLive).context("on_bitfield"))),
            PeerEnd::Stopped
        );
        // asked to go: because it is refused, or because nobody needs it
        assert_eq!(of(Error::Disconnect), PeerEnd::NothingToShare);
        assert_eq!(PeerEnd::of(Some(&Error::Disconnect), &|| true), PeerEnd::Banned);
        assert_eq!(PeerEnd::of(None, &|| false), PeerEnd::NothingToShare);
        assert_eq!(
            of(Error::Anyhow(anyhow::anyhow!("something else"))),
            PeerEnd::Other("something else".into())
        );
    }
}
