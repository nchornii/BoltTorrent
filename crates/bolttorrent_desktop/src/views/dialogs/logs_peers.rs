//! The "Peers" page of the log (qBittorrent's Execution Log → Blocked IPs): the banned
//! addresses the engine refused, read from its "Banned peer <ip>: <what>" lines (each address
//! at most once an hour, see librqbit's `Session::log_ban`).

use crate::{
    api::LogLine,
    i18n::L,
};

/// One refused address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banned {
    pub at_ms: u64,
    pub ip: String,
    pub why: String,
}

const MARK: &str = "Banned peer ";

/// Whether anybody was refused.
pub fn any(lines: &[LogLine]) -> bool {
    lines.iter().any(|l| l.text.contains(MARK))
}

/// The refusals in `lines`, oldest first, those matching `q` (address or reason) only.
pub fn banned(lines: &[LogLine], q: &str) -> Vec<Banned> {
    let needle = q.trim().to_lowercase();
    lines
        .iter()
        .filter_map(|l| {
            let rest = &l.text[l.text.find(MARK)? + MARK.len()..];
            let (ip, what) = rest.split_once(": ").unwrap_or((rest, ""));
            Some(Banned {
                at_ms: l.at_ms,
                ip: ip.trim().to_owned(),
                why: reason(what.trim()),
            })
        })
        .filter(|b| {
            needle.is_empty()
                || b.ip.to_lowercase().contains(&needle)
                || b.why.to_lowercase().contains(&needle)
        })
        .collect()
}

/// The engine's reason in the window's language.
fn reason(what: &str) -> String {
    match what {
        "incoming connection refused" => L(
            "incoming connection refused",
            "входящее соединение отклонено",
        ).to_owned(),
        "not connecting to it" => {
            L("we don't connect to it", "соединение не устанавливается").to_owned()
        },
        other => other.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::LogLevel,
        i18n::{Lang, TEST_LOCK, set_lang},
    };

    fn line(at_ms: u64, text: &str) -> LogLine {
        LogLine {
            at_ms,
            level: LogLevel::Info,
            target: "librqbit::session".into(),
            text: text.into(),
        }
    }

    #[test]
    fn the_peers_page_lists_the_refused_addresses() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let lines = [
            line(1, "Banned peer 10.0.0.7: incoming connection refused"),
            line(2, "announced to tracker"),
            line(3, "Banned peer 2001:db8::1: not connecting to it"),
        ];
        let all = banned(&lines, "");
        assert_eq!(
            all,
            [
                Banned {
                    at_ms: 1,
                    ip: "10.0.0.7".into(),
                    why: "incoming connection refused".into()
                },
                Banned {
                    at_ms: 3,
                    ip: "2001:db8::1".into(),
                    why: "we don't connect to it".into()
                },
            ]
        );
        assert_eq!(banned(&lines, "2001").len(), 1);
        assert_eq!(banned(&lines, "incoming").len(), 1);
        set_lang(Lang::Ru);
        assert_eq!(banned(&lines, "")[0].why, "входящее соединение отклонено");
        set_lang(Lang::En);
    }
}
