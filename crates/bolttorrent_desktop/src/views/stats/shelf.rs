//! Which awards the card of Statistics shows: the one earned last, those before it, and what is
//! next with how far it has come. A secret never shows before it is earned.

use std::cmp::Reverse;

use crate::{
    api::{AwardState, Metric},
    views::achievements::copy,
};

/// What runs at this moment. The list of awards keeps records: a streak that broke counts from
/// its new first day, whatever the longest one was.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    /// Days in a row with an upload, up to today.
    pub streak: u32,
    /// Seconds Air holds without a drop.
    pub air: u64,
}

/// An award not earned yet, and where it stands.
#[derive(Clone, Copy, Debug)]
pub struct Ahead<'a> {
    pub state: &'a AwardState,
    pub value: u64,
}

impl<'a> Ahead<'a> {
    fn of(state: &'a AwardState, now: Now) -> Self {
        let value = match state.award.rule().metric {
            Metric::Streak => now.streak.into(),
            Metric::AirUptime => now.air,
            _ => state.value,
        };
        Ahead { state, value }
    }

    /// How far it has come, 0 to 1.
    pub fn level(&self) -> f32 {
        if self.state.target == 0 {
            return 0.;
        }
        (self.value as f64 / self.state.target as f64).clamp(0., 1.) as f32
    }

    /// The record is what is counted, so «24 of 30 days» is true of now.
    pub fn is_record(&self) -> bool {
        self.value == self.state.value
    }
}

#[derive(Debug, Default)]
pub struct Shelf<'a> {
    /// The one earned last.
    pub latest: Option<&'a AwardState>,
    /// Those earned before it, the newest first.
    pub before: Vec<&'a AwardState>,
    /// The nearest first, one step of a family at a time.
    pub ahead: Vec<Ahead<'a>>,
    /// How many secrets wait to be found.
    pub secrets: usize,
}

impl<'a> Shelf<'a> {
    pub fn of(list: &'a [AwardState], now: Now) -> Self {
        let mut earned: Vec<&AwardState> = list.iter().filter(|s| s.earned()).collect();
        // Of one moment the rarest first, as the toast has them.
        earned.sort_by_key(|s| (Reverse(s.earned_unix), Reverse(s.tier)));
        let mut earned = earned.into_iter();
        let mut ahead: Vec<Ahead> = Vec::new();
        for s in list.iter().filter(|s| !s.earned() && !copy::hidden(s)) {
            // The list goes up each family: the first one not earned is the next step.
            let family = s.award.rule().metric;
            if !ahead.iter().any(|a| a.state.award.rule().metric == family) {
                ahead.push(Ahead::of(s, now));
            }
        }
        // Where nothing has begun, a first of something comes before a hundred of it.
        ahead.sort_by(|a, b| {
            (b.level().total_cmp(&a.level())).then(a.state.tier.is_some().cmp(&b.state.tier.is_some()))
        });
        Shelf {
            latest: earned.next(),
            before: earned.collect(),
            ahead,
            secrets: list.iter().filter(|s| copy::hidden(s)).count(),
        }
    }

    /// How `n` places are shared between those before and those ahead (with the last of them for
    /// the secrets, where no other award is left for it): a little more to what is earned, and
    /// what one side does not need goes to the other.
    pub fn share(&self, n: usize) -> (usize, usize) {
        let ahead = self.ahead.len() + usize::from(self.secrets > 0);
        let want = ((n * 2 + 2) / 5).min(ahead);
        let before = (n - want).min(self.before.len());
        (before, (n - before).min(ahead))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Award;

    fn state(award: Award, value: u64, earned: Option<u64>) -> AwardState {
        let r = award.rule();
        AwardState {
            award,
            group: r.group,
            tier: r.tier,
            unit: r.metric.unit(),
            value,
            target: r.target,
            earned_unix: earned,
            past: false,
            seen: true,
        }
    }

    fn names(v: &[&AwardState]) -> Vec<Award> {
        v.iter().map(|s| s.award).collect()
    }

    fn next(s: &Shelf) -> Vec<Award> {
        s.ahead.iter().map(|a| a.state.award).collect()
    }

    #[test]
    fn the_newest_stands_first_and_the_nearest_next() {
        let list = [
            state(Award::FirstCopy, 300, Some(10)),
            state(Award::Ratio2, 300, Some(30)),
            state(Award::Ratio5, 300, None),
            state(Award::Ratio10, 300, None),
            state(Award::Streak7, 24, Some(20)),
            state(Award::Streak30, 24, None),
            state(Award::Streak100, 24, None),
            state(Award::Timetable, 0, None),
            state(Award::Up10T, 0, None),
            state(Award::Lightspeed, 99 << 20, None),
        ];
        let now = Now { streak: 23, air: 0 };
        let s = Shelf::of(&list, now);
        assert_eq!(s.latest.map(|s| s.award), Some(Award::Ratio2));
        assert_eq!(names(&s.before), [Award::Streak7, Award::FirstCopy]);
        // One step of each family; the secret is counted and not named; what can be done at once
        // before the ten terabytes.
        assert_eq!(
            next(&s),
            [Award::Streak30, Award::Ratio5, Award::Timetable, Award::Up10T]
        );
        assert_eq!(s.secrets, 1);
        // 23 days run now: a day less than the record.
        assert_eq!((s.ahead[0].value, s.ahead[0].is_record()), (23, false));
        assert!(s.ahead[1].is_record());
        // The streak broke yesterday: it is not the nearest any more.
        let s = Shelf::of(&list, Now::default());
        assert_eq!(next(&s)[0], Award::Ratio5);
        assert_eq!(s.ahead.last().map(|a| a.level()), Some(0.));
    }

    #[test]
    fn of_one_moment_the_rarest_is_the_large_one() {
        let list = [
            state(Award::Streak7, 40, Some(9)),
            state(Award::Streak30, 40, Some(9)),
            state(Award::Feeds, 2, Some(9)),
        ];
        let s = Shelf::of(&list, Now::default());
        assert_eq!(s.latest.map(|s| s.award), Some(Award::Streak30));
        assert_eq!(names(&s.before), [Award::Streak7, Award::Feeds]);
    }

    #[test]
    fn the_places_are_all_used() {
        let shelf = |earned: usize, ahead: usize, secrets: bool| {
            let mut list: Vec<AwardState> = Award::all().map(|a| state(a, 0, None)).collect();
            list.retain(|s| secrets || !s.secret());
            for s in list.iter_mut().take(earned) {
                s.earned_unix = Some(5);
            }
            let list: &'static [AwardState] = Box::leak(list.into_boxed_slice());
            let mut s = Shelf::of(list, Now::default());
            s.ahead.truncate(ahead);
            s
        };
        assert_eq!(shelf(9, 9, true).share(7), (4, 3));
        assert_eq!(shelf(9, 9, true).share(4), (2, 2));
        assert_eq!(shelf(9, 9, true).share(10), (6, 4));
        // Little on one side: more of the other.
        assert_eq!(shelf(2, 9, true).share(7), (1, 6));
        assert_eq!(shelf(1, 9, true).share(7), (0, 7));
        assert_eq!(shelf(9, 1, false).share(7), (6, 1));
        // Only secrets are left: one place tells of them. All of them earned: none is ahead.
        assert_eq!(shelf(20, 0, true).share(7), (6, 1));
        assert_eq!(shelf(20, 0, false).share(7), (7, 0));
    }
}
