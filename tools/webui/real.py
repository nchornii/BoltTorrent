"""Walks the Web UI's page over a real BoltTorrent of its own: off screen, in a temporary folder, with torrents made for it
that no tracker knows. Needs Playwright for Python.

    py -3.12 -X utf8 tools/webui/real.py <bolttorrent.exe> <folder for the two pictures>
"""
import base64, hashlib, json, os, shutil, subprocess, sys, tempfile, time, urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright, expect
exe=sys.argv[1]; out=Path(sys.argv[2]); root=Path(tempfile.mkdtemp(prefix="bt-web-")); data=root/"data"; dl=root/"dl"; data.mkdir(); dl.mkdir(); PORT=18077
def h(p):
    s=os.urandom(16); return base64.b64encode(s).decode()+":"+base64.b64encode(hashlib.pbkdf2_hmac("sha512",p.encode(),s,100000,64)).decode()
def benc(x):
    if isinstance(x,int): return b"i%de"%x
    if isinstance(x,str): x=x.encode()
    if isinstance(x,bytes): return b"%d:%s"%(len(x),x)
    if isinstance(x,list): return b"l"+b"".join(map(benc,x))+b"e"
    return b"d"+b"".join(benc(k)+benc(x[k]) for k in sorted(x))+b"e"
def tor(name,files,here):
    blob=b"".join(files.values()); pl=32768; info={"name":name,"piece length":pl,"private":1,"pieces":b"".join(hashlib.sha1(blob[i:i+pl]).digest() for i in range(0,len(blob),pl)),"files":[{"length":len(v),"path":[k]} for k,v in files.items()]}
    if here:
        (dl/name).mkdir()
        for k,v in files.items(): (dl/name/k).write_bytes(v)
    p=root/f"{name}.torrent"; p.write_bytes(benc({"announce":"http://127.0.0.1:9/announce","creation date":1766000000,"comment":"made for a test","info":info})); return p
whole=tor("Whole files",{"one.bin":os.urandom(300000),"two.bin":os.urandom(120000)},True); empty=tor("Nothing here yet",{"film.mkv":os.urandom(900000),"notes.txt":os.urandom(5000)},False)
(root/"config.toml").write_text(f'interface = "bolttorrent-measure-none"\ndata_dir = {json.dumps(str(data))}\n',encoding="utf-8")
(data/"webui.json").write_text(json.dumps({"settings":{"enabled":True,"address":"127.0.0.1","port":PORT,"username":"admin","password_hash":h("test-pass-1")},"tags":[]}))
(data/"window.json").write_text(json.dumps({"lang":"ru","appearance":{"tablo_dark":"graphite","tablo_accent":"#e4f21a"}}))
p=subprocess.Popen([exe,"--offscreen","--lang","ru","--config",str(root/"config.toml")],stdout=open(root/"log","wb"),stderr=subprocess.STDOUT); bad=[]
expect.set_options(timeout=6000)
def step(n,f):
    try: f(); print("ok  ",n)
    except Exception as e: bad.append(n); print("FAIL",n," | ".join(x.strip() for x in str(e).splitlines() if x.strip())[:500])
try:
    op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    for _ in range(120):
        try: op.open(f"http://127.0.0.1:{PORT}/",timeout=1); break
        except Exception: time.sleep(.25)
    with sync_playwright() as pw:
        b=pw.chromium.launch(channel="chrome",headless=True,args=["--no-proxy-server"]); g=b.new_context(viewport={"width":1440,"height":900},locale="ru-RU",color_scheme="dark",device_scale_factor=1.4).new_page(); g.set_default_timeout(6000)
        g.on("pageerror",lambda e:(bad.append(str(e)),print("ERROR",e))); g.on("console",lambda e:e.type=="error" and "403" not in e.text and "401" not in e.text and (bad.append(e.text),print("LOG",e.text)))
        row=lambda n:g.locator(".trow, .row",has_text=n)
        def a(): g.goto(f"http://127.0.0.1:{PORT}/"); g.locator(".door input[type=password]").fill("wrong-pass"); g.keyboard.press("Enter"); expect(g.locator(".say")).to_contain_text("Неверное"); g.locator(".door input[type=password]").fill("test-pass-1"); g.keyboard.press("Enter"); expect(g.locator(".none")).to_be_visible(); expect(g.locator("html")).to_have_attribute("data-look","classic")
        step("sign in, wrong then right; Classic; an empty list",a)
        def a(): fonts=g.evaluate("(async()=>{await document.fonts.ready; return [...document.fonts].filter(f=>f.status==='loaded').map(f=>f.family+f.weight)})()"); assert any("Inter" in f for f in fonts),fonts
        step("its fonts came past the security policy",a)
        def a():
            for f,n in ((whole,"Whole files"),(empty,"Nothing here yet")):
                g.locator(".title .btn.main").click(); g.locator("dialog input[type=file]").set_input_files(str(f)); g.locator("dialog .box .btn").click(); g.locator("dialog .inp input[type=text]").first.fill(str(dl)); g.keyboard.press("Enter"); expect(row(n)).to_be_visible(); expect(g.locator("dialog")).to_have_count(0)
        step("add two .torrent files",a)
        def a(): expect(row("Whole files")).to_contain_text("100 %",timeout=15000); expect(row("Whole files")).to_contain_text("Раздаётся")
        step("the files on the disk are found",a)
        def a(): row("Whole files").click(); expect(g.locator(".facts")).to_contain_text("made for a test"); expect(g.locator(".facts")).to_contain_text("13 из 13"); g.locator(".acts .btn",has_text="Пауза").click(); expect(row("Whole files")).to_contain_text("Пауза"); g.locator(".toast button").click(); expect(row("Whole files")).to_contain_text("Раздаётся")
        step("details, pause, undo",a)
        def a(): row("Nothing here yet").click(); g.get_by_role("tab",name="Файлы").click(); s=g.locator(".sheet1 tr",has_text="notes.txt").locator("select"); s.select_option("0"); expect(g.locator(".sheet1 tr.off")).to_have_count(1); g.wait_for_timeout(4500); expect(g.locator(".sheet1 tr.off")).to_have_count(1)
        step("a file is not to be downloaded, and the server says so too",a)
        def a(): g.get_by_role("tab",name="Трекеры").click(); expect(g.locator(".sheet1")).to_contain_text("127.0.0.1:9")
        step("trackers",a)
        def a(): row("Whole files").click(button="right"); g.locator(".pop .mi",has_text="Метки").click(); g.locator("dialog input").fill("проба"); g.keyboard.press("Enter"); expect(g.locator(".nav .it",has_text="проба")).to_be_visible(); g.locator(".nav h3 .ico").click(); g.locator("dialog input").first.fill("Кино"); g.keyboard.press("Enter"); expect(g.locator(".nav .it",has_text="Кино")).to_be_visible(); row("Whole files").click(button="right"); g.locator(".pop .mi",has_text="Категория").click(); g.locator("dialog select").select_option(label="Кино"); g.locator("dialog .btn.main").click(); expect(row("Whole files")).to_contain_text("Кино")
        step("a tag, a category",a)
        def a(): row("Whole files").click(button="right"); g.locator(".pop .mi",has_text="Переименовать").click(); g.locator("dialog input").fill("Новое имя"); g.keyboard.press("Enter"); expect(row("Новое имя")).to_be_visible()
        step("rename",a)
        def a(): g.locator(".speeds").click(); f=g.locator(".pop .num input").nth(2); f.fill("3000"); g.keyboard.press("Enter"); expect(g.locator(".speeds")).to_contain_text("2,9"); g.locator(".pop .sw").click(); expect(g.locator(".quiet-on")).to_be_visible(); g.locator(".pop .sw").click(); expect(g.locator(".quiet-on")).to_have_count(0); g.keyboard.press("Escape")
        step("a limit, quiet mode",a)
        def a():
            g.locator('button[aria-label="Настройки"]').click(); f=g.locator('dialog input[aria-label="Качать одновременно"]'); f.fill("7"); g.keyboard.press("Enter"); expect(g.locator(".toast")).to_contain_text("Сохранено"); g.locator("dialog .sw").nth(0).click(); g.wait_for_timeout(300)
            p1=g.evaluate("fetch('api/v2/app/preferences').then(r=>r.json())"); assert p1["max_active_downloads"]==7 and p1["add_stopped_enabled"] is True,(p1["max_active_downloads"],p1["add_stopped_enabled"]); g.keyboard.press("Escape"); g.wait_for_timeout(300)
        step("settings reach the program",a)
        g.wait_for_timeout(300); g.screenshot(path=str(out/"real-classic.png"))
        def a(): g.locator('.seg [aria-label="Табло"]').click(); expect(g.locator("html")).to_have_attribute("data-palette","graphite"); expect(g.locator(".hero .bars i").nth(5)).to_be_attached(); expect(g.locator(".panel h1")).to_have_text("Новое имя"); expect(g.locator(".body.open")).to_have_count(1); g.wait_for_timeout(700)
        step("Tablo in the window's theme",a); g.screenshot(path=str(out/"real-tablo.png"))
        def a(): g.keyboard.press("Delete"); g.locator("dialog .btn.solid").click(); expect(row("Новое имя")).to_have_count(0); assert (dl/"Whole files"/"one.bin").exists(); row("Nothing here yet").click(); g.keyboard.press("Delete"); g.locator("dialog .cb").check(); g.locator("dialog .btn.kill").click(); expect(g.locator(".none")).to_be_visible()
        step("removed: the files of one stay, those of the other go",a)
        def a(): g.locator('button[aria-label="Настройки"]').click(); g.locator('dialog input[type=password]').fill("another-pass"); g.keyboard.press("Enter"); expect(g.locator(".door")).to_be_visible(); g.wait_for_timeout(500); g.locator(".door input[type=password]").fill("another-pass"); g.keyboard.press("Enter"); expect(g.locator(".shell")).to_be_visible()
        step("a new password",a)
        b.close()
finally:
    subprocess.run([exe,"--config",str(root/"config.toml"),"--do","quit"],timeout=30)
    try: p.wait(20); print("quit",p.returncode)
    except Exception: p.kill(); print("stopped by its pid")
    log=(root/"log").read_text(encoding="utf-8",errors="replace"); print("\n".join(l for l in log.splitlines() if "ERROR" in l or "panick" in l)[:800])
    shutil.rmtree(root,ignore_errors=True)
sys.exit(bool(bad))
