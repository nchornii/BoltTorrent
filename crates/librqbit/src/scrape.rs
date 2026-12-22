//! BoltTorrent (issue #37): how many seeds and peers the trackers know for torrents that do not
//! run, asked without announcing them (`tracker_comms::scrape`). What a tracker says goes where
//! its answers to announces go (`TrackerStatus`), so the list shows it too.

use std::{collections::HashMap, time::SystemTime};

use librqbit_core::hash_id::Id20;
use tracker_comms::{Scraped, scrape_url};
use url::Url;

use crate::{
    ManagedTorrent, Session,
    torrent_state::{ManagedTorrentHandle, ManagedTorrentShared, TrackerStatus},
};

pub use tracker_comms::MAX_SCRAPE;

/// The size of a swarm as one tracker told it, both numbers from the same answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwarmReport {
    pub seeders: u32,
    pub leechers: u32,
    pub at: SystemTime,
    /// Told in answer to our announce, so we are in it ourselves; else to a scrape.
    pub announced: bool,
}

/// How many torrents of one scrape the tracker looked at, as its answer shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrapeReads {
    All,
    /// It told of a single one, the first or the last asked about, or of none: some trackers
    /// read only one hash of a request. The others have to be asked about one at a time.
    One,
    /// Asked about one, so there is nothing to tell by.
    Unclear,
}

impl Session {
    /// The trackers of the torrent that can be asked, in the order of their tiers: those it
    /// would announce itself to. None of them is an I2P one.
    pub fn trackers_to_scrape(&self, torrent: &ManagedTorrentHandle) -> Vec<Url> {
        let shared = torrent.shared();
        let trackers: Vec<Url> = shared.trackers.read().iter().cloned().collect();
        if self.disable_trackers || !self.peer_net_for(trackers.iter()).ip() {
            return Vec::new();
        }
        let tiers = shared.tracker_tiers.read();
        let mut list: Vec<(usize, Url)> = trackers
            .into_iter()
            .filter(|t| scrape_url(t).is_some() && !crate::i2p::is_i2p_tracker(t))
            .map(|t| (tiers.get(&t).copied().unwrap_or(usize::MAX), t))
            .collect();
        list.sort();
        list.into_iter().map(|(_, t)| t).collect()
    }

    /// Asks one tracker about the torrents (at most [`MAX_SCRAPE`]) and writes its numbers down
    /// in each. `reads_all`: an earlier answer of this tracker was [`ScrapeReads::All`].
    pub async fn scrape(
        &self,
        tracker: &Url,
        torrents: &[ManagedTorrentHandle],
        reads_all: bool,
    ) -> anyhow::Result<ScrapeReads> {
        let torrents = &torrents[..torrents.len().min(MAX_SCRAPE)];
        let hashes: Vec<Id20> = torrents.iter().map(|t| t.info_hash()).collect();
        let (net, udp) = (self.tracker_net.as_ref(), &self.udp_tracker_client);
        let told = tracker_comms::scrape(tracker, &hashes, net, udp).await?;
        let (reads, numbers) = read_answer(&hashes, &told, reads_all);
        let now = SystemTime::now();
        for (torrent, numbers) in torrents.iter().zip(numbers) {
            if let Some(numbers) = numbers {
                torrent.shared().record_scrape(tracker, numbers, now);
            }
        }
        Ok(reads)
    }
}

/// What the answer says of each torrent asked about. A tracker leaves out a torrent it does not
/// know and one with nobody in it, which comes to the same here: nobody is there. One that did
/// not look at the torrent leaves it out too, and then nothing is known.
fn read_answer(
    asked: &[Id20],
    told: &HashMap<Id20, Scraped>,
    reads_all: bool,
) -> (ScrapeReads, Vec<Option<Scraped>>) {
    let known: Vec<usize> = (0..asked.len())
        .filter(|&i| told.contains_key(&asked[i]))
        .collect();
    let reads = match known[..] {
        _ if asked.len() < 2 => ScrapeReads::Unclear,
        _ if reads_all => ScrapeReads::All,
        [] => ScrapeReads::One,
        [i] if i == 0 || i == asked.len() - 1 => ScrapeReads::One,
        _ => ScrapeReads::All,
    };
    let nobody = Scraped {
        seeders: 0,
        leechers: 0,
    };
    let left_out = (reads != ScrapeReads::One).then_some(nobody);
    let numbers = asked.iter().map(|h| told.get(h).copied().or(left_out)).collect();
    (reads, numbers)
}

impl ManagedTorrentShared {
    /// An answer to a scrape. It is no announce: when the tracker was last reached and with what
    /// error, and when it is announced to next, stay as they are.
    fn record_scrape(&self, tracker: &Url, numbers: Scraped, at: SystemTime) {
        if !self.trackers.read().contains(tracker) {
            // Taken off the torrent meanwhile.
            return;
        }
        let mut map = self.tracker_status.lock();
        let status = map
            .entry(tracker.to_string())
            .or_insert_with(|| TrackerStatus {
                url: tracker.to_string(),
                ..Default::default()
            });
        status.seeders = Some(numbers.seeders);
        status.leechers = Some(numbers.leechers);
        status.swarm = Some(SwarmReport {
            seeders: numbers.seeders,
            leechers: numbers.leechers,
            at,
            announced: false,
        });
    }
}

impl ManagedTorrent {
    /// What each of its trackers last said of the swarm's size, those that said anything.
    pub fn swarm_reports(&self) -> Vec<(Url, SwarmReport)> {
        // In this order, as `tracker_statuses` takes them.
        let known = self.shared.tracker_status.lock();
        let trackers = self.shared.trackers.read();
        trackers
            .iter()
            .filter_map(|t| Some((t.clone(), known.get(t.as_str())?.swarm?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torrent_left_out_of_an_answer_has_nobody_there() {
        use ScrapeReads::*;
        let [a, b, c] = [1u8, 2, 3].map(|n| Id20::new([n; 20]));
        let numbers = |seeders, leechers| Scraped { seeders, leechers };
        let (five, nobody) = (Some(numbers(5, 1)), Some(numbers(0, 0)));
        let of = |asked: &[Id20], told: &[Id20], reads_all| {
            let told = told.iter().map(|h| (*h, numbers(5, 1))).collect();
            read_answer(asked, &told, reads_all)
        };
        assert_eq!(of(&[a, b, c], &[a, c], false), (All, vec![five, nobody, five]));
        assert_eq!(of(&[a], &[], false), (Unclear, vec![nobody]));
        assert_eq!(of(&[a], &[a], true), (Unclear, vec![five]));
        // The first or the last of several, or none: perhaps it looked at one only.
        assert_eq!(of(&[a, b, c], &[c], false), (One, vec![None, None, five]));
        assert_eq!(of(&[a, b, c], &[a], false), (One, vec![five, None, None]));
        assert_eq!(of(&[a, b], &[], false), (One, vec![None, None]));
        // One in the middle, or a tracker that has told of several before: it looked at all.
        assert_eq!(of(&[a, b, c], &[b], false), (All, vec![nobody, five, nobody]));
        assert_eq!(of(&[a, b], &[], true), (All, vec![nobody, nobody]));
    }
}
