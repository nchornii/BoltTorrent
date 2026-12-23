// The download sheet: the files with their published sums, and what is true of each system. Facts come from the README.
import release from './release.json';
import { builds, site } from './site';

const mb = (n: number) => (n / 1e6).toFixed(1) + ' MB';
const kinds: [RegExp, string][] = [[/setup\.exe$/, 'Windows, installer'], [/\.zip$/, 'Windows, portable'], [/macos-arm64/, 'Mac, Apple silicon'], [/macos-x86_64/, 'Mac, Intel'], [/universal/, 'Mac, both kinds in one'],
  [/^bolttorrent-linux-x86_64\.AppImage$/, 'Linux, AppImage'], [/^bolttorrent-linux-arm64\.AppImage$/, 'Linux, AppImage for ARM'], [/^bolttorrent-linux-x86_64\.deb$/, 'Linux, .deb'], [/^bolttorrent-linux-arm64\.deb$/, 'Linux, .deb for ARM'], [/^bolttorrent-linux-x86_64\.rpm$/, 'Linux, .rpm'], [/^bolttorrent-linux-arm64\.rpm$/, 'Linux, .rpm for ARM'],
  [/^bolttorrent-linux-x86_64\.tar\.gz$/, 'Linux, archive with install.sh'], [/^bolttorrent-linux-arm64\.tar\.gz$/, 'Linux, the archive for ARM'], [/^bolttorrent-server-linux-x86_64/, 'The server without a window'], [/^bolttorrent-server-linux-arm64/, 'The server for ARM']];
/** Every file of the release, in the order of the table. */
export const files = kinds.map(([re, kind]) => { const f = release.files.find((x) => re.test(x.name))!; return { ...f, kind, mb: mb(f.size), href: `${site.repo}/releases/download/v${release.version}/${f.name}` }; });

/** In the order of the row under the button. */
export const row = [
  { b: builds.setup, d: 'For your user only, no administrator rights' },
  { b: builds.portable, d: 'Unpack and run. You replace the files yourself' },
  { b: builds.arm, d: 'About This Mac says “Chip”, then Apple M1 or later' },
  { b: builds.intel, d: 'About This Mac says “Processor”, then Intel' },
  { b: builds.appimage, d: 'One file for every distribution. It updates itself' },
  { b: builds.appimageArm, d: 'uname -m says aarch64' },
  { b: builds.deb, d: 'Debian, Ubuntu, Mint. For ARM it is in the list below' },
  { b: builds.rpm, d: 'Fedora, RHEL, AlmaLinux. For ARM it is in the list below' },
];

export const terminal = [
  { os: 'windows', t: 'PowerShell', c: 'Get-FileHash .\\bolttorrent-setup.exe', d: 'Prints the sum in capitals. They mean the same.' },
  { os: 'mac', t: 'Terminal', c: 'shasum -a 256 bolttorrent-macos-arm64.dmg', d: 'For an Intel Mac the file is bolttorrent-macos-x86_64.dmg.' },
  { os: 'linux', t: 'Linux', c: 'sha256sum bolttorrent-linux-x86_64.AppImage', d: 'For ARM the name ends in arm64.' },
  { os: 'both', t: 'GitHub CLI', c: 'gh attestation verify bolttorrent-setup.exe --repo Piwqust/BoltTorrent', d: 'Shows that the file was built by the repository itself.' },
];

type Fact = { t: string; d: string }; // d: plain HTML
export const facts: Record<'windows' | 'mac' | 'linux', Fact[]> = {
  windows: [
    { t: 'It needs', d: 'Windows 10 or 11, 64-bit, and a graphics adapter with Direct3D 11: the window is drawn on the GPU.' },
    { t: 'The program', d: '<code>%LOCALAPPDATA%\\Programs\\BoltTorrent</code>, a Start menu shortcut and an entry in Settings, Apps.' },
    { t: 'Your list', d: '<code>%APPDATA%\\bolttorrent</code>, with your settings. Both survive updates and uninstalling.' },
    { t: 'Updates', d: 'It looks twice a day and fetches a new version in the background. It installs it as you quit, as you start, or while the window has been hidden for ten minutes with nothing downloading. A portable copy only tells you.' },
    { t: 'Repairing', d: 'Run the installer again. It updates, repairs, changes the options or uninstalls, and lists what it is about to change.' },
    { t: 'Removing', d: 'Settings, Apps, BoltTorrent. Your list and settings stay unless you tick “Also delete my list and settings”. Then they go to the Recycle Bin.' },
    { t: 'From a script', d: '<code><span>bolttorrent-setup.exe</span> <span>--install</span> <span>--quiet</span></code>. The rest is under <code><span>--help</span></code>, with the exit codes.' },
  ],
  mac: [
    { t: 'It needs', d: 'macOS 13 or later, on Apple silicon or Intel.' },
    { t: 'The program', d: 'Your Applications folder. You drag it there from the disk image.' },
    { t: 'Your list', d: '<code>~/Library/Application Support/BoltTorrent</code>, with your settings.' },
    { t: 'Updates', d: 'It looks twice a day, fetches a new version in the background and puts it in place as you quit or start. Only in Applications can it do that. If a new version does not start, the previous one comes back.' },
    { t: 'Closing', d: 'The red button only hides the window, and a click in the Dock brings it back. ⌘Q quits.' },
    { t: 'Removing', d: 'Quit it and drag it to the Trash.' },
  ],
  linux: [
    { t: 'It needs', d: 'Ubuntu 20.04, Debian 12, RHEL 8, Fedora, Arch or anything newer, on x86-64 or 64-bit ARM, with Wayland or X11. Without a graphics card it draws on the processor.' },
    { t: 'The program', d: 'The AppImage is one file, wherever you put it. Leave it in a folder you may write to, such as <code>~/Applications</code>: it updates itself there.' },
    { t: 'Your list', d: '<code>~/.local/share/bolttorrent</code>, with your settings. Both survive updates and removing the program.' },
    { t: 'Updates', d: 'The AppImage looks twice a day, fetches a new version in the background and takes its place as you quit or start. If the new one does not start, the old one comes back. A copy from a package tells you that a version is out.' },
    { t: 'Packages', d: '<code><span>sudo apt install</span> <span>./bolttorrent-linux-x86_64.deb</span></code> or <code><span>sudo dnf install</span> <span>./bolttorrent-linux-x86_64.rpm</span></code>. For everything else there is an archive with <code>install.sh</code>.' },
    { t: 'In the menu', d: 'Let the AppImage open .torrent files in Settings, General, and it stands in the menu with its icon. The packages do that at once.' },
    { t: 'No tray icon', d: 'GNOME shows none without the extension <a href="https://extensions.gnome.org/extension/615/appindicator-support/">AppIndicator Support</a>. Until then the close button minimises the window.' },
    { t: 'Removing', d: 'Delete the file, or remove the package.' },
  ],
};

export const source: Record<'windows' | 'mac' | 'linux', { need: string; lines: { c: string; d: string }[] }> = {
  windows: { need: 'You need Rust with the MSVC toolchain, the Visual Studio 2022 Build Tools with the Windows SDK, and CMake on the PATH.', lines: [
    { c: 'git clone https://github.com/Piwqust/BoltTorrent', d: 'the source' },
    { c: 'cargo build --release -p bolttorrent-desktop', d: 'the program' },
    { c: 'powershell -ExecutionPolicy Bypass -File tools\\make-setup.ps1', d: 'the installer, with the program inside' },
  ] },
  mac: { need: 'You need Xcode 26 or later, and Rust.', lines: [
    { c: 'git clone https://github.com/Piwqust/BoltTorrent', d: 'the source' },
    { c: 'tools/mac/build.sh', d: 'the app, for this Mac' },
    { c: 'tools/mac/build.sh --dmg', d: 'a disk image' },
    { c: 'tools/mac/install.sh', d: 'puts it into Applications and starts it' },
  ] },
  linux: { need: 'You need Rust, CMake and a few libraries. On Ubuntu 24.04 a script in the source installs them.', lines: [
    { c: 'git clone https://github.com/Piwqust/BoltTorrent', d: 'the source' },
    { c: 'tools/linux/ci-setup.sh build', d: 'the libraries, on Ubuntu' },
    { c: 'cargo build --release -p bolttorrent-desktop', d: 'the program' },
    { c: 'tools/linux/build-packages.sh', d: 'the AppImage, the packages and the server' },
  ] },
};
