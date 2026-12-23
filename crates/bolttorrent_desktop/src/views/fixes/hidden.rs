//! The troubles the user hid, and where a trouble leads.

use super::*;

impl AppModel {
    /// «Скрыть»: the trouble leaves the badge, and the toast brings it back.
    pub fn hide_fix(&mut self, mute: String, cx: &mut Context<Self>) {
        if self.prefs.hidden_fixes.contains(&mute) {
            return;
        }
        self.prefs.hidden_fixes.push(mute.clone());
        self.save_hidden_fixes(cx);
        let back = ToastAction::new(L("Bring back", "Вернуть"), move |m, cx| {
            m.show_fix(&mute, cx);
        });
        let text = if for_good(self.prefs.hidden_fixes.last().map_or("", String::as_str)) {
            L(
                "Hidden: this tracker is no longer counted",
                "Скрыто: этот трекер больше не считается ошибкой",
            )
        } else {
            L(
                "Hidden until it is mended and happens again",
                "Скрыто, пока не починится и не случится снова",
            )
        };
        self.toast(text, ToastTone::Info, Some(8), Some(back), cx);
        cx.notify();
    }

    /// A torrent named somewhere else (a trouble, the journal, Statistics): its tab, its row,
    /// its details. Nothing happens to one that is no longer in the list.
    pub fn show_torrent(&mut self, hash: &str, cx: &mut Context<Self>) {
        if let Some(net) = self.torrent(hash).map(|t| t.kind) {
            self.show_torrent_of(net, hash.to_owned(), cx);
        }
    }

    pub(super) fn show_torrent_of(&mut self, net: Kind, hash: String, cx: &mut Context<Self>) {
        if self.stats_open || (!self.merged() && self.mode != net) {
            self.set_mode(net, cx);
        }
        self.open_details(Some(hash), None, cx);
    }

    /// «Вернуть»: the trouble counts again.
    pub fn show_fix(&mut self, mute: &str, cx: &mut Context<Self>) {
        let n = self.prefs.hidden_fixes.len();
        self.prefs.hidden_fixes.retain(|x| x != mute);
        if self.prefs.hidden_fixes.len() != n {
            self.save_hidden_fixes(cx);
            cx.notify();
        }
    }

    /// The list with its hidden part unfolded, even with nothing else in it.
    pub fn open_hidden_fixes(&mut self, cx: &mut Context<Self>) {
        self.fixes_open = !hidden(self).is_empty();
        self.fixes_hidden = self.fixes_open;
        cx.notify();
    }

    /// Forgets the hidden troubles that were mended (after each snapshot).
    pub fn settle_hidden_fixes(&mut self) {
        if self.prefs.hidden_fixes.iter().all(|x| for_good(x))
            || crate::model::unix_now().saturating_sub(self.run_unix) < SETTLE_SECS
        {
            return;
        }
        let now: HashSet<String> = of_with(self, &HashMap::new())
            .into_iter()
            .map(|x| x.mute)
            .collect();
        let n = self.prefs.hidden_fixes.len();
        self.prefs
            .hidden_fixes
            .retain(|x| for_good(x) || now.contains(x));
        if self.prefs.hidden_fixes.len() != n {
            let _ = self.write_hidden_fixes();
        }
    }

    fn save_hidden_fixes(&mut self, cx: &mut Context<Self>) {
        let saved = self.write_hidden_fixes();
        self.prefs_saved(saved, cx);
    }
}
