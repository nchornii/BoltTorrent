// Turns raw pictures of the program's window into the ones the drawn window is compared with: node scripts/shots.mjs <folder with the raw PNGs> [out]
// The site itself shows no screenshot: src/app draws the window. window-check.mjs lays the drawing over these pictures.
// The raw ones come from the program, off screen, on demo data: tools/gpui-shots.ps1 of this repository with
// -Width 1360 -Height 850, text 110 %, each view light and dark, named w-<view>-<light|dark>.png (1684x1055).
import { readdir, mkdir } from 'node:fs/promises';
import path from 'node:path';
import sharp from 'sharp';

const raw = process.argv[2];
if (!raw) { console.error('usage: node scripts/shots.mjs <raw folder> [out]'); process.exit(1); }
const out = path.resolve(process.argv[3] ?? process.env.SHOTS ?? '../docs/internal/site-window/shots');
await mkdir(out, { recursive: true });
for (const f of (await readdir(raw)).filter((n) => /^w-.*\.png$/.test(n))) {
  const name = f.slice(2, -4), img = sharp(path.join(raw, f)), { width, height } = await img.metadata();
  if (width !== 1684 || height !== 1055) console.warn(name, `${width}x${height}`);
  // one pixel of the left, right and lower side is the dark edge of the real window
  await img.extract({ left: 1, top: 0, width: 1682, height: 1054 }).webp({ quality: 82, effort: 6, smartSubsample: true }).toFile(path.join(out, `${name}.webp`));
}
