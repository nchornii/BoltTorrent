//! What the desktop knows of BoltTorrent, in the files freedesktop.org agreed on: start at sign-in
//! (`~/.config/autostart`), the entry in the menu of programs (`~/.local/share/applications`), and
//! which program opens `.torrent` files and `magnet:` links (`mimeapps.list`). They name the
//! program by its path, which for an AppImage is wherever the user put it (`follow`).

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context as _, ensure};
use bolttorrent_core::store::write_atomic;

use super::APP;
use crate::Assoc;

const TORRENT: &str = "application/x-bittorrent";
const MAGNET: &str = "x-scheme-handler/magnet";
const ENTRY: &str = "[Desktop Entry]";
const DEFAULTS: &str = "[Default Applications]";
/// In the files BoltTorrent wrote itself: only those are changed and taken away again.
const OURS: &str = "X-BoltTorrent-Own=true";
const ICON: &str = "icons/hicolor/256x256/apps/bolttorrent.png";

/// The folders of the user and of the system, in the order they are asked.
struct Places {
    config: PathBuf,
    data: PathBuf,
    system_config: Vec<PathBuf>,
    system_data: Vec<PathBuf>,
    /// The desktop's names, "ubuntu:GNOME" as ["ubuntu", "gnome"]: each may have a list of its own.
    desktops: Vec<String>,
}

impl Places {
    fn of_user() -> anyhow::Result<Self> {
        let home = std::env::home_dir().context("There is no home folder")?;
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let one = |name: &str, usual: &str| {
            var(name).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(usual))
        };
        let many = |name: &str, usual: &str| {
            std::env::split_paths(&var(name).unwrap_or_else(|| usual.into())).collect()
        };
        Ok(Self {
            config: one("XDG_CONFIG_HOME", ".config"),
            data: one("XDG_DATA_HOME", ".local/share"),
            system_config: many("XDG_CONFIG_DIRS", "/etc/xdg"),
            system_data: many("XDG_DATA_DIRS", "/usr/local/share:/usr/share"),
            desktops: var("XDG_CURRENT_DESKTOP")
                .map(|d| d.to_string_lossy().to_lowercase().split(':').map(str::to_owned).collect())
                .unwrap_or_default(),
        })
    }

    fn autostart_file(&self) -> PathBuf {
        self.config.join("autostart").join(format!("{APP}.desktop"))
    }

    fn entry_file(&self) -> PathBuf {
        self.data.join("applications").join(format!("{APP}.desktop"))
    }

    /// The `.desktop` file with this id: the user's own wins over the system's.
    fn entry(&self, id: &str) -> Option<PathBuf> {
        std::iter::once(&self.data)
            .chain(&self.system_data)
            .map(|dir| dir.join("applications").join(id))
            .find(|file| file.is_file())
    }

    /// The lists of what opens what: the first that names a program which is there decides.
    fn lists(&self) -> Vec<PathBuf> {
        let lists = |dir: &Path| {
            let names = self.desktops.iter().map(|d| format!("{d}-mimeapps.list"));
            names.chain(["mimeapps.list".to_owned()]).map(|n| dir.join(n)).collect::<Vec<_>>()
        };
        let apps = |dir: &PathBuf| dir.join("applications");
        let dirs = std::iter::once(self.config.clone())
            .chain(self.system_config.iter().cloned())
            .chain(std::iter::once(&self.data).chain(&self.system_data).map(apps));
        dirs.flat_map(|dir| lists(&dir)).collect()
    }

    /// The id of the program that opens this kind of thing now.
    fn opens(&self, mime: &str) -> Option<String> {
        self.lists().iter().find_map(|list| {
            let text = read(list);
            let ids = value(&text, DEFAULTS, mime)?;
            ids.split(';').map(str::trim).find(|id| !id.is_empty() && self.entry(id).is_some()).map(str::to_owned)
        })
    }

    fn associations(&self) -> Assoc {
        let ours = |mime| self.opens(mime).is_some_and(|id| id == format!("{APP}.desktop"));
        Assoc { torrent: ours(TORRENT), magnet: ours(MAGNET) }
    }

    /// Makes `id` the one that opens this kind, or leaves it to the system (None). The user's
    /// list for one desktop is changed too when it says something about it: it is asked first.
    fn set_opens(&self, mime: &str, id: Option<&str>) -> anyhow::Result<()> {
        let main = self.config.join("mimeapps.list");
        for list in self.lists().iter().filter(|l| l.starts_with(&self.config)) {
            let text = read(list);
            if *list == main || value(&text, DEFAULTS, mime).is_some() {
                write(list, &with_value(&text, DEFAULTS, mime, id))?;
            }
        }
        Ok(())
    }

    /// Whether a file somebody else brought starts this program: then none of ours is needed. A
    /// package's is the system's; the archive's `install.sh` puts its own where ours would be, and
    /// taken for ours it was deleted with "off", and BoltTorrent was gone from the menu.
    fn installed(&self, program: &Path) -> bool {
        let Some(file) = self.entry(&format!("{APP}.desktop")).filter(|f| !is_ours(f)) else {
            return false;
        };
        let text = read(&file);
        let Some(exe) = value(&text, ENTRY, "Exec").and_then(first_of) else {
            return false;
        };
        let real = |p: &Path| p.canonicalize().ok();
        let on_path = || {
            let path = std::env::var_os("PATH").unwrap_or_default();
            std::env::split_paths(&path).map(|dir| dir.join(&exe)).find(|p| p.is_file())
        };
        let exe = if exe.starts_with('/') { Some(PathBuf::from(&exe)) } else { on_path() };
        exe.and_then(|e| real(&e)).is_some_and(|e| real(program) == Some(e))
    }

    /// Writes the menu's entry, naming only the kinds that are wanted: what it names may be
    /// opened by it when nothing else can.
    fn write_entry(&self, program: &Path, kinds: Assoc) -> anyhow::Result<()> {
        let icon = self.data.join(ICON);
        if fs::read(&icon).map_or(true, |b| b != crate::ICON_PNG) {
            fs::create_dir_all(icon.parent().context("no folder")?)?;
            fs::write(&icon, crate::ICON_PNG)
                .with_context(|| format!("Could not write {}", icon.display()))?;
        }
        let mimes = [(kinds.torrent, TORRENT), (kinds.magnet, MAGNET)];
        let mimes: String =
            mimes.iter().filter(|(on, _)| *on).map(|(_, mime)| format!("{mime};")).collect();
        let text = format!(
            "{ENTRY}\nType=Application\nName=BoltTorrent\n\
             GenericName=BitTorrent client\nGenericName[ru]=Торрент-клиент\n\
             Exec={} %U\nTryExec={}\nIcon={APP}\nTerminal=false\n\
             Categories=Network;FileTransfer;P2P;\nMimeType={mimes}\nStartupWMClass={APP}\n{OURS}\n",
            quoted(program)?,
            plain(program)?,
        );
        let file = self.entry_file();
        if read(&file) != text {
            write(&file, &text)?;
            self.tell();
        }
        Ok(())
    }

    /// Takes away the entry and the icon BoltTorrent made.
    fn remove_entry(&self) -> anyhow::Result<()> {
        let file = self.entry_file();
        if is_ours(&file) {
            fs::remove_file(&file).with_context(|| format!("Could not remove {}", file.display()))?;
            let _ = fs::remove_file(self.data.join(ICON));
            self.tell();
        }
        Ok(())
    }

    /// Desktops look at the folder themselves; the cache of kinds is made by this tool, if it is
    /// there.
    fn tell(&self) {
        if cfg!(test) {
            return;
        }
        let mut cmd = Command::new("update-desktop-database");
        cmd.arg("-q").arg(self.data.join("applications"));
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let _ = super::start(cmd);
    }

    fn autostart(&self) -> bool {
        let text = read(&self.autostart_file());
        let says = |key, what: &str| {
            value(&text, ENTRY, key).is_some_and(|v| v.trim().eq_ignore_ascii_case(what))
        };
        // Switched off in the desktop's own settings: the file stays and says so.
        value(&text, ENTRY, "Exec").is_some()
            && !says("Hidden", "true")
            && !says("X-GNOME-Autostart-enabled", "false")
    }

    fn set_autostart(&self, on: Option<&Path>) -> anyhow::Result<()> {
        let file = self.autostart_file();
        let Some(program) = on else {
            return match fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => {
                    Err(e).with_context(|| format!("Could not remove {}", file.display()))
                }
                _ => Ok(()),
            };
        };
        let text = format!(
            "{ENTRY}\nType=Application\nName=BoltTorrent\nExec={} --minimized\nTryExec={}\n\
             Icon={APP}\nTerminal=false\nStartupNotify=false\nX-GNOME-Autostart-enabled=true\n{OURS}\n",
            quoted(program)?,
            plain(program)?,
        );
        write(&file, &text)
    }

    fn set_associations(&self, data_dir: &Path, program: &Path, want: Assoc) -> anyhow::Result<()> {
        let kept = data_dir.join("handlers-before.json");
        let mut before: Before =
            fs::read(&kept).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let has = self.associations();
        if (want.torrent || want.magnet) && !self.installed(program) {
            self.write_entry(program, want)?;
        }
        let own = format!("{APP}.desktop");
        for (mime, want, has, before) in [
            (TORRENT, want.torrent, has.torrent, &mut before.torrent),
            (MAGNET, want.magnet, has.magnet, &mut before.magnet),
        ] {
            match (want, has) {
                (true, false) => {
                    *before = self.opens(mime);
                    self.set_opens(mime, Some(&own))?;
                }
                // The one that opened them before does it again, if it is still there.
                (false, true) => {
                    let other = before.take().filter(|id| self.entry(id).is_some());
                    self.set_opens(mime, other.as_deref())?;
                }
                _ => {}
            }
        }
        if !want.torrent && !want.magnet {
            self.remove_entry()?;
        }
        let _ = fs::write(&kept, serde_json::to_vec_pretty(&before)?);
        ensure!(self.associations() == want, "the desktop's list still names another program");
        Ok(())
    }

    /// Files that name a program which has moved name this one from now on. So do those that name
    /// another AppImage: a new version is a file of another name, and the old one may still be
    /// there.
    fn follow(&self, program: &Path) -> anyhow::Result<()> {
        let is_image = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("AppImage"));
        let moved = |file: &Path| {
            let text = read(file);
            is_ours(file)
                && value(&text, ENTRY, "Exec").and_then(first_of).map(PathBuf::from).is_some_and(
                    |named| {
                        named != program
                            && (!named.exists() || is_image(&named) && is_image(program))
                    },
                )
        };
        if moved(&self.autostart_file()) && self.autostart() {
            self.set_autostart(Some(program))?;
        }
        if moved(&self.entry_file()) {
            self.write_entry(program, self.associations())?;
        }
        Ok(())
    }
}

/// The programs that opened them before BoltTorrent did: «off» hands them back.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Before {
    torrent: Option<String>,
    magnet: Option<String>,
}

fn read(file: &Path) -> String {
    fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn write(file: &Path, text: &str) -> anyhow::Result<()> {
    // A list somebody keeps with his dotfiles is a link: the file it leads to is written.
    let file = file.canonicalize().unwrap_or_else(|_| file.to_owned());
    let write = || {
        fs::create_dir_all(file.parent().context("no folder")?)?;
        write_atomic(&file, text.as_bytes())
    };
    write().with_context(|| format!("Could not write {}", file.display()))
}

fn is_ours(file: &Path) -> bool {
    read(file).lines().any(|l| l.trim() == OURS)
}

/// The value of a key in a group.
fn value<'a>(text: &'a str, group: &str, key: &str) -> Option<&'a str> {
    let mut here = false;
    text.lines().map(str::trim).find_map(|line| {
        if line.starts_with('[') {
            here = line == group;
            return None;
        }
        let (name, value) = line.split_once('=').filter(|_| here)?;
        (name.trim() == key).then(|| value.trim())
    })
}

/// The text with the key set in the group, or without it. All the rest stays as it is.
fn with_value(text: &str, group: &str, key: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = value.map(|v| format!("{key}={v}"));
    let is_key = |l: &str| l.split_once('=').is_some_and(|(name, _)| name.trim() == key);
    match lines.iter().position(|l| l.trim() == group) {
        Some(start) => {
            let end = lines[start + 1..]
                .iter()
                .position(|l| l.trim_start().starts_with('['))
                .map_or(lines.len(), |n| start + 1 + n);
            let old = (start + 1..end).find(|&i| is_key(&lines[i]));
            lines = lines
                .into_iter()
                .enumerate()
                .filter(|(i, l)| !(*i > start && *i < end && is_key(l)))
                .map(|(_, l)| l)
                .collect();
            if let Some(line) = line {
                lines.insert(old.unwrap_or(start + 1), line);
            }
        }
        None => {
            if let Some(line) = line {
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.extend([group.to_owned(), line]);
            }
        }
    }
    lines.iter().map(|l| format!("{l}\n")).collect()
}

fn text_of(program: &Path) -> anyhow::Result<&str> {
    let text = program.to_str().filter(|t| !t.contains(char::is_control));
    text.with_context(|| {
        format!("the name of the folder BoltTorrent is in cannot be written there: {}", program.display())
    })
}

/// A path as a value: a backslash is written twice.
fn plain(program: &Path) -> anyhow::Result<String> {
    Ok(text_of(program)?.replace('\\', "\\\\"))
}

/// The program in a command line (`Exec`); `%` begins a parameter. In quotes only where it must
/// be, with what means something in them escaped, and that once more as in any value: `xdg-mime`,
/// which `xdg-open` asks outside GNOME and KDE, takes the quotes for a part of the name and leaves
/// the program out.
fn quoted(program: &Path) -> anyhow::Result<String> {
    let text = text_of(program)?;
    if text.chars().all(|c| c.is_alphanumeric() || "/._-+@:,=%".contains(c)) {
        return Ok(text.replace('%', "%%"));
    }
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str(r"\\\\"),
            '"' | '`' | '$' => out.extend(["\\\\", c.encode_utf8(&mut [0; 4])]),
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    Ok(out)
}

/// The program of a command line, as `quoted` writes it or a bare one.
fn first_of(exec: &str) -> Option<String> {
    let exec = exec.replace("\\\\", "\\");
    let Some(rest) = exec.strip_prefix('"') else {
        return exec.split_whitespace().next().map(|p| p.replace("%%", "%"));
    };
    let (mut out, mut chars) = (String::new(), rest.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => out.push(chars.next()?),
            '%' if chars.peek() == Some(&'%') => out.extend(chars.next()),
            c => out.push(c),
        }
    }
    None
}

// ---- for the rest of the program ----------------------------------------------------------------

/// Whether the desktop starts BoltTorrent when the user signs in.
pub fn autostart() -> bool {
    Places::of_user().is_ok_and(|p| p.autostart())
}

pub fn set_autostart(on: bool) -> anyhow::Result<()> {
    let program = super::program()?;
    Places::of_user()?.set_autostart(on.then_some(&*program))
}

/// Whether `.torrent` files and `magnet:` links open in BoltTorrent now.
pub fn associations() -> Assoc {
    Places::of_user().map(|p| p.associations()).unwrap_or_default()
}

pub fn set_associations(data_dir: &Path, want: Assoc) -> anyhow::Result<()> {
    Places::of_user()?.set_associations(data_dir, &super::program()?, want)
}

/// At every start: the program may be somewhere else than when these files were written.
pub fn follow() -> anyhow::Result<()> {
    Places::of_user()?.follow(&super::program()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(dir: &Path) -> Places {
        Places {
            config: dir.join("config"),
            data: dir.join("data"),
            system_config: vec![dir.join("etc")],
            system_data: vec![dir.join("usr")],
            desktops: vec!["kde".into()],
        }
    }

    fn put(file: PathBuf, text: &str) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    const BOTH: Assoc = Assoc { torrent: true, magnet: true };

    #[test]
    fn a_list_keeps_all_that_is_not_ours() {
        let text = "# mine\n[Added Associations]\nvideo/mp4=vlc.desktop;\n\n[Default Applications]\nvideo/mp4=vlc.desktop\nx/y = a.desktop;b.desktop;\n\n[Other]\nx/y=no\n";
        assert_eq!(value(text, DEFAULTS, "x/y"), Some("a.desktop;b.desktop;"));
        assert_eq!(value(text, DEFAULTS, "a/b"), None);
        let new = with_value(text, DEFAULTS, "x/y", Some("c.desktop"));
        assert_eq!(new, text.replace("x/y = a.desktop;b.desktop;", "x/y=c.desktop"));
        let new = with_value(text, DEFAULTS, "a/b", Some("c.desktop"));
        assert_eq!(new, text.replace("tions]\nvideo/mp4=vlc.desktop\n", "tions]\na/b=c.desktop\nvideo/mp4=vlc.desktop\n"));
        assert_eq!(with_value(&new, DEFAULTS, "a/b", None), text);
        assert_eq!(with_value("", DEFAULTS, "a/b", Some("c")), format!("{DEFAULTS}\na/b=c\n"));
        assert_eq!(with_value("", DEFAULTS, "a/b", None), "");
        assert_eq!(with_value("[X]\na=b", DEFAULTS, "a/b", Some("c")), format!("[X]\na=b\n\n{DEFAULTS}\na/b=c\n"));
    }

    #[test]
    fn a_program_is_named_so_that_any_folder_works() {
        for name in ["/opt/bolt", "/opt/100%/bolt", "/home/ann/My Apps/Bolt 100%.AppImage", "/a/$x`y\"z\\w/b", "/дом/Болт"] {
            let exec = format!("{} %U", quoted(Path::new(name)).unwrap());
            assert_eq!(first_of(&exec).as_deref(), Some(name), "{exec}");
        }
        assert_eq!(quoted(Path::new("/a b/100%$")).unwrap(), "\"/a b/100%%\\\\$\"");
        // `xdg-mime` knows no quotes.
        assert_eq!(quoted(Path::new("/home/ann/Bolt_2.8-x86_64.AppImage")).unwrap(), "/home/ann/Bolt_2.8-x86_64.AppImage");
        assert_eq!(first_of("bolttorrent %U").as_deref(), Some("bolttorrent"));
        assert!(quoted(Path::new("/a\nExec=x")).is_err());
    }

    #[test]
    fn the_other_program_gets_them_back() {
        let dir = tempfile::tempdir().unwrap();
        let p = places(dir.path());
        let program = dir.path().join("BoltTorrent.AppImage");
        fs::write(&program, b"").unwrap();
        put(dir.path().join("usr/applications/other.desktop"), "[Desktop Entry]\nExec=other\n");
        let list = dir.path().join("config/mimeapps.list");
        // The first of the two is gone from the computer.
        put(list.clone(), &format!("{DEFAULTS}\n{TORRENT}=gone.desktop;other.desktop;\nvideo/mp4=vlc.desktop\n"));
        // KDE's own list is asked first.
        let kde = dir.path().join("config/kde-mimeapps.list");
        put(kde.clone(), &format!("{DEFAULTS}\n{MAGNET}=other.desktop\n"));
        assert_eq!(p.opens(TORRENT).as_deref(), Some("other.desktop"));
        assert_eq!(p.associations(), Assoc::default());

        p.set_associations(dir.path(), &program, BOTH).unwrap();
        assert_eq!(p.associations(), BOTH);
        let entry = read(&p.entry_file());
        assert_eq!(value(&entry, ENTRY, "Exec").and_then(first_of).unwrap(), program.to_str().unwrap());
        assert_eq!(value(&entry, ENTRY, "MimeType"), Some("application/x-bittorrent;x-scheme-handler/magnet;"));
        assert_eq!(fs::read(p.data.join(ICON)).unwrap(), crate::ICON_PNG);
        assert!(read(&list).contains("video/mp4=vlc.desktop"));

        let only = Assoc { torrent: false, magnet: true };
        p.set_associations(dir.path(), &program, only).unwrap();
        assert_eq!((p.associations(), p.opens(TORRENT).as_deref()), (only, Some("other.desktop")));
        assert_eq!(value(&read(&p.entry_file()), ENTRY, "MimeType"), Some("x-scheme-handler/magnet;"));

        p.set_associations(dir.path(), &program, Assoc::default()).unwrap();
        assert_eq!(p.opens(MAGNET).as_deref(), Some("other.desktop"));
        assert!(!p.entry_file().exists() && !p.data.join(ICON).exists());
        assert!(read(&list).contains("video/mp4=vlc.desktop"));
    }

    #[test]
    fn a_package_brings_its_own_entry() {
        let dir = tempfile::tempdir().unwrap();
        let p = places(dir.path());
        let program = dir.path().join("usr/bin/bolttorrent");
        put(program.clone(), "");
        let entry = format!("{ENTRY}\nExec={} %U\n", program.display());
        put(dir.path().join("usr/applications/bolttorrent.desktop"), &entry);
        p.set_associations(dir.path(), &program, BOTH).unwrap();
        assert_eq!(p.associations(), BOTH);
        assert!(!p.entry_file().exists(), "the system's own is enough");
        p.set_associations(dir.path(), &program, Assoc::default()).unwrap();
        assert_eq!(p.associations(), Assoc::default());
        // An AppImage beside the package has an entry of its own.
        let image = dir.path().join("Bolt.AppImage");
        fs::write(&image, b"").unwrap();
        p.set_associations(dir.path(), &image, BOTH).unwrap();
        assert!(p.entry_file().exists());
    }

    /// What `install.sh` of the archive put into the menu stays there, with its icon.
    #[test]
    fn the_archive_keeps_its_place_in_the_menu() {
        let dir = tempfile::tempdir().unwrap();
        let p = places(dir.path());
        let program = dir.path().join("bin/bolttorrent");
        put(program.clone(), "");
        let entry = format!("{ENTRY}\nExec=\"{}\" %U\nMimeType={TORRENT};{MAGNET};\n", program.display());
        put(p.entry_file(), &entry);
        put(p.data.join(ICON), "its icon");
        for want in [BOTH, Assoc::default(), BOTH, Assoc::default()] {
            p.set_associations(dir.path(), &program, want).unwrap();
            assert_eq!(p.associations(), want);
            assert_eq!((read(&p.entry_file()), read(&p.data.join(ICON))), (entry.clone(), "its icon".into()));
        }
    }

    #[test]
    fn start_at_sign_in_is_as_the_desktop_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let p = places(dir.path());
        assert!(!p.autostart());
        p.set_autostart(None).unwrap();
        p.set_autostart(Some(Path::new("/opt/My Bolt/bolttorrent"))).unwrap();
        assert!(p.autostart());
        let file = p.autostart_file();
        let text = read(&file);
        assert_eq!(value(&text, ENTRY, "Exec"), Some("\"/opt/My Bolt/bolttorrent\" --minimized"));
        // Switched off in the settings of KDE, of GNOME.
        fs::write(&file, format!("{text}Hidden=true\n")).unwrap();
        assert!(!p.autostart());
        fs::write(&file, text.replace("enabled=true", "enabled=false")).unwrap();
        assert!(!p.autostart());
        p.set_autostart(Some(Path::new("/opt/bolttorrent"))).unwrap();
        assert!(p.autostart(), "on again");
        p.set_autostart(None).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn the_files_follow_a_program_that_moved() {
        let dir = tempfile::tempdir().unwrap();
        let p = places(dir.path());
        let image = |name: &str| {
            let file = dir.path().join(name);
            fs::write(&file, b"").unwrap();
            file
        };
        let named = |file: PathBuf| PathBuf::from(value(&read(&file), ENTRY, "Exec").and_then(first_of).unwrap());
        let old = image("BoltTorrent-2.8.AppImage");
        p.set_autostart(Some(&old)).unwrap();
        p.set_associations(dir.path(), &old, BOTH).unwrap();
        // A build started by hand takes nothing over.
        p.follow(&image("bolttorrent")).unwrap();
        assert_eq!((named(p.autostart_file()), named(p.entry_file())), (old.clone(), old.clone()));
        // A newer AppImage beside the old one does.
        let new = image("BoltTorrent-2.9.AppImage");
        p.follow(&new).unwrap();
        assert_eq!((named(p.autostart_file()), named(p.entry_file())), (new.clone(), new.clone()));
        assert_eq!(p.associations(), BOTH);
        // And anything when the old place is empty.
        fs::remove_file(&new).unwrap();
        let moved = image("bolt");
        p.follow(&moved).unwrap();
        assert_eq!((named(p.autostart_file()), named(p.entry_file())), (moved.clone(), moved.clone()));
        // An entry somebody wrote by hand is left alone.
        put(p.entry_file(), "[Desktop Entry]\nExec=/gone/bolt\n");
        p.follow(&moved).unwrap();
        assert_eq!(named(p.entry_file()), Path::new("/gone/bolt"));
    }
}
