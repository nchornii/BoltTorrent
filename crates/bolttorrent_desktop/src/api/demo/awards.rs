//! The awards of the demo: its own made-up numbers measured by the real rules.

use super::*;

pub(super) const DAY: u64 = 24 * 60 * 60;

impl State {
    /// The achievements of the demo: its own made-up numbers measured by the real rules, so the
    /// gallery shows a believable mix. All earned «in the past» and already greeted: the demo
    /// starts without toasts (`--toast achievement` shows them).
    pub(super) fn achievements(&self) -> Vec<AwardState> {
        use bolttorrent_core::DailyArchive;
        use bolttorrent_services::{Book, Facts, Metric, Observed};

        let mut book = Book::default();
        for t in &self.torrents {
            let t = &t.t;
            book.track(
                Observed {
                    hash: &t.info_hash,
                    size: if t.selected_bytes > 0 {
                        t.selected_bytes
                    } else {
                        t.total_bytes
                    },
                    up: t.uploaded_bytes,
                    added: t.added_unix,
                    downloaded: t.kind == Kind::Intake && t.finished && t.downloaded_bytes > 0,
                    seeding: t.state == StateName::Seeding,
                    seeders: t.seeders,
                },
                0,
            );
        }
        let today = crate::clock::local().date_naive();
        if !self.opts.scenario.empty() {
            // Three nights with upload, some weeks ago (the demo's days have no hours).
            for back in [44, 43, 12] {
                book.add_night(&(today - chrono::Days::new(back)).to_string());
            }
            // Downloads finished in the past and removed since.
            for i in 0..9 {
                book.note_done(&format!("demo-done-{i:02}-000000000"));
            }
        }

        let mut f = Facts::default();
        let mut totals = DailyArchive::default();
        for d in &self.days {
            totals.add_day(&d.date, d.up, d.down);
            if let Some(peak) = d.peak {
                f.raise(Metric::PeakSpeed, peak.bytes_per_sec);
            }
            if d.date.ends_with("-01-01") && d.up > 0 {
                f.set(Metric::NewYear, 1);
            }
        }
        f.set(Metric::Uploaded, totals.up);
        f.set(Metric::Downloaded, totals.down);
        f.set(Metric::Streak, totals.longest_upload_streak.into());
        if let Some(first) = totals
            .first_day
            .as_deref()
            .and_then(crate::format::parse_ymd)
        {
            f.set(Metric::Age, (today - first).num_days().max(0) as u64);
        }
        let snap = self.snap();
        f.set(
            Metric::Peers,
            snap.torrents
                .iter()
                .map(|t| u64::from(t.peers_connected))
                .sum(),
        );
        f.set(Metric::Incoming, snap.air_reach.incoming);
        if !self.opts.scenario.empty() {
            // A session that held 31 hours before this one.
            f.set(Metric::AirUptime, 31 * 3600);
            // A few of the secrets found.
            for m in [Metric::AllDay, Metric::FullMoon, Metric::Friday13] {
                f.set(m, 1);
            }
            f.set(Metric::DayDownloads, 4);
        }
        let feeds = u64::from(!self.feeds.is_empty());
        f.set(
            Metric::Rss,
            feeds + u64::from(feeds > 0 && !self.rules.is_empty()),
        );
        f.set(Metric::Indexers, self.idx.len() as u64);
        f.set(Metric::Schedule, u64::from(self.app.schedule.enabled));
        let labelled = snap
            .torrents
            .iter()
            .any(|t| t.category.is_some() || !t.tags.is_empty());
        f.set(Metric::Labels, u64::from(labelled));
        f.set(
            Metric::SuperSeeding,
            u64::from(snap.torrents.iter().any(|t| t.super_seeding)),
        );
        f.set(
            Metric::QuietMode,
            u64::from(self.settings.speed_mode == SpeedMode::Quiet),
        );
        let back = self
            .log
            .iter()
            .filter(|e| e.kind == EventKind::AdapterBack)
            .map(|e| e.at_unix)
            .min();
        f.set(Metric::AdapterBack, u64::from(back.is_some()));

        let now = self.now;
        // When each was earned: where the made-up days cross the line, else a spread over the year.
        let crossing = |target: u64, pick: fn(&DayTotal) -> u64| {
            let mut sum = 0u64;
            self.days.iter().find_map(|d| {
                sum += pick(d);
                (sum >= target)
                    .then(|| crate::format::parse_ymd(&d.date))
                    .flatten()
            })
        };
        let streak_day = |n: u64| {
            let mut a = DailyArchive::default();
            self.days.iter().find_map(|d| {
                a.add_day(&d.date, d.up, d.down);
                (u64::from(a.longest_upload_streak) >= n)
                    .then(|| crate::format::parse_ymd(&d.date))
                    .flatten()
            })
        };
        let at_noon = |date: chrono::NaiveDate| {
            date.and_hms_opt(12, 0, 0)
                .and_then(|t| chrono::Local.from_local_datetime(&t).earliest())
                .map(|t| t.timestamp() as u64)
        };
        let date_of = |a: Award| {
            let r = a.rule();
            let day = match r.metric {
                Metric::Uploaded => crossing(r.target, |d| d.up),
                Metric::Downloaded => crossing(r.target, |d| d.down),
                Metric::Streak => streak_day(r.target),
                _ => None,
            };
            // The last such day there was.
            let last = |fits: fn(chrono::NaiveDate) -> bool| {
                (today.iter_days().rev().skip(1).take(400)).find(|d| fits(*d))
            };
            let day = day.or_else(|| match a {
                Award::NewYear => last(|d| d.ordinal() == 1),
                Award::Friday13 => last(|d| d.day() == 13 && d.weekday() == chrono::Weekday::Fri),
                _ => None,
            });
            if let Some(at) = day.and_then(at_noon) {
                return Some(at);
            }
            if a == Award::Phoenix {
                return back;
            }
            let days_ago = match a {
                Award::FirstCopy => 352,
                Award::FirstDownload => 360,
                Award::FirstIncoming => 340,
                Award::Seeker => 300,
                Award::Feeds => 270,
                Award::Ratio2 => 230,
                Award::Order => 190,
                Award::Downloads10 => 150,
                Award::Crowd25 => 120,
                Award::Copies10 => 96,
                Award::Ratio5 => 70,
                Award::Rescuer => 58,
                Award::NightShift => 44,
                Award::AirDay => 30,
                Award::AllDay => 81,
                Award::FullMoon => 25,
                _ => 5 + (a as u64 * 37) % 200,
            };
            Some(now.saturating_sub(days_ago * DAY))
        };
        book.update(&f, now, true, date_of);
        let all: Vec<Award> = Award::all().collect();
        book.mark_seen(&all);
        let mut list = book.states();
        if let Some(awards) = self.opts.awards {
            awards.apply(&mut list, now);
        }
        list
    }
}
