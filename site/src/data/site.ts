// What the whole site knows: the release, the files to fetch, the sheets. Facts come from the repository's README,
// CHANGELOG and the release itself (release.json, written by scripts/release.mjs).
import release from './release.json';

const repo = 'https://github.com/Piwqust/BoltTorrent';
const file = (name: string) => {
  const f = release.files.find((x) => x.name === name);
  if (!f) throw new Error(`release.json has no ${name}`);
  return { ...f, href: `${repo}/releases/download/v${release.version}/${name}`, mb: `${Math.round(f.size / 1e6)} MB` };
};
const day = new Date(release.released + 'T00:00:00Z');

export const site = {
  name: 'BoltTorrent',
  title: 'BoltTorrent: a fast torrent client for Windows, Mac and Linux',
  description: 'A free torrent client for Windows, Mac and Linux, written in Rust. It brings your qBittorrent list over, has a compatible Web UI and no ads, account or telemetry.',
  repo,
  version: release.version,
  released: release.released,
  releasedWords: day.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' }),
  links: {
    release: `${repo}/releases/tag/v${release.version}`,
    changelog: `${repo}/blob/main/CHANGELOG.md`,
    issues: `${repo}/issues`,
    licence: `${repo}/blob/main/LICENSE`,
    readme: `${repo}#readme`,
    sums: `${repo}/releases/download/v${release.version}/SHA256SUMS.txt`,
  },
};

export type Build = { id: string; os: 'windows' | 'mac' | 'linux'; label: string; kind: string; note: string } & ReturnType<typeof file>;
const build = (id: string, os: Build['os'], label: string, kind: string, note: string, name: string): Build => ({ id, os, label, kind, note, ...file(name) });
export const builds = {
  setup: build('setup', 'windows', 'Windows', 'Installer', 'For your user only, no administrator rights', 'bolttorrent-setup.exe'),
  portable: build('portable', 'windows', 'Windows', 'Portable .zip', 'Unpack and run. You replace the files yourself when a version comes out', `bolttorrent-${release.version}-windows-x64.zip`),
  arm: build('arm', 'mac', 'Mac', 'Apple silicon', 'M-series chips, macOS 13 or later', 'bolttorrent-macos-arm64.dmg'),
  intel: build('intel', 'mac', 'Mac', 'Intel', 'Intel processors, macOS 13 or later', 'bolttorrent-macos-x86_64.dmg'),
  appimage: build('appimage', 'linux', 'Linux', 'AppImage', 'One file for every distribution. Updates itself', 'bolttorrent-linux-x86_64.AppImage'),
  appimageArm: build('appimageArm', 'linux', 'Linux', 'AppImage, ARM', 'The same for 64-bit ARM', 'bolttorrent-linux-arm64.AppImage'),
  deb: build('deb', 'linux', 'Linux', '.deb', 'Debian, Ubuntu, Mint', 'bolttorrent-linux-x86_64.deb'),
  rpm: build('rpm', 'linux', 'Linux', '.rpm', 'Fedora, RHEL, AlmaLinux', 'bolttorrent-linux-x86_64.rpm'),
};

/** The sheets of the manual, in the order of the index at the foot of each page. nav: it stands in the head too. */
export type Sheet = { id: string; href: string; t: string; d: string; nav?: boolean };
export const sheets: Sheet[] = [
  { id: 'home', href: '/', t: 'Cover', d: 'The program, taken apart' },
  { id: 'features', href: '/features/', t: 'Features', d: 'Everything it does, line by line', nav: true },
  { id: 'how', href: '/how-it-works/', t: 'How it works', d: 'A swarm you can take the seed out of', nav: true },
  { id: 'vpn', href: '/vpn/', t: 'VPN seeding', d: 'Through the adapter or not at all', nav: true },
  { id: 'from', href: '/from-qbittorrent/', t: 'From qBittorrent', d: 'What comes over, and what stays', nav: true },
  { id: 'keyboard', href: '/keyboard/', t: 'Keyboard', d: 'Every shortcut, and a drill' },
  { id: 'awards', href: '/awards/', t: 'Awards', d: '45 to look at, 19 to find' },
  { id: 'releases', href: '/releases/', t: 'Releases', d: 'What each version brought' },
  { id: 'help', href: '/help/', t: 'Help', d: 'First start, updates, answers', nav: true },
  { id: 'brand', href: '/brand/', t: 'Brand', d: 'The bolt, the name, the colours' },
  { id: 'download', href: '/download/', t: 'Download', d: 'Every file, checksums, first start' },
];
