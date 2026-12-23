# Installing, updating and removing BoltTorrent

[Back to the README](../README.md)

[Windows](#windows) · [Mac](#mac) · [Linux](#linux) · [Warnings at the first start](#warnings-at-the-first-start) ·
[Check a download](#check-a-download) · [The installer](#the-installer) · [Updates](#updates) ·
[Where your list and settings are](#where-your-list-and-settings-are) ·
[Backup and another computer](#backup-and-another-computer) · [The configuration file](#the-configuration-file) ·
[Command line](#command-line) · [Recovering the torrent list](#recovering-the-torrent-list) · [Removing](#removing)

What BoltTorrent needs to run: [System requirements](FEATURES.md#system-requirements).

## Windows

1. Download [bolttorrent-setup.exe](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-setup.exe) and run it. It installs
   BoltTorrent for your user only, without administrator rights, with a Start menu shortcut and an entry in
   **Settings → Apps**.
2. Start BoltTorrent. At the first start it asks which look you like.
3. If Windows asks about the firewall, allow it: then other peers can connect to you.
4. Drop a `.torrent` on the window, or paste a link with Ctrl+V.

The program goes to `%LOCALAPPDATA%\Programs\BoltTorrent`; another folder can be chosen under **Options** in the installer.

**Without installing:** the [releases page](https://github.com/Piwqust/BoltTorrent/releases/latest) has a portable `bolttorrent-…-windows-x64.zip`. Unpack it
and run `bolttorrent.exe`. It keeps its list and settings in the same `%APPDATA%\bolttorrent` as an installed copy; the
[configuration file](#the-configuration-file) can say another folder. A portable copy does not update itself.

## Mac

1. Open the Apple menu, **About This Mac**. Download
   [Apple silicon (arm64)](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-macos-arm64.dmg) for an Apple M-series chip or
   [Intel (x86_64)](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-macos-x86_64.dmg) for an Intel processor.
2. Open the disk image and drag BoltTorrent into **Applications**.
3. Open it. macOS stops the first start: open **System Settings → Privacy & Security** and press **Open Anyway**
   ([why](#warnings-at-the-first-start)).
4. If macOS asks, let BoltTorrent accept incoming connections and find devices on the local network. The second is for
   opening the port on your router.

Started from the disk image or from Downloads, BoltTorrent offers to move itself to Applications. Only there can it update
itself.

The red button only hides the window: BoltTorrent goes on working, a click in the Dock brings the window back, and ⌘Q
quits.

## Linux

Four forms of the same program. Take the AppImage unless you have a reason for another: it is the only one that updates itself.

| | x86-64 | 64-bit ARM | |
| --- | --- | --- | --- |
| **AppImage** | [Download](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-x86_64.AppImage) | [Download](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-arm64.AppImage) | One file, nothing to install. Updates itself |
| **.deb** | [Download](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-x86_64.deb) | [Download](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-arm64.deb) | Debian, Ubuntu, Mint |
| **.rpm** | [Download](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-x86_64.rpm) | [Download](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-arm64.rpm) | Fedora, RHEL, AlmaLinux |
| **.tar.gz** | [Download](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-x86_64.tar.gz) | [Download](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-arm64.tar.gz) | Everything else, with `install.sh` |

`uname -m` in a terminal says which processor you have: `x86_64` or `aarch64` (ARM).

**The AppImage.** Put it where it can stay, such as `~/Applications`: it updates itself in that place. Allow it to run in your file
manager (Properties → Executable as program), or in a terminal, then open it:

```sh
chmod +x bolttorrent-linux-x86_64.AppImage
./bolttorrent-linux-x86_64.AppImage
```

It does not need the old `libfuse2`. If it says that it cannot be mounted, start it with `--appimage-extract-and-run`.

**The packages:**

```sh
sudo apt install ./bolttorrent-linux-x86_64.deb      # Debian, Ubuntu
sudo dnf install ./bolttorrent-linux-x86_64.rpm      # Fedora, RHEL
```

**On a server without a desktop** you want another program, `bolttorrent-server`, or the image for Docker:
[BoltTorrent on a home server](SERVER.md).

**The archive.** Unpack it and run `./install.sh`. It puts BoltTorrent into `~/.local` for you alone, without administrator rights;
`sudo ./install.sh --system` puts it into `/usr/local` for everybody. `bin/bolttorrent` in the unpacked folder also runs as it is.

**The AppImage in the menu.** Your desktop does not know about a single file. Let BoltTorrent open `.torrent` files or magnet links
(Settings → General → File associations), and it stands in the menu with its icon. The packages and `install.sh` do this at once.

**If something is missing.** BoltTorrent uses what your desktop has. On a small or hand-made one a part may not be there:

| What happens | What to install |
| --- | --- |
| No window opens when you choose a file or a folder (often with Hyprland, sway or i3) | `xdg-desktop-portal` and its part for your desktop, such as `xdg-desktop-portal-gtk`. Then sign in again |
| No icon in the tray on GNOME | The extension [AppIndicator and KStatusNotifierItem Support](https://extensions.gnome.org/extension/615/appindicator-support/). Ubuntu has it already |
| BoltTorrent says that it can't draw its window | The graphics driver: `mesa-vulkan-drivers` and `libegl1` on Debian and Ubuntu, `mesa-vulkan-drivers` and `mesa-libEGL` on Fedora |
| Chinese, Japanese or Korean names show as boxes | `fonts-noto-cjk` on Debian and Ubuntu, `google-noto-sans-cjk-fonts` on Fedora, `noto-fonts-cjk` on Arch |

## Warnings at the first start

**Windows: “Windows protected your PC”.** BoltTorrent has no paid code-signing certificate yet, and SmartScreen warns about
every new file without one. Press **More info → Run anyway**, or [check the file](#check-a-download) first.

**Mac: the app cannot be opened.** Apple has not notarized the app yet, so macOS stops the first start. **System Settings →
Privacy & Security → Open Anyway** lets it through.

You see these once. Updates do not ask again: BoltTorrent checks their signature itself.

After the update to 2.7 a Mac asks once more about folders and the local network. Later versions do not.

## Check a download

Every release has a file `SHA256SUMS.txt` with the checksum of each download. Compare the one of your file with it:

```powershell
Get-FileHash .\bolttorrent-setup.exe                 # Windows, PowerShell
```

```sh
shasum -a 256 bolttorrent-macos-arm64.dmg            # Mac, Terminal
sha256sum bolttorrent-linux-x86_64.AppImage          # Linux
```

With the [GitHub CLI](https://cli.github.com) you can also see that the file was built by this repository:

```sh
gh attestation verify bolttorrent-setup.exe --repo Piwqust/BoltTorrent
```

## The installer

`bolttorrent-setup.exe` is one file with the program inside. Run it again at any time. It

- updates an older version,
- repairs the installed files and shortcuts,
- changes the options: start with Windows, a desktop shortcut, opening `.torrent` files and magnet links,
- uninstalls.

It lists what it changes on the computer and what it leaves alone. It does not install over a newer version unless told to
(`--force`).

**From a script:**

```powershell
Start-Process -Wait .\bolttorrent-setup.exe -ArgumentList "--install --quiet --autostart on"
```

| Option | What it does |
| --- | --- |
| `--install`, `--repair`, `--modify`, `--uninstall` | what to do; `--modify` changes the options |
| `--quiet` | no window; the exit code tells how it went |
| `--autostart on\|off`, `--desktop-shortcut on\|off`, `--torrent on\|off`, `--magnet on\|off` | the options; those you do not name stay as they are |
| `--dir <folder>` | another folder for a first install |
| `--launch` | start BoltTorrent afterwards |
| `--force` | install over a newer version too |
| `--force-close` | stop a BoltTorrent that does not quit when asked |
| `--delete-data` | when uninstalling: the list and settings go to the Recycle Bin too |
| `--verify` | check this file against its own checksum |
| `--help` | everything else |

| Exit code | |
| --- | --- |
| 0 | done |
| 1 | failed |
| 2 | wrong arguments |
| 3 | BoltTorrent did not close |
| 4 | a newer version is installed |
| 5 | this setup file is damaged |
| 6 | disk or folder error |
| 7 | not installed |
| 8 | a file is in use |
| 9 | another setup is at work |

## Updates

BoltTorrent keeps itself up to date from its [releases](https://github.com/Piwqust/BoltTorrent/releases) on GitHub, on Windows, on a Mac and, as an AppImage, on Linux. It looks twice
a day and downloads a new version in the background. When the version is ready, an **Update** button lights up in the title
bar. A click opens what's new and restarts nothing by itself: **Update and restart** does that, **Later** puts it off.

How much happens without you is your choice, in **Settings → General → Updates**:

| | What BoltTorrent does |
| --- | --- |
| **Install** (the default) | Downloads a new version and installs it when it is in nobody's way: as you quit, at a start, or after the window has been hidden for ten minutes with nothing downloading |
| **Tell me** | Lights the button in the title bar. You decide when to download and install |
| **Don't check** | Never looks by itself; the button **Check** still does |

The restart takes a few seconds. Your list, settings and torrents stay, seeding carries on by itself, and BoltTorrent opens
where it was. **What's new** can be opened again at any time, also with the versions you skipped.

- **Signed.** Each release carries a signature (Ed25519) made with a key that only the maintainer has. A file that does not
  match it is never run
- **Safe to fail.** If the new files cannot be put in place, the old ones come back and the old version starts again. On a
  Mac and on Linux this also happens when the new version does not start
- **Regular network.** The check and the download never go through the adapter of [VPN seeding](VPN.md)
- **On a Mac** it updates itself in Applications. If another user or an administrator installed it, that person has to update
  it. If macOS does not let it, switch BoltTorrent on in **System Settings → Privacy & Security → App Management** and try again
- **On Linux** the AppImage updates itself, in the folder where it lies and under the name you gave it. In a folder you may not
  write to it only tells you. A copy from a `.deb`, an `.rpm` or the archive tells you too: install the new one over the old one
- **A portable copy** only tells you about new versions: replace the files yourself

How it works inside: [Releasing BoltTorrent](RELEASING.md#how-the-app-updates-itself).

## Where your list and settings are

| | |
| --- | --- |
| Windows | `%APPDATA%\bolttorrent` |
| Mac | `~/Library/Application Support/BoltTorrent` |
| Linux | `~/.local/share/bolttorrent`, or `bolttorrent` in `$XDG_DATA_HOME` |

They survive every update, and an uninstall too. **Settings → General → BoltTorrent's data folder → Open** shows the folder.
In it are your list (`seeds.json`), a copy of each `.torrent`, your settings, RSS feeds and rules, statistics and awards. What
you downloaded is not there: that is in the folders you chose.

## Backup and another computer

**Settings → General → Export settings…** puts settings, categories, tags, RSS feeds and rules, the speed schedule, the Web UI
options and the remote servers into one file. Tick **Torrents** for a full backup with the list and its `.torrent` files.

- Passwords stay out unless you tick them. They are then written as plain text
- RSS links, tracker addresses and `.torrent` files can hold your personal keys: do not publish the file
- Not in it: the downloads themselves, statistics, awards, search plugins, network adapters, ports and `config.toml`

**Import settings…** on the other computer shows what will change first. You choose which parts to take and say where folders
of the old computer are on this one. The settings from before are saved to a file. New torrents come in stopped, those you
have are not touched, and nothing is removed.

## The configuration file

Almost everything is set in the window (**Ctrl+,**). The few things that need a restart are in `config.toml` in the
[data folder](#where-your-list-and-settings-are). It is written at the first start, with comments:

```toml
# Air, seeding through a VPN: everything here goes through the adapter
interface = "TorrentVPN"   # the adapter's name, until you pick one in Settings → Network
listen_port = 0            # Air's incoming port on the adapter's address; 0 picks a free one
# announce_port = 50122    # if the port is seen outside under another number
dns = ["1.1.1.1"]          # DNS for tracker names, queried through the adapter

# The regular network
intake_listen_port = 0     # its incoming port; 0 picks a free one, UPnP asks the router to open it

quiet_upload_kib = 256     # upload cap in Quiet mode, KiB/s, until you set one in Settings → Speed
# peer_id_prefix = "-qB4650-"   # exactly 8 characters, if a tracker rejects rqbit's id
# data_dir = "D:\\bolttorrent"     # where the list and history live
```

A port you set here wins over the one in the window. Another file can be used with
`bolttorrent.exe --config D:\bolttorrent\config.toml`.

## Command line

```text
bolttorrent.exe [file.torrent | magnet link]…   adds them to the open BoltTorrent, or starts it
  --minimized            starts minimized, or in the tray
  --config <file>        uses another config.toml
  --do <task>            add, magnet, create, search, rss, pause-all, resume-all or quit
  --server               no window, only the Web UI (docs/SERVER.md)
  --help                 everything else
```

`--do quit` closes the open BoltTorrent the way its menu does: it saves its list and stops announcing.

## Recovering the torrent list

If `seeds.json` is missing or damaged and the data folder contains a readable `seeds.json.bak`, BoltTorrent offers to restore
it at startup. The question shows the date of the backup and the number of torrents in each network. When the original entries
can still be read, it also shows how many differ.

- **No** (on a Mac, **Leave it**) closes the app without restoring anything. This is the default
- **Yes** (on a Mac, **Recover**) keeps any damaged original as `seeds.json.damaged-…`, restores the list and engine settings
  and starts the app. Old torrents and automatic actions may return. Downloaded files are stored separately

If the app stopped during a **file move**, reconnect both drives and start BoltTorrent. Before downloads start, it checks the
files against its journal in `moves`. If the new folder had yet to be saved, verified files return to the original folder. If a
drive or an expected file has been replaced, startup stops and the journal stays for another attempt.

## Removing

**Windows:** Settings → Apps → BoltTorrent, or run the installer again. Your list and settings stay unless you tick
**Also delete my list and settings**; then they go to the Recycle Bin. What you downloaded and seed is never deleted.

**Mac:** quit it with ⌘Q and drag it from Applications to the Trash. The list and settings stay in
`~/Library/Application Support/BoltTorrent` until you delete that folder.

**Linux:** quit it first. Delete the AppImage; or `sudo apt remove bolttorrent`, `sudo dnf remove bolttorrent`; or run `./install.sh --remove`
from the unpacked archive (with `--system` if you installed it so). The list and settings stay in `~/.local/share/bolttorrent` until you
delete that folder.
