use super::*;

fn line(level: LogLevel, target: &str, text: &str) -> LogLine {
    LogLine {
        at_ms: 0,
        level,
        target: target.into(),
        text: text.into(),
    }
}

#[test]
fn level_and_search_filter() {
    let lines = vec![
        line(LogLevel::Error, "core", "Disk full"),
        line(LogLevel::Warn, "tracker_comms", "timed out"),
        line(LogLevel::Info, "core", "started"),
        line(LogLevel::Debug, "core", "tick"),
    ];
    assert_eq!(filter(&lines, 0, "").len(), 1);
    assert_eq!(filter(&lines, 2, "").len(), 3);
    assert_eq!(filter(&lines, 3, "").len(), 4);
    assert_eq!(filter(&lines, 3, "DISK").len(), 1);
    assert_eq!(filter(&lines, 3, "tracker").len(), 1);
    // The search finds a target in any case.
    assert_eq!(filter(&lines, 3, "TRACKER_COMMS").len(), 1);
}

#[test]
fn all_shows_every_level_trace_too() {
    let lines = vec![
        line(LogLevel::Debug, "core", "tick"),
        line(LogLevel::Trace, "core", "bytes"),
    ];
    // «All» (the last level button) shows trace lines as well as debug ones.
    assert_eq!(filter(&lines, SEG_MIN[3], "").len(), 2);
    // «+ info» shows neither.
    assert!(filter(&lines, SEG_MIN[2], "").is_empty());
}
