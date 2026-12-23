// The sheet "VPN seeding". Every line is stated in the README or read in the source: crates/bolttorrent_core
// (engine.rs, adapter.rs) and the settings of the window (views/settings/network.rs).
import { w } from '../i18n/t';

export const GONE = 2.4, LOOK = 3, BACK = 5.6, AGAIN = 6, LONG = 8; // seconds of the example
export type Moment = { at: number; t: string; d: string };
export const moments: Moment[] = [
  { at: GONE, t: 'The adapter goes', d: 'Every socket of the seeding is tied to it. The system has no other way to send those packets, so nothing gets out from this moment, though the program does not know yet.' },
  { at: LOOK, t: 'The program looks', d: 'It does that every second. It drops everything at once: connections, the port, the announces. A message says which adapter is gone, and so does the log.' },
  { at: 4.3, t: 'The gap', d: 'Downloads run on your regular connection and go on. On the graph the time without the adapter is hatched, so you can see it later.' },
  { at: AGAIN, t: 'It is back', d: 'The next look finds the adapter and starts with your list again, on the same port if that is still free. The files need no full check. If the start fails, it tries again after five seconds.' },
];
export const lanes = [
  { id: 'adapter', t: w('VPN adapter'), say: (s: number) => (s >= GONE && s < BACK ? w('gone') : w('there')) },
  { id: 'seeding', t: w('Seeding through it'), say: (s: number) => (s < GONE ? w('going out') : s < LOOK ? w('nothing gets out') : s < AGAIN ? w('stopped') : s < 6.5 ? w('starting') : w('going out')) },
  { id: 'announces', t: w('Announces'), say: (s: number) => (s < GONE ? w('as usual') : s < AGAIN ? w('none') : s < 6.3 ? w('none yet') : w('as usual')) },
  { id: 'downloads', t: w('Downloads'), say: () => w('going on') },
];
export const networks = {
  head: ['', 'Regular network', 'Through the VPN'],
  rows: [
    ['What for', 'Everything a torrent client does: files and links, a queue, seeding up to a ratio.', 'Seeding files of your own, for example a release you published.'],
    ['Which way', 'Your regular connection, with DHT, peer exchange and UPnP.', 'Only the adapter you pick. DHT and uTP stay off until you switch them on.'],
    ['Your files', 'Written to the download folder and nowhere else.', 'Checked before the seeding starts, opened read-only. Nothing is ever downloaded.'],
    ['If the VPN drops', 'Carries on.', 'Stops, tells no tracker, and goes on by itself later.'],
  ],
};
export const kept = [
  { t: 'What goes out', d: 'Connections to trackers, peers and DNS are tied to the adapter: they carry its address, and the system is told to use no other interface for them.' },
  { t: 'What comes in', d: 'The port listens on the adapter’s address only, never on all of them.' },
  { t: 'Names of trackers', d: 'BoltTorrent looks them up itself, through the adapter. The system’s own lookup is not used.' },
  { t: 'Magnet and web links', d: 'Opened through the adapter too. Without it such a link cannot be opened for seeding.' },
  { t: 'DHT and uTP', d: 'Off at first. Switched on, they are tied to the adapter like the rest.' },
  { t: 'Never used there', d: 'Local peer discovery, UPnP, NAT-PMP, I2P, the proxy and web seeds.' },
  { t: 'The Web UI', d: 'Off at first. Once on, it closes any connection that arrives on the VPN’s adapter.' },
];
export const not = [
  { t: 'It does not set up a VPN.', d: 'You bring your own and turn it on. BoltTorrent refuses to seed through anything else.' },
  { t: 'It does not make you invisible.', d: 'Peers and trackers see the address of your VPN and what you share.' },
  { t: 'It does not open a port at your VPN.', d: 'If yours forwards none, peers cannot call you. You still reach those whose own port is open.' },
  { t: 'It does not cover the rest of the program.', d: 'Downloads, updates, RSS, search and e-mail use your regular connection.' },
];
export const steps = [
  { t: 'Turn your VPN on.', d: 'Its adapter has to be there before you can pick it.' },
  { t: 'Switch on Seed through a VPN.', d: 'It is in Settings, Network, at the end of the page.' },
  { t: 'Pick the adapter in the list under the switch.', d: 'The ones that look like a VPN are marked VPN. You need not restart anything.' },
];
export const asked = [
  { q: 'Which VPNs work?', a: 'Any whose adapter Windows lists in Network Connections with an address: WireGuard, OpenVPN with Wintun or TAP, Tailscale and others. On a Mac it is one of the <code>utun</code> interfaces that the VPN app makes, on Linux any interface that is up, such as <code>wg0</code> or <code>tun0</code>.' },
  { q: 'What if I pick the wrong adapter?', a: 'If it does not look like a VPN, the window says so: peers and trackers would see your ordinary address. The choice stays yours.' },
  { q: 'On Linux tun0 can be another VPN tomorrow. What then?', a: 'BoltTorrent remembers which VPN it went through under that name. When plainly another one has it, the seeding stops and asks before anything is sent. A new address from the same VPN is no question.' },
  { q: 'What if the adapter gets another address?', a: 'The seeding stops and starts again at once on the new one.' },
  { q: 'Where do I see why it stands still?', a: 'In the window this network is called Air. Its page Air health names the reason: the adapter, the port, the peers or the trackers.' },
  { q: 'How do I get rid of it again?', a: 'Remove the torrents you seed through the VPN, then turn the switch off. After that the window does not mention it any more.' },
  { q: 'A private tracker says my torrent is unknown.', a: 'The copy on your upload’s page carries your personal key. After you publish, download the .torrent from there and seed that one.' },
];
