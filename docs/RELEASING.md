# Releasing BoltTorrent

For maintainers. A release is a tag; GitHub Actions builds it, signs it and leaves a draft; pressing
**Publish release** sends it to everyone who has BoltTorrent installed.

## A new version, step by step

1. What changes for the user stands at the top of [CHANGELOG.md](../CHANGELOG.md) under `## Next` and of
   [CHANGELOG.ru.md](../CHANGELOG.ru.md) under `## Дальше`, written in the commits that made the changes. Plain
   words, one change per `- ` item: the app shows this list before it installs the version. Read it through once more,
   group the items under `###` headings, put the cover and the link to the story over them.
2. Make the story of the version and its pictures (next section).
3. `tools\release.ps1 -Version 2.2.0` gives `Next` its number and date, sets the version, refreshes `Cargo.lock` and the
   third-party notices, runs the tests and commits. Without the story it stops.
4. Send the version with its tag. `release.ps1` says which of the two ways is yours:

   - a checkout with `tools\publish.ps1` (the maintainer's working repository, which also holds files and
     words that stay private): `tools\publish.ps1` writes every commit of `main` again without them, with the
     same messages and dates, as the branch `public`, and tags the version's commit `BoltTorrent X.Y.Z`. Look at
     what it added, then `tools\publish.ps1 -Push`. The same `main` always gives the same commits, so GitHub
     only gets new ones on top. The version's commit ends with `Fixes #N` for every issue done in it
     (`tools/github_tasks.py trailers`), so GitHub closes those issues; people from outside need no
     `Co-authored-by:`, their own commits are in the history under their names.
     **Never tag or push the working branch itself**: a tag takes its whole history along, and that
     cannot be taken back;
   - any other checkout, such as a fork:

     ```powershell
     git tag v2.2.0
     git push origin main v2.2.0
     ```

5. The [Release workflow](../.github/workflows/release.yml) checks that the tag, the crates and the
   changelogs agree, runs the tests on Windows and on a Mac, builds and packs both, signs, checks the signature with the keys
   built into the app, and makes a **draft** release. If a job fails for a reason outside the code,
   press **Re-run failed jobs**: what is built already stays.
6. Open the draft, try `bolttorrent-setup.exe` from it (and each `.dmg` on a matching Mac), press **Publish release**. Keep **Set as the latest
   release** on: installed copies look only at the latest one.
7. `py -3.12 -I -X utf8 tools/github_tasks.py released 2.2.0 --quiet`: every issue done in the version gets the status
   Done, every pull request it carries is closed, the milestone "Next release" becomes "2.2.0", and a new
   "Next release" takes what is still in work.

Between releases, issues and pull requests move with the same script: `take N` when work on them starts (In progress),
`ready N` when the change is in the code (In review). `list` shows where everything stands. Labels come from the form's
answers and from the changed files (the [Labels workflow](../.github/workflows/labels.yml) runs `label N` on everything
new); `label N --add "area: window"` adds what they could not tell. The table of labels is `LABELS` in the script, and
`labels` gives it to GitHub. With `--quiet` they only mark
the task, and that is how they are used since 2026-12-22. When a note is wanted (`--note-file`, or `released … --notes
notes.json` with `{"12": "…"}`, where `{url}` becomes the release link), it is written for that one issue or pull request:
the script refuses a very short note, one that repeats an earlier note, and one that fails the unslop lint (its path in `UNSLOP_LINT`; `--no-lint` for a note written without it).

Published files never change. If something is wrong with a version, release the next one: an app
never goes back to a lower version by itself.

## The story of a version and its pictures

Every version has its own, in English: `docs/releases/<version>.md`. The release page is made of it
(`tools\release-notes.ps1`, which the workflow runs), with all the changes folded below and then the files. Keep it short: what
is new should be seen in about two screens.

- **Cover.** A wide, low drawing for this version alone, with a motif from its main feature; never the last one again. 2.4.0,
  where torrents got ranks from Sprout to Taiga, has a speed chart that grows into a forest.
- **Features.** A grid of two in a row, six to eight in all: a picture, the name in bold, one or two sentences on what it is and
  where to find it. The rest goes into one line under the grid. What is written must be seen in the window or the code.
  `<!-- only here -->` … `<!-- /only here -->` keeps a paragraph off the release page.
- **Pictures.** `tools\release-art\<version>\media.psd1` lists what to photograph and film in the demo window;
  `cards.html` beside it lays the pictures out, one `<section class="card">` each. Start from the last version's two files:
  keep the way a card is written, make new cards. GitHub shows a card about 400 px wide, so show a small part of the window,
  close up; use a film where something changes when you press it.

```powershell
tools\release-media.ps1 -Version 2.5.0                        # photographs, films, draws: docs\media\releases\2.5.0
tools\release-media.ps1 -Version 2.5.0 -Reuse -Only cover     # draws again without photographing
tools\release-notes.ps1 -Version 2.5.0 -Out notes.md          # the release page as it will be
```

Nothing appears on screen. Look at every picture before committing. Films are WebP, a third of a GIF's weight; a version
should stay under 3 MB. Pictures of the Mac's window come from a Mac (`tools/mac/shots.sh` with the version's `mac-views`).

The text of a published release can still be changed (`gh release edit v2.5.0 --notes-file notes.md`). When the pictures came after
the tag, give `-Ref` the commit that has them.

## How the app updates itself

- BoltTorrent reads `releases/latest/download/bolttorrent-update.json` 40 seconds after it starts and then
  every 12 hours, over the regular network. Nothing is sent but the request itself.
- That file holds the version, the installer's size and SHA-256 and the list of changes, with an
  **Ed25519 signature** over them. The public key is built into the app
  (`PUBLIC_KEYS` in `crates/bolttorrent_services/src/update/manifest.rs`). A file without a right
  signature, for another product or with a version that is not newer is refused.
- It downloads `bolttorrent-setup.exe` of exactly that version into `%APPDATA%\bolttorrent\updates`,
  checks its size and SHA-256, and checks them again right before running it.
- `bolttorrent-setup.exe --update` waits for BoltTorrent to close, replaces the files (the old ones come
  back if anything fails), writes its result and starts BoltTorrent again. The list and the settings
  are not touched.
- What happens without a click is the user's choice in **Settings → General → Updates**: install, only
  tell, or never check. A portable copy only tells.

## The Mac app

The `mac` job runs `tools/mac/build.sh --arch <arch> --dmg --sign -` for each processor. It publishes
`bolttorrent-macos-arm64.dmg` for Apple silicon and `bolttorrent-macos-x86_64.dmg` for Intel. Both names stay
the same across releases so the README can link to them under `releases/latest/download/`. Both apps read
the same signed update file and tell you when a new version is available. You replace the app yourself.
The job also joins the two programs into `bolttorrent-macos-universal.dmg` (`--universal --no-build`, no
third build): up to 2.5 that was the only Mac download, and links to it under `releases/latest/download/`
keep working. Before anything is uploaded, `tools/mac/launch-check.sh` starts the app of each processor's
image (the Intel one under Rosetta).

For a local build that runs on both processors, use `tools/mac/build.sh --universal --dmg`.

The window of the disk image is drawn by `tools/mac/dmg/draw.py` (run it after a change; the pictures are in the
repository) and laid out by `tools/mac/dmg/make.py`; both take the places from `layout.py`. A release has the English
words with the line about **Open Anyway**; `--lang ru` takes the Russian ones.

The app is signed ad hoc, so macOS stops its first start until the user presses **Open Anyway**. To end
that takes an Apple Developer ID: give its name to `--sign` (the hardened runtime and
`tools/mac/BoltTorrent.entitlements` are then switched on by the script), send the disk image through
`xcrun notarytool submit --wait` and fix the ticket to it with `xcrun stapler staple`.

## The signing key

The private key is **not in the repository**. The workflow takes it from the secret
`BOLTTORRENT_UPDATE_KEY`. Only its job `sign` gets the key, and that job runs nothing that was built or
downloaded: openssl signs what `bolttorrent-sign prepare` wrote in another job. Keep it that way when you
change the workflow, and pin every action to a commit.

```powershell
cargo run --release -p bolttorrent-services --bin bolttorrent-sign -- keygen C:\keys\update-signing.key
gh secret set BOLTTORRENT_UPDATE_KEY < C:\keys\update-signing.key     # in cmd or bash
```

Keep a copy somewhere safe and offline:

- **Lost**: installed copies cannot be updated any more; their users have to install a version with a
  new key by hand.
- **Leaked**: whoever has it and can also publish on the release page can send any program to every
  user. Release a version with a new key at once.

To change the key, add the new public key to `PUBLIC_KEYS` beside the old one and release that version
signed with the **old** key; sign the following ones with the new key, and remove the old one later.

## Trying an update without GitHub

`BOLTTORRENT_UPDATE_BASE=http://127.0.0.1:<port>` makes the app take updates from a folder on this
computer, laid out like GitHub's (`/releases/latest/download/bolttorrent-update.json`,
`/releases/download/v2.2.0/bolttorrent-setup.exe`). Only `127.0.0.1` is accepted, and the signature is
checked all the same. `tools\update-test.ps1` does the whole round in a folder of its own, off screen:
installs one version, serves a higher one and watches the first become the second.

## After the repository is created

- Settings → General: description, website, topics; upload the social preview
  (`docs/media/social-preview.png`, made by `tools\readme-media.ps1 -Only social`).
- Settings → Code security: switch on private vulnerability reporting ([SECURITY.md](../SECURITY.md)
  sends people there).
- Settings → Environments → **release** (the first release makes it; or add it yourself): tick
  **Required reviewers** with yourself, so no signature is made without your click, and put
  `BOLTTORRENT_UPDATE_KEY` into the environment's own secrets. A secret of the whole repository (Settings →
  Secrets and variables → Actions) works too, but any workflow in it can read that one.
