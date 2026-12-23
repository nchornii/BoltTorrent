# The window: where things are

BoltTorrent's window on GPUI. Two looks share one state: **Tablo** (tiles over the list, details in a column beside it) and
**Classic** (menu bar, toolbar, side bar, table, pane below). The engine is behind the trait `api::Backend`: `api/live.rs` is the real
one, `api/demo.rs` the made-up one of `--demo`, of the pictures and of the tests.

A file named `x.rs` keeps what its subject is and what the rest calls; its parts are in `x/`, and the head of `x.rs` says a line
about each. A part begins with `use super::*;`: it sees what its parent imports.

## On screen

| What | Where it is drawn |
| --- | --- |
| the whole window: what lies beside and over what, shortcuts, drops | `app.rs` |
| title bar; frame and caption buttons | Tablo `views/title_bar.rs`, Classic `views/classic/title.rs`; `chrome.rs` |
| the tiles over Tablo's list | `views/hero.rs` puts the row together; `hero/tiles.rs` the small ones, `hero/chart.rs` the graph, `hero/folded.rs` one line |
| Tablo's list: rows, table, chips, search | `views/list/mod.rs`, `row.rs`, `table.rs`, `header.rs` |
| Classic: table, side bar, toolbar, status bar | `views/classic/table.rs`, `side.rs`, `toolbar.rs`, `status.rs`; docking `classic/pane.rs` |
| the row menu, the same in both looks | what it offers `views/list/menu.rs`, what that does `views/list/actions.rs` |
| a torrent's details | Tablo's column `views/details/panel.rs`, its drawer `details/mod.rs`, Classic's pane `details/pane.rs`; pages they share: `files.rs`, `trackers.rs`, `peers.rs`, `options.rs`, `journal.rs`, `log/` |
| the add dialog; the other dialogs | `views/dialogs/gate.rs`, `gate/`; `views/dialogs/<name>.rs`, their frame and buttons in `dialogs/mod.rs` |
| Settings | the card `views/settings/frame.rs`, a page a file: `downloads.rs`, `network.rs`, … |
| Statistics; awards | `views/stats.rs`, numbers `stats/data.rs`; `views/achievements/` |
| RSS; search and its plugins; a remote qBittorrent | `views/rss.rs`; `views/search.rs`, `search_plugins.rs`; `views/remote/` |
| the palette (Ctrl+P); toasts; «Что починить» | `views/palette.rs`, its commands `palette/commands.rs`; `views/toasts.rs`; `views/fixes.rs` |
| the tray, the taskbar, Explorer | `tray.rs`, `shell.rs`, `sys.rs` (a Mac's and Linux's in the folders of the same names) |

What is said of a torrent, in words: `present/state.rs`; what the engine says in English: `present/errors.rs` and `engine_ru.rs`.
Colours, sizes, fonts, icons: `theme.rs`. How long a thing moves: `motion.rs`.

## How a view gets its data

* `AppModel` (`model.rs`) is the one state. A view holds `Entity<AppModel>`, draws again when it changes (`cx.observe`), and reads
  it in `render`: `let m = self.model.read(cx)`. Take what you need into locals first; figures and tweens borrow `cx` for themselves.
* The engine sends a `Snapshot` a second. It arrives in `AppModel::on_event` (`model.rs`), and so do the log and the events.
* What only one view needs (a torrent's files, its peers) that view asks of `model.backend()` itself: `details/loads.rs`.
* A change goes through a method of the model: `model/` has a file for each subject. `m.act("Couldn't …", call, cx)` makes a toast of a
  failure; `cx.after(call, |this, answer, cx| …)` (`views/after.rs`) hands an answer to the view when it comes.
* What the window keeps for itself is in `Prefs` (`prefs.rs`), written by `AppModel::keep` (`model/saved.rs`) and `edit_layout`.

## To add …

**A setting.** The engine's or the services' struct gets the field with `#[serde(default)]`. On its page, a row:
`ui::switch_row(…).flips(is, default, cx, |this, cx, to| this.save_adding(cx, |a| to(&mut a.x)))`, or `self.num_row(Num::new(Key::…, …), …)`.
The default is the real one (`settings/defaults.rs`). The head of `settings/ui.rs` shows it step by step.

* A field of `AppSettings` is saved with `edit_app`, of the engine's options with `save_engine`; list it in `carry_fields!`
  (`settings/saving.rs`), else it does not build. A number box needs its `Key`, its range (`number_spec`) and its save (`save_number`) in
  `settings/fields.rs`.
* The Web UI, the network extras and I2P are records of `settings/form.rs`: a switch is one `form_switch::<NetBox>(id, |s| &mut s.x, …)`, a
  box is a line in the record's enum, in `value` and in `apply`, and one `form_field`.
* Words people would search it by: `.keywords("…")`, or a line in `settings/sayings.rs`. Search, «Изменено вами» and «Отменить» need
  nothing more.

**A dialog.** A view in `views/dialogs/` that draws nothing while its field of the model is empty; `add_peers.rs` is a short one to copy
(`DialogFocus`, `Shown`, `Frame`, `dialog`). Then:

1. the field in `AppModel` and a method that opens it, `model/dialogs.rs`;
2. there too: `dialog_under_keys` (the shortcuts wait), `close_all_dialogs` (the lock), `close_top_dialog` (Esc, the top one first);
3. the view in `AppView`, drawn in the order they lie over one another (`app.rs`);
4. a name for `--open` in `model/start.rs`, a line in `tools/gpui-shots.ps1`, and a scene in `input_tests/fit/scenes.rs`: its texts are
   measured in every language from then on.

**An entry of a menu.** For a torrent: a `RowAct` in `list/menu.rs`, in `row_menu` where it stands, what it does in
`list/actions.rs`; both looks have it then. For the palette: a `command(…)` in `palette/commands.rs` (of the selected torrents:
`palette/chosen.rs`) and its `PaletteAction` in `execute`. For Classic's menu bar: `classic/title.rs`; for a shortcut: `keys.rs` and the
bindings in `app.rs` or `classic/mod.rs`.

**A state to look at.** A `Scenario` of the demo: its word in `demo/scenario.rs`, its torrents in `demo/begin.rs`.

## Words for an element

`theme::Words`, for every element: `.row(8.)` (in a line, 8 px apart), `.col()`, `.middle()`, `.cover()` (over all of its parent), `.rest()`
(the room that is left), `.text(12.5, 18.)` (letters and lines, by the user's size), `.named("id")` (an id the tests find too). A press:
`.cursor_pointer().key_stop()` makes it a stop of Tab as well. Buttons exist: `dialogs::btn`, `dialogs::icon_button`, `settings::ui::button`,
`settings::ui::x_btn`.

## Checks

* `input_tests/`: the whole window without a screen, on the demo; `fit*` lays out every scene in every language and looks for texts
  that do not fit. Tests of a file are at its end or in `<name>/tests.rs`.
* Some tests read the sources, and name files: `own_texts.rs` (words of Windows), `chrome.rs` (`room`), `bolttorrent_words`
  (`TABLES`). When a text moves to another file they say so.
* Pictures: `tools/gpui-shots.ps1`.

## Why it is one crate

Measured on 2026-12-23 (32 threads): after a change of one view `check` takes 6 to 9 s and a debug build 10 to 13 s, whichever file it is;
the whole crate anew takes 50 s. `api/` with the demo is 8 % of the lines and calls back into `format`, `present`, `tray` and `views`;
the awards are 2 %. Taking either out would save about a second of a build and cost a layer of its own types, so they stay.
