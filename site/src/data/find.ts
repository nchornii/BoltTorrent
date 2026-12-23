// What the finder looks through: the sheets, places on them, features, shortcuts, answers and files. Loaded when it is first opened.
import { faq } from './faq';
import { groups } from './features';
import { words } from './how-it-works';
import { keyGroups, macKey } from './keys';
import { builds, sheets, site } from './site';
import { t, to, w } from '../i18n/t';

/** `group` stays in English: the finder sorts by it and translates it where it is shown. */
export type Entry = { group: string; t: string; note?: string; href?: string; act?: string; more?: string };
const places: [string, string, string, string?][] = [ // on which sheet, what, its anchor, other words for it
  ['/how-it-works/', w('A swarm to play with'), 'swarm', w('simulation seed peers rarest')], ['/how-it-works/', w('How long the seed is needed'), 'hundred', w('availability')], ['/how-it-works/', w('What BoltTorrent does with a torrent'), 'steps', w('magnet dht check hash')], ['/how-it-works/', w('The words of torrents, explained'), 'words', w('glossary dictionary ratio tracker')],
  ['/vpn/', w('What happens when the VPN drops'), 'second', w('kill switch leak')], ['/vpn/', w('What is kept to the adapter, and what is not'), 'kept', w('leak dns')], ['/vpn/', w('Set up seeding through a VPN'), 'set-up', w('wireguard openvpn')],
  ['/from-qbittorrent/', w('Move from qBittorrent, step by step'), 'how', w('import migrate switch')], ['/from-qbittorrent/', w('Connect Sonarr, Radarr or a phone'), 'tools', w('web ui api prowlarr vuetorrent')], ['/from-qbittorrent/', w('A qBittorrent on a server'), 'remote', w('nas seedbox')],
  ['/keyboard/', w('The shortcut drill'), 'board', w('game practice')], ['/features/', w('What BoltTorrent does not have'), 'out', w('missing linux')],
  ['/awards/', w('Which awards would you hold?'), 'yours', w('trophies achievements numbers')], ['/awards/', w('How awards are counted'), 'counting', w('trophies achievements')],
  ['/help/', w('Follow the line to the cure'), 'ask', w('slow does not download problem trouble')], ['/help/', w('Everything it talks to'), 'talks', w('privacy telemetry connections calls home')], ['/help/', w('Where your list and settings are'), 'folder', w('backup data appdata')], ['/help/', w('How to report a problem well'), 'report', w('bug log issue')],
  ['/brand/', w('Logo files'), 'files', w('svg png icon press')], ['/brand/', w('The colours'), 'colours', w('hex lemon palette')], ['/download/', w('The first start'), 'start', w('smartscreen gatekeeper warning')], ['/download/', w('Where it is installed'), 'where', w('uninstall remove folder')], ['/download/', w('Build it yourself'), 'build', w('source cargo rust')],
];
const plain = (html: string) => html.replace(/<[^>]+>/g, ' ').replace(/&amp;/g, '&');
export const entries = (mac: boolean): Entry[] => [
  ...sheets.map((s) => ({ group: w('Sheets'), t: t(s.t), note: t(s.d), href: to(s.href) })),
  ...places.map(([page, name, id, more]) => ({ group: w('Places'), t: t(name), note: t(sheets.find((x) => x.href === page)!.t), href: `${to(page)}#${id}`, more: more && t(more) })),
  { group: w('Do'), t: t('Print this sheet in negative'), note: 'N', act: 'night', more: t('dark light theme night mode') },
  { group: 'Do', t: t('Pick up the marker'), note: 'M', act: 'pen', more: t('highlight mark') },
  { group: 'Do', t: t('Show what I have marked'), act: 'marks', more: t('highlight notes') },
  ...Object.values(builds).map((b) => ({ group: w('Files'), t: `${t(b.label)}, ${t(b.kind)}`, note: t('{n} MB', { n: Math.round(b.size / 1e6) }), href: b.href, more: `${t('download')} ${b.name}` })),
  { group: 'Files', t: t('Checksums'), note: 'SHA-256', href: `${to('/download/')}#check` },
  { group: 'Files', t: t('Source code'), note: 'GitHub', href: site.repo },
  ...faq.flatMap((c) => c.list.map((q) => ({ group: w('Answers'), t: t(q.q), href: `${to('/help/')}#${q.id}`, more: plain(t(q.a)) }))),
  ...groups.flatMap((g) => g.items.map((i) => ({ group: w('Features'), t: t(i), href: `${to('/features/')}#${g.id}`, more: t(g.t) }))),
  ...keyGroups.flatMap((g) => g.keys).map((k, i) => ({ group: w('Shortcuts of the program'), t: t(k.d), note: mac ? macKey(k.k) : k.k, href: `${to('/keyboard/')}#k${i}` })),
  ...words.map((x) => ({ group: 'Places', t: t(x.t), note: t(sheets.find((s) => s.href === '/how-it-works/')!.t), href: `${to('/how-it-works/')}#word-${x.id}` })),
];
