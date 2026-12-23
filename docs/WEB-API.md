# Web UI, API and a remote qBittorrent

[Back to the README](../README.md)

- **Control BoltTorrent from a phone, a browser or another program:** [switch on the Web UI](#switch-on-the-web-ui),
  [connect Sonarr, Radarr, VueTorrent or a phone](#connect-sonarr-radarr-vuetorrent-or-a-phone)
- **Write a script:** [the WebAPI of qBittorrent](#the-webapi-of-qbittorrent) and
  [what BoltTorrent adds to it](#what-bolttorrent-adds-to-the-webapi), or [the local HTTP API](#the-local-http-api)
- **See a qBittorrent on another computer** in BoltTorrent's window: [a remote qBittorrent](#a-remote-qbittorrent)

For a computer without a screen there is [the server](SERVER.md): the same Web UI, and no window behind it.

Both the Web UI and the local API are off until you switch them on, in **Settings → Remote access**.

## Switch on the Web UI

1. In **Settings → Remote access** switch on **Turn on the Web UI**.
2. Set a **Password** of at least 6 characters. Nobody can sign in until there is one. The user name is `admin` unless you
   change it.
3. Open `http://<address of this computer>:8080/`, or press **Open Web UI**.

- **Who can connect** says from where: any device, only this computer, or one network
- The port is 8080, as in qBittorrent. If another program has it, choose the next one
- With **HTTPS** give a certificate and its key in PEM files. Without it the password travels unprotected: fine at home, but
  do not open the port to the internet that way
- After 5 wrong passwords in a row an address is banned for an hour. Both numbers are settings
- The page has the two looks of the program's window: **Classic**, a table as in qBittorrent, opens first, **Tablo** is one
  button away. The browser remembers which. Light or dark follows the device, the colours are the themes chosen in the window.
  On a phone the main buttons are at the bottom, and holding a torrent begins to select several
- The page of its own can be replaced by another web UI for qBittorrent, such as VueTorrent (**Alternative Web UI**)
- There are also: no sign-in for this computer or for chosen subnets, a reverse proxy, CSRF and `Host` checks, extra HTTP
  headers, forwarding the port on the router, a dynamic DNS name

The Web UI belongs to the regular network. Torrents seeded through the VPN are listed too, and their rules still apply.
What it does on the VPN's adapter: [What is guaranteed](VPN.md#what-is-guaranteed).

## Connect Sonarr, Radarr, VueTorrent or a phone

Add BoltTorrent in the other program as a **qBittorrent**: the address of this computer, the port, the user name and the
password from the Web UI. VueTorrent, Sonarr, Radarr, Prowlarr and phone apps connect as they would to qBittorrent 5.3.1.

A category that such a program asks for is made if it is not there.

## The WebAPI of qBittorrent

BoltTorrent speaks qBittorrent's WebAPI v2 (it answers as qBittorrent 5.3.1, WebAPI 2.16.2) under `/api/v2/`, with the same
sign-in. What is different:

- `torrents/add` always adds to the regular network. A torrent for seeding through the VPN is added in the window
- `torrents/setDownloadPath` is refused: unfinished downloads have one folder for all, or one for a category
- Files downloaded by an ordinary link are not torrents and are not in the lists
- With removed files set to go to the Recycle Bin, a file that does not fit there stays: nobody may be at the computer to
  answer Windows

`torrents/trackers` returns full tracker URLs with personal keys, as qBittorrent does, so a client can send them back. The
window, the logs and the built-in page show them masked (`bolttorrent_masked_url`). Send the full address in `origUrl` (or
`url`) for `torrents/editTracker` and in `urls` for `torrents/removeTrackers`. A masked address works only if it identifies
one tracker on each matching torrent. An ambiguous address returns HTTP 409. Use a full URL for `newUrl`.

`torrents/start` never asks a question. A torrent named in `hashes` that stopped at its limit seeds on without limits, unless
the same call also starts a paused one. `hashes=all` leaves torrents at their limits stopped.

## What BoltTorrent adds to the WebAPI

[Fields of a torrent](#fields-of-a-torrent) · [Fields of a file](#fields-of-a-file) · [Files](#files) ·
[Folders and checks](#folders-and-checks) · [Trackers](#trackers) · [Peers from the DHT](#peers-from-the-dht) ·
[Peers that are called back](#peers-that-are-called-back) ·
[Logs](#logs) · [Settings](#settings) · [The state of the program](#the-state-of-the-program)

qBittorrent's clients skip the fields they do not know.

### Fields of a torrent

In `torrents/info` and `sync/maindata`, beside qBittorrent's own:

| Field | Meaning |
| --- | --- |
| `stop_reason` | why the torrent is stopped, see below |
| `tracker_status` | `working`, `updating`, `not_working`, `not_contacted` or `disabled`. One working tracker is enough for `working` |
| `trackers_working` | how many trackers work |
| `tracker_msg` | a warning from a working tracker or, if all failed, the first error |
| `bolttorrent_kind` | `air` for a torrent seeded through the VPN, `intake` for any other |
| `bolttorrent_waits` | what a torrent in the state `checkingResumeData` waits for: `load` (the list is being opened) or `check` |
| `bolttorrent_asked` | what was asked of it and has not begun yet: `stop`, `start` or `recheck`, otherwise null |
| `bolttorrent_check_paused` | its check was paused midway and starts over when it is resumed |
| `bolttorrent_unchecked` | bytes of a running download that are on the disk and not checked yet |
| `bolttorrent_unchecked_progress` | how far that check is, from 0 to 1; null while it waits |

`torrents/stop`, `start`, `recheck`, `setForceStart` and `setComplete` answer within a second, also while the engine is busy with a long
check or a big list. What it has not come to yet stands in `bolttorrent_asked`; `state` stays the true one. A refusal that comes
later goes to the log.

`stop_reason` is one word, and empty for a torrent that is not stopped:

| `stop_reason` | The torrent |
| --- | --- |
| `limit` | reached its share limit (`max_ratio`, `max_seeding_time` or `max_inactive_seeding_time`) |
| `user` | was paused by hand |
| `pause_all` | was paused together with all the others |
| `session` | waits for the paused session |
| `low_disk` | has too little free space on its disk |
| `partial_files` | has only part of its files in the folder chosen for it |
| `queue` | waits its turn in the queue |

### Fields of a file

In `torrents/files`:

| Field | Meaning |
| --- | --- |
| `bolttorrent_check` | while the files are checked: `waiting`, `checking`, `checked` or `unreadable` |
| `bolttorrent_checked` | what a check of chosen files found, see [Files](#files) |
| `bolttorrent_deleted` | `true` for a file deleted from the disk while the rest is seeded |

### Files

`POST torrents/deleteFiles` with `hash` and `id` (file ids joined with `|`, as in `torrents/filePrio`) deletes these files from
the disk and keeps seeding the rest. They go to the Recycle Bin or are deleted for good, as the setting for removed files says.
The answer has the number of `deleted` files and lists those `kept` on the disk, with the reason. A request for every file of a
torrent, a file another torrent uses or a file seeded through the VPN returns HTTP 409 and deletes nothing.
`torrents/filePrio` with a priority above 0 downloads a deleted file again.

`POST torrents/recheckFiles` with `hash` and `id` checks these files and no others: only the pieces that touch them are read,
ahead of the checks that run in the background. A paused torrent stays paused. When it is done, the file's
`bolttorrent_checked` has the `result` (`whole`, `longer`, `unsure`, `damaged`, `partial`, `missing` or `unreadable`), the bytes
found `good`, the `extra` bytes after its end, and, for bytes that cannot be confirmed (`unsure`), the neighbouring files they
depend on (`hangs_on`). With `cutExtra=true` a file that is good and longer than it should be loses the extra bytes; without it
nothing on the disk changes. `POST torrents/stopRecheckFiles` with `hash` stops the check.

### Folders and checks

| Call | What it does |
| --- | --- |
| `POST torrents/setContentPath` with `hash`, `path` | points a torrent at a folder that already holds its files, maybe under another name. The files are checked there by reading only, and nothing is moved (`torrents/setLocation` moves). The answer says what was found: `files`, `found`, `verified`, `missing` and more, with a `summary` in words. If nothing is found, the torrent stays where it was (HTTP 409) |
| `POST torrents/downloadRest` with `hash` | downloads what was missing there |
| `POST torrents/checkFirst` with `hashes` | moves torrents to the front of the line of checks |
| `GET torrents/completionReport` with `hashes` | what marking downloads as complete would claim, by the names and sizes of their files. Changes nothing |
| `POST torrents/setComplete` with `hashes`, `confirm=true` | takes downloads as complete without reading their files. Each piece is checked before it is first sent. If a chosen file is missing or has another size, none of them is marked (HTTP 409). `hashes=all` is refused |

### Trackers

`POST torrents/replaceTrackers` with `hashes` (or `all`), `from` and `to` replaces the start of tracker URLs in many torrents at
once and keeps the rest of each URL with its key, for example `from=http://tracker.example` and `to=https://tracker.example`. The
list is saved once. The answer counts the changed `torrents` and `trackers` and lists in `failed` the torrents that kept theirs,
with the reason.

### Peers from the DHT

`POST torrents/searchDht` with `hashes` (or `all`) looks for peers in the DHT at once, without announcing to trackers. For each
torrent the `result` is `started`, `running`, `too_soon` (with `wait_secs`; one search every 20 seconds), `too_many`, `no_nodes`,
`not_searching` or `refused` with a `reason`. Private torrents and those in Air are always refused. When a search ends, its entry
in `log/main?hash=` has `bolt_found` and `bolt_new`: how many peers it found and how many of them the torrent did not know.

### Peers that are called back

`sync/torrentPeers` has `bolttorrent_reconnecting` beside `peers`: the addresses of useful peers that dropped off, each with
the seconds until the torrent connects to it again by itself. They are not in `peers`, which holds the connected ones only.

### Logs

`log/main` with `hash` (a torrent's info hash), `peer` (`ip:port`, or an address alone for all its ports), or both returns that
torrent's or peer's log instead of the application log. The entries keep qBittorrent's fields and add `bolt_topic` (`tracker`,
`dht`, `peer`, `ban`, `piece` or `torrent`), `bolt_peer` and `bolt_hash`. They hold tracker names only, never keys. The log is kept
in memory: up to 900 entries per torrent and 50,000 in all.

### Settings

`app/exportSettings` returns the file of **Settings → General → Export settings…**, without passwords. `parts` takes any of
`settings`, `categories`, `tags`, `rss`, `schedule`, `webui`, `remotes` and `torrents`, separated by commas; all but the torrents
when it is missing.

`POST app/importSettings` takes such a file as multipart form data (up to 64 MB) with the same `parts`, `secrets=true` for the
passwords in it and `folders`, a JSON object of folders in the file and the ones here. `preview=true` returns what would change
and changes nothing.

`app/preferences` and `app/setPreferences` have these besides qBittorrent's:

| Key | Setting |
| --- | --- |
| `bolttorrent_incomplete_files_ext` | the ending of unfinished files, such as `.part`; `incomplete_files_ext` turns it on and off |
| `bolttorrent_use_system_proxy` | use the proxy of `HTTP_PROXY` and `HTTPS_PROXY` |
| `bolttorrent_verify_on_upload` | seed at once and check each piece on its first upload |
| `bolttorrent_read_mode` | the read cache: `off`, `asked`, `ahead` or `whole`. qBittorrent's `disk_cache` turns it on and sets its memory, 0 turns it off |
| `bolttorrent_read_cache_mib` | its memory, 1 to 4096 MiB |
| `bolttorrent_longest_read_kib` | the longest single read, 64 to 8192 KiB |
| `bolttorrent_remembered_peers` | how many useful peers a torrent remembers, to connect to them again by itself: 0 to 500, 0 turns it off |
| `bolttorrent_search_when_slow` | a download slower than its share of the channel looks for more peers |
| `bolttorrent_seed_rotation` | “Rarest downloads first” |
| `bolttorrent_seed_rotation_interval` | minutes between two comparisons |
| `bolttorrent_seed_rotation_min_active` | minutes each torrent seeds at least |

qBittorrent's `max_active_checking_torrents` is 1 to 4 here.

### The state of the program

`transfer/info` and the `server_state` of `sync/maindata` have three more objects:

| Object | What is in it |
| --- | --- |
| `bolt_startup` | how far a long start is: the `step` (`opening`, `loading` or `checking`), `done` of `total`, `progress`, `eta`, and how many torrents wait, are checked and seed. Null once it is over |
| `bolt_dht` | the DHT's nodes, buckets, searches and traffic, for downloads (`intake`) and Air (`air`) apart |
| `bolt_read_cache` | what the read cache saved |

Two calls are for the page itself. `GET transfer/speedHistory` returns the last half hour of the speed chart: `down` and `up`,
oldest first, each number the average of `step` seconds in bytes a second. `GET app/windowLook` returns the themes and the
accents chosen in the program's window (`classic_dark`, `classic_light`, `tablo_dark`, `tablo_light`, `classic_accent`,
`tablo_accent`), only those that were chosen.

## The local HTTP API

For scripts on this computer. Switch it on in **Settings → Remote access → Programs on this computer**. It listens on
`127.0.0.1:3030` only (the port is a setting) and keeps rqbit's paths:

```text
GET  /torrents                         GET  /stats
GET  /torrents/{hash}                  GET  /metrics            (Prometheus)
GET  /torrents/{hash}/stream/{file}    Range supported, for players and seeking
GET  /torrents/{hash}/playlist         GET  /torrents/playlist
POST /torrents                         body: magnet, http link or path to a .torrent; downloaded on the regular network
POST /torrents/{hash}/pause|start|forget|delete
```

`forget` removes a torrent from the list and keeps its files, `delete` removes a download with its files.

It has no password: every program on this computer can use it. Requests with a foreign `Host` header, or sent by a web page
(`Origin`, `Sec-Fetch-Site`), are refused.

## A remote qBittorrent

BoltTorrent can also be the window of a qBittorrent on another computer (4.1 or later, or another BoltTorrent with its Web UI
on).

1. Turn on the Web UI in that qBittorrent.
2. In BoltTorrent open **File → Remote qBittorrent…** in Classic, **Settings → Remote access**, or “Remote qBittorrent” in the
   command palette (Ctrl+P).
3. Enter the address of its Web UI, such as `http://192.168.1.20:8080` or `https://example.com/qbittorrent/`, then the user name
   and password, or an API key if it is qBittorrent 5.2 or later.

Once a server is saved, Tablo's title bar has a button for it.

- The page shows the server's torrents with their progress, speeds, ratio and time left, its totals, and the files, trackers and
  peers of the selected torrent. Search, sorting and filters work as in the local list
- The buttons and the right-click menu start, stop, force start, check, reannounce and remove torrents, and set their speed
  limits, category, tags and place in the queue. Removing asks first. The files stay on the server unless you tick the box that
  deletes them
- **Add** sends magnet links, http links and `.torrent` files. You can also drop files on the page or paste links with Ctrl+V. The
  save folder is a folder of the server
- Everything on this page happens on the server. **Back to this computer** returns to your own torrents in one click. Requests go
  over the regular network, never through Air's adapter
- HTTPS certificates are always checked. If the server made its own certificate, BoltTorrent shows its SHA-256 fingerprint and
  connects only after you agree to that certificate. If it changes, you are asked again
- Plain `http://` to an address outside this computer and the local network gets a warning, because the password then travels
  unprotected
- **Remember the password** keeps it encrypted in the data folder, with Windows DPAPI or, on a Mac, with a key from the login
  keychain. Untick it and you are asked at every connection
- The page asks the server only while you are looking at it, and only for what changed since the last answer
- A torrent that reached its share limit says so. qBittorrent does not tell why the others stopped; a BoltTorrent there does
