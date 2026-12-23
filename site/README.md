# The BoltTorrent site

Twelve pages and a 404, static, built with [Astro](https://astro.build), plain TypeScript and no UI or animation library. The idea and
the rules of the look are in [DESIGN.md](DESIGN.md): read it before changing a page.

```sh
npm install
npm run dev        # http://localhost:4321
npm run check      # types
npm run build      # dist/, any static host serves it
npm run offline    # offline/, the same pages as single files that open with a double click
npm run words      # after a build: which texts have no translation yet
```

The address the site will live at goes into the build, for the canonical links, the sitemap and the link picture:

```sh
SITE_URL=https://example.org npm run build
```

It may be a folder of a host, as on GitHub Pages, where the site stands: `SITE_URL=https://piwqust.github.io/BoltTorrent npm run build`. In a page, in
`src/data` and in a style write addresses from the root as always (`/help/`): `astro.config.mjs` puts the folder into the finished files, and stops
if it finds one it does not know. A script that asks for an address itself writes `to('/help/')` or `${base}/trophies/…` (`src/i18n/base.ts`).
The finished site is the branch `gh-pages` of the repository.

## After a release

```sh
node scripts/release.mjs     # version, date, file sizes and checksums into src/data/release.json
node scripts/releases.mjs    # the stories of all versions and their pictures, from docs/releases and CHANGELOG.md
npm run build && npm run words -- numbers    # texts that are new only by their numbers; read what it prints, then npm run words for the rest
```

Then look at `src/data/features.ts`, `faq.ts` and `keys.ts`: they are written by hand from the README and the program's page Settings, Shortcuts.
If the program's window has changed, change it in `src/app` too (below).

## Languages

The site is in English, Russian, Portuguese (Brazil), Chinese (simplified) and Hungarian: `/`, `/ru/`, `/pt/`, `/zh/`, `/hu/`. **Pages, data and scripts
are written once, in English.** While a page is built for another language, `src/middleware.ts` takes each text of it, looks it up in `src/i18n/<lang>.json`
by the English text itself and puts the translation in its place. A text without a translation stays in English and the build goes on.

* In a page or in `src/data` just write the text. In a script give it to `t()`: `t('{n} peer | {n} peers', { n })`; a text of a list that a script shows
  later is marked with `w('…')`.
* Tags inside a text are numbers in the book: `Read <a href="…">this</a>.` is `Read <1>this</1>.` Forms of the plural are separated by ` | `, as many
  as the language has. `"@/help/ Open"` is a translation for one page only.
* After changing texts: `npm run build`, `npm run words` (what is missing), `npm run words -- todo ru work/ru` (writes it out for a translator),
  `npm run words -- take ru work/ru` (takes the lines back and checks tags and values), `npm run words -- tidy` (throws away what is not used any more).
* Sizes, dates and figure numbers are turned by rules in `src/i18n/auto.ts`.
* Its drawn window is Russian on the Russian pages, in the program's own words
  (`src/app/russian.json` and the rules in `russian.ts`), and English everywhere else. Where a mark on a figure has to stand elsewhere in the
  Russian window, the data says so: `ru` in `features-figs.ts`, `features-parts.ts` and `jobs.ts`.
* The next version speaks Brazilian Portuguese too (`languages/pt-BR.po` of the program). When it is out, the Portuguese pages take the window, the names of
  buttons and the names of the awards from there, and "English and Russian" changes on the cover, in Features and in From qBittorrent.
* `src/i18n/fonts.ts` says which letters a language is set in; `scripts/fonts.py` cuts the Cyrillic out of the program's Inter.
* A new language: a line in `src/i18n/langs.ts` and `astro.config.mjs`, an empty `src/i18n/<lang>.json`, its book.

## Where things are

```
src/data/       every fact the pages show
src/layouts/    Sheet.astro: head, foot, finder, marker, night print
src/app/        the program's window, drawn in HTML and CSS: see src/app/README.md
src/draw/       isometric drawings: the camera and boxes, the bolt, the plates of the cover, the forest
src/scripts/    core.ts is on every page; one file or folder for each page's own toy
src/i18n/       the languages: the books, the rules, t() for scripts
src/styles/     tokens.css and base.css for all, one file for each page (always loaded last: astro.config.mjs puts the styles in order)
```

## Pictures

* The pages show no screenshot of the window: `<Window view="files" />` draws it. `scripts/shots.mjs` turns raw pictures of the real window (demo data, taken
  off screen by `tools/gpui-shots.ps1`) into the ones `scripts/window-check.mjs` lays the drawing over, to see where they part. They stay outside the site.
* `scripts/window-names.mjs` looks for class names that the window and the pages both use.
* `scripts/trophies.mjs` copies the awards that are no secret out of the program and draws a still of each.
* `scripts/og.mjs` takes `public/og.png`, the picture a link to the site shows.
* `scripts/look.mjs` photographs a page at chosen places, for a check by eye.

## What is not ours

| | where | licence |
|---|---|---|
| Overused Grotesk | `public/fonts/overused-grotesk-*.woff2` | SIL Open Font License 1.1, `public/fonts/OFL.txt` |
| Inter and Inter Display, only the letters the drawn window and the Russian pages need | `public/fonts/inter-*.woff2` | SIL Open Font License 1.1, `public/fonts/OFL-Inter.txt` |
| with icons, as the program has them | the sprite `/window/icons.svg` | MIT, `public/licences/with-icons.txt` |
| lottie-web, plays the awards | bundled into the scripts | MIT, `public/licences/lottie-web.txt` |
