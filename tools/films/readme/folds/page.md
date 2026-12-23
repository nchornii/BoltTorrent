<!-- of the source: readme.py beside it turns it into README.md -->
<div align="center">

<p><a id="window"></a><picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/logo-dark.svg"><img src="docs/media/logo-light.svg" width="420" alt="BoltTorrent"></picture></p>

**A fast BitTorrent client for Windows, macOS and Linux.**<br>
It does what qBittorrent does, in a native window of its own, and your torrents come over in one go.

<a href="https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-setup.exe"><img src="docs/media/readme/btn-windows.svg" alt="Download for Windows" height="72" hspace="4"></a> <a href="#install"><img src="docs/media/readme/btn-macos.svg" alt="Download for macOS" height="72" hspace="4"></a> <a href="#install"><img src="docs/media/readme/btn-linux.svg" alt="Download for Linux" height="72" hspace="4"></a>

[What's new](CHANGELOG.md) · [Every feature](docs/FEATURES.md) · [FAQ](#faq)

[![Latest release](https://img.shields.io/github/v/release/Piwqust/BoltTorrent?label=release&labelColor=0A0A0B&color=E4F21A)](https://github.com/Piwqust/BoltTorrent/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Piwqust/BoltTorrent/total?label=downloads&labelColor=0A0A0B&color=E4F21A)](https://github.com/Piwqust/BoltTorrent/releases)
[![Listed on Rustyard](https://rustyard.store/badge.svg)](https://rustyard.store/apps/bolttorrent/)

</div>

Here is one torrent, from the link to a friend's computer. The lines under the pictures open.

{{story hero | The window of BoltTorrent. A magnet link is dropped on it and becomes a row of the list. Its speed grows in the graph and its details open. Then the row falls out of the window, on to the next picture.}}

<div align="right">

{{open paste | Paste and go. A magnet, a .torrent or a plain link to a file | The address of a file is pasted. It comes apart into the name, the size and the folder. Download is pressed, and the button itself shrinks into the bar of the new row. | open}}
A magnet, a `.torrent` or a plain link to a file: <kbd>Ctrl</kbd>+<kbd>V</kbd> in the window, <kbd>Enter</kbd>, and it downloads.

{{shut}}
{{open search | Search from the first minute. The Internet Archive is built in | The sources stand in a table: the Internet Archive, Prowlarr, Jackett. A search shrinks them into chips, each answers in its turn, and what it found drops out of it into one table.}}
The Internet Archive is built in. Add your own sites, Jackett or Prowlarr, and all results stand in one table.

{{shut}}

</div>

## No waiting in line

Take a download by its row and drop it where you want it: every waiting one says its place. If it is slow, the details say why in one sentence, with the button that helps next to it.

{{story queue | The torrent falls to the end of the queue, third in line, is taken by its row and dropped at the front. Then it slows down, one sentence says why, the button beside it is pressed, and it runs again.}}

<div align="right">

{{open space | Free up space. What takes the most stands first | The bar of a disk is made of the torrents on it, 317 MB are left. The two biggest are ticked and deleted, their pieces fall out of the bar, and 111 GB are free.}}
Click the free space: what takes the most stands first. Delete it or move it to another disk.

{{shut}}
{{open undo | Take it back. To its old place, without another check | A torrent is removed and its row draws together into a note. Ctrl+Z, and the note grows into the row again, in its old place between the others.}}
A torrent removed by mistake returns with <kbd>Ctrl</kbd>+<kbd>Z</kbd>, to its old place, without another check.

{{shut}}

</div>

## Watch it before it is done

Play it in your own player while it downloads: the pieces the player needs come first, and seeking works. The next episodes come by themselves.

{{story watch | The bar of the torrent becomes the time line of a player. The playhead runs, and the pieces before it come first. It is complete, and the next two episodes come into the list and download by themselves.}}

<div align="right">

{{open episodes | New episodes by themselves. Asked for once, then they come as they are out | Download new episodes is pressed on episode four. Its sign lies down as a line on the upper edge of the list, and episodes five, six and seven open out of it and download by themselves.}}
Choose **Download new episodes** on one of them. The next ones download as they come out.

{{shut}}

</div>

## Two looks

**Tablo** has big figures and a speed graph. **Classic** has menus, a sidebar and a dense table, the way qBittorrent users expect. Switch in **Settings → Appearance**. Both come light and dark, with your own accent colour, fonts and density.

{{story looks | The torrent stands in the list of Tablo. Classic is chosen: every word of a row goes to its own column, the rows close up into a dense table, menus and a side bar come. Then back to Tablo.}}

<div align="right">

{{open moved | Moving from qBittorrent. Everything in one go, your files stay where they are | The list of qBittorrent beside the one of BoltTorrent. Bring over is pressed: a copy of every row slides across and unfolds into a roomy row. The old list stays as it was.}}
- Torrents, folders, categories, tags, limits and counters come over in one go. Your files stay where they are, and qBittorrent's own list is only read.
- The Web UI speaks qBittorrent's Web API: VueTorrent, Sonarr, Radarr, Prowlarr and phone apps connect as before.
- A qBittorrent on a NAS or a seedbox opens in this window too: **File → Remote qBittorrent…**

{{shut}}
{{open lang | In your language. English, Russian, Hungarian, Portuguese, Chinese | Settings with the list of languages open. Russian, Hungarian, Portuguese and Chinese are pressed in turn, and from the pointer a wave turns every word of the window.}}
English, Russian, Hungarian, Portuguese (Brazil) and Simplified Chinese. Another language is one file, and [anybody can add it](languages/README.md).

{{shut}}

</div>

## Seeding only through a VPN

An extra for people who publish torrents of their own, off until you turn it on. Seeding is bound to the VPN's adapter: when the VPN drops, it stops within a second, and goes on by itself when the VPN is back. Downloads don't notice. [How it works and what is guaranteed](docs/VPN.md)

{{story vpn | The torrent seeds through the adapter of the VPN. The adapter goes, and seeding stops at once, while the download beside it runs on. The adapter is back, and seeding goes on by itself.}}

## Send it on

Copy a torrent's link, or drop a folder of your own on the window, and send it to a friend. They download it straight from your computer.

{{story share | The bar of the torrent opens into the button Copy the link, the row closes into its link, and three copies of it go to three friends, where it downloads. At last the link falls out of the picture, into the install dialog below.}}

## Install

<p>{{pic i-top | The link lands in the dialog Add BoltTorrent and becomes the program: it keeps itself up to date with signed versions and needs no administrator rights.}}{{pic i-note | For Windows 10 and 11, macOS 13 or later, and Linux, 64-bit | 34.93 | 100}}<a href="https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-x86_64.AppImage">{{pic i-linux | Download for Linux, the AppImage | 16.38 | 100}}</a><a href="https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-macos-arm64.dmg">{{pic i-mac | Download for macOS, Apple silicon | 27.95 | 100}}</a><a href="https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-setup.exe">{{pic i-win | Download for Windows | 20.72 | 100}}</a></p>

**Windows 10 and 11, 64-bit.** Run [bolttorrent-setup.exe](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-setup.exe). It needs no administrator rights. It is not code-signed yet, so SmartScreen may stop it: **More info → Run anyway**.

**macOS 13 or later.** Open the disk image for [Apple silicon](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-macos-arm64.dmg) or [Intel](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-macos-x86_64.dmg) and drag BoltTorrent into Applications. The first time, macOS asks for **System Settings → Privacy & Security → Open Anyway**.

**Linux, 64-bit.** Take the [AppImage](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-linux-x86_64.AppImage), allow it to run and open it: one file that needs no installing. There is a build for ARM as well, a `.deb`, an `.rpm` and an archive: [which one to take](docs/INSTALL.md#linux). It runs on Ubuntu 20.04, Debian 12, RHEL 8, Fedora, Arch and anything newer.

**A home server.** The [Docker image](docs/SERVER.md) has no window: you manage it from the browser, and Sonarr and Radarr connect to it as to qBittorrent.

Then BoltTorrent [keeps itself up to date](docs/INSTALL.md#updates) with signed versions. Your list and settings survive updates and uninstalling.

## FAQ

The switch is the answer. A click says more.

<div align="right">

<details name="faq"><summary>{{row q1 | Is it a fork of qBittorrent? No}}</summary><div align="left">

No. The engine is a fork of [rqbit](https://github.com/ikatson/rqbit), written in Rust, and the window is native, drawn with GPUI. BoltTorrent follows qBittorrent's features and its Web API, so the same tools work with it.

</div></details>
<details name="faq"><summary>{{row q2 | Do I need a VPN? No}}</summary><div align="left">

No. BoltTorrent downloads and seeds on your regular connection, like any torrent client. [Seeding through a VPN](#seeding-only-through-a-vpn) stays off until you turn it on.

</div></details>
<details name="faq"><summary>{{row q3 | Does it collect any data? No}}</summary><div align="left">

No telemetry. Besides BitTorrent, it asks GitHub twice a day whether a new version is out; **Settings → General → Updates → Don't check** switches that off. Everything else goes out only for what you turn on, such as RSS or search.

</div></details>
<details name="faq"><summary>{{row q4 | Linux? Yes}}</summary><div align="left">

Yes, since version 2.8, with the tray, notifications, magnet links and seeding through a VPN. The [AppImage](docs/INSTALL.md#linux) updates itself; a `.deb` or an `.rpm` tells you that a new version is out.

</div></details>
<details name="faq"><summary>{{row q5 | Is it legal? Yes}}</summary><div align="left">

Yes. It is a general-purpose client for a file-transfer protocol. Share what you have the right to share: your own work, openly licensed media, Linux images and the like.

</div></details>

</div>

[Every feature](docs/FEATURES.md) · [Seeding through a VPN](docs/VPN.md) · [Installing, updating, recovering](docs/INSTALL.md) · [Web UI and API](docs/WEB-API.md) · [On a home server](docs/SERVER.md) · [Build it yourself](docs/BUILDING.md)

Built on [rqbit](https://github.com/ikatson/rqbit), GPUI and GPUI Kit; the credits are in [NOTICE](NOTICE).

<p>{{pic s-line | }}<a href="LICENSE">{{pic s-license | License: GPL-3.0-or-later | 14.45 | 19}}</a><a href="CHANGELOG.md">{{pic s-new | What's new | 16.86 | 25}}</a><a href="languages/README.md">{{pic s-lang | Translate it | 15.66 | 21.66}}</a><a href="NOTICE">{{pic s-credits | Credits | 53.01 | 34.33}}</a></p>

<div align="right">

<details><summary><a id="tray"></a>{{row tray | The tray, with the icon of BoltTorrent}}</summary>

<a href="#window">{{pic menu | The menu of the icon: Show BoltTorrent, Mini window, Add torrent, Pause all, Quiet mode, Quit | 34 | 66}}</a>

<div align="left">

This is where the window goes when you close it. The close button only hides it: BoltTorrent keeps seeding and downloading. [Show BoltTorrent](#window)

</div></details>

</div>
