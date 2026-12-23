# The window, drawn

The site shows the program without a single screenshot: its window is drawn here from the program's own numbers.
`Window.astro` puts one on a page: `<Window view="files" />`, with `side="light" | "dark"` to keep it from following the sheet and `live` for a
window that answers (`live.ts`, only `tablo` and `classic`). With `lazy` the page carries an empty frame and `lazy.ts` fetches the window from its own page,
`/window/<view>/`, when the frame comes near the screen; with `lazy="wait"` a script calls `fill()` for it.

* `index.ts` lists the views. `kit.ts` holds the parts they share, `demo.ts` the eight torrents of the program's demo, `tablo.ts` and `classic.ts`
  the two looks. Every other view is a file in `views/`: a function that returns markup, and a `.css` beside it, imported in `all.css`.
* A view is laid out at the program's own pixels, 1345.6 by 843.2, and `app.css` scales the whole window to the width it gets. So write `px`, never `rem`
  or `%` of the page, and never a media query. One picture pixel of a 1682 px screenshot is 0.8 px here.
* Sizes come from `crates/bolttorrent_desktop/src` (theme.rs, views/). The text stands at 110 %, so `theme::fs(n)` becomes:
  10→11, 10.5→11.5, 11→12, 11.5→12.5, 12→13, 12.5→14, 13→14.5, 13.5→15, 14→15.5, 15→16.5, 16→17.5, 17→18.5, 18→19.5, 20→21.5, 22→23.5, 24→25.5,
  26→27.5, 28→29.5, 30→31.5, 34→35, 40 and more as they are. Heights of buttons, fields and rows, gaps and radii are taken as written.
  Text without a line height of its own has 1.618.
* Colours are the variables at the top of `app.css` (theme.rs: DARK, LIGHT, CLASSIC_DARK, CLASSIC_LIGHT). A view never names a colour for one side only.
* Class names: `a-` for the shared parts and Tablo, `c-` for Classic, and two or three letters of its own for each view, so that nothing collides.
* Categories and kinds of files take `--hue-blue`, `--hue-violet`, `--hue-pink`, `--hue-amber`, `--hue-cyan`: they are paler in the dark.
* What the program shows only under the pointer (the priority of a file, the pencil of a folder) is drawn as it is then, on one line of the list.
* A panel that is longer than its place is drawn whole and has `data-roll`: the details of Tablo, the Stats page. `part.ts` rolls it to the part somebody asks
  for and back again, and `--roll: -727px` on `.app` keeps it rolled (`awards.css`). `--per` on its scroll bar says how far the bar goes for a pixel.
* A dialog is `over(frame, dialog({ t, sub, body, foot, w, h }))` with `btn`, `field`, `check`, `tick`, `toggle`, `select` and `pick` from `kit.ts`.
* Icons are the program's: `ic('folder-open')`, `ic('play', 16, true)` for the solid one. Only names that stand in quotes under `src/app` get into the
  sprite (`/window/icons.svg`).
* Compare with the real window: `node scripts/window-check.mjs <view> <folder> [light|dark] [x,y,w,h]` (the pictures are not in the repository;
  `SHOTS` says where they are).
* Write the words in English. On the Russian pages `russian.ts` turns them: whole texts from `russian.json`, taken from the program's `L("English", "Русский")`
  pairs, and lines with numbers by rules. The names of torrents and feeds stay as they are, as in the program. A text it does not know stays English, so look at `/ru/window/<view>/` after a change. What is longer in Russian
  is fitted at the end of `app.css`.
