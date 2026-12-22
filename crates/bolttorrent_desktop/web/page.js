// The page around the window in a browser: starts it, talks to the server for it, and does what
// only a page can (the user's files, the clipboard, downloads). `src/page.rs` calls `bolt`.
"use strict";

(() => {
  // …/window/page.js: the Web UI is one level up, also behind a proxy that puts it in a folder.
  const here = new URL("./", document.currentScript.src);
  const root = new URL("../", here);
  const wait = () => document.getElementById("wait");

  const ru = () => bolt.lang === "ru";
  const t = (en, rus) => (ru() ? rus : en);

  function el(tag, props, ...kids) {
    const n = Object.assign(document.createElement(tag), props);
    n.append(...kids);
    return n;
  }

  /// Without HTTPS a browser has no clipboard object: copying goes the old way.
  if (!navigator.clipboard) {
    const writeText = async (text) => {
      const focus = document.activeElement;
      const box = el("textarea", { value: text, style: "position:fixed;opacity:0" });
      document.body.append(box);
      box.select();
      document.execCommand("copy");
      box.remove();
      focus?.focus();
    };
    const no = async () => { throw new Error("The clipboard needs HTTPS"); };
    Object.defineProperty(navigator, "clipboard", { value: { writeText, read: no, readText: no } });
  }

  // The window takes a key it knows away from the browser, and with Ctrl+V the paste would go
  // too: this one is the browser's. On a Mac the window's Ctrl shortcuts are pressed with ⌘,
  // but for those that Safari and Chrome keep.
  const mac = /Mac|iP(hone|ad|od)/.test(navigator.platform);
  const boxed = () => document.getElementById("ask");
  addEventListener("keydown", (e) => {
    if (boxed() || e.altKey) return;
    const key = e.key.toLowerCase();
    if (key === "v" && (mac ? e.metaKey : e.ctrlKey) && !e.shiftKey) return e.stopImmediatePropagation();
    if (!mac || !e.metaKey || e.ctrlKey || !/^[a-z,]$/.test(key) || /[hlmnqrtvw]/.test(key)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    e.target.dispatchEvent(new KeyboardEvent("keydown", { key: e.key, code: e.code, ctrlKey: true, shiftKey: e.shiftKey, repeat: e.repeat, bubbles: true, cancelable: true }));
  }, true);

  let pasted = null;
  addEventListener("paste", (e) => {
    const text = e.clipboardData?.getData("text/plain");
    if (!pasted || !text || boxed()) return;
    pasted(text);
    pasted = null;
  }, true);

  let dropped = null;
  addEventListener("drop", (e) => {
    const files = [...(e.dataTransfer?.files ?? [])];
    const text = e.dataTransfer?.getData("text/plain") ?? "";
    if (dropped && (files.length || text)) dropped({ files, text });
  }, true);

  const bolt = {
    lang: "en",

    /// POST api/window/<path>: the answer's bytes, or an error with the server's words.
    async send(path, body) {
      const r = await fetch(new URL(`api/window/${path}`, root), {
        method: "POST", body, credentials: "same-origin",
        headers: { "Content-Type": "application/octet-stream" },
        // The server answers this one within 20 seconds: longer is a connection that died unnoticed.
        signal: path === "news" ? AbortSignal.timeout(45000) : undefined,
      });
      if (r.status === 403) {
        // Signed out: the address of the Web UI shows the sign-in page then.
        if (location.pathname === root.pathname) location.reload();
        else location.assign(root);
        return new Promise(() => {});
      }
      if (!r.ok) throw new Error((await r.text()) || r.statusText);
      return new Uint8Array(await r.arrayBuffer());
    },

    watched: () => new Promise((done) => {
      if (!document.hidden) return done();
      const look = () => {
        if (document.hidden) return;
        document.removeEventListener("visibilitychange", look);
        done();
      };
      document.addEventListener("visibilitychange", look);
    }),

    /// The user's own files: [name, bytes, name, bytes, …]; empty when none was chosen.
    pickFiles: (multiple, accept) => new Promise((done, fail) => {
      const input = el("input", { type: "file", multiple, accept });
      input.addEventListener("cancel", () => done([]));
      input.addEventListener("change", () => bolt.read([...input.files]).then(done, fail));
      input.click();
    }),

    async read(files) {
      const all = await Promise.all(files.map(async (f) => [f.name, new Uint8Array(await f.arrayBuffer())]));
      return all.flat();
    },

    handOver(name, bytes) {
      const url = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
      const a = el("a", { href: url, download: name });
      document.body.append(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 60000);
    },

    /// The text of the paste that follows the keys just pressed; never answers without one.
    pasted: () => new Promise((done) => { pasted = done; }),
    clipboard: () => navigator.clipboard.readText().catch(() => ""),
    dropped: () => new Promise((done) => {
      dropped = async ({ files, text }) => {
        dropped = null;
        done([text, ...(await bolt.read(files).catch(() => []))]);
      };
    }),

    /// A folder or a file on the server; `name`: a new file with this name, to be put in the
    /// folder chosen. Null when it was cancelled.
    pickOnServer: (folder, name) => new Promise((done) => {
      const focus = document.activeElement;
      const path = el("input", { type: "text", spellcheck: false, ariaLabel: t("Path", "Путь") });
      const list = el("ul");
      const error = el("div", { className: "error", role: "alert" });
      const ok = el("button", { type: "submit" }, name ? t("Save here", "Сохранить здесь") : folder ? t("Choose this folder", "Выбрать эту папку") : t("Choose", "Выбрать"));
      const cancel = el("button", { type: "button" }, t("Cancel", "Отмена"));
      const make = el("button", { type: "button" }, t("New folder…", "Новая папка…"));
      const box = el("dialog", { id: "ask" });
      let shown = null;
      let answer = null;
      const enc = new TextEncoder();
      const call = async (what, args) => JSON.parse(new TextDecoder().decode(await bolt.send(what, enc.encode(JSON.stringify(args)))));
      const join = (dir, leaf) => (dir.endsWith("/") ? dir + leaf : `${dir}/${leaf}`);
      const open = async (dir) => {
        error.textContent = "";
        try {
          const got = await call("folder", { path: dir, files: !folder });
          shown = got.path;
          path.value = got.path;
          const item = (label, act) => el("li", {}, el("button", { type: "button", onclick: act }, label));
          list.replaceChildren(
            ...(got.parent == null ? [] : [item("↑ ..", () => open(got.parent))]),
            ...got.dirs.map((d) => item(`📁 ${d}`, () => open(join(got.path, d)))),
            ...got.files.map((f) => item(f, () => { path.value = join(got.path, f); })),
          );
          list.scrollTop = 0;
        } catch (e) { error.textContent = e.message; }
      };
      const close = (result) => { answer = result; box.close(); };
      const form = el("form", {
        onsubmit: async (e) => {
          e.preventDefault();
          const p = path.value.trim();
          if (folder || name) {
            if (p !== shown) return open(p);
            return close(name ? join(p, name) : p);
          }
          if (p && p !== shown) close(p);
        },
      },
        el("b", {}, folder || name ? t("Folder on the server", "Папка на сервере") : t("File on the server", "Файл на сервере")),
        el("div", { className: "row" }, path),
        list, error,
        el("div", { className: "row end" }, ...(folder ? [make] : []), cancel, ok));
      cancel.onclick = () => close(null);
      make.onclick = () => {
        const n = el("input", { type: "text", placeholder: t("Name of the new folder", "Имя новой папки") });
        const add = el("button", { type: "button" }, t("Create", "Создать"));
        const row = el("div", { className: "row" }, n, add);
        const go = async () => {
          const leaf = n.value.trim();
          if (!leaf) return;
          try {
            await call("new_folder", { path: shown, name: leaf });
            row.replaceWith(make);
            await open(join(shown, leaf));
          } catch (e) { error.textContent = e.message; }
        };
        add.onclick = go;
        n.onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); go(); } };
        make.replaceWith(row);
        n.focus();
      };
      box.append(form);
      // What is typed here is not for the window behind.
      for (const k of ["keydown", "keyup", "keypress", "paste", "wheel", "pointerdown", "pointerup", "pointermove", "input"]) {
        box.addEventListener(k, (e) => e.stopPropagation());
      }
      box.onclose = () => { box.remove(); focus?.focus(); done(answer); };
      document.body.append(box);
      box.showModal();
      open("");
    }),

    ready() { wait()?.remove(); },
    failed(text) {
      const w = wait() ?? document.body.appendChild(el("p", { id: "wait" }));
      w.className = "bad";
      w.textContent = `${t("The window could not start", "Окно не запустилось")}: ${text}`;
    },
  };
  globalThis.bolt = bolt;

  import(new URL("bolttorrent.js", here))
    .then((m) => m.default({ module_or_path: new URL("bolttorrent_bg.wasm", here) }))
    .catch((e) => {
      // The event loop of the window takes over by throwing past its start.
      if (!document.querySelector("canvas")) bolt.failed(e.message ?? e);
      console.error(e);
    });
})();
