//! The charts, the events and the days, as the window reads them (`crate::telemetry`).

use super::*;
use crate::{
    status::{History, WindowShare},
    store::{DailyArchive, DayTotals},
    trend::{ChartSpan, GivenDays, LastUploads, MonthGiven, Received, UploadDays},
};

impl Engine {
    pub fn history(&self, span: ChartSpan) -> History {
        self.shared.telemetry.lock().history(span)
    }

    pub fn minutes(&self, hash: &str) -> Vec<u64> {
        self.shared.telemetry.lock().minutes(hash)
    }

    /// What the torrent received lately: by the minute, the hour and the quarter of a day.
    pub fn received(&self, hash: &str) -> Received {
        let since = match self.shared.directs.added(hash) {
            Some(at) => at,
            None => self.shared.seed(hash).map_or(0, |s| s.added_unix),
        };
        self.shared.telemetry.lock().received(hash, since)
    }

    /// What the torrent uploaded by the quarter of a day, a month back.
    pub fn upload_days(&self, hash: &str) -> UploadDays {
        self.shared.telemetry.lock().upload_days(hash)
    }

    /// When each torrent uploaded last, to the quarter of a day.
    pub fn last_uploads(&self) -> LastUploads {
        self.shared.telemetry.lock().last_uploads()
    }

    /// What the torrents gave by the calendar month, oldest first.
    pub fn months(&self) -> Vec<MonthGiven> {
        self.shared.telemetry.lock().months()
    }

    /// What each torrent gave in the last `days` days, today among them (30 at most).
    pub fn given(&self, days: u64) -> GivenDays {
        self.shared.telemetry.lock().given(days)
    }

    /// Who moved the most between two moments of the history of `span`.
    pub fn window(&self, span: ChartSpan, from_unix: u64, to_unix: u64) -> Vec<WindowShare> {
        self.shared.telemetry.lock().window(span, from_unix, to_unix)
    }

    pub fn events(&self) -> Vec<Event> {
        self.shared.telemetry.lock().events()
    }

    pub fn journal(&self) -> (u64, Vec<(u64, Event)>) {
        self.shared.telemetry.lock().journal()
    }

    /// Clears journal rows from the lists, or brings them back (`Telemetry::hide_events`).
    pub fn hide_events(&self, ids: &[u64], hidden: bool) -> anyhow::Result<u64> {
        self.shared.telemetry.lock().hide_events(ids, hidden)
    }

    /// Writes a problem the app had with a torrent (a program it did not start) into the
    /// journal as a torrent error, so the window shows it.
    pub fn note_torrent_problem(&self, hash: &str, text: &str) {
        let seed = self.shared.seed(hash).ok();
        self.shared.event(EventKind::TorrentError, seed.as_ref(), text);
    }

    /// Events newer than the caller's last revision, newest first.
    pub fn events_since(&self, revision: u64) -> (u64, Vec<Event>) {
        self.shared.telemetry.lock().events_since(revision)
    }

    pub fn daily(&self) -> (Vec<(String, DayTotals)>, DailyArchive) {
        let store = self.shared.store.lock();
        let days = store
            .daily
            .iter()
            .map(|(date, totals)| (date.clone(), *totals))
            .collect();
        (days, store.daily_archive.clone())
    }
}
