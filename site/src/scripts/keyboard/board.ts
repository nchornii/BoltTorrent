// The big keyboard. It follows the modifiers you hold, lights every key that does something with them, says what a shortcut means, and asks for ten of them.
import { combos, keys, kept, quiet, system, twins, type Combo, type Mod, type Os } from '../../data/keyboard-board';
import { dot, join, num, t, w } from '../../i18n/t';
import { $, $$, onMac, onScreen, still } from '../util';

const root = $('#p-kb'), top = $('#board'), box = $('#kb-board'), read = $('#kb-read'), aux = $('.kb-aux'), clock = $('.kb-time'), now = $('#kb-now'), go = $<HTMLButtonElement>('#kb-go'), hint = $<HTMLButtonElement>('#kb-hint'), best = $('#kb-best');
const comboAt = $('.kb-combo', read), mean = $('.kb-mean', read);
const caps = $$('.key', box).map((e, i) => ({ e, em: $('em', e), k: keys[i] }));
const ORDER: Mod[] = ['Control', 'Alt', 'Shift', 'Meta'];
export let os: Os = root.dataset.os === 'mac' ? 'mac' : 'windows';
export const code = (i: number) => (os === 'mac' ? keys[i].m : keys[i].w);
const modOf = (c: string) => /^(Control|Alt|Shift|Meta)(Left|Right)$/.exec(c)?.[1] as Mod | undefined;
const sorted = (m: Iterable<Mod>) => { const s = new Set(m); return ORDER.filter((x) => s.has(x)); };
const sig = (m: Iterable<Mod>, c: string) => [...sorted(m), c].join('+');
const find = (m: Iterable<Mod>, c: string) => { const s = sig(m, c); return combos[os].find((x) => sig(x.mods, x.code) === s); };
const glue = () => (os === 'mac' ? '' : '+');

/* ---- what is held ---- */
const phys = new Set<Mod>(), latch = new Set<Mod>(), side = new Map<Mod, string>(), sunk = new Set<string>();
let rest = true, from = { x: 0, y: 5 }, seen = true, told = false; // told: the line above answers a shortcut, and letting go of its keys does not wipe that
const held = () => sorted([...phys, ...latch]);
const nameOf = (m: Mod) => (os === 'mac' ? { Control: '⌃', Alt: '⌥', Shift: '⇧', Meta: '⌘' } : { Control: 'Ctrl', Alt: 'Alt', Shift: 'Shift', Meta: 'Win' })[m];
const at = (c: string) => keys.find((_, i) => code(i) === c);
const legend = (c: string) => { const k = at(c); return (os === 'mac' ? k?.lm : k?.lw) ?? c; };

/* ---- the line above the keyboard ---- */
const capsOf = (parts: string[]) => parts.flatMap((p, i) => { const k = document.createElement('kbd'); k.textContent = p; return i && os !== 'mac' ? ['+', k] : [k]; });
function say(parts: string[], text: string, small = '', much = false) {
  comboAt.replaceChildren(...capsOf(parts)); mean.textContent = text; read.classList.toggle('much', much);
  if (small) { const s = document.createElement('small'); s.textContent = small; mean.append(' ', s); }
}
const layer = () => { const s = held().join(); return combos[os].filter((c) => sorted(c.mods).join() === s); };
function sayLayer() {
  const m = held(), n = layer().length, v = { n, key: n === 1 ? legend(layer()[0].code) : '' };
  if (!m.length) return say([], t('{n} keys work alone.', { n }), os === 'mac' ? t('Hold ⌘, ⌥ or ⇧ for the rest.') : t('Hold Ctrl, Alt or Shift for the rest.'));
  say(m.map(nameOf), !n ? t('No shortcut holds these together.') : m.length > 1 ? (n > 1 ? t('{n} keys do something with them.', v) : t('One key does something with them: {key}.', v)) : n > 1 ? t('{n} keys do something with it.', v) : t('One key does something with it: {key}.', v), n > 1 ? t('Press one.') : '');
}

/* ---- the drawing ---- */
let listed = '';
function draw() {
  const m = held(), on = layer(), show = drill ? (drill.shown || drill.right ? drill.q[drill.i] : null) : undefined;
  caps.forEach(({ e, em, k }, i) => {
    const c = code(i), mod = modOf(c), hit = mod ? undefined : show === undefined ? on.find((x) => x.code === c) : show?.code === c ? show : undefined;
    const down = !!mod && m.includes(mod) && (side.get(mod) ?? `${mod}Left`) === c, lit = !!hit || down || (!!mod && !!show && show.mods.includes(mod) && c === `${mod}Left`);
    if (lit !== e.classList.contains('on')) e.style.setProperty('--d', hit ? `${Math.min(140, Math.hypot(k.x + k.u / 2 - from.x, (k.y - from.y) * 1.4) * 10).toFixed(0)}ms` : '0ms');
    e.classList.toggle('on', lit); e.classList.toggle('down', down || sunk.has(c));
    em.textContent = hit ? t(hit.word) : '';
    e.classList.toggle('idle', mod ? mod === 'Meta' && os !== 'mac' : !combos[os].some((x) => x.code === c));
    if (mod && !(mod === 'Meta' && os !== 'mac')) e.setAttribute('aria-pressed', String(m.includes(mod))); else e.removeAttribute('aria-pressed');
  });
  const l = drill ? '-' : os + m.join();
  if (l === listed) return;
  listed = l; now.hidden = !!drill || !on.length;
  now.replaceChildren(...on.map((c) => { const li = document.createElement('li'); li.append(...capsOf([c.parts[c.parts.length - 1]]), Object.assign(document.createElement('span'), { textContent: t(c.d) })); return li; }));
}

/* ---- a shortcut is pressed ---- */
const mine: Record<string, string> = { CapsLock: w('No shortcut on Caps Lock. It has done enough.'), Pause: w('It says Pause, but the program pauses with Space.'), ScrollLock: w('No shortcut here. Nobody knows what this key is for.'), MetaLeft: w('This one belongs to Windows.') };
function press(c: string) {
  told = true;
  const m = held(), hit = find(m, c), parts = [...m.map(nameOf), legend(c)];
  if (drill) return judge(hit, m, c, parts);
  if (hit) return say(parts, dot(t(hit.d)));
  const plain = sig(m, c).replace('Meta', 'Control'), twin = combos[os].find((x) => x.win === twins[plain]);
  if (twin) return say(parts, dot(t(twin.d)), t('It is not on the list, but it works.'));
  if (os === 'mac' && system.includes(sig(m, c))) return say(parts, t('macOS keeps this one for itself.'));
  if (quiet.includes(plain)) return say(parts, t('This one is not on the list.'));
  const others = combos[os].filter((x) => x.code === c);
  if (others.length) return say(parts, m.length ? t('Nothing with these.') : t('Nothing alone.'), join(...others.slice(0, 3).map((x) => dot(`${x.parts.join(glue())}: ${t(x.d)}`))), true);
  if (!m.length) return say(parts, os === 'windows' && mine[c] ? t(mine[c]) : t('No shortcut on this key.'));
  say(parts, t('No shortcut here.'), t('If you have an idea for one, write it down on GitHub.'));
}
const sink = (c: string, ms = 0) => { sunk.add(c); draw(); if (ms) setTimeout(() => { sunk.delete(c); draw(); }, ms); };

/* ---- whose keys they are: only listed shortcuts are taken from the browser, and only while the drawing has them ---- */
let pinned = false, long = false, wait = 0;
const active = () => seen && (pinned || long || !!drill);
function owner() {
  const a = active();
  $<HTMLInputElement>(`#kb-who input[value=${a ? 'board' : 'browser'}]`).checked = true;
  box.classList.toggle('mine', a);
  if (a) document.body.dataset.keys = 'taken'; else delete document.body.dataset.keys;
}
const pin = (on: boolean) => { pinned = on; if (!on) { clearTimeout(wait); long = false; } owner(); };
box.addEventListener('focus', () => pin(true));
$('#kb-who').addEventListener('change', (e) => { const on = (e.target as HTMLInputElement).value === 'board'; if (!on) stop(); pin(on); });
document.addEventListener('focusin', (e) => { if (pinned && !top.contains(e.target as Node)) { stop(); pin(false); } });
document.addEventListener('pointerdown', (e) => {
  if (!pinned || drill || box.contains(e.target as Node) || $('.kb-strip').contains(e.target as Node)) return;
  pin(false); if (document.activeElement === box) box.blur();
});
onScreen(box, (on) => { seen = on; if (!on) { stop(); pin(false); if (document.activeElement === box) box.blur(); } });

function flags(e: KeyboardEvent) {
  const want = new Set<Mod>();
  if (e.ctrlKey) want.add(os === 'mac' && !onMac ? 'Meta' : 'Control'); // Ctrl of a PC stands for Command on the drawing of a Mac
  if (e.metaKey && onMac) want.add(os === 'windows' ? 'Control' : 'Meta');
  if (e.altKey) want.add('Alt');
  if (e.shiftKey) want.add('Shift');
  if (sorted(want).join() === sorted(phys).join()) return false;
  if (want.size && latch.size) { rest = false; latch.clear(); }
  phys.clear(); want.forEach((x) => phys.add(x));
  return true;
}
const elsewhere = (e: Event) => !!document.querySelector('dialog[open]') || !!(e.target as Element)?.closest?.('input:not([type=radio]), textarea, select, [contenteditable]');
// The letter counts, not its place, so AZERTY and Dvorak are right too. With Option a Mac makes other signs of the letters.
const keyOf = (e: KeyboardEvent) => (e.key === ',' ? 'Comma' : /^[a-z]$/i.test(e.key) && !e.altKey ? `Key${e.key.toUpperCase()}` : e.code === 'NumpadEnter' ? 'Enter' : e.code);
const known = /^(Key[A-Z]|Digit\d|Arrow(Up|Down|Left|Right)|Space|Enter|Comma|Period|Slash|Semicolon|Quote|Delete|Backspace|Home|End|F2|F10|CapsLock|Pause|ScrollLock|ContextMenu)$/;

addEventListener('keydown', (e) => {
  if (!seen || elsewhere(e)) return;
  const c = keyOf(e), mod = modOf(c);
  if (mod) {
    if (active() && mod === 'Alt') e.preventDefault(); // or the browser opens its menu
    if (e.repeat) return;
    if (flags(e)) {
      const m = mod === 'Control' && !phys.has('Control') ? 'Meta' : mod === 'Meta' && !phys.has('Meta') ? 'Control' : mod;
      side.set(m, `${m}${c.endsWith('Right') ? 'Right' : 'Left'}`);
      const k = at(side.get(m)!); if (k) from = { x: k.x + k.u / 2, y: k.y };
      told = false; draw(); if (!drill) sayLayer();
    }
    clearTimeout(wait); wait = window.setTimeout(() => { if (phys.size) { long = true; owner(); } }, 500);
    return;
  }
  if (e.key === 'Tab') return;
  clearTimeout(wait);
  if (flags(e)) draw();
  const some = phys.size > (phys.has('Shift') ? 1 : 0);
  if (!some && c !== 'Escape' && (e.target as Element)?.closest?.('button, a, input') && !box.contains(e.target as Node)) return; // Enter and Space press the button they are on
  if (c === 'KeyC' && some && document.activeElement !== box && !getSelection()?.isCollapsed) return; // copying is copying
  if (!active()) { if (some && find(phys, c)) { sink(c, 200); press(c); } return; }
  if (rest) { rest = false; latch.clear(); }
  // in the drill a wrong shortcut must not bookmark or print the sheet, but reload, zoom and the tools of the browser stay
  if (find(held(), c) || (drill && known.test(c) && !(some && (/^Digit/.test(c) || (e.shiftKey && c === 'KeyI'))))) e.preventDefault();
  if (e.repeat) return;
  if (c === 'Escape') {
    const was = !!drill; stop(); pin(false); box.blur(); sink(c, 200);
    if (!was) say([legend(c)], t('Close a panel or a dialog.'), t('And your keys are the browser’s again.'));
    return;
  }
  if (!known.test(c)) return;
  sink(c, phys.has('Meta') || onMac ? 220 : 0); press(c); // a Mac does not tell when a key goes up under Command
}, true);
addEventListener('keyup', (e) => {
  const c = keyOf(e), mod = modOf(c), was = active();
  if (sunk.delete(c)) draw();
  if (was && mod === 'Alt') e.preventDefault();
  if (!flags(e)) return;
  if (!phys.size) { clearTimeout(wait); long = false; owner(); }
  draw(); if (!drill && !told && phys.size) sayLayer();
}, true);
addEventListener('contextmenu', (e) => { if (active() && phys.has('Shift')) e.preventDefault(); });
addEventListener('blur', () => { phys.clear(); sunk.clear(); clearTimeout(wait); long = false; owner(); draw(); });

/* ---- pointing at the drawing ---- */
box.addEventListener('mousedown', (e) => { e.preventDefault(); box.focus({ preventScroll: true }); });
box.addEventListener('click', (e) => {
  const i = caps.findIndex((x) => x.e.contains(e.target as Node)); if (i < 0) return;
  const c = code(i), mod = modOf(c);
  if (!mod || (mod === 'Meta' && os !== 'mac')) { sink(c, 180); press(c); return; }
  if (rest) { rest = false; if (!latch.has(mod)) latch.clear(); }
  if (latch.has(mod)) latch.delete(mod); else { latch.add(mod); side.set(mod, c); }
  from = { x: keys[i].x + keys[i].u / 2, y: keys[i].y }; draw(); if (!drill) sayLayer();
});
box.addEventListener('pointerover', (e) => {
  if (drill || e.pointerType !== 'mouse') return;
  const i = caps.findIndex((x) => x.e.contains(e.target as Node)), hit = i < 0 ? undefined : find(held(), code(i));
  if (hit) say([...held().map(nameOf), legend(hit.code)], dot(t(hit.d)));
});
box.addEventListener('pointerleave', (e) => { if (!drill && e.pointerType === 'mouse') sayLayer(); });

/* ---- the drill ---- */
type Drill = { q: Combo[]; i: number; t0: number; miss: number; wrong: Set<Combo>; shown: boolean; right: boolean; tick: number };
let drill: Drill | null = null;
const PENALTY = 2, store = () => `drill-${os}`;
const load = () => { try { return parseFloat(localStorage.getItem(store()) ?? '') || 0; } catch { return 0; } };
const clockOf = (s: number) => `${Math.floor(s / 60)}:${(s % 60).toFixed(1).padStart(4, '0')}`, time = (s: number) => (s < 60 ? t('{s} seconds', { s: num(s, 1) }) : clockOf(s));
const show = (digits: string) => clock.replaceChildren(...[...digits].map((c) => Object.assign(document.createElement(/\d/.test(c) ? 'i' : 'span'), { textContent: c }))); // digits in cells of one width, so nothing trembles
const passed = (d: Drill) => (performance.now() - d.t0) / 1000 + d.miss * PENALTY;
function intro() { const b = load(); best.textContent = join(t('Ten questions against the clock. A mistake costs two seconds.'), b > 0 && t('Your best time is {time}.', { time: time(b) })); go.textContent = t('Start the drill'); }
function begin() {
  const pool = combos[os].filter((c) => !kept[os].includes(c.win));
  for (let i = pool.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [pool[i], pool[j]] = [pool[j], pool[i]]; }
  if (drill) clearInterval(drill.tick);
  const d: Drill = { q: pool.slice(0, 10), i: 0, t0: performance.now(), miss: 0, wrong: new Set(), shown: false, right: false, tick: window.setInterval(() => { show(clockOf(passed(d))); }, 100) };
  drill = d; show('0:00.0'); aux.hidden = false; go.textContent = t('Start again'); top.classList.add('asking');
  const r = read.getBoundingClientRect(), head = document.querySelector<HTMLElement>('.head')?.offsetHeight ?? 0;
  if (r.top < head || box.getBoundingClientRect().bottom > innerHeight) scrollTo({ top: scrollY + r.top - head - 8 });
  box.focus({ preventScroll: true }); pin(true); ask();
}
function ask() { const d = drill!; rest = false; latch.clear(); d.shown = d.right = false; hint.disabled = false; draw(); put(); }
function put(note = '') {
  const d = drill!; say([], t(d.q[d.i].d), note);
  const n = document.createElement('b'); n.className = 'kb-n'; n.textContent = t('{n} of {all}', { n: d.i + 1, all: d.q.length }); comboAt.append(n);
}
function judge(hit: Combo | undefined, m: Mod[], c: string, parts: string[]) {
  const d = drill!; if (d.right) return;
  const q = d.q[d.i];
  if (hit === q || twins[sig(m, c).replace('Meta', 'Control')] === q.win) {
    d.right = true; draw(); say(q.parts, t(q.d));
    setTimeout(() => { if (drill !== d) return; if (++d.i < d.q.length) ask(); else done(d); }, 420);
    return;
  }
  d.miss++; d.wrong.add(q); latch.clear(); draw();
  const pressed = parts.join(glue()); put(hit ? t('{keys} is “{what}”.', { keys: pressed, what: t(hit.d) }) : t('{keys} is not on the list.', { keys: pressed }));
}
hint.addEventListener('click', () => { const d = drill; if (!d || d.shown || d.right) return; d.shown = true; d.miss++; d.wrong.add(d.q[d.i]); hint.disabled = true; draw(); put(t('Like this. Now you.')); box.focus({ preventScroll: true }); });
function done(d: Drill) {
  const s = passed(d), b = load(), record = !b || s < b;
  end();
  if (record) try { localStorage.setItem(store(), s.toFixed(1)); } catch { /* a private window keeps nothing */ }
  const word = s < 15 ? t('You did not need this page.') : s < 30 ? t('Faster than any menu.') : s < 60 ? t('The mouse is getting worried.') : s < 120 ? t('A close race with the menu.') : t('The menu would have won.');
  say([], join(dot(time(s)), word), d.miss ? t('{n} mistake, {s} seconds of it. | {n} mistakes, {s} seconds of it.', { n: d.miss, s: d.miss * PENALTY }) : t('No mistakes.'));
  best.textContent = !b ? t('That is the time to beat.') : record ? t('A new best. It was {time}.', { time: time(b) }) : t('Your best is still {time}.', { time: time(b) });
  if (d.wrong.size) { best.append(` ${t('Look at these again:')} `); [...d.wrong].slice(0, 4).forEach((c, i) => { if (i) best.append(', '); best.append(Object.assign(document.createElement('kbd'), { textContent: c.parts.join(glue()) }), ` ${t(c.d)}`); }); best.append(dot()); }
  go.textContent = t('Once more');
}
function end() { if (!drill) return; clearInterval(drill.tick); drill = null; aux.hidden = true; top.classList.remove('asking'); latch.clear(); draw(); owner(); }
function stop() { if (!drill) return; end(); intro(); sayLayer(); }
go.addEventListener('click', begin);
$('#kb-stop').addEventListener('click', () => { stop(); pin(false); go.focus({ preventScroll: true }); });

/* ---- the system ---- */
function turn(to: Os) {
  stop(); os = to; root.dataset.os = to; phys.clear(); latch.clear(); side.clear(); rest = true; latch.add(os === 'mac' ? 'Meta' : 'Control');
  from = { x: os === 'mac' ? 3.5 : 0.75, y: 5 }; draw(); sayLayer(); intro(); dispatchEvent(new CustomEvent('kb-os'));
}
$('#kb-os').addEventListener('change', (e) => turn((e.target as HTMLInputElement).value as Os));
$<HTMLInputElement>(`#kb-os input[value=${os}]`).checked = true;
turn(os); owner();
// The opening: the first key goes down, and what works with it lights up from there
setTimeout(() => { box.classList.add('ready'); $('#kb-hold').classList.add('lit'); }, still.matches ? 0 : 500);
