# Films drawn from code

Every moving picture of the README and of a release (since 2.7) is a small program: a function of time that draws the window of BoltTorrent on a
canvas. `make.py` runs it in a hidden browser, `rec.js` records what is drawn in each of its frames, and what changes between them becomes
CSS keyframes. The result is one SVG with the letters it needs inside.

| | |
| --- | --- |
| `kit.js` | time (springs, hands, easing), colours, drawing |
| `app.js` | the program's parts in its own sizes: rows, buttons, the title bar, the whole window of Tablo (`tablo`) |
| `motion.js` | our pointer (`ptr`: it bends, folds and turns by itself from the way it moves), figures that turn digit by digit (`odo`) |
| `rec.js`, `make.py` | from the canvas to the SVG; sheets of moments, single pictures, a check of the SVG against the canvas, MP4, WebP |
| `page.py`, `review.py` | a markdown file as GitHub shows it; the README and a release page in one file to look at |
| `calm.py` | what somebody sees who asked for no motion |
| `readme/` | the README's story: one torrent falls from picture to picture every 12 seconds |
| `readme/folds/` | the lines that open, the words of the README (`page.md`) and `all.py`, which makes everything |
| `release.py` | the films of a version, `tools/release-art/<version>/<name>.js` |
| `github/` | GitHub's stylesheet, from [github-markdown-css](https://github.com/sindresorhus/github-markdown-css) (MIT) |

```powershell
py -3.12 tools/films/readme/folds/all.py                        # the README with all its pictures, two minutes
py -3.12 tools/films/readme/build.py hero --both                # one story picture, computer and phone
py -3.12 tools/films/release.py 2.7.0 slow --sheet 24 1.5 2.5   # a film of a release and 24 moments of one second of it
```

Needs Python 3.12 with Pillow, numpy, fontTools, brotli and playwright, Edge, and ffmpeg for WebP and MP4. What is only looked at lands in
`bolttorrent-films` in the temp folder.

A README on GitHub allows no styles and no scripts, but `<picture>` follows the reader's theme and width, `<details name>` opens one line at a
time, and an SVG may move. A picture inside a `<summary>` has to stand in a `<picture>`, or a click opens the picture instead of the line.
