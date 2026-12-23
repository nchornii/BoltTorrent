<!-- of the source: docs/releases/2.7.0.md is written from this by py -3.12 tools/films/release_page.py 2.7.0 -->
# BoltTorrent 2.7: ask away

![BoltTorrent 2.7: ask away. The search box of BoltTorrent up close: “at night” finds other limits on a schedule, “port closed” finds incoming connections](../media/releases/2.7.0/cover.svg)

Why is a download slow, where is the next episode, what was that I just removed? BoltTorrent 2.7 answers in its own window,
and that window is calmer now and speaks five languages.

<table>
<tr>
<td width="50%" valign="top">{{film design | The window of 2.6 turns into the one of 2.7: two lines over the list become one, the switch between rows and table stands at its left end, the tiles get charts, and Ctrl+H folds them into a line}}<br><b>A calmer window.</b> One line over the list instead of two, and tiles that say more: when the queue will be done, how uploads go, what came in on each of the last seven days. <b>Ctrl+H</b> folds them away.</td>
<td width="50%" valign="top">{{film slow | Four slow downloads, and the details say why each one is: nobody has all of it, the disk is full, a limit of its own, no tracker answers. A click on Announce now, and it runs}}<br><b>Why is it slow?</b> The details name the reason in one sentence: a speed limit, the queue, no seeds, a full disk, nobody able to connect to you. Where something helps, its button is next to it.</td>
</tr>
<tr>
<td valign="top">{{film find | An episode is found. Download new episodes is pressed, its title comes apart into the series, the episode and the quality, and the next episodes come into the list and download}}<br><b>Find one, get the next ones.</b> Search works from the first minute: with no source of your own it looks in the Internet Archive. <b>Download new episodes</b> on a result or in RSS, and the rest of the series comes by itself.</td>
<td valign="top">{{film list | Two waiting downloads are dragged to the front of the queue together. One is removed by mistake and becomes a note; Bring back puts it in its place again}}<br><b>Drag it up, bring it back.</b> Take a waiting download by its row and drop it where you want it. One removed by mistake returns to its place for ten minutes: <b>Bring back</b> in the note, or Ctrl+Z.</td>
</tr>
<tr>
<td valign="top">{{film link | A link to an .iso file is pasted. It comes apart into the name, the size and the folder, and the file downloads in the list among the torrents. The connection breaks and it goes on by itself}}<br><b>Any file by its link.</b> Paste <code>https://…/file.zip</code>, and it downloads in the same list as the torrents, through the same VPN and speed limit. When the connection breaks, it goes on by itself.</td>
<td valign="top">{{film lang | In the list of languages one after another is chosen, and the words of the window change to Russian, Hungarian, Portuguese and Chinese}}<br><b>It speaks your language.</b> Portuguese (Brazil), Hungarian and simplified Chinese join English and Russian. A language is one file, and anybody can send one: <b>Settings → General → How to translate</b>.</td>
</tr>
</table>

**Thirteen more**, in three groups. A click opens a group, and each line in it shows its film.

<details>
<summary><b>Adding and sharing</b>: several at once, a folder by link</summary>
<br>

<div align="right">

{{open several | Several at once. Dropped files and pasted links in one window | Three .torrent files are dropped on the window and two pasted links join them: one list, one folder, one button. Download 5 is pressed, and the same list downloads.}}
Files dropped together, pasted links and anything that comes while the window is open stand in one list, with one folder and one **Download** button. It does not wait for the links to be looked up.

{{shut}}
{{open share | Share a folder by link. Drop it on the window, press Enter, send the link | A folder is dropped on the window. Enter, and its path turns into a link. The link goes to a friend, whose BoltTorrent downloads the folder straight from this computer.}}
Drop a folder or a file on the window, press Enter and send the link. Your friend opens it in any torrent app and downloads straight from your computer, so keep BoltTorrent running.

{{shut}}

</div>

</details>

<details>
<summary><b>The list</b>: check chosen files, complete stays complete, answers at once, free up space</summary>
<br>

<div align="right">

{{open check | Check only the files you choose. One film out of a huge torrent, and it stays paused | Three of six files are picked with Ctrl and checked, the others are left alone. One is whole, one is whole with something extra at its end, one is damaged. The torrent stays paused.}}
Pick files with Ctrl or Shift in the **Files** tab and choose **Check files** in their menu. One film out of a huge torrent is checked quickly, and a paused torrent stays paused. What is extra at the end of a file can be cut off.

{{shut}}
{{open kept | A complete torrent stays complete. It never downloads again by itself | The files of a complete torrent were moved. It stands and says where it looked, and downloads nothing. Use existing folder is pressed, the files are checked, and it seeds again.}}
When the files of a complete torrent are not found, it stands and says where it looked. Point it at the folder, check again, or download again if you say so. Torrents from before 2.5.0 whose names were read wrongly find their files at the next start, and so do files that qBittorrent saved with “_” in their names.

{{shut}}
{{open now | Answers at once. Pause, start and check, also while a big list loads | While a long list loads, pause is pressed: the row says pausing in the same moment and the traffic stops. A start waits its turn, a pause pressed by mistake is taken back.}}
**Pause**, **Start** and **Check** answer in the same moment, also while a big list loads or the disk is busy: the row says “pausing…”, “starting…” or “will be checked”. A pause stops the traffic right away, and what has not begun can still be taken back.

{{shut}}
{{open readme/space | Free up space. What takes the most stands first | A disk with 317 MB left, its bar made of the torrents on it. The two biggest are ticked and deleted, and 111 GB are free.}}
Click the free space at the bottom of the window. What you downloaded stands biggest first, or longest without uploads. Tick what can go, then delete it or move it to another disk.

{{shut}}

</div>

</details>

<details>
<summary><b>The window and Settings</b>: a denser Classic, ask in your own words, can others reach you, trophies, the month as a picture, updates, an icon</summary>
<br>

<div align="right">

{{open classic | A denser Classic. 20 rows where 13 stood | In the View menu Rows, Compact is pressed, and the rows of the table close up. Two filters are chosen in the side bar, and their names lie down in a line over the table with a cross for each.}}
**View → Rows → Compact** fits 20 torrents where 13 stood, and the percent stands beside its bar. A line over the table names the filters that are on and removes each with a click.

{{shut}}
{{open ask | Ask in your own words. At night, bigger text, port closed | The search box of Settings. At night finds other limits on a schedule, don't seed finds the button Don't seed, a word with a missing letter finds Language, and port closed typed in the wrong keyboard layout finds Incoming connections.}}
The search in Settings and **Ctrl+P** understand “at night”, “don't seed” or “port closed”. They forgive a wrong letter and find a word typed in the other keyboard layout.

{{shut}}
{{open reach | Can others reach you? Settings, Network says it, and asks the router for you | Incoming connections: nobody so far. Ask the router is pressed, the router opens the port, and the first ones come in.}}
**Settings → Network** says whether others connect to you. If nobody does, it tells which port to open on the router, or asks the router for you.

{{shut}}
{{open awards | New trophies. They come alive, each in its own way | The awards in Statistics. Old-timer has one day to go, it is earned, and it grows in the large place as a tree with blossoms, leaves and an owl.}}
The awards in Statistics are drawn anew and move. The latest one is large, and the next ones show how much is left: the less it is, the more colour a trophy has.

{{shut}}
{{open month | Your month as a picture. A torrent's name is on it only if you tick it | The month in review as a picture. A tick puts the torrent's name on it, another click takes it off. Copy, and Ctrl+V lays it into a chat.}}
**Picture** beside the month in review in Statistics makes one you can copy or save. The name of your best torrent is on it only if you tick it.

{{shut}}
{{open update | Updates out of your way. As you quit, start, or hide the window | A ring in the title bar fills and becomes the button Update. A click opens what's new and restarts nothing. Quit, and the windows come back with 2.7 where they were.}}
When a version is ready, **Update** lights up in the title bar. It opens what's new and restarts nothing by itself: the new version installs as you quit, as you start, or while the window is hidden. On a Mac BoltTorrent now updates itself too.

{{shut}}
{{open icon | An icon for .torrent files. They no longer look like the program itself | A folder of .torrent files that all look like BoltTorrent. Each of them turns round and gets its own icon: a dark sheet split by a glowing lightning.}}
`.torrent` files have an icon of their own on Windows and on a Mac: a dark sheet split by a glowing lightning.

{{shut}}

</div>

</details>

**Also:** opening a `.torrent` or a magnet link while BoltTorrent is open reaches its window again. “Resume all” starts only what “Pause all” stopped. RSS rules read as words and have a switch each. F1 shows the shortcuts that work where you are. The log is copied for a report without names, addresses and folders. On a new install, the files of deleted torrents go to the Recycle Bin.

Thank you to **@igorcesarcode** for the Portuguese translation (#5), to **@1983lynx**, who found and described checking chosen files (#42), old names that made 2.6 download files again (#43), qBittorrent's files with “_” in their names (#44), torrents that would not open in a running BoltTorrent (#49) and commands that gave no answer (#50), to **@matiasarce-debug**, who asked for files by a link (#46), and to **@expamandro**, who asked for Hungarian (#45).

**@UkrZilla**'s Mac that never gets past the bouncing icon (#18) is still open. Linux (#13, **@Ritul13**) and the Docker image (#35, **@rohoal1012**) are not in this version.

<!-- only here -->
[Download](https://github.com/Piwqust/BoltTorrent/releases/tag/v2.7.0) · [All changes](../../CHANGELOG.md)
<!-- /only here -->
