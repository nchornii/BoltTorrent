# Building BoltTorrent from source

[Back to the README](../README.md)

[Windows](#windows) · [Mac](#mac) · [Linux](#linux) · [Look at the window without a network](#look-at-the-window-without-a-network) ·
[Tests](#tests) · [Pictures of the README](#pictures-of-the-readme) · [Repository layout](#repository-layout)

Want to change something and send it? [CONTRIBUTING.md](../CONTRIBUTING.md) has the rest: how the code is written, what a pull
request needs and what happens to it.

## Windows

You need Rust (MSVC toolchain), Visual Studio 2022 Build Tools with the Windows SDK, and CMake on `PATH`.

```powershell
git clone https://github.com/Piwqust/BoltTorrent
cd BoltTorrent
cargo build --release -p bolttorrent-desktop    # target\release\bolttorrent.exe
# dist\bolttorrent-setup.exe, the installer with the exes inside
powershell -ExecutionPolicy Bypass -File tools\make-setup.ps1
```

If the linker fails with `LNK1104` (the path to `target` is too long), use a short one: `$env:CARGO_TARGET_DIR = "C:\sb-target"`.
`make-setup.ps1` builds the program itself, into that folder, or into `C:\sb-target` when none is set.

Started from the build folder, BoltTorrent does not update itself: it only tells you about new versions.

## Mac

You need Xcode 26 or later and Rust.

```sh
git clone https://github.com/Piwqust/BoltTorrent
cd BoltTorrent
tools/mac/build.sh            # dist/mac/BoltTorrent.app for this Mac
tools/mac/build.sh --dmg      # a disk image for this Mac (add --arch arm64 or --arch x86_64 to choose)
tools/mac/install.sh          # puts the app into /Applications and starts it
```

`tools/mac/identity.sh` makes a signing certificate of your own, once: with it macOS keeps the permissions you gave the app when
you build it again.

## Linux

You need Rust, CMake and a few libraries. On Ubuntu 24.04 `tools/linux/ci-setup.sh build` installs them; elsewhere look into it for the names.

```sh
git clone https://github.com/Piwqust/BoltTorrent
cd BoltTorrent
cargo build --release -p bolttorrent-desktop    # target/release/bolttorrent
tools/linux/tests.sh                            # the tests, several programs at a time
```

What you build this way starts on your distribution and on newer ones. The files people download are compiled in a container of
AlmaLinux 8, so that they start from glibc 2.28 on:

```sh
tools/linux/ci-setup.sh pack       # podman and the tools that pack, on Ubuntu 24.04
tools/linux/build-packages.sh      # dist/linux: the AppImage, .deb, .rpm, .tar.gz and the server for this processor
tools/linux/check-packages.sh      # starts each in containers of five distributions; the pictures are in dist/linux/check
tools/linux/update-test.sh         # an AppImage updates itself, from a server on this computer
tools/linux/build-image.sh         # the server's archive as an image for Docker, localhost/bolttorrent:local
sudo tools/linux/check-image.py    # runs that image as a home server does
```

`build-packages.sh --local --only appimage` is quicker and enough for a look, `--only server` leaves the window out. On Windows all of this runs in WSL:
`tools/linux/wsl.sh` sends the sources there and says how it is set up.

## Look at the window without a network

```powershell
target\release\bolttorrent.exe --demo
```

This opens the window on a demo engine with believable data. The real engine and your list are not touched. `--help` lists what
else can be shown.

## Tests

`cargo test` and `cargo clippy`, with the crates that belong to each system:
[Before you open a pull request](../CONTRIBUTING.md#before-you-open-a-pull-request). None of them opens a window on screen.

## Pictures of the README

They are made from the demo engine by scripts in `tools`, off screen, never by hand:
[README pictures](../CONTRIBUTING.md#readme-pictures).

## Repository layout

| Path | What lives there |
| --- | --- |
| `crates/bolttorrent_core` | The engine: the regular network's session (`Intake` in the code), the adapter-bound session of VPN seeding with its kill switch (`Air`), queue, share limits, history, journal. [Which file holds what, and what each lock protects](../crates/bolttorrent_core/README.md) |
| `crates/bolttorrent_services` | App settings, updates, RSS, search and search plugins, the local server, Web UI and WebAPI v2, a remote qBittorrent, watch folders, notifications, the integration with Windows, macOS and Linux; `bolttorrent-server`, the program without a window; `bolttorrent-sign`, which signs a release |
| `crates/bolttorrent_desktop` | The window (`bolttorrent.exe`, `BoltTorrent.app`) on GPUI and GPUI Kit, the tray, the Mac's menu bar, single-instance IPC |
| `crates/bolttorrent_setup` | The installer (`bolttorrent-setup.exe`): install, update, repair, change, uninstall |
| `crates/bolttorrent_winint` | Windows integration in the user's registry, shared by the app and the installer |
| `languages`, `crates/bolttorrent_lang`, `crates/bolttorrent_words` | The translations, how the program reads them, and the tool that gathers the texts for translators ([how to translate](../languages/README.md)) |
| `crates/bolttorrent` | The first, older window (`bolttorrent-classic.exe`) |
| `crates/librqbit` and its neighbours | rqbit 9.1.0 with BoltTorrent's changes (listed in [NOTICE](../NOTICE)) |
| `crates/dualstack_sockets` | Binding sockets to one adapter, on Windows and on macOS |
| `crates/i2p_sam` | The SAM v3 client for I2P |
| `crates/upnp` | UPnP and NAT-PMP port forwarding (the regular network only) |
| `vendor` | Libraries with changes of our own |
| `tools` | The installer's and the releases' scripts, off-screen pictures and films of the window, the icon and trophy generators; `tools/mac` builds, signs and installs the Mac app, `tools/linux` packs and checks the ones for Linux |
| `site` | The website |
| `docs` | These pages, the stories of the versions, and [how a release is made](RELEASING.md) |
