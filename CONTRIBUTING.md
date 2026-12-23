# Contributing to BoltTorrent

Thanks for taking the time. Bug reports, small fixes and translations are the easiest way in;
for anything larger, open an issue first so we can agree on the shape before you write code.

## Translating

A language is one file in [languages/](languages/README.md), and it needs no programming: translate the texts in
Poedit or in a text editor, try the file in the BoltTorrent you have installed, and open a pull request with it.
[languages/README.md](languages/README.md) has every step.

## Reporting a bug, asking for something

[New issue](https://github.com/Piwqust/BoltTorrent/issues/new/choose) offers three forms: a bug, a feature, a
translation. Look through the issues first, the closed ones too. Questions about how something works go to
[Discussions](https://github.com/Piwqust/BoltTorrent/discussions/categories/q-a), security problems to
[SECURITY.md](SECURITY.md).

The most useful bug reports say:

- what you did, what you expected and what happened;
- the BoltTorrent version (**Settings → General → Updates**, or the first line of the log) and the version
  of Windows or macOS;
- the log around the moment (**Ctrl+L**, on a Mac **⌘L**; the files in `%APPDATA%\bolttorrent\logs\` are there only
  if you switched on **Settings → Advanced → Log file**). Personal tracker keys are masked in the log, but
  check what you paste anyway.

If you send issues through the API or `gh`, keep the headings of the form: the labels are read from them.

## Building

You need Rust (MSVC toolchain), Visual Studio 2022 Build Tools with the Windows SDK (`rc.exe` puts
the icon into the exe) and CMake on `PATH`.

```powershell
cargo build --release -p bolttorrent-desktop        # target\release\bolttorrent.exe
target\release\bolttorrent.exe --demo               # the window on a demo engine, no network
```

If the linker fails with `LNK1104`, the path to `target` is too long:
`$env:CARGO_TARGET_DIR = "C:\sb-target"`.

If PowerShell says that running scripts is disabled on this system (the default of Windows), allow the
`tools\*.ps1` in the window you work in: `Set-ExecutionPolicy -Scope Process Bypass`.

On a Mac: Xcode 26 or later and Rust, then `tools/mac/build.sh` makes `dist/mac/BoltTorrent.app`. The crates
`bolttorrent`, `bolttorrent-setup` and `bolttorrent-winint` are for Windows alone.

## Before you open a pull request

```powershell
cargo test -p bolttorrent-core -p bolttorrent-services -p bolttorrent-desktop -p bolttorrent-setup -p bolttorrent-winint
cargo clippy --release --all-targets -- -D warnings
```

On a Mac, without the three crates of Windows alone:

```sh
cargo test --workspace --exclude bolttorrent --exclude bolttorrent-setup --exclude bolttorrent-winint
cargo clippy --release --workspace --exclude bolttorrent --exclude bolttorrent-setup --exclude bolttorrent-winint --all-targets -- -D warnings
```

Both must pass on the system you have; CI runs them on Windows and on a Mac. Code for
one system stands behind `cfg` (`sys/mac.rs`, `shell/mac.rs`, `chrome.rs`); shortcuts are written as on Windows
and become the Mac's in `keys.rs`, words that differ there stand in `mac_texts.rs`. Tests never open a window on screen and never
touch your clipboard: the window's tests run on GPUI's headless test platform.

If you change what the window shows, look at it off screen and attach before/after pictures:

```powershell
tools\gpui-shots.ps1 -Exe target\release\bolttorrent.exe -Only air,intake,settings
tools\gpui-film.ps1 -Exe target\release\bolttorrent.exe -Name menu -Act "800 menu 400,420; 1600 key escape"
```

Every text of the window has to fit its place in English and Russian, at the smallest and the default size, with 100%
and 125% text. The tests of `crates/bolttorrent_desktop/src/input_tests/fit.rs` lay out every page, dialog, tab and menu
and name each text that is cut off, leaves its box or lies over another. The top of that file says how a new view
gets in, and what to do about a failure. With `BT_FIT_LANG=hu` (or `all`) in the environment they lay out a
translation as well; CI does that in a job of its own. `node tools/webui-shots.mjs` does the same for the Web UI in a
headless Chrome or Edge and saves the pictures.

For layout changes, run `tools\gpui-languages.ps1 -Exe target\release\bolttorrent.exe` on Windows.
It captures the settings pages and common dialogs in every language, in both looks, at 960 × 640
with 125% text. Use `-Lang hu` for one language, `-Quick` for the file check setting, download prompts and startup list.
Choose **Run workflow → Capture the settings and dialogs** in CI to keep the PNGs as a review artifact.
The script rejects missing or blank pictures. Inspect the text and spacing in the captures as well.

## What happens to your pull request

GitHub asks the maintainer for a review as soon as you open it. That usually takes less than a week, and
sometimes adds a few commits on top of yours.
BoltTorrent's history on GitHub is made from the maintainer's working repository: the same commits, with a few
private files left out. Your commits go into it with your name, your dates and your messages. They get there
through that repository, not through a merge on GitHub, so a pull request is closed rather than merged when its
version ships.

Issues go the same way. The status at the top of an issue shows where it stands: Backlog until someone picks it
up, In progress while it is being worked on, In review when it is done in the code, Done once the version with it
is out. The milestone "Next release" holds what the next version brings.

Labels tell the kind of task (`bug`, `enhancement`, `translation`, `documentation`), the part of the app (`area: …`)
and the system, when it is about one (`windows`, `macos`, `linux`). They are set from the form's answers and from the
files a pull request changes. [`help wanted`](https://github.com/Piwqust/BoltTorrent/labels/help%20wanted) marks what
is free to take, and `needs info` what waits for an answer from the person who opened it.

## How the code is written

- **Two networks, never mixed.** Anything that sends traffic must say which network it uses. Air's
  traffic goes only through the adapter; a new feature that cannot do that stays Intake-only.
- **Texts in both languages**: `L("English", "Русский")`, and `Lf!("{n} of {total}", "{n} из {total}")` for a
  sentence with values in it, never one put together from pieces: other languages have another word order. Both texts
  are literals, side by side, so that the list for the translators finds them. If you do not write Russian, put the
  English text in both places and say so in the pull request; a maintainer will translate it. The other languages
  follow by themselves: `cargo run -p bolttorrent-words` adds your texts to their files, and a maintainer runs it
  before a version if you do not.
- **Sizes and colours from the theme**: `theme::fs(..)` for text, `theme::r(..)` for radii, palette
  colours, so a change works in both looks, light and dark, and at 125 % text.
- **Calm motion**: short animations for menus, dialogs and hover only; no animation on live data,
  loops, tab or filter switches.
- Keep each commit about one thing, with a message that says what changes for the user.

## What changed for the user

A change people will notice gets a `- ` item under the next version in [CHANGELOG.md](CHANGELOG.md) and
[CHANGELOG.ru.md](CHANGELOG.ru.md): BoltTorrent shows that list before it updates itself. Releases are made by
maintainers, [docs/RELEASING.md](docs/RELEASING.md) says how. If you change how updates work, run
`tools\update-test.ps1`: it takes one version to the next in a sandbox, off screen. (It signs with the
project's key; with your own, put its public half into `PUBLIC_KEYS` for the test.)

## The README and its pictures

The pictures of the README are drawn from code and are one animated SVG each. Their sources, and the README's own text, are in
[tools/films](tools/films/README.md). One command makes all of them and writes README.md, so change the sources, never the files:

```powershell
py -3.12 tools\films\readme\folds\all.py
```

When something in the window changes that a picture shows, change the picture too. The README is in English only.

## Licence

BoltTorrent is GPL-3.0-or-later. By contributing you agree that your contribution is licensed under
the same terms. The engine crates that come from rqbit (listed in [NOTICE](NOTICE)), `crates/i2p_sam` and
`vendor/librqbit-utp` stay Apache-2.0, and a contribution to them is Apache-2.0 too (its section 5). If
you add a dependency, run `tools/third_party.py` (see its header) to update
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md); its licence must be compatible with GPL-3.0, so
GPL-2.0-only and proprietary licences cannot be accepted.
