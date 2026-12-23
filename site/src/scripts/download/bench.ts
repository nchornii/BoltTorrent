// The bench: a file is read here, piece by piece, and its sum is held against the published ones. Nothing leaves the page.
import { site } from '../../data/site';
import { join, num, t } from '../../i18n/t';
import { $, $$, clamp, run } from '../util';
import { Sha256 } from './sha';

const root = $('#check'), bench = $('#bench', root), ask = $('.g-ask', bench), pair = $('.g-pair', bench), pick = $<HTMLInputElement>('#g-pick');
const says = $('.g-says h2', root), why = $('#g-why'), mine = $$('#g-sum > span'), that = $$('#g-that > span'), fill = $('.g-pieces i', bench);
const first = { h: says.textContent!, p: why.textContent! }, CHUNK = 1e6, LARGE = 3e8, releasesAt = `${site.repo}/releases/tag/v`;
const list = () => $$('.g-sums li', root), mb = (n: number) => (n < 1e5 ? t('{n} bytes', { n }) : t('{n} MB', { n: num(n / 1e6, 1) }));
let turn = 0, stop = () => {};

/** Writes the verdict. Strings only, so a file's name can never become part of the page. */
type Bit = string | { t: string; href: string };
const link = (b: { t: string; href: string }) => { const a = document.createElement('a'); a.textContent = b.t; a.href = b.href; return a; };
/** A text whose link stands where its language puts it: "… or <a>fetch it again</a>." */
const linked = (text: string, href: string): Bit[] => text.split(/<a>(.*?)<\/a>/).flatMap<Bit>((part, i) => (i % 2 ? [{ t: part, href }] : part ? [part] : []));
function tell(h: string, ...bits: Bit[]) {
  says.textContent = h; const p = document.createElement('span'); p.append(...bits.map((b) => (typeof b === 'string' ? b : link(b)))); why.replaceChildren(p);
  if (isSecureContext) return;
  const n = document.createElement('span'); n.className = 'note'; why.append(n);
  n.append(...linked(location.protocol === 'file:' ? t('You have opened a saved copy of this page. Its sums are as old as the copy. <a>Compare with the list on GitHub</a>.') : t('This page came without encryption, so its sums could have been changed on the way. <a>Compare with the list on GitHub</a>.'), site.links.sums).map((b) => (typeof b === 'string' ? b : link(b))));
}
const cells = (spans: HTMLElement[], hex: string) => spans.flatMap((s, i) => { const es = [...hex.slice(i * 8, i * 8 + 8)].map((c) => { const e = document.createElement('i'); e.textContent = c; return e; }); s.replaceChildren(...es); return es; });
function clear() {
  stop(); turn++; for (const li of list()) li.classList.remove('told', 'away');
  [...mine, ...that].forEach((s) => s.replaceChildren()); $('#g-theirs').textContent = $('#g-theirs-size').textContent = ''; fill.style.width = '0'; $('#g-that').style.transform = '';
}
/** The empty bench, with what there is to say. */
function open(h = first.h, ...bits: Bit[]) { clear(); pair.hidden = true; ask.hidden = false; pick.value = ''; tell(h, ...(bits.length ? bits : [first.p])); }
function name(n: string, size: string) { ask.hidden = true; pair.hidden = false; $('#g-mine').textContent = n; $('#g-mine-size').textContent = size; }

async function read(file: File, others = 0) {
  if (!file.size) return open(t('An empty file.'), t('{file} has no bytes in it. The download did not finish. Fetch it again.', { file: file.name }));
  if (file.size > LARGE) return open(t('Not one of ours.'), t('{file} has {size}. The largest of the five has {most}, so it was not even read.', { file: file.name, size: mb(file.size), most: mb(Math.max(...list().map((l) => Number(l.dataset.size)))) }));
  clear(); const now = turn, sum = new Sha256(); name(file.name, others ? t('{size}, one of the {n} you gave', { size: mb(file.size), n: others + 1 }) : mb(file.size)); tell(t('Reading.'), t('Byte by byte, here in your browser.'));
  try {
    for (let at = 0; at < file.size; at += CHUNK) {
      sum.add(new Uint8Array(await file.slice(at, at + CHUNK).arrayBuffer())); if (now !== turn) return;
      fill.style.width = clamp((at + CHUNK) / file.size) * 100 + '%';
    }
  } catch { if (now === turn) open(t('It would not open.'), t('The browser was not allowed to read that file. It may have been moved since, or another program holds it.')); return; }
  compare(sum.hex(), file);
}

const agree = (a: string, b: string) => [...a].filter((c, i) => c === b[i]).length;
const plain = (n: string) => n.toLowerCase().replace(/\s*(\(\d+\)|[-–—]?\s*(copy|копия|cópia|másolat|副本))(?=\.\w+$)/, ''); // what a browser adds to a second download
/** An installer carries its version inside, as Windows shows it under Properties. */
async function inside(file: File) {
  if (!/\.exe$/i.test(file.name)) return;
  const word = [...'ProductVersion'].flatMap((c) => [c.charCodeAt(0), 0]), d = new Uint8Array(await file.arrayBuffer());
  for (let i = d.indexOf(80); i >= 0; i = d.indexOf(80, i + 1)) {
    if (d[i + 2] !== 114 || !word.every((b, k) => d[i + k] === b)) continue;
    let s = ''; for (let k = i + word.length; k < i + word.length + 40; k += 2) { const c = d[k] | (d[k + 1] << 8); if (c > 45 && c < 58) s += String.fromCharCode(c); else if (s) break; }
    const v = /^\d+\.\d+\.\d+/.exec(s)?.[0]; if (v) return v;
  }
}
async function compare(hex: string, file?: File) {
  const now = turn, all = list(), hit = all.find((l) => l.dataset.sum === hex);
  const named = file && all.find((l) => plain(file.name) === l.dataset.name), near = hit ?? named ?? all.reduce((a, b) => (agree(hex, b.dataset.sum!) > agree(hex, a.dataset.sum!) ? b : a));
  const sum = near.dataset.sum!, n = agree(hex, sum); let old: string | undefined;
  if (!hit && file) old = /(\d+\.\d+\.\d+)/.exec(file.name)?.[1] ?? await inside(file).catch(() => undefined);
  if (now !== turn) return;
  const a = cells(mine, hex), b = cells(that, sum); near.classList.add('away');
  $('#g-theirs').textContent = near.dataset.name!; $('#g-theirs-size').textContent = hit ? t('The published sum') : named ? t('The published sum of that name') : t('The nearest of the five published sums');
  // the published digits come up from their row to stand under yours, and the marker runs over the pairs
  const line = $('#g-that'), far = $('.g-hex', near).getBoundingClientRect().top - line.getBoundingClientRect().top;
  const mark = (k: number) => { for (let i = 0; i < 64; i++) { const seen = i < k, same = hex[i] === sum[i]; for (const e of [a[i], b[i]]) { e.classList.toggle('on', seen && same); e.classList.toggle('off', seen && !same); } } };
  let halt = () => {}; stop = () => halt();
  halt = run(620, (k) => { line.style.transform = `translateY(${far * (1 - k)}px)`; }, () => { line.style.transform = ''; halt = run(900, (k) => mark(Math.round(k * 64)), verdict); });
  function verdict() {
    near.classList.remove('away');
    if (hit) { near.classList.add('told'); return tell(t('The same file.'), ...linked(t('All 64 digits agree: this is {file}, {kind}, exactly as it was published with {v}. <a>Now start it</a>.', { file: near.dataset.name!, kind: near.dataset.kind!, v: site.version }), '#start')); }
    const again = near.querySelector('a')!.href, v = { file: file?.name ?? '', v: site.version, old: old ?? '' };
    const digits = named ? join(n ? t('{n} of 64 digits agrees. | {n} of 64 digits agree.', { n }) : t('None of the 64 digits agree.'), t('Chance alone gives about four.'))
      : n ? t('{n} of 64 digits agrees with the nearest sum, about what chance gives. | {n} of 64 digits agree with the nearest sum, about what chance gives.', { n }) : t('None of the 64 digits agree with the nearest sum, about what chance gives.');
    if (!file && n > 16) return tell(t('Close, and still wrong.'), t('{n} of 64 digits agree with {file}. Another file would share about four, so the sum was probably miscopied. Copy it again: only 64 of 64 counts.', { n, file: near.dataset.name! }));
    if (!file) return tell(t('No such sum.'), join(t('No file of {v} has the sum you pasted.', v), digits));
    if (old && old !== site.version && /bolt/i.test(file.name)) return tell(t('Another version.'), ...linked(t('This file calls itself {old}, and the sums here belong to {v}. The sums of {old} stand <a>with its release</a>. A file can call itself anything, so do compare them.', v), releasesAt + old));
    if (named && file.size < Number(near.dataset.size)) return tell(t('Cut short.'), ...linked(t('It has {size} of {whole}, so the download stopped early. <a>Fetch it again</a>.', { size: mb(file.size), whole: mb(Number(near.dataset.size)) }), again));
    if (named) return tell(t('Do not run it.'), ...linked(join(t('It has the right name and the wrong contents.'), digits, t('<a>Fetch it again</a> and check once more.')), again));
    tell(t('Not one of ours.'), join(t('{file} is no file of {v}.', v), digits));
  }
}

/* The ways in: the button, a drop anywhere on the page, a paste */
const best = (fs: File[]) => fs.find((f) => /bolt/i.test(f.name)) ?? fs[0];
const show = () => { const r = root.getBoundingClientRect(); if (r.top < -80 || r.top > innerHeight * 0.35) root.scrollIntoView(); };
pick.addEventListener('change', () => { const fs = [...(pick.files ?? [])]; if (fs.length) read(best(fs), fs.length - 1); });
$('#g-other').addEventListener('click', () => { open(); pick.focus({ preventScroll: true }); });
const can = $('.g-can', ask), asks = can.textContent!; let off = 0;
const over = (on: boolean) => { bench.classList.toggle('over', on); can.textContent = on ? t('Let go.') : asks; };
addEventListener('dragover', (e) => {
  if (!e.dataTransfer?.types.includes('Files')) return;
  e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; clearTimeout(off); off = window.setTimeout(() => over(false), 260);
  if (!bench.classList.contains('over')) { open(); over(true); show(); }
});
bench.addEventListener('dragover', (e) => e.preventDefault()); // here even a link may be dropped, and is told what it is
addEventListener('drop', (e) => {
  const d = e.dataTransfer, fs = [...(d?.files ?? [])], here = bench.contains(e.target as Node); if (!fs.length && !here) return;
  e.preventDefault(); clearTimeout(off); over(false); show();
  if (!fs.length) return open(t('Nothing in it.'), t('That was a link or a piece of text. Drop the file itself, from your Downloads folder.'));
  if ([...d!.items].some((i) => i.webkitGetAsEntry?.()?.isDirectory)) return open(t('That is a folder.'), t('Drop the file you downloaded, as it came: the installer, the .zip, the .dmg or the AppImage.'));
  read(best(fs), fs.length - 1);
});
addEventListener('paste', (e) => {
  if ((e.target as Element).closest?.('input:not([type="file"]):not([type="radio"]), textarea')) return;
  const fs = [...(e.clipboardData?.files ?? [])]; if (fs.length) { show(); return void read(best(fs), fs.length - 1); }
  const hex = /(?:^|[^0-9a-f])([0-9a-f]{64})(?![0-9a-f])/i.exec(e.clipboardData?.getData('text') ?? '')?.[1].toLowerCase();
  if (hex) { show(); clear(); name(t('The sum you pasted'), ''); fill.style.width = '100%'; compare(hex); }
});
if (!isSecureContext) tell(first.h, first.p);
