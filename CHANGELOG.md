# Changelog

What changes for you in each version. BoltTorrent shows the same list in the window of a newer version,
and at any time in **What's new**. The list in Russian: [CHANGELOG.ru.md](CHANGELOG.ru.md).

<!-- One "## X.Y.Z — YYYY-MM-DD" per version, newest first, with plain "- " items: one change each,
in the words of the person using BoltTorrent. What is not released yet stands under "## Next", written in the
commit that makes the change; tools/release.ps1 gives it the version and the date. A released version starts with
its cover and a link to its story (docs/releases), then the items under "###" headings. bolttorrent-sign puts the
items into the signed update file. -->

## 2.8.0 — 2026-12-23

![BoltTorrent 2.8: at home everywhere](docs/media/releases/2.8.0/cover.png)

**At home everywhere.** [What is new, in films](docs/releases/2.8.0.md)

### Linux

- BoltTorrent for Linux, for x86-64 and 64-bit ARM computers: an AppImage, which is one file to open and nothing to install, a
  .deb and an .rpm package, and an archive with an install script.
- On Linux the AppImage updates itself, as BoltTorrent does on Windows and on a Mac. If a new version does not start, the
  previous one comes back. A copy from a package tells you about a new version and how to get it.
- On Linux the window has a frame like the ones around it: its buttons stand where your desktop keeps them, the title bar
  moves the window, a double click on it maximises, the edges resize it. Where the desktop draws the frame itself
  (Hyprland, sway), there is no second one.
- On Linux BoltTorrent goes into the tray and comes back, can start there, and keeps its icon when the panel restarts.
  Where nothing shows tray icons (GNOME without its extension), the close button minimises the window, and Settings say
  why. A magnet link or a `.torrent` file opened while BoltTorrent runs brings its window to the front.
- Notifications on Linux have their buttons, a click on one opens BoltTorrent, and with the sound off they are silent.
  On a desktop that shows no notifications the window itself comes up before the computer goes to sleep.
- On Linux BoltTorrent can open when you sign in, and can open `.torrent` files and magnet links. Switched off, it hands them
  back to the program that had them. If you move the AppImage or download a newer one, all of this follows it.
- Seeding through a VPN works on Linux as it does on Windows and a Mac: Air uses the VPN's adapter only, stops when it goes and
  resumes when it is back. How to set up WireGuard, OpenVPN and NetworkManager for it:
  [Seeding through a VPN](docs/VPN.md#on-linux).
- On Linux names like `tun0` go to whichever VPN connects first. When another VPN has the name of Air's adapter, Air stops
  and asks whether it may use it. A new address from the same VPN is no question.
- On Linux the list of network adapters says which ones are VPNs, whatever they are called: `proton0` and `office` as well as
  `wg0`. The networks Docker makes for its containers stay out of it.
- On Linux, when only Air uses the VPN, one rule is needed so that the system's own answers to peers go through it too. **Air
  health** says when the rule is missing and has the command that adds it.
- On Linux BoltTorrent knows your other drives: while one is not connected, its torrents wait for it instead of saying
  that their files are gone. Deleted files go to the Trash of their own drive; where there is none, nothing is deleted
  and you are told.
- On Linux the computer does not fall asleep while something downloads, and downloads pause when a drive is nearly full,
  as on Windows and a Mac.
- On Linux your torrents come over from qBittorrent too, also from its Flatpak.
- On Linux BoltTorrent also opens on a computer without a graphics card, in a virtual machine and on a system without a single
  font. If it can't open its window, it says what is missing and which package to install.
- On Linux addresses, paths and the log are written in the monospace font your desktop uses.

### A home server

- BoltTorrent can run without a window on a computer that stays on, a home server for example. Start `bolttorrent-server`
  on Linux, or the app itself with `--server` on any system, and manage your downloads in the Web UI. It prints a password for
  the first sign-in. The server has a list and settings of its own, and its Web UI answers on that computer only until you
  open it to your network. [Step by step](docs/SERVER.md).
- An image for Docker for home servers, `ghcr.io/piwqust/bolttorrent`, for x86-64 and 64-bit ARM. It runs as an ordinary user,
  takes about 30 MB of memory with an empty list and 130 MB with 1000 torrents, and stops within Docker's ten seconds with your
  list saved. A second example puts all of it behind a VPN.
- The Web UI's built-in page can change its own user name and password, under Settings. On a new server a “Set a password”
  button takes you there, and the page speaks your browser's language.

### The Web UI

- The Web UI's page has a new look, that of the program itself. Classic, a table with the filters at the left and the
  details below, opens first; Tablo, with large numbers, is one button away. The colours are the theme you chose in
  BoltTorrent.
- The Web UI's page is made for a phone too: the list fits the screen, the main buttons are under the thumb, and holding
  a torrent selects several.
- In the Web UI's page a pause and a changed setting can be undone at once, a search and the keyboard work in the list,
  and thousands of torrents scroll smoothly.

### Downloading and peers

- A peer that gave you something or took something from you and then dropped off is called back by BoltTorrent itself:
  after about 10 seconds, a minute, 5 minutes, then more and more rarely for a day. No tracker has to name it again. It
  works while seeding too, and helps most when a torrent has few peers.
- After a pause or a restart of BoltTorrent a torrent calls the peers it had right away, before its trackers answer. Their
  addresses are kept on your computer, in a file of their own, for a week. In anonymous mode nothing is kept. When you
  switch a VPN on or off, or change the adapter or the proxy, they are forgotten: a peer that knew your old address does
  not learn the new one from such a call.
- Under “All” the Peers tab says “Reconnecting in 40 s” about a peer that is called back. Settings → Network → Peers has how
  many peers a torrent remembers: 50 unless you change it, 0 turns all of this off.
- A download that is slower than its share looks for more peers by itself. If the limit is 15 MB/s and five torrents are
  downloading, each has a share of 3 MB/s; without a limit the best speed of the last week counts. It tries the peers it
  knows and asks the DHT, and its trackers no sooner than they allow. If a search brings nothing, the next one waits
  longer, up to 15 minutes. The torrent's log says so, and Settings → Network turns it off.
- The folder of a torrent can hold only the files you chose. In **Settings → Downloads** name a folder for parts of
  unchosen files: what BoltTorrent has to download of them goes there, a few megabytes instead of files that look like
  whole ones. What such files have left in your folders moves there too. Choose a file later, and nothing of it is
  downloaded twice. If the folder is gone, you are told once for all torrents, and your files go on seeding.

### Adding torrents

- The category is the first line of the add dialog, always in sight, and the folder below it follows. It used to stand among
  the other options, below the folder it changes. The same goes for several torrents at once.
- Click a `.torrent` file or a magnet link while BoltTorrent is in the tray, and only a small window comes up, not the whole
  program: the torrent, its files and the folder, in the middle of the screen your pointer is on. After Download, Cancel or
  Esc BoltTorrent is still in the tray. More links you click meanwhile join the same window. It is as high as it needs to
  be, and you can drag it bigger for a long list of files. “Add torrent…” in the tray's menu opens it too.
- With the add dialog switched off, a link you click while BoltTorrent is in the tray is added without any window, and a
  notification says so. If something went wrong after the window had closed, a notification says that too.

### Classic

- The Trackers tab of Classic is a table: the seeds and the peers each tracker reports stand in columns of their own, and a
  click on a column's name sorts by it.
- A tracker that answers but doesn't say how many seeds and peers there are is marked “doesn't report”, with how many peers
  it sent. If a tracker gives these numbers only when asked for them separately, BoltTorrent does that right after the usual
  announce.
- The speed graph at the foot of Classic's sidebar has a half for each direction: download goes up, upload goes down. Each has
  a scale of its own, with its speed now and its peak beside it, so a fast upload no longer hides the download.
- That graph shows an average over about 5 seconds instead of jumping every second, and your speed limit as a dashed line.
  Point at it to read the time and both speeds. A right click switches it to 30 minutes or 24 hours, and its upper edge can be
  dragged. The Speed tab draws all torrents the same way.
- The ready-made speeds in the speed menu are yours to choose. “Edit speeds…” at its foot adds, changes and removes them, for
  download and for upload, and puts the usual ones back. The limits of one torrent have a list of their own. Type a speed with
  its unit, such as 750 KB/s or 40 MB/s, and the menu puts it in its place. The lists go along when you export your settings.
- “Other…” in the same menus sets a limit you type once, without adding it to the list. The speed boxes in “Category, tags,
  limits” have an arrow that opens the ready-made speeds.

### Faster and lighter

- After a start a long list is seeding again within a minute. Torrents had their short check three a second at most, and
  with 3000 of them the last one had to wait a quarter of an hour.
- Each drive opens its own torrents at a start. One that is busy or slow no longer holds up the torrents on the others, and
  the window does not stand still while the folders of the whole list are looked up.
- The start of a long list no longer waits for checks. While torrents of a drive are still being opened, a check that reads
  a whole torrent does not begin there, unless you ask for it.
- With thousands of torrents, what BoltTorrent works out every second for the whole list, the peers and their pieces above
  all, takes a small part of the processor time it took. A command of yours no longer waits for it.
- With thousands of torrents, every encrypted connection from another peer took up to half a second of the processor on
  Windows, and with many peers several cores were busy all the time. Now it takes next to nothing, however long the list.
- Thousands of torrents that seed and wait take a third of the processor time they took, and over a quarter less memory.
- In Tablo a list of thousands of torrents scrolls more lightly: it is sorted, filtered and counted when something in it
  changes, not again at every step of the wheel.
- On Windows BoltTorrent takes about a third of the processor time it took while nothing happens, and next to none while
  it is in the tray. A long list that only waits for others to come costs less too, on every system.
- Checking files on Windows takes noticeably less processor time, and on a fast drive a check is over sooner.
- A piece that is checked is read a megabyte at a time instead of in small parts. That spares a hard disk that others read from
  too, most of all when pieces are checked right before they are uploaded.
- The installer for Windows is a quarter smaller, and so is what it puts on the disk.

### Fixed

- A download no longer crawls while your other torrents upload a lot. Downloaded data waited for the disk in one line with
  everything read for uploads. With “Seed at once, check each piece on its first upload”, or after “Mark as complete”, a
  download from dozens of seeds could stay under 1 MB/s. Now it is written without waiting for the uploads, and torrents you
  add meanwhile open right away.
- The line that says why a download is slow names the disk only when downloaded data waits to be written. Uploads that wait for
  the disk are no reason for it.
- A file you did not choose can be missing or cut short, and the rest of the torrent is not checked for it any more: only
  the pieces it shares with your files are in doubt. The torrent counts as complete and seeds without them. When somebody
  has those pieces they are downloaded, and nothing is written over your files. When you check the files and nothing can
  tell whether your part of such a piece is right, the torrent's log says so, and the piece is downloaded again.
- Torrents moved over from qBittorrent use what it keeps in its `.unwanted` folders: those pieces are not downloaded
  again, and nothing in the folders is moved or deleted. The torrents you moved over earlier are looked through once, at
  the next start. A second copy that BoltTorrent had made is deleted when `.unwanted` has all of it.
- “Mark as complete” helps a torrent stuck at 99 % because of a file you did not choose and no longer have. It also keeps
  the pieces your files share with files you did not choose. 2.7 forgot them and downloaded them again, although they were
  on the disk.
- A piece that your file shares with a file you did not choose is looked for on the disk before anybody is asked for it. A
  torrent that has stood at 99 % since “Mark as complete” in 2.7 becomes complete without a download. BoltTorrent reads
  only such pieces, one at a time, after the whole list is loaded.
- “Add trackers from a list on the web” can be turned on before its address is typed. It used to refuse, and the box took
  no text until it was on.
- The “?” at “Reserve disk space for whole files” says why a big download can pause at the start on a hard disk.
- When the search in Settings finds nothing, it suggests a few things to type. In Portuguese, Hungarian and Chinese it did
  not understand its own examples; now it does.
- Through a VPN, or a line that takes smaller packets than usual, a connection over uTP broke off after its first
  packets. Now it carries on.
- Choosing a VPN for seeding for the first time no longer says that the adapter came back, and gives no award for it.
- A file downloading from a link could end up cut short if you took it off the list and put it back at once, and one you
  deleted could leave a piece of itself in the folder. Now neither happens.

## 2.7.0 — 2026-12-23

![BoltTorrent 2.7: ask away](docs/media/releases/2.7.0/cover.png)

**Ask away.** [What is new, in films](docs/releases/2.7.0.md)

### Updates

- Every new version has a window of its own: a cover, the main things with pictures and short films, and below them all
  the changes and what came in the versions you skipped.
- When a new version is ready, an “Update” button lights up in the title bar. A click opens what's new and restarts
  nothing by itself. The pop-up notes about versions are gone.
- A new version installs by itself when it is not in your way: as you quit, as you start, or while the window is
  hidden. BoltTorrent opens where it was.
- On a Mac BoltTorrent now updates itself as it does on Windows. If a new version does not start, the previous one
  comes back.
- On a Mac, BoltTorrent opened from the disk image or from Downloads moves itself to Applications if you agree.

### Adding and sharing

- A link to a file that is not a torrent downloads too: paste `https://…/file.zip`, choose the folder, and it stands in
  the list beside the torrents. Several download at once and the rest wait their turn. A paused one goes on where it
  stopped if the server allows it, and after a broken connection it goes on by itself. These downloads use the same VPN
  adapter, proxy and speed limit as your torrents.
- The add dialog says less at once: the torrent's name and size, the folder, one line with the other options, and the
  files. Enter starts the download. A long file name keeps its end, so the episode number stays in sight.
- Several torrents are added in one window. Files dropped together, pasted links and anything that comes while it is
  open stand in one list with one folder and one “Download” button, which does not wait for the links to be looked up.
- The folder opens a menu of your last ten folders and the folders of your categories, with the free space on each
  drive. A category's folder files the download there too.
- Before the download starts, the add dialog says how much space the ticked files lack, whether the drive is connected
  and whether the folder can be written to.
- A season is ticked with one click: when a torrent has many files, its folders start closed. Ctrl+F finds files by a
  part of the name, *.mkv or /regex/, and “Only these” ticks what it found.
- A torrent that is already in the list is shown there, and its new trackers are added to it with one button.
- Share a folder or a file with a friend by link: drop it on the window or press “Share a folder or file…” (it was
  “Create .torrent”), then Enter, and copy the link. The form for a tracker is next to it.
- A link to a web page no longer passes for a torrent: the add dialog says what it is and opens the page.

### Search and RSS

- Search works from the first minute. With no source of your own it looks in the Internet Archive for old films,
  music, books and programs, without Python or Jackett.
- “Where to search” is one window for every source: the Internet Archive, the sites you added, your Jackett or
  Prowlarr. Each has a switch. It replaces the plugins window.
- A slow source no longer holds back the others: results come as each one answers. A result you already have says so,
  for example “In the list” or “Downloading · 42 %”.
- “Download new episodes” on an episode in RSS or on a search result makes the next ones download by themselves. The
  series, the first episode and the quality are filled in for you.
- RSS rules read as words and have a switch each. While you change a rule, you see what fits it. A feed that moved keeps
  its items and rules: “Change the address…” is in its menu.
- Search and RSS work from the keyboard: arrows, Enter to download, Ctrl+Enter to download without questions. The add
  dialog opens over them and gives them back.

### The list

- Why is it slow? The details of a slow or waiting download name the reason in one sentence: its place in the queue, a
  speed limit, no seeds, silent trackers, a full or slow disk, nobody able to connect to you. Where something helps,
  its button is there. A torrent in error has a “Fix” button in its row.
- Drag a download to its place in the queue, or move it with Alt+↑ and Alt+↓. Several picked ones move together, and
  every waiting download says its place, such as “2nd in line”.
- “Resume all” starts only what “Pause all” stopped. A torrent you had paused yourself before that waits on.
- A torrent removed by mistake can be brought back within ten minutes: “Bring back” in the note or Ctrl+Z. It keeps its
  category, limits and place, and is not checked again. A removal with the files cannot be undone.
- Pick several torrents in Tablo, and the panel on the right speaks of all of them and acts on all of them.
- One bar shows how much is downloaded and, after that, how much you gave back on the way to the limit or the next
  milestone. The words under the name say the same: “sent 140 MB of 3.4 GB”.
- Rows keep their places while the pointer moves over the list, also when it is sorted by speed.
- Type the beginning of a name to go to that torrent. PageUp and PageDown move by a screen and select with Shift. When
  nothing in the list has the name, a button in Tablo looks for it on the web.
- One line over Tablo's list instead of two: “Rows” or “Table” and the filters on the left; order, search, RSS and “Add”
  on the right.

### Details

- Tablo's details begin with what you open them for: the time left, the speed, the folder and the files. Pieces and
  technical facts come last. In a narrow window the tabs stay words.
- Options save by themselves: a choice at once, a box on Enter or when you leave it. Esc puts back what was there. If a
  new category would move the files, BoltTorrent asks first.
- Check only the files you choose: “Check file” is in the menu of the Files tab, and Ctrl or Shift pick several. One film
  of a huge torrent is checked quickly, and a paused torrent stays paused. BoltTorrent offers to cut off what is extra at
  the end of a file. The Web API has it as `torrents/recheckFiles`.
- The speed chart covers the time before you opened it: the last half hour, day, week or month.
- In Tablo a peer shows its program, its whole address and how much came from it, and the Trackers page begins with
  whether they answer.

### Classic

- The percentage stands beside its bar and is easy to read in every theme. “Compact” fits 20 torrents where 13 stood.
- A line over the table names the filters that are on and removes each with a click.
- The View menu holds the columns, row height, groups and the double click. “Fit all the columns” is in the header's
  right-click menu.
- The Speed tab shows the torrent you picked, over half an hour, a day, a week or a month.
- Downloads can be dragged in the queue, and rows stand still under the pointer, as in Tablo.
- Alt or F10 opens the menu bar for the arrows, F2 renames, and Shift+Del asks whether to remove the torrent with its
  files.

### The window and Settings

- `.torrent` files have an icon of their own, on Windows and on a Mac: a dark sheet split by a glowing lightning. They no
  longer look like BoltTorrent itself.
- BoltTorrent can speak any language. A language is one file that anybody can translate and send: the window, the
  notifications, the Web UI and the installer all use it. Settings → General → “How to translate” tells how.
- Portuguese (Brazil), Hungarian and Simplified Chinese are in it from the start. A word that sounds wrong to you
  can be corrected the same way.
- You can try a translation of your own without building anything: put the file into BoltTorrent's folder, choose it in
  the list of languages, and see the new words each time you save it.
- A new BoltTorrent starts in the language of your system, if it speaks it well enough.
- Free up space: click the free space at the bottom to see what you have downloaded, biggest first or longest without
  uploads. Tick what is in the way and you see how much it frees; delete it or move it to another disk.
- The tiles answer at a glance when the queue will be done, how the upload goes and what each of the last seven days
  brought. In a low window they fold into one line, and Ctrl+H does it by hand.
- The search in Settings and Ctrl+P understand “at night”, “don't seed” or “port closed”, forgive a wrong letter and
  find a word typed in the other keyboard layout.
- Settings → Network says whether others connect to you. If nobody does, it tells which port to open on the router, or
  asks the router for you.
- Settings have clearer places: “Queue and seeding”, “Remote access”, all about peers in “Network”. When something is
  wrong, the button that helps stands beside it. New there: “Don't seed” and notifications without a sound.
- “When downloads finish” is in Settings → Downloads too: quit BoltTorrent, sleep or shut down once the whole queue is
  downloaded.
- F1 or ? shows the keyboard shortcuts that work where you are.
- Notes at the bottom join into one (“Torrents added: 5”), wait while the pointer is over them and close with Esc.
- In Statistics the awards stand right under the chart. The new trophies come alive, the latest one is large, and the
  next ones show how much is left: the less it is, the more colour a trophy has.
- Statistics begin with how much, on which days and which torrents give the most. The month in review can be shared as
  a picture, with the torrent's name on it only if you tick it.
- The log is sorted by days and shows one kind of event or one torrent. “Copy for a report” copies it for GitHub
  without names of torrents, addresses and folders.
- On a new install, the files of deleted torrents go to the Recycle Bin. If you already use BoltTorrent, nothing
  changes: the choice is in Settings → Downloads.

### Fixed

- A torrent that was complete is no longer downloaded again unless you say so. When its files are not found, it stands,
  says where it looked, and offers to point at the folder, check again or “Download again”.
- Torrents added before 2.5.0 whose names were read wrongly find their files again at the next start. So do files that
  qBittorrent saved with “_” in place of letters it could not read. Nothing on the disk is renamed.
- Pause, start and check answer at once, also while a big list loads or the disk is busy: the row says “Pausing…”,
  “Starting…” or “Will be checked”. A pause stops the traffic right away, and you can still take back what has not begun.
  The Web API no longer keeps a program waiting for minutes: it says that the command is accepted, and
  `bolttorrent_asked` in `torrents/info` tells what is still to be done.
- Opening a .torrent or a magnet link while BoltTorrent is open reaches its window again. On some computers it waited half
  a minute and ended with an error. If it still cannot be handed over, the message names what was not taken and how to
  add it.
- “Use existing folder…” accepts the folder the torrent already has when the files in it have other names.
- “Move up in queue” and “Move down in queue” move a download by one place again, also when some downloads have
  finished.
- “Delete with files” no longer asks for another folder when a second torrent uses the same files: it says so and
  keeps them.
- Enter no longer presses “Delete” where the files can't be brought back. And when a new share limit would at once take
  torrents together with their files, BoltTorrent asks first.
- If the VPN goes away, seeding through it stops at once, even while BoltTorrent is busy with a long command.
- The Mac disk image shows its picture with the arrow and its icons again.
- macOS no longer asks about folders and the local network again after every version. The first start of this one asks
  for the last time.
- The mini window shows uploads too. It can also pause everything and open the main window.
- An RSS rule without words can no longer be saved by accident for every feed.
- Classic no longer slows down with thousands of torrents as the pointer moves over the table.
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
