"""Presses through the Web UI's page as a person would, in a headless Chrome over a made-up server (server.mjs): a mouse, the
keyboard and a finger, in both looks. Needs Playwright for Python.

    py -3.12 -X utf8 tools/webui/press.py [classic|tablo|keys|phone|live|colours]

Each part is a run of its own, so they can go side by side. `live` leaves the page alone with its numbers moving, and
measures how long 3163 torrents take; `colours` measures the contrast of every text in each theme of the program, over the
grounds it is really drawn on (WCAG AA: 4.5:1, large text 3:1).
"""
import subprocess, sys
from pathlib import Path
from playwright.sync_api import sync_playwright, expect
PART = (sys.argv[1:] or ["all"])[0]; PORT = 18100 + ["all", "classic", "tablo", "keys", "phone", "live", "colours"].index(PART); bad = []; pages = 0
CONTRAST = r"""() => {
  const cv = document.createElement('canvas'); cv.width = cv.height = 1; const x = cv.getContext('2d', { willReadFrequently: true });
  const rgba = (c) => { x.clearRect(0, 0, 1, 1); x.fillStyle = c; x.fillRect(0, 0, 1, 1); const d = x.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
  const over = (a, b) => [0, 1, 2].map((i) => a[i] * a[3] + b[i] * (1 - a[3])).concat(1);
  const lum = (c) => { const f = c.slice(0, 3).map((v) => { v /= 255; return v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; }); return .2126 * f[0] + .7152 * f[1] + .0722 * f[2]; };
  const ratio = (a, b) => { const [p, q] = [lum(a), lum(b)].sort((m, n) => n - m); return (p + .05) / (q + .05); };
  const out = {}; const top = document.querySelector('dialog[open]') || document.body;
  const w = document.createTreeWalker(top, NodeFilter.SHOW_TEXT);
  for (let n = w.nextNode(); n; n = w.nextNode()) {
    const e = n.parentElement, t = n.data.trim(); if (!t || !e.checkVisibility() || e.closest('option, script, noscript, :disabled, [inert]')) continue;
    const r = e.getBoundingClientRect(); if (r.bottom < 0 || r.top > innerHeight || !r.width) continue;
    const chain = []; let fade = 1; for (let a = e; a; a = a.parentElement) { const s = getComputedStyle(a); chain.push(rgba(s.backgroundColor)); fade *= +s.opacity; if (a.tagName === 'DIALOG' || a.classList.contains('pop')) break; }
    let g = [128, 128, 128, 1]; for (const c of chain.reverse()) g = over(c, g);
    const s = getComputedStyle(e), c = rgba(s.color); c[3] *= fade; const k = ratio(over(c, g), g), px = parseFloat(s.fontSize), big = px >= 24 || (px >= 18.66 && +s.fontWeight >= 700);
    if (k < (big ? 3 : 4.5)) { const key = (e.closest('[class]') || e).className + '|' + e.tagName; if (!out[key] || out[key][0] > k) out[key] = [Math.round(k * 100) / 100, t.slice(0, 30)]; }
  }
  return out; }"""
server = subprocess.Popen(["node", str(Path(__file__).with_name("server.mjs")), str(PORT)], stdout=subprocess.PIPE); server.stdout.readline()
expect.set_options(timeout=3000)
def step(part, name, f):
    if PART not in ("all", part): return
    try: f(); print("ok  ", part, name)
    except Exception as e: bad.append(name); print("FAIL", part, name, " | ".join(l.strip() for l in str(e).splitlines() if l.strip())[:900])
with sync_playwright() as pw:
    b = pw.chromium.launch(channel="chrome", headless=True, args=["--no-proxy-server"])
    def page(look="classic", view="press", **k):
        global pages; pages += 1
        g = b.new_context(locale="ru-RU", color_scheme="dark", **k).new_page(); g.set_default_timeout(3500); g.on("pageerror", lambda e: bad.append(str(e)) or print("ERROR", e)); look and g.evaluate("1") and g.goto(f"http://127.0.0.1:{PORT}/ru/{view}/{pages}/"); look != "classic" and (g.evaluate("(l) => localStorage.setItem('bt-look', l)", look), g.reload()); g.locator(".row, .trow, .door").first.wait_for(); return g
    W = dict(viewport={"width": 1440, "height": 900}); PH = dict(viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True)
    dlg = lambda g: g.locator("dialog:not([data-closing])")

    if PART in ("all", "classic"):
        g = page(**W); row = lambda n: g.locator(".trow", has_text=n); act = lambda n: g.locator(".acts .btn", has_text=n); P = "classic"
        step(P, "it is the first look", lambda: expect(g.locator("html")).to_have_attribute("data-look", "classic"))
        def a(): expect(act("Пауза")).to_be_disabled(); row("Arch Linux").click(); expect(g.locator(".who1")).to_have_text("Arch Linux 2026.12.01"); act("Пауза").click(); expect(row("Arch Linux")).to_contain_text("Пауза"); expect(act("Пауза")).to_be_disabled(); g.locator(".toast button").click(); expect(row("Arch Linux")).to_contain_text("Качается")
        step(P, "choose, pause, undo", a)
        def a():
            for t in ("Трекеры", "Пиры", "Файлы", "Общее"): g.get_by_role("tab", name=t).click(); expect(g.get_by_role("tab", name=t)).to_have_attribute("aria-selected", "true")
        step(P, "tabs", a)
        def a(): row("Kdenlive").click(); g.get_by_role("tab", name="Файлы").click(); s = g.locator(".sheet1 select").nth(1); s.select_option("0"); expect(g.locator(".sheet1 tr.off")).to_have_count(2); g.locator(".sheet1 .ico").first.click(); g.keyboard.press("Control+a"); g.keyboard.type("new name.mkv"); g.keyboard.press("Enter"); expect(g.locator(".sheet1")).to_contain_text("new name.mkv"); expect(dlg(g)).to_have_count(0)
        step(P, "file priority, rename by Enter", a)
        def a(): g.locator(".nav .it", has_text="Раздаются").click(); expect(g.locator(".trow")).to_have_count(7); g.locator(".nav .it", has_text="Все").first.click(); c = g.locator(".nav .it", has_text="Films"); c.click(); expect(g.locator(".trow")).to_have_count(3); c.click(); expect(g.locator(".trow")).to_have_count(16)
        step(P, "filters down the side", a)
        def a(): g.locator("th button", has_text="Размер").click(); expect(g.locator(".trow").first).to_contain_text("Photo archive"); g.locator("th button", has_text="Размер").click(); expect(g.locator(".trow").first).to_contain_text("Freesound"); g.locator("th button", has_text="Состояние").click()
        step(P, "order by a column", a)
        def a(): row("Arch Linux").click(); row("Fedora").click(modifiers=["Shift"]); expect(g.locator(".phead")).to_contain_text("Выбрано 4"); g.keyboard.press("Delete"); expect(dlg(g)).to_contain_text("Убрать 4\u00a0торрента?"); g.locator("dialog .btn.solid").click(); expect(g.locator(".trow")).to_have_count(12); expect(g.locator(".body.open")).to_have_count(0); expect(g.locator("dialog")).to_have_count(0)
        step(P, "Shift, Delete", a)
        def a(): row("Moby").click(button="right"); g.locator(".pop .mi", has_text="Метки").click(); f = g.locator("dialog input"); expect(f).to_have_value("private"); f.fill("private, book"); g.keyboard.press("Enter"); expect(dlg(g)).to_have_count(0); row("Moby").click(button="right"); expect(g.locator(".pop")).to_contain_text("private, book"); g.keyboard.press("Escape"); expect(g.locator(".pop:not([data-closing])")).to_have_count(0)
        step(P, "right button, tags", a)
        def a(): g.locator('.seg [aria-label="Табло"]').click(); expect(g.locator("html")).to_have_attribute("data-look", "tablo"); expect(g.locator(".hero .big").first).to_be_visible(); g.reload(); expect(g.locator("html")).to_have_attribute("data-look", "tablo"); g.locator('.seg [aria-label="Классика"]').click(); expect(g.locator(".table")).to_be_visible()
        step(P, "the other look, kept after a reload", a)

    if PART in ("all", "tablo"):
        g = page("tablo", **W); row = lambda n: g.locator(".row", has_text=n); P = "tablo"
        def a(): row("Arch Linux").click(); expect(g.locator(".panel h1")).to_have_text("Arch Linux 2026.12.01"); g.locator(".dock .go").click(); expect(row("Arch Linux")).to_contain_text("пауза"); g.locator(".toast button").click(); expect(row("Arch Linux")).to_contain_text("МБ/с"); g.keyboard.press("Escape"); expect(g.locator(".body.open")).to_have_count(0)
        step(P, "open, pause, undo, Esc", a)
        def a(): row("Kdenlive").hover(); row("Kdenlive").locator(".st").click(); expect(row("Kdenlive")).to_contain_text("пауза"); expect(g.locator(".body.open")).to_have_count(0)
        step(P, "pause from the row", a)
        def a(): g.locator(".chip", has_text="Раздаются").click(); expect(g.locator(".row")).to_have_count(7); g.locator(".chip", has_text="Все").click(); g.locator('.ico[aria-label="Категории и метки"]').click(); g.locator(".pop .mi", has_text="Films").click(); expect(g.locator(".row")).to_have_count(3); g.locator(".chip.picked").click(); expect(g.locator(".row")).to_have_count(16)
        step(P, "filters and categories", a)
        def a(): g.locator(".tools .btn.main").click(); expect(g.locator("dialog .btn.main")).to_be_disabled(); g.locator("dialog textarea").fill("magnet:?xt=urn:btih:1&dn=Night+of+the+Living+Dead"); g.keyboard.press("Control+Enter"); expect(row("Night of the Living Dead")).to_contain_text("МБ/с")
        step(P, "add a link by Ctrl+Enter", a)
        def a():
            g.locator(".tools .btn.main").click(); t = g.locator("dialog textarea"); t.fill("some text to select"); bx = t.bounding_box(); g.mouse.move(bx["x"] + 40, bx["y"] + 20); g.mouse.down(); g.mouse.move(20, 400, steps=4); g.mouse.up(); g.wait_for_timeout(250); expect(dlg(g)).to_have_count(1); g.mouse.click(20, 400); expect(g.locator("dialog")).to_have_count(0)
        step(P, "text selected past the edge keeps the dialog, a click outside shuts it", a)
        def a(): g.locator('button[aria-label="Скорость"]').click(); g.locator(".pop .sw").click(); expect(g.locator(".quiet-on")).to_be_visible(); f = g.locator(".pop .num input").nth(2); f.fill("abc"); g.keyboard.press("Enter"); expect(g.locator(".pop")).to_contain_text("Введите число"); f.fill("3500"); expect(g.locator(".pop")).not_to_contain_text("Введите число"); g.keyboard.press("Enter"); expect(g.locator(".toast")).to_contain_text("Сохранено"); g.mouse.click(700, 600); g.locator('.seg [aria-label="Классика"]').click(); expect(g.locator(".speeds")).to_contain_text("2,0"); g.locator('.seg [aria-label="Табло"]').click()
        step(P, "quiet mode, a wrong number", a)
        def a(): g.locator('[aria-label="Настройки"]').click(); f = g.locator('dialog input[type="password"]'); f.fill("123"); g.keyboard.press("Enter"); expect(g.locator("dialog .inp.bad")).to_have_count(1); f.fill("123456"); expect(g.locator("dialog .inp.bad")).to_have_count(0); g.keyboard.press("Enter"); expect(g.locator(".door")).to_be_visible(); g.keyboard.press("Enter"); expect(g.locator(".say")).to_contain_text("Введите пароль"); g.keyboard.type("x"); expect(g.locator(".say")).to_be_empty(); g.keyboard.press("Enter"); expect(g.locator(".say")).to_contain_text("Неверное имя или пароль"); g.keyboard.type("right-one"); g.keyboard.press("Enter"); expect(g.locator(".shell")).to_be_visible()
        step(P, "a new password, out and in", a)
        def a(): g.locator('[aria-label="Настройки"]').hover(); assert g.locator(".tip").count() == 0; expect(g.locator(".tip")).to_have_text("Настройки"); g.locator('.ico[aria-label="Выйти"]').hover(); expect(g.locator(".tip")).to_have_text("Выйти", timeout=120)
        step(P, "the first tooltip waits, the next does not", a)

    if PART in ("all", "keys"):
        for look in ("classic", "tablo"):
            g = page(look, **W); r = ".trow" if look == "classic" else ".row"; P = "keys"
            def a(): g.keyboard.press("/"); g.keyboard.type("linux"); expect(g.locator(r)).to_have_count(1); g.keyboard.press("Escape"); expect(g.locator(r)).to_have_count(16)
            step(P, look + ": / finds, Esc lets go", a)
            def a(): g.locator(r).nth(1).focus(); g.keyboard.press("Enter"); expect(g.locator(".body.open")).to_have_count(1); g.keyboard.press("ArrowDown"); expect(g.locator(r + ".sel")).to_contain_text("Kdenlive"); g.keyboard.press("Shift+ArrowDown"); g.keyboard.press("Shift+ArrowDown"); expect(g.locator(r + ".sel")).to_have_count(3); g.keyboard.press("End"); expect(g.locator(r + ".sel")).to_contain_text("Tears of Steel"); expect(g.locator(r + ".sel")).to_be_focused()
            step(P, look + ": arrows, Shift, End", a)
            def a(): g.keyboard.press("Control+a"); expect(g.locator(r + ".sel")).to_have_count(16); g.keyboard.press("Escape"); expect(g.locator(r + ".sel")).to_have_count(0)
            step(P, look + ": all, none", a)
            def a(): x = g.locator('.speeds' if look == "classic" else '.ico[aria-label="Порядок"]'); x.focus(); g.keyboard.press("Enter"); expect(g.locator(".pop")).to_be_visible(); g.keyboard.press("Escape"); expect(x).to_be_focused()
            step(P, look + ": a menu gives the focus back", a)
        g = page("tablo", **W)
        def a(): g.locator('.ico[aria-label="Порядок"]').focus(); g.keyboard.press("Enter"); expect(g.locator(".mi").first).to_be_focused(); [g.evaluate("(k) => document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }))", k) for k in "по р"]; expect(g.locator(".mi", has_text="По размеру")).to_be_focused(); g.keyboard.press("Enter"); expect(g.locator(".row").first).to_contain_text("Photo archive")
        step("keys", "typing finds an item of a menu", a)

    if PART in ("all", "phone"):
        for look in ("classic", "tablo"):
            g = page(look, **PH); row = lambda n: g.locator(".row", has_text=n); P = "phone"
            def a(): row("Kdenlive").tap(); expect(g.locator(".panel h1")).to_be_visible(); g.wait_for_timeout(350); g.go_back(); expect(g.locator(".body.open")).to_have_count(0); expect(g.locator(".shell")).to_be_visible()
            step(P, look + ": open, Back", a)
            def hold(n, move=0):
                g.evaluate("""([n, move]) => { const r = [...document.querySelectorAll('.row')].find((e) => e.textContent.includes(n)), b = r.getBoundingClientRect(), o = (t, y) => new PointerEvent(t, { bubbles: true, pointerId: 5, pointerType: 'touch', clientX: b.x + 120, clientY: b.y + 20 + y }); r.dispatchEvent(o('pointerdown', 0)); if (move) r.dispatchEvent(o('pointermove', move)); }""", [n, move]); g.wait_for_timeout(560)
            def a(): hold("Arch Linux", 14); expect(g.locator(".title")).not_to_contain_text("Выбрано"); hold("Arch Linux", 4); expect(g.locator(".title")).to_contain_text("Выбрано 1"); g.evaluate("document.querySelector('.list').dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerType: 'touch' }))"); row("OpenStreetMap").tap(); expect(g.locator(".title")).to_contain_text("Выбрано 2"); g.locator(".bar .go").tap(); expect(row("OpenStreetMap")).to_contain_text("пауза"); g.locator('.title [aria-label="Готово"]').tap(); expect(g.locator(".bar .btn.main")).to_be_visible()
            step(P, look + ": hold, not a scroll; two, pause", a)
            def a(): g.locator('.bar [aria-label="Найти в списке"]').tap(); g.locator(".find input").fill("sint"); expect(g.locator(".row")).to_have_count(1); g.locator('.find [aria-label="Закрыть"]').tap(); expect(g.locator(".row").nth(4)).to_be_attached()
            step(P, look + ": search", a)
            def drag(dy, ms):
                g.evaluate("""async ([dy, ms]) => { const h = document.querySelector('dialog [data-pull]'), b = h.getBoundingClientRect(), n = 8, o = (t, y) => new PointerEvent(t, { bubbles: true, pointerId: 7, pointerType: 'touch', clientX: b.x + 60, clientY: b.y + 12 + y }); h.setPointerCapture = () => {}; h.dispatchEvent(o('pointerdown', 0)); h.dispatchEvent(o('pointermove', dy > 0 ? 11 : -11)); for (let i = 1; i <= n; i++) { await new Promise((r) => setTimeout(r, ms / n)); h.dispatchEvent(o('pointermove', dy * i / n)); } h.dispatchEvent(o('pointerup', dy)); }""", [dy, ms])
            def a(): g.locator(".bar .btn.main").tap(); expect(dlg(g)).to_have_count(1); g.wait_for_timeout(340); drag(60, 700); g.wait_for_timeout(350); expect(dlg(g)).to_have_count(1); drag(90, 90); expect(dlg(g)).to_have_count(0)
            step(P, look + ": a sheet comes back from a small pull, goes with a flick", a)
            def a(): g.locator('.title [aria-label="Настройки"]').tap(); other = "Табло" if look == "classic" else "Классика"; g.locator(f'dialog [aria-label="{other}"]').tap(); expect(g.locator("html")).to_have_attribute("data-look", "tablo" if look == "classic" else "classic"); expect(g.locator("dialog")).to_have_count(0)
            step(P, look + ": the other look from the settings", a)
            def a():
                small = g.evaluate("""[...document.querySelectorAll('button')].filter((b) => b.checkVisibility() && b.getBoundingClientRect().bottom < innerHeight).map((b) => { const r = b.getBoundingClientRect(), s = getComputedStyle(b, '::before'), g = s.position === 'absolute' ? [-(parseFloat(s.top) || 0) * 2, -(parseFloat(s.left) || 0) * 2] : [0, 0]; return [b.textContent || b.ariaLabel, Math.round(r.width + g[1]), Math.round(r.height + g[0])]; }).filter(([, w, h]) => w < 44 || h < 44)"""); assert not small, small
            step(P, look + ": 44 px for every finger", a)
    if PART in ("all", "live"):
        for look, k in (("classic", W), ("tablo", W), ("classic", PH), ("tablo", PH)):
            g = page(look, **k); r = ".trow" if look == "classic" and k is W else ".row"; P = "live"; name = f"{look} {k['viewport']['width']}"
            def a():
                x = g.locator(r, has_text="Arch Linux"); x.click(); g.locator(".pane .mono").first.wait_for(); g.wait_for_timeout(500); was = x.text_content()
                g.evaluate("() => { const p = document.querySelector('.pane'); p.scrollTop = 30; window.top0 = p.scrollTop; window.node0 = document.querySelector('.pane .mono'); getSelection().selectAllChildren(node0); }")
                g.evaluate("(h) => { window.moves = setInterval(() => fetch(`api/v2/torrents/${window.odd = !window.odd ? 'stop' : 'start'}`, { method: 'POST', body: new URLSearchParams({ hashes: h }) }), 700); }", g.evaluate("S.all.find((x) => x.name.startsWith('Ubuntu')).hash")); g.wait_for_timeout(5000)
                y = g.evaluate("({ open: document.querySelector('.body.open') !== null, moved: document.querySelector('.pane').scrollTop !== top0, picked: getSelection().toString(), same: node0.isConnected })"); assert y["open"] and not y["moved"] and y["picked"] and y["same"], y
            step(P, name + ": the pane, its scroll and the selected text stay", a)
        for look, k in (("classic", W), ("tablo", W), ("classic", PH), ("tablo", PH)):
            g = page(look, "many3163", **k); name = f"{look} {k['viewport']['width']}"
            def a():
                n = g.evaluate("""async () => { clearTimeout(S.timer); const one = () => { for (const x of S.all) if (x.dlspeed) x.dlspeed *= 1.01; const a = performance.now(); render(); document.body.offsetHeight; return performance.now() - a; }; for (let i = 0; i < 4; i++) one(); const l = Array.from({ length: 12 }, one).sort((a, b) => a - b), box = document.querySelector('.rows'), own = box.scrollHeight > box.clientHeight + 5, s = []; for (let i = 1; i <= 40; i++) { const a = performance.now(); if (own) box.scrollTop = i * 2300; else scrollTo(0, i * 6000); draw(); document.body.offsetHeight; s.push(performance.now() - a); await new Promise(requestAnimationFrame); } s.sort((a, b) => a - b); return { round: l[6], scroll: s[20], rows: document.querySelectorAll('.row, .trow').length }; }""")
                print(f"      {name}: {n['rows']} rows of 3163 exist; new numbers {n['round']:.0f} ms, a jump of the list {n['scroll']:.0f} ms"); assert n["round"] < 60 and n["scroll"] < 16 and 5 < n["rows"] < 60, n
            step("live", name + ": 3163 torrents", a)
    if PART in ("all", "colours"):
        SCREENS = {"list": "", "pane": "S.sel = new Set([S.all[1].hash]); S.open = true; render(true)", "failed": "S.sel = new Set([S.all.find((x) => x.state === 'missingFiles').hash]); S.open = true; render(true)", "peers": "S.tab = 'peers'; S.sel = new Set([S.all[1].hash]); S.open = true; render(true)", "trackers": "S.tab = 'trackers'; S.sel = new Set([S.all[1].hash]); S.open = true; render(true)", "files": "S.tab = 'files'; S.sel = new Set([S.all.find((x) => x.name.startsWith('Kden')).hash]); S.open = true; render(true)", "several": "S.sel = new Set(S.all.map((x) => x.hash)); S.open = true; render(true)", "add": "addDialog('magnet:?x')", "settings": "settingsDialog()", "remove": "S.sel = new Set([S.all[1].hash]); render(true); removeDialog()", "speed": "speedMenu(V.gauge)", "more": "S.sel = new Set([S.all[1].hash]); render(true); moreMenu(V.gauge, chosen())", "lost": "S.trouble = t('lost'); clearTimeout(S.timer); render(true)"}
        themes = g0 = None
        for look in ("classic", "tablo"):
            for mode in ("dark", "light"):
                c = b.new_context(locale="ru-RU", color_scheme=mode, viewport={"width": 1440, "height": 900}); g = c.new_page(); g.on("pageerror", lambda e: bad.append(str(e)) or print("ERROR", e))
                g.add_init_script(f"localStorage.setItem('bt-look', '{look}')"); g.goto(f"http://127.0.0.1:{PORT}/ru/press/c{look}{mode}/"); g.locator(".row, .trow").first.wait_for(); g.add_style_tag(content="*, *::before, *::after, ::backdrop { transition: none !important }")
                for theme in g.evaluate("([l, m]) => PALETTES[l][m]", [look, mode]):
                    for accent in ("", "#e4f21a", "#3b82f6") if look == "tablo" else ("",):
                        def a():
                            low = {}
                            for name, js in SCREENS.items():
                                g.evaluate("([k, v, a, j]) => { for (const d of document.querySelectorAll('dialog, .pop')) d.remove(); S.trouble = ''; S.tab = 'general'; S.open = false; S.sel.clear(); S.theme = { [k]: v, [k.split('_')[0] + '_accent']: a }; paint(); render(true); return j ? (0, eval)(j) : 0; }", [f"{look}_{mode}", theme, accent, js]); g.wait_for_timeout(60)
                                for k, v in g.evaluate(CONTRAST).items():
                                    if k not in low or low[k][0] > v[0]: low[k] = [*v, name]
                            assert not low, "; ".join(f"{v[0]} «{v[1]}» ({v[2]}, {k})" for k, v in sorted(low.items(), key=lambda i: i[1][0])[:6])
                        step("colours", f"{look} {theme} {accent}", a)
                c.close()
    b.close()
server.kill()
sys.exit(bool(bad))
