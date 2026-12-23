//! The command line.

use std::{ffi::OsString, path::PathBuf};

use bolttorrent_setup::{
    Action, Options,
    i18n::Lang,
    selfremove::{RELOCATED, RESULT, WAIT_PID},
};

pub const HELP: &str = "\
bolttorrent-setup: installs BoltTorrent for this Windows user (no administrator rights).

  bolttorrent-setup.exe                 the window: install, update, or repair / change / uninstall
  --install                          install or update (over an older version)
  --repair                           put back the installed files and shortcuts
  --modify                           change the options (the window: repair / change / uninstall)
  --uninstall                        remove BoltTorrent (the list and settings stay)
  --quiet                            no window; progress on the console; the exit code tells:
                                     0 done, 1 failed, 2 bad arguments, 3 BoltTorrent did not close,
                                     4 a newer version is installed, 5 this setup is damaged,
                                     6 disk or folder error, 7 not installed, 8 a file is in use,
                                     9 another setup is at work
  --desktop-shortcut on|off, --autostart on|off, --torrent on|off, --magnet on|off
                                     the options (install, modify); others stay as they are
  --delete-data                      uninstall: move the list and settings to the Recycle Bin too
  --force                            install even over a newer version
  --force-close                      stop a BoltTorrent that does not quit when asked
  --launch                           start BoltTorrent after installing (with --quiet)
  --launch-args <text>               its command line then, e.g. --minimized
  --update                           what BoltTorrent itself runs to update: --install --quiet, with
                                     three minutes for the open BoltTorrent to close; with --launch
                                     it is started again also when the update failed
  --dir <folder>                     another folder for a first install
  --root <folder>                    a sandbox: files, a fake registry and fake shortcuts all
                                     inside this folder; nothing else on the computer is touched
  --verify                           check this setup's files against their checksum and list them
  --lang en|ru|…, --theme dark|light   for this run (the languages: languages/)
  --offscreen --shot <png> --screen <name>
                                     a picture of a screen with sample data, the window off screen:
                                     welcome, options, ask, closing, progress, stop, done,
                                     done-assoc, updated, maintenance, maintenance-update, change,
                                     repair, repaired, uninstall, uninstall-data,
                                     uninstall-progress, removed, removed-data, e1 … e8, e3b, e3c
  --offscreen --film <dir> [--act \"<ms> press <id>; <ms> key <key>\"] [--film-span 0-3000]
              [--slow <x>]           frames of the window while the acts play (with --screen, or
                                     with --root for a real run in a sandbox), then quit
  --list-screens                     the screens --screen knows, with their codes in flows.md
  --help

Start it with Start-Process -Wait to wait for it from a script (it is a windowed program).";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cli {
    pub action: Option<Action>,
    pub quiet: bool,
    pub root: Option<PathBuf>,
    pub dir: Option<PathBuf>,
    pub force: bool,
    pub force_close: bool,
    pub launch: bool,
    pub launch_args: String,
    pub update: bool,
    pub delete_data: bool,
    pub desktop_shortcut: Option<bool>,
    pub autostart: Option<bool>,
    pub torrent: Option<bool>,
    pub magnet: Option<bool>,
    pub lang: Option<Lang>,
    pub dark: Option<bool>,
    pub offscreen: bool,
    pub shot: Option<PathBuf>,
    pub screen: Option<String>,
    pub film: Option<PathBuf>,
    pub act: Option<String>,
    pub film_span: Option<(u64, u64)>,
    pub slow: Option<f32>,
    pub list_screens: bool,
    pub verify: bool,
    pub help: bool,
    pub relocated: bool,
    pub wait_pid: Option<u32>,
    pub result: Option<PathBuf>,
}

impl Cli {
    /// The options asked for on the command line, over `base`.
    pub fn options(&self, base: Options) -> Options {
        Options {
            desktop_shortcut: self.desktop_shortcut.unwrap_or(base.desktop_shortcut),
            autostart: self.autostart.unwrap_or(base.autostart),
            torrent: self.torrent.unwrap_or(base.torrent),
            magnet: self.magnet.unwrap_or(base.magnet),
        }
    }
}

fn on_off(name: &str, v: Option<OsString>) -> Result<bool, String> {
    match v.as_ref().and_then(|v| v.to_str()) {
        Some("on" | "yes" | "1" | "true") => Ok(true),
        Some("off" | "no" | "0" | "false") => Ok(false),
        _ => Err(format!("{name} wants on or off")),
    }
}

/// A folder as it is from everywhere: shortcuts, the registry and the uninstall command keep it.
fn absolute(p: OsString) -> PathBuf {
    std::path::absolute(&p).unwrap_or_else(|_| p.into())
}

pub fn parse(args: &[OsString]) -> Result<Cli, String> {
    let mut c = Cli::default();
    let mut it = args.iter().cloned();
    let action = |c: &mut Cli, a: Action| -> Result<(), String> {
        if c.action.is_some_and(|x| x != a) {
            return Err("one of --install, --repair, --modify, --uninstall".into());
        }
        c.action = Some(a);
        Ok(())
    };
    while let Some(a) = it.next() {
        let s = a.to_string_lossy().to_string();
        // also /quiet, /uninstall: the way other installers spell them
        let key = s.strip_prefix('/').map(|k| format!("--{k}")).unwrap_or(s.clone());
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match key.as_str() {
            "--install" => action(&mut c, Action::Install)?,
            "--repair" => action(&mut c, Action::Repair)?,
            "--modify" => action(&mut c, Action::Modify)?,
            "--uninstall" => action(&mut c, Action::Uninstall)?,
            "--quiet" | "--silent" | "--q" => c.quiet = true,
            "--root" => c.root = Some(absolute(value("--root")?)),
            "--dir" => c.dir = Some(absolute(value("--dir")?)),
            "--force" => c.force = true,
            "--force-close" => c.force_close = true,
            "--launch" => c.launch = true,
            "--launch-args" => c.launch_args = value("--launch-args")?.to_string_lossy().into(),
            "--update" => c.update = true,
            "--delete-data" => c.delete_data = true,
            "--desktop-shortcut" => c.desktop_shortcut = Some(on_off(&key, Some(value(&key)?))?),
            "--autostart" => c.autostart = Some(on_off(&key, Some(value(&key)?))?),
            "--torrent" => c.torrent = Some(on_off(&key, Some(value(&key)?))?),
            "--magnet" => c.magnet = Some(on_off(&key, Some(value(&key)?))?),
            "--lang" => {
                let v = value("--lang")?;
                c.lang = Some(
                    Lang::parse(&v.to_string_lossy()).ok_or("--lang wants en, ru or a language of languages/")?,
                );
            }
            "--theme" => {
                c.dark = Some(match value("--theme")?.to_str() {
                    Some("dark") => true,
                    Some("light") => false,
                    _ => return Err("--theme wants dark or light".into()),
                })
            }
            "--offscreen" => c.offscreen = true,
            "--shot" => c.shot = Some(value("--shot")?.into()),
            "--screen" => c.screen = Some(value("--screen")?.to_string_lossy().into()),
            "--film" => c.film = Some(value("--film")?.into()),
            "--act" => c.act = Some(value("--act")?.to_string_lossy().into()),
            "--film-span" => {
                let v = value("--film-span")?.to_string_lossy().to_string();
                let (a, b) = v.split_once('-').ok_or("--film-span wants <from>-<to> in ms")?;
                c.film_span = Some((
                    a.parse().map_err(|_| "--film-span wants numbers")?,
                    b.parse().map_err(|_| "--film-span wants numbers")?,
                ));
            }
            "--slow" => {
                c.slow = Some(
                    value("--slow")?
                        .to_string_lossy()
                        .parse()
                        .map_err(|_| "--slow wants a number")?,
                )
            }
            "--verify" => c.verify = true,
            "--list-screens" => c.list_screens = true,
            "--help" | "-h" | "--?" => c.help = true,
            k if k == RELOCATED => c.relocated = true,
            k if k == WAIT_PID => {
                c.wait_pid = Some(
                    value(WAIT_PID)?
                        .to_string_lossy()
                        .parse()
                        .map_err(|_| "--wait-pid wants a number")?,
                )
            }
            k if k == RESULT => c.result = Some(value(RESULT)?.into()),
            _ => return Err(format!("unknown argument: {s}")),
        }
    }
    if c.update {
        if c.action.is_some_and(|a| a != Action::Install) {
            return Err("--update installs: it goes with no other action".into());
        }
        c.action = Some(Action::Install);
        c.quiet = true;
    }
    if c.quiet && c.action.is_none() && !c.verify {
        return Err("--quiet needs --install, --repair, --modify or --uninstall".into());
    }
    if c.shot.is_some() && (c.screen.is_none() || !c.offscreen) {
        return Err("--shot needs --offscreen and --screen".into());
    }
    // a film never plays on the real computer: sample data, or a sandbox
    if c.film.is_some() && (!c.offscreen || (c.screen.is_none() && c.root.is_none())) {
        return Err("--film needs --offscreen and --screen or --root".into());
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<Cli, String> {
        parse(&a.iter().map(OsString::from).collect::<Vec<_>>())
    }

    #[test]
    fn actions_and_options() {
        let c = p(&["--install", "--quiet", "--autostart", "on", "--magnet", "off"]).unwrap();
        assert_eq!(c.action, Some(Action::Install));
        assert!(c.quiet);
        let o = c.options(Options::default());
        assert!(o.autostart && !o.magnet && o.torrent && !o.desktop_shortcut);
        assert_eq!(p(&["/uninstall", "/quiet"]).unwrap().action, Some(Action::Uninstall));
        assert!(p(&["--install", "--uninstall"]).is_err());
        assert!(p(&["--quiet"]).is_err(), "quiet needs something to do");
        assert!(p(&["--autostart", "maybe"]).is_err());
        assert!(p(&["--nonsense"]).is_err());
    }

    #[test]
    fn an_update_is_a_quiet_install() {
        let c = p(&["--update", "--launch", "--launch-args", "--minimized --config \"D:\\my sb\\c.toml\""]).unwrap();
        assert!(c.update && c.quiet && c.launch);
        assert_eq!(c.action, Some(Action::Install));
        assert_eq!(c.launch_args, "--minimized --config \"D:\\my sb\\c.toml\"");
        assert!(p(&["--update", "--uninstall"]).is_err());
        assert!(p(&["--launch-args"]).is_err());
    }

    #[test]
    fn folders_are_absolute() {
        let c = p(&["--install", "--quiet", "--dir", "Apps\\BT", "--root", "sandbox"]).unwrap();
        let here = std::env::current_dir().unwrap();
        assert_eq!(c.dir, Some(here.join("Apps\\BT")));
        assert_eq!(c.root, Some(here.join("sandbox")));
    }

    #[test]
    fn internal_and_check_flags() {
        let c = p(&["--uninstall", "--relocated", "--wait-pid", "12", "--result", "C:\\t\\r"]).unwrap();
        assert!(c.relocated);
        assert_eq!(c.wait_pid, Some(12));
        assert_eq!(c.result, Some(PathBuf::from("C:\\t\\r")));
        let c = p(&["--offscreen", "--shot", "a.png", "--screen", "welcome", "--lang", "ru"]).unwrap();
        assert_eq!(c.screen.as_deref(), Some("welcome"));
        assert_eq!(c.lang, Some(Lang::Ru));
        assert!(p(&["--shot", "a.png"]).is_err());
        let c = p(&["--offscreen", "--film", "D:\\f", "--screen", "welcome", "--film-span", "0-2500"]).unwrap();
        assert_eq!(c.film_span, Some((0, 2500)));
        assert!(p(&["--offscreen", "--film", "D:\\f"]).is_err(), "no film of the real computer");
        assert!(p(&["--film", "D:\\f", "--root", "D:\\sb"]).is_err(), "only off screen");
        assert!(p(&["--root", "D:\\sb", "--quiet", "--install"]).unwrap().root.is_some());
    }
}
