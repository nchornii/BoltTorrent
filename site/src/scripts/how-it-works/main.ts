// The page's machine: the swarm on its rack, the panel under it, and one line that says what matters now.
import { dice } from '../../draw/iso';
import { join, list, t, w } from '../../i18n/t';
import { $, $$, narrow, onScreen, still } from '../util';
import { FIRST, PIECES, Swarm, begun, type News, type Order, type Peer } from './sim';
import { table, type Table } from './table';

const PACE = { slow: 0.13, fast: 0.04 }, LEAVES = 100; // seconds a tick, when the seed leaves in an experiment
type Try = 'rare' | 'row' | 'none';

export function machine(root: HTMLElement) {
  const fig = $('.sw-fig', root), news = $('.sw-news', root), loud = $('.sw-loud', root), have = $('.sw-have', root), gave = $('.sw-gave', root), only = $('.sw-only', root), word = $('h1 .hl', root);
  const start = $<HTMLButtonElement>('[data-do=start]', root), seedBtn = $<HTMLButtonElement>('[data-do=seed]', root), add = $<HTMLButtonElement>('[data-do=add]', root), spoil = $<HTMLButtonElement>('[data-do=spoil]', root);
  const tries = $$<HTMLButtonElement>('[data-try]', root);
  let swarm!: Swarm, view!: Table, T = 0, running = false, seen = true, pace: keyof typeof PACE = 'slow', leaves = 0, trying: Try | null = null, number = FIRST, aimed = -1, touched = false;
  const order = (): Order => $<HTMLInputElement>('[name=sw-order]:checked', root).value as Order, giving = () => +$<HTMLInputElement>('[name=sw-give]:checked', root).value;

  /* The line of news: what matters more waits for nobody, small talk waits until the last thing can have been read. */
  let weight = 0, until = 0, line = '', mute = 0;
  function say(words: string, heavy = 0, hold = 1500) {
    const now = performance.now();
    if (heavy < weight && now < until) return;
    if (heavy === 0 && now < until) return;
    weight = heavy; until = now + (heavy ? hold + 1400 : pace === 'fast' ? 700 : hold); line = words;
    if (heavy >= 4) mute = now + 2200; // what the visitor has just done goes before what lies under the pointer
    if (aimed < 0 || heavy >= 4) news.textContent = words;
    if (heavy) loud.textContent = words;
  }
  function tell(n: News) {
    if (n.k === 'got') {
      const { i, from, to } = n.trip, v = { i: i + 1, name: t(to.name), from: t(from.name) };
      if (to.you) say(from.seed ? t('You got piece {i} from the seed. It matches its hash.', v) : t('You got piece {i} from {from}. It matches its hash.', v));
      else if (from.you) say(t('{name} took piece {i} from you.', v));
      else if (from.seed && swarm.copies[i] === 2) say(t('{name} got piece {i}. Until now only the seed had it.', v));
      else say(from.seed ? t('{name} got piece {i} from the seed.', v) : t('{name} got piece {i} from {from}.', v));
    } else if (n.k === 'bad') {
      const { i, from } = n.trip, v = { i: i + 1, from: t(from.name) }; view.throwAway(i);
      say(from.seed ? t('Piece {i} from the seed does not match its hash. You throw it away and ask again.', v) : t('Piece {i} from {from} does not match its hash. You throw it away and ask again.', v), 3, 2600);
    } else if (n.k === 'whole') { if (n.peer.you) say(t('You have all 80 pieces. Now you are a seed too.'), 2); else say(t('{name} has all 80 pieces, which makes it a seed.', { name: t(n.peer.name) }), 1); }
    else if (n.k === 'free') say(t('Every piece now has a second home. The swarm can do without the seed.'), 3, 2400);
    else if (n.k === 'done') say(!n.without ? t('Everybody has the whole file. They are all seeds now.') : !swarm.seed.gave ? t('Everybody has the whole file, and there was never a seed.') : join(t('Everybody has the whole file, though the seed has left.'), trying === 'rare' && t('Now try it from the front.')), 5);
    else if (n.k === 'stuck') {
      const left = swarm.peers.some((p) => !p.on && !p.seed && p.has.some((x, i) => x && !swarm.copies[i]));
      say(n.why !== 'gone' ? t('Stuck. The missing pieces are only with you, and you give nothing.')
        : left ? t('Stuck. {n} of the 80 pieces is gone from everybody. Only somebody who left can bring it back. | Stuck. {n} of the 80 pieces are gone from everybody. Only somebody who left can bring them back.', { n: n.gone })
        : t('Stuck. {n} of the 80 pieces is gone from everybody. Only the seed can bring it back. | Stuck. {n} of the 80 pieces are gone from everybody. Only the seed can bring them back.', { n: n.gone }), 5);
    }
  }

  function show() {
    view.paint();
    const { you, seed, onlySeed, gone } = swarm;
    have.textContent = String(you.n); gave.textContent = t('{n} piece | {n} pieces', { n: you.gave });
    only.innerHTML = gone || !seed.on ? t('Gone from everybody: <b>{n}</b>', { n: gone }) : t('Only with the seed: <b>{n}</b>', { n: onlySeed });
    only.classList.toggle('lost', gone > 0);
    word.classList.toggle('lit', seed.on);
    start.textContent = running ? t('Pause') : swarm.end ? t('Again') : swarm.t && touched ? t('Go on') : t('Start');
    seedBtn.textContent = seed.on ? t('Take the seed out') : t('Bring the seed back');
    seedBtn.classList.toggle('want', swarm.end === 'stuck' && !seed.on);
    add.disabled = swarm.peers.length >= 9; spoil.disabled = you.n === PIECES;
    if (aimed >= 0) about(aimed);
  }
  function about(i: number) {
    if (performance.now() < mute) return;
    const who = swarm.peers.filter((p) => p.on && p.has[i]).map((p) => t(p.you ? w('you') : p.seed ? w('the seed') : p.name)).reverse(), v = { i: i + 1, who: who.length ? list(who) : '' };
    news.textContent = !who.length ? t('Piece {i}: nobody has it.', v) : who.length === swarm.peers.filter((p) => p.on).length ? t('Piece {i}: everybody has it.', v) : who.length === 1 ? t('Piece {i}: only {who}.', v) : t('Piece {i}: {who}.', v);
  }

  /* The clock. It runs only after a press, and only on the screen. */
  let raf = 0, last = 0, slow = 0;
  function frame(t: number) {
    raf = 0;
    const dt = Math.min(0.05, (t - last) / 1000); last = t;
    if (running && seen && !still.matches) { T += dt / PACE[pace]; ticks(Math.floor(T)); }
    const busy = view.move(T, dt);
    if (seen && (running || busy)) go();
  }
  function go() { if (!raf) { if (performance.now() - last > 100) last = performance.now(); raf = requestAnimationFrame(frame); } }
  function ticks(to: number) {
    let some = false;
    while (swarm.t < to && !swarm.end) {
      swarm.step();
      if (leaves && swarm.seed.on && swarm.seed.gave >= leaves) { leaves = 0; seedOut(true, true); }
      for (const n of swarm.news.splice(0)) { tell(n); some = true; }
    }
    if (swarm.end) { running = false; T = swarm.t; some = true; }
    if (some) show();
  }
  function run(on: boolean) {
    if (on && swarm.end) { if (trying) return experiment(trying); fresh(); }
    running = on; if (on) touched = true; clearInterval(slow);
    if (on && still.matches) slow = window.setInterval(() => { if (!seen) return; T = swarm.t + (pace === 'fast' ? 16 : 6); ticks(T); view.move(T, 0); if (!running) clearInterval(slow); }, 700); // without motion: a new picture now and then
    show(); go();
  }

  /** The seed or a peer goes or comes, by a button, a name or a hand. */
  function seedOut(out: boolean, planned = false) {
    const { seed } = swarm; if (seed.on !== out) return view.paint();
    const before = swarm.gone, ended = !!swarm.end; swarm.turn(seed, !out); swarm.news.length = 0;
    const lost = swarm.gone - before;
    if (out) say(join(planned ? t('The seed has given {n} pieces, a copy and a quarter, and leaves.', { n: LEAVES }) : t('The seed has left.'), lost ? t('{n} piece left with it: nobody else has it. | {n} pieces left with it: nobody else has them.', { n: lost }) : t('Between them the others have every piece.')), 4, 3000);
    else { say(t('The seed is back, with all 80 pieces.'), 4); leaves = 0; }
    if (ended && !swarm.end) run(true);
    show(); go();
  }
  function name(p: Peer) {
    if (p.you) return say(t('That is you. The lemon pieces on other rails are the ones you gave.'), 4);
    if (p.seed) return seedOut(p.on);
    const before = swarm.gone, ended = !!swarm.end; swarm.turn(p, !p.on); swarm.news.length = 0; const lost = swarm.gone - before;
    say(p.on ? t('{name} is back.', { name: t(p.name) }) : join(t('{name} has left.', { name: t(p.name) }), lost > 0 && t('{n} piece left with it. | {n} pieces left with it.', { n: lost })), 4); if (ended && !swarm.end) run(true); show(); go();
  }
  function build(opening = false) {
    view = table(fig, swarm, narrow.matches, opening, { name, seed: seedOut, wake: go, point(i) { if (i === aimed) return; aimed = i; view.point(i); if (i < 0) news.textContent = line; else about(i); } });
    show(); last = performance.now(); view.move(T, 0);
  }
  /** A new swarm: five peers and you, all with nothing. */
  function fresh(others = 5) { swarm = new Swarm(number, others); swarm.order = order(); swarm.you.slots = giving(); T = 0; leaves = 0; weight = 0; until = 0; if (view) view.swarm = swarm; }
  const pick = (n: string, v: string) => { $<HTMLInputElement>(`[name=${n}][value="${v}"]`, root).checked = true; };
  const mark = (t: Try | null) => { trying = t; for (const b of tries) b.setAttribute('aria-pressed', String(b.dataset.try === t)); };

  function experiment(what: Try) {
    pick('sw-order', what === 'row' ? 'row' : 'rare'); pick('sw-pace', 'fast'); pace = 'fast'; if (!giving()) pick('sw-give', '2');
    number = FIRST; fresh(); mark(what);
    if (what === 'none') {
      const r = dice(number + 40), all = Array.from({ length: PIECES }, (_, i) => i), peers = swarm.peers.filter((p) => !p.you && !p.seed);
      swarm.turn(swarm.seed, false); swarm.news.length = 0;
      for (const i of all) { const a = Math.floor(r() * 5); swarm.give(peers[a], [i]); if (r() < 0.5) swarm.give(peers[(a + 1 + Math.floor(r() * 4)) % 5], [i]); }
      say(t('There is no seed. Each of the five has a part, and together they have it all.'), 4, 2600);
    } else { leaves = LEAVES; say(what === 'rare' ? t('Everybody asks for the rarest piece. The seed will leave after 100 pieces.') : t('The same swarm, but everybody asks from the front. The seed will leave after 100 pieces.'), 4, 2600); }
    view.point(-1); aimed = -1; news.textContent = line; run(true);
  }

  for (const b of tries) b.addEventListener('click', () => experiment(b.dataset.try as Try));
  start.addEventListener('click', () => { if (!running && !swarm.t) say(t('Everybody starts with nothing. Only the seed has the file.'), 1); run(!running); });
  $('[data-do=new]', root).addEventListener('click', () => { number++; mark(null); fresh(); say(t('Swarm number {n}. Everybody starts with nothing.', { n: number }), 4); run(false); });
  seedBtn.addEventListener('click', () => { mark(null); seedOut(swarm.seed.on); });
  add.addEventListener('click', () => { const ended = !!swarm.end, p = swarm.join(); if (p) { say(t('{name} has come, with nothing yet.', { name: t(p.name) }), 4); show(); go(); if (ended) run(true); } });
  spoil.addEventListener('click', () => { const hurt = swarm.damage(); say(hurt ? t('Piece {i} was damaged on its way to you.', { i: hurt.i + 1 }) : t('The next piece you get will be damaged on its way.'), 2); if (!running) run(true); });
  for (const i of $$<HTMLInputElement>('[name=sw-order]', root)) i.addEventListener('change', () => { mark(null); swarm.order = order(); swarm.wake(); say(order() === 'rare' ? t('From now on everybody asks for the piece that the fewest have.') : t('From now on everybody asks for the next piece from the front, as for a film.'), 4); show(); });
  for (const i of $$<HTMLInputElement>('[name=sw-pace]', root)) i.addEventListener('change', () => { pace = i.value as keyof typeof PACE; });
  for (const i of $$<HTMLInputElement>('[name=sw-give]', root)) i.addEventListener('change', () => { swarm.you.slots = giving(); const was = swarm.end; swarm.wake(); say(!giving() ? t('You take, and give nothing back.') : giving() === 1 ? t('You give one piece at a time.') : t('You give two pieces at a time.'), 4); if (was === 'stuck' && giving()) run(true); else show(); });

  // At rest it stands in the middle of its work: somebody has begun without you.
  swarm = begun(); swarm.order = order(); swarm.you.slots = giving(); T = swarm.t + 0.45;
  line = news.textContent!; build(true);
  narrow.addEventListener('change', () => build());
  onScreen(fig, (v) => { seen = v; if (v) { last = performance.now(); go(); } });
}
