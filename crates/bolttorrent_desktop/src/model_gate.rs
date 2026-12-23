//! Where the add dialog stands (`AppModel::gate`): over the main window, or in a small window of
//! its own (`views::add_window`) when a link is opened while BoltTorrent is in the tray (issue #58).
//! It is settled as the dialog opens, and kept: a window does not jump from under the pointer when
//! the main one comes up beside it.

use gpui_kit::{App, Context, EventEmitter};

use crate::{
    model::{AppModel, source_of},
    views::mini,
};

/// The add dialog has a window of its own, and something came for it: it comes to the front.
pub struct RaiseGate;

#[cfg(test)]
thread_local! {
    /// What the notifications of a test said.
    pub static TOLD: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl EventEmitter<RaiseGate> for AppModel {}

impl AppModel {
    /// The add dialog lies over the main window.
    pub fn gate_here(&self) -> bool {
        self.gate.is_some() && !self.gate_apart
    }

    /// The main window is in the tray and need not come up for an add dialog. It has to when it is
    /// locked (the password comes first), and while it waits to be told how to look.
    pub fn main_away(&self, cx: &App) -> bool {
        mini::main_in_tray(cx)
            && !self.win.locked
            && !self.picking_look
            && self.prefs.look.is_some()
    }

    /// Something comes to the add dialog: `fresh`, it opens for it. One left open in a window that
    /// went into the tray comes out of there.
    pub(crate) fn place_gate(&mut self, fresh: bool, cx: &mut Context<Self>) {
        let away = self.main_away(cx);
        if fresh || away {
            self.gate_apart = away;
        }
        if self.gate_apart {
            cx.emit(RaiseGate);
        }
    }

    /// BoltTorrent was opened with these files and links. The main window comes up for them, unless
    /// it is in the tray: then the dialog has a window of its own, and what is added without
    /// asking is told in a notification.
    pub fn opened_with(&mut self, items: &[String], cx: &mut Context<Self>) {
        let apart = self.main_away(cx) && items.iter().any(|s| source_of(s).is_some());
        self.take_incoming(items, cx);
        if !apart {
            cx.defer(mini::show_main);
        }
    }

    /// Says it in a notification of the system while there is no window to read it in.
    pub fn tell_unseen(&self, text: &str) {
        if !self.shown {
            #[cfg(test)]
            TOLD.with_borrow_mut(|told| told.push(text.to_owned()));
            self.backend().tell(text.to_owned());
        }
    }
}
