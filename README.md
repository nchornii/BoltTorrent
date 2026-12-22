<div align="center">

<h1>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/logo-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/media/logo-light.svg">
  <img alt="BoltTorrent" src="docs/media/logo-light.svg" width="440">
</picture>
</h1>

**A fast BitTorrent client for Windows and macOS with what qBittorrent users are used to,<br>
its Web UI included. Publish torrents of your own? It can seed those only through your VPN.**

<a href="https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-setup.exe"><img src="docs/media/download-windows.svg" alt="Download for Windows" height="72"></a>&nbsp;&nbsp;<a href="#on-a-mac"><img src="docs/media/download-macos.svg" alt="Download for macOS" height="72"></a>

[Download](../../releases/latest) · [Features](#features) · [Seeding through a VPN](#seeding-through-a-vpn) · [Screens](#a-closer-look) · [Updates](#updates) · [FAQ](#faq) · [What's new](CHANGELOG.md) · [Русский](README.ru.md)

![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%C2%B7%2011-0078D4?logo=windows&logoColor=white)
![macOS 13 or later](https://img.shields.io/badge/macOS-13%2B-000000?logo=apple&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-engine%20%2B%20window-B7410E?logo=rust&logoColor=white)
![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-3DA639)
[![CI](https://github.com/Piwqust/BoltTorrent/actions/workflows/ci.yml/badge.svg)](https://github.com/Piwqust/BoltTorrent/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/Piwqust/BoltTorrent?label=release&labelColor=0A0A0B&color=E4F21A)](https://github.com/Piwqust/BoltTorrent/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Piwqust/BoltTorrent/total?label=downloads&labelColor=0A0A0B&color=E4F21A)](https://github.com/Piwqust/BoltTorrent/releases)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/hero-dark.gif">
  <source media="(prefers-color-scheme: light)" srcset="docs/media/hero-light.gif">
  <img alt="BoltTorrent in motion: downloads and seeds in one list, adding a torrent and the statistics" src="docs/media/hero-light.gif" width="100%">
</picture>

</div>

## Why BoltTorrent

BoltTorrent does what you expect of a torrent client: drop in a `.torrent` or paste a magnet link, pick
the files, and downloads and seeds stand together in one list. Nothing needs setting up first.

- **Quick and native.** The engine and the window are written in Rust, and the window is drawn on the
  GPU: lists of thousands of torrents stay quick.
- **What qBittorrent can do**, feature by feature, with a compatible Web UI. Your torrents
  [come over](#features) in one go.
- **Two looks** that you choose between at the first start.
- **An extra for those who publish torrents**: [seeding through a VPN](#seeding-through-a-vpn) with a kill
  switch. It is off, and out of sight, until you turn it on.

## Two looks

On first start BoltTorrent asks how it should look. You can switch at any time in
**Settings → Appearance**.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/looks-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/media/looks-light.png">
  <img alt="The two looks side by side: Tablo with big figures and a live graph, Classic with menus, a sidebar and a dense table" src="docs/media/looks-light.png" width="100%">
</picture>

- **Tablo** — big figures, a speed graph that shows from 30 minutes up to a month, rows or a table
  grouped by state, a details panel, a mini window that stays on top.
- **Classic** — menus, a toolbar with the buttons you choose, a sidebar with filters, categories and
  tags, a dense table with groups and a details pane, the way qBittorrent users expect.

Both come in light and dark, with theme presets, your own accent colour, fonts, text size (up to
125 %), density, corner style and the Windows 11 Mica backdrop; the parts of the window can be
rearranged.

## Features

**Downloading and seeding**

- Add by `.torrent`, magnet or http(s) link; pick files by checkbox or mask (`*.mkv`, `/regex/`); file
  priorities; sequential order or first and last pieces first
- Watch video or listen to audio while it downloads: needed pieces come first, seeking works, and there
  is an `.m3u8` playlist for VLC and similar players
- Queues, ratio and time limits with what happens after, categories with their own folders, automatic
  torrent management, watch folders
- BitTorrent v2 and hybrid torrents (BEP 52), magnet `so=` / `ws=` / `x.pe=`, web seeds (BEP 19), BEP 17
  HTTP seeds, protocol encryption, an IP blocklist, banned peers
- Create a `.torrent` and seed it at once from where the files are
- Private torrents get no DHT and no peer exchange; personal tracker keys never show in the window or
  the log

**qBittorrent parity, with a Web UI**

- BoltTorrent follows qBittorrent 5.3.1 feature by feature, from add options and content layout to the
  peer table's flags, RSS rules and the Advanced page
- **Your torrents come over from qBittorrent**: folders, trackers, categories, tags, limits and counters
  move in one go (Settings → Downloads). Your files stay where they are, and qBittorrent's own
  list is only read, never changed
- **Web UI and WebAPI v2 compatible with qBittorrent**: VueTorrent, Sonarr, Radarr, Prowlarr and phone
  apps connect to BoltTorrent as to qBittorrent. HTTPS, login, ban after failed logins, CSRF and `Host`
  checks. Off by default
- **A qBittorrent on another computer**: File → Remote qBittorrent… shows a server, a NAS or a seedbox on a
  page of its own, with its torrents, files, trackers and peers. Add, start, stop and remove torrents there
  from here. This computer's list and Air stay separate

**Finding and automating**

- Search across your Torznab indexers (Jackett, Prowlarr) and qBittorrent-format search plugins
  (Python 3.9+), results in one table, with tabs and history
- RSS and Atom feeds with auto-download rules as in qBittorrent (wildcards or regex, episode filters,
  import and export in qBittorrent's format)
- Alternative speed limits on a schedule, Quiet mode (one switch caps upload so games and calls keep
  the network), notifications, e-mail, run a program on add or finish

**Seeing what happened**

- **Statistics**: both directions together or only one, today by the hour, by day or month, a running
  total beside the period before, records, ratio over time, the hours of the week, top torrents, trackers
  and categories, a year grid; export as CSV
- **Copies that grow**: from its first copies to thousands a torrent goes from Sprout to Tree, Grove,
  Forest and Taiga, and its details say what comes next and roughly when
- **Awards**: 64 achievements, 19 of them secret, counted from what the client really did, with their progress, each an
  animated trophy of its own
- Drag across the graph to see how much moved in that span and which torrents moved it
- **What to fix**: everything that went wrong, in one list with a button for each; what you know about can
  be hidden
- A live engine log with level filter and search; a log of each torrent and of each peer

**Window and keyboard**

- English and Russian; tray icon, start with Windows, `.torrent` and magnet links opened by BoltTorrent
- [Updates itself](#updates) with signed releases, or only tells you, or never checks: your choice
- **At home on a Mac**: the menu bar with every command, ⌘ shortcuts, the window's own traffic lights,
  progress on the Dock icon, an icon with the speeds in the menu bar if you want one, opening at login,
  the Trash, notifications, passwords behind the login keychain
- A command palette (Ctrl+P) and a key for every action; lock the window with a password
- **Settings that explain themselves**: one searchable window; a line under each group says what it is
  for, **On this page** beside it lists the groups and takes you to one, a **?** beside a technical
  term explains it in plain words, and **Changed by you** lists every setting you changed, each with a
  way back. Everything is saved at once, with undo

<details>
<summary><b>The full list</b> (everything qBittorrent 5.3.1 users look for, and what is left out)</summary>

**Downloading and seeding**

- Per file: skip, normal or high priority; pick files by mask (`*.mkv`, `episode 0?` or `/regex/`); delete
  single files from the disk and keep seeding the rest
- Per torrent: upload, download and peer limits, force start past the queue, its own name in the list, a
  category and tags, its trackers (add, remove, announce now), moving its files, the magnet link, and
  super seeding (BEP 16)
- Per torrent: a seeding limit by ratio, by time or by time without upload — each the general one, none
  or its own — and what happens then: stop, remove, remove with files or super seeding
- Per download: sequential order or first and last pieces first; rename its files and folders,
  even before it starts
- Queues for downloads and for seeding, a cap on all active torrents together, slow torrents left out of
  the queue, a global peer cap, a folder that finished downloads move to, categories with their own
  folders; automatic torrent management
- Content layout (original, subfolder, no subfolder), excluded file names by mask, a check again on
  completion, copies of `.torrent` files on add and on completion
- Add options as in qBittorrent: add stopped, a stop condition, top of the queue, skip the hash check,
  merge trackers of a torrent already in the list, add without the dialog
- Reserve disk space for whole files, keep unfinished downloads in a folder of their own, `.!qB` or your own
  ending on files still downloading; "Remove with files" can send them to the Recycle Bin (the Trash)
- BitTorrent v2 and hybrid torrents (BEP 52): `.torrent` files and `btmh` magnet links, merkle piece
  checks, piece layers fetched from peers, both swarms of a hybrid torrent
- Rate limits for uTP, LAN peers and protocol overhead; upload slots; a cap on requests per peer
- Protocol encryption (MSE/PE: prefer, require, allow or off), DHT, peer exchange, uTP, web seeds,
  UPnP / NAT-PMP and local peer discovery (LSD)
- Trackers added to new downloads (a list, and a list by URL refreshed every 6 hours; not for
  private torrents), an anonymous mode and an embedded HTTP tracker (off by default)
- Tracker settings from qBittorrent's Advanced page: tiers, announce IP and port, concurrent HTTP
  announces, stop timeout, reannounce on address change, HTTPS certificate check
- I2P through a SAM v3 bridge (i2pd or Java I2P): I2P trackers and peers, mixed mode, I2P peer
  exchange, tunnel settings, a persistent `.b32.i2p` address
- An IP blocklist (a URL or a file, P2P/eMule format), banning a peer, an IP, a CIDR block or a range,
  a SOCKS5 proxy (with it set, no torrent traffic of the regular network goes around it); the system
  proxy of HTTP_PROXY and HTTPS_PROXY only when you turn it on, never for seeding through the VPN
- Peer table with qBittorrent's flags and legend, client, TCP or uTP, encryption, progress, relevance,
  the files a peer has, our contribution and, when switched on, the peer's country (DB-IP Lite) and
  host name; add peers by hand
- Availability with a pieces availability bar; HTTP sources (web seeds, a magnet's `ws=`, BEP 17) to add,
  edit and remove; a session Statistics dialog (all-time traffic, waste, disk queue, request
  latency)
- Create a `.torrent` from a file or folder: v1, v2 or hybrid, piece size, trackers in tiers, web seeds,
  source, private, ignore dot files, align files to pieces (v1), cancel while hashing

**Finding and automating**

- Search plugins in qBittorrent's format: install from a file or a link, enable or disable, update from
  the official index; search tabs with filters (names only, seeds, size) and history
- RSS: feed folders and order, read marks, article and torrent links in the article text, back-off for
  failing feeds; rules with smart episode filter, ignore matches for N days, tags, content layout,
  category and folder, clone
  - When you remove an RSS feed, its rules remember the URL. Add that URL again to resume matching that feed
- Watch folders, each with its own folder, category, layout and paused state
  - When archiving, repeated names get a number, for example `sample.torrent.added.1`
- Run a program when a torrent is added or finishes, with all of qBittorrent's parameters
  (`%N %L %G %F %R %D %C %Z %T %I %J %K`); sleep or shut down when downloads finish, with a minute to
  cancel
- E-mail when a download finishes: several recipients, STARTTLS or SSL/TLS, the password kept encrypted
  by Windows (DPAPI), on a Mac with a key from the login keychain
- A local HTTP API with Prometheus metrics, on `127.0.0.1` only and off by default

**Window and behaviour**

- Filter by state, category and tracker (no tracker, tracker error, warning, each site); in Classic also
  by tag and folder, and start, stop or remove everything in a filter
- Search by name or info hash, and with conditions: `size:>1gb`, `ratio:<1`, `added:<7d`, `tag:linux`,
  `-word`
- In Classic: rows in groups (status, category, tracker, folder, day added), sideways scrolling for many
  columns, drag torrents onto a category or a tag, a summary of several selected torrents
- A "Copy" submenu (name, info hash v1 and v2, magnet link, comment, content path), invert selection, a
  second sort column, "Open destination folder"
- Pause the whole session and resume exactly what ran; start paused; a time limit on waiting at exit
- Settings, categories, tags, RSS feeds and rules, the speed schedule and the remote servers in one file, with
  the torrent list and its `.torrent` files if you want a full backup; an import shows what will change first
  and keeps the settings from before
- Lock the window with a password (kept as a PBKDF2 hash); ask before removing, exiting and rechecking;
  speed in the window title; keep the PC awake while seeding
- Mark-of-the-Web on downloaded files, the quarantine mark on a Mac (on by default)
- A log file with rotation; a Peers page in the log with refused addresses

**Left out**: the DLNA media server and mDNS; WebTorrent (WebRTC); the fast extension (BEP 6); I2P DHT
and UDP trackers over I2P; read cache statistics (rqbit has no read cache).

</details>

## Seeding through a VPN

An extra for people who publish torrents of their own and want them to go out only through a VPN. It is a
separate network, **Air** for short, and it is off until you want it:

1. Turn your VPN on.
2. In **Settings → Network**, at the end of the page, switch on **Seed through a VPN**.
3. Pick the VPN's adapter in the list under the switch. No restart is needed.

From then on the add dialog asks whether a torrent is for downloading or for seeding your files through the
VPN. Both stand in one list; if you prefer a tab for each, there is a switch in **Settings → Layout**. To
turn the extra off, remove its torrents first.

Most clients let you *prefer* a network interface. BoltTorrent **binds** every socket of Air to one
adapter: trackers, peers, DNS, DHT and uTP all leave from the adapter's own address with
`IP_UNICAST_IF` set (`IP_BOUND_IF` on a Mac), so the system has no other route to pick. When the adapter
disappears or changes its address, seeding stops within a second and comes back by itself when the adapter
does. Downloads run in an engine session of their own and go on:

| | **Regular network** | **Air** — seeding through a VPN |
| --- | --- | --- |
| For | Everything a torrent client does: `.torrent`, magnet or http link, a queue, seeding up to a ratio | Seeding your own files, for example a release you published |
| Network | Your regular connection, with DHT, PEX, UPnP / NAT-PMP, LSD and optional I2P or SOCKS5 | Only the adapter you pick, with a kill switch. DHT and uTP off by default |
| Files | Written only to the download folder; never touches Air's files | Checked before seeding starts and opened read-only; nothing is ever downloaded |
| If the VPN drops | Carries on | Stops at once, no announces, resumes on its own |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/killswitch-dark.gif">
  <source media="(prefers-color-scheme: light)" srcset="docs/media/killswitch-light.gif">
  <img alt="The VPN goes away and comes back: Air stops at once and marks the gap on its graph, downloads go on, then Air resumes by itself" src="docs/media/killswitch-light.gif" width="100%">
</picture>

<div align="center"><sub>The VPN drops: Air stops and the gap is marked on its graph, downloads go on, and Air resumes when the adapter is back</sub></div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/story-dark.gif">
  <source media="(prefers-color-scheme: light)" srcset="docs/media/story-light.gif">
  <img alt="Three steps: add a torrent, download it on your regular connection, seed it only through your VPN adapter" src="docs/media/story-light.gif" width="100%">
</picture>

<div align="center"><sub>Add a torrent, download it on your regular connection, seed it only through your VPN</sub></div>

- **Air health** says why seeding runs or stands: the adapter, the port, incoming peers, trackers and the
  last day by the hour
- Air never uses LSD, UPnP, NAT-PMP, I2P, the proxy or web seeds: that traffic would not go through the
  adapter
- Seeding your own release to a private tracker: download the `.torrent` **from your own upload's page**
  after you publish, because that copy carries your personal key. BoltTorrent verifies the pieces and
  reports a complete source (`left=0`) to the tracker
- What exactly is promised, and how it is done: [What is guaranteed](#what-is-guaranteed)

## A closer look

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/details-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/details-light.png">
        <img alt="A download's details: piece map, numbers and its ratio limit" src="docs/media/details-light.png">
      </picture>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/gate-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/gate-light.png">
        <img alt="Adding a torrent with seeding through a VPN on: what to do, the network, the folder and the files" src="docs/media/gate-light.png">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center"><sub>A download's details</sub></td>
    <td align="center"><sub>Adding a torrent (with seeding through a VPN on)</sub></td>
  </tr>
  <tr>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/health-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/health-light.png">
        <img alt="Air health: the adapter, the port, incoming peers, trackers and the last day by the hour" src="docs/media/health-light.png">
      </picture>
    </td>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/fixes-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/fixes-light.png">
        <img alt="What to fix: every problem in one list, each with a button" src="docs/media/fixes-light.png">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center"><sub>Air health: why seeding through the VPN runs or stands</sub></td>
    <td align="center"><sub>What to fix: one list, a button for each</sub></td>
  </tr>
  <tr>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/stats-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/stats-light.png">
        <img alt="Statistics: traffic per day, records, the hours of the week" src="docs/media/stats-light.png">
      </picture>
    </td>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/awards-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/awards-light.png">
        <img alt="Awards: achievements with their progress" src="docs/media/awards-light.png">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center"><sub>Statistics</sub></td>
    <td align="center"><sub>Awards</sub></td>
  </tr>
  <tr>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/search-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/search-light.png">
        <img alt="Search across Torznab indexers and search plugins, results sorted by seeders" src="docs/media/search-light.png">
      </picture>
    </td>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/rss-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/rss-light.png">
        <img alt="RSS feeds with auto-download rules" src="docs/media/rss-light.png">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center"><sub>Search: indexers and plugins</sub></td>
    <td align="center"><sub>RSS with download rules</sub></td>
  </tr>
  <tr>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/settings-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/settings-light.png">
        <img alt="Settings: a line on what each group is for, the list On this page on the right, a ? beside each technical term, Changed by you in the menu" src="docs/media/settings-light.png">
      </picture>
    </td>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/appearance-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/media/appearance-light.png">
        <img alt="Appearance: a live preview of the window, theme presets, accent, fonts, density" src="docs/media/appearance-light.png">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center"><sub>Settings that explain themselves</sub></td>
    <td align="center"><sub>Appearance with a live preview</sub></td>
  </tr>
</table>

## Install

1. Download the latest release from the [Releases](../../releases) page. `bolttorrent-setup.exe` installs
   BoltTorrent for your user only (no administrator rights), with a Start menu shortcut and an entry in
   **Settings → Apps**. A portable `.zip` is there too.
2. Run BoltTorrent. On first start it asks for a look and writes `%APPDATA%\bolttorrent\config.toml`, with
   comments.
3. If Windows asks about the firewall, allow it: then other peers can connect to you.
4. Drop a `.torrent` on the window, or paste a magnet or http link with Ctrl+V.

Seeds and settings live in `%APPDATA%\bolttorrent` and survive updates and uninstalling.

### On a Mac

1. Check **Apple menu → About This Mac**. Download [Apple silicon (arm64)](../../releases/latest/download/bolttorrent-macos-arm64.dmg)
   for an Apple M-series chip or [Intel (x86_64)](../../releases/latest/download/bolttorrent-macos-x86_64.dmg)
   for an Intel processor. Open the disk image and drag BoltTorrent into **Applications**.
2. Open it. The app is not notarized by Apple yet, so macOS stops the first start: open **System Settings →
   Privacy & Security** and press **Open Anyway**.
3. If macOS asks, let BoltTorrent accept incoming connections and find devices on the local network: the
   second is for opening the port on your router.

The red button only hides the window: BoltTorrent goes on working, a click in the Dock brings the window
back, ⌘Q quits. Seeds and settings live in `~/Library/Application Support/BoltTorrent`. To remove the app,
quit it and drag it to the Trash.

### Recovering your torrent list

If `seeds.json` is missing or damaged and the data folder contains a readable `seeds.json.bak`,
BoltTorrent offers to restore it at startup. The dialog shows the backup date and task counts by
network. When the original entries can still be read, it also shows how many tasks differ.

* **No** closes the app without restoring anything. This is the default.
* **Yes** keeps any damaged original as `seeds.json.damaged-…`, restores the list and engine
  settings and starts the app. Old tasks and automated actions may return. Downloaded files are
  stored separately.

If the app stopped during a **file move**, reconnect both drives and start BoltTorrent. Before
downloads start, BoltTorrent checks the files against its journal in `moves`. If the new folder
had yet to be saved, verified files return to the original folder. If a drive or an expected file
has been replaced, startup stops and the journal stays available for another attempt.

> [!NOTE]
> The files have no Windows code signature yet, so SmartScreen may stop the first start: **More info →
> Run anyway**. Every release has `SHA256SUMS.txt`, and
> `gh attestation verify bolttorrent-setup.exe --repo Piwqust/BoltTorrent` shows that the file was built by this repository.

### The installer

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/setup-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/media/setup-light.png">
  <img alt="The installer when BoltTorrent is already installed: repair or uninstall, the options, what it put on this computer and what it leaves as is" src="docs/media/setup-light.png" width="560">
</picture>

`bolttorrent-setup.exe` is one file with the program inside. Run it again at any time: it updates an
older version, repairs the installed files and shortcuts, changes the options (start with Windows,
a desktop shortcut, opening `.torrent` files and magnet links) or uninstalls. It lists what it changes
on the computer and what it leaves alone. Uninstalling keeps your list and settings unless you tick
**Also delete my list and settings**; then they go to the Recycle Bin. It does not install over a
newer version unless told to (`--force`).

For scripts: `bolttorrent-setup.exe --install --quiet` (also `--repair`, `--uninstall`, `--autostart on|off`,
`--desktop-shortcut on|off`; `--help` lists everything and the exit codes).

## Updates

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/update-dark.gif">
  <source media="(prefers-color-scheme: light)" srcset="docs/media/update-light.gif">
  <img alt="Settings, General, Updates: BoltTorrent finds a new version, downloads it, shows what is new and restarts as the new version" src="docs/media/update-light.gif" width="100%">
</picture>

BoltTorrent keeps itself up to date from this page's [Releases](../../releases). It looks twice a day, downloads a
new version in the background and shows what is new in it. The restart takes about ten seconds; your list,
settings and torrents stay, and seeding carries on by itself.

You choose how much of that happens alone, in **Settings → General → Updates**:

| | What BoltTorrent does |
| --- | --- |
| **Install** (the default) | Downloads a new version and installs it when you quit, or while BoltTorrent sits in the tray with nothing downloading |
| **Tell me** | Says that a version is out; you press the button |
| **Don't check** | Never looks by itself; the button still does |

- **Signed.** Each release carries a signature (Ed25519) made with a key that only the maintainer has. A file
  that does not match it is never run.
- **Safe to fail.** If the new files cannot be put in place, the old ones come back and the old version starts again.
- **Regular network.** The check and the download never go through the adapter of
  [VPN seeding](#seeding-through-a-vpn).
- A portable copy and the Mac app only tell you about new versions: replace the files yourself.

How it works inside, and how a release is made: [docs/RELEASING.md](docs/RELEASING.md).

## System requirements

- Windows 10 or Windows 11, 64-bit (x64)
- A graphics adapter with Direct3D 11 (the window is drawn on the GPU); the Mica backdrop needs
  Windows 11 22H2 or later
- Or a Mac with macOS 13 or later, Apple silicon or Intel
- For seeding through a VPN: any network adapter with an address, for example a WireGuard or OpenVPN one
- Optional: Python 3.9+ for search plugins; an I2P router (i2pd or Java I2P) for I2P

## Adding a torrent

Drop a `.torrent` on the window, press **Add** (Ctrl+O) or paste a link. The window that opens shows the
download folder, the free space, a checkbox per file, the ratio limit and *Start now*.

With [seeding through a VPN](#seeding-through-a-vpn) on, it first asks what to do: download, or seed your
own files through the VPN (dropped on the left half of the window, a `.torrent` is for the first, on the
right half for the second). For seeding it asks for the folder with your files and shows at once whether
every file is there and has the right size.

A magnet or http link is looked up in the network it goes to: for a download the regular one, for VPN
seeding the adapter (without the adapter such a link cannot be opened).

## Configuration

Almost everything is set in the window (**Ctrl+,**). The few things that need a restart live in
`%APPDATA%\bolttorrent\config.toml` (or your own file: `bolttorrent.exe --config D:\bolttorrent\config.toml`),
on a Mac in `~/Library/Application Support/BoltTorrent/config.toml`:

```toml
# Air, seeding through a VPN: everything here goes through the adapter
interface = "TorrentVPN"   # the adapter's name, until you pick one in Settings → Network
listen_port = 0            # Air's incoming port on the adapter's address; 0 picks a free one
# announce_port = 50122    # if the port is seen outside under another number
dns = ["1.1.1.1"]          # DNS for tracker names, queried through the adapter

# The regular network
intake_listen_port = 0     # its incoming port; 0 picks a free one, UPnP asks the router to open it

quiet_upload_kib = 256     # upload cap in Quiet mode, KiB/s
# peer_id_prefix = "-qB4650-"   # exactly 8 characters, if a tracker rejects rqbit's id
# data_dir = "D:\\bolttorrent"     # where the list and history live
```

## What is guaranteed

For **Air** ([seeding through a VPN](#seeding-through-a-vpn)), every byte goes through the adapter:

| What | How |
| --- | --- |
| Outgoing sockets (trackers, peers, DNS) | Bound to the adapter: its IP as the source address plus `IP_UNICAST_IF` (`IP_BOUND_IF` on a Mac), so no other interface can carry them |
| Incoming connections | Listened for on the adapter's address only, never `0.0.0.0` |
| Tracker names | Resolved by BoltTorrent's own DNS client through the adapter; the system resolver is not used |
| Magnet and http links | Only inside Air's live session: trackers, DHT and the http fetch all go through the adapter |
| DHT and uTP | Off by default; when on, bound to the adapter. LSD, UPnP, NAT-PMP and I2P are never used |
| Adapter lost or its IP changed | Checked every second. Air's session stops, its port closes, no announces; it restarts by itself when the adapter is back |
| Air files | Read-only storage and no downloading for every Air torrent. A hash mismatch is an error, and nothing is reported to the tracker |

And for both networks:

| What | How |
| --- | --- |
| Downloaded files | Written only to the chosen download folder. Deleting a download with its files never touches Air's files |
| Player and API | A server on `127.0.0.1` only: a random token in the player's paths; the API is opt-in and checks `Host` |
| Web UI | Off by default. Connections that arrive on Air's adapter are closed at once; its port is forwarded only on the regular network |
| App traffic | Updates, e-mail, RSS, search plugins and DynDNS use the regular network; nothing new is bound to Air's adapter |
| Restart | BoltTorrent restores the list itself: nothing starts before it has its network, storage and place in the queue |

## Keyboard

| Keys | Action |
| --- | --- |
| Ctrl+1 / Ctrl+2 | Torrents / Statistics (the tabs in their order) |
| Ctrl+P | Command palette |
| Ctrl+O, Ctrl+V | Add a torrent, paste a link |
| Ctrl+F, Ctrl+K, Ctrl+R | Find in the list, search, RSS |
| Ctrl+L, Ctrl+, | Log, settings |
| ↑ ↓, Enter, Space, Del | Move in the list, open details, pause or resume, remove |
| Ctrl+A, Ctrl+Shift+A | Select all, invert the selection |
| Shift+↑ / Shift+↓, Shift+click | Extend or shrink a range from its starting row |
| Ctrl+click | Add a row to the selection or remove it from the selection |
| Ctrl+Shift+N | Create a `.torrent` |
| Ctrl+Shift+Q | Quiet mode |
| Ctrl+Shift+M | Mini window |
| Ctrl+Alt+L | Lock the window |

On a Mac it is ⌘ instead of Ctrl, ⌥ instead of Alt and ⌫ instead of Del. Quiet mode is ⇧⌘D there, since
⇧⌘Q logs out. The menu bar shows the key of every command.

## Web UI and local API

The **Web UI** (Settings → Access) speaks qBittorrent's WebAPI v2, so qBittorrent clients and tools
connect to it as they would to qBittorrent 5.3.1; it also has a built-in page of its own.

`torrents/trackers` returns full tracker URLs with personal keys, as qBittorrent does, so a client can send
them back. The window, the logs and the built-in page show them masked (`bolttorrent_masked_url`). Send the full
address in `origUrl` (or `url`) for `torrents/editTracker` and in `urls` for `torrents/removeTrackers`. A masked
address works only if it identifies one tracker on each matching torrent. An ambiguous address returns HTTP 409.
Use a full URL for `newUrl`.

`POST torrents/replaceTrackers` with `hashes` (or `all`), `from` and `to` replaces the start of tracker URLs in
many torrents at once and keeps the rest of each URL with its key, e.g. `from=http://tracker.example` and
`to=https://tracker.example`. The list is saved once. The answer counts the changed torrents and URLs and lists
the torrents that kept their trackers, with the reason.

`POST torrents/deleteFiles` with `hash` and `id` (file ids joined with `|`, as in `torrents/filePrio`) deletes these
files from the disk and keeps seeding the rest. They go to the Recycle Bin or are deleted for good, as the setting for
removed files says. The answer has the number of `deleted` files and lists those `kept` on the disk, with the reason.
A request for every file of a torrent, a file another torrent uses or a file seeded through the VPN returns HTTP 409
and deletes nothing. In `torrents/files` a deleted file has `bolttorrent_deleted: true`; `torrents/filePrio` with a
priority above 0 downloads it again.

`app/exportSettings` returns the file of Settings → General → Export settings, without passwords. `parts`
takes any of `settings`, `categories`, `tags`, `rss`, `schedule`, `webui`, `remotes` and `torrents`,
separated by commas; all but the torrents when it is missing. `POST app/importSettings` takes such a file as
multipart form data (up to 64 MB) with the same `parts`, `secrets=true` for the passwords in it and
`folders`, a JSON object of folders in the file and the ones here. `preview=true` returns what would change
and changes nothing.

`torrents/info` and `sync/maindata` include `tracker_status` (`working`, `updating`, `not_working`, `not_contacted` or
`disabled`), `trackers_working` and `tracker_msg`. One working tracker is enough for `working`. The message
shows a warning from a working tracker or, if all failed, the first error.

The same two answers have `stop_reason` beside qBittorrent's `state`, one word for why a torrent is stopped:

| `stop_reason` | The torrent |
| --- | --- |
| `limit` | reached its share limit (`max_ratio`, `max_seeding_time` or `max_inactive_seeding_time`) |
| `user` | was paused by hand |
| `pause_all` | was paused together with all the others |
| `session` | waits for the paused session |
| `low_disk` | has too little free space on its disk |
| `partial_files` | has only part of its files in the folder chosen for it |
| `queue` | waits its turn in the queue |

It is empty for any other torrent. `torrents/start` never asks a question. A torrent named in `hashes` that stopped
at its limit seeds on without limits, unless the same call also starts a paused one. `hashes=all` leaves torrents at
their limits stopped.

`log/main` with `hash` (a torrent's info hash), `peer` (`ip:port`, or an address alone for all its ports), or both
returns that torrent's or peer's log instead of the application log. The entries keep qBittorrent's fields and add
`bolt_topic` (`tracker`, `dht`, `peer`, `ban`, `piece` or `torrent`), `bolt_peer` and `bolt_hash`. They hold tracker
names only, never keys. The log is kept in memory: up to 900 entries per torrent and 50,000 in all.

`POST torrents/searchDht` with `hashes` (or `all`) looks for peers in the DHT at once, without announcing to
trackers. For each torrent the `result` is `started`, `running`, `too_soon` (with `wait_secs`; one search every
20 seconds), `too_many`, `no_nodes`, `not_searching` or `refused` with a `reason`. Private torrents and those in Air
are always refused. When a search ends, its entry in `log/main?hash=` has `bolt_found` and `bolt_new`: how many peers
it found and how many of them the torrent did not know. `bolt_dht` in `transfer/info` and in the `server_state` of
`sync/maindata` holds the DHT's nodes, buckets, searches and traffic, for downloads and Air apart.

The **local HTTP API** (also Settings → Access, off by default) listens on `127.0.0.1:3030` and keeps
rqbit's paths:

```text
GET  /torrents                         GET  /stats
GET  /torrents/{hash}                  GET  /metrics            (Prometheus)
GET  /torrents/{hash}/stream/{file}    Range supported, for players and seeking
GET  /torrents/{hash}/playlist         GET  /torrents/playlist
POST /torrents                         body: magnet, http link or path to a .torrent; downloaded on the regular network
POST /torrents/{hash}/pause|start|forget|delete
```

Requests with a foreign `Host` header, or sent by a web page (`Origin`, `Sec-Fetch-Site`), are refused.

### A remote qBittorrent

BoltTorrent can also be the window of a qBittorrent on another computer (4.1 or later, 5.x included, or
another BoltTorrent with its Web UI on). Open File → **Remote qBittorrent…** in Classic, Settings → Access,
or "Remote qBittorrent" in the command palette (Ctrl+P). Enter the address of its Web UI, such as
`http://192.168.1.20:8080` or `https://example.com/qbittorrent/`, then the user name and password, or an API
key if it is qBittorrent 5.2 or later. Once a server is saved, Tablo's title bar has a button for it.

- The page shows the server's torrents with their progress, speeds, ratio and time left, its totals, and the
  files, trackers and peers of the selected torrent. Search, sorting and filters work as in the local list.
- The buttons and the right-click menu start, stop, force start, check, reannounce and remove torrents, and
  set their speed limits, category, tags and place in the queue. Removing asks first. The files stay on the
  server unless you tick the box that deletes them.
- "Add" sends magnet links, http links and .torrent files. You can also drop files on the page or paste links
  with Ctrl+V. The save folder is a folder of the server.
- Everything on this page happens on the server. "Back to this computer" returns to your own torrents in one
  click. Requests go over the regular network, never through Air's adapter.
- HTTPS certificates are always checked. If the server made its own certificate, BoltTorrent shows its
  SHA-256 fingerprint and connects only after you agree to that certificate. If it changes, you are asked again.
- Plain `http://` to an address outside this computer and the local network gets a warning, because the
  password then travels unprotected.
- "Remember the password" keeps it encrypted in `remotes.json` in the data folder, with Windows DPAPI or, on a
  Mac, with a key from the login keychain. Untick it and you are asked at every connection.
- The page asks the server only while you are looking at it, and only for what changed since the last answer.

## Build from source

You need Rust (MSVC toolchain), Visual Studio 2022 Build Tools with the Windows SDK, and CMake on
`PATH`.

```powershell
cargo build --release -p bolttorrent-desktop    # target\release\bolttorrent.exe
# dist\bolttorrent-setup.exe, the installer with the exes inside
powershell -ExecutionPolicy Bypass -File tools\make-setup.ps1
```

If the linker fails with `LNK1104` (the path to `target` is too long), use a short one:
`$env:CARGO_TARGET_DIR = "C:\sb-target"`.

On a Mac you need Xcode 26 or later and Rust:

```sh
tools/mac/build.sh            # dist/mac/BoltTorrent.app for this Mac
tools/mac/build.sh --dmg      # a disk image for this Mac (add --arch arm64 or --arch x86_64 to choose)
tools/mac/install.sh          # puts the app into /Applications and starts it
```

`tools/mac/identity.sh` makes a signing certificate of your own, once: with it macOS keeps the
permissions you gave the app when you build it again.

Tests (none of them open a window on screen):

```powershell
cargo test -p bolttorrent-core -p bolttorrent-services -p bolttorrent-desktop -p bolttorrent-setup -p bolttorrent-winint
cargo clippy --release --all-targets -- -D warnings
```

`bolttorrent.exe --demo` runs the window on a demo engine with believable data and no network.
`tools\readme-media.ps1` renders every picture and animation in this README from it, off screen. See
[CONTRIBUTING.md](CONTRIBUTING.md) for the rest.

<details>
<summary><b>Repository layout</b></summary>

| Path | What lives there |
| --- | --- |
| `crates/librqbit` and its neighbours | rqbit 9.1.0 with BoltTorrent's changes (listed in `NOTICE`) |
| `crates/dualstack_sockets` | Binding sockets to one adapter, on Windows and on macOS |
| `crates/i2p_sam` | The SAM v3 client for I2P |
| `crates/upnp` | UPnP and NAT-PMP port forwarding (the regular network only) |
| `crates/bolttorrent_core` | The engine: the regular network's session (`Intake` in the code), the adapter-bound session of VPN seeding with its kill switch (`Air`), queue, share limits, history, journal |
| `crates/bolttorrent_services` | App settings, updates, RSS, Torznab search and search plugins, the local server, Web UI and WebAPI v2, watch folders, notifications, the integration with Windows and macOS; `bolttorrent-sign`, which signs a release |
| `crates/bolttorrent_desktop` | The window (`bolttorrent.exe`, `BoltTorrent.app`) on GPUI and GPUI Kit, the tray, the Mac's menu bar, single-instance IPC |
| `crates/bolttorrent_setup` | The installer (`bolttorrent-setup.exe`): install, update, repair, change, uninstall |
| `crates/bolttorrent_winint` | Windows integration in the user's registry, shared by the app and the installer |
| `crates/bolttorrent` | The first, older window (`bolttorrent-classic.exe`) |
| `tools` | The installer's and the releases' scripts, off-screen pictures and films of the window, the icon and trophy generators; `tools/mac` builds, signs and installs the Mac app |

</details>

## FAQ

**Is BoltTorrent legal to use?**
BoltTorrent is a general-purpose BitTorrent client, like qBittorrent or Transmission. BitTorrent is a
file-transfer protocol; share what you have the right to share: your own work, openly licensed media,
Linux images and the like.

**Do I need a VPN?**
No. BoltTorrent downloads and seeds on your regular connection like any torrent client.
[Seeding through a VPN](#seeding-through-a-vpn) is an extra that stays off until you turn it on.

**Does seeding through a VPN work with my VPN?**
It works with any adapter Windows lists in Network Connections that has an address: WireGuard,
OpenVPN (Wintun or TAP), Tailscale and other VPN or tunnel adapters. On a Mac those are the `utun`
interfaces the VPN app makes. BoltTorrent does not configure the
VPN; it only refuses to seed through anything else.

**What happens when the VPN disconnects?**
Air's session stops within a second: its sockets close, its port closes and nothing is announced.
Downloads go on over your regular connection. When the adapter comes back, Air resumes by
itself; the gap is hatched on the graph.


**Is it a fork of qBittorrent?**
No. The engine is a fork of [rqbit](https://github.com/ikatson/rqbit), written in Rust; the window is
native, drawn with GPUI. BoltTorrent follows qBittorrent's features and Web API so the same tools work
with it.

**macOS or Linux?**
macOS, yes: [the same program as a Mac app](#on-a-mac). Linux, not now: binding to an adapter and
everything around the window are written for each system separately.

**Does it collect any data?**
No telemetry. Besides BitTorrent traffic, BoltTorrent asks GitHub twice a day whether a new version is out
(GitHub sees your address and the version you run; **Settings → General → Updates → Don't check** switches it
off) and reaches the network for things you turn on: RSS feeds, search, tracker lists by URL, the peer
country database, e-mail, DynDNS.

**Why does Windows warn about the installer?**
BoltTorrent has no paid code-signing certificate yet, and SmartScreen warns about every new file without one.
Press **More info → Run anyway**, or check the file first: [Install](#install) says how. Updates do not ask
again: BoltTorrent checks their signature itself.

## Credits

- [rqbit](https://github.com/ikatson/rqbit) by Igor Katson — the BitTorrent engine BoltTorrent is built on
  (Apache-2.0)
- [GPUI](https://github.com/zed-industries/zed) by Zed Industries and
  [GPUI Kit](https://github.com/longbridge/gpui-kit) by Longbridge — the window (Apache-2.0)
- [with icons](https://github.com/withevergrow/withicons) (line and solid, MIT) in the window and the installer;
  GPUI Kit's own [Lucide](https://lucide.dev) icons (ISC)
- The [Inter](https://rsms.me/inter/) typeface by Rasmus Andersson (SIL Open Font License 1.1)
- [DB-IP](https://db-ip.com) "IP to Country Lite" for peer countries (CC BY 4.0), downloaded at run time
  when switched on
- qBittorrent, whose features and Web API BoltTorrent follows

Third-party licences are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## License

GPL-3.0-or-later. You may use, change and share BoltTorrent; a changed version you share stays under the
same licence, with its source code. Versions up to 2.4.1 were released under Apache-2.0, and the engine crates
that come from rqbit stay under it ([LICENSE-APACHE](LICENSE-APACHE)). The name and the logo are not part of
the licence: a changed version needs its own. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
