// The picture a link to the site shows (public/og.png, 1200x630): the cover without its buttons.
//   node scripts/og.mjs http://127.0.0.1:4321/
import { chromium } from 'playwright';
import sharp from 'sharp';
const browser = await chromium.launch(), page = await browser.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 2 });
await page.addInitScript(() => { document.addEventListener('DOMContentLoaded', () => { const s = document.createElement('style'); s.textContent = `
  html { font-size: 11.500px !important; overflow: hidden !important; } :root { --head: 0px !important; --m: 40px !important; }
  .head, .skip, .part { display: none !important; } .stage { height: 100vh !important; }
  .hero { padding: 40px 48px 40px !important; } .hero h1 { font-size: 72px !important; } .hero-get { width: 420px !important; } .hero-get .lead { font-size: 25px !important; margin: 0 !important; }
  .get2, .get-more { display: none !important; }
  .og-mark { position: absolute; left: 48px; bottom: 150px; width: 300px; fill: var(--ink); }`; document.head.append(s); }); });
await page.goto(process.argv[2] ?? 'http://127.0.0.1:4321/', { waitUntil: 'networkidle' });
await page.evaluate(() => { const l = document.querySelector('.head-logo svg').cloneNode(true); l.setAttribute('class', 'og-mark'); document.querySelector('.stage').append(l); document.querySelector('.hero-get .lead').textContent = 'Free software in Rust. No ads, no account, no telemetry.'; });
await page.waitForTimeout(2500);
await sharp(await page.screenshot()).resize(1200, 630, { kernel: 'lanczos3' }).png({ palette: true, quality: 95 }).toFile('public/og.png');
await browser.close();
