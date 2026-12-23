<!-- of the source: docs/releases/2.8.0.md is written from this by py -3.12 tools/films/release_page.py 2.8.0 -->
# BoltTorrent 2.8: at home everywhere

![BoltTorrent 2.8: at home everywhere](../media/releases/2.8.0/cover.svg)

BoltTorrent now runs on Linux, and on a home server without a window. A long list is ready much sooner, too: in our test
all 3,170 torrents were running half a minute after a start, where 2.7 took 16 minutes.

<table>
<tr>
<td width="50%" valign="top">{{film linux | One window goes on downloading while the desktop around it changes from Windows to a Mac to Linux. Then the AppImage, one file, replaces itself with a newer version}}<br><b>On Linux too.</b> The same window, with the tray, notifications, magnet links and seeding through a VPN. The AppImage is a single file that updates itself. There are a .deb, an .rpm and an archive as well: <a href="../INSTALL.md#linux">how to install it</a>.</td>
<td width="50%" valign="top">{{film server | The window closes into its own progress bar, which becomes the light on a small server. A browser and a phone show the same list, and a tap on the phone changes both}}<br><b>On a home server.</b> No window, only a Docker image or a plain program that you manage from the browser. Sonarr and Radarr connect to it as to qBittorrent. With 1,000 torrents it takes 130 MB of memory: <a href="../SERVER.md">how to run it</a>.</td>
</tr>
<tr>
<td valign="top">{{film start | The list closes until each of its 3,170 torrents is one line. In 2.7 they light three a second, and the clock stops at 16:03. In 2.8 a wave goes out from each drive, and all are lit at 0:32}}<br><b>A long list is ready at once.</b> Each drive opens its own torrents, and none of them waits for the slowest. A full check begins only when the rest of the list is loaded.</td>
<td valign="top">{{film back | A peer lets go and the speed drops. The tab counts down, the peer is called and comes back with its speed. After a restart the same peers are there again}}<br><b>Good peers come back.</b> A peer that gave you something and dropped off is called again after 10 seconds, a minute, 5 minutes, then more and more rarely for a day. No tracker has to name it. It works while seeding, and right after a restart.</td>
</tr>
<tr>
<td valign="top">{{film parts | Three of eight files are ticked. The ghosts of the others in the folder shrink to the slivers they really weigh and slide into one folder for parts}}<br><b>Only the files you chose.</b> A piece can lie half in a file you did not tick, and that half has to come too. Give such halves a folder of their own in <b>Settings → Downloads</b>, and yours holds your files alone.</td>
<td valign="top">{{film tray | A magnet link is clicked on a web page, and a small window grows out of the taskbar beside the icon in the tray. Two more links land in it. Download 3 is pressed, and it runs back into the icon}}<br><b>Only the window you need.</b> With BoltTorrent in the tray, a magnet link or a <code>.torrent</code> brings up the small add window and nothing else. Links you click while it is open join it.</td>
</tr>
</table>

**Eight more**, in three groups. A click opens a group, and each line in it shows its film.

<details>
<summary><b>Downloading</b>: more peers for a slow one, nothing twice</summary>
<br>

<div align="right">

{{open more | More peers for a slow download. It looks for them by itself | Five walls of peers under a line at 3 MB/s, five downloads that share 15 MB/s. One has a single peer. New ones drop into the hole and bring it up to the line, and the five are one full bar.}}
With a limit of 15 MB/s and five downloads, each has a share of 3 MB/s. One that stays below its share calls the peers it knows and asks the DHT. Its trackers are asked no sooner than they allow. If nothing comes of it, the next search waits longer, up to 15 minutes.

{{shut}}
{{open disk | Nothing comes twice. What is on the disk is looked for there first | A torrent stands at 99.9 %. The gaps in its map of pieces are filled from the disk below, not from the net, and it is complete.}}
Torrents brought over from qBittorrent use what it keeps in its `.unwanted` folders. A torrent that has stood at 99 % since “Mark as complete” in 2.7 becomes complete without a download: BoltTorrent reads the missing pieces from your disk before it asks anybody for them.

{{shut}}

</div>

</details>

<details>
<summary><b>The window and the browser</b>: a graph with two halves, trackers in columns, your own speeds, a new Web UI</summary>
<br>

<div align="right">

{{open graph | A graph with two halves. Download goes up, upload goes down | The tangled speed graph of Classic comes apart along a middle line: download above it, upload below it, each with its own scale and a dashed line for the limit.}}
In Classic each direction has a scale of its own, so a fast upload no longer hides the download. The line is an average over about 5 seconds. Point at it for the time and both speeds, or right-click it for 30 minutes or 24 hours.

{{shut}}
{{open trackers | Trackers in columns. Seeds, peers and the next announce | Grey lines of text fall apart into columns. A click on Seeds, and the rows change places.}}
Classic's **Trackers** tab is a table, and a click on a title sorts it. A tracker that answers without numbers is marked “doesn't report”, with how many peers it sent.

{{shut}}
{{open speeds | Your own speeds in the menu. Any value, for one torrent too | Forty MB/s is typed, and the chip drops into its place among the others. The speed menu has it.}}
**Edit speeds…** at the foot of the speed menu has a list for download, one for upload and one for the limits of a single torrent. **Other…** sets a speed you type once.

{{shut}}
{{open web | A new Web UI. In the program's two looks, and made for a phone | One press turns the table into Tablo and back. Then the page narrows to a phone: the columns become the second lines of the rows, the filters a strip of chips, and Add goes down under the thumb.}}
The page you open in a browser looks like the program now, in the colours of your theme. Classic opens first, Tablo is one button away. On a phone the main buttons are under the thumb, and holding a torrent selects several. A pause or a changed setting can be undone at once. VueTorrent and other pages work as before.

{{shut}}

</div>

</details>

<details>
<summary><b>Lighter, and safe on Linux</b>: a smaller program, the right VPN</summary>
<br>

<div align="right">

{{open lighter | A lighter program. 88 MB where it was 119 | The window breaks into 119 megabytes, 31 fall out, and 88 close up. In 2.7 the whole list lights up every second, in 2.8 one number, and the processor's columns sink from 29 to 8 percent.}}
On Windows the installer went from 65 to 50 MB. A window in which nothing happens takes about a third of the processor time it took, and next to none in the tray. Our list of 3,170 torrents took about a quarter of a processor core at rest, and takes 6 to 10 % of one now.

{{shut}}
{{open vpn | The right VPN on Linux. It asks before it seeds through another | The tag tun0 drops from the VPN at home and is caught by the one at work. A gate shuts, seeding stops and asks. The VPN at home is back, takes the tag, and seeding goes on.}}
Seeding through a VPN uses its adapter only and stops when that goes. Names like `tun0` are given out in turn, so tomorrow it can be your work's VPN: BoltTorrent notices and asks first. [How to set it up](../VPN.md#on-linux)

{{shut}}

</div>

</details>

**Also:** a download no longer crawls while your other torrents upload a lot; in our test on a slow disk it went from under 1 MB/s to the 50 MB/s we allowed it. The add dialog begins with the category, and the folder below it follows. Through a VPN, uTP connections no longer break off after their first packets. “Add trackers from a list on the web” can be turned on before its address is typed. A file downloading from a link could end up cut short if you took it off the list and put it back at once; that is fixed. An encrypted connection finds its torrent at once, where 2.7 went through the whole list for each: with 3,165 torrents that alone kept more than one processor core busy.

Thank you to **@leonardobetti**, who wrote the first version for Linux (#47), and to **@Ritul13**, who asked for it (#13). **@1983lynx** described thirteen of these changes with measurements and tables (#51, #53 to #57, #59 to #63, #65, #66). **@rohoal1012** asked for the Docker image (#35) and found the switch that would not turn (#52), and **@adrianmak** asked for the small window (#58).

BoltTorrent for Linux was tried on sway, labwc and in GNOME's compositor, and not yet on KDE or on an ARM computer. If something is wrong there, please [tell us](https://github.com/Piwqust/BoltTorrent/issues). **@UkrZilla**'s Mac that never gets past the bouncing icon (#18) is still open.

<!-- only here -->
[Download](https://github.com/Piwqust/BoltTorrent/releases/tag/v2.8.0) · [All changes](../../CHANGELOG.md)
<!-- /only here -->
