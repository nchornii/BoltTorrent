// Questions and answers. Everything here is stated in the README. a: plain HTML.
import { site } from './site';
export type Question = { id: string; q: string; a: string };
export type Chapter = { id: string; t: string; list: Question[] };
export const faq: Chapter[] = [
  { id: 'first-start', t: 'The first start', list: [
    { id: 'smartscreen', q: 'Windows says it protected my PC', a: '<p>BoltTorrent has no paid code signature yet, and SmartScreen warns about every new file without one. Press <b>More info</b>, then <b>Run anyway</b>. If you would like to be sure first, <a href="/download/#check">check the file</a>: the download page does it for you.</p>' },
    { id: 'gatekeeper', q: 'My Mac refuses to open it', a: '<p>Apple has not notarized the app, so macOS stops the first start. Open <b>System Settings, Privacy &amp; Security</b> and press <b>Open Anyway</b>. It asks only once.</p>' },
    { id: 'which-mac', q: 'Which Mac download is mine?', a: '<p>Open the Apple menu, <b>About This Mac</b>. A chip whose name starts with M takes Apple silicon. An Intel processor takes Intel.</p>' },
    { id: 'appimage', q: 'The AppImage does not open', a: '<p>A downloaded file may not run until you allow it. In its properties switch on <b>Executable as a program</b>, or type <code>chmod +x</code> and its name in a terminal. If it says that it cannot be mounted, start it with <code>--appimage-extract-and-run</code>.</p>' },
    { id: 'firewall', q: 'The firewall asks something', a: '<p>Allow it. Then other peers can connect to you, which means more of them to take pieces from and to give pieces to. On a Mac there is a second question about the local network: that one lets BoltTorrent open the port on your router.</p>' },
    { id: 'admin', q: 'Does it need administrator rights?', a: '<p>No. The installer works for your user only: a folder of its own, a Start menu shortcut and an entry in Settings, Apps. Opening .torrent files and starting with Windows are boxes you tick. The AppImage for Linux is not installed at all; only its packages ask for a password.</p>' },
  ] },
  { id: 'list', t: 'Your list and your files', list: [
    { id: 'where', q: 'Where are my list and settings kept?', a: '<p>On Windows in <code>%APPDATA%\\bolttorrent</code>, on a Mac in <code>~/Library/Application Support/BoltTorrent</code>, on Linux in <code>~/.local/share/bolttorrent</code>. They survive every update, and an uninstall too, unless you tick <b>Also delete my list and settings</b> in the installer for Windows. Then they go to the Recycle Bin.</p>' },
    { id: 'backup', q: 'How do I make a backup, or move to another computer?', a: '<p>Settings, General, <b>Export settings</b> puts settings, categories, tags, RSS rules and the speed schedule in one file, with the torrent list too if you want it. An import shows what will change before it changes anything.</p>' },
    { id: 'recover', q: 'My torrent list is gone or damaged', a: '<p>If the data folder has a readable backup of the list, BoltTorrent offers to restore it at the start and shows its date and how many torrents it holds. The damaged file is kept beside it. Downloaded files are stored apart and are not touched.</p>' },
    { id: 'remove-files', q: 'Can I delete a few files and keep seeding the rest?', a: '<p>Yes, since 2.6. Right-click a file or a folder in the torrent’s Files and choose <b>Delete from disk</b>. The others stay whole. Tick a deleted file to download it again.</p>' },
    { id: 'seedless', q: 'A torrent stopped. Why?', a: '<p>The list says it in a word: Paused, Low disk space, Not all files, Limit reached. The hint over the word gives the numbers. If something is wrong, it also stands in <b>What to fix</b> with a button that deals with it.</p>' },
  ] },
  { id: 'updates', t: 'Updates', list: [
    { id: 'how-updates', q: 'How does it update?', a: '<p>It looks for a new version twice a day, fetches it in the background and installs it when that is in nobody’s way: as you quit, as you start, or while the window has been hidden for ten minutes with nothing downloading. An <b>Update</b> button in the title bar shows what is new first. In <b>Settings, General, Updates</b> you can have it only tell you, or never look.</p>' },
    { id: 'signed', q: 'What if somebody swaps the file?', a: '<p>Each release carries an Ed25519 signature made with a key that only the maintainer has. A file that does not match it is never run. If the new files cannot be put in place, the old ones come back and the old version starts again.</p>' },
    { id: 'portable-updates', q: 'Do the other copies update themselves too?', a: '<p>The Mac app does, if it stands in Applications, and so does the AppImage for Linux. A portable copy, a .deb and an .rpm tell you that a version is out, and you replace them yourself. A server says so in its log.</p>' },
  ] },
  { id: 'network', t: 'Network', list: [
    { id: 'need-vpn', q: 'Do I need a VPN?', a: '<p>No. BoltTorrent downloads and seeds on your regular connection like any torrent client. <a href="/vpn/">Seeding through a VPN</a> is an extra that stays off until you turn it on.</p>' },
    { id: 'my-vpn', q: 'Does it work with my VPN?', a: '<p>With any adapter Windows lists in Network Connections that has an address: WireGuard, OpenVPN, Tailscale and others. On a Mac those are the <code>utun</code> interfaces the VPN app makes, on Linux names such as <code>wg0</code> or <code>tun0</code>. BoltTorrent does not set up the VPN. It only refuses to seed through anything else.</p>' },
    { id: 'tools', q: 'Will Sonarr and Radarr find it?', a: '<p>Yes. Turn on the Web UI in Settings, Remote access and add BoltTorrent to them as a qBittorrent. <a href="/from-qbittorrent/#tools">How to connect them</a>.</p>' },
  ] },
  { id: 'about', t: 'About the program', list: [
    { id: 'fork', q: 'Is it a fork of qBittorrent?', a: '<p>No. The engine is a fork of <a href="https://github.com/ikatson/rqbit">rqbit</a>, written in Rust, and the window is native, drawn with GPUI. BoltTorrent follows qBittorrent’s features and Web API so that the same tools work with it.</p>' },
    { id: 'linux', q: 'Linux?', a: '<p>Yes, since 2.8, for x86-64 and 64-bit ARM: <a href="/download/">an AppImage that updates itself</a>, a .deb, an .rpm and an archive. The tray, notifications, magnet links and seeding through a VPN work as on the other two. It was tried on sway, labwc and GNOME’s compositor, and not yet on KDE.</p>' },
    { id: 'server', q: 'Can it run on a server, without a window?', a: `<p>Yes, since 2.8. There is an image for Docker, <code>ghcr.io/piwqust/bolttorrent</code>, and a program for Linux. You manage it from a browser, and Sonarr and Radarr take it for qBittorrent. <a href="${site.repo}/blob/main/docs/SERVER.md">Step by step</a>.</p>` },
    { id: 'languages', q: 'Which languages does it speak?', a: `<p>English, Russian, Portuguese of Brazil, Hungarian and Simplified Chinese. A translation is one file that anybody can correct, and a new language is one file more: <a href="${site.repo}/tree/main/languages#readme">how to translate it</a>.</p>` },
    { id: 'legal', q: 'Is it legal to use?', a: '<p>BoltTorrent is a general-purpose BitTorrent client, like qBittorrent or Transmission. BitTorrent is a way to move files. Share what you have the right to share: your own work, openly licensed media, Linux images and the like.</p>' },
    { id: 'cost', q: 'What does it cost?', a: `<p>Nothing. No ads, no account. It is free software under the <a href="${site.links.licence}">GPL, version 3 or later</a>: use it, read it, change it, share what you changed under the same licence. The name and the logo stay with this one.</p>` },
    { id: 'found-a-bug', q: 'I found a mistake', a: `<p>Write it down <a href="${site.links.issues}">on GitHub</a>. Much of the last two versions came from such reports.</p>` },
  ] },
];
/** Everything BoltTorrent talks to besides the peers and trackers of your torrents. */
export const talksTo = [
  { t: 'GitHub', when: 'Twice a day', d: 'Asks whether a new version is out. GitHub sees your address and the version you run.', off: 'Settings, General, Updates, Don’t check' },
  { t: 'RSS feeds', when: 'If you add one', d: 'Fetches the feeds you listed.', off: 'Off until you add a feed' },
  { t: 'Search', when: 'When you search', d: 'Asks the indexers and plugins you connected.', off: 'Off until you connect one' },
  { t: 'Tracker lists', when: 'If you give an address', d: 'Fetches a list of trackers for new downloads, every 6 hours.', off: 'Off by default' },
  { t: 'Peer countries', when: 'If you switch it on', d: 'Downloads the DB-IP Lite table once a month and looks countries up on your computer.', off: 'Off by default' },
  { t: 'E-mail', when: 'If you set it up', d: 'Sends a message through your own mail server when a download finishes.', off: 'Off by default' },
  { t: 'DynDNS', when: 'If you set it up', d: 'Looks up your public address every 30 minutes and tells DynDNS or No-IP when it has changed.', off: 'Off by default' },
];
