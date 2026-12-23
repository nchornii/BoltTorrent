<!-- The title says what is different for the user, in plain words. One pull request holds one change.
Only a translation (a file of languages/)? Say which language it is and delete everything below. -->

## What changes for the user

<!-- One or two sentences. If the window changed, add pictures before and after: both looks, light and dark. -->

Fixes #

## How it was checked

<!-- Tick what you ran. If something does not run on your computer, leave its box empty and say so: CI runs the tests
on Windows and on a Mac. The commands: https://github.com/Piwqust/BoltTorrent/blob/main/CONTRIBUTING.md#before-you-open-a-pull-request -->

- [ ] The tests pass
- [ ] Clippy has no warnings
- [ ] I tried it in the app, on: <!-- Windows 11, macOS 27, … -->

## Before the review

- [ ] What people will notice has a line under `## Next` in CHANGELOG.md and under `## Дальше` in CHANGELOG.ru.md (English in both is fine)
- [ ] New texts of the window are in `L("English", "Русский")` or `Lf!("… {n} …", "… {n} …")` (English in both is fine too)
- [ ] It sends nothing new over the network, or I say here what it sends and where
- [ ] I agree to the licence: GPL-3.0-or-later, or Apache-2.0 in the engine crates that come from rqbit ([more](https://github.com/Piwqust/BoltTorrent/blob/main/CONTRIBUTING.md#licence))

<!-- What happens next: the maintainer reviews it, usually within a week. Your commits go into BoltTorrent's history
with your name, dates and messages, by way of the maintainer's working repository, so when your change ships this
pull request is closed rather than merged. -->
