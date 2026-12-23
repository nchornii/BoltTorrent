import sys; from make import *
f, a, b, n, out = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
with Site(film_file(f)) as s, Eye("edge", 400, 400) as e:
    e.page.goto(f"{s.url}/page.html"); e.page.evaluate("ready()"); W, H = e.page.evaluate("[FILM.w, FILM.h]"); C = 9; im = Image.new("RGB", (C * 214, -(-n // C) * 198), "#777"); d = ImageDraw.Draw(im)
    for i in range(n):
        t = a + (b - a) * i / (n - 1); u = e.page.evaluate("t => { const c = document.createElement('canvas'); c.width = FILM.w; c.height = FILM.h; FILM.draw(c.getContext('2d'), t, t); return c.toDataURL(); }", t); p = Image.open(io.BytesIO(base64.b64decode(u.split(",")[1]))).convert("RGB").resize((210, 194), Image.LANCZOS); x, y = i % C * 214, i // C * 198; im.paste(p, (x, y)); d.text((x + 4, y + 2), f"{t:.2f}", fill="#fff")
    im.save(TOP / "look" / out)
