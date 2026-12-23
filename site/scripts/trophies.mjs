// Copies the visible awards and the covered cup out of the app and draws a still of each (public/trophies/<id>.webp).
//   node scripts/trophies.mjs
// The animations are the app's own files: Lottie packed with gzip (crates/bolttorrent_desktop/assets/trophies).
import { chromium } from 'playwright';
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { gunzipSync } from 'node:zlib';
import sharp from 'sharp';
import { awards } from '../src/data/awards.ts';

const from = '../crates/bolttorrent_desktop/assets/trophies';
const to = 'public/trophies';
await mkdir(to, { recursive: true });
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 512, height: 512 } });
await page.setContent('<body style="margin:0;background:transparent"><div id="a" style="width:512px;height:512px"></div>');
await page.addScriptTag({ path: 'node_modules/lottie-web/build/player/lottie_light.min.js' });
for (const { id, still } of [...awards, { id: 'hidden', still: 0.6 }]) {
  await copyFile(`${from}/${id}.tgs`, `${to}/${id}.tgs`);
  const data = JSON.parse(gunzipSync(await readFile(`${from}/${id}.tgs`)).toString());
  await page.evaluate(({ data, still }) => {
    window.anim?.destroy();
    window.anim = lottie.loadAnimation({ container: document.getElementById('a'), renderer: 'svg', loop: false, autoplay: false, animationData: data });
    window.anim.goToAndStop(Math.round((window.anim.totalFrames - 1) * still), true);
  }, { data, still: still ?? 0.6 });
  const png = await page.screenshot({ omitBackground: true });
  await writeFile(`${to}/${id}.webp`, await sharp(png).resize(320).webp({ quality: 86, alphaQuality: 90, effort: 6 }).toBuffer());
  console.log(id, data.w, data.fr, data.op);
}
await browser.close();
