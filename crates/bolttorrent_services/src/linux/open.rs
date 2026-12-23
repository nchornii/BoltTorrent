//! Opening files, folders and the Trash in the programs of the desktop.

use std::{
    ffi::OsStr,
    io,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

use super::bus::{self, Bus, SESSION};

/// How long the opener may take to say that nothing opens the file.
const SAYS_NO: Duration = Duration::from_secs(3);

/// Opens a file, a folder or an address in the program the user has for it.
pub fn open(target: &OsStr) -> io::Result<()> {
    let run = |program: &str, first: &[&str]| {
        let mut cmd = Command::new(program);
        cmd.args(first).arg(target);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        match super::start_and_see(cmd, SAYS_NO)? {
            // xdg-open's own numbers; gio has one for everything.
            Some(end) if end.code() == Some(4) => {
                Err(io::Error::other("The program that opens it did not start"))
            }
            Some(end) if !end.success() => {
                tracing::info!("{program}: {end}");
                Err(io::Error::other("No program on this computer opens it. Install one, for a folder a file manager"))
            }
            _ => Ok(()),
        }
    };
    match run("xdg-open", &[]) {
        // A desktop without xdg-utils has GLib's.
        Err(e) if e.kind() == io::ErrorKind::NotFound => run("gio", &["open"]).map_err(|_| e),
        done => done,
    }
}

/// Opens the file manager with the file selected, or on the folder.
pub fn reveal(target: &Path) -> io::Result<()> {
    reveal_on(&SESSION, target, open)
}

fn reveal_on(
    bus: &'static Bus,
    target: &Path,
    open: impl Fn(&OsStr) -> io::Result<()>,
) -> io::Result<()> {
    // A folder goes to the program the user has for folders.
    if target.is_dir() {
        return open(target.as_os_str());
    }
    let full = std::path::absolute(target)?;
    let shown = url::Url::from_file_path(&full).is_ok_and(|url| {
        let asked = bus::wait(Duration::from_secs(15), async move {
            let name = "org.freedesktop.FileManager1";
            let path = "/org/freedesktop/FileManager1";
            bus.call(name, path, name, "ShowItems", &(vec![url.as_str()], "")).await?;
            Ok(())
        });
        if let Err(e) = &asked {
            tracing::debug!("No file manager selects files here: {e:#}");
        }
        asked.is_ok()
    });
    if shown {
        return Ok(());
    }
    open(full.parent().unwrap_or(&full).as_os_str())
}

/// Opens the Trash.
pub fn open_bin() -> io::Result<()> {
    open("trash:///".as_ref()).or_else(|e| {
        // A file manager that knows no such address: the folder of the user's own Trash.
        let data = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(Into::into);
        let data = data.or_else(|| Some(std::env::home_dir()?.join(".local/share")));
        match data.map(|d: std::path::PathBuf| d.join("Trash/files")) {
            Some(files) if files.is_dir() => open(files.as_os_str()),
            _ => Err(e),
        }
    })
}

#[cfg(test)]
mod tests {
    use std::{ffi::OsString, sync::mpsc};

    use parking_lot::Mutex;

    use super::{super::bus::testing::Private, *};

    struct Files(mpsc::Sender<Vec<String>>);

    #[zbus::interface(name = "org.freedesktop.FileManager1")]
    impl Files {
        fn show_items(&self, items: Vec<String>, _startup: String) {
            self.0.send(items).unwrap();
        }
    }

    #[test]
    fn a_file_is_selected_where_the_file_manager_can_and_its_folder_opens_elsewhere() {
        use std::os::unix::ffi::OsStrExt as _;
        let home = Private::start();
        let dir = tempfile::tempdir().unwrap();
        // A name that is no text, in Windows' old Russian letters.
        let file = dir.path().join(OsStr::from_bytes(b"\xd4\xe8\xeb\xfc\xec 100%.mkv"));
        std::fs::write(&file, b"x").unwrap();
        let opened = Mutex::new(Vec::<OsString>::new());
        let open = |target: &OsStr| {
            opened.lock().push(target.to_owned());
            Ok(())
        };
        reveal_on(home.bus, &file, open).unwrap();
        assert_eq!(opened.lock().pop().as_deref(), Some(dir.path().as_os_str()));

        let (tx, rx) = mpsc::channel();
        let name = "org.freedesktop.FileManager1";
        let _manager = home.serve(name, "/org/freedesktop/FileManager1", Files(tx));
        reveal_on(home.bus, &file, open).unwrap();
        let url = rx.recv().unwrap().remove(0);
        assert!(url.starts_with("file:///") && url.ends_with("%D4%E8%EB%FC%EC%20100%25.mkv"), "{url}");
        assert!(opened.lock().is_empty());
        reveal_on(home.bus, dir.path(), open).unwrap();
        assert_eq!(opened.lock().pop().as_deref(), Some(dir.path().as_os_str()), "a folder is opened");
    }
}
