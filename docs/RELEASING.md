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
   changelogs agree, runs the tests on Windows, a Mac and Linux, builds and packs all three, signs, checks the signature with the keys
   built into the app, and makes a **draft** release. If a job fails for a reason outside the code,
   press **Re-run failed jobs**: what is built already stays. When only GitHub's ARM computers are in the way,
   run the workflow by hand with the tag and tick **Leave Linux on ARM out**: the release page then says that this version has no
   files for them, and an AppImage there waits for the next one. A pushed tag always wants both.
6. Open the draft, try `bolttorrent-setup.exe` from it (and each `.dmg` on a matching Mac, the AppImage on Linux), press **Publish release**. Keep **Set as the latest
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
(`tools\release-notes.ps1`, which the workflow runs), with all the changes folded below and then the files. What is new should be seen in
about two screens, and nothing that changed should be missing.

- **Cover.** A wide, low picture for this version alone, with a motif from its main feature; never the last one again. 2.4.0,
  where torrents got ranks from Sprout to Taiga, has a speed chart that grows into a forest; 2.7, which answers questions, the
  search box with “Ask away” typed in it.
- **The main things.** A table of two in a row, six in all: a film, the name in bold, one or two sentences on what it is and
  where to find it. Six is also what the window «What's new» shows.
- **Everything else** that is worth a picture stands under the table as lines that open, drawn like rows of the program's list, each with its
  film. They stand in two or three groups, and the groups are closed at first, so the page stays low. The small rest goes into one paragraph. What is written must be seen in the window or the code.
  `<!-- only here -->` … `<!-- /only here -->` keeps a paragraph off the release page.

```powershell
tools\release-media.ps1 -Version 2.7.0                        # everything: docs\media\releases\2.7.0
tools\release-media.ps1 -Version 2.7.0 -Only slow,cover       # some of it
tools\release-notes.ps1 -Version 2.7.0 -Out notes.md          # the release page as it will be
py -3.12 tools\films\review.py                               # the README and the release page as GitHub shows them, in one file
```

Nothing appears on screen. Look at every picture before committing.

### Films

The program's own window, drawn again by hand in its sizes, colours and words, on lemon or on the page itself. A film is a function of time
drawn on a canvas; `tools/films` records it and makes **one animated SVG** of it: sharp at any size, as smooth as the reader's screen,
40 to 110 KB on the way where a GIF took megabytes. [tools/films/README.md](../tools/films/README.md) says how.

- **The camera stands still.** All motion belongs to the interface, and everything that moves has a cause one can see.
- **One signature move in each film:** one thing becomes another, and it means something. The pasted address becomes the row, the button that
  helps becomes the bar it pushes.
- **A state changes by a transform or a mask,** never by a crossfade. What lands is felt by its neighbours. A press is the button itself shrinking.
- **Few acts, then stillness.** An answer comes at once, a big change of the window takes its time, and after it one can read.
- **The first frame says what it is about.** The page may be seen before a film begins, and people who asked for no motion get the still
  moment the film names (`calm`).
- **Truth.** Words, buttons and numbers are the program's own, and sums are right. When the window changes, the films change.
- **No two alike.** The scene is thought up for each feature, never a finished film with another feature put in.
- Our pointer (`ptr`), figures that turn digit by digit (`odo`), no text over another one (`readme/clash.py`).

Tried and refused: a moving camera, big 3D letters, black bars, glowing dark glass, eyes and characters on the interface, the plain
system pointer.

A film is `tools/release-art/<version>/<name>.js`; its first line says whether it stands in the table or under a line. For the program's window,
which cannot play an SVG, the six of the table are also filmed as WebP (`--webp`, 720 px), and the cover is kept as PNG (`--cover`).

The text of a published release can still be changed (`gh release edit v2.5.0 --notes-file notes.md`). When the pictures came after
the tag, give `-Ref` the commit that has them.

### The same story in the app

The window «What's new» shows the version's cover, three to six main things with a picture each, and every change by its
heading. Nothing is written twice for it: `bolttorrent-sign` reads

- both changelogs: the items under their `###` headings, in the window's language;
- `docs/releases/X.Y.Z.md`: the cover, and of each cell of the table the picture, the name in bold and the words after it. For
  a drawn film, `slow.svg`, it takes `slow.webp` beside it, for a drawn cover `cover.png`;
- `docs/releases/X.Y.Z.ru.md`: which of these are the main things, in what order, and their Russian names and words.
  Start from the last version's file. `release.ps1` stops without it;
- the pictures themselves, for their measures and SHA-256. The app fetches them from the version's tag, so they have to be
  committed before it.

`release.ps1` writes the result into `crates/bolttorrent_services/src/update/news.json`, which the program carries: it can
always tell what it brought, offline too. The same news go into the signed file, with those of the versions before (six at
most, 128 KB), so whoever skipped some reads of them as well. After a later correction of a text or a picture run it again:

```powershell
cargo run -p bolttorrent-services --bin bolttorrent-sign -- news --version 2.7.0 --out crates/bolttorrent_services/src/update/news.json
```

## How the app updates itself

- BoltTorrent reads `releases/latest/download/bolttorrent-update.json` 40 seconds after it starts and then
  every 12 hours, over the regular network. Nothing is sent but the request itself.
- That file holds the version, the size and SHA-256 of the Windows installer, of the Mac's two archives and of the two AppImages, and the news,
  with an **Ed25519 signature** over them. The public key is built into the app
  (`PUBLIC_KEYS` in `crates/bolttorrent_services/src/update/manifest.rs`). A file without a right
  signature, for another product or with a version that is not newer is refused.
- The apps from 2.1 to 2.6 read the same file: `setup` and `notes` stay in it, and it stays under 256 KB. A release without
  a part for a Mac is no new version to a Mac, and one without a part for Linux none to Linux.
- The file for this computer is downloaded into `updates` of the data folder, and its size and SHA-256 are checked.
- What happens without a click is the user's choice in **Settings → General → Updates**: install, only
  tell, or never check. Installing by itself means: when BoltTorrent quits, at the next start before the window shows,
  or after a while out of sight with nothing downloading. A portable copy only tells.

**On Windows** the file is `bolttorrent-setup.exe`, checked again right before it runs. `--update` unpacks and checks the files
while BoltTorrent is still open and says so (`updates\result.staged`); then BoltTorrent quits, the files change places (the old ones
come back if anything fails), and it is started again. If there is no room, or the setup is damaged, BoltTorrent has not
even closed.

**On a Mac** the file is `bolttorrent-update-macos-arm64.tar.xz` or `…-x86_64.tar.xz`, by the Mac's processor and not by the app's:
an Intel copy on Apple silicon becomes a native one. It is unpacked beside the old app's place, on the same volume, and
its identifier, version, processor and signature are checked, all while BoltTorrent runs. When it has quit, the program
itself as a helper (`--finish-update`, `update/mac.rs`) exchanges the two folders in one step of the file system, opens the
new one and waits until it answers. One that does not start is exchanged back. `updates/helper.log` tells what it did.

macOS does not mind: tried on 27.3 in `/Applications`, without a prompt. Its **App Management** guards the apps of a
developer's team; for an app without one the system's log says "Unregistering bundle for protection". With a Developer ID
the helper belongs to the same team, which is allowed too. A copy that another user installed is left alone and says who can
update it. One that runs from the disk image, from Downloads or from the hidden copy macOS makes of a download
(App Translocation) offers to move into Applications.

**On Linux** the file is `bolttorrent-linux-x86_64.AppImage` or `…-arm64.AppImage`, the same one people download. It comes beside the old
one, hidden (`.<its name>.update`), so on the same disk. When BoltTorrent has quit, the program itself as a helper (`--finish-update`,
`update/linux.rs`) checks its sum again, asks it for `--help`, exchanges the two files in one step of the file system, starts the new one
and waits until it answers. One that does not is exchanged back. `updates/helper.log` tells what it did.
Where it stands is what the AppImage's own start says in `$APPIMAGE`, and only when the program lies in `$APPDIR`: whatever a terminal that is
an AppImage starts inherits the same words. A copy from a package has `lib/bolttorrent/package`, which says from which kind, so that the
window can say how to get the new version. The part for Linux names the oldest glibc; a computer with an older one does not hear of the version.

## The Mac app

The `mac` job runs `tools/mac/build.sh --arch <arch> --dmg --sign -` for each processor. It publishes
`bolttorrent-macos-arm64.dmg` for Apple silicon and `bolttorrent-macos-x86_64.dmg` for Intel. Both names stay
the same across releases so the README can link to them under `releases/latest/download/`. With `--pack` it also
leaves `bolttorrent-update-macos-<arch>.tar.xz`, what the app itself downloads to update; an image would have to be mounted.
The job also joins the two programs into `bolttorrent-macos-universal.dmg` (`--universal --no-build`, no
third build): up to 2.5 that was the only Mac download, and links to it under `releases/latest/download/`
keep working. Before anything is uploaded, `tools/mac/launch-check.sh` starts the app of each processor's
image (the Intel one under Rosetta).

For a local build that runs on both processors, use `tools/mac/build.sh --universal --dmg`.

The window of the disk image is drawn by `tools/mac/dmg/draw.py` (run it after a change; the pictures are in the
repository) and laid out by `tools/mac/dmg/make.py`; both take the places from `layout.py`. A release has the English
words with the line about **Open Anyway**; `--lang ru` takes the Russian ones.
Finder finds the picture by a bookmark (`pBBk`) that macOS makes while the image is packed. An alias alone knows its volume by the
name, and with another BoltTorrent image open the window had no picture (2.5 and 2.6); `make.py` asks macOS about the finished
image and stops if the bookmark leads nowhere.

### What macOS remembers about the app

Folders, the local network and other things a person has allowed are kept with the app's «designated requirement». Up to
2.6 that was the checksum of one build, so after every new version macOS asked for everything again. Now a build signed ad hoc says
that it is known by its identifier (`-r='designated => identifier "dev.bolttorrent.app"'` in `build.sh`), and the next version answers
to it. The first start of 2.7 asks once more, the later ones do not. The key of saved passwords lies in the login keychain
under Apple's own tool `security` and does not depend on the signature.

Any program may call itself by that identifier. A certificate of the project's own closes that: put the secrets
`BOLTTORRENT_MAC_CERTIFICATE` and `BOLTTORRENT_MAC_CERTIFICATE_PASSWORD` into the repository and the `mac` job signs with it, otherwise it
signs ad hoc. It can be added later: what was allowed to the ad hoc versions stays allowed. It has to stay the same one from
then on. It is self-signed and changes nothing about **Open Anyway**. On a Mac:

```bash
umask 077
openssl rand -hex 24 > password.txt
/usr/bin/openssl req -x509 -newkey rsa:2048 -sha256 -nodes -days 7300 -subj "/CN=BoltTorrent" \
  -addext "basicConstraints=critical,CA:false" -addext "keyUsage=critical,digitalSignature" \
  -addext "extendedKeyUsage=critical,codeSigning" -keyout key.pem -out cert.pem
/usr/bin/openssl pkcs12 -export -inkey key.pem -in cert.pem -name BoltTorrent -out mac.p12 -passout "pass:$(cat password.txt)"
base64 -i mac.p12 | gh secret set BOLTTORRENT_MAC_CERTIFICATE
gh secret set BOLTTORRENT_MAC_CERTIFICATE_PASSWORD < password.txt
```

Keep `mac.p12` and its password where the signing key's copy is, and delete the rest.

The app is not notarized, so macOS stops its first start until the user presses **Open Anyway**. To end
that takes an Apple Developer ID: give its name to `--sign` (the hardened runtime and
`tools/mac/BoltTorrent.entitlements` are then switched on by the script), send the disk image through
`xcrun notarytool submit --wait` and fix the ticket to it with `xcrun stapler staple`.

## The packages for Linux

The two `linux` jobs, one for each processor, run `tools/linux/build-packages.sh`, and `linux-check` runs `tools/linux/check-packages.sh` on a copy, the
same scripts as on your computer.

- **The old base.** The program is compiled in a container of AlmaLinux 8 (`tools/linux/pack/base.Containerfile`, by the image's checksum).
  Its glibc 2.28 is older than that of Ubuntu 20.04, Debian 12 and RHEL 9, and it gets security updates until 2029. The number stands in
  `LINUX_GLIBC` (`update/manifest.rs`), and the build stops when the program needs a newer one, or a library that not every desktop has
  (`pack/needs.sh`). libxkbcommon and its part for X11 are not everywhere, so the AppImage and the archive carry them,
  compiled in the base from a current version. One that is too old skips the dead keys whose names it does not know, and all of them once there are
  more than ten: raise it now and then (`XKBCOMMON` in the same file).
- **The AppImage** is the runtime of the AppImage project followed by what `mksquashfs` makes. There is no `appimagetool`: it fetches the
  runtime from a tag that moves. The runtime is static and needs no `libfuse2`; its version and SHA-256 are in the script. To change it, take a
  dated release of [type2-runtime](https://github.com/AppImage/type2-runtime/releases) and look at the checksum yourself.
- **Four forms.** The AppImage is the one to recommend: one file for all distributions, and it updates itself. The `.deb` and `.rpm` are for those
  who want the menu, the icons and the links without doing anything, and cost forty lines in the script; there is no repository behind them, so
  they only tell of new versions. The `.tar.gz` is for the rest. Flatpak and Snap are not made: each wants a store account and
  a recipe of its own that somebody has to keep up.
- **The checks** start every form in Ubuntu 22.04, Debian 12, AlmaLinux 9, Fedora and Arch without a network and look whether the window is
  drawn; that an AppImage mounts itself is tried on the computer itself. What they cannot show is a real graphics card. The images are
  pinned by digest in the script, which says how to raise them. They are other people's programs all the same: they get the packages to read,
  without the right to mount anything, and only in a job from which no file goes on.
- **After a change to `update/linux.rs`** run `tools/linux/update-test.sh`: the whole way with two builds and a key made for the test. Only builds
  made with `--for-checks` trust that key, and only from a server on the same computer.

## From the build to the signature

Whoever could change a file between the two would have their program signed. So each build job writes down the SHA-256 of what it made as an
answer of the job (`outputs`), which nothing outside of that job can change, and uploads at once. `sign` and `draft` take only files with
these sums, all of them and none beside them. An artifact alone proves nothing: any job of the run that gets out of hand could put another one in
its place. Keep it that way when you change the workflow: nothing that is not ours runs in a build job after the build, and whatever tries the
files works on a download in a job of its own that `prepare`, `sign` and `draft` wait for.

## The image for Docker

- **What it is made of.** The packages' job builds `bolttorrent-server-linux-….tar.gz` too, and `tools/linux/build-image.sh` puts the program out of it
  on a bare base (`docker/Dockerfile`, Debian's C library by checksum). Nothing is compiled for the image. CI and the Release workflow make
  it and run `tools/linux/check-image.py`; neither sends it anywhere.
- **When it goes out.** Pressing **Publish release** starts the [workflow of the image](../.github/workflows/image.yml). It takes the two archives of
  that release, checks their sums and where they were built, and pushes `ghcr.io/piwqust/bolttorrent` with the tags `2.8.0`, `2.8`, `2` and `latest`. A
  draft is refused. If the run broke off, start it again by hand with the tag (**Actions → Image for Docker → Run workflow**).
- **Once, after the first time.** GitHub makes a new package private. On your profile open **Packages → bolttorrent → Package settings → Danger Zone →
  Change visibility** and choose **Public**. Until then `docker pull` is refused. It cannot be made private again.
- **The base** gets a new checksum now and then, for its certificates and time zones: `docker/Dockerfile` says how to find it.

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
installs one version, serves a higher one and watches the first become the second. `tools/mac/update-test.sh` is the same for a Mac,
with a test app of its own identifier; it says how.

## After the repository is created

- Settings → General: description, website, topics; upload the social preview
  (`docs/media/social-preview.png`, made by `py -3.12 tools\films\readme\build.py --social`).
- Settings → Code security: switch on private vulnerability reporting ([SECURITY.md](../SECURITY.md)
  sends people there).
- Settings → Environments → **release** (the first release makes it; or add it yourself): tick
  **Required reviewers** with yourself, so no signature is made without your click, and put
  `BOLTTORRENT_UPDATE_KEY` into the environment's own secrets. A secret of the whole repository (Settings →
  Secrets and variables → Actions) works too, but any workflow in it can read that one.
