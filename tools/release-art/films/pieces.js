// The language of the release films: a torrent is made of pieces, and so is everything that happens to it. A piece is a lemon tile
// on ink; a piece that is not there is its outline; a piece on its way is white; a piece that is deleted or fails turns red.
// That is the material. What is built of it (a table, a word, a disk, a wall) and where it is seen from is each film's own.
const LEMON = [228, 242, 26], WHITE = [255, 255, 255], RED = [239, 59, 54];
const PITCH = 36.2, TILE = 29, THICK = 9, COLS = 30, LEFT = 60;

// The table: every file a name with its size and its tiles under it. files: [[name, size as shown, MB], …], per: MB in a tile.
const table = (files, per) => {
  let y = 36;
  const out = files.map(([name, size, mb], f) => {
    const n = Math.round(mb / per), file = { f, name, size, y, cells: [] };
    for (let i = 0; i < n; i++) {
      const c = i % COLS, r = Math.floor(i / COLS);
      file.cells.push({ f, i, c, r, x: LEFT + c * PITCH + TILE / 2, y: y + 58 + r * PITCH + TILE / 2, a: rnd(i * 3.1 + f * 57), b: rnd(i * 1.7 + f * 91 + 5) });
    }
    y += 58 + Math.ceil(n / COLS) * PITCH + 17;
    return file;
  });
  out.height = y;
  return out;
};

// Seen straight on: a point of the scene is the same point of the picture, and a tile still shows its lower side.
const FRONT = { x: 600, y: 400, s: 1, tilt: 0, rot: 0, lift: 0.55 };

const brush = (canvas, over = 2) => {
  canvas.width = 1200 * over; canvas.height = 800 * over;
  const g = canvas.getContext("2d"), tile = new Path2D();
  tile.roundRect(-TILE / 2, -TILE / 2, TILE, TILE, 7);
  let m;
  // puts the point (x, y) of the table, z above it, under the brush
  const at = (x, y, z = 0, s = 1) => g.setTransform(over * m.a * s, over * m.b * s, over * m.c * s, over * m.d * s,
    over * (m.e + m.a * (x - m.x) + m.c * (y - m.y)), over * (m.f + m.b * (x - m.x) + m.d * (y - m.y) - m.up * z));
  const turned = (p) => { if (p.turn) g.rotate(p.turn); };
  const css = (c, k = 1) => `rgb(${c[0] * k},${c[1] * k},${c[2] * k})`;
  return {
    // The camera looks at (x, y) of the table: `s` closer, `tilt` from straight above (0) to low (60), `rot` turned; the point is
    // put (ox, oy) away from the middle of the picture. `lift`: how much of its height shows, when not what the tilt gives.
    look({ x, y, s, tilt, rot, ox = 0, oy = 0, lift }) {
      const r = rot * TAU / 360, k = tilt * TAU / 360;
      m = { x, y, a: s * Math.cos(r), b: s * Math.sin(r) * Math.cos(k), c: -s * Math.sin(r), d: s * Math.cos(r) * Math.cos(k), up: lift ?? s * Math.sin(k), e: 600 + ox, f: 400 + oy };
      g.setTransform(1, 0, 0, 1, 0, 0); g.globalAlpha = 1; g.clearRect(0, 0, canvas.width, canvas.height);
    },
    // where a point of the table is on the picture
    spot: (x, y) => [m.e + m.a * (x - m.x) + m.c * (y - m.y), m.f + m.b * (x - m.x) + m.d * (y - m.y)],
    // p: { x, y, turn }, the turn in radians
    hole(p, { o = 1, c = "#34343b", w = 2.4, z = 0 } = {}) {
      if (o <= 0.01) return;
      at(p.x, p.y, z); turned(p); g.globalAlpha = o; g.strokeStyle = c; g.lineWidth = w;
      g.scale((TILE - 4) / TILE, (TILE - 4) / TILE); g.stroke(tile); g.globalAlpha = 1;
    },
    tile(p, { z = 0, s = 1, c = LEMON, o = 1 } = {}) {
      if (s <= 0.01 || o <= 0.01) return;
      g.globalAlpha = o;
      const n = Math.max(1, Math.ceil(THICK * m.up / 1.2));
      g.fillStyle = css(c, 0.6);
      for (let k = 0; k < n; k++) { at(p.x, p.y, z + THICK * s * k / n, s); turned(p); g.fill(tile); }
      at(p.x, p.y, z + THICK * s, s); turned(p); g.fillStyle = css(c); g.fill(tile); g.globalAlpha = 1;
    },
    // words lying on the table
    font(size, weight = 600) { g.font = `${weight} ${size}px Display`; g.letterSpacing = `${-0.02 * size}px`; },
    width: (text) => g.measureText(text).width,
    // `upto`: how much of it is uncovered, from the left
    word(text, x, y, { size = 41, weight = 600, c = "#f4f4f5", o = 1, right = false, upto = 1 } = {}) {
      if (o <= 0 || upto <= 0) return;
      g.save(); at(x, y); this.font(size, weight); g.globalAlpha = o; g.fillStyle = c; g.textAlign = right ? "right" : "left"; g.textBaseline = "alphabetic";
      if (upto < 1) { g.beginPath(); g.rect(-size, -size * 1.2, size + (g.measureText(text).width + 4) * upto, size * 1.6); g.clip(); }
      g.fillText(text, 0, 0); g.restore();
    },
    dot(x, y, r, { fill, line, w = 3, o = 1 }) {
      if (o <= 0.01 || r <= 0) return;
      at(x, y); g.globalAlpha = o; g.beginPath(); g.arc(0, 0, r, 0, TAU);
      if (fill) { g.fillStyle = css(fill); g.fill(); }
      if (line) { g.strokeStyle = line; g.lineWidth = w; g.stroke(); }
      g.globalAlpha = 1;
    },
    // draws only inside the box (in points of the picture)
    inside(x, y, w, h, r, draw) {
      g.save(); g.setTransform(over, 0, 0, over, 0, 0); g.beginPath(); g.roundRect(x, y, w, h, r); g.clip(); draw(); g.restore();
    },
    frame(x, y, w, h, r, c, line = 3, o = 1) {
      g.setTransform(over, 0, 0, over, 0, 0); g.globalAlpha = o; g.strokeStyle = c; g.lineWidth = line;
      g.beginPath(); g.roundRect(x, y, w, h, r); g.stroke(); g.globalAlpha = 1;
    },
    line(x1, y1, x2, y2, c, w) {
      at(0, 0); g.strokeStyle = c; g.lineWidth = w; g.lineCap = "round"; g.beginPath(); g.moveTo(x1, y1); g.lineTo(x2, y2); g.stroke();
    },
    bar(x, y, w, h, c, r = 8) { at(x, y); g.fillStyle = c; g.beginPath(); g.roundRect(0, 0, w, h, r); g.fill(); },
  };
};

const blend = (a, b, k) => a.map((v, i) => mix(v, b[i], k));

// A file that is being seeded: now and then a tile turns white and a copy of it goes up and is gone. Whole turns in `dur`, so
// it loops. `calm`: how much of it is seen, 0 to 1.
const seeding = (b, p, t, dur, calm = 1) => {
  const live = p.b < 0.2 ? 1 : 0, w = (t / dur * (p.b < 0.1 ? 2 : 1) + p.a) % 1, k = live * calm * E.hop(clamp(w * 6));
  b.tile(p, { c: LEMON.map((v, i) => mix(v, WHITE[i], k)) });
  return live && w < 0.17 ? { p, z: 74 * E.out3(w / 0.2), o: calm, s: (1 - w / 0.2) ** 0.8, c: WHITE } : null;
};
