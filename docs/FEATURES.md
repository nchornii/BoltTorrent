# What BoltTorrent can do

[Back to the README](../README.md)

Everything the program does, by the task you have. BoltTorrent follows qBittorrent 5.3.1 feature by feature; what it
leaves out is [at the end](#what-is-left-out).

**Torrents:** [Adding](#adding-a-torrent) · [Ordinary files](#downloading-ordinary-files) ·
[While it downloads](#while-it-downloads) · [Queue and speed](#queue-and-speed) · [Seeding](#seeding) ·
[Sharing your own files](#sharing-your-own-files) · [Files and checks](#files-and-checks) ·
[Categories and tags](#categories-and-tags)<br>
**Finding:** [Search](#search) · [RSS](#rss) · [Doing things by itself](#doing-things-by-itself)<br>
**Looking:** [The list](#the-list) · [Details](#the-details-of-a-torrent) ·
[When something is wrong](#when-something-is-wrong) · [Statistics and awards](#statistics-and-awards)<br>
**Around it:** [Moving from qBittorrent](#moving-from-qbittorrent) ·
[From a phone or another program](#from-a-phone-or-another-program) · [Network](#network) · [Privacy](#privacy) ·
[Window](#the-window) · [Settings and backup](#settings-and-backup) · [On a Mac](#on-a-mac)<br>
**Reference:** [Keyboard](#keyboard) · [System requirements](#system-requirements) ·
[What it connects to](#what-it-connects-to) · [What is left out](#what-is-left-out)

## Adding a torrent

Drop a `.torrent` on the window, press **Add** (Ctrl+O) or paste a link (Ctrl+V). The window that opens shows the
torrent's name and size, the download folder, one line with the other options, and the files. Enter starts the download.

- `.torrent` files, magnet links and http(s) links. A magnet link can be downloaded without waiting for its file list
- Several at once: files dropped together, pasted links and whatever comes while the window is open stand in one list,
  with one folder and one **Download** button
- Tick files one by one, or whole folders. Ctrl+F finds files by a part of the name, a mask (`*.mkv`, `episode 0?`) or
  `/regex/`, and **Only these** ticks what it found
- Rename files, folders and the download's own folder before it starts
- The folder menu has your last ten folders and those of your categories, with the free space on each drive. The last
  folder is remembered
- You are told before the start how much space the ticked files lack, whether the drive is connected, whether the folder
  can be written to, and which files are in it already
- Options as in qBittorrent: add paused, stop once the file list is there or the files are checked, first in the queue,
  skip the hash check, content layout (original, with a subfolder, without one), file names left out by mask
- A torrent that is in the list already is shown there, and its new trackers are added to it with one button
- With BoltTorrent in the tray, a link you click brings up the add dialog alone, in a small window of its own
- The add dialog can be switched off (Settings → Downloads): then a torrent is added at once with your settings
- `.torrent` files and magnet links open in BoltTorrent, if you want
- Magnet links with `so=`, `ws=` and `x.pe=`; BitTorrent v2 and hybrid torrents (BEP 52)

With [seeding through a VPN](VPN.md) on, the window first asks what to do: download, or seed your own files through the
VPN. A `.torrent` dropped on the left half of the window is for the first, on the right half for the second.

## Downloading ordinary files

A link to a file that is not a torrent (`.zip`, `.mp4`, an installer) downloads too, in the same list.

- Several at once, and the rest wait their turn. They are counted apart from the torrents
- After a pause it goes on where it stopped, if the server allows it. After a broken connection it tries again by itself
- It uses the same adapter, proxy and download limit as your downloads
- The finished file stays in the folder you chose. The Web UI, the local API and RSS rules know torrents only and do not
  see these files
- A link to a web page does not pass for a torrent: the add dialog says what it is and opens the page

## While it downloads

- Watch a video or listen to audio before it is complete: the pieces it needs come first, seeking works, and there is an
  `.m3u8` playlist for VLC and similar players
- Sequential order, or first and last pieces first
- Each file can be skipped or have a normal or high priority
- Unfinished files can stay in a folder of their own and can have the ending `.!qB` or one of yours
- Parts of files you did not choose can be kept in one folder of their own, so a torrent's folder has only your files
- Finished downloads can move to another folder, all together or file by file as each is complete
- Disk space can be reserved for whole files. Skipped files take no space
- When a drive has less than 2 GB left, its downloads pause, and go on once there is room. The limit is yours to set
- Copies of `.torrent` files on adding and on completion

## Queue and speed

- A number of downloads at once, a number of seeds at once, and a cap on all active torrents together. Slow torrents can
  be left out of the count
- Drag a download to its place in the queue, or move it with Alt+↑ and Alt+↓. Every waiting one says its place, such as
  “2nd in line”
- **Force start** runs a torrent past the queue
- Upload and download limits for everything, for a category and for one torrent; peer limits for everything and for one
  torrent
- The ready-made speeds of the menus are yours to edit, for download, for upload and for the limits of one torrent; “Other…”
  sets a speed you type once
- **Quiet mode**: one switch caps the upload, and the download too if you give it a limit, so that games and calls keep
  the network
- Other limits on a schedule, by hours and days
- What the limits count: uTP, peers on your local network, protocol overhead
- Upload slots, and a cap on requests per peer
- **Peers a torrent remembers** (Settings → Network → Peers), 50 unless you change it: those it exchanged data with. One that
  drops off is connected to again without waiting for a tracker, while seeding too, and after a restart all of them at once
- **Look for more peers when a download is slow** (Settings → Network): one that gets less than its share while the channel has
  room tries the peers it knows and asks the DHT, and its trackers as soon as they allow it. The torrent's log says when

## Seeding

- Limits by ratio, by seeding time and by time without upload: for everything, for a category or for one torrent. **Don't
  seed** is a choice too
- What happens at the limit: stop, remove, remove with the files, or super seeding (BEP 16)
- Resuming a torrent that has reached its limit asks first: seed without a limit, change it, or leave it stopped
- **Rarest downloads first** (Settings → Queue and seeding): when more downloads are finished than may seed at once, the
  places go to those with the fewest seeds per downloading peer
- **Read cache** (Settings → Advanced), for seeding from a hard disk to many peers. Off by default: an SSD needs none
- Copies that grow: from its first copies to thousands, a torrent goes from Sprout to Tree, Grove, Forest and Taiga. Its
  details say what comes next and roughly when
- Your own files, only through the VPN: [Seeding through a VPN](VPN.md)

## Sharing your own files

- With a friend, by link: drop a folder or a file on the window or press **Share a folder or file…** (Ctrl+Shift+N),
  then Enter, and copy the link. The files stay where they are and are seeded from there
- For a tracker, a `.torrent`: v1, v2 or hybrid, piece size, trackers in tiers, web seeds, comment, source, private,
  without dot files, files aligned to pieces (v1). It can be cancelled while it is hashing
- An embedded HTTP tracker, for your own torrents at home or among friends. Off by default

## Files and checks

- Rename a torrent in the list, its files and its folders
- **Move files…** takes a torrent to another folder or drive
- **Use existing folder…** points a torrent at a folder that already has its files, under any name. They are checked by
  reading only, and nothing in the old folder is touched
- Delete some files of a torrent from the disk and go on seeding the rest
- Check a whole torrent again, or only the files you pick: one film of a huge torrent is checked quickly. BoltTorrent
  offers to cut off what is extra at the end of a file
- **Mark as complete…** starts seeding a download whose files you copied in yourself, without a full check. Each piece is
  checked before it is first sent
- A torrent that was complete is never downloaded again unless you say so. When its files are not found, it stands and
  says where it looked
- Checks wait their turn. How many run at once is a setting (1 to 4), and **Check first** moves one up
- Every download can be checked once more when it completes (Settings → Downloads)
- Seed at once after a start and check each piece on its first upload (Settings → Advanced). Off by default
- **Remove** takes a torrent off the list and keeps its files. It can be brought back for ten minutes: **Bring back** in
  the note, or Ctrl+Z
- With **Delete the files too** ticked, the files go to the Recycle Bin (on a Mac, the Trash) or are deleted for good, as
  you choose in Settings → Downloads. On a new install it is the bin. BoltTorrent cannot undo this, and files that another
  torrent uses stay
- **Free up space**: click the free space at the bottom of the window. What you downloaded is listed biggest first, or
  longest without uploads. Tick what can go, then delete it or move it to another disk
- Downloaded files get the Mark of the Web, on a Mac the quarantine mark, so the system checks them before opening. On by
  default

## Categories and tags

- A category has a folder of its own, and if you want its own share limits, speed limits, tags and folder for unfinished
  files
- A category can take new torrents by their name or files, such as “podcast” or `*.mkv`
- Automatic management: a download lies in its category's folder and moves along when the category changes
- Tags, as many as you like. In Classic, drag torrents onto a category or a tag

## Search

- Works from the first minute: with no source of your own it looks in the Internet Archive for old films, music, books
  and programs, without Python or Jackett
- **Where to search…** holds every source with a switch for each: the Internet Archive, search plugins, your Jackett or
  Prowlarr (Torznab)
- Search plugins in qBittorrent's format, from a file, a link or the official index. They need Python 3.9 or later
- Results of all sources in one table, each as soon as it answers. A result you already have says so: “In the list”,
  “Downloading · 42 %”
- Search tabs, history, and filters: names only, seeds, size, category
- **Download new episodes** on a result makes the next ones download by themselves

## RSS

- RSS and Atom feeds in folders, with read marks and the article's links. A feed that fails is asked less and less often
- Rules that download by themselves: words, wildcards or regex, episode filters, a smart filter that takes each episode
  once, “ignore matches for N days”, category, folder, tags, content layout. A rule can be copied
- Rules read as words and have a switch each. While you change one, you see what fits it
- **Download new episodes** on an item fills in the series, the first episode and the quality for you
- Rules are imported and exported in qBittorrent's format
- **Change the address…** moves a feed and keeps its items and rules. If you remove a feed, its rules remember the
  address: add it again, and they go on

## Doing things by itself

- Watch folders: a `.torrent` that turns up there is added. Each has its own folder, category, layout and “start paused”.
  Afterwards the file is renamed to `.added` (a repeated name gets a number, `sample.torrent.added.1`) or deleted
- When everything is downloaded: quit BoltTorrent, sleep or shut down, with a minute to cancel
- Notifications about added and finished torrents, errors and the VPN, with or without a sound
- An e-mail when a download finishes: several recipients, STARTTLS or SSL/TLS
- A program of yours when a torrent is added or finishes, with all of qBittorrent's parameters
  (`%N %L %G %F %R %D %C %Z %T %I %J %K`)
- The computer can be kept awake while something downloads or seeds
- Quitting waits for the trackers to be told, no longer than you allow (Settings → Advanced)

## The list

- Downloads and seeds in one list. With seeding through a VPN on, each can have a tab of its own (Settings → Layout)
- Filters by state, category and tracker (none, error, warning, each site); in Classic also by tag and folder. There you
  can start, stop or remove everything in a filter
- The search box takes a name, an info hash and conditions:

  | Condition | Finds |
  | --- | --- |
  | `size:>1gb` | larger than 1 GB |
  | `ratio:<1` | ratio under 1 |
  | `added:<7d` | added in the last 7 days |
  | `tag:linux`, `cat:films` | with this tag, in this category |
  | `tracker:example`, `folder:films` | with this in the tracker or the folder |
  | `state:`, `progress:`, `down:`, `up:` | by state, progress and speed |
  | `-word` | without this word; the minus works before a condition too |

- Rows or a table, a click apart over Tablo's list, the columns you choose, and a second column to sort by. Tablo's table is grouped by state; in Classic
  you choose: status, category, tracker, folder or day added
- Rows keep their places while the pointer moves over the list
- Select several torrents: the details sum them up, and the commands act on all of them
- Type the beginning of a name to go to that torrent
- Pause, start and check answer at once, also while the engine is busy: the row says “Pausing…”, “Starting…” or “Will be
  checked”, and what has not begun can be taken back
- **Pause all** stops everything, and **Resume all** starts only what it stopped. The whole session can be paused too, and
  BoltTorrent can start with everything paused
- Copy the name, info hash v1 and v2, magnet link, comment or path

## The details of a torrent

- Time left, speed, folder and files first; pieces and technical facts last
- Files with progress and priority, sorted by any column
- Peers with client, address, country (DB-IP Lite) and host name if you switch them on, TCP or uTP, encryption,
  progress, the files a peer has, what came from it and went to it, and qBittorrent's flags with a legend. One that dropped
  off says when it is connected to again. Add peers by hand, or ban one
- Trackers with what each of them says: the seeds and peers it counts, how many peers it sent, when it is asked next. A table
  that sorts by any column in Classic. Add, remove, edit, announce now, and replace the start of an address in many torrents
  at once. Personal keys are hidden
- Availability among peers, and a map of the pieces
- HTTP sources: web seeds (BEP 19), HTTP seeds (BEP 17) and a magnet's `ws=`, to add, edit and remove
- A speed chart over half an hour or a day, and the upload over a week or a month
- A log of the torrent and one of each peer
- Options save by themselves: name, category, tags, limits, order of pieces, super seeding

## When something is wrong

- **Why is it slow?** The details of a slow or waiting download name the reason in one sentence: its place in the queue, a
  speed limit, no seeds, silent trackers, a full or slow disk, nobody able to connect to you. Where something helps, its
  button is there
- The list says why a torrent stopped: Paused, Low disk space, Not all files, Limit reached
- **What to fix**: everything that went wrong, in one list with a button for each. What you know about can be hidden
- **Settings → Network** says whether others can connect to you, which port to open on the router, or asks the router for
  you
- **Search DHT now** and **Announce now** look for peers at once
- The log by days, by kind of event or by torrent, and the engine's own log with levels and search. **Copy for a report**
  copies it for GitHub without names of torrents, addresses and folders. Blocked addresses that were turned away have a page
  there. The log can be written to a file, with a new one past a size (Settings → Advanced)
- Session statistics: click the totals at the bottom of the window for all-time traffic, waste, the disk queue, request
  latency, the DHT and the read cache

## Statistics and awards

- Sent and received, together or only one: today by the hour, by day or month, a running total beside the period before
- The best day, week, month and hour, ratio over time, the hours of the week, a year of days, the torrents, trackers and
  categories that gave the most
- The month in review, which can be shared as a picture
- Export as CSV
- Drag across the speed chart to see how much moved in that time and which torrents moved it. The chart shows from 30
  minutes to a month
- 64 awards, 19 of them secret, counted from what the client really did, each with a trophy of its own

## Moving from qBittorrent

**Settings → General → Moving and backup** brings your torrents over in one go: folders, trackers, categories, tags,
limits and counters. Your files stay where they are, and qBittorrent's list is only read, never changed.

- Close qBittorrent first: it saves its list when it quits
- Unfinished downloads keep the pieces they have
- Parts of files you did not choose are used where qBittorrent keeps them, in its `.unwanted` folder
- A torrent whose files are not found comes over stopped, and **Use existing folder…** shows it where they are
- If qBittorrent keeps its list in a database, BoltTorrent cannot read it. In qBittorrent set **Options → Advanced →
  Resume data storage type → Fastresume files**, restart it and close it
- qBittorrent's program settings, RSS feeds and search plugins stay there. RSS rules can be exported there and imported
  here

## From a phone or another program

- A Web UI and WebAPI v2 compatible with qBittorrent: VueTorrent, Sonarr, Radarr, Prowlarr and phone apps connect to
  BoltTorrent as to qBittorrent. HTTPS, login, a ban after failed logins. Off by default
- Its page has the two looks of the window, Classic and Tablo, in the theme you chose, and is made for a phone too
- A local HTTP API with Prometheus metrics, on `127.0.0.1` only. Off by default
- A qBittorrent on another computer, such as a server, a NAS or a seedbox, on a page of its own in BoltTorrent

All of it, step by step: [Web UI and API](WEB-API.md).

## On a home server

- Runs without a window on a computer that stays on, and is managed from a browser: `bolttorrent-server` on Linux,
  `--server` in the app on every system
- An image for Docker, `ghcr.io/piwqust/bolttorrent`, for x86-64 and 64-bit ARM: runs as an ordinary user, with nothing but its two
  folders to write to. There is an example that puts all of it behind a VPN
- Prints a password for the first sign-in, or takes yours from a file. Answers its own computer only until you open it to the network
- On Linux it needs no desktop and no other packages, and comes with a service file for systemd

All of it, step by step: [BoltTorrent on a home server](SERVER.md).

## Network

- DHT, peer exchange, local peer discovery (LSD), uTP, UPnP and NAT-PMP, protocol encryption (prefer, require, allow or
  off)
- Downloads can be tied to one network adapter (Settings → Network)
- BitTorrent v2 and hybrid torrents (BEP 52): `btmh` magnet links, merkle checks, piece layers from peers, both swarms of
  a hybrid torrent
- Web seeds (BEP 19) and BEP 17 HTTP seeds
- Trackers added to new downloads: your list, and a list by URL refreshed every 6 hours. Never for private torrents
- Tracker settings of qBittorrent's Advanced page: tiers, announced IP and port, HTTP announces at once, stop timeout,
  reannounce when the address changes, HTTPS certificate check
- I2P through a SAM v3 bridge (i2pd or Java I2P): trackers and peers, mixed mode, I2P peer exchange, tunnel settings, an
  address that stays the same

## Privacy

- Private torrents get no DHT and no peer exchange. Personal tracker keys never show in the window or the log
- A SOCKS5 proxy: with it set, no torrent traffic of the regular network goes around it. The system proxy of `HTTP_PROXY`
  and `HTTPS_PROXY` is used only if you turn it on. Seeding through the VPN never uses either
- An IP blocklist from a URL or a file (P2P or eMule format); bans of a peer, an address, a subnet or a range
- Anonymous mode
- Lock the window with a password. Only its hash is kept
- Saved passwords are encrypted: by Windows (DPAPI), on a Mac with a key from the login keychain
- No telemetry, no account, no ads

### What it connects to

Besides the peers and trackers of your torrents:

| What | When | Where to switch it |
| --- | --- | --- |
| GitHub | Twice a day it asks whether a new version is out. GitHub sees your address and the version you run | Settings → General → Updates → **Don't check** |
| DHT, your router, your local network | While it runs, to find peers and to open the port | Settings → Network |
| RSS feeds | Those you added | Off until you add one |
| Search | When you search: the sources that are on in **Where to search…**. With no source of your own that is the Internet Archive | **Where to search…** |
| A list of trackers by URL, a blocklist by URL | Every 6 hours; once a day | Off until you give an address |
| Peer countries, host names | The DB-IP Lite table once a month, and countries are looked up on your computer; host names from your system's DNS | Off by default |
| E-mail, DynDNS | When you set them up | Off by default |

## The window

- Two looks, asked at the first start and changed at any time in **Settings → Appearance**. **Tablo** has big figures, a
  speed chart and a details panel. **Classic** has menus, a toolbar, a sidebar with filters and a dense table, as
  qBittorrent users expect
- Light and dark, 14 themes, your own accent colour, fonts, text size from 90 to 125 %, density, corners and the Mica
  backdrop of Windows 11
- Panels, columns, tiles, tabs and Classic's toolbar buttons can be rearranged or hidden
- A speed graph at the foot of Classic's sidebar, over 3 minutes, 30 minutes or 24 hours: download above the middle line,
  upload below it, each with a scale of its own, your speed limits as dashed lines
- English, Russian, Portuguese (Brazil), Hungarian and Simplified Chinese, and
  [any language you translate it into](../languages/README.md). A new BoltTorrent starts in the language of your system,
  if it speaks it
- Tiles over Tablo's list tell the speed, when the queue will be done, how the upload goes and what the last seven days
  brought. Ctrl+H folds them into one line
- A mini window that stays on top, with downloads and uploads. It can pause everything
- A tray icon, start with Windows, start minimized, speeds in the title bar
- `.torrent` files have an icon of their own, on Windows and on a Mac
- A command palette (Ctrl+P) finds commands and settings, also by words such as “port closed”
- [Updates itself](INSTALL.md#updates) with signed releases, or only tells you, or never checks

## Settings and backup

- Everything is saved at once, with undo
- Questions before removing, quitting and checking files again can be switched off
- The search in Settings understands plain words (“at night”, “don't seed”), forgives a wrong letter and finds a word typed in the
  other keyboard layout
- A line under each group says what it is for, **On this page** takes you to a group, and a **?** explains a technical
  term
- **Changed by you** lists every setting you changed, each with a way back
- **Export settings…** (Settings → General) puts settings, categories, tags, RSS, the speed schedule and the remote
  servers into one file, with the torrent list and its `.torrent` files if you want a full backup.
  **Import settings…** shows what will change first and saves the settings you have now

## On a Mac

The same program, with what belongs to a Mac: the menu bar with every command, ⌘ shortcuts, the window's own traffic
lights, progress on the Dock icon, an icon with the speeds in the menu bar if you want one, opening at login, the Trash,
notifications, and passwords behind the login keychain.

## Keyboard

**F1** or **?** shows the shortcuts that work where you are. The whole list is in **Settings → Shortcuts**.

| Keys | Windows and search |
| --- | --- |
| Ctrl+P | Command palette |
| Ctrl+1, Ctrl+2 | The tabs in their order: Torrents, Statistics |
| Ctrl+F | Find in the list |
| Ctrl+K | Search for torrents |
| Ctrl+R | RSS feeds and rules |
| Ctrl+L | Technical log |
| Ctrl+Shift+E | Event log |
| Ctrl+, | Settings |
| Ctrl+Shift+M | Mini window |
| Ctrl+Alt+L | Lock the window |
| Esc | Close a panel or a dialog |

| Keys | Adding |
| --- | --- |
| Ctrl+O, Ctrl+N | Add a torrent or a link |
| Ctrl+V | Paste a link |
| Ctrl+Shift+O | Add several links |
| Ctrl+Shift+N | Share a folder or a file, create a `.torrent` |

| Keys | The list |
| --- | --- |
| ↑, ↓ | Previous, next torrent |
| Home, End, PageUp, PageDown | First, last; a screen up, down |
| Shift with these keys, Shift+click | Select from the starting row to this one |
| Letters | Go to the torrent that starts with them |
| Ctrl+click | Add a row to the selection or take it out |
| Ctrl+A, Ctrl+Shift+A | Select all, invert the selection |
| Enter | Open the details |
| Shift+F10 | The torrent's menu |

| Keys | Torrents |
| --- | --- |
| Space | Pause or resume |
| Del | Remove |
| Shift+Del | Remove with the files (Classic) |
| Ctrl+Z | Bring back what was just removed |
| Alt+↑, Alt+↓ | Up, down the queue |
| Alt+Home, Alt+End | To the top, to the bottom of the queue |
| Ctrl+Shift+F | Force start |
| Ctrl+Alt+P, Ctrl+Alt+R | Pause all, resume all |
| Alt+Enter | Category, tags, limits |
| F2 | Rename the torrent or the file |
| Ctrl+Shift+R | Check the files |
| Ctrl+Shift+U | Announce to the trackers now |
| Ctrl+E | Open the folder |
| Ctrl+C, Ctrl+Shift+C | Copy the name, the magnet link |
| Ctrl+S | Save the `.torrent` file |

| Keys | View |
| --- | --- |
| Ctrl+Shift+Q | Quiet mode |
| Ctrl+Shift+T | Next theme: system, dark, light |
| Ctrl+H | Fold or unfold the tiles (Tablo) |
| Ctrl+J, Ctrl+Shift+J | Show or hide the details pane, put it below or on the right (Classic) |
| Alt, F10 | The menu bar (Classic) |
| Tab, then ← and → | Move along the speed chart; with Shift, select a stretch of time |

In Search and RSS, the arrows move, Enter downloads, and Ctrl+Enter downloads without questions.

On a Mac it is ⌘ instead of Ctrl, ⌥ instead of Alt and ⌫ instead of Del. A few differ: Quiet mode is ⇧⌘D, the tiles
fold with ⇧⌘H, Home and End are ⌘↑ and ⌘↓ (in the queue ⌥⌘↑ and ⌥⌘↓), and the torrent's menu is ⌃↩. The menu bar shows
the key of every command.

## System requirements

- Windows 10 or Windows 11, 64-bit (x64), with a graphics adapter that has Direct3D 11: the window is drawn on the GPU.
  The Mica backdrop needs Windows 11 22H2 or later
- Or a Mac with macOS 13 or later, Apple silicon or Intel
- Or Linux with glibc 2.28 or later (Ubuntu 20.04, Debian 12, RHEL 8, Fedora, Arch and newer), x86-64 or 64-bit ARM, Wayland or
  X11, and a driver for Vulkan or OpenGL
- For seeding through a VPN: any network adapter with an address, for example a WireGuard or OpenVPN one
- Optional: Python 3.9 or later for search plugins; an I2P router (i2pd or Java I2P) for I2P

## What is left out

- WebTorrent (WebRTC), the peers in a browser
- The DLNA media server and mDNS. A player opens the playlist instead
- The fast extension (BEP 6)
- I2P DHT, and UDP trackers over I2P
