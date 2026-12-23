// Pictures of a built page at chosen places, for looking while working:
//   node scripts/look.mjs <url> <out folder> <WxH> [night] <name=y | name=#selector@offset | name:hover=selector | name:click=selector | name:js=code> ...
// y counts in pixels, the offset in screens. "all" walks the whole page instead.
import { mkdir } from 'node:fs/promises';
import { chromium } from 'playwright';
const [url, out, size, ...rest] = process.argv.slice(2);
const night = rest.includes('night'), places = rest.filter((x) => x !== 'night');
const [width, height] = size.split('x').map(Number), phone = width < 700;
await mkdir(out, { recursive: true });
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: phone ? 2 : 1, isMobile: phone, hasTouch: phone, reducedMotion: process.env.STILL ? 'reduce' : 'no-preference' });
if (night) await page.addInitScript(() => localStorage.setItem('side', 'night'));
page.on('console', (m) => { if (m.type() === 'error' || m.type() === 'warning') console.log(m.type(), m.text()); });
page.on('pageerror', (e) => console.log('pageerror', e.stack));
page.on('response', (r) => { if (r.status() >= 400) console.log(r.status(), r.url()); });
await page.goto(url, { waitUntil: 'load' });
await page.waitForTimeout(2300);
const scroll = async (y, steps = 24) => {
  const from = await page.evaluate(() => scrollY);
  for (let i = 1; i <= steps; i++) { await page.evaluate((v) => scrollTo({ top: v, behavior: 'instant' }), from + ((y - from) * i) / steps); await page.waitForTimeout(16); }
};
const shot = (name) => page.screenshot({ path: `${out}/${name}.png` });
if (places[0] === 'all') {
  const by = +(places[1] ?? 0.85);
  for (let n = 0, y = 0; n < 60; n++) {
    await shot(String(n).padStart(2, '0'));
    const max = await page.evaluate(() => document.documentElement.scrollHeight - innerHeight);
    if (y >= max - 2) break;
    y = Math.min(max, y + height * by); await scroll(y, 14); await page.waitForTimeout(1100);
  }
} else for (const place of places) {
  const k = place.indexOf('='), [name, act] = place.slice(0, k).split(':'), at = place.slice(k + 1);
  if (act === 'hover') await page.hover(at); else if (act === 'click') await page.click(at); else if (act === 'js') await page.evaluate(at);
  else await scroll(await page.evaluate((at) => {
    const [sel, off = '0'] = at.split('@'), base = /^\d/.test(sel) ? +sel : document.querySelector(sel).getBoundingClientRect().top + scrollY;
    return Math.round(base + parseFloat(off) * innerHeight);
  }, at));
  await page.waitForTimeout(name.startsWith('mid') ? 60 : act ? 900 : 1700);
  await shot(name);
}
console.log('height', await page.evaluate(() => document.documentElement.scrollHeight), 'sideways', await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth));
await browser.close();
