# Changelog

What changes for you in each version. BoltTorrent shows the same list in **Settings → General →
Updates** before you install a version. The list in Russian: [CHANGELOG.ru.md](CHANGELOG.ru.md).

<!-- One "## X.Y.Z — YYYY-MM-DD" per version, newest first, with plain "- " items: one change each,
in the words of the person using BoltTorrent. What is not released yet stands under "## Next", written in the
commit that makes the change; tools/release.ps1 gives it the version and the date. A released version starts with
its cover and a link to its story (docs/releases), then the items under "###" headings. bolttorrent-sign puts the
items into the signed update file. -->

## Next

### New

- BoltTorrent runs on a Linux server in Docker, with the same window in your browser: `docker/README.md`
  tells how to set it up.
- On a server, a script can sort finished films and shows into folders for Jellyfin and keep them seeding: `docker/README.md`.

### Fixed

- Choosing a file in Add Torrent now takes only .torrent files. In a browser, the file picker shows only those.

## 2.6.0 — 2026-12-22

![BoltTorrent 2.6: a window on your server](docs/media/releases/2.6.0/cover.png)

**A window on your server.** [What is new, in pictures](docs/releases/2.6.0.md)

### Remote qBittorrent

- A qBittorrent on another computer, such as a server, a NAS or a seedbox, now has a page in BoltTorrent. Enter the
  address of its Web UI, the user name and password (or an API key), and see its torrents with progress and speeds,
  their files, trackers and peers. Add magnet links and .torrent files, start, stop, check and remove torrents, set
  limits, categories and tags. Open it from File → Remote qBittorrent…, Settings → Access or the command palette.
  Your own torrents stay on their page, and no action there touches them. Saved passwords are encrypted, and a
  self-signed certificate is accepted only after you have seen it and agreed.
- On the page of a qBittorrent on another computer, a torrent that reached its share limit says Limit reached, and the
  hint shows the numbers. qBittorrent does not say what stopped the others, and the hint tells you so. If BoltTorrent
  runs there, you see the exact cause.

### Adding and files

- Rename files and folders in the add dialog before the download starts: use the pencil beside a name, “Rename…” in
  its right-click menu, or F2. The files are saved under the new names from the start, and the arrow beside a changed
  name puts the torrent's own name back.
- The add dialog shows which files are already in the chosen folder. Those of another size are marked, because the
  download will overwrite them.
- When you rename a file in a torrent's Files tab, only the name before the extension is selected, so typing keeps
  the extension.
- You can delete some files of a torrent from the disk and keep seeding the rest. Right-click a file or a folder in
  the torrent's file list and choose “Delete from disk…”, or untick files and press the button that appears beside
  Apply. BoltTorrent asks first and says how much space this frees. The files go to the Recycle Bin (the Trash on a
  Mac) if Settings send removed files there. Pieces that a deleted file shares with the files you keep stay in a small
  hidden folder, so the rest of the torrent remains complete. Tick a deleted file to download it again.
  The Web API has it as `torrents/deleteFiles`.
- You can choose the ending of unfinished files: `.!qB` as before, or your own, such as `.part` or `.!bt`
  (Settings → Downloads, under “An ending on unfinished files”). The files you are downloading now are renamed too.
  The Web API has the ending as `bolttorrent_incomplete_files_ext`; `incomplete_files_ext` still turns it on and off.
- “Remember last download folder” is on by default. You can turn it off beside the folder in Add Torrent or Add Links,
  or in Settings → Downloads.

### Categories

- A category can have its own share limits (ratio, seeding time, inactive seeding time), the action at them, a folder
  for unfinished files, speed limits and tags. Open them with the gear beside the category in Settings → Downloads,
  or with “Options…” in Classic's sidebar. A torrent's own setting still wins over its category's.
- A category can take new torrents by their name or their files, such as “podcast” or *.mkv. When several categories
  match, the one higher in the list wins; the arrow beside a category moves it up.
- The add dialog picks the category whose name rules the torrent matches. You can still choose another one or none.
- A torrent's Options say when a share limit or the action at it comes from its category.

### Starting and checking

- A download with some of its files on the disk, and others missing or cut short, gets the missing pieces at once.
  Its files on the disk are checked in their turn while it goes on. Until then nothing is written over them, no peer
  is offered them, and the download does not count as finished. At a start, unfinished downloads go on the same way,
  without waiting for a check.
- Tablo and Classic say in the list and the details how much of a download still waits for its check, such as
  “1.9 GB waiting for check”, or how far that check is. “Check first” works for it too.
- A download with none of its files on the disk yet starts at once instead of waiting for a check.
  When only some files are there, the check reads only those. Files on a drive that is not connected,
  or in a folder BoltTorrent cannot open, are never taken as missing.
- Shorter background checks go first within each priority group, so more torrents can start seeding sooner.
  Checks you request still take priority.
- New option in Settings → Advanced → Checking files: “Seed at once, check each piece on its first upload”. Downloads
  with saved check data start seeding without reading their files, and each piece is checked before it is first sent.
  A damaged piece is never sent, and its torrent is checked again in full. Off by default; also in the Web API.
- “Mark as complete…” under More in the torrent menu, in Tablo and Classic, and in the command palette: a download
  whose files you copied in yourself starts seeding without a full check, keeping its category, tags and statistics.
  It asks first, and refuses when a chosen file is missing or has another size, naming the file. Each piece is then
  checked before it is first sent. The Web API has it as `torrents/setComplete`.

### Seeding

- “Read cache” in Settings → Advanced → Reading for upload is for seeding from a hard disk to many peers. BoltTorrent
  can read together the blocks a peer has already asked for, read ahead, or read the rest of a piece at once, and keeps
  what it read in memory (64 MB unless you change it). In our test with 32 peers a hard disk read the same data in 3 to
  6 seconds instead of 18; an SSD gained nothing you would notice, so it is off by default. Statistics shows how much
  was answered from memory. In the Web API, qBittorrent's `disk_cache` turns it on and sets the memory.
- “Rarest downloads first” in Settings → Connections decides who seeds when you keep more finished downloads than
  “Seed at once” allows. The places go to the downloads with the fewest seeds per downloading peer. BoltTorrent compares
  them again every 15 minutes, lets each one seed for at least 30, and gives away the place of one that uploaded nothing
  for half an hour. It asks the trackers for the numbers, so waiting downloads show their seeds and peers in the list
  too. Forced torrents keep running, and seeding through the VPN is not affected. Off by default. In the Web API:
  `bolttorrent_seed_rotation`, `bolttorrent_seed_rotation_interval` and `bolttorrent_seed_rotation_min_active`.
- Resuming a torrent that is past its share limit asks first, because it would stop again at once. You can seed it
  without a limit, change the limit or leave it stopped. Several selected torrents get one question, and the ones below
  their limits start without waiting for the answer. Force start asks the same way.

### The list and the log

- The list says why a torrent is stopped, in the same words in Tablo, Classic, the details and the web page: Paused,
  All paused, Session paused, Low disk space, Not all files or Limit reached. Point at it to read more. For a limit,
  the hint gives its numbers and the category it comes from, such as “ratio 3.00 of 3.00 (category “Series”)”.
- “Completed” now means one thing: the download is complete. Only the filters use the word, also in Tablo, where the
  filter was called “Done”. Classic's “Paused” filter is now “Stopped”, because it also holds torrents that reached
  their limit.
- The Journal tab of a torrent is now called Log and has two views. Highlights is what the tab showed before.
  Full log lists everything since BoltTorrent started: what the trackers and the DHT answered, which peers connected
  and why they left, refused bans, damaged pieces, checks and moved files. You can show only problems or errors,
  and copy the lines you pick or all of them. The list stays where you scrolled it while new lines arrive.
- A peer has a log of its own: choose “Log of this peer” in its menu on the Peers tab, or click its address in the
  full log. “Any port” adds its other connections, and the “Full log” button leads back.
- “Search DHT now” under More in the torrent menu, and in the command palette, asks the DHT for a download's peers
  without waiting for the next search, then says how many it found and how many are new. A torrent can be searched
  for again after 20 seconds. The command is not offered for private torrents and those in Air.
- Statistics shows how the DHT is doing: its state, nodes, buckets, searches and traffic, for downloads and Air apart.
- Classic and Tablo's table can show a Tracker status column: Working, Updating…, Not working, Not contacted yet or
  No trackers, with how many trackers work, such as “Working 1/3”. Sort by it to bring the torrents no tracker answers
  to the top. Its hint shows what each tracker said, the seeds and peers it counted and when it is asked next.
  In Tablo's rows, a running torrent says when no tracker works, and the tracker filter has “No tracker works”.
- The Trackers tab says “updating…” while BoltTorrent is waiting for a tracker's answer, and the Web API reports
  the torrent's tracker status as `updating` then.
- “Replace tracker address…” in the torrent menu changes the start of the tracker addresses of all selected
  torrents at once, for example from `http://` to `https://`, and keeps each torrent's own key. The list is saved once.
  The Web API has the same call, `torrents/replaceTrackers`.

### Settings and the app

- “Export settings…” in Settings → General puts your settings, categories, tags, RSS feeds and rules, the speed
  schedule, the Web UI options and the saved servers of Remote qBittorrent into one file. Tick Torrents for a full
  backup with the list and its .torrent files. Passwords stay out unless you tick them; they are written as plain
  text.
- “Import settings…” shows what a file would change before it changes anything. You choose which parts to take and say
  where folders of the other computer are on this one. Your present settings are saved to a file first. New torrents come
  in stopped, and those you have are not touched.
- “Quit BoltTorrent” closes the app when downloads finish and leaves the computer on. You have a minute to cancel.
  It applies once, in both Tablo and Classic.
- Mac downloads are smaller. Choose Apple silicon or Intel to get just the version for your Mac.

### Moving from qBittorrent

- The qBittorrent import brings over each category's share limits, the action at them, its folder for unfinished
  files, and automatic management. Torrents whose limits were “Default” there follow their category. A category that
  removed torrents at its limits stops them instead, and the import summary says so.
- Importing from qBittorrent keeps the pieces qBittorrent already had of an unfinished torrent, so they are not
  downloaded again. They are saved at once, even before downloading starts, and a restart does not lose them. A
  sample of them is checked first, and the whole torrent if one does not match or a file is missing.
- Importing from qBittorrent now recognises complete torrents with a packed piece map, including the last partial byte.
  Those torrents can use the shorter sample check when their files are in place.

### Web API

- The Web API's torrent list has `stop_reason` beside qBittorrent's `state`: one word for why a torrent is stopped, such
  as `limit`, `user` or `low_disk`.
- The Web API now reports the status, working count and message for each torrent's trackers in the torrent list.
- The Web API's torrent list says how many bytes of a running download are on the disk and not checked yet
  (`bolttorrent_unchecked`) and how far their check is (`bolttorrent_unchecked_progress`, from 0 to 1, or null while
  it waits). The built-in web page shows both beside the state.
- In the Web API, `log/main` takes `hash` and `peer` and answers with the log of that torrent, or of that peer:
  trackers, the DHT, connections and why they ended, bans, damaged pieces, checks and moved files. The log keeps
  tracker names only, never their keys. Without the two parameters the call answers as before.
- The Web API has `torrents/searchDht`: it asks the DHT for the peers of public downloads at once, without announcing
  to their trackers, and the torrent's log then says how many peers it found. Private torrents and those in Air are
  refused with the reason. The web page has a “Search DHT” button, and `transfer/info` and `sync/maindata` describe the
  DHT in `bolt_dht`.
- The Web API's createCategory and editCategory take qBittorrent's fields for a category's share limits, the action
  at them and its folder for unfinished files. torrents/categories and sync/maindata return them.
- The Web API exports and imports the settings with `app/exportSettings` and `app/importSettings`, with a preview too.
- The Web API's `torrents/trackers` gives full tracker addresses, as qBittorrent does, so a script can send them
  back to `editTracker` and `removeTrackers`. The window, the logs and the built-in web page still hide the keys.
- The Web API accepts full tracker addresses for edits and removals. When two trackers share a masked address,
  it asks for the full address before making a change.

### Fixed

- Labels, numbers and buttons no longer lose their ends or lie over each other in a small window with large text.
  This was wrong in the tiles, a torrent's details, its peers, Statistics, awards, Classic's file list and the add dialogs.
  A line that has no room now wraps or gives way to a shorter one. On a Mac the smallest window grows with the text size.
- Number fields in Settings now grow to fit longer units, leaving room for the value and the cursor.
- Classic and the Web API leave torrents that are still opening or checking out of Completed.
  Unknown progress at startup appears as a dash. The Russian labels distinguish opening the list from downloading.
- You can drag the scrollbar in Classic and Tablo, even in lists with thousands of torrents.
  Click above or below the thumb to move one page.
- Before reading a block queued for upload, BoltTorrent checks that the piece is still marked as available.
- In Classic, “Add an HTTP source…” under a torrent's trackers now opens the HTTP sources tab.
- With less motion on, the arrow keys work in the list again after you close a question or another dialog.
- On a narrow screen the Web UI keeps each number in the status bar beside its unit, and a wide table of files
  scrolls by itself instead of stretching the page.
- On a Mac, a torrent of a few hundred files, or a long list of them, no longer fails with "Too many open files":
  BoltTorrent now asks macOS for room for as many open files as it allows, instead of the 256 an app starts with.
- On macOS, the Dock icon now shows a bright yellow bolt against the dark background in Dark Mode.

## 2.5.0 — 2026-12-21

### New

- A torrent's file list can be ordered by name, progress, priority, size or what is left: click a column's name in
  Classic (again to reverse), or choose it above the list in Tablo with ↑↓ beside it. Folders come first with their
  totals, the files of each folder are ordered among themselves, and the order is remembered. Lines whose progress
  changes do not jump under the pointer. Classic's file list gets a **Left** column, and its header stays in view
  while the list scrolls.
- A torrent's comment in its details can be selected and copied, and its web links open in the browser with a
  click. Its right-click menu copies the whole comment, or opens or copies the link under the pointer. Classic
  shows the comment in full under the facts instead of one cut line, and a very long comment shows its start with
  **Show all**.
- Add Torrent and Add Links remember the last download folder you chose, even after a restart. Category folders and automatic management still take priority.
- Clear one entry or the whole journal in Events or on a torrent’s Journal tab. When searching Events, you can clear just the matches. Cleared entries only leave the list: the charts, Health, What to fix and Awards still count them, and Undo in the note brings them back. The bin of an entry shows when the pointer is over it.
- New in Settings → Downloads: "Move finished files to their folder one by one". With a folder for unfinished
  downloads set, each file goes to the download's folder as soon as it is complete and checked, and the rest keeps
  downloading. With a folder for completed downloads set, the files go straight there. Off by default. When the
  download's folder or category changes, the moved files go along. If another program keeps a file's old copy open,
  BoltTorrent says so in the download's details and in the events, with the path, and deletes it once it can
  ("Check again" tries at once); the other files keep moving meanwhile. If you remove the download from the list
  meanwhile, the old copy still goes once it can, also after a restart, when the moved file is in its place or was
  deleted with the download; when the old copy is all that is left of the file, it goes the way the download's
  files go (into the Recycle Bin if that is your choice). If it has to stay, the events say where it is.
- Files you pick later in a download that is already in its folder download in the folder for unfinished downloads,
  when one is set, and join the others once the download is complete. The files it already has stay where they
  are: nothing is copied back.
- A long start says what it is doing and how far it got: the title bar (with a bar), Classic's status bar and the tray icon say "Opening the network", then "Loading torrents 1250 / 3163 · 39%", then "Checking torrents 12 / 40", also once downloads already seed. Their tooltip tells the time left, the torrent it is at, and how many torrents wait to load, wait for their check, are being checked, are ready and are seeding. Where Classic's status bar is short of room, its other parts step aside first, then the words of the start (the numbers "1250 / 3163" stay, the words go to the tooltip), and the free space stays in view at its right edge. The Web API gives the same as `bolt_startup` in `transfer/info` and `sync/maindata`, and the built-in Web UI shows it in its status bar.
- While a big list loads at a start, a download not loaded yet says "Waiting to load" instead of "Waiting for network" with nothing done: its progress and its pause stay as they were, and its row in Tablo reads "waiting to load · 378 MB of 922 MB", and Classic's Time left column and its details show a dash, not the ∞ of a download that stands for want of speed (so does one waiting for the network). The Web API shows it as `checkingResumeData`, like qBittorrent, and `bolttorrent_waits` tells it (`"load"`) from one waiting for its check (`"check"`).
- Checks wait their turn in a line you can see: a torrent waiting for its check says "Waiting for check" (`checkingResumeData` in the Web API), the ones you add, recheck or start are checked first, then the ones you seed through the VPN, then the downloads with saved check data, and "Check first" in a torrent's menu, in the command palette or `torrents/checkFirst` in the Web API moves one up. How many are checked at once is a setting (Settings → Advanced → Checking files, 1 to 4, and `max_active_checking_torrents` in the Web API, which now says the real number). It counts downloads and seeding through the VPN together, rechecks of several torrents included: with 1, the torrents are checked one by one, which spares hard disks. A folder you point a torrent at with **Use existing folder…** is read at once, and the other checks wait for it.
- "Check every download again when it completes" no longer skips a download whose files are being moved at that
  moment: the check runs once they are in their folder.
- While a torrent's files are checked, its file list shows where the check is, in both looks: the file being read
  has a **checking** mark and how much of it was read, the files the check has not come to say **waiting**, and
  those it went past show what it found (all here, a part with its percent, or **unreadable**).
  A folder says **checking** while the check reads one of its files and **waiting** till it comes to them, and
  shows its percent once the check went past them all.
  The details name the file being read and how far into it, "Checking · Episode 3.mkv, 1.2 GB of 4.0 GB"; a quick
  check of the progress saved last time says "quick check" and counts the pieces it reads. A download waiting for
  its turn says "waiting for check · in the line of checks", with an icon of its own (a magnifier over a list, not the
  clock of a queued download) and a dash instead of a percent, of what
  it has and of the time left, in the list and the details; every file says **waiting** (its check reads them all)
  and the piece map waits for the check instead of showing none. One whose check you paused says "check paused ·
  starts over when resumed" (in Classic's Status column too), with dashes as well, and its files keep what the
  check had found; the progress on the taskbar button (on the Dock icon on a Mac) leaves it out. A state cut
  short in Classic's narrow Status column shows in full under the pointer. That column is a little wider by default,
  so "Waiting for check" and "Waiting to load" read whole in it.
- The add dialog asks for the name of the download's folder, in both looks: **Folder name** under the folder, filled
  in with the torrent's name, and under it the path the files will go to. Give it another name and the download gets
  its folder under that name and keeps it when it is moved by hand, by its category or into the folder for completed
  downloads; removed with its files, that folder goes too once it is empty. Files already there under that name are
  not downloaded again. A name Windows would not take (a dot at the end, `\ / : * ? " < > |`, CON, NUL, COM1…) turns
  the box red with the reason, and **Download** waits; the same rules hold on a Mac, so the folder can go to a
  Windows drive later. For a magnet link the box shows once its file list has arrived. Where the files go straight
  into the chosen folder (a single file with the layout **Original**, or **Don't create subfolder**), there is no box.
- New in Settings → Privacy: **Use the system proxy (HTTP_PROXY, HTTPS_PROXY)**, off by default. Turned on, trackers,
  .torrent links, RSS, search, search plugins and updates go through the proxy those variables set for all
  programs; links to this computer still go straight. A SOCKS5 proxy in the settings comes first for trackers and
  links, and seeding through the VPN never uses it. In the Web API it is `bolttorrent_use_system_proxy` of
  `app/preferences`.
- **Use existing folder…** points a torrent at a folder that already holds its files, maybe under another name, for
  instance after you moved them by hand. It is in a torrent's menu (under **More** for a download), in Classic's
  **Torrent** menu, in the command palette, in the details under **Options → Where the files are** and on the "files
  are missing" card. The files stay where they are: BoltTorrent reads them there and checks every piece against the
  torrent, writes nothing in that folder and leaves the old one alone. Before it asks, it tells how many files are
  there with their names and sizes; after the check, how many were checked by their hashes, only in part, could not
  be read or are missing. All of them found, the torrent goes on from there (a complete download seeds). A part
  found, a download waits on pause with **Download the rest here**. Nothing found, nothing changes. A folder chosen
  this way is not moved by the folder for completed downloads, by a category or by automatic management;
  **Move files…** still moves the files.
- Torrents brought over from qBittorrent without their files are listed under **Moving from qBittorrent**, each
  with **Use existing folder…**. When exactly one folder beside theirs holds all their files under the same names
  and sizes (renamed by hand, say), it is offered as **Use "…"…**: it is taken only once you agree and every piece
  there has been read and checked. Such a torrent is no longer taken as checked on qBittorrent's word.
- Web API: `torrents/setContentPath` (`hash`, `path`) points a torrent at a folder that already holds its files,
  maybe under another name. Nothing is moved: the files there are checked against the torrent by reading only, and
  the answer says what was found (`files`, `found`, `verified`, `missing` and so on, with a `summary`). Nothing of
  it found, it is refused and stays where it was. A download that found only a part of its files waits for
  `torrents/downloadRest` to download the rest there. `torrents/setLocation` still moves the files.

### Fixed

- A torrent whose names are in an old encoding with their UTF-8 copy beside them (`name.utf-8`, `path.utf-8`,
  which uTorrent, Tixati and libtorrent write) shows its real names and downloads into a folder of its real name:
  "… - ТВ3", not "… - าย3". Its comment and the program that made it come from their UTF-8 copies too. Torrents
  already in the list keep the names their files have on disk: nothing is renamed.
- The path a program run when a download is added or finished gets (`%F`, `%R`) names a download's own folder once:
  it was "…\Name\Name" before.
- The Web API gives a download's save path, content path, root path and file names by the folder it is really in,
  as qBittorrent does: one put straight into a folder that happens to have the torrent's name has no folder of its
  own there, and a single file in a subfolder is "Subfolder/File".
- A download brought over from qBittorrent whose folder was renamed there keeps that folder as its own: moved by
  hand, by its category or when it completes, its files stay together in a folder of that name instead of landing
  loose in the new place, and removed with its files, the folder goes too once it is empty.
- Air's "Set location…" (now **Use existing folder…**) names the new folder only once every piece of the files there
  has been read and checked, and nothing in that folder is written; with a file broken or missing there, Air keeps
  seeding from the old folder. Before, the new folder was written first and checked after.
- A big list of downloads loads faster at a start, several times faster for downloads of many files: each folder of a download is read once, instead of asking the disk about every file three or four times.
- While a big list of downloads loads, the window and the Web API no longer freeze on the first second of the start, and seeding through the VPN starts first instead of waiting for every download.
- With a big list of downloads, the downloads' network, the Web UI and seeding start within seconds of a start, not after the whole list is loaded: the list goes in a few dozen at a time, the ones that can seed at once first, and the window and every command answer in between. Starting, force starting, rechecking or "Check first" on a download not loaded yet loads it at once; a pause or a removal is kept and the load follows it.
- After a network setting changes (port, adapter, proxy, encryption, DHT and so on), or seeding through the VPN reconnects, torrents already checked since BoltTorrent started seed again at once: they are no longer read from the disk again or put behind the downloads that need a full check. A recheck still reads every piece.
- A Web API client that changes several network settings at once (port, DHT, encryption, proxy and so on) restarts the download session once, not once for each of them: every restart loads the whole list again.
- A check of the files that is paused and started again counts from the start: its percent no longer jumps ahead
  and stands at 100 % long before the check ends.
- While the files are checked, a torrent's file list no longer shows every file as complete (or as empty) before
  the check has read it: a file shows what the check has found of it so far.
- While the files are checked, the Web API says how far the check has read: `progress`, `completed` and
  `amount_left` of `torrents/info` no longer show a downloaded torrent as complete (or the others as empty) before
  the check has read it, and one waiting for its check has 0 there. In `torrents/files` a file's `progress` is what
  the check has found whole of it so far, and `bolttorrent_check` says where the check is with it: `waiting`,
  `checking`, `checked` or `unreadable`. A download whose check was paused midway has 0 there too and is
  `stoppedDL` (its check reads every file again when it is resumed), with `bolttorrent_check_paused` set.
- The built-in Web UI says "Waiting for check" with a dash instead of a percent for a download waiting for its
  check, and "Check paused" with a dash for one whose check was paused midway, draws the bar of a check in amber,
  shows no time left while the files are checked, has a **Checking** filter, and in a download's files shows where
  the check is with each: **waiting**, **checking**, **unreadable**.
- A link from an RSS feed or a search result that hides letters which show nothing or turn the text round, or
  that is longer than 2,048 characters, is no longer opened in the browser: it could look like another address.
- Saving the list of downloads, the settings or BoltTorrent's other files no longer fails now and then with "Access is
  denied" while another program reads the file, such as the antivirus checking the copy saved a moment before. A
  command given right after another one (stop, start, from the window or the Web API) could fail with it.
- A .torrent link of an indexer on this computer (Jackett, Prowlarr) is fetched directly also when a proxy for all
  programs is set in the HTTP_PROXY variable: through that proxy the download could break off or never reach the
  indexer.
- BoltTorrent no longer goes through a proxy that the HTTP_PROXY or HTTPS_PROXY variable sets for all programs:
  trackers, .torrent links, RSS, search, search plugins and updates go straight out, the same way as the peers of
  the download, as in qBittorrent. Before, they went through that proxy while the peers went around it. A SOCKS5
  proxy in BoltTorrent's settings works as before, and **Use the system proxy** in Settings → Privacy brings the old
  way back.
- Creating a torrent no longer fails now and then with "Access is denied" while another program looks at the new
  .torrent file, such as the antivirus or a Web API client waiting for it.
- The percent on a progress bar in Classic's list reads at every share, in the light and the dark theme: where the
  end of the bar's colour runs under the digits, the digits on the colour turn dark or white to suit it (dark on the
  yellow of a check) and those on the empty part keep the colour of the text. It was white with a thin rim and hard
  to read.
- In Tablo's narrow details panel the words "After download, seed up to" no longer break in the middle of a word or
  stand one word to a line: where they do not fit beside the 1× 2× 3× ∞ buttons, they stand on a line above them.
- The state under a torrent's name in Tablo's details panel is no longer cut short in a narrow panel ("Waiting for
  check · in the line of ch…"): where one line is too short, what follows the state's word goes to a second line
  under it.
- In Tablo's narrow details panel the names in a torrent's file list are no longer cut to a letter or two ("01.
  S…"): a file's or a folder's name has the whole width of its line, and its size and how far it is (under the
  pointer, its priority and Play) stand on a line under it. The file the check reads keeps its **checking** mark
  and percent there, the files it has not come to say **waiting**.

### Licence

- BoltTorrent is now under the GNU GPL, version 3 or later. You can still use, change and share it; a changed version shared with others has to stay open, with its source code, and carry its own name. Versions up to 2.4.1 stay under Apache 2.0.

## 2.4.1 — 2026-12-19

![BoltTorrent 2.4.1: fresh parts](docs/media/releases/2.4.1/cover.png)

**Fresh parts.** [What is new, in pictures](docs/releases/2.4.1.md)

### Fixed

- On Windows uTP no longer stops until the next start when one peer goes away or sends too large a packet.
- Libraries with published security problems are replaced with fixed versions: `serde_json` 1.0.157, `url`
  2.5.9 and `ringbuf` 0.5.2. Withdrawn versions of `serde` and `pin-project-lite` are gone too.

## 2.4.0 — 2026-12-19

![BoltTorrent 2.4: torrents that grow](docs/media/releases/2.4.0/cover.png)

**Torrents that grow.** [What is new, in pictures](docs/releases/2.4.0.md)

### New

- Statistics can show only what you sent or only what you received: one switch changes the whole page and
  the CSV. There is a new Today by the hour, and a running total beside the period before.
- The speed chart can show 30 minutes, 3 or 12 hours, a day, a week or a month: press the time on the tile.
  The history survives a restart. A torrent's details show its upload over a week and a month.
- The table is new: torrents grouped by state with totals, progress and copies as bars, a chart of the last
  24 hours, and columns you can choose, move and resize.
- Copy milestones no longer end at 50×. A torrent grows from Sprout to Tree, Grove, Forest and Taiga, and
  its details show what comes next and roughly when.
- 24 new awards, 14 of them secret, each with its own animated trophy. Secrets now give a hint. The awards
  window and the trophies are much larger, and a trophy no longer blinks when its animation ends.
- Refreshed the artwork and animations for all 64 awards. Medals, cups and magnets are easier to tell apart by tier.
- What is wrong can be hidden: each line of "What to fix" has "Hide", and hidden ones can be brought back.

### Easier

- Settings take nearly the whole window and are easier to read: larger text and more room between the groups.
  "On this page" on the right shows where you are and takes you to a group. In Appearance the preview stands
  there.
- Tabs of the title bar can be dragged into another order again.
- Nothing you pick gets a frame round it any more: it lies on a stronger ground.
- The menu of a torrent is shorter: queue, copying and rare commands are one press further. If the details
  are open already, it offers them in a window of their own.
- The Pause button shows the speed it stops. The rocket opens speed limits and tells in amber what holds the
  speed.
- A magnet link can be downloaded without waiting for its file list.
- Ctrl+P finds settings and opens them in place.
- "Create .torrent" asks only for what is needed, and a torrent without trackers is no longer private by
  default. The add dialog also leads to sharing your own files.
- The details and the rows no longer repeat themselves, and the status bar shows the free space on the disk.

### On a Mac

- On a Mac the window has the system's own font and sizes, with one bar on top instead of two.

## 2.3.0 — 2026-12-17

BoltTorrent is an ordinary torrent client first: seeding through a VPN is now an extra for those who
publish torrents of their own. Please update from 2.2.0: it kept the processor busy all the time.

- BoltTorrent no longer takes about two processor cores while it seeds or waits, as 2.2.0 did.
- BoltTorrent runs on a Mac too: macOS 13 or later, Apple silicon and Intel, with the menu bar, the Dock
  and shortcuts with ⌘.
- Downloads and seeds stand in one list. Two tabs, as before, are a choice in **Settings → Layout** while
  seeding through a VPN is on.
- Seeding through a VPN (Air) is turned on in **Settings → Network**. Until then nothing in the window
  speaks of it. If you have used it, it stays on with everything as it was.
- "Intake" is no more: its tab is called "Downloads", and its network is simply the regular one. Your
  torrents, folders and settings stay.
- A torrent you have just created can be seeded at once on the regular network, from where its files are.
- Without seeding through a VPN, Statistics show what was sent and received, without a split by network.
- Classic is rebuilt. Torrents can be shown in groups: by status, category, tracker, folder or day added,
  and a group folds with a click.
- Classic has many more columns, and the table can scroll sideways instead of hiding them. The sorting,
  the columns and the groups are kept.
- In Classic, categories and tags are made, renamed and removed right in the sidebar; drag torrents onto
  one to file them. The sidebar also filters by tag, by folder, and by active or stalled torrents.
- The search understands conditions in both looks: `size:>1gb`, `ratio:<1`, `added:<7d`, `tag:linux`, and
  a minus before a word to exclude it. In Classic the button in the search box lists them.
- Select several torrents in Classic, and the panel below sums them up, with buttons for all of them.
- The buttons of Classic's toolbar are yours to choose: right-click the toolbar. What a double click does
  is a choice too, for downloads and for finished torrents apart.

## 2.2.0 — 2026-12-17

Please update from 2.1.0: its updater could leave the program folder to be deleted at the next sign-in.

- Updates are safe: they never delete the installed program, wait until files are moved, and start
  BoltTorrent again if something goes wrong.
- A tracker can no longer learn, through its certificate, the address that Air or a proxy hides. A
  tracker whose certificate chain is incomplete is refused.
- Torrents come over from qBittorrent with their folders, trackers, categories, limits and counters
  (**Settings → Downloads**, or the line over an empty Intake).
- Air's VPN adapter is picked from a list in **Settings → Network** and changes without a restart.
- Files you deleted or moved by hand are not downloaded again by themselves; the torrent says what is
  missing.
- Skipped files take no disk space, and finished files open in other programs while they seed.
- Finished downloads reach their folder even after a restart or a missing drive. While files are moved,
  the download says so, shows how far it is, and the computer does not go to sleep.
- Removing with files tells what could not be deleted, and never deletes for good without asking.
- Before a seeding limit deletes downloads that have already reached it, BoltTorrent asks, and can apply
  it only from now on. "Resume all" leaves finished downloads and their limits alone.
- A download no longer stays at 99% after a pause, connections hold longer, slow web seeds work, and a
  crafted magnet link or .torrent cannot take the program down.
- Several magnet links are looked up at once, so a dead one no longer holds up the rest.
- The blocklist loads even if the network comes up late, is refreshed daily and reads eMule lists.
- After sleep, torrents find their peers again at once.
- The time the computer was asleep no longer counts toward seeding limits.
- Windows warns a minute before sleep or shutdown after downloads, with a Cancel button.
- Lists with thousands of torrents, files, peers and articles stay quick, and long lists start several
  times faster. In the add dialog the wheel over a long file list moves only the list.
- The lock covers every window and stays after a restart. Panel windows go to the tray and come back
  with the main one.
- RSS rules without feeds take nothing, failed downloads are tried again, and the same torrent is never
  taken twice.
- Web UI: works behind an HTTPS proxy, uses far less traffic, survives a wrong port or certificate, and
  saving one setting in a qBittorrent client no longer changes others.
- Settings say "Saved" only once it is saved, quick changes do not undo each other, and a damaged
  settings file no longer resets everything.
- Categories can be renamed. Adding several torrents shows "1 of 20" and offers "Cancel all".
- Removing a tracker or a category can be undone. Errors from the engine are explained in Russian too.
- One broken search plugin no longer stops the others, and Python from the Microsoft Store is found.

## 2.1.0 — 2026-12-16

The first release on GitHub.

- Two networks in one client: Air seeds your own files only through the adapter you choose, with a
  kill switch, and Intake downloads on your regular connection.
- Automatic updates: BoltTorrent finds new versions on GitHub, checks their signature and installs them
  when you quit or while it sits in the tray. You can have it only tell you, or never check.
- Two looks, Tablo and Classic, each light and dark, in English and Russian.
- What qBittorrent 5.3.1 can do, including its Web UI and WebAPI: VueTorrent, Sonarr, Radarr and phone
  apps connect as they would to qBittorrent.
- Search across Torznab indexers and search plugins, RSS with download rules, watch folders, speed
  limits on a schedule.
- Statistics, awards, the Air health window and the What to fix list with a button for each problem.
- An installer for your user only, without administrator rights, and a portable zip.
