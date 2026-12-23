// fold
"use strict";
// Can others reach you? On one side what Settings, Network says, on the other the router: a wall between this computer and the internet. Beats (a round of 11 s):
//  0.2 the first one comes to the wall and is thrown back; 1.0 the second, 1.9 the third: "Nobody so far"
//  2.90 Ask the router is pressed · 2.94 the button runs over to the wall as a question and is taken in by it: "Asking the router…"
//  3.90 the move of this film: a piece of the wall slides aside, port 6881 is a door with light in it, and the router says what it did
//  4.35 the first one goes through the door and becomes the figure: 1 since the start; 5.4, 6.1, 6.75 … more
//  9.60 the door closes again, all is as before · 10.4 still
{
  const D = 11, ASK = 2.9, GOQ = 2.94, TAKE = 3.5, DOOR = 3.9, SHUT = 9.7, INN = [4.35, 5.4, 6.1, 6.75, 7.35, 7.9], HK = .5, KNOCK = [-.15, .75, 1.65], PORT = "6881";
  const SW = PHONE ? 300 : 442, SH_ = PHONE ? 250 : 214, WX = PHONE ? 0 : 478, WT = PHONE ? 34 : 48, WY = PHONE ? SH_ + 18 : 0, H = PHONE ? WY + WT + 92 : SH_, DH = PHONE ? 66 : 50, DC = PHONE ? 150 : 112, R1 = PHONE ? 156 : 126;
  const WHO = ["198.51.100.24", "203.0.113.61", "192.0.2.118"], WHO2 = ["203.0.113.7", "198.51.100.80", "192.0.2.33", "203.0.113.140", "198.51.100.9", "192.0.2.201"];
  // the way of one who comes, along the axis through the wall: 0 the wall's outer edge, + is outside
  const FARO = PHONE ? 110 : 175, chip = (g, s, x, y, c, ink, a = 1) => { const w = wd(g, s, 12) + 32; g.save(); g.globalAlpha *= a; lifted(g, x - w / 2, y - 13, w, 26, 9, c, .5, { b: 10, dy: 3 }); if (c !== C.acc) rr(g, x - w / 2 + .5, y - 12.5, w - 1, 25, 8.5, null, { line: C.line2, lw: 1 }); icon(g, "user", x - w / 2 + 14, y, 13, ink, { lw: 2.1 }); say(g, s, x - w / 2 + 25, y + 4.4, 12, ink); g.restore(); return w; };
  const TXT = PHONE ? ["Nobody so far. Downloads work without it,", "but fewer peers can take from you.", "BoltTorrent can ask the router to open", "the port."] : ["Nobody so far. Downloads work without it, but fewer peers", "can take from you. BoltTorrent can ask the router to open the port."];
  const N = [["1"], ...INN.slice(1).map((T, i) => [T + .68, String(i + 2)])];
  inner({ title: "Settings, Network: Incoming connections, nobody so far. Those who come are thrown back by the router, a wall. Ask the router is pressed, the router opens port 6881, and the first one comes in, then more", dur: D, from: .1, calm: 7.4, h: H, draw(g, t, w) {
    const door = spring(t - DOOR, 2.1, .84) * (1 - io(t, SHUT, SHUT + .3)), ask = io(t, GOQ, GOQ + .16) * (1 - io(t, SHUT + .1, SHUT + .4)), ok = io(t, INN[0] + .66, INN[0] + .86) * (1 - io(t, SHUT + .1, SHUT + .4)), warn = (1 - io(t, INN[0] + .42, INN[0] + .64)) + io(t, SHUT + .3, SHUT + .55), p = tap(t, ASK), hv = hover(t, ASK) * (1 - io(t, GOQ, GOQ + .1));
    // what Settings say
    rr(g, 0, 0, SW, SH_, 14, C.card); rr(g, .5, .5, SW - 1, SH_ - 1, 13.5, null, { line: C.line, lw: 1 });
    const got = INN.reduce((a, T) => a + (t > T + .68 ? Math.exp(-7 * (t - T - .68)) : 0), 0); if (got > .02) { g.save(); g.globalAlpha *= clamp(got) * (NIGHT ? .16 : .07); clip(g, 0, 0, SW, R1, 14, () => { g.fillStyle = C.acc; g.fillRect(0, 0, SW, R1); }); g.restore(); }
    say(g, "Incoming connections", 18, 29, 14.2, C.text, { w: 600 });
    if (warn > .01) { const L = 38; g.save(); g.globalAlpha *= warn; g.translate(0, -8 * (1 - warn)); icon(g, "triangle-alert", 26, 49, 16, C.amber, { lw: 2 }); TXT.forEach((s, i) => say(g, s, L, 53.4 + i * 17, 12.5, C.amber, { w: 500 })); g.restore(); }
    if (ok > .01) { g.save(); g.globalAlpha *= ok; const wn = odo(g, N, t, 18, 82, 34, C.text, { d: .3, fam: "InterDisplay" }); say(g, "since the start", 26 + wn, 82, 13.4, C.t2); g.restore(); }
    // the button and the question it sends
    const BX = 38, BY = PHONE ? 114 : 82, BW_ = 122, q = io(t, GOQ, TAKE), bA = [BX, BY, BW_, 30, 8], bB = PHONE ? [DC - 5, WY + 2, 10, 10, 5] : [WX + 3, DC - 5, 10, 10, 5], Q = i => i === 0 || i === 1 ? io(t, GOQ + (i === (PHONE ? 1 : 0) ? .1 : 0), TAKE) : io(t, GOQ, GOQ + .24), b = bA.map((v, i) => lerp(v, bB[i], Q(i))), back = io(t, SHUT + .3, SHUT + .6);
    if (t < TAKE || back > 0) { const m = t < TAKE; g.save(); if (!m) g.globalAlpha *= back; const [x, y, bw, bh, r] = m ? b : bA; turned(g, x + bw / 2, y + bh / 2, 0, 1 - .05 * p, 1 - .05 * p, () => { rr(g, -bw / 2, -bh / 2, bw, bh, r, m ? mix(mix(C.ghost, C.acc, Math.max(hv, io(t, GOQ - .04, GOQ + .04))), NIGHT ? "#a3ae0c" : "#000000", .25 * p * (NIGHT ? 1 : .4)) : C.ghost); const a = m ? 1 - io(t, GOQ, GOQ + .1) : 1; if (a > .02) say(g, "Ask the router", 0, 4.6, 13, m ? mix(C.text, C.onacc, hv) : C.text, { w: 600, al: "center", a }); }); g.restore(); }
    g.fillStyle = C.line; g.fillRect(0, R1, SW, 1);
    // the switch of the same thing; under it what the router did
    say(g, PHONE ? "Open the port on the router" : "Open the port on the router (UPnP)", 18, R1 + 29, PHONE ? 13.6 : 14.2, C.text, { w: 600 }); knob(g, SW - 37, R1 + (PHONE ? 24 : 27), io(t, GOQ, GOQ + .18) * (1 - io(t, SHUT + .05, SHUT + .25)));
    { const y = R1 + 49, W_ = (l, a) => { if (a > .02) l.forEach((s, i) => say(g, s, 18, y + 17 * i + 7 * (1 - a), 12.5, C.t2, { w: 500, a })); }, out1 = io(t, GOQ + .1, GOQ + .24), a1 = io(t, GOQ + .26, GOQ + .44) * (1 - io(t, DOOR, DOOR + .1)), a2 = io(t, DOOR + .1, DOOR + .32) * (1 - io(t, SHUT + .05, SHUT + .2)); W_(["Asks your router to open the port,", "so more peers can connect to you."], clamp(1 - out1 + io(t, SHUT + .22, SHUT + .5))); W_(["Asking the router…"], a1); W_([`It forwards port ${PORT} to this computer.`, PHONE ? "Your address: 203.0.113.50." : "Your address on the internet: 203.0.113.50."], a2); }
    // the wall, along it v, across it u
    g.save(); if (PHONE) { g.translate(0, WY); } else g.translate(WX, 0);
    const wall = (u, v, uw, vh, r, c, o) => PHONE ? rr(g, v, u, vh, uw, r, c, o) : rr(g, u, v, uw, vh, r, c, o), LEN = PHONE ? 300 : SH_, hit = KNOCK.reduce((a, T) => { const z = t - T - HK; return a + (z > 0 ? 3.4 * Math.exp(-13 * z) * Math.sin(30 * z) : 0); }, 0), WC = NIGHT ? "#33343a" : "#cfccc3", D0 = DC - DH / 2, slide = DH * clamp(door);
    g.save(); PHONE ? g.translate(0, -hit) : g.translate(-hit, 0);
    if (door > .01) { wall(.5, D0 - 3, WT - 1, DH + 6, 3, LEMON); }                                      // the light in the door
    wall(0, 0, WT, D0, 6, WC); wall(0, D0 + DH, WT, LEN - D0 - DH, 6, WC); clip(g, PHONE ? D0 - slide * 0 : 0, PHONE ? 0 : D0, PHONE ? DH : WT, PHONE ? WT : DH, 0, () => wall(0, D0 - slide - 1, WT, DH + 2, 0, mix(WC, NIGHT ? "#3e3f46" : "#c4c1b7", .7)));
    // the port's number: on the closed piece, then beside the open door
    const c2 = PHONE ? [DC, WT / 2 + 4.6] : [WT / 2, DC + 4.4]; if (door < .5) nums(g, PORT, c2[0] - (PHONE ? slide : 0), c2[1] - (PHONE ? 0 : slide), 13.4, C.t2, { w: 600, al: "center", a: 1 - 2 * door }); if (PHONE) icon(g, "router", 24, WT / 2, 17, C.t2, { lw: 1.9 }); else icon(g, "router", WT / 2, 26, 22, C.t2, { lw: 1.9 }); if (door > .5) nums(g, PORT, PHONE ? D0 + DH + 26 : WT / 2, PHONE ? WT / 2 + 4.6 : D0 + DH + 20, 13.4, C.text, { w: 600, al: "center", a: 2 * door - 1 });
    g.restore();
    // who comes. Before the door is open they are thrown back
    const put = (s, u, off, c, ink, a) => PHONE ? chip(g, s, DC + off, WT + u, c, ink, a) : chip(g, s, WT + u, DC + off, c, ink, a), half = PHONE ? 13 : 60;
    KNOCK.forEach((T, i) => { const z = t - T; if (z < 0 || z > 1.75) return; const inn = clamp(z / HK), bk = clamp((z - HK - .03) / 1.15), near = half + 3, u = z < HK + .03 ? lerp(near + FARO, near, Math.pow(inn, 1.5)) : near + (FARO + 30) * (1 - Math.pow(1 - bk, 1.7)), off = [0, PHONE ? -70 : -34, PHONE ? 66 : 38][i] * (z < HK + .03 ? inn : 1) ; put(WHO[i], u, z < HK + .03 ? off * .5 : off * .5 + off * .5 * bk, C.up, C.text, z < HK + .03 ? clamp(inn * 5) : 1 - io(bk, .5, .95)); });
    g.restore();
    // and then they come in: through the door, to the figure
    INN.forEach((T, i) => { const z = seg(t, T, T + .74); if (z <= 0 || z >= 1) return; const A = PHONE ? [DC, WY + WT + 90] : [WX + WT + FARO + 20, DC], B = PHONE ? [DC, WY + WT / 2] : [WX + WT / 2, DC], G = [38, 70], k1 = clamp(z / .5), k2 = clamp((z - .5) / .5), e = eo(k2), x = z < .5 ? lerp(A[0], B[0], k1) : lerp(B[0], G[0], smooth(k2 * .5 + e * .5)), y = z < .5 ? lerp(A[1], B[1], k1) : lerp(B[1], G[1], smooth(k2)), s = 1 - .82 * io(k2, .3, .95); turned(g, x, y, 0, s, s, () => chip(g, WHO2[i], 0, 0, z > .46 ? C.acc : C.up, z > .46 ? C.onacc : C.text, clamp(z * 10) * (1 - io(z, .84, .97)))); });
    ptr(g, t, [[0, SW * .62, H + 34], [ASK - .35, BX + 98, BY + 19, .85, -.14], [4, SW * .7, H + 40, .85, .12]], { s: PS, press: [ASK], show: t => t > 1.6 && t < 4.05 });
  } });
}
