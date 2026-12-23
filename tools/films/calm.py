"""For people who asked for no motion: CSS stands still at the calm moment, but an <animate> (a shape that changes its outline) runs on regardless.
So each of those gets a twin that stands still in the shape of that moment; only one of the two is seen.  py -3.12 tools/films/calm.py FILE …"""
import re, sys
from pathlib import Path
NUM = r"-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?"
def between(ks, vs, q):
    """The outline at the moment q: as SMIL has it, on the straight way between two keys."""
    i = max(j for j, k in enumerate(ks) if k <= q + 1e-6); j = min(i + 1, len(vs) - 1); a, b = vs[i], vs[j]; na, nb = re.findall(NUM, a), re.findall(NUM, b)
    if a == b or ks[j] <= ks[i] or len(na) != len(nb) or re.sub(NUM, "#", a) != re.sub(NUM, "#", b): return a
    k = (q - ks[i]) / (ks[j] - ks[i]); it = iter(zip(na, nb)); return re.sub(NUM, lambda _: (lambda u: f"{float(u[0]) + (float(u[1]) - float(u[0])) * k:.2f}".rstrip("0").rstrip("."))(next(it)), a)
def pointers(x):
    """From where to where the pointer stands in the file: it is hidden then, so it needs no twin."""
    out = []
    for m in re.finditer(r'<g class="[^"]*\bptr\b[^"]*"', x):
        deep = 0
        for t in re.finditer(r"<g\b|</g>", x[m.start():]):
            deep += 1 if t[0] == "<g" else -1
            if not deep: out.append((m.start(), m.start() + t.end())); break
    return out
def still(x):
    m = re.search(r"animation-delay:-([\d.]+)s!important", x); d = re.search(r"animation-duration:([\d.]+)s", x)
    if not m or not d or ".zs{" in x: return x
    q = float(m[1]) / float(d[1]) % 1; hid = pointers(x)
    def one(p):
        at, ks, vs = p[1], [float(k) for k in p[2].split(";")], p[3].split(";"); v = between(ks, vs, q)
        if any(a <= p.start() < b for a, b in hid): return p[0]
        cls = lambda a, c: re.sub(r'class="', f'class="{c} ', a, count=1) if 'class="' in a else f'{a} class="{c}"'
        return f'<path{cls(re.sub(chr(100) + r"=" + chr(34) + "[^" + chr(34) + "]*" + chr(34), lambda _: "d=" + chr(34) + v + chr(34), at, count=1), "zs")}/>' + p[0].replace(at, cls(at, "zl"), 1)
    y, n = re.subn(r'<path( [^>]*?)><animate attributeName="d"[^>]*? keyTimes="([^"]*)" values="([^"]*)"/></path>', one, x)
    return y.replace("</style>", ".zs{display:none}@media(prefers-reduced-motion:reduce){.zs{display:inline}.zl{display:none}}</style>", 1) if n else x
def fix(f, at=None):   # at: another still moment, in seconds of the picture
    f = Path(f); x = f.read_text("utf-8"); y = still(re.sub(r"animation-delay:-[\d.]+s!important", f"animation-delay:-{at:g}s!important", x) if at else x); 
    if y != x: f.write_text(y, "utf-8", newline="\n")
if __name__ == "__main__": [fix(f) for f in sys.argv[1:]]
