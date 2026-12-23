// A forest in which every tree is one copy you gave away, from 1 to 10,000. The eye steps back as it grows.
import { dice } from './iso';

type Tree = { x: number; y: number; k: number; i: number };
const ALL = 10000, GAP = 1; // trees stand one unit apart, on the average
let trees: Tree[] | null = null;
function plant() { // in the order of planting: from the middle outwards, wider than deep, then sorted by depth
  const r = dice(9), spots: Tree[] = [], X = 90, Y = 36;
  for (let y = -Y; y <= Y; y++) for (let x = -X; x <= X; x++) spots.push({ x: (x + (y & 1) * 0.5 + (r() - 0.5) * 0.7) * GAP, y: (y + (r() - 0.5) * 0.7) * GAP, k: 0.8 + r() * 0.45, i: 0 });
  const far = (t: Tree) => (t.x / 2.5) ** 2 + t.y ** 2;
  spots.sort((a, b) => far(a) - far(b)); spots.length = ALL; spots.forEach((t, i) => { t.i = i; });
  spots[0].x = spots[0].y = 0;
  return spots.sort((a, b) => a.y - b.y);
}

export type Look = { left: string; right: string; line: string; ground: string };
/** n: copies, not only whole ones. The canvas has already its size in device pixels; u: device pixels in a unit of the sheet. */
export function paintForest(c: HTMLCanvasElement, n: number, look: Look, u: number) {
  trees ??= plant();
  const g = c.getContext('2d')!, W = c.width, H = c.height;
  g.clearRect(0, 0, W, H);
  // one step of the wood in pixels: a lone sprout is large, ten thousand trees fill the sheet from edge to edge
  const lg = Math.log10(n), late = Math.min(1, Math.max(0, (lg - 1.6) / 2.4));
  const reach = Math.sqrt(n / Math.PI / 2.5) * 2.5 + 0.9, step = Math.min((150 + 170 * Math.max(0, 1 - lg)) * u, ((W * 0.5) / reach) * (1 + 0.34 * late)), dy = step * 0.5, big = 1 + 1.1 * late;
  const ox = W / 2, oy = H * 0.6 + Math.min(H * 0.26, step * 0.7) * (1 - Math.min(1, lg / 2.2));
  const lw = Math.max(0.6 * u, Math.min(1.5 * u, step * 0.016 + 0.5 * u)), lines = step > 17 * u;
  g.lineJoin = g.lineCap = 'round'; g.lineWidth = lw; g.strokeStyle = look.line;
  let L = new Path2D(), R = new Path2D(), O = new Path2D(), row = -1e9, has = 0;
  const flush = () => { if (!has) return; g.fillStyle = look.right; g.fill(R); g.fillStyle = look.left; g.fill(L); if (lines) g.stroke(O); L = new Path2D(); R = new Path2D(); O = new Path2D(); has = 0; };
  for (const t of trees) {
    if (t.i >= n) continue;
    const x = ox + t.x * step, y = oy + t.y * dy;
    if (x < -step || x > W + step || y < -step || y > H + step * 2.4) continue;
    if (t.y - row > (lines ? 0.0001 : 0.3)) { flush(); row = t.y; }
    // a tree grows while nine more are planted for each that was there before it
    const age = Math.min(1, Math.log10(Math.max(1, n / (t.i + 0.6))) / 1.15 + 0.08 * Math.min(1, n - t.i)), h = step * (0.35 + 1.75 * age) * t.k * big; has++;
    if (age < 0.3 && lines) { // a sprout: a stem and two leaves
      const s = step * 0.36 * (0.5 + age * 2) * big;
      O.moveTo(x, y); O.lineTo(x, y - s * 1.1);
      const leaf = (dir: number, at: number, k: number) => { const p = new Path2D(); const y0 = y - s * at; p.moveTo(x, y0); p.quadraticCurveTo(x + dir * s * 0.8 * k, y0 + s * 0.02, x + dir * s * 0.95 * k, y0 - s * 0.72 * k); p.quadraticCurveTo(x + dir * s * 0.1 * k, y0 - s * 0.66 * k, x, y0); L.addPath(p); O.addPath(p); };
      leaf(1, 0.7, 0.85); leaf(-1, 1.08, 1);
      continue;
    }
    const cone = (base: number, tip: number, w: number) => {
      const yb = y - h * base, yt = y - h * tip, d = w * 0.32;
      L.moveTo(x, yt); L.lineTo(x - w, yb); L.lineTo(x + w * 0.12, yb + d); L.closePath();
      R.moveTo(x, yt); R.lineTo(x + w * 0.12, yb + d); R.lineTo(x + w, yb - d * 0.1); R.closePath();
      if (lines) { O.moveTo(x, yt); O.lineTo(x - w, yb); O.lineTo(x + w * 0.12, yb + d); O.lineTo(x + w, yb - d * 0.1); O.closePath(); O.moveTo(x, yt); O.lineTo(x + w * 0.12, yb + d); }
    };
    if (lines) { O.moveTo(x, y); O.lineTo(x, y - h * 0.2); cone(0.16, 0.7, h * 0.25); flush(); has = 1; cone(0.46, 1, h * 0.18); flush(); } else cone(0.1, 1, h * 0.24);
  }
  flush();
}
