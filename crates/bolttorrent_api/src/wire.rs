//! The window's calls over a network: one list of them, from which come both the server's end
//! (`answer`) and the window's (`remote`). Arguments and answers are JSON, as the Web UI's own.

use serde::{Deserialize, Serialize};

use super::*;

/// Every call of [`Backend`] that goes to the server as it is. `Remote` would not compile with
/// one missing or different, so the list cannot fall behind the trait.
macro_rules! calls {
    ($make:ident) => {
        $make! {
            snapshot() -> [Snapshot];
            history(span[ChartSpan]) -> [History];
            window(span[ChartSpan], from_unix[u64], to_unix[u64]) -> [Vec<WindowShare>];
            engine_events() -> [Journal];
            hide_events(ids[Vec<u64>], hidden[bool]) -> [u64];
            daily() -> [DailyHistory];
            files(hash[&str]) -> [Vec<FileRow>];
            haves(hash[&str]) -> [Haves];
            minutes(hash[&str]) -> [Vec<u64>];
            upload_days(hash[&str]) -> [UploadDays];
            preview(source[Source], air_folder[Option<String>], kind[Kind]) -> [Preview];
            add(req[AddRequest]) -> [String];
            set_paused(hashes[Vec<String>], paused[bool]) -> [Batch];
            seed_past_limits(hashes[Vec<String>]) -> [Batch];
            pause_all(kind[Option<Kind>], paused[bool]) -> [Batch];
            recheck(hash[&str]) -> [()];
            recheck_many(hashes[Vec<String>]) -> [Batch];
            check_first(hashes[Vec<String>]) -> [()];
            completion_report(hashes[Vec<String>]) -> [Vec<CompleteReport>];
            mark_complete(hashes[Vec<String>]) -> [Batch];
            remove_many(hashes[Vec<String>], delete_files[bool]) -> [Batch];
            set_files(hash[&str], files[Vec<u32>]) -> [()];
            move_in_queue(hash[&str], pos[u32]) -> [()];
            set_ratio(hash[&str], ratio[Option<f32>]) -> [()];
            set_speed_mode(mode[SpeedMode]) -> [()];
            set_max_active(n[u32]) -> [()];
            set_default_ratio(ratio[Option<f32>]) -> [()];
            peers(hash[&str]) -> [Vec<PeerDetail>];
            session_stats() -> [SessionStats];
            set_limits(upload_kib[Option<u32>], download_kib[Option<u32>]) -> [()];
            set_normal_limits(upload_kib[Option<u32>], download_kib[Option<u32>]) -> [()];
            set_network(kind[Kind], net[NetworkSettings]) -> [()];
            add_peers(hash[&str], peers[Vec<String>]) -> [u32];
            create_torrent(req[CreateRequest]) -> [Created];
            create_progress() -> [Option<(u64, u64)>];
            cancel_create() -> [()];
            logs() -> [Vec<LogLine>];
            app_settings() -> [AppSettings];
            set_app_settings(s[AppSettings]) -> [()];
            edit_app_settings(base[AppSettings], next[AppSettings]) -> [()];
            free_space(path[&str]) -> [Option<u64>];
            already_there(folder[String], files[Vec<(u32, Vec<String>)>], ending[String]) -> [Vec<(u32, u64)>];
            cancel_after_done() -> [()];
            set_torrent_limits(hash[&str], up_kib[Option<u32>], down_kib[Option<u32>], peer_limit[Option<u32>]) -> [()];
            set_file_priority(hash[&str], indices[Vec<u32>], priority[Priority]) -> [()];
            file_deletion(hash[&str], indices[Vec<u32>]) -> [FileDeletion];
            delete_files(hash[&str], indices[Vec<u32>]) -> [DeletedFiles];
            trackers(hash[&str]) -> [Vec<TrackerRow>];
            add_trackers(hash[&str], urls[Vec<String>]) -> [()];
            remove_tracker(hash[&str], id[u64]) -> [RemovedTracker];
            restore_tracker(hash[&str], tracker[RemovedTracker]) -> [()];
            replace_trackers(hashes[Vec<String>], from[String], to[String]) -> [TrackerReplace];
            reannounce(hash[&str]) -> [()];
            search_dht(hash[&str]) -> [DhtSearch];
            torrent_log(hash[&str], peer[Option<String>], after[Option<u64>]) -> [Vec<JournalLine>];
            move_storage(hash[&str], folder[String]) -> [()];
            look_at_folder(hash[&str], folder[String]) -> [FolderLook];
            use_folder(hash[&str], folder[String]) -> [FoundFiles];
            download_rest(hash[&str]) -> [()];
            set_forced(hash[&str], forced[bool]) -> [()];
            set_torrent_meta(hash[&str], name[Option<String>], category[Option<String>], tags[Vec<String>]) -> [()];
            set_torrents_meta(edits[Vec<TorrentMeta>]) -> [Batch];
            torrent_info(hash[&str]) -> [TorrentInfo];
            magnet_link(hash[&str]) -> [String];
            set_engine_options(o[EngineOptions]) -> [()];
            set_categories(categories[Vec<Category>]) -> [()];
            rename_category(from[&str], to[&str]) -> [()];
            restore_categories(categories[Vec<Category>], filed[Vec<Filed>]) -> [()];
            ban_peer(addr[&str]) -> [()];
            set_encryption(kind[Kind], mode[Encryption]) -> [()];
            set_super_seeding(hash[&str], on[bool]) -> [()];
            set_ports(air[Option<u16>], intake[Option<u16>]) -> [()];
            adapters() -> [Vec<AdapterInfo>];
            set_air_adapter(name[Option<String>]) -> [()];
            set_intake_adapter(name[Option<String>]) -> [()];
            unban_peer(ip[&str]) -> [()];
            qb_look() -> [QbLook];
            qb_import(stopped[bool]) -> [QbImported];
            backup_export(to[PathBuf], parts[BackupParts], secrets[bool]) -> [BackupMade];
            backup_look(file[PathBuf], folders[Vec<(String, PathBuf)>]) -> [BackupLook];
            backup_import(file[PathBuf], fingerprint[String], take[BackupTake]) -> [BackupDone];
            rss_feeds() -> [Vec<RssFeed>];
            rss_add_feed(url[String], name[Option<String>]) -> [String];
            rss_remove_feed(id[&str]) -> [()];
            rss_set_feed(id[&str], name[String], enabled[bool]) -> [()];
            rss_refresh(id[Option<String>]) -> [()];
            rss_items(feed_id[Option<String>]) -> [Vec<RssItem>];
            rss_rules() -> [Vec<RssRule>];
            rss_test_rule(rule[RssRule]) -> [Vec<String>];
            indexers() -> [Vec<Indexer>];
            set_indexers(indexers[Vec<Indexer>]) -> [()];
            search(query[String], category[Option<String>]) -> [SearchResponse];
            associations() -> [Associations];
            set_associations(a[Associations]) -> [()];
            achievements() -> [Vec<AwardState>];
            achievements_seen(awards[Vec<Award>]) -> [()];
            achievements_opened() -> [()];
            piece_availability(hash[&str]) -> [Vec<u32>];
            web_seeds(hash[&str]) -> [Vec<HttpSource>];
            set_web_seeds(hash[&str], urls[Vec<HttpSource>]) -> [()];
            net_extras() -> [NetExtrasView];
            set_net_extras(settings[NetExtras]) -> [()];
            set_sequential(hash[&str], on[bool]) -> [()];
            set_first_last_pieces(hash[&str], on[bool]) -> [()];
            rename_path(hash[&str], from[Vec<String>], new_name[String]) -> [()];
            set_disk_options(preallocate[bool], incomplete_folder[Option<String>], incomplete_ext[bool], move_completed_files[bool]) -> [()];
            set_incomplete_suffix(suffix[String]) -> [()];
            set_share_settings(share[ShareSettings]) -> [()];
            would_remove(limits[ShareTry]) -> [Vec<(String, bool)>];
            keep_at_limit(hashes[Vec<String>]) -> [()];
            set_peer_rules(rules[PeerRules]) -> [()];
            set_alt_limits(up_kib[Option<u32>], down_kib[Option<u32>]) -> [()];
            set_share_limits(hash[&str], limits[SeedLimits]) -> [()];
            set_adding(adding[AddingSettings]) -> [()];
            set_auto_tmm(hash[&str], on[bool]) -> [()];
            webui() -> [WebUiView];
            pause_session(kind[Option<Kind>], paused[bool]) -> [usize];
            set_engine_behaviour(behaviour[EngineBehaviour]) -> [()];
            alerts() -> [Alerts];
            set_alerts(alerts[Alerts], password[Option<String>]) -> [()];
            send_test_mail(mail[Mail], password[Option<String>]) -> [String];
            rss_options() -> [RssOptions];
            set_rss_options(options[RssOptions]) -> [()];
            rss_folders() -> [Vec<String>];
            rss_feed_op(op[FeedOp]) -> [()];
            rss_rules_to_qb(rules[Vec<RssRule>]) -> [String];
            rss_rules_from_qb(json[String]) -> [Vec<RssRule>];
            search_plugins(fresh_python[bool]) -> [PluginsView];
            set_plugin_settings(s[PluginSettings]) -> [()];
            set_plugin_enabled(id[&str], on[bool]) -> [()];
            install_plugin(source[String]) -> [SearchPlugin];
            uninstall_plugin(id[&str]) -> [()];
            update_plugins() -> [Vec<PluginUpdated>];
            plugin_search_start(query[String], category[String]) -> [u64];
            plugin_search_poll(job[u64], from[usize]) -> [PluginSearchPage];
            plugin_search_stop(job[u64]) -> [()];
            plugin_download(plugin[&str], url[&str]) -> [String];
            search_session() -> [SearchSession];
            set_search_session(s[SearchSession]) -> [()];
            i2p() -> [I2pView];
            set_i2p(settings[I2pSettings]) -> [()];
            check_update() -> [()];
            download_update() -> [()];
            cancel_update() -> [()];
            install_update(minimized[bool]) -> [()];
        }
    };
}
pub(crate) use calls;

/// The type of an argument as it is received, and the argument as the call takes it.
macro_rules! owned {
    (&str) => { String };
    ($t:ty) => { $t };
}
macro_rules! lend {
    ($v:ident, &str) => { &$v };
    ($v:ident, $t:ty) => { $v };
}

macro_rules! answers {
    ($($name:ident($($arg:ident[$($t:tt)*]),*) -> [$r:ty];)*) => {
        /// Makes the call `name` with its arguments; the answer is JSON too. A list always
        /// starts with a zero, so that one without arguments is a list as well.
        pub fn answer(backend: &dyn Backend, name: &str, args: &[u8]) -> Call<Vec<u8>> {
            match name {
                "set_webui" => set_webui(backend, args),
                "rss_set_rules" => rss_set_rules(backend, args),
                $(stringify!($name) => {
                    let args: Result<(u8, $(owned!($($t)*),)*), _> = serde_json::from_slice(args);
                    let (_, $($arg,)*) = match args {
                        Ok(args) => args,
                        Err(e) => return ready(Err(anyhow::anyhow!("{name}: {e}"))),
                    };
                    let call = backend.$name($(lend!($arg, $($t)*)),*);
                    Box::pin(async move { Ok(serde_json::to_vec(&call.await?)?) })
                })*
                _ => ready(Err(anyhow::anyhow!("There is no call {name}"))),
            }
        }
    };
}
calls!(answers);

/// The new DynDNS password beside the settings: they never write it out themselves.
pub type WebUiChange = (WebUiSettings, Option<String>, String);
/// Each rule with its `take_state`, which is never written out either.
pub type RuleChange = Vec<(RssRule, bool)>;

fn set_webui(backend: &dyn Backend, args: &[u8]) -> Call<Vec<u8>> {
    let (mut settings, password, dyndns): WebUiChange = match serde_json::from_slice(args) {
        Ok(args) => args,
        Err(e) => return ready(Err(anyhow::anyhow!("set_webui: {e}"))),
    };
    settings.dyndns_password = dyndns;
    let call = backend.set_webui(settings, password);
    Box::pin(async move { Ok(serde_json::to_vec(&call.await?)?) })
}

fn rss_set_rules(backend: &dyn Backend, args: &[u8]) -> Call<Vec<u8>> {
    let rules: RuleChange = match serde_json::from_slice(args) {
        Ok(rules) => rules,
        Err(e) => return ready(Err(anyhow::anyhow!("rss_set_rules: {e}"))),
    };
    let rules = rules
        .into_iter()
        .map(|(mut rule, take_state)| {
            rule.take_state = take_state;
            rule
        })
        .collect();
    let call = backend.rss_set_rules(rules);
    Box::pin(async move { Ok(serde_json::to_vec(&call.await?)?) })
}

/// What the window asks at once, without waiting for an answer: it comes along with the news.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Now {
    pub air_paused: bool,
    pub intake_paused: bool,
    pub moves_running: bool,
    pub busy: bool,
    pub qb_progress: Option<(usize, usize)>,
    pub update: UpdateView,
    pub damaged_settings: Option<String>,
}

impl Now {
    pub fn of(b: &dyn Backend) -> Self {
        Self {
            air_paused: b.session_paused(Some(Kind::Air)),
            intake_paused: b.session_paused(Some(Kind::Intake)),
            moves_running: b.moves_running(),
            busy: b.busy(),
            qb_progress: b.qb_progress(),
            update: b.update_view(),
            damaged_settings: b.damaged_settings(),
        }
    }
}

/// What a window asks for news with.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ear {
    /// The window's own name, made up when its page opens.
    pub client: String,
    /// The batch it received last; another number than the server's means that one was lost.
    pub got: u64,
}

/// The news since the last batch.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct News {
    pub batch: u64,
    /// The server did not know this window (any more): what happened in between is lost.
    pub fresh: bool,
    pub events: Vec<BackendEvent>,
    /// The app's settings were changed by somebody else.
    pub settings_changed: bool,
    /// The settings of a file were brought in: `window.json` changed too.
    pub settings_imported: bool,
    pub snapshot: Option<SnapshotStep>,
    pub now: Now,
}

/// A snapshot as its difference from the one before: a list of thousands of torrents, of which
/// a few move data, is a few kilobytes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapshotStep {
    /// Everything but the torrents.
    pub rest: Snapshot,
    /// For each torrent now: its place in the list before, or None for a new one. None: the same
    /// torrents in the same order.
    pub places: Option<Vec<Option<u32>>>,
    /// New and changed torrents by their place now.
    pub changed: Vec<(u32, Torrent)>,
}

impl SnapshotStep {
    pub fn between(before: Option<&Snapshot>, now: &Snapshot) -> Self {
        let old: &[Torrent] = before.map_or(&[], |s| &s.torrents);
        let id = |t: &Torrent| (t.kind, t.info_hash.clone());
        let same = before.is_some()
            && old.len() == now.torrents.len()
            && old
                .iter()
                .zip(&now.torrents)
                .all(|(a, b)| a.kind == b.kind && a.info_hash == b.info_hash);
        let places = (!same).then(|| {
            let at: std::collections::HashMap<_, _> =
                old.iter().enumerate().map(|(i, t)| (id(t), i as u32)).collect();
            now.torrents.iter().map(|t| at.get(&id(t)).copied()).collect::<Vec<_>>()
        });
        let changed = now
            .torrents
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                let was = match &places {
                    Some(p) => p[*i].map(|at| &old[at as usize]),
                    None => Some(&old[*i]),
                };
                was != Some(*t)
            })
            .map(|(i, t)| (i as u32, t.clone()))
            .collect();
        Self {
            rest: now.without_torrents(),
            places,
            changed,
        }
    }

    /// The snapshot again; None when the step is not one from `before`.
    pub fn onto(self, before: Option<&Snapshot>) -> Option<Snapshot> {
        let old: &[Torrent] = before.map_or(&[], |s| &s.torrents);
        let mut changed = self.changed.into_iter().peekable();
        let count = self.places.as_ref().map_or(old.len(), Vec::len);
        let mut torrents = Vec::with_capacity(count);
        for i in 0..count {
            let new = changed.next_if(|(at, _)| *at as usize == i).map(|(_, t)| t);
            let was = || match &self.places {
                Some(p) => old.get(p[i]? as usize),
                None => old.get(i),
            };
            torrents.push(match new {
                Some(t) => t,
                None => was()?.clone(),
            });
        }
        changed.next().is_none().then_some(Snapshot { torrents, ..self.rest })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn torrent(hash: &str, up: u64) -> Torrent {
        let row = bolttorrent_core::TorrentRow {
            info_hash: hash.into(),
            up_speed_bps: up,
            ..Default::default()
        };
        crate::live::torrent(&row, "video")
    }

    fn snapshot(list: &[(&str, u64)]) -> Snapshot {
        let empty = bolttorrent_core::Snapshot::empty("no adapter");
        let mut s = crate::live::convert_snapshot(&empty, 0, (true, false), "VPN", |_| "video");
        s.torrents = list.iter().map(|(h, up)| torrent(h, *up)).collect();
        s
    }

    #[test]
    fn a_step_carries_what_changed_and_nothing_else() {
        let steps = [
            (vec![("a", 1), ("b", 2), ("c", 3)], 3),
            (vec![("a", 1), ("b", 5), ("c", 3)], 1),
            (vec![("c", 3), ("d", 4), ("a", 9)], 2),
            (vec![("a", 9)], 0),
            (vec![], 0),
        ];
        let mut before: Option<Snapshot> = None;
        for (list, sent) in steps {
            let now = snapshot(&list);
            let step = SnapshotStep::between(before.as_ref(), &now);
            assert_eq!(step.changed.len(), sent, "{list:?}");
            let json = serde_json::to_vec(&step).unwrap();
            let step: SnapshotStep = serde_json::from_slice(&json).unwrap();
            let got = step.onto(before.as_ref()).unwrap();
            assert_eq!(got, now);
            before = Some(now);
        }
    }

    #[test]
    fn a_step_from_another_snapshot_is_refused() {
        let (a, b) = (snapshot(&[("a", 1), ("b", 2)]), snapshot(&[("a", 1), ("b", 3)]));
        assert!(SnapshotStep::between(Some(&a), &b).onto(None).is_none());
    }
}
