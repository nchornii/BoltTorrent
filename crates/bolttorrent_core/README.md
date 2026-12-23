# The core: where things are

The torrent engine of BoltTorrent, without a window. Two sessions of `librqbit` run side by side: **Intake**, the regular
network's downloads, and **Air**, seeding through one adapter (a VPN) and through nothing else.

`Engine` (`src/engine.rs`) is what other crates call. A command returns an `Answer`: it is under way at once, on the engine's
runtime, and goes on to its end also when nobody waits. `Shared`, behind it, is the state and the work. Each file of
`src/engine/` holds one subject, its public calls and its work together; the head of `engine.rs` says a line about each.

## Find the place

| To change | Look in |
| --- | --- |
| the kill switch, when a session starts, stops or restarts | `engine/supervisor.rs`, `adapter.rs` |
| what a session is started with: port, DHT, proxy, encryption | `engine/sessions.rs`; I2P `engine/i2p_api.rs`; Advanced options `engine/session_ctl.rs` |
| the network settings of the window | `engine/network.rs`; other settings `engine/options.rs`, limits `engine/limits_api.rs` |
| what happens once a second | `engine/tick.rs` (`tick`, `collect`) |
| which torrents run | `engine/queue.rs` (`reconcile`); seeding places `engine/rotation.rs`, `rotation.rs`; share limits `share.rs` |
| the order of checks | `engine/check_queue.rs`; a recheck `engine/recheck.rs`, of chosen files `engine/file_check.rs` |
| a row of the list | `engine/snapshot.rs` (`row_of_record`, `row_in_session`), its type in `status.rs` |
| adding: links, magnets, .torrent files | `engine/sources.rs`, then `engine/add.rs`; folders and categories `engine/placing.rs`, `adding.rs` |
| the start of a long list | `engine/load.rs`; one torrent on its way into its session `engine/attach.rs` |
| removing, and bringing back | `engine/remove.rs`, `engine/undo.rs`; many at once `engine/batch.rs` |
| the peers a torrent remembers, and over which way to the network they may be called | `engine/peer_memory.rs`; the calls `librqbit::peer_book` |
| trackers; peers, bans, web seeds | `engine/trackers.rs`; `engine/peers.rs` |
| the choice of files | `engine/file_list.rs`; deleting some of them from the disk `engine/drop_files.rs` |
| moving files | `engine/moves.rs`; finished downloads that wait `engine/moves/waiting.rs`; file by file `engine/moves/files.rs`; the journal `engine/moves/journal.rs` |
| whose a file is (Air's are never a download's) | `engine/paths.rs` |
| what is on the disk of a download | `disk.rs` (`DiskLayout`): names and endings `disk/naming.rs`, drives `disk/volume.rs`, reading and writing `disk/storage.rs` |
| `seeds.json` and what it holds | `store.rs` (`Seed`, `EngineSettings`) |
| charts, days, events | `telemetry.rs`, `trend.rs` |
| the journal of torrents and peers | `engine/journal_api.rs` |
| files from ordinary links | `engine/direct.rs`, `direct.rs` |
| taking torrents over from qBittorrent | `qb_import.rs`; settings and torrents of a copy `engine/carry.rs` |

## Locks

| Lock | What it protects |
| --- | --- |
| `op_lock` | The order of everything that changes the list or the sessions: one command at a time, and the tick between them. Held over `await`. `lock_open` takes it unless the engine is stopping, `my_turn` for a command that waits in line |
| `options_lock` | One change of the engine options at a time, the download of a blocklist included, so that it never holds up `op_lock` |
| `moves_in_flight` | Read while files move or are deleted; the shutdown takes it for writing and so waits for them |
| `view` | The sessions, the adapter's state. Changed only with `op_lock` held |
| `store` | The list and the settings (`seeds.json`) |
| `metadata`, `seed_errors`, `telemetry` and the rest | A piece of state each, held for a moment, never over `await` |

The order in which several are taken stands above `struct Shared`. Two traps:

* a guard taken inside a struct literal or a `match` lives to the end of the whole expression: take it in a `let` before;
* slow work (hashing, copying, the network) goes on without `op_lock`, and what it found is checked again once the lock is back,
  as `create_torrent` and `move_storage` do. A lost adapter does not wait for the lock: `cut_off`.

## What must hold

* **Air never leaks.** Its session is bound to the adapter, and everything it asks (names, trackers, .torrent links) goes through
  that session. Its files are never renamed, moved or deleted.
* **A change is saved or taken back.** `edit_settings` and `edit_seed` do it: change, save, and the old value again when the save
  fails. `finish_action` ends a command: counters, queue, save, snapshot.
* **`seeds.json` is flushed before it takes the old one's place** (`write_atomic`), and it is what decides after a cut-off move:
  the journal (`moves/journal.rs`) is written before the first file moves and deleted after the list is saved.
* A new field of a saved record has `#[serde(default)]`; a saved field is never renamed.

Tests of a file are at its end or in `<name>/tests.rs`; those that need whole sessions are in `tests/`.
