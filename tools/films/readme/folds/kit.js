// The folds of the final page: what the rows between the story pictures and the films inside them share. folds/build.py pastes this in
// front of every film; PHONE and PASS are set there.
// Everything is drawn in the program's own pixels, on no ground: the page is the window.
"use strict";
const U = PHONE ? 300 : 680, UR = PHONE ? 279 : 660, Zp = PHONE ? 2.4 : 1440 / 680;   // the column, a row of it (the triangle stands in front), units of the frame in one pixel of the program
const PX = PHONE ? .865 : 680 / 830;                                                    // one pixel of the page
const HAIR = DARK ? "#2f353d" : "#dfe4e9";                                              // the line under GitHub's headings
const NIGHT = DARK, P = 12;                                                             // the round of the page
// a film of the column: o.h in the program's pixels, o.row: as wide as a row, o.u: any other width
const film2 = o => { const u = o.u || (o.row ? UR : U); film({ title: o.title, w: +(u * Zp).toFixed(2), h: +(o.h * Zp).toFixed(2), dur: o.dur, calm: o.calm, from: o.from, draw(g, t) { g.save(); g.scale(Zp, Zp); o.draw(g, t, u); g.restore(); } }); };
// a card of the program: a tile, a list, a dialog
const card = (g, x, y, w, h, r = 15, c = C.card, line = C.line) => { rr(g, x, y, w, h, r, c); rr(g, x + .5, y + .5, w - 1, h - 1, r - .5, null, { line, lw: 1 }); };
const hair = (g, x, y, w, c = HAIR) => { g.fillStyle = c; g.fillRect(x, y, w, PX); };
// ---- taken from f/kit.js: give and thud (what is touched answers), fig (figures turn digit by digit, words change one after the other), follow, key
const give = (t, T, i = 0, f = 2.1, z = .84) => spring(t - T - i * .034, f, z), thud = (t, T, i = 0, amp = 2.4) => { const q = t - T - i * .03; return q <= 0 ? 0 : amp / (1 + i * .8) * Math.exp(-11 * q) * Math.sin(27 * q) * 1.5; };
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
function key(g, x, y, w, s, p, o = {}) { const dy = 3.5 * p, [cap, foot] = NIGHT ? ["#484951", "#141517"] : ["#ffffff", "#b9b6ad"], ink = mix(C.text, "#151600", p); rr(g, x - w / 2, y - 17, w, 40, 10, mix(foot, "#8e970f", p)); rr(g, x - w / 2, y - 21 + dy, w, 40, 10, mix(cap, LEMON, p)); if (!NIGHT && p < 1) rr(g, x - w / 2 + .5, y - 20.5 + dy, w - 1, 39, 9.5, null, { line: "#c9c6bd", lw: 1 }); if (o.draw) o.draw(y + dy, ink); else say(g, s, x, y + 4.4 + dy, 15.5, ink, { al: "center", w: 600 }); }
const val = (g, l, t, x, y, size, c, o) => fig(g, l, t, x, y, size, c, o);
// ---- a row of the list as a piece of the page: a line, and under it what stands in a row. The 16 px between two folds are the rest of its height ----
const RHh = PHONE ? 54 : 60 * PX, RC = RHh / 2 + 3.6 * PX;                                  // its height, and the middle of what is in it: a little under the middle of the picture, <sup> lifts it by as much
const RV = PHONE ? 0 : 118, RB = PHONE ? 54 : 150, RBX = PHONE ? UR - RB : UR - RV - 62 - RB;    // the value's column, the bar and where it begins
function prow(g, t, o) {
  const ps = passed(t), lit = glow(ps - .03), push = 3 * PX * pluck(ps - .04); litNow = lit; if (!o.noline) string(g, ps); const y = RC, tx = o.sign || o.draw ? 33 : 1, ny = y - 4, sy = y + 14.6;
  if (o.sign) { sign(g, o.sign, t, 10, y + push, 18); if (lit > .01) { const l = o.sign.filter(s => t >= s[0]).pop() || o.sign[0]; g.save(); g.globalAlpha *= lit; NIGHT || l[1].startsWith("fill") ? icon(g, l[1], 10, y + push, 18, NIGHT ? LEMON : C.acc) : icon(g, l[1], 10, y + push, 18, C.acc); g.restore(); } } if (o.draw) o.draw(g, y);
  say(g, PHONE && o.nS || o.n, tx, ny, 13.5, o.nc || C.text, { w: 600 }); const sub = PHONE ? o.subS || o.sub : o.sub; val(g, sub, t, tx, sy, 12, C.t2, { w: 400, track: -.006 });
  const by = PHONE ? sy - 4 : y; if (o.f !== undefined) meterBar(g, RBX, by, RB, o.f, o.fc || C.fill, PHONE ? 5 : 6, o.tr || C.track);
  if (o.pc && !PHONE) val(g, o.pc, t, UR - RV, y + 4.4, 12.6, C.t2, { al: "right" });
  if (o.right) typeof o.right === "function" ? o.right(g, UR, PHONE ? ny : y + 4.4) : val(g, o.right, t, UR, PHONE ? ny : y + 4.4, 12.6, o.rc || (s => /[↓↑]/.test(s) ? C.text : C.t2), { al: "right" });
}
// a bar that can be emptied: its filling leaves to the right (off 0..1), and the next one starts behind it
const flowBar = (g, x, y, w, f, off, c, h = 6, tr = C.track) => { rr(g, x, y - h / 2, w, h, h / 2, tr); clip(g, x, y - h / 2, w, h, h / 2, () => { g.fillStyle = c; if (off <= 0) g.fillRect(x, y - h / 2, w * f, h); else if (off < 1) g.fillRect(x + (w + 2) * off, y - h / 2, w * f, h); }); };
let litNow = 0; const rowBar = (g, f, off = 0, c = C.fill, tr) => { c = mix(c, C.acc, litNow); const y = PHONE ? RC + 10.6 : RC; flowBar(g, RBX, y, RB, f, off, c, PHONE ? 5 : 6, tr); };
// the percent beside a bar in calm steps: a new one every `d` seconds, always at whole twentieths of the way
const steps = (f, a, b, n, fmt) => Array.from({ length: n + 1 }, (_, i) => { const t = lerp(a, b, i / n); return i ? [t, fmt(f(t))] : [fmt(f(a))]; });
const rowFilm = o => film2({ from: 1.2, ...o, row: 1, h: RHh, draw(g, t, w) { o.draw(g, t, w); if (MODE === "card") overRow(g, t); } });
// ---- the films inside an opened row: the same interface at the same scale, a card on the page, with a little air above it ----
const FT = PHONE ? 7 : 10, RW = PHONE ? 13 : 14;                                         // the air; how far from the edge a row's words end
const inner = o => film2({ ...o, h: o.h + FT, draw(g, t, w) { g.translate(0, FT); o.draw(g, t, w); } });
const dark_ = a => `rgba(0,0,0,${a})`, SH = a => dark_((NIGHT ? .6 : .22) * a), VEIL = NIGHT ? .55 : .3, HI = NIGHT ? "#ffffff" : "#6b6b60", LIFT = NIGHT ? C.up : "#ffffff";
const main = (h = 0, p = 0) => mix(mix(C.acc, HI, .28 * h), NIGHT ? "#a3ae0c" : "#000000", .3 * p);         // the main button: under the hand, pressed
const lifted = (g, x, y, w, h, r, c, a = 1, o = {}) => { g.save(); g.shadowColor = SH(a); g.shadowBlur = (o.b || 22) * g.getTransform().a; g.shadowOffsetY = (o.dy || 7) * g.getTransform().a; rr(g, x, y, w, h, r, c); g.restore(); };
const listBox = (g, w, h, fn) => { clip(g, 0, 0, w, h, 15, () => { g.fillStyle = C.list; g.fillRect(0, 0, w, h); fn(); }); rr(g, .5, .5, w - 1, h - 1, 14.5, null, { line: C.line, lw: 1 }); };
const FB = PHONE ? 54 : 150, fbx = w => PHONE ? w - RW - FB : w - RW - 124 - FB, fby = PHONE ? 36.8 : 26;     // the bar in a row of a film
// a row of a film, 52 high: like the program's; on the phone the bar goes under the value
function frow(g, w, t, o) {
  const a = o.dim || 0; if (o.bg !== "") { if (o.round > 0) rr(g, 0, 0, w, RH, o.round, o.bg || C.card); else { g.fillStyle = o.bg || C.card; g.fillRect(0, 0, w, RH); } }
  if (o.mark > 0) { g.save(); g.globalAlpha *= o.mark; g.beginPath(); g.roundRect(0, 12, 3, 28, [0, 3, 3, 0]); g.fillStyle = C.acc; g.fill(); g.restore(); }
  if (o.sg) sign(g, o.sg, t); say(g, o.n, TX, 22, 13.5, mix(C.text, C.t2, a), { w: 600 }); const sub = o.sub; if (typeof sub === "function") sub(g); else if (typeof sub === "string") (DIG.test(sub) ? nums : say)(g, sub, TX, 40.6, 12, C.t2, { w: 400 }); else val(g, sub, t, TX, 40.6, 12, C.t2, { w: 400, track: -.006 });
  if (o.f !== undefined) flowBar(g, fbx(w), fby, FB, o.f, o.off || 0, o.fc || C.fill, PHONE ? 5 : 6, o.tr || C.track);
  const vy = PHONE ? 22 : 30.4; if (typeof o.right === "function") o.right(g, w - RW, vy); else if (o.right) val(g, o.right, t, w - RW, vy, 12.6, o.rc || (s => /[↓↑]/.test(s) ? mix(C.text, C.t2, a) : C.t2), { al: "right" });
}
const rowLine = (g, w, y = RH - .5) => { g.fillStyle = C.line; g.fillRect(0, y, w, 1); };
const REST4 = [{ n: "Arch Linux", sub: "862 MB of 1.3 GB · 22 peers", f: .64, right: "↓ 5.3 MB/s", sg: [[0, DOWN, C.fill]] }, { n: "Tears of Steel", sub: "2.4 of 6.6 GB · 21 peers", f: .37, right: "↓ 1.2 MB/s", sg: [[0, DOWN, C.fill]] }, { n: "Sintel 4K", sub: "sent 3.1 GB · 3 peers", f: .35, tr: C.line2, right: "↑ 639 KB/s", sg: [[0, UPL, C.fill]] }, { n: "Nature sounds", sub: "378 MB of 922 MB", f: .41, fc: C.dim, right: "paused", sg: [[0, "circle-pause", C.t2]] }];
// ---- one card cut into pictures that stand flush: every piece draws the card where it lies on the whole ----
// x, y: the piece's corner on the card; W, H: the whole card. It has an edge and no ground: where two pictures meet at a fraction of a pixel
// (a screen at 125 or 150 %) a browser leaves a hair of the page between them, and on a ground that would be a line
const piece = o => film2({ ...o, u: o.w, draw(g, t) { g.translate(-o.x, -o.y); rr(g, .5, .5, o.W - 1, o.H - 1, 15, null, { line: C.line2, lw: 1 }); o.draw(g, t); } });
// the bolt of the name: its head goes up and comes down on the lightning; [head, bolt] in widths of the head
const strike = (t, T) => { const up = io(t, T, T + .4) - spring(t - T - .5, 2.4, .55), q = Math.max(0, t - T - .58); return [-.16 * clamp(up, -.3, 1), t > T + .58 && t < T + 2.4 ? Math.exp(-7 * q) * Math.sin(q * 24) * .07 : 0]; };
const brandLive = (g, x, y, w, t, T) => { const k = w / 760, [a, b] = strike(t, T); g.save(); g.translate(x, y); g.scale(k, k); g.fillStyle = NIGHT ? "#f2f2f3" : "#141414"; g.fill(BRAND.name); g.restore(); g.save(); g.translate(x + 306.005 * k, y + 11.1 * k); g.scale(86.73 * k, 86.73 * k); g.fillStyle = NIGHT ? LEMON : "#141414"; for (const [p, d] of [["head", a], ["bolt", b]]) { g.save(); g.translate(0, d); g.fill(BRAND[p]); g.restore(); } g.restore(); };
// a switch of Settings
const knob = (g, x, y, on, a = 1) => { rr(g, x - 19, y - 10.5, 38, 21, 10.5, mix(NIGHT ? "#33343a" : "#d3d0c8", C.acc, on)); if (on < 1 && NIGHT) rr(g, x - 18.5, y - 10, 37, 20, 10, null, { line: mix("#4b4c53", C.acc, on), lw: 1 }); rr(g, x - 16 + 17 * on, y - 7.5, 15, 15, 7.5, mix(NIGHT ? "#9fa0a7" : "#ffffff", C.onacc, on)); };
const mark = (g, x, y, s, o = {}) => { rr(g, x - s / 2, y - s / 2, s, s, s * .26, LEMON); g.save(); g.translate(x, y - s * .02); g.scale(s * .57, s * .57); g.translate(0, -.5); g.fillStyle = INK; g.save(); g.translate(0, o.head || 0); g.fill(BRAND.head); g.restore(); g.save(); g.translate(0, o.bolt || 0); g.fill(BRAND.bolt); g.restore(); g.restore(); };
// ---- the torrent of the page falls behind the closed rows: PASS holds the moments of the round at which its upper edge meets a row's upper edge ----
// Every picture on a page starts when it has arrived, so two of them are some tenths of a second apart: a card that ran on from picture to picture would tear.
// What a row can say by itself is that something heavy went by: its line is a string that is plucked, its sign is pushed, both glow and calm down.
const MODE = "string", PASS_ = PASS.map(T => T - RH * 2.8 / 1500);                    // its lower edge comes first
const passed = t => { let q = 1e9; for (const T of PASS_) { const d = ((t - T) % P + P) % P; q = Math.min(q, d > P - .5 ? d - P : d); } return q; };
const pluck = q => q <= 0 || q > .9 ? 0 : (q < .06 ? smooth(q / .06) : Math.exp(-8 * (q - .06)) * Math.cos(TAU * 5.4 * (q - .06))) * (1 - smooth(seg(q, .6, .9)));
const glow = q => q <= 0 || q > 1.4 ? 0 : smooth(q / .06) * (1 - smooth(seg(q, .2, 1.2)));
const LIT = 4 * PX;                                                                     // the line lies this much under the picture's edge, so that it can swing
function string(g, q) { const a = 7.5 * PX * pluck(q), k = glow(q), y = LIT + PX / 2; g.strokeStyle = mix(HAIR, C.acc, k); g.lineWidth = PX * (1 + .6 * k); g.beginPath(); g.moveTo(0, y); g.quadraticCurveTo(UR / 2, y + 2 * a, UR, y); g.stroke(); }
const WHAT = { sub: PHONE ? "0.4 of 1.9 GB" : "0.4 of 1.9 GB · 21 peers", f: .22, v: "↓ 31.2 MB/s", sg: DOWN };
function overRow(g, t) {   // the same dark card at the same place across, at the page's speed; the row's picture is a window it passes behind
  const d = passed(t), S = PHONE ? 340 * .92 / 279 : 805.1 / 660, pu = PHONE ? 340 / 760 : 830 / 1440, z = (PHONE ? 2.3 : 2.8) * pu / S, x = ((PHONE ? 20 : 61.3) * pu - (PHONE ? 340 * .08 : 24.9)) / S, w = (PHONE ? 720 / 2.3 : 1317.4 / 2.8), v = 1500 * pu / S, y = d * v; if (d < -.35 || y > RHh + 4 || y < -RH * z - 4) return;
  const D = SIDES.dark; clip(g, -40, 0, UR + 80, RHh, 0, () => { g.save(); g.translate(x, y); g.scale(z, z); rr(g, 0, 0, w, RH, 13, D.up); rr(g, .5, .5, w - 1, RH - 1, 12.5, null, { line: "rgba(255,255,255,.13)", lw: 1 }); rr(g, 0, 12, 3, 28, 1.5, LEMON); icon(g, WHAT.sg, 23, 26, 18, LEMON); say(g, "Caminandes S01E01", TX, 22, 13.5, D.text, { w: 600 }); nums(g, WHAT.sub, TX, 40.6, 12, D.t2, { w: 400 }); const bw = PHONE ? 84 : 100, bx = PHONE ? w - 12 - bw : w - 12 - 92 - 13 - bw; meterBar(g, bx, PHONE ? 37 : 26, bw, WHAT.f, LEMON, 6, D.track); nums(g, WHAT.v, w - 12, PHONE ? 22.4 : 30.4, 12.6, D.text, { al: "right" }); g.restore(); });
}
// ---- hands and what they do in the films: s of the pointer in the program's pixels; a press is felt at once and is over in 0.2 s
const PS = PHONE ? .92 : 1, hover = (t, T, a = .3) => io(t, T - a, T - a + .16), tap = (t, T) => io(t, T - .07, T) * (1 - io(t, T + .05, T + .2));
const okey = (g, x, y, z, fn) => { g.save(); g.translate(x, y); g.scale(z, z); fn(); g.restore(); };
// a row of the list that lies at slot i (may be a fraction), pushed by dy
const slotRow = (g, w, t, i, dy, o) => { const y = i * RH + dy; if (y > 5 * RH || y < -RH) return; g.save(); g.translate(0, y); frow(g, w, t, o); rowLine(g, w); g.restore(); };
