use super::*;
use crate::{api::StateName, views::list::sort::tests::torrent};

fn keep() -> Change {
    Change {
        category: CatChoice::Keep,
        add_tags: Vec::new(),
        remove_tags: Vec::new(),
        up: None,
        down: None,
        peers: None,
        ratio: None,
        seed_mins: None,
    }
}

#[test]
fn a_box_changes_only_what_was_changed_in_it() {
    // Nothing is set, or they differ: the box opens empty, and left so it changes nothing.
    assert_eq!(change("", ""), Ok(None));
    assert_eq!(change(" 0 ", ""), Ok(Some(None)));
    assert_eq!(change("512", ""), Ok(Some(Some(512))));
    // 512 is set: it stands in the box, and an emptied box lifts it.
    assert_eq!(change("512", "512"), Ok(None));
    assert_eq!(change("", "512"), Ok(Some(None)));
    assert_eq!(change("100", "512"), Ok(Some(Some(100))));
    for wrong in ["-1", "1.5", "abc", "99999999999"] {
        assert_eq!(change(wrong, ""), Err(()), "{wrong}");
    }
    // The seeding time can also follow Settings, which is not the same as no limit.
    assert_eq!(time_change("90", "90"), Ok(None));
    assert_eq!(time_change("", "90"), Ok(Some(LimitChoice::Global)));
    assert_eq!(time_change("0", "90"), Ok(Some(LimitChoice::Unlimited)));
    assert_eq!(time_change("5", ""), Ok(Some(LimitChoice::Own(5))));
    assert_eq!(time_change("x", ""), Err(()));
}

#[test]
fn tags_are_counted_and_what_changes_is_said() {
    let mut a = torrent("a", Kind::Intake, StateName::Downloading);
    a.tags = vec!["linux".into(), "iso".into()];
    let mut b = torrent("b", Kind::Intake, StateName::Downloading);
    b.tags = vec!["iso".into()];
    assert_eq!(tags_of(&[a, b]), [("linux".to_owned(), 1), ("iso".to_owned(), 2)]);
    assert!(keep().words().is_empty());
    let c = Change {
        category: CatChoice::None,
        remove_tags: vec!["iso".into()],
        peers: Some(None),
        ..keep()
    };
    assert_eq!(c.words().len(), 3);
    assert_eq!(shared([1, 1].into_iter()), Some(1));
    assert_eq!(shared([1, 2].into_iter()), None);
    assert_eq!(shared(std::iter::empty::<u8>()), None);
}

#[test]
fn nothing_changed_sends_nothing() {
    let t = torrent("a", Kind::Intake, StateName::Downloading);
    assert!(steps(&t, &keep()).is_empty());
}

#[test]
fn tags_are_added_and_removed_and_each_torrent_keeps_its_own() {
    let mut a = torrent("a", Kind::Intake, StateName::Downloading);
    a.tags = vec!["linux".into(), "old".into()];
    a.display_name = Some("Mine".into());
    a.category = Some("ISO".into());
    let c = Change {
        add_tags: vec!["new".into(), "Linux".into()],
        remove_tags: vec!["OLD".into()],
        ..keep()
    };
    assert_eq!(
        steps(&a, &c),
        vec![Step::Meta {
            name: Some("Mine".into()),
            category: Some("ISO".into()),
            tags: vec!["linux".into(), "new".into()],
        }]
    );
    let c = Change {
        category: CatChoice::None,
        ..keep()
    };
    assert_eq!(
        steps(&a, &c),
        vec![Step::Meta {
            name: Some("Mine".into()),
            category: None,
            tags: a.tags.clone(),
        }]
    );
}

#[test]
fn limits_go_on_top_of_the_torrents_own() {
    let mut a = torrent("a", Kind::Intake, StateName::Downloading);
    a.down_limit_kib = Some(300);
    a.peer_limit = Some(40);
    let c = Change {
        up: Some(Some(100)),
        peers: Some(None),
        ..keep()
    };
    assert_eq!(
        steps(&a, &c),
        vec![Step::Limits {
            up: Some(100),
            down: Some(300),
            peers: None,
        }]
    );
    // Air never downloads: its download box is ignored.
    let air = torrent("b", Kind::Air, StateName::Seeding);
    let c = Change {
        down: Some(Some(5)),
        ratio: Some(LimitChoice::Own(2.0)),
        seed_mins: Some(LimitChoice::Own(60)),
        ..keep()
    };
    assert!(steps(&air, &c).is_empty());
}

#[test]
fn a_seeding_limit_changed_leaves_the_others_as_they_were() {
    let mut a = torrent("a", Kind::Intake, StateName::Downloading);
    // The ratio follows Settings (2.0 now); the idle time is the torrent's own.
    a.ratio_limit = Some(2.0);
    a.share = SeedLimits {
        inactive_mins: LimitChoice::Own(30),
        ..SeedLimits::default()
    };
    let c = Change {
        seed_mins: Some(LimitChoice::Own(90)),
        ..keep()
    };
    let share = SeedLimits {
        seed_time_mins: LimitChoice::Own(90),
        ..a.share
    };
    assert_eq!(share.ratio, LimitChoice::Global);
    assert_eq!(steps(&a, &c), vec![Step::Share(share)]);
    let c = Change {
        ratio: Some(LimitChoice::Unlimited),
        ..keep()
    };
    let share = SeedLimits {
        ratio: LimitChoice::Unlimited,
        ..a.share
    };
    assert_eq!(steps(&a, &c), vec![Step::Share(share)]);
}
