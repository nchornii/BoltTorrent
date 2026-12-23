// The final page: one torrent travels down it. What all its story pictures share: the fall, the row, the list, the keys (from direction D, the round is 12 s now).
// Every picture: film({ dur: P, from: FROM, … }), a frame of FW units, round corners by ground(g, H).
// gap (PLAN): seconds from the moment the row has left this picture (its upper edge is at the picture's lower edge) to the tick (its lower edge is at the next picture's upper edge).
//   D = the distance between the two pictures on the page in units of the frame: gap = (D - RZ) / V. A row of the list between them, d units under the upper picture, sees it at passing(t, d, gap).
// In a picture: `const G = PLAN.queue`, then goT(from, H, G), going(t, from, H, G), airOut(t, from, H, G).
// Texts of a row: `says` (right end) and `sub` (second line) take a string or [["↓ 0.3 MB/s"], [2, "↓ 4.8 MB/s"], [6, "—"]]: figures turn digit by digit, "1st in line" too, words change in .3 s one after the other.
"use strict";
const PH = false;   // the build script turns it on for the drawings for phones
const P = 12, FROM = 1.2, { FW, LX, LW, Z } = PH ? { FW: 760, LX: 20, LW: 720, Z: 2.3 } : { FW: 1440, LX: 61.3, LW: 1317.4, Z: 2.8 }, RW = LW / Z, RZ = RH * Z, V = 1500, GAP = .1;
const NAME = "Caminandes S01E01", SIZE = 1.9, gb = f => (SIZE * f).toFixed(1), PEER = n => PH ? "" : ` · ${n} peers`, part = f => `${gb(f)} of ${SIZE} GB${PEER(21)}`, FAST = "↓ 31.2 MB/s";
// ---- the fall. At the tick (t = 0) the row's lower edge touches the picture's upper edge; GAP before it the row has left the picture above. One speed V at every
// edge; a short way takes a little less time than a long one, so it starts and lands softer
const fallT = d => .5 + d * .00055, landT = to => fallT(to + RZ), landing = (t, to) => { const d = to + RZ, T = fallT(d); return to - d * Math.pow(1 - clamp(t / T), V * T / d); }, goT = (from, H, gap = GAP) => P - gap - fallT(H - from), going = (t, from, H, gap = GAP) => { const d = H - from, T = fallT(d); return from + d * Math.pow(clamp((t - P + gap + T) / T), V * T / d); };
const airIn = (t, to) => 1 - io(t, landT(to) * .5, landT(to) * 1.02), airOut = (t, from, H, gap = GAP, lead = .22) => io(t, goT(from, H, gap) - lead, goT(from, H, gap) + .16);
// the same row on a strip of the page between two pictures, d units under the upper one: its upper edge there (it is seen from -RZ to the strip's height)
const passing = (t, d, gap = GAP) => { const q = ((t - (P - gap - RZ / V)) % P + P) % P; return V * (q > P / 2 ? q - P : q) - RZ - d; };
// ---- what is touched answers. give: rows make room, the near one first (i = 0, 1, 2 …), 0 to 1. thud: something landed at T: a push of the neighbours in the program's pixels, i rows away
const give = (t, T, i = 0, f = 2.1, z = .84) => spring(t - T - i * .034, f, z), thud = (t, T, i = 0, amp = 2.4) => { const q = t - T - i * .03; return q <= 0 ? 0 : amp / (1 + i * .8) * Math.exp(-11 * q) * Math.sin(27 * q) * 1.5; };
const lemon = (g, H) => { g.fillStyle = LEMON; g.fillRect(0, 0, FW, H); };
// the lemon ground with the round corners of the hero; everything of the picture is drawn inside fn, so what falls out is cut by the same edge
const ground = (g, H, fn) => clip(g, 0, 0, FW, H, PH ? 18 : 28, () => { lemon(g, H); fn(); });
const inZ = (g, x, y, z, fn) => { g.save(); g.translate(x, y); g.scale(z, z); fn(); g.restore(); };
const shade = (g, x, y, w, h, r, c, a, blur, dy, z = Z) => { g.save(); if (a > .01) { g.shadowColor = `rgba(${c},${a})`; g.shadowBlur = blur * z; g.shadowOffsetY = dy * z; } rr(g, x, y, w, h, r, "#1e1f22"); g.restore(); };
// ---- a text of the interface that changes: figures turn by digits, an ordinal turns its digit and its two letters, words change one after the other, never over each other
const ORD = /^(\d+)(st|nd|rd|th)(.*)$/;
function fig(g, l, t, x, y, size, c, o = {}) {
  const L = Array.isArray(l) ? l : [[l]], col = typeof c === "function" ? c : () => c, O = { w: 500, fam: "Inter", track: -.004, d: .32, lag: .03, ...o }; let i = 0; while (i + 1 < L.length && t >= L[i + 1][0]) i++; const now = i ? L[i][1] : L[0][0], was = i ? (i > 1 ? L[i - 1][1] : L[0][0]) : now, T = i ? L[i][0] : -9, q = t - T, put = (s, py, a = 1) => { if (!s || a < .02) return; g.save(); g.globalAlpha *= a; odo(g, [[s]], 0, x, py, size, col(s), O); g.restore(); };
  if (was === now || q > .62) return put(now, y); const A = was.match(ORD), B = now.match(ORD), cut = s => { const m = s.match(/^(\D*)([\d.,:]+)(.*)$/); return m ? m[1] + "#" + m[3] : ""; }, h = size * 1.05;
  if (A && B && A[3] === B[3]) { const k = smooth(q / O.d), tail = B[3], wt = wide(g, tail, size, O.w, O.fam, O.track), wa = wide(g, A[2], size, O.w, O.fam, O.track), wb = wide(g, B[2], size, O.w, O.fam, O.track), r = O.al === "right" ? x : x + wide(g, A[1], size, O.w, O.fam, O.track) + lerp(wa, wb, k) + wt, up = +B[1] >= +A[1] ? 1 : -1; txt(g, tail, r, y, size, col(now), { ...O, al: "right" }); const mx = r - wt - lerp(wa, wb, k); g.save(); g.beginPath(); g.rect(mx - 3 * size, y - size * .86, 5 * size, size * 1.06); g.clip(); for (const [s, d] of [[A[2], -up * h * k], [B[2], up * h * (1 - k)]]) txt(g, s, mx, y + d, size, col(now), { ...O, al: "left", a: 1 - .9 * Math.abs(d) / h }); g.restore(); return odo(g, [[A[1]], [T, B[1]]], t, mx, y, size, col(now), { ...O, al: "right" }); }
  if (cut(was) && cut(was) === cut(now)) return odo(g, [[was], [T, now]], t, x, y, size, col(now), O);
  const a = into(q, 0, .1), b = out(q, .1, .29); g.save(); g.beginPath(); g.rect(O.al === "right" ? x - 420 : O.al === "center" ? x - 212 : x - 4, y - size * .92, 424, size * 1.2); g.clip(); if (a < 1) put(was, y - h * a, 1 - a); if (b > 0) put(now, y + h * (1 - b), b); g.restore();
}
// a string that follows a value, as a list for fig: looked at every dt seconds from a to b
const follow = (fn, a, b, dt = .45) => { const l = [[fn(a)]]; let was = l[0][0]; for (let T = a + dt; T < b + dt; T += dt) { const s = fn(Math.min(T, b)); if (s !== was) l.push([T, was = s]); } return l; };
// what the row says at every handover: the picture above leaves with it, the picture of this name begins with it. Spread it into traveller: { t, ...HANDS.watch }
const HANDS = { queue: { f: .22, sub: part(.22), says: "↓ 31.2 MB/s", sg: [[0, DOWN, LEMON]] }, watch: { f: .69, sub: part(.69), says: "↓ 31.2 MB/s", sg: [[0, DOWN, LEMON]] }, looks: { f: 1, sub: `downloaded · ${SIZE} GB`, says: "↑ 4.2 MB/s", sg: [[0, UPL, LEMON]] } };
// ---- one row, w wide in the program's pixels. Tablo's own; on a phone the bar stands under the speed
const BW = PH ? 84 : 100;
function line(g, w, o) {
  const t = o.t, a = o.dim || 0; rr(g, 0, 0, w, RH, o.round || 0, o.bg || C.card);
  if (o.mark > 0) { const m = o.mark; g.beginPath(); g.roundRect(0, 26 - 14 * m, 3, 28 * m, 1.5); g.fillStyle = C.acc; g.fill(); }
  say(g, o.n, TX, 22, 13.5, mix(C.text, C.t2, a), { w: 600 }); if (o.subs || o.sub) fig(g, o.subs || o.sub, t, TX, 40.6, 12, C.t2, { w: 400 });
  const bx = PH ? w - 12 - BW : w - 12 - 92 - 13 - BW, by = PH ? 37 : 26, ry = PH ? 22.4 : 30.4; if (o.f !== undefined) meterBar(g, bx, by, BW, o.f, o.fc || C.fill, 6, o.tr || C.track);
  if (o.says) fig(g, o.says, t, w - 12, ry, 12.6, s => /[↓↑]/.test(s) ? mix(C.text, C.t2, a) : C.t2, { al: "right" }); if (o.sg) sign(g, o.sg, t);
}
// the traveller: always at the same place across, always the same size; up: how far it is lifted off the list; bed: [y, h] of the list it lies in.
// In a hand: dx (units), tilt (radians) and pivot [x, y] (units, where it hangs), squash (0…1: flat for a moment when it lands), dark: the shadow falls on a list
function traveller(g, y, up, o) {
  const s = 1 + .012 * up, air = up > .012, body = () => { g.translate(-RW / 2, -RH / 2); if (air) shade(g, 0, 0, RW, RH, 13, o.dark ? "0,0,0" : "40,43,0", .5 * up, 15, 6); line(g, RW, { mark: 1, fc: LEMON, bg: mix(C.hov, C.up, up), round: air ? 13 : 0, n: NAME, ...o }); if (o.over) o.over(g); if (air) rr(g, .5, .5, RW - 1, RH - 1, 12.5, null, { line: `rgba(255,255,255,${.13 * up})`, lw: 1 }); else if (o.rule) rule(g, RH); };
  const q = o.squash || 0, [px, py] = o.pivot || [LX + LW / 2, y + RZ / 2], go = () => { g.save(); g.translate(px + (o.dx || 0), py); g.rotate(o.tilt || 0); g.scale(s * (1 + .006 * q), s * (1 - .06 * q)); g.translate(LX + LW / 2 - px, y + RZ / 2 - py); g.scale(Z, Z); body(); g.restore(); }; if (air || !o.bed) go(); else clip(g, LX, o.bed[0], LW, o.bed[1], 15 * Z, go);
}
// the list as a card of its own on the lemon; fn draws in the program's pixels
function list(g, y, h, fn) { inZ(g, LX, y, Z, () => { shade(g, 0, 0, RW, h, 15, "40,43,0", .42, 12, 5); clip(g, 0, 0, RW, h, 15, () => { g.fillStyle = C.list; g.fillRect(0, 0, RW, h); fn(); }); rr(g, .5, .5, RW - 1, h - 1, 14.5, null, { line: C.line, lw: 1 }); }); }
const rule = (g, y, w = RW) => { g.fillStyle = C.line; g.fillRect(0, y - .5, w, 1); };
const at = (g, y, fn) => { g.save(); g.translate(0, y); fn(); g.restore(); };
// ---- the link and the row are one thing: k = 0 the link in its field, k = 1 the row. b: its box in the program's pixels, 0,0 is its corner
const HEAD = PH ? "magnet:?xt=…&dn=" : "magnet:?xt=urn:btih:9f3c61d07ab8…&dn=", [W1, W2_] = NAME.split(" ");
function linkRow(g, t, k, w, h, o = {}) {
  const q = clamp(k), S = 13.5, x0 = 17, hw = wd(g, HEAD, S), n1 = wd(g, W1, S, 600), plus = wd(g, "+", S, 600), gap = wd(g, " ", S, 600) + .6, nx = lerp(x0 + hw, TX, k), ny = lerp(h / 2 + 4.8, 22, q), show = o.show ?? 1;
  clip(g, 0, 0, Math.max(0, w * show), h, 0, () => {
    if (q < .93) clip(g, x0 - 2, 0, Math.max(0, Math.min(nx - x0 + 1.5, (hw + 2) * (1 - smooth(q * 1.4)) + 1)), h, 0, () => say(g, HEAD, lerp(x0, x0 - 16, q), ny, S, C.t2));
    say(g, W1, nx, ny, S, C.text, { w: 600 }); const pk = 1 - smooth(q * 1.5); if (pk > .01) turned(g, nx + n1 + plus / 2, ny - 4.8, Math.PI / 2 * (1 - pk), pk, pk, () => say(g, "+", -plus / 2, 4.8, S, C.acc, { w: 600 })); say(g, W2_, nx + n1 + lerp(plus, gap, smooth(q * 1.2)), ny, S, C.text, { w: 600 });
  });
}
// where the unit stands behind a figure that rolls to another one: it makes room before a longer one comes, and closes up after a shorter one has come
const behind = (g, l, t, s) => { const w = v => wide(g, v, s, 600, "InterDisplay", -.012); let k = w(l[0][0]), was = k; for (let i = 1; i < l.length; i++) { const n = w(l[i][1]), T = l[i][0] + (n > was ? -.08 : .16); k += (n - was) * io(t, T, T + .3); was = n; } return k; };
// ---- keys of the keyboard, in units of the program's pixels, x is the middle
function key(g, x, y, w, s, p, o = {}) { const dy = 3.5 * p, ink = mix(C.text, C.ink, p); rr(g, x - w / 2, y - 17, w, 40, 10, mix("#141517", "#8e970f", p)); rr(g, x - w / 2, y - 21 + dy, w, 40, 10, mix("#484951", LEMON, p)); if (o.draw) o.draw(y + dy, ink); else say(g, s, x, y + 4.4 + dy, 15.5, ink, { al: "center", w: 600 }); }
