// A small BitTorrent swarm. No drawing here: the page runs it on the table, the build runs it a hundred times for the numbers in the text.
// What is left out on purpose: speeds that change, blocks inside a piece, and who is served first (real clients prefer those who give).
import { dice } from '../../draw/iso';
import { w } from '../../i18n/t';

export const PIECES = 80;
/** What everybody asks for first: the piece fewest others have, or the next one from the front. */
export type Order = 'rare' | 'row';
export type Peer = {
  name: string; seat: number; on: boolean; seed: boolean; you: boolean;
  /** 0: does not have it, 1: has it, 2: has it, and it came from you */
  has: Uint8Array; n: number; slots: number; pace: number; gave: number; busy: number; coming: Set<number>;
};
export type Trip = { i: number; from: Peer; to: Peer; t0: number; dur: number; bad: boolean };
export type News =
  | { k: 'got' | 'bad'; trip: Trip } | { k: 'whole'; peer: Peer }
  | { k: 'free' } | { k: 'done'; without: boolean } | { k: 'stuck'; gone: number; why: 'gone' | 'you' } | { k: 'gone'; i: number; n: number };

/** The things a bolt holds together. */
export const NAMES = [w('Rivet'), w('Washer'), w('Shim'), w('Dowel'), w('Cotter'), w('Gusset'), w('Toggle')];
const SLOTS = 2, TAKES = 3; // pieces a peer gives and takes at once

export class Swarm {
  t = 0; order: Order = 'rare'; peers: Peer[] = []; trips: Trip[] = []; copies = new Uint8Array(PIECES); news: News[] = [];
  end: '' | 'done' | 'stuck' = ''; you: Peer; seed: Peer; spoil = false;
  private roll: () => number; private freed = false; private idle = 0; private avoid = new Map<number, Peer>();

  constructor(public readonly number: number, others: number) {
    this.roll = dice(number);
    const make = (name: string, seat: number, kind: { seed?: boolean; you?: boolean } = {}): Peer => ({
      name, seat, on: true, seed: !!kind.seed, you: !!kind.you, has: new Uint8Array(PIECES), n: 0, slots: kind.seed ? 4 : SLOTS, pace: kind.seed ? 5 : 5 + Math.floor(this.roll() * 4), gave: 0, busy: 0, coming: new Set(),
    });
    this.you = make(w('You'), 0, { you: true }); this.seed = make(w('Seed'), NAMES.length + 1, { seed: true });
    this.seed.has.fill(1); this.seed.n = PIECES;
    this.peers = [this.you, ...NAMES.slice(0, others).map((n, k) => make(n, k + 1)), this.seed];
    this.make = make; this.count();
  }
  private make: (name: string, seat: number) => Peer;
  private pick = <T,>(a: T[]): T => a[Math.floor(this.roll() * a.length)];

  /** Pieces that only the seed has: as long as there are any, the swarm needs it. */
  get onlySeed() { let n = 0; if (this.seed.on) for (let i = 0; i < PIECES; i++) if (this.copies[i] === 1) n++; return n; }
  get gone() { let n = 0; for (const c of this.copies) if (!c) n++; return n; }

  private count() {
    this.copies.fill(0);
    for (const p of this.peers) if (p.on) for (let i = 0; i < PIECES; i++) if (p.has[i]) this.copies[i]++;
  }
  /** Lays pieces out before the start. */
  give(p: Peer, list: Iterable<number>) { for (const i of list) if (!p.has[i]) { p.has[i] = 1; p.n++; } this.count(); }

  /** A peer comes to the first empty place. */
  join(): Peer | null {
    const k = NAMES.findIndex((n) => !this.peers.some((p) => p.name === n));
    if (k < 0) return null;
    const p = this.make(NAMES[k], k + 1); this.peers.splice(-1, 0, p); this.wake(); return p;
  }
  turn(p: Peer, on: boolean) {
    if (p.on === on) return;
    const before = this.gone;
    p.on = on;
    if (!on) for (const t of this.trips.filter((x) => x.from === p || x.to === p)) this.drop(t);
    this.count(); this.wake();
    const n = this.gone;
    if (n > before) this.news.push({ k: 'gone', i: this.copies.indexOf(0), n });
  }
  wake() { this.end = ''; this.idle = 0; }
  private drop(t: Trip) { t.from.busy--; t.to.coming.delete(t.i); this.trips.splice(this.trips.indexOf(t), 1); }

  /** The next damaged piece: one that is on its way to you now, or the next one to set off. */
  damage() { const t = this.trips.filter((x) => x.to === this.you && !x.bad).sort((a, b) => b.t0 - a.t0)[0]; if (t) t.bad = true; else this.spoil = true; return t; }

  step() {
    if (this.end) return;
    this.t++;
    for (const t of this.trips.filter((x) => this.t >= x.t0 + x.dur)) {
      this.drop(t);
      if (t.bad) { this.avoid.set(t.i, t.from); this.news.push({ k: 'bad', trip: t }); continue; }
      const { i, from, to } = t;
      to.has[i] = from.you ? 2 : 1; to.n++; from.gave++; this.copies[i]++;
      if (to.you) this.avoid.delete(i);
      this.news.push({ k: 'got', trip: t });
      if (to.n === PIECES) this.news.push({ k: 'whole', peer: to });
    }
    if (!this.freed && this.seed.on && !this.onlySeed) { this.freed = true; this.news.push({ k: 'free' }); }
    // each free hand gives something to somebody who lacks it
    const givers = this.peers.filter((p) => p.on);
    for (let k = givers.length - 1; k > 0; k--) { const j = Math.floor(this.roll() * (k + 1)); [givers[k], givers[j]] = [givers[j], givers[k]]; }
    for (const from of givers) while (from.busy < from.slots && this.send(from));
    const here = this.peers.filter((p) => p.on);
    if (this.trips.length) this.idle = 0;
    else if (here.every((p) => p.n === PIECES)) { this.end = 'done'; this.news.push({ k: 'done', without: !this.seed.on }); }
    else if (++this.idle > 3) { this.end = 'stuck'; const gone = this.gone; this.news.push({ k: 'stuck', gone, why: gone ? 'gone' : 'you' }); }
  }
  private send(from: Peer) {
    const { has } = from, open = (p: Peer, i: number) => has[i] === 0 || p.has[i] !== 0 || p.coming.has(i) || (p.you && this.avoid.get(i) === from && this.copies[i] > 1);
    const asks: Peer[] = [];
    for (const p of this.peers) if (p.on && p !== from && p.n < PIECES && p.coming.size < TAKES) for (let i = 0; i < PIECES; i++) if (!open(p, i)) { asks.push(p); break; }
    if (!asks.length) return false;
    const to = this.pick(asks), list: number[] = [];
    let best = 1e9;
    for (let i = 0; i < PIECES; i++) if (!open(to, i)) {
      const n = this.order === 'row' ? i : this.copies[i];
      if (n < best) { best = n; list.length = 0; }
      if (n === best) list.push(i);
    }
    const i = this.pick(list), bad = to.you && this.spoil;
    if (bad) this.spoil = false;
    to.coming.add(i); from.busy++;
    this.trips.push({ i, from, to, t0: this.t, dur: from.pace, bad });
    return true;
  }
}

/** One swarm from nothing: the seed leaves once it has given away so many pieces. Does everybody get the whole file? */
export function trial(number: number, order: Order, leaves: number, others = 5) {
  const s = new Swarm(number, others); s.order = order;
  while (!s.end && s.t < 5000) { s.step(); if (s.seed.on && s.seed.gave >= leaves) s.turn(s.seed, false); s.news.length = 0; }
  return { whole: s.end === 'done', gone: s.gone, t: s.t };
}
/** The swarm the page shows at rest, in the middle of its work. The build counts its numbers for the text. */
export const FIRST = 7;
export function begun() { const s = new Swarm(FIRST, 5); s.order = 'rare'; s.you.slots = 2; while (s.t < 82) s.step(); s.news.length = 0; return s; }
