// SHA-256 fed bit by bit, so that a large file never has to stand in memory whole and the page can say how far it is.
// The browser's own crypto.subtle takes everything at once and works on https only; this one works on a saved copy too.
const K = new Uint32Array(64), H0 = new Uint32Array(8);
{
  const frac = (x: number) => ((x - Math.floor(x)) * 4294967296) | 0; let n = 0;
  for (let c = 2; n < 64; c++) { let prime = true; for (let d = 2; d * d <= c; d++) if (c % d === 0) { prime = false; break; } if (!prime) continue; if (n < 8) H0[n] = frac(Math.sqrt(c)); K[n++] = frac(Math.cbrt(c)); }
}
export class Sha256 {
  private h = Int32Array.from(H0); private w = new Int32Array(64); private rest = new Uint8Array(64); private have = 0; private size = 0;
  private block(d: Uint8Array, at: number) {
    const { h, w } = this;
    for (let i = 0; i < 16; i++, at += 4) w[i] = (d[at] << 24) | (d[at + 1] << 16) | (d[at + 2] << 8) | d[at + 3];
    for (let i = 16; i < 64; i++) {
      const x = w[i - 15], y = w[i - 2];
      w[i] = (w[i - 16] + w[i - 7] + (((x >>> 7) | (x << 25)) ^ ((x >>> 18) | (x << 14)) ^ (x >>> 3)) + (((y >>> 17) | (y << 15)) ^ ((y >>> 19) | (y << 13)) ^ (y >>> 10))) | 0;
    }
    let a = h[0], b = h[1], c = h[2], e = h[4], f = h[5], g = h[6], q = h[3], p = h[7];
    for (let i = 0; i < 64; i++) {
      const t = (p + (((e >>> 6) | (e << 26)) ^ ((e >>> 11) | (e << 21)) ^ ((e >>> 25) | (e << 7))) + ((e & f) ^ (~e & g)) + K[i] + w[i]) | 0;
      const s = ((((a >>> 2) | (a << 30)) ^ ((a >>> 13) | (a << 19)) ^ ((a >>> 22) | (a << 10))) + ((a & b) ^ (a & c) ^ (b & c))) | 0;
      p = g; g = f; f = e; e = (q + t) | 0; q = c; c = b; b = a; a = (t + s) | 0;
    }
    h[0] += a; h[1] += b; h[2] += c; h[3] += q; h[4] += e; h[5] += f; h[6] += g; h[7] += p;
  }
  add(d: Uint8Array) {
    this.size += d.length; let at = 0;
    if (this.have) { const n = Math.min(64 - this.have, d.length); this.rest.set(d.subarray(0, n), this.have); this.have += n; at = n; if (this.have < 64) return this; this.block(this.rest, 0); this.have = 0; }
    for (; at + 64 <= d.length; at += 64) this.block(d, at);
    if (at < d.length) { this.rest.set(d.subarray(at)); this.have = d.length - at; }
    return this;
  }
  hex() {
    const bits = this.size * 8, pad = new Uint8Array((this.have < 56 ? 64 : 128) - this.have), v = new DataView(pad.buffer);
    pad[0] = 0x80; v.setUint32(pad.length - 8, Math.floor(bits / 4294967296)); v.setUint32(pad.length - 4, bits >>> 0); this.add(pad);
    return [...this.h].map((x) => (x >>> 0).toString(16).padStart(8, '0')).join('');
  }
}
