//! What the RSS window does: loads, downloads, refreshes, adds, renames, moves and removes feeds.

use super::*;
use crate::views::after::After as _;

/// How long «Вернуть» is offered after a folder is removed.
pub(super) const UNDO_FOR: u32 = 6;

impl RssView {
    /// «Убрать папку»: the folder goes from the list at once and «Вернуть» is offered in a
    /// toast; it is removed for good when the toast has had its time. One at a time: a second
    /// folder removes the first now.
    pub(super) fn remove_folder(&mut self, path: String, cx: &mut Context<Self>) {
        if let Some((before, _)) = self.folder_going.take() {
            self.feed_op(FeedOp::RemoveFolder(before), cx);
        }
        self.goings += 1;
        let n = self.goings;
        let name = folder_name(&path).to_owned();
        self.folder_going = Some((path, n));
        let weak = cx.entity().downgrade();
        let back = ToastAction::new(L("Undo", "Вернуть"), move |_, cx| {
            let _ = weak.update(cx, |this, cx| {
                if this.folder_going.as_ref().is_some_and(|(_, k)| *k == n) {
                    this.folder_going = None;
                    cx.notify();
                }
            });
        });
        self.model.update(cx, |m, cx| {
            m.toast(
                Lf!(
                    "Folder \u{201c}{name}\u{201d} removed; its feeds moved up",
                    "Папка «{name}» убрана, её ленты поднялись выше",
                ),
                ToastTone::Info,
                Some(UNDO_FOR),
                Some(back),
                cx,
            );
        });
        cx.after_time(std::time::Duration::from_secs(u64::from(UNDO_FOR)), move |this, cx| {
            if let Some((path, _)) = this.folder_going.take_if(|(_, k)| *k == n) {
                this.feed_op(FeedOp::RemoveFolder(path), cx);
            }
        }).detach();
        cx.notify();
    }

    /// Runs an engine call; a failure is the model's toast. `then` gets the answer (None when
    /// it failed).
    pub(super) fn run<T: Send + 'static>(
        &mut self,
        what: impl Into<String>,
        call: Call<T>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Option<T>, &mut Context<Self>) + 'static,
    ) {
        let what = what.into();
        let task = self.model.update(cx, |m, cx| m.act(what, call, cx));
        cx.after(task, move |this, r, cx| {
            then(this, r, cx);
            cx.notify();
        });
    }

    pub(super) fn toast(&self, text: String, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.say(text, ToastTone::Ok, cx);
        });
    }

    pub(super) fn load(&mut self, cx: &mut Context<Self>) {
        let b = self.model.read(cx).backend();
        let era = self.era;
        let call: Call<(Vec<RssFeed>, Vec<RssItem>, Vec<String>)> = Box::pin(
            futures::future::try_join3(b.rss_feeds(), b.rss_items(None), b.rss_folders()),
        );
        self.run(
            L("Couldn't read the feeds", "Не удалось прочитать ленты"),
            call,
            cx,
            move |this, r, _| {
                if this.era != era {
                    return;
                }
                match r {
                    Some((feeds, items, folders)) => {
                        this.failed = false;
                        if this.folder.as_ref().is_some_and(|f| !folders.contains(f)) {
                            this.folder = None;
                        }
                        let old = this.feeds.replace(feeds).unwrap_or_default();
                        let new = this.feeds.as_deref().unwrap_or_default();
                        if let Some(rules) = &mut this.rules {
                            follow_feeds(rules, &old, new);
                        }
                        if let Some(d) = &mut this.draft {
                            follow_feeds(std::slice::from_mut(&mut d.rule), &old, new);
                            follow_feeds(d.base.as_mut_slice(), &old, new);
                        }
                        this.items = items;
                        this.items_rev += 1;
                        this.folders = folders;
                    }
                    None => this.failed = true,
                }
            },
        );
    }

    pub(super) fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.menus.close() || self.popup.take().is_some() {
            cx.notify();
            return;
        }
        self.confirm = None;
        self.model.update(cx, |m, cx| m.open_rss(false, cx));
    }

    /// To Intake: through the add dialog, which opens over this window, or at once (`now`, or when
    /// Settings → Downloads switched the dialog off).
    pub(super) fn download(&mut self, link: String, now: bool, cx: &mut Context<Self>) {
        self.confirm = None;
        let Some(source) = source_of(&link) else {
            self.model.update(cx, |m, cx| {
                m.say(no_source(), ToastTone::Error, cx);
            });
            return;
        };
        self.model.update(cx, |m, cx| {
            let direct = now
                || m.snap
                    .as_deref()
                    .is_some_and(|s| !s.settings.adding.show_dialog);
            if direct {
                crate::views::dialogs::quick::add_now(m, vec![source], cx);
            } else {
                // Over this window: closed, it gives the feeds back.
                m.open_gate(
                    Some(Gate {
                        kind: Kind::Intake,
                        source: Some(source),
                    }),
                    cx,
                );
            }
        });
    }

    pub(super) fn refresh(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.refreshing = Some(id.clone());
        let what = if id.is_some() {
            L("Couldn't refresh the feed", "Не удалось обновить ленту")
        } else {
            L("Couldn't refresh the feeds", "Не удалось обновить ленты")
        };
        let call = self.model.read(cx).backend().rss_refresh(id);
        self.run(what, call, cx, |this, _, _| this.refreshing = None);
        cx.notify();
    }

    pub(super) fn set_enabled(&mut self, id: String, enabled: bool, cx: &mut Context<Self>) {
        let Some(f) = self
            .feeds
            .as_mut()
            .and_then(|fs| fs.iter_mut().find(|f| f.id == id))
        else {
            return;
        };
        f.enabled = enabled;
        let name = f.name.clone();
        let what = Lf!("Couldn't change \u{201c}{name}\u{201d}", "Не удалось изменить «{name}»");
        let call = self
            .model
            .read(cx)
            .backend()
            .rss_set_feed(&id, name, enabled);
        self.run(what, call, cx, move |this, ok, _| {
            // Not saved: the tick goes back to what the engine has.
            if ok.is_none()
                && let Some(f) = this.feeds.iter_mut().flatten().find(|f| f.id == id)
            {
                f.enabled = !enabled;
            }
        });
        cx.notify();
    }

    pub(super) fn remove(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        self.confirm = None;
        let what = Lf!("Couldn't remove \u{201c}{name}\u{201d}", "Не удалось удалить «{name}»");
        let call = self.model.read(cx).backend().rss_remove_feed(&id);
        self.run(what, call, cx, move |this, ok, cx| {
            if ok.is_none() {
                return;
            }
            if this.feed.as_deref() == Some(id.as_str()) {
                this.feed = None;
            }
            this.toast(
                Lf!("Feed \u{201c}{name}\u{201d} removed", "Лента «{name}» удалена"),
                cx,
            );
        });
        cx.notify();
    }

    pub(super) fn submit_feed(&mut self, cx: &mut Context<Self>) {
        let Some(i) = &self.inputs else { return };
        let url = i.add_url.read(cx).value().trim().to_owned();
        if !is_feed_url(&url) {
            self.add_err = Some(bad_address().to_owned());
            self.focus_next = Some(Field::AddUrl);
            cx.notify();
            return;
        }
        self.add_err = None;
        self.adding = true;
        let call = self
            .model
            .read(cx)
            .backend()
            .rss_add_feed(url, None);
        self.run(
            L("Couldn't add the feed", "Не удалось добавить ленту"),
            call,
            cx,
            |this, id, cx| {
                this.adding = false;
                let Some(id) = id else { return };
                this.clear_add = true;
                this.add_open = false;
                this.focus_dialog = true;
                // a feed added while a folder is chosen goes into it
                if let Some(folder) = this.folder.take() {
                    this.feed_op(
                        FeedOp::MoveFeed {
                            id: id.clone(),
                            folder,
                            before: None,
                        },
                        cx,
                    );
                }
                this.feed = Some(id.clone());
                this.tab = Tab::Items;
                this.refresh(Some(id), cx);
            },
        );
        cx.notify();
    }

    /// A change of the list (folders, order, read marks); the list is read again after it.
    pub(super) fn feed_op(&mut self, op: FeedOp, cx: &mut Context<Self>) {
        let call = self.model.read(cx).backend().rss_feed_op(op);
        self.run(
            L(
                "Couldn't change the feed list",
                "Не удалось изменить список лент",
            ),
            call,
            cx,
            |this, _, cx| this.load(cx),
        );
    }

    pub(super) fn start_rename(&mut self, what: Renaming, cx: &mut Context<Self>) {
        let now = match &what {
            Renaming::Feed(id) => self
                .feeds
                .iter()
                .flatten()
                .find(|f| &f.id == id)
                .map(|f| f.name.clone())
                .unwrap_or_default(),
            Renaming::Folder(p) => folder_name(p).to_owned(),
            Renaming::Address(id) => self
                .feeds
                .iter()
                .flatten()
                .find(|f| &f.id == id)
                .map(|f| f.url.clone())
                .unwrap_or_default(),
        };
        self.renaming = Some(what);
        self.adding_folder = false;
        self.focus_next = Some(Field::Rename);
        self.pending_rename = Some(now);
        cx.notify();
    }

    pub(super) fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let (Some(what), Some(i)) = (self.renaming.take(), &self.inputs) else {
            return;
        };
        let name = i.rename.read(cx).value().trim().to_owned();
        match what {
            Renaming::Feed(id) => {
                let Some(f) = self.feeds.iter().flatten().find(|f| f.id == id).cloned() else {
                    return;
                };
                // an empty name gives the feed its own title back
                let call = self
                    .model
                    .read(cx)
                    .backend()
                    .rss_set_feed(&id, name, f.enabled);
                self.run(
                    L("Couldn't rename the feed", "Не удалось переименовать ленту"),
                    call,
                    cx,
                    |this, _, cx| this.load(cx),
                );
            }
            Renaming::Address(id) => {
                if !is_feed_url(&name) {
                    self.model.update(cx, |m, cx| {
                        m.say(bad_address(), ToastTone::Error, cx);
                    });
                    return;
                }
                let call = self.model.read(cx).backend().rss_set_feed_url(&id, name);
                self.run(
                    L("Couldn't change the address", "Не удалось изменить адрес"),
                    call,
                    cx,
                    |this, ok, cx| match ok {
                        Some(()) => this.refresh(Some(id), cx),
                        None => this.load(cx),
                    },
                );
            }
            Renaming::Folder(path) => {
                if name.is_empty() || name == folder_name(&path) {
                    cx.notify();
                    return;
                }
                if self.folder.as_deref() == Some(path.as_str()) {
                    self.folder = None;
                }
                self.feed_op(FeedOp::RenameFolder { path, name }, cx);
            }
        }
        cx.notify();
    }

    /// Esc in the rename box: the old name stays, the dialog takes the focus back.
    pub(super) fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        self.renaming = None;
        self.focus_dialog = true;
        cx.notify();
    }

    /// Esc in the new folder's box.
    pub(super) fn cancel_new_folder(&mut self, cx: &mut Context<Self>) {
        self.adding_folder = false;
        self.focus_dialog = true;
        cx.notify();
    }

    pub(super) fn commit_new_folder(&mut self, cx: &mut Context<Self>) {
        let Some(i) = &self.inputs else { return };
        let name = i
            .new_folder
            .read(cx)
            .value()
            .trim()
            .replace(['\\', '/'], " ");
        self.adding_folder = false;
        if name.trim().is_empty() {
            cx.notify();
            return;
        }
        // inside the chosen folder, if one is chosen
        let path = match &self.folder {
            Some(f) => format!("{f}{}{}", bolttorrent_services::FOLDER_SEP, name.trim()),
            None => name.trim().to_owned(),
        };
        self.clear_folder_box = true;
        self.feed_op(FeedOp::AddFolder(path), cx);
        cx.notify();
    }

    /// The feeds next to `id` in its folder, in order.
    fn siblings_of_feed(&self, id: &str) -> Vec<String> {
        let feeds = self.feeds.clone().unwrap_or_default();
        let Some(me) = feeds.iter().find(|f| f.id == id) else {
            return Vec::new();
        };
        feeds
            .iter()
            .filter(|f| f.folder == me.folder)
            .map(|f| f.id.clone())
            .collect()
    }

    /// Whether a feed can go up and down among the feeds of its folder.
    pub(super) fn feed_moves(&self, id: &str) -> (bool, bool) {
        let sib = self.siblings_of_feed(id);
        match sib.iter().position(|x| x == id) {
            Some(at) => (at > 0, at + 1 < sib.len()),
            None => (false, false),
        }
    }

    /// The folders next to `path` (the same parent), in order.
    fn siblings_of_folder(&self, path: &str) -> Vec<String> {
        let parent = |p: &str| {
            p.rsplit_once(bolttorrent_services::FOLDER_SEP)
                .map_or(String::new(), |(a, _)| a.to_owned())
        };
        let mine = parent(path);
        self.folders
            .iter()
            .filter(|f| parent(f) == mine)
            .cloned()
            .collect()
    }

    /// Whether a folder can go up and down among the folders next to it.
    pub(super) fn folder_moves(&self, path: &str) -> (bool, bool) {
        let sib = self.siblings_of_folder(path);
        match sib.iter().position(|x| x == path) {
            Some(at) => (at > 0, at + 1 < sib.len()),
            None => (false, false),
        }
    }

    /// Moves a feed one place up (`up`) or down among the feeds of its folder.
    pub(super) fn move_feed(&mut self, id: String, up: bool, cx: &mut Context<Self>) {
        let sib = self.siblings_of_feed(&id);
        let Some(at) = sib.iter().position(|x| *x == id) else {
            return;
        };
        let folder = self
            .feeds
            .iter()
            .flatten()
            .find(|f| f.id == id)
            .map(|f| f.folder.clone())
            .unwrap_or_default();
        let before = if up {
            if at == 0 {
                return;
            }
            Some(sib[at - 1].clone())
        } else {
            if at + 1 >= sib.len() {
                return;
            }
            sib.get(at + 2).cloned()
        };
        self.feed_op(FeedOp::MoveFeed { id, folder, before }, cx);
    }

    /// Moves a folder one place up or down among the folders next to it.
    pub(super) fn move_folder(&mut self, path: String, up: bool, cx: &mut Context<Self>) {
        let sib = self.siblings_of_folder(&path);
        let Some(at) = sib.iter().position(|x| *x == path) else {
            return;
        };
        let before = if up {
            if at == 0 {
                return;
            }
            Some(sib[at - 1].clone())
        } else {
            if at + 1 >= sib.len() {
                return;
            }
            sib.get(at + 2).cloned()
        };
        self.feed_op(FeedOp::MoveFolder { path, before }, cx);
    }

    /// Marks what is shown as read: the chosen feed, the chosen folder, or everything.
    pub(super) fn mark_shown_read(&mut self, cx: &mut Context<Self>) {
        let op = FeedOp::MarkRead {
            item: None,
            feed: self.feed.clone(),
            folder: if self.feed.is_none() {
                self.folder.clone()
            } else {
                None
            },
        };
        self.feed_op(op, cx);
    }

    pub(super) fn mark_item_read(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(it) = self.items.iter_mut().find(|x| x.id == id) {
            if it.read {
                return;
            }
            it.read = true;
            self.items_rev += 1;
        }
        self.feed_op(
            FeedOp::MarkRead {
                item: Some(id.to_owned()),
                feed: None,
                folder: None,
            },
            cx,
        );
    }

    pub(super) fn copy_text(&mut self, text: String, toast: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.toast(toast, cx);
    }

    /// Opens an article's page in the browser and marks it read.
    pub(super) fn open_page(&mut self, item_id: String, url: String, cx: &mut Context<Self>) {
        open_web(&url, cx);
        self.mark_item_read(&item_id, cx);
    }

    pub(super) fn set_interval(&mut self, mins: u32, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.save_app_settings(
                L(
                    "Couldn't save the settings",
                    "Не удалось сохранить настройки",
                ),
                |a| a.rss_refresh_mins = mins,
                cx,
            );
        });
    }
}
