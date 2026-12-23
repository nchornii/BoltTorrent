// Lays a drawn window over the picture of the real one, to see where they part.
//   node scripts/window-check.mjs <view> <folder for the pictures> [light|dark] [x,y,w,h in pixels of the 1682 x 1054 picture]
// Writes <view>-<side>-real.png, -web.png, -both.png (real above, drawn below) and -diff.png, and prints how much differs.
// The pictures of the real window are kept outside the site: SHOTS=<folder> (default ../docs/internal/site-window/shots).
import { mkdir, readFile } from 'node:fs/promises';
import path from 'node:path';
import sharp from 'sharp';
import { chromium } from 'playwright';

const [view, out = '.', side = 'light', area] = process.argv.slice(2);
if (!view) { console.error('usage: node scripts/window-check.mjs <view> <out> [light|dark] [x,y,w,h]'); process.exit(1); }
const origin = process.env.ORIGIN ?? 'http://127.0.0.1:4420', shots = path.resolve(process.env.SHOTS ?? '../docs/internal/site-window/shots');
await mkdir(out, { recursive: true });
const W = 1682, H = 1054, scale = 1.25, name = path.join(out, `${view}-${side}`);
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: Math.ceil(W / scale), height: Math.ceil(H / scale) }, deviceScaleFactor: scale });
page.on('pageerror', (e) => console.log('page error:', e.message));
await page.addInitScript((s) => localStorage.setItem('side', s === 'dark' ? 'night' : ''), side);
await page.goto(`${origin}/window/${view}/`, { waitUntil: 'networkidle' });
await page.evaluate(() => document.fonts.ready);
const web = await page.screenshot({ clip: { x: 0, y: 0, width: W / scale, height: H / scale } });
const over = await page.evaluate(() => [...document.querySelectorAll('.app *')].filter((e) => !e.closest('svg') && e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).overflowX === 'visible' && e.clientWidth > 0 && getComputedStyle(e).display !== 'inline').slice(0, 8).map((e) => `${e.className || e.tagName}: ${e.scrollWidth} in ${e.clientWidth} "${(e.textContent ?? '').trim().slice(0, 40)}"`));
if (over.length) console.log('sticks out:\n  ' + over.join('\n  '));
await browser.close();

const [x, y, w, h] = area ? area.split(',').map(Number) : [0, 0, W, H], cut = { left: x, top: y, width: w, height: h };
const real = await sharp(await readFile(path.join(shots, `${view}-${side}.webp`))).extract(cut).removeAlpha().png().toBuffer();
const mine = await sharp(web).resize(W, H, { fit: 'fill' }).extract(cut).removeAlpha().png().toBuffer();
await sharp(real).toFile(`${name}-real.png`); await sharp(mine).toFile(`${name}-web.png`);
const wide = w > h * 1.2;
await sharp({ create: { width: wide ? w : w * 2 + 8, height: wide ? h * 2 + 8 : h, channels: 3, background: '#f0f' } })
  .composite([{ input: real, left: 0, top: 0 }, wide ? { input: mine, left: 0, top: h + 8 } : { input: mine, left: w + 8, top: 0 }]).png().toFile(`${name}-both.png`);
await sharp(real).composite([{ input: mine, blend: 'difference' }]).png().toFile(`${name}-diff.png`);
const { data } = await sharp(`${name}-diff.png`).greyscale().raw().toBuffer({ resolveWithObject: true });
let far = 0; for (const v of data) if (v > 40) far++;
console.log(`${view} ${side}: ${(100 * far / data.length).toFixed(2)} % of the pixels differ`);
