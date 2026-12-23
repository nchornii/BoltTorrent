//! The peers of both looks' tables: by what they go, and the lines of them in sight.

use std::cmp::Ordering;

use gpui_kit::{AnyElement, Context, Div, Window};

use crate::{api::PeerDetail, format::duration, i18n::Lf, views::list::viewport::line_key};

use super::DetailsView;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerSort {
    Addr,
    Client,
    Progress,
    Down,
    Up,
    Got,
    Sent,
    Country,
    Flags,
    Relevance,
    Contribution,
    Files,
}

/// The peers in the table's order: the chosen column, biggest first for numbers; `back` turns
/// it round. A value the peer has not told is last either way.
pub fn sorted(rows: &[PeerDetail], key: PeerSort, back: bool, all: bool) -> Vec<&PeerDetail> {
    fn order<T>(
        a: &Option<T>,
        b: &Option<T>,
        back: bool,
        cmp: impl Fn(&T, &T) -> Ordering,
    ) -> Ordering {
        match (a, b) {
            (Some(a), Some(b)) if back => cmp(b, a),
            (Some(a), Some(b)) => cmp(a, b),
            (a, b) => b.is_some().cmp(&a.is_some()),
        }
    }
    let shown = rows.iter().filter(|p| all || p.state == "live");
    let text = |p: &PeerDetail| -> Option<String> {
        match key {
            PeerSort::Addr => Some(p.addr.to_lowercase()),
            PeerSort::Client => Some(p.client.as_deref().unwrap_or("").to_lowercase()),
            PeerSort::Country => p.country.clone(),
            PeerSort::Flags => Some(p.flags.clone()),
            _ => Some(p.files.join(", ").to_lowercase()),
        }
    };
    let num = |p: &PeerDetail| -> Option<f64> {
        match key {
            PeerSort::Progress => p.progress.map(f64::from),
            PeerSort::Down => Some(p.down_bps as f64),
            PeerSort::Up => Some(p.up_bps as f64),
            PeerSort::Got => Some(p.downloaded_bytes as f64),
            PeerSort::Sent => Some(p.uploaded_bytes as f64),
            PeerSort::Relevance => p.relevance.map(f64::from),
            _ => Some(f64::from(p.contribution)),
        }
    };
    match key {
        PeerSort::Addr
        | PeerSort::Client
        | PeerSort::Country
        | PeerSort::Flags
        | PeerSort::Files => {
            let mut v: Vec<_> = shown.map(|p| (text(p), p)).collect();
            v.sort_by(|a, b| order(&a.0, &b.0, back, String::cmp));
            v.into_iter().map(|x| x.1).collect()
        }
        _ => {
            let mut v: Vec<_> = shown.map(|p| (num(p), p)).collect();
            v.sort_by(|a, b| order(&a.0, &b.0, back, |a, b| b.total_cmp(a)));
            v.into_iter().map(|x| x.1).collect()
        }
    }
}

/// Of a peer that dropped off and is called back (issue #51): when. `short`: where there is little
/// room, for the number is what must stay.
pub(super) fn call_words(x: &PeerDetail, short: bool) -> Option<String> {
    let wait = duration(x.reconnect_in?.into());
    Some(if short {
        Lf!("again in {wait}", "снова через {wait}")
    } else {
        Lf!("Reconnecting in {wait}", "Подключится снова через {wait}")
    })
}

impl DetailsView {
    /// A click on a column's heading: the table goes by it, a second one turns it round.
    pub(super) fn sort_peers(&mut self, key: PeerSort, on: bool, cx: &mut Context<Self>) {
        self.peer_back = on && !self.peer_back;
        self.peer_sort = key;
        cx.notify();
    }

    /// The rows of a peer table that are in sight, with the room of the others.
    pub(super) fn peer_list(
        &self,
        shown: &[&PeerDetail],
        guess: f32,
        window: &Window,
        cx: &mut Context<Self>,
        row: impl Fn(usize, PeerDetail, &mut Context<Self>) -> AnyElement,
    ) -> Div {
        let key = |i: usize| line_key(&shown[i].addr);
        let part = self
            .peer_lines
            .part(&self.scroll, shown.len(), guess, key, None, window);
        let drawn = part
            .range
            .clone()
            .map(|i| (key(i), row(i, shown[i].clone(), cx)))
            .collect();
        self.peer_lines
            .list(part, drawn, &self.scroll, cx.entity_id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(addr: &str, state: &str, up: u64) -> PeerDetail {
        PeerDetail {
            addr: addr.into(),
            conn_kind: Some("tcp".into()),
            state: state.into(),
            up_bps: up,
            ..Default::default()
        }
    }

    #[test]
    fn the_new_columns_sort_too() {
        let mut a = peer("1.1.1.1:1", "live", 0);
        a.relevance = Some(0.2);
        a.country = Some("SE".into());
        let mut b = peer("2.2.2.2:2", "live", 0);
        b.relevance = Some(0.9);
        b.country = Some("DE".into());
        let c = peer("3.3.3.3:3", "live", 0);
        let rows = vec![a, b, c];
        let by =
            |k| -> Vec<&str> { sorted(&rows, k, false, true).iter().map(|p| p.addr.as_str()).collect() };
        assert_eq!(
            by(PeerSort::Relevance),
            ["2.2.2.2:2", "1.1.1.1:1", "3.3.3.3:3"]
        );
        // A peer without a country goes last.
        assert_eq!(
            by(PeerSort::Country),
            ["2.2.2.2:2", "1.1.1.1:1", "3.3.3.3:3"]
        );
        // Turned round, what is not known stays last.
        let back =
            |k| -> Vec<&str> { sorted(&rows, k, true, true).iter().map(|p| p.addr.as_str()).collect() };
        for key in [PeerSort::Relevance, PeerSort::Country] {
            assert_eq!(back(key), ["1.1.1.1:1", "2.2.2.2:2", "3.3.3.3:3"]);
        }
        assert_eq!(back(PeerSort::Addr)[0], "3.3.3.3:3");
    }

    #[test]
    fn a_peer_that_is_called_back_says_when() {
        let mut p = peer("1.1.1.1:1", "dead", 0);
        assert_eq!(call_words(&p, false), None);
        for (secs, en, ru) in [
            (40, "Reconnecting in 40\u{a0}s", "Подключится снова через 40\u{a0}с"),
            (300, "Reconnecting in 5\u{a0}min", "Подключится снова через 5\u{a0}мин"),
        ] {
            p.reconnect_in = Some(secs);
            let said = call_words(&p, false).unwrap();
            assert!(said == en || said == ru, "{said}");
            let number = said.rsplit(' ').next().unwrap();
            assert!(call_words(&p, true).unwrap().ends_with(number));
        }
    }

    #[test]
    fn the_fastest_come_first_and_dead_ones_hide() {
        let rows = vec![
            peer("1.1.1.1:1", "live", 10),
            peer("2.2.2.2:2", "live", 30),
            peer("3.3.3.3:3", "dead", 99),
        ];
        let v = sorted(&rows, PeerSort::Up, false, false);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].addr, "2.2.2.2:2");
        assert_eq!(sorted(&rows, PeerSort::Up, false, true)[0].addr, "3.3.3.3:3");
        assert_eq!(sorted(&rows, PeerSort::Addr, false, true)[0].addr, "1.1.1.1:1");
    }
}
