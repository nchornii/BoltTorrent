use super::*;
use super::windows::Detached;
use super::tablo::Orders;
use super::classic::PANE_W_MAX;

fn read(json: &str) -> Layout {
    serde_json::from_str(json).unwrap()
}

#[test]
fn junk_reads_as_the_default() {
    let l: Layout = serde_json::from_str(r#"{"no_such_key": 1}"#).unwrap();
    assert_eq!(l, Layout::default());
    assert_eq!(read("[1, 2]"), Layout::default());
    assert_eq!(read(r#"{"classic": "wide"}"#), Layout::default());
}

#[test]
fn reads_what_it_writes() {
    let mut l = Layout::default();
    l.classic
        .move_column(Column::Ratio, Some(Column::Name), false);
    l.classic.toggle_column(Column::Peers);
    l.classic.set_width(Column::Size, 90.);
    l.classic.pane = PaneDock::Right;
    l.classic.pane_tab = PaneTab::Peers;
    l.classic.toggle_fold(Section::Trackers);
    l.classic.labels = false;
    l.tablo.inspector = InspectorDock::Left;
    l.tablo.compact = true;
    l.tablo.unfolded_when_low = true;
    l.tablo.inspector_w = Some(360.);
    l.tablo.toggle_tile(Tile::Today);
    l.windows.stats = Detached {
        open: true,
        bounds: Some([100., 80., 900., 640.]),
        display: Some("a-b".into()),
    };
    l.files = FileOrder {
        by: FileKey::Left,
        turned: true,
    };
    let text = serde_json::to_string(&l).unwrap();
    assert_eq!(read(&text), l);
    assert!(text.contains(r#""pane":"right""#), "{text}");
    assert!(text.contains(r#""pane_tab":"peers""#), "{text}");
    assert!(text.contains(r#""files":{"by":"left","turned":true}"#), "{text}");
}

/// Issue #8: the files' order is kept like the lists' ones; a file from before it, or with
/// a key it does not know, has the names from A, the order the files always had.
#[test]
fn the_files_order_is_read_leniently() {
    assert_eq!(read(r#"{"tablo": {}}"#).files, FileOrder::default());
    assert_eq!(FileOrder::default().by, FileKey::Name);
    assert!(!FileOrder::default().descending());
    let l = read(r#"{"files": {"by": "colour", "turned": true}}"#);
    assert_eq!(l.files, FileOrder { by: FileKey::Name, turned: true });
    assert_eq!(read(r#"{"files": "size"}"#).files, FileOrder::default());
    let l = read(r#"{"files": {"by": "priority", "turned": "yes"}}"#);
    assert_eq!(l.files, FileOrder { by: FileKey::Priority, turned: false });
    // A number starts from the most; picked again it turns round, another key starts anew.
    let size = FileOrder::default().pick(FileKey::Size);
    assert!(size.descending() && !size.turned);
    assert!(!size.pick(FileKey::Size).descending());
    assert!(!size.pick(FileKey::Size).pick(FileKey::Left).turned);
    // Air's files have no priority and nothing left: they go by name.
    let prio = FileOrder { by: FileKey::Priority, turned: true };
    assert_eq!(prio.of(true), FileOrder::default());
    // The trackers' table, the same way.
    let l = read(r#"{"trackers": {"by": "seeds", "turned": true}}"#);
    assert_eq!(l.trackers, TrackerOrder { by: TrackerKey::Seeds, turned: true });
    assert_eq!(read(r#"{"trackers": {"by": "size"}}"#).trackers, TrackerOrder::default());
    let seeds = TrackerOrder::default().pick(TrackerKey::Seeds);
    assert!(seeds.descending() && !seeds.pick(TrackerKey::Seeds).descending());
    assert!(!seeds.pick(TrackerKey::Status).descending());
    assert_eq!(prio.of(false), prio);
    assert_eq!(size.of(true), size);
}

#[test]
fn one_bad_value_costs_only_itself() {
    let l = read(
        r#"{"classic": {"pane": "floating", "pane_h": "tall", "side_w": 250,
                "columns": ["ratio", "nonsense", "name", "ratio"],
                "widths": {"size": 80, "bogus": 9, "up": "x"}},
               "tablo": {"inspector": "left", "tiles": 5}}"#,
    );
    let c = &l.classic;
    assert_eq!(c.pane, PaneDock::Bottom);
    assert_eq!(c.pane_h, PANE_H);
    assert_eq!(c.side_w, 250.);
    // Unknown names drop, repeats drop, the missing come back where they belong: the number
    // first, the size after the name, and so on.
    assert_eq!(
        c.shown()[..5],
        [Column::Num, Column::Ratio, Column::Name, Column::Category, Column::Size],
        "{:?}",
        c.columns
    );
    assert_eq!(c.columns.len(), Column::ALL.len());
    // The columns the file did not know yet wait in the menu.
    assert_eq!(c.hidden, Column::EXTRA);
    assert_eq!(c.widths.len(), 1);
    assert_eq!(c.width_of(Column::Size), 80.);
    assert_eq!(l.tablo.inspector, InspectorDock::Left);
    assert_eq!(l.tablo.tiles, Tile::ALL.to_vec());
}

#[test]
fn sizes_are_clamped() {
    let l = read(
        r#"{"classic": {"side_w": 5, "pane_w": 4000, "pane_h": 10,
                "widths": {"num": 1, "size": 9999}}, "tablo": {"inspector_w": 12}}"#,
    );
    assert_eq!(l.classic.side_w, SIDE_MIN);
    assert_eq!(l.classic.pane_w, PANE_W_MAX);
    assert_eq!(l.classic.pane_h, PANE_MIN);
    assert_eq!(l.classic.width_of(Column::Num), Column::Num.min_width());
    assert_eq!(l.classic.width_of(Column::Size), COL_MAX);
    assert_eq!(l.tablo.inspector_w, Some(INSPECTOR_MIN));
    let mut c = ClassicLayout::default();
    c.set_width(Column::Name, 300.);
    c.set_width(Column::Eta, f32::NAN);
    assert!(c.widths.is_empty());
}

#[test]
fn the_name_cannot_be_hidden() {
    let mut c = ClassicLayout::default();
    c.toggle_column(Column::Name);
    c.toggle_column(Column::Seeds);
    assert!(c.shown().contains(&Column::Name));
    assert!(!c.shown().contains(&Column::Seeds));
    c.toggle_column(Column::Seeds);
    assert_eq!(c.hidden, Column::EXTRA);
    // A file from before the new columns: the extra ones wait, Category shows.
    let l = read(r#"{"classic": {"hidden": ["name", "eta", "eta"]}}"#);
    assert_eq!(l.classic.hidden[0], Column::Eta);
    assert_eq!(l.classic.hidden.len(), 1 + Column::EXTRA.len());
    assert!(l.classic.shown().contains(&Column::Category));
    // Once the user shows it, the saved layout keeps it shown.
    let mut c = ClassicLayout::default();
    c.toggle_column(Column::Availability);
    let saved = serde_json::to_value(&c).unwrap();
    let back = ClassicLayout::from(saved);
    assert!(back.shown().contains(&Column::Availability));
}

#[test]
fn columns_move_before_or_after_another() {
    let mut c = ClassicLayout::default();
    c.move_column(Column::Ratio, Some(Column::Num), false);
    assert_eq!(c.columns[..2], [Column::Ratio, Column::Num]);
    c.move_column(Column::Ratio, Some(Column::Size), true);
    assert_eq!(
        c.columns[..4],
        [Column::Num, Column::Name, Column::Category, Column::Size]
    );
    assert_eq!(c.columns[4], Column::Ratio);
    // Onto itself: nothing moves.
    let before = c.columns.clone();
    c.move_column(Column::Size, Some(Column::Size), true);
    assert_eq!(c.columns, before);
    c.move_column(Column::Num, None, false);
    assert_eq!(c.columns.last(), Some(&Column::Num));
    c.reset_columns();
    assert_eq!(c, ClassicLayout::default());
}

#[test]
fn narrow_tables_let_the_minor_columns_go() {
    let c = ClassicLayout::default();
    let names = |v: Vec<(Column, f32)>| v.into_iter().map(|x| x.0).collect::<Vec<_>>();
    assert_eq!(c.fit(1200. - 215.).len(), 11);
    // A 1200 px window's client area is a little narrower than 1200; the category needs a
    // wider one.
    assert_eq!(c.fit(1184. - 215.).len(), 11);
    assert!(names(c.fit(1440. - 215.)).contains(&Column::Category));
    assert!(!names(c.fit(1200. - 215.)).contains(&Column::Category));
    assert!(c.wide_width(600.) > 1000. && c.wide_width(4000.) == 4000.);
    let at_min = names(c.fit(960. - 215.));
    assert!(at_min.contains(&Column::Name) && at_min.contains(&Column::Progress));
    for gone in [Column::Ratio, Column::Peers, Column::Seeds, Column::Num] {
        assert!(!at_min.contains(&gone), "{gone:?} should go at 960 px");
    }
    // How long it still takes is worth more than room after a word.
    for kept in [Column::Size, Column::Down, Column::Up, Column::Eta] {
        assert!(at_min.contains(&kept), "{kept:?} stays at 960 px");
    }
}

#[test]
fn roomy_columns_give_way_before_one_goes() {
    let mut c = ClassicLayout::default();
    let of = |c: &ClassicLayout, w: f32, x: Column| {
        c.fit(w).into_iter().find(|y| y.0 == x).map(|y| y.1)
    };
    // With room for all of it nothing is narrower.
    assert_eq!(of(&c, 1400., Column::Progress), Some(128.));
    assert_eq!(of(&c, 1400., Column::Status), Some(128.));
    // The minor ones do not come back at the name's cost.
    assert_eq!(of(&c, 1071., Column::Category), None);
    // At every width the table is full, the name keeps its least, and nothing is under its own.
    for w in (420..1500).step_by(7) {
        let w = w as f32;
        let cols = c.fit(w);
        let sum: f32 = cols.iter().map(|x| x.1).sum::<f32>()
            + COL_GAP * (cols.len() - 1) as f32
            + 2. * COL_PAD;
        assert!((sum - w).abs() < 0.01, "{w}: {sum}");
        assert!(of(&c, w, Column::Name).unwrap() >= NAME_MIN - 0.01, "{w}: {cols:?}");
        assert!(of(&c, w, Column::Progress).is_none_or(|x| (92. ..=128.).contains(&x)), "{w}");
        assert!(of(&c, w, Column::Status).is_none_or(|x| (106. ..=128.).contains(&x)), "{w}");
    }
    // A long word of a state keeps its room.
    let status = c.fit_words(760., 127.).into_iter().find(|x| x.0 == Column::Status).unwrap().1;
    assert!(status >= 127., "{status}");
    for w in [760., 1000., 1400.] {
        let status = c.fit_words(w, 136.).into_iter().find(|x| x.0 == Column::Status).unwrap().1;
        assert_eq!(status, 136., "a longer one than the column is made for, at {w}");
    }
    // A width set by hand is the user's word.
    c.set_width(Column::Progress, 128.);
    assert_eq!(of(&c, 745., Column::Progress), Some(128.));
    let gives = |w: i32| of(&c, w as f32, Column::Status).is_some_and(|x| x < 128.);
    assert!((700..1000).any(gives), "the other one gives way alone");
}

#[test]
fn the_auto_hiding_works_on_the_users_choice() {
    let mut c = ClassicLayout::default();
    // Hidden by hand: the space goes to the name, so Ratio comes back at 1000.
    assert!(!c.fit(1000. - 215.).iter().any(|x| x.0 == Column::Ratio));
    c.toggle_column(Column::Seeds);
    c.toggle_column(Column::Peers);
    c.toggle_column(Column::Eta);
    let cols = c.fit(1000. - 215.);
    assert!(cols.iter().any(|x| x.0 == Column::Ratio));
    assert!(!cols.iter().any(|x| x.0 == Column::Seeds));
    // Very wide columns of the user's: past the minor ones, the rightmost go.
    let mut c = ClassicLayout::default();
    c.set_width(Column::Progress, 400.);
    c.set_width(Column::Status, 400.);
    let cols = c.fit(745.);
    let name = cols.iter().find(|x| x.0 == Column::Name).unwrap().1;
    assert!(name >= NAME_MIN, "{cols:?}");
    assert!(cols.iter().any(|x| x.0 == Column::Progress), "{cols:?}");
    // The order is the user's.
    c.move_column(Column::Up, Some(Column::Num), false);
    assert_eq!(c.fit(1200.)[0].0, Column::Up);
    // The name takes the rest.
    let cols = ClassicLayout::default().fit(1000.);
    let sum: f32 = cols.iter().map(|x| x.1).sum::<f32>()
        + COL_GAP * (cols.len() - 1) as f32
        + 2. * COL_PAD;
    assert!((sum - 1000.).abs() < 0.01);
}

#[test]
fn dividers_move_the_edge_under_the_pointer() {
    let c = ClassicLayout::default();
    let cols = c.fit(1000.);
    let d = ClassicLayout::dividers(&cols);
    assert_eq!(d.len(), cols.len() - 1);
    // # | Name: the number's right edge.
    assert_eq!((d[0].col, d[0].sign), (Column::Num, 1.));
    assert_eq!(d[0].x, COL_PAD + 22. + COL_GAP / 2.);
    // Name | Size and Size | Progress: the left edges of Size and Progress.
    assert_eq!((d[1].col, d[1].sign), (Column::Size, -1.));
    assert_eq!((d[2].col, d[2].sign), (Column::Progress, -1.));
    let last = d.last().unwrap();
    assert_eq!(last.col, Column::Ratio);
    // Its edge is the table's right edge minus the padding and the ratio's width.
    assert!((last.x - (1000. - COL_PAD - 44. - COL_GAP / 2.)).abs() < 0.01);
}

#[test]
fn a_resize_keeps_the_minimum_and_the_names_room() {
    // Widening by 100 with 40 to spare stops at +40.
    assert_eq!(resized(Column::Size, 66., 1., 100., 40.), 106.);
    // Narrowing never goes under the minimum.
    assert_eq!(resized(Column::Size, 66., 1., -500., 40.), 36.);
    // Right of the name: moving left widens.
    assert_eq!(resized(Column::Down, 74., -1., -20., 200.), 94.);
    // No room: it may only shrink.
    assert_eq!(resized(Column::Up, 68., 1., 30., 0.), 68.);
    assert_eq!(resized(Column::Up, 68., 1., 500., 1000.), COL_MAX);
}

#[test]
fn sections_fold_hide_and_move() {
    let mut c = ClassicLayout::default();
    c.toggle_fold(Section::Network);
    assert!(c.folded(Section::Network));
    c.toggle_section(Section::Categories);
    assert_eq!(
        c.shown_sections(),
        [
            Section::Status,
            Section::Network,
            Section::Tags,
            Section::Trackers,
            Section::Folders
        ]
    );
    c.move_section(Section::Trackers, Some(Section::Status), false);
    assert_eq!(c.sections[0], Section::Trackers);
    c.step_section(Section::Trackers, true);
    assert_eq!(c.sections[0], Section::Trackers);
    c.step_section(Section::Trackers, false);
    assert_eq!(c.sections[..2], [Section::Status, Section::Trackers]);
}

#[test]
fn tablos_table_is_kept_and_an_old_file_still_opens() {
    use crate::model::SortKey;
    // A file from before the table had columns of its own.
    let old = read(r#"{"tablo": {"compact": true}}"#);
    assert_eq!(old.tablo.table, ListTable::default());
    assert_eq!((old.tablo.view, old.tablo.orders), (ViewMode::Rows, Orders::default()));

    let mut l = Layout::default();
    l.tablo.view = ViewMode::Table;
    *l.tablo.orders.of(Some(Kind::Air)) = Order { by: SortKey::Col(Column::Day), turned: true };
    let t = &mut l.tablo.table;
    t.toggle_column(Column::Ratio);
    t.toggle_column(Column::Name);
    t.move_column(Column::Ratio, Column::Name, false);
    t.move_column(Column::Name, Column::Size, true);
    t.set_width(Column::Up, 5.);
    t.group = GroupBy::Tracker;
    t.totals = false;
    assert_eq!(t.columns[..2], [Column::Name, Column::Ratio], "the name stays first");
    assert_eq!(t.shown()[0], Column::Ratio);
    assert_eq!(t.widths[&Column::Up], Column::Up.min_width());
    assert_eq!(read(&serde_json::to_string(&l).unwrap()), l);

    // Words of a newer version, a column that does not exist here, junk.
    let t = read(
        r#"{"tablo": {"view": "map", "orders": {"all": {"by": "moon", "turned": true}},
                "table": {"columns": ["size", "num", "comet", "name"], "hidden": ["name", "up"],
                    "group": "weather", "widths": {"num": 90, "down": 100}}}}"#,
    )
    .tablo;
    assert_eq!((t.view, t.orders.all.by), (ViewMode::Rows, SortKey::State));
    assert_eq!(t.table.columns[..2], [Column::Name, Column::Size]);
    assert_eq!(t.table.columns.len(), ListTable::ALL.len());
    assert_eq!(t.table.hidden[0], Column::Up);
    assert_eq!(t.table.group, GroupBy::Status);
    assert_eq!(t.table.widths.len(), 1);
}

#[test]
fn every_column_and_tool_has_one_place_in_its_menu() {
    let mut cols: Vec<Column> = Column::GROUPS.concat();
    cols.push(Column::Name);
    assert_eq!(cols.len(), Column::ALL.len());
    assert!(Column::ALL.iter().all(|c| cols.contains(c)));
    let tools: Vec<Tool> = Tool::GROUPS.concat();
    assert!(Tool::EXTRA.iter().all(|t| tools.contains(t)));
    let mut c = ClassicLayout::default();
    assert!(c.has_tool(Tool::Start) && !c.has_tool(Tool::Recheck));
    c.toggle_tool(Tool::Recheck);
    c.toggle_tool(Tool::Start);
    let back = ClassicLayout::from(serde_json::to_value(&c).unwrap());
    assert!(back.has_tool(Tool::Recheck) && !back.has_tool(Tool::Start));
    assert_eq!(back, c);
}

#[test]
fn tiles_follow_the_tab_and_the_users_order() {
    let mut t = TabloLayout::default();
    assert_eq!(
        t.tiles_of(Kind::Intake),
        [Tile::Speed, Tile::Upload, Tile::Queue, Tile::Today]
    );
    assert_eq!(
        t.tiles_of(Kind::Air),
        [Tile::Speed, Tile::Adapter, Tile::Copies, Tile::Today]
    );
    t.move_tile(Tile::Today, Some(Tile::Speed), false);
    t.toggle_tile(Tile::Copies);
    assert_eq!(
        t.tiles_of(Kind::Air),
        [Tile::Today, Tile::Speed, Tile::Adapter]
    );
    assert_eq!(
        t.tiles_of(Kind::Intake),
        [Tile::Today, Tile::Speed, Tile::Upload, Tile::Queue]
    );
}

#[test]
fn the_inspector_follows_the_window_unless_set() {
    let mut t = TabloLayout::default();
    assert_eq!(t.inspector_width(1200., 500.), INSPECTOR_W);
    assert_eq!(t.inspector_width(1000., 500.), INSPECTOR_NARROW);
    t.inspector_w = Some(480.);
    // The list keeps its room.
    assert_eq!(t.inspector_width(960., 600.), 360.);
    assert_eq!(t.inspector_width(1600., 600.), 480.);
}

#[test]
fn a_reset_keeps_the_windows_places() {
    let mut l = Layout::default();
    l.classic.pane = PaneDock::Hidden;
    l.windows.details.open = true;
    let r = l.reset();
    assert_eq!(r.classic, ClassicLayout::default());
    assert!(r.windows.details.open);
    let bad = read(r#"{"windows": {"stats": {"open": true, "bounds": [0, 0, 10, 10]}}}"#);
    assert!(bad.windows.stats.open);
    assert_eq!(bad.windows.stats.bounds, None);
}
