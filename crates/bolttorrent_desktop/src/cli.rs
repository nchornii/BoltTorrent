//! Command line. The window is meant to be started by double click, so every option is
//! optional; most exist for checks: `--demo` with the React demo's address options as flags
//! (`--mode intake --open details --pick arch --tab 5`), and `--shot` for pictures.

use std::{ffi::OsString, path::PathBuf};

use crate::{
    api::{
        ChartSpan, Kind, ThemePref,
        demo::{DemoAwards, Scenario},
    },
    appearance::Appearance,
    i18n::Lang,
    model::{SettingsSection, StartOptions, ViewMode},
    prefs::Look,
    shell::Task,
};

/// The help as it is on this system.
pub fn help() -> String {
    if cfg!(target_os = "macos") {
        HELP.replace(
            "%APPDATA%\\bolttorrent\\config.toml",
            "~/Library/Application Support/BoltTorrent/config.toml",
        )
        .replace("without focus or taskbar button", "without focus")
        .replace("start minimized, or in the tray when enabled", "start without the window")
    } else if cfg!(target_os = "linux") {
        // Nobody but the desktop itself takes pictures of a window there: tools/linux/desktop.sh.
        let pictures = |line: &&str| !line.trim_start().starts_with("--shot");
        let text: String = HELP.split_inclusive('\n').filter(pictures).collect();
        text.replace("%APPDATA%\\bolttorrent\\config.toml", "~/.local/share/bolttorrent/config.toml")
            .replace(
                "keep the window off screen, without focus or taskbar button",
                "run without showing the window; no desktop is needed",
            )
            .replace(
                "photograph the window frame after frame into <dir>, then exit",
                "play --act and exit after --film-span; no pictures on Linux",
            )
    } else {
        HELP.to_owned()
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    /// Made-up data instead of the engine.
    pub demo: bool,
    /// The window parked off screen: no focus, no taskbar button (automatic checks).
    pub offscreen: bool,
    pub minimized: bool,
    /// The window opens even when Settings say to start minimized (after an update).
    pub shown: bool,
    pub config: Option<PathBuf>,
    pub items: Vec<OsString>,
    pub task: Option<Task>,
    /// What to show at start (`--mode`, `--open`, `--pick`, …).
    pub start: StartOptions,
    /// This run only; Settings saves the choice.
    pub theme: Option<ThemePref>,
    pub lang: Option<Lang>,
    /// This run only; the first-start picker and Settings save the choice.
    pub look: Option<Look>,
    /// `--layout <file.json>` or `default`: the arrangement for this run (pictures).
    pub layout: Option<String>,
    /// This run only: a theme preset (`theme::PRESETS`), with its look and light/dark.
    pub preset: Option<String>,
    /// This run only: the appearance from a .json file or inline JSON.
    pub appearance: Option<Appearance>,
    pub scenario: Scenario,
    /// `--reach none`: nobody has reached Air.
    pub reach_none: bool,
    /// `--update <state>`: how the demo stands with a new version.
    pub update: Option<&'static str>,
    /// `--awards none|one|secrets|all`: how far the demo's awards have come.
    pub awards: Option<DemoAwards>,
    /// Photograph the window into this PNG and exit.
    pub shot: Option<PathBuf>,
    pub shot_delay_ms: u64,
    /// `--film <dir>`: frames while `--act` plays, from `film_span.0` to `.1` ms.
    pub film: Option<PathBuf>,
    pub film_span: (u64, u64),
    pub acts: Vec<(u64, crate::film::Act)>,
    /// `--slow <x>`: the window's animations take `x` times longer.
    pub slow: Option<f32>,
    /// Logical size of the window, "1200x820".
    pub size: Option<(f32, f32)>,
    pub help: bool,
}

pub const HELP: &str = "bolttorrent: BoltTorrent's window on GPUI + GPUI Kit

  bolttorrent [file.torrent | magnet-link]...
  --server [options]         no window: the engine and the Web UI only, until Ctrl+C or
                             --do quit (bolttorrent --server --help lists its options)
  --demo                     open the window on made-up data (the engine is not touched)
  --offscreen                keep the window off screen, without focus or taskbar button
  --minimized                start minimized, or in the tray when enabled
  --shown                    open the window even if it is set to start minimized
  --config <file>            use a custom config.toml (default: %APPDATA%\\bolttorrent\\config.toml)
  --do <task>                add, magnet, create, search, rss, pause-all, resume-all, quit
                             (quit closes the open BoltTorrent; with none open it does nothing)
  --shot <file.png>          photograph the window into a PNG and exit (use with --offscreen)
  --shot-delay-ms <n>        wait this long before the picture (default 1500)
  --film <dir>               photograph the window frame after frame into <dir>, then exit
  --film-span <from>-<to>    when the frames are taken, in ms (default 0-3000)
  --act '<ms> <act>; ...'    what happens meanwhile: open <what>, close, air, intake,
                             stats, update, applications, toast <kind>, move|pull|down|up|click|menu <x>,<y>,
                             key <k>,
                             drag <path|path> <x>,<y>, dragto|drop <x>,<y>, dragout (files)
  --slow <x>                 the window's animations take x times longer
  --size <W>x<H>             window size in logical pixels (default 1200x820)
  --theme system|dark|light  the theme for this run
  --lang en|ru               the language for this run
  --look tablo|classic       the window's look for this run
  --layout <file.json>|default   the panels, columns and tiles for this run (the layout
                             object of window.json); default: the arrangement out of the box
  --preset <key>             a theme preset for this run, with its look and light/dark:
                             night, graphite, midnight, contrast, paper, sand, chalk (Tablo);
                             classic-dark, fjord, oled, classic-contrast, classic-light,
                             frost, parchment (Classic)
  --appearance <file|json>   the appearance for this run: an exported theme .json, or the
                             JSON itself ('single quotes' work), e.g. {'density':'compact'}

  What to show at start (the demo address options of the React window):
  --mode air|intake          the tab
  --open <what>              details | gate | settings | logs | rss | search | create |
                             addpeers | remove | palette | keys | mini | stats | look |
                             stats-window | details-window | links | edit | limits | speeds |
                             speed | events | achievements | sessionstats | plugins | fixes | health | space |
                             month | updates | remote | exportsettings | importsettings |
                             several | share | news | whatsnew | gate-window |
                             several-window | links-window
  --pick <text>              the torrent whose name contains this text
  --tab <1-7>                the details tab: overview, files, peers, trackers, options, journal,
                             http sources
  --view rows|table          the list view
  --section <name>           the Settings section (general, speed, network, access, …)
  --chart 30m|3h|12h|24h|7d|30d      the time the speed charts show
  --brush <a>-<b>            pick the graph from a to b minutes ago
  --q <text>                 the search window's query
  --indexers none            the search window starts without indexers
  --rss rules|test|more      the RSS window opens on its rules, on the first of them, or on
                             Download new episodes, for the first of them
  --rss found|unanswered     the same page for a search result (its source answers or not)
  --src none|<file.torrent>|<link>   the add dialog starts without a file, or on this one
  --folder-name <text>       the add dialog's folder name, typed in (for pictures)
  --folder <path>            the folder the add dialog starts with (for pictures)
  --rename <path>=<name>[|…] names given in the add dialog's file list; =?<name> leaves it in
                             its box, =!<name> as after Enter there (for pictures)
  --bulk <n>                 pick n rows
  --toast countdown|error|info|achievement|all   show these toasts at start (for pictures)
  --stats-period 1d|7d|30d|12m|all   the period Statistics opens on
  --stats-flow all|sent|received     what Statistics tells of
  --stats-hover <col>[,<wd>,<h>]     Statistics as if the pointer were on a column of the chart
                                     (and on a weekday 1-7 and hour of the week's map)
  --scenario normal|lost|empty|starting|firstday|young|noadapter   the demo engine's situation
             troubles        something to mend of every kind (the list «Что починить»)
             unwell          nobody gets into Air, downloads in trouble («Здоровье Эфира»)
             plain           no VPN and no Air: what most people see
             unreached       plain with what Settings can help with: a busy port, nobody gets in
             few             four seeds whose long names differ only at the end
             full            hardly any room on a disk («Free up space»)
             queue           two downloads at a time and five waiting for their turn
             found           a download pointed at a folder with a part of its files
             stops           one torrent stopped by each cause (issue #39)
             slow            one download held back by each cause («Почему медленно?»)
             chosen          chosen files of a download checked, each with another result
  --reach none               nobody has reached Air yet
  --update <state>           how it stands with a new version of BoltTorrent: idle, fresh, checking,
                             found, downloading, ready, installing, updated; plain (ready, no pictures
                             come); offline, failed, refused; portable, package, image,
                             image-stuck, no-right
  --awards none|one|secrets|all   the demo's awards: none earned, the first one, all but the
                             secrets, every one
  --help                     show this help
";

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
    let mut out = Args {
        shot_delay_ms: 1500,
        film_span: (0, 3000),
        ..Args::default()
    };
    let mut it = args.into_iter().skip(1);
    while let Some(a) = it.next() {
        let key = a.to_string_lossy().into_owned();
        let mut value = |what: &str| {
            it.next()
                .map(|v| v.to_string_lossy().into_owned())
                .ok_or_else(|| format!("{key} requires {what}"))
        };
        let bad = |key: &str, ok: &str| format!("{key} accepts {ok}");
        match key.as_str() {
            "--demo" => out.demo = true,
            "--offscreen" => out.offscreen = true,
            "--minimized" => out.minimized = true,
            "--shown" => out.shown = true,
            "--help" | "-h" | "/?" => out.help = true,
            "--config" => out.config = Some(PathBuf::from(value("a file path")?)),
            "--do" => {
                let task = value("a task")?;
                out.task = Some(Task::parse(&task).ok_or_else(|| format!("Unknown task: {task}"))?);
            }
            "--shot" => out.shot = Some(PathBuf::from(value("a .png path")?)),
            "--shot-delay-ms" => {
                out.shot_delay_ms = value("milliseconds")?
                    .parse()
                    .map_err(|_| bad(&key, "a whole number of milliseconds"))?
            }
            "--film" => out.film = Some(PathBuf::from(value("a folder")?)),
            "--film-span" => {
                out.film_span = crate::film::parse_span(&value("<from>-<to>")?)
                    .map_err(|e| format!("{key}: {e}"))?
            }
            "--act" => {
                out.acts =
                    crate::film::parse_acts(&value("acts")?).map_err(|e| format!("{key}: {e}"))?
            }
            "--slow" => {
                out.slow = Some(
                    value("a factor")?
                        .parse::<f32>()
                        .ok()
                        .filter(|x| x.is_finite() && *x >= 0.1 && *x <= 50.)
                        .ok_or_else(|| bad(&key, "a factor from 0.1 to 50"))?,
                )
            }
            "--size" => {
                let v = value("<width>x<height>")?;
                let (w, h) = v
                    .split_once(['x', 'X'])
                    .and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)))
                    .filter(|&(w, h)| w >= 320. && h >= 240.)
                    .ok_or_else(|| bad(&key, "<width>x<height>, e.g. 1200x820"))?;
                out.size = Some((w, h));
            }
            "--theme" => {
                out.theme = Some(
                    ThemePref::parse(&value("system, dark, or light")?)
                        .ok_or_else(|| bad(&key, "system, dark, or light"))?,
                )
            }
            "--lang" => {
                out.lang =
                    Some(Lang::parse(&value("en, ru or a file of languages/")?)
                        .ok_or_else(|| bad(&key, "en, ru or a file of languages/"))?)
            }
            "--look" => {
                out.look = Some(
                    Look::parse(&value("tablo or classic")?)
                        .ok_or_else(|| bad(&key, "tablo or classic"))?,
                )
            }
            "--layout" => out.layout = Some(value("a .json file or default")?),
            "--preset" => {
                let v = value("a preset")?;
                if crate::theme::preset(&v).is_none() {
                    let all: Vec<&str> = crate::theme::PRESETS.iter().map(|p| p.key).collect();
                    return Err(bad(&key, &all.join(", ")));
                }
                out.preset = Some(v);
            }
            "--appearance" => {
                out.appearance = Some(Appearance::from_arg(&value("a .json file or JSON")?)?)
            }
            "--scenario" => {
                out.scenario = Scenario::parse(&value("a scenario")?).ok_or_else(|| {
                    bad(
                        &key,
                        "normal, lost, empty, starting, firstday, young, noadapter, troubles, unwell, plain, unreached, few, queue, miles, full, loading, checks, found, waking, chosen or trackers",
                    )
                })?
            }
            "--reach" => {
                let v = value("none")?;
                out.reach_none = match v.as_str() {
                    "none" => true,
                    "some" => false,
                    _ => return Err(bad(&key, "none or some")),
                };
            }
            "--update" => {
                use crate::api::demo::UPDATE_STATES;
                let v = value("a state")?;
                let known = UPDATE_STATES.iter().find(|s| **s == v);
                out.update = Some(*known.ok_or_else(|| bad(&key, &UPDATE_STATES.join(", ")))?);
            }
            "--awards" => {
                let what = "none, one, secrets or all";
                out.awards = Some(DemoAwards::parse(&value(what)?).ok_or_else(|| bad(&key, what))?);
            }
            "--mode" => {
                out.start.mode = Some(
                    Kind::parse(&value("air or intake")?)
                        .ok_or_else(|| bad(&key, "air or intake"))?,
                )
            }
            "--open" => {
                const OPEN: [&str; 46] = [
                    // What a newer version brings (`--update`), and what this one did.
                    "news",
                    "whatsnew",
                    // «Поделиться ссылкой» with a folder chosen (`--folder`).
                    "share",
                    // The add dialog with several torrents at once.
                    "several",
                    // The picture of «Итоги месяца», for the last month that is over.
                    "month",
                    // «Освободить место».
                    "space",
                    // The question of "Use existing folder…" (issue #14), as for the torrent
                    // picked and a folder under D:\Video.
                    "usefolder",
                    // Settings → General → «Обновления».
                    "updates",
                    // The list «Что починить» (round 14).
                    "fixes",
                    // The lock, the question before quitting, the log's Peers page.
                    "lock",
                    "confirm",
                    "logpeers",
                    "details",
                    "gate",
                    "settings",
                    "logs",
                    "rss",
                    "search",
                    "create",
                    "player",
                    "addpeers",
                    // «Заменить адрес трекера» for the torrent picked (issue #28).
                    "replacetrackers",
                    // The settings into a file and out of one (issue #37; `--src`: the file).
                    "exportsettings",
                    "importsettings",
                    "remove",
                    "palette",
                    // The shortcuts that work now (F1).
                    "keys",
                    "mini",
                    "stats",
                    "look",
                    "stats-window",
                    "details-window",
                    // The add dialog in a window of its own (issue #58).
                    "gate-window",
                    "several-window",
                    "links-window",
                    "links",
                    "edit",
                    // The same dialog with its limits unfolded.
                    "limits",
                    // The speeds of the menus, and one that is typed once (issue #60).
                    "speeds",
                    "speed",
                    "events",
                    "achievements",
                    "sessionstats",
                    "plugins",
                    "health",
                    // The remote qBittorrent (issue #16).
                    "remote",
                ];
                let v = value("what to open")?;
                if !OPEN.contains(&v.as_str()) {
                    return Err(bad(&key, &OPEN.join(", ")));
                }
                out.start.open = Some(v);
            }
            "--pick" => out.start.pick = Some(value("a part of a name")?),
            "--tab" => {
                let n: usize = value("1 to 7")?.parse().map_err(|_| bad(&key, "1 to 7"))?;
                if !(1..=7).contains(&n) {
                    return Err(bad(&key, "1 to 7"));
                }
                out.start.tab = Some(n);
            }
            "--view" => {
                out.start.view = Some(match value("rows or table")?.as_str() {
                    "rows" => ViewMode::Rows,
                    "table" => ViewMode::Table,
                    _ => return Err(bad(&key, "rows or table")),
                })
            }
            "--section" => {
                let v = value("a Settings section")?;
                out.start.section = Some(SettingsSection::parse(&v).ok_or_else(|| {
                    let all: Vec<&str> = SettingsSection::ALL.iter().map(|s| s.key()).collect();
                    bad(&key, &all.join(", "))
                })?);
            }
            "--chart" => {
                let what = "30m, 3h, 12h, 24h, 7d, or 30d";
                out.start.chart =
                    Some(ChartSpan::parse(&value(what)?).ok_or_else(|| bad(&key, what))?);
            }
            "--brush" => {
                let v = value("<a>-<b>")?;
                let ab = v
                    .split_once('-')
                    .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
                    .ok_or_else(|| bad(&key, "<a>-<b> in minutes ago, e.g. 10-6"))?;
                out.start.brush = Some(ab);
            }
            "--q" => out.start.q = Some(value("a query")?),
            "--src" => {
                let v = value("none or a .torrent file")?;
                if v == "none" {
                    out.start.src_none = true;
                } else {
                    out.start.src = Some(v);
                }
            }
            "--folder-name" => out.start.folder_name = Some(value("a folder name")?),
            "--folder" => out.start.folder = Some(value("a folder")?),
            "--rename" => out.start.rename = Some(value("path=name|path=name")?),
            "--bulk" => {
                out.start.bulk = value("a number")?
                    .parse()
                    .map_err(|_| bad(&key, "a number"))?
            }
            "--rss" => {
                let v = value("rules, test, more, found or unanswered")?;
                if !["rules", "test", "more", "found", "unanswered"].contains(&v.as_str()) {
                    return Err(bad(&key, "rules, test, more, found or unanswered"));
                }
                out.start.rss = Some(v);
            }
            "--indexers" => {
                if value("none")? != "none" {
                    return Err(bad(&key, "none"));
                }
                out.start.indexers_none = true;
            }
            "--toast" => {
                const TOASTS: [&str; 7] =
                    ["countdown", "error", "info", "achievement", "rank", "parts", "all"];
                let v = value("countdown, error, info, achievement, rank, parts, or all")?;
                if !TOASTS.contains(&v.as_str()) {
                    return Err(bad(&key, "countdown, error, info, achievement, rank, parts, or all"));
                }
                out.start.toast = Some(v);
            }
            "--stats-period" => {
                let v = value("1d, 7d, 30d, 12m, or all")?;
                if !["1d", "7d", "30d", "12m", "all"].contains(&v.as_str()) {
                    return Err(bad(&key, "1d, 7d, 30d, 12m, or all"));
                }
                out.start.stats_period = Some(v);
            }
            "--stats-flow" => {
                let v = value("all, sent, or received")?;
                match crate::prefs::Flow::parse(&v) {
                    Some(flow) => out.start.stats_flow = Some(flow),
                    None => return Err(bad(&key, "all, sent, or received")),
                }
            }
            "--stats-hover" => {
                let what = "<column> or <column>,<weekday 1-7>,<hour 0-23>";
                let v = value(what)?;
                let n: Vec<Option<usize>> = v.split(',').map(|n| n.parse().ok()).collect();
                let ok = match n[..] {
                    [Some(_)] => true,
                    [Some(_), Some(wd), Some(h)] => (1..=7).contains(&wd) && h < 24,
                    _ => false,
                };
                if !ok {
                    return Err(bad(&key, what));
                }
                out.start.stats_hover = Some(v);
            }
            "--settings-show" => {
                let what = "changed, tall, help:<row id>, jump:<row id> or cat:<category>";
                let v = value(what)?;
                let known = matches!(v.as_str(), "changed" | "tall");
                let prefixed = ["help:", "jump:", "cat:"].iter().any(|p| v.starts_with(p));
                if !(known || prefixed) {
                    return Err(bad(&key, what));
                }
                out.start.settings_show = Some(v);
            }
            "--" => {
                out.items.extend(it);
                break;
            }
            other if other.starts_with('-') => return Err(format!("Unknown option: {other}")),
            _ => out.items.push(a),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Args, String> {
        parse(
            std::iter::once("bolttorrent")
                .chain(args.iter().copied())
                .map(Into::into),
        )
    }

    #[test]
    fn parses_the_demo_address_as_flags() {
        let a = p(&[
            "--demo",
            "--offscreen",
            "--shot",
            "x.png",
            "--mode",
            "intake",
            "--open",
            "details",
            "--pick",
            "arch",
            "--tab",
            "5",
            "--lang",
            "ru",
            "--theme",
            "light",
            "--size",
            "1200x820",
            "--brush",
            "12-7",
            "--scenario",
            "lost",
            "--reach",
            "none",
        ])
        .unwrap();
        assert!(a.demo && a.offscreen && a.reach_none);
        assert_eq!(a.shot, Some(PathBuf::from("x.png")));
        assert_eq!(a.shot_delay_ms, 1500);
        assert_eq!(a.start.mode, Some(Kind::Intake));
        assert_eq!(a.start.open.as_deref(), Some("details"));
        assert_eq!(a.start.tab, Some(5));
        assert_eq!(a.start.brush, Some((12, 7)));
        assert_eq!(a.lang, Some(Lang::Ru));
        assert_eq!(a.theme, Some(ThemePref::Light));
        assert_eq!(a.size, Some((1200., 820.)));
        assert_eq!(a.scenario, Scenario::Lost);
    }

    #[test]
    fn rejects_what_it_does_not_know() {
        assert_eq!(
            p(&["--do", "pause-all"]).unwrap().task,
            Some(Task::PauseAll)
        );
        assert_eq!(p(&["--do", "quit"]).unwrap().task, Some(Task::Quit));
        let a = p(&["--shown", "--config", "D:\\my seeds\\config.toml"]).unwrap();
        assert!(a.shown && !a.minimized && a.config.is_some(), "how the installer starts it");
        assert!(p(&["--do", "unknown"]).is_err());
        assert!(p(&["--nope"]).is_err());
        assert!(p(&["--tab", "9"]).is_err());
        assert!(p(&["--mode"]).is_err());
        assert!(p(&["--size", "big"]).is_err());
        assert!(p(&["--open", "player"]).is_ok());
        assert_eq!(
            p(&["--open", "mini"]).unwrap().start.open.as_deref(),
            Some("mini")
        );
        assert_eq!(
            p(&["--open", "stats"]).unwrap().start.open.as_deref(),
            Some("stats")
        );
        assert_eq!(
            p(&["--open", "look"]).unwrap().start.open.as_deref(),
            Some("look")
        );
        assert_eq!(
            p(&["--open", "achievements"])
                .unwrap()
                .start
                .open
                .as_deref(),
            Some("achievements")
        );
        assert!(p(&["--open", "awards"]).is_err());
        assert!(p(&["--open", "picker"]).is_err());
        for what in ["links", "edit", "events"] {
            assert_eq!(
                p(&["--open", what]).unwrap().start.open.as_deref(),
                Some(what)
            );
        }
        assert_eq!(
            p(&["--section", "network"]).unwrap().start.section,
            Some(SettingsSection::Network)
        );
        assert_eq!(
            p(&["--toast", "all"]).unwrap().start.toast.as_deref(),
            Some("all")
        );
        assert_eq!(
            p(&["--toast", "achievement"])
                .unwrap()
                .start
                .toast
                .as_deref(),
            Some("achievement")
        );
        assert!(p(&["--toast", "loud"]).is_err());
        assert_eq!(p(&["--awards", "secrets"]).unwrap().awards, Some(DemoAwards::Secrets));
        assert!(p(&["--awards", "most"]).is_err());
        assert_eq!(
            p(&["--rss", "rules"]).unwrap().start.rss.as_deref(),
            Some("rules")
        );
        assert!(p(&["--rss", "feeds"]).is_err());
        assert!(p(&["--indexers", "none"]).unwrap().start.indexers_none);
        assert_eq!(p(&["--look", "classic"]).unwrap().look, Some(Look::Classic));
        assert!(p(&["--look", "grid"]).is_err());
        assert_eq!(
            p(&["--layout", "default"]).unwrap().layout.as_deref(),
            Some("default")
        );
        assert!(p(&["--layout"]).is_err());
        assert_eq!(p(&["--chart", "7d"]).unwrap().start.chart, Some(ChartSpan::Week));
        assert!(p(&["--chart", "1y"]).is_err());
        assert_eq!(
            p(&["--open", "details-window"])
                .unwrap()
                .start
                .open
                .as_deref(),
            Some("details-window")
        );
        assert!(p(&["--indexers", "all"]).is_err());
        assert_eq!(
            p(&["--stats-period", "12m"])
                .unwrap()
                .start
                .stats_period
                .as_deref(),
            Some("12m")
        );
        assert!(p(&["--stats-period", "week"]).is_err());
        assert_eq!(
            p(&["--stats-flow", "sent"]).unwrap().start.stats_flow,
            Some(crate::prefs::Flow::Up)
        );
        assert!(p(&["--stats-flow", "up"]).is_err());
        assert_eq!(
            p(&["--stats-hover", "25,6,21"])
                .unwrap()
                .start
                .stats_hover
                .as_deref(),
            Some("25,6,21")
        );
        assert!(p(&["--stats-hover", "3"]).is_ok());
        assert!(p(&["--stats-hover", "3,8,1"]).is_err());
        assert!(p(&["--stats-hover", "3,1"]).is_err());
        assert_eq!(
            p(&["--scenario", "firstday"]).unwrap().scenario,
            Scenario::FirstDay
        );
    }

    #[test]
    fn takes_a_preset_and_an_appearance_for_the_run() {
        assert_eq!(
            p(&["--preset", "fjord"]).unwrap().preset.as_deref(),
            Some("fjord")
        );
        assert!(p(&["--preset", "solarized"]).is_err());
        let a = p(&["--appearance", "{'text_size':110}"])
            .unwrap()
            .appearance
            .unwrap();
        assert_eq!(a.text_size, 110);
        assert!(p(&["--appearance", "Z:\\no\\such.json"]).is_err());
    }
}
