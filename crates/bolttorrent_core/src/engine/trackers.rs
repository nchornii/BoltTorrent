//! The trackers of a torrent: the list as the window and the Web API see it, its changes, and
//! what a session announces to. A personal key stays in here: outside it is masked.

use super::*;
use crate::status::{RemovedTracker, TrackerListRow, TrackerReplace, TrackerReplaceFailure};

/// The start of announce addresses that a bulk change replaces. Its scheme and host match in any
/// case, what follows them (a path, a key) only as written. Where it ends with the host, the
/// address must end its host there too: `http://tracker.example` is not the start of
/// `http://tracker.example.org/announce`.
struct TrackerPrefix<'a> {
    pub(super) text: &'a str,
    authority_end: usize,
    has_port: bool,
}

impl<'a> TrackerPrefix<'a> {
    pub(super) fn new(text: &'a str) -> anyhow::Result<Self> {
        ensure!(
            !text.contains('…'),
            "Type the start of the address itself: «…» stands for a hidden key"
        );
        ensure!(
            parse_tracker_url(text).is_some(),
            "The old address must start with http://, https:// or udp:// and a host"
        );
        let scheme_end = text.find("://").context("No scheme")? + 3;
        let authority_end = text[scheme_end..]
            .find(['/', '?', '#'])
            .map_or(text.len(), |i| scheme_end + i);
        let authority = &text[scheme_end..authority_end];
        let host_end = authority.rfind(']').map_or(0, |i| i + 1);
        Ok(Self {
            text,
            authority_end,
            has_port: authority[host_end..].contains(':'),
        })
    }

    /// What follows the prefix in `url`, if `url` starts with it.
    pub(super) fn rest<'u>(&self, url: &'u str) -> Option<&'u str> {
        let (end, n) = (self.authority_end, self.text.len());
        if !url.get(..end)?.eq_ignore_ascii_case(&self.text[..end]) || url.get(end..n)? != &self.text[end..] {
            return None;
        }
        let rest = &url[n..];
        if n == end {
            match rest.chars().next() {
                None | Some('/' | '?' | '#') => {}
                Some(':') if !self.has_port => {}
                _ => return None,
            }
        }
        Some(rest)
    }
}

impl Engine {
    /// The torrent's trackers, personal keys masked.
    pub fn trackers(&self, hash: &str) -> anyhow::Result<Vec<TrackerListRow>> {
        let seed = self.shared.seed(hash)?;
        let meta = self.shared.metainfo(hash)?;
        Ok(effective_trackers(&seed, &meta)
            .into_iter()
            .enumerate()
            .map(|(index, t)| TrackerListRow {
                index,
                id: tracker_id(&t.url),
                url: sanitize(&t.url),
                tier: t.tier,
            })
            .collect())
    }

    /// The same list with the addresses whole, personal keys and all (issue #28): only for the
    /// Web API's `torrents/trackers`, behind its login, where a client must be able to send an
    /// address back. Never for the window, a log or an event.
    pub fn tracker_urls(&self, hash: &str) -> anyhow::Result<Vec<TrackerEntry>> {
        let seed = self.shared.seed(hash)?;
        let meta = self.shared.metainfo(hash)?;
        Ok(effective_trackers(&seed, &meta))
    }

    /// Adds announce URLs (http, https, udp) to the torrent, each in a tier of its own.
    pub fn add_trackers(&self, hash: &str, urls: Vec<String>) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.add_trackers(&hash, urls).await })
    }

    /// Replace an announce address in its own tier. Look up personal keys here, under the
    /// same lock as the edit, so the Web API never needs a list of unmasked addresses.
    pub fn edit_tracker_url(&self, hash: &str, old: &str, new: &str) -> Answer<()> {
        let (hash, old, new) = (hash.to_owned(), old.to_owned(), new.to_owned());
        self.run(|sh| async move {
            let _guard = sh.op_lock.lock().await;
            let seed = sh.seed(&hash)?;
            let meta = sh.metainfo(&hash)?;
            let mut list = configured_trackers(&seed, &meta);
            let old = tracker_address(&list, seed.kind, &old)?.context("Tracker not found")?.to_owned();
            ensure!(
                parse_tracker_url(&new).is_some() && !new.contains('…')
                    && (seed.kind != Kind::Air || !is_retracker(&new)),
                "New tracker URL is invalid"
            );
            ensure!(!list.iter().any(|t| t.url == new), "New tracker URL already exists");
            for entry in list.iter_mut().filter(|t| t.url == old) {
                entry.url.clone_from(&new);
            }
            sh.apply_trackers(&seed, list).await
        })
    }

    /// Resolve every mask before removing anything, including for a request spanning torrents.
    pub fn remove_tracker_urls(&self, hashes: Vec<String>, urls: Vec<String>) -> Answer<()> {
        self.run(|sh| async move {
            let _guard = sh.op_lock.lock().await;
            let mut changes = Vec::new();
            for hash in hashes {
                let seed = sh.seed(&hash)?;
                let meta = sh.metainfo(&hash)?;
                let mut list = configured_trackers(&seed, &meta);
                let mut remove = HashSet::new();
                for url in &urls {
                    if let Some(address) = tracker_address(&list, seed.kind, url)? {
                        remove.insert(address.to_owned());
                    }
                }
                if remove.is_empty() {
                    continue;
                }
                list.retain(|t| !remove.contains(&t.url));
                ensure!(
                    seed.kind != Kind::Air || !meta.private || list.iter().any(|t| !is_retracker(&t.url)),
                    "This private torrent needs at least one tracker"
                );
                changes.push((seed, list));
            }
            ensure!(!changes.is_empty(), "All urls were not found");
            for (seed, list) in changes {
                sh.apply_trackers(&seed, list).await?;
            }
            Ok(())
        })
    }

    /// Puts `to` in place of `from` at the start of the announce addresses of `hashes` (every
    /// torrent when `None`) and keeps what follows: the path and each torrent's own key. A
    /// torrent whose new list would not be valid keeps its own and is named in the answer; the
    /// others are written to seeds.json together, in one save.
    pub fn replace_tracker_prefix(
        &self,
        hashes: Option<Vec<String>>,
        from: &str,
        to: &str,
    ) -> Answer<TrackerReplace> {
        let (from, to) = (from.trim().to_owned(), to.trim().to_owned());
        self.run(|sh| async move {
            let prefix = TrackerPrefix::new(&from)?;
            ensure!(
                !to.contains('…') && parse_tracker_url(&to).is_some(),
                "The new address must start with http://, https:// or udp:// and a host"
            );
            ensure!(from != to, "The new address is the same as the old one");
            let _guard = sh.op_lock.lock().await;
            let named = hashes.is_some();
            let hashes = hashes.unwrap_or_else(|| {
                sh.store.lock().seeds.iter().map(|s| s.info_hash.clone()).collect()
            });
            let failure = |hash: &str, name: &str, error: String| TrackerReplaceFailure {
                hash: hash.to_owned(),
                name: name.to_owned(),
                error,
            };
            let mut report = TrackerReplace::default();
            let mut changes: Vec<(Seed, Vec<TrackerEntry>)> = Vec::new();
            for hash in hashes {
                let Ok(seed) = sh.seed(&hash) else {
                    report.failed.push(failure(&hash, "", "Torrent not found in the list".into()));
                    continue;
                };
                let list = match (sh.metainfo(&hash), &seed.trackers) {
                    (Ok(meta), _) => configured_trackers(&seed, &meta),
                    (Err(_), Some(list)) => list.clone(),
                    // A link still waiting for its metadata: its trackers are not known yet.
                    (Err(e), None) => {
                        if named {
                            report.failed.push(failure(&hash, seed.shown_name(), format!("{e:#}")));
                        }
                        continue;
                    }
                };
                match replaced(&list, &prefix, &to, seed.kind) {
                    Ok(None) => {}
                    Ok(Some((list, n))) => {
                        report.torrents += 1;
                        report.trackers += n;
                        changes.push((seed, list));
                    }
                    Err(e) => {
                        report.failed.push(failure(&hash, seed.shown_name(), format!("{e:#}")))
                    }
                }
            }
            if changes.is_empty() {
                return Ok(report);
            }
            {
                let mut store = sh.store.lock();
                let mut before = Vec::with_capacity(changes.len());
                for (seed, list) in &changes {
                    if let Some(s) = store.find_mut(&seed.info_hash) {
                        before.push((seed.info_hash.clone(), s.trackers.replace(list.clone())));
                    }
                }
                if let Err(e) = store.save() {
                    for (hash, old) in before {
                        if let Some(s) = store.find_mut(&hash) {
                            s.trackers = old;
                        }
                    }
                    return Err(e);
                }
            }
            let mut kinds: Vec<Kind> = Vec::new();
            for (seed, _) in &changes {
                if !kinds.contains(&seed.kind) {
                    kinds.push(seed.kind);
                }
            }
            for &kind in &kinds {
                sh.collected(kind);
            }
            for (seed, list) in &changes {
                let session = sh.session(seed.kind);
                let Some(handle) = torrent_handle(session.as_ref(), &seed.info_hash) else {
                    continue;
                };
                let urls = sh.session_urls(seed, list);
                let session = session.expect("a handle comes from a session");
                if session.update_trackers_tiered(&handle, urls).await.is_err() {
                    report.failed.push(failure(
                        &seed.info_hash,
                        seed.shown_name(),
                        "Saved, but the torrent could not switch to the new trackers. Pause and resume it"
                            .into(),
                    ));
                }
            }
            // seeds.json was written above; the tick saves what the sessions change next.
            for kind in kinds {
                let session = sh.session(kind);
                sh.reconcile(kind, session.as_ref()).await;
            }
            sh.publish();
            Ok(report)
        })
    }

    /// Removes the tracker with this address (`TrackerListRow::id`), wherever it stands in the
    /// list by now. What it gives back puts the tracker in its place again
    /// (`restore_tracker`).
    pub fn remove_tracker(&self, hash: &str, id: u64) -> Answer<RemovedTracker> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.remove_tracker(&hash, id).await })
    }

    /// Puts a tracker taken off by `remove_tracker` back where it stood.
    pub fn restore_tracker(&self, hash: &str, tracker: RemovedTracker) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.restore_tracker(&hash, tracker).await })
    }

    /// Announces to every tracker of a running torrent now.
    pub fn reannounce(&self, hash: &str) -> anyhow::Result<()> {
        let kind = self.shared.seed(hash)?.kind;
        let session = self.shared.require_session(kind)?;
        let handle = self.shared.opened(&session, hash)?;
        ensure!(
            handle.live().is_some(),
            "The torrent is not running. Start it, then announce again"
        );
        handle.reannounce();
        Ok(())
    }
}

impl Shared {
    pub(super) async fn add_trackers(&self, hash: &str, urls: Vec<String>) -> anyhow::Result<()> {
        let _guard = self.op_lock.lock().await;
        let seed = self.seed(hash)?;
        let meta = self.metainfo(hash)?;
        let mut list = configured_trackers(&seed, &meta);
        let mut tier = list.iter().map(|t| t.tier + 1).max().unwrap_or(0);
        let mut added = false;
        for url in urls.iter().map(|u| u.trim()).filter(|u| !u.is_empty()) {
            ensure!(
                parse_tracker_url(url).is_some(),
                "\"{}\" is not a tracker address. Use an http://, https:// or udp:// announce URL",
                sanitize(url)
            );
            if list.iter().any(|t| t.url == url) {
                continue;
            }
            list.push(TrackerEntry {
                url: url.to_owned(),
                tier,
            });
            tier += 1;
            added = true;
        }
        if added {
            self.apply_trackers(&seed, list).await?;
        }
        Ok(())
    }

    async fn remove_tracker(&self, hash: &str, id: u64) -> anyhow::Result<RemovedTracker> {
        let _guard = self.op_lock.lock().await;
        let seed = self.seed(hash)?;
        let meta = self.metainfo(hash)?;
        let mut list = configured_trackers(&seed, &meta);
        // By its address: the list may have changed since it was shown (automatic trackers, the
        // Web UI, another window), and a place in it would name another tracker.
        let at = list
            .iter()
            .position(|t| {
                tracker_id(&t.url) == id && (seed.kind != Kind::Air || !is_retracker(&t.url))
            })
            .context("This tracker is not on the list any more")?;
        ensure!(
            !(seed.kind == Kind::Air
                && meta.private
                && effective_trackers(&seed, &meta).len() == 1),
            "This private torrent has only this tracker. Without it, nobody could find your seed, so it stays"
        );
        let entry = list.remove(at);
        // A file may list one address twice: it goes as a whole.
        list.retain(|t| t.url != entry.url);
        self.apply_trackers(&seed, list).await?;
        Ok(RemovedTracker { entry, at })
    }

    async fn restore_tracker(&self, hash: &str, tracker: RemovedTracker) -> anyhow::Result<()> {
        let _guard = self.op_lock.lock().await;
        let seed = self.seed(hash)?;
        let meta = self.metainfo(hash)?;
        let mut list = configured_trackers(&seed, &meta);
        if list.iter().any(|t| t.url == tracker.entry.url) {
            return Ok(());
        }
        list.insert(tracker.at.min(list.len()), tracker.entry);
        self.apply_trackers(&seed, list).await
    }

    /// The addresses of `list` the session announces to, with their tiers.
    fn session_urls(&self, seed: &Seed, list: &[TrackerEntry]) -> Vec<(url::Url, usize)> {
        let tiers: HashMap<&str, u32> = list.iter().map(|t| (t.url.as_str(), t.tier)).collect();
        self.session_trackers(seed, list.iter().map(|t| t.url.clone()).collect())
            .iter()
            .filter_map(|url| {
                let tier = tiers.get(url.as_str()).copied().unwrap_or(u32::MAX / 2) as usize;
                parse_tracker_url(url).map(|u| (u, tier))
            })
            .collect()
    }

    /// Saves the tracker list and gives it to the torrent in its session (a live torrent
    /// restarts its announces). Call with `op_lock` held.
    pub(super) async fn apply_trackers(&self, seed: &Seed, list: Vec<TrackerEntry>) -> anyhow::Result<()> {
        let urls = self.session_urls(seed, &list);
        self.edit_seed(&seed.info_hash, |s| {
            s.trackers = Some(list);
            Ok(())
        })?;
        let session = self.session(seed.kind);
        if let (Some(session), Some(handle)) =
            (&session, torrent_handle(session.as_ref(), &seed.info_hash))
        {
            self.collect(seed.kind, session);
            session.update_trackers_tiered(&handle, urls).await.context(
                "Saved, but the torrent could not switch to the new trackers. Pause and resume it",
            )?;
        }
        self.finish_action(seed.kind).await
    }

    pub(super) fn session_trackers(&self, seed: &Seed, mut urls: Vec<String>) -> Vec<String> {
        if seed.kind == Kind::Air {
            let count = urls.len();
            urls.retain(|url| !is_retracker(url));
            if urls.len() < count {
                self.log_retracker_skip(&seed.info_hash, seed.shown_name());
            }
            return urls;
        }
        if !self.intake_proxied() {
            return urls;
        }
        let (kept, skipped) = without_udp_trackers(urls);
        if skipped > 0 && self.udp_skipped.lock().insert(seed.info_hash.clone()) {
            tracing::info!(
                "\"{}\": {skipped} udp:// tracker(s) skipped while downloads use a proxy",
                seed.shown_name()
            );
        }
        kept
    }

    /// Whether Intake goes through a proxy: then nothing of Intake's may go around it.
    pub(super) fn intake_proxied(&self) -> bool {
        self.store.lock().settings.intake_proxy.is_some()
    }

    pub(super) fn log_retracker_skip(&self, hash: &str, name: &str) {
        if self.retracker_skipped.lock().insert(hash.to_owned()) {
            tracing::info!("{name:?}: retracker.local skipped on Air");
        }
    }
}

/// The trackers a torrent announces to: as changed from the window, else its file's.
pub(super) fn effective_trackers(seed: &Seed, meta: &Metainfo) -> Vec<TrackerEntry> {
    let mut list = configured_trackers(seed, meta);
    if seed.kind == Kind::Air {
        list.retain(|t| !is_retracker(&t.url));
    }
    list
}

pub(super) fn configured_trackers(seed: &Seed, meta: &Metainfo) -> Vec<TrackerEntry> {
    seed.trackers.clone().unwrap_or_else(|| {
        meta.trackers
            .iter()
            .map(|(url, tier)| TrackerEntry {
                url: url.clone(),
                tier: *tier,
            })
            .collect()
    })
}

/// A real URL must match exactly, even when it differs only in its passkey. The text
/// returned by `trackers` is also accepted if it names just one distinct visible URL.
fn tracker_address<'a>(
    list: &'a [TrackerEntry],
    kind: Kind,
    requested: &str,
) -> anyhow::Result<Option<&'a str>> {
    let masked = requested.contains('…');
    let mut found = None;
    for t in list {
        if t.url != requested && !(masked && sanitize(&t.url) == requested) {
            continue;
        }
        if kind == Kind::Air && is_retracker(&t.url) {
            continue;
        }
        ensure!(
            found.is_none_or(|url| url == t.url),
            "Ambiguous tracker address. Supply the full tracker URL"
        );
        found = Some(t.url.as_str());
    }
    Ok(found)
}

/// `list` with `to` in place of `prefix` at the start of its addresses, and how many it changed;
/// None when none starts with it. An address that comes out twice stays once, in the first one's
/// place.
fn replaced(
    list: &[TrackerEntry],
    prefix: &TrackerPrefix,
    to: &str,
    kind: Kind,
) -> anyhow::Result<Option<(Vec<TrackerEntry>, usize)>> {
    let mut n = 0;
    let mut out: Vec<TrackerEntry> = Vec::with_capacity(list.len());
    for t in list {
        let url = match prefix.rest(&t.url) {
            Some(rest) => {
                let new = format!("{to}{rest}");
                ensure!(
                    parse_tracker_url(&new).is_some(),
                    "The new address {} would not be valid",
                    sanitize(&new)
                );
                ensure!(
                    kind != Kind::Air || !is_retracker(&new),
                    "Air does not announce to retracker.local"
                );
                n += 1;
                new
            }
            None => t.url.clone(),
        };
        if !out.iter().any(|o| o.url == url) {
            out.push(TrackerEntry { url, tier: t.tier });
        }
    }
    Ok((n > 0).then_some((out, n)))
}

/// What names a tracker to the window: its address in a number, since the address itself may
/// hold a personal key and is shown masked. The same in one run of the program, never saved.
fn tracker_id(url: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    h.finish()
}

pub(super) fn parse_tracker_url(url: &str) -> Option<url::Url> {
    url::Url::parse(url.trim())
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https" | "udp") && u.has_host())
}

pub(super) fn is_retracker_host(host: &str) -> bool {
    host.trim_end_matches('.')
        .eq_ignore_ascii_case("retracker.local")
}

pub(super) fn is_retracker(url: &str) -> bool {
    parse_tracker_url(url).is_some_and(|url| url.host_str().is_some_and(is_retracker_host))
}

pub(super) fn is_udp_tracker(url: &str) -> bool {
    url.trim_start()
        .get(..6)
        .is_some_and(|p| p.eq_ignore_ascii_case("udp://"))
}

/// The tracker list without its udp:// trackers, and how many were left out.
fn without_udp_trackers(urls: Vec<String>) -> (Vec<String>, usize) {
    let before = urls.len();
    let kept: Vec<String> = urls.into_iter().filter(|u| !is_udp_tracker(u)).collect();
    let skipped = before - kept.len();
    (kept, skipped)
}

/// A magnet link without its udp:// trackers (`tr`, `tr.1`, …), the rest as it was, and how
/// many were left out.
pub(super) fn filter_magnet_trackers(link: &str, skip: impl Fn(&str) -> bool) -> (String, usize) {
    let link = link.trim();
    let Some((head, query)) = link.split_once('?') else {
        return (link.to_owned(), 0);
    };
    let mut skipped = 0;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|part| {
            let skip = url::form_urlencoded::parse(part.as_bytes())
                .next()
                .is_some_and(|(key, value)| {
                    (key == "tr" || key.starts_with("tr.")) && skip(&value)
                });
            skipped += usize::from(skip);
            !skip
        })
        .collect();
    (format!("{head}?{}", kept.join("&")), skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #28: a bulk change keeps each torrent's key and never reaches past a host's end.
    #[test]
    fn a_tracker_prefix_keeps_the_rest_and_matches_whole_hosts() {
        let p = TrackerPrefix::new("http://Plab.Site").unwrap();
        assert_eq!(p.rest("http://plab.site/ann?uk=KEY_1"), Some("/ann?uk=KEY_1"));
        assert_eq!(p.rest("HTTP://PLAB.SITE:2710/ann?uk=K"), Some(":2710/ann?uk=K"));
        assert_eq!(p.rest("http://plab.site"), Some(""));
        assert_eq!(p.rest("http://plab.site.evil.example/ann"), None);
        assert_eq!(p.rest("https://plab.site/ann"), None);
        let ported = TrackerPrefix::new("http://plab.site:27").unwrap();
        assert_eq!(ported.rest("http://plab.site:2710/ann"), None);
        // After the host the rest is a path or a key: matched as written.
        let path = TrackerPrefix::new("http://plab.site/ann?uk=Ab").unwrap();
        assert_eq!(path.rest("http://plab.site/ann?uk=Abc"), Some("c"));
        assert_eq!(path.rest("http://plab.site/ann?uk=aBc"), None);
        let v6 = TrackerPrefix::new("udp://[2001:db8::1]").unwrap();
        assert_eq!(v6.rest("udp://[2001:db8::1]:6969/announce"), Some(":6969/announce"));
        for bad in ["", "plab.site", "http://", "http://plab.site/ann?…", "magnet:?xt=1"] {
            assert!(TrackerPrefix::new(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_replaced_list_keeps_tiers_and_merges_what_comes_out_twice() {
        let entry = |url: &str, tier| TrackerEntry { url: url.into(), tier };
        let list = [
            entry("http://plab.site/ann?uk=K", 0),
            entry("udp://open.example:1337/announce", 1),
            entry("https://plab.site/ann?uk=K", 2),
        ];
        let p = TrackerPrefix::new("http://plab.site").unwrap();
        let (out, n) = replaced(&list, &p, "https://plab.site", Kind::Intake).unwrap().unwrap();
        assert_eq!(n, 1);
        assert_eq!(out, [entry("https://plab.site/ann?uk=K", 0), list[1].clone()]);
        let none = TrackerPrefix::new("http://other.example").unwrap();
        assert!(replaced(&list, &none, "https://x.example", Kind::Intake).unwrap().is_none());
        let err = replaced(&list, &p, "http://retracker.local", Kind::Air).unwrap_err();
        assert!(!format!("{err:#}").contains("uk=K"));
        // A replacement that is not an address names it without the key.
        let err = replaced(&list, &p, "udp://plab.site:x", Kind::Intake).unwrap_err();
        assert!(!format!("{err:#}").contains("uk=K"), "{err:#}");
    }

    #[test]
    fn intake_asks_no_udp_tracker_around_its_proxy() {
        let (kept, skipped) = without_udp_trackers(vec![
            "udp://tracker.example:6969/announce".into(),
            "http://tracker.example/announce".into(),
            " UDP://other:1/announce".into(),
            "https://t.example/a?passkey=1".into(),
        ]);
        assert_eq!(skipped, 2);
        assert_eq!(
            kept,
            [
                "http://tracker.example/announce",
                "https://t.example/a?passkey=1"
            ]
        );

        let (link, skipped) = filter_magnet_trackers(
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=A%20B\
             &tr=udp%3A%2F%2Ft1%3A6969%2Fannounce&tr=http%3A%2F%2Ft2%2Fannounce\
             &tr.1=udp://t3:1/announce",
            is_udp_tracker,
        );
        assert_eq!(skipped, 2);
        assert_eq!(
            link,
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=A%20B\
             &tr=http%3A%2F%2Ft2%2Fannounce"
        );
        let parsed = Magnet::parse(&link).unwrap();
        assert_eq!(parsed.trackers, ["http://t2/announce"]);
    }
}
