//! The user's arrangement of the window: which panels show, where they dock and how big they
//! are, the order and widths of the table's columns, the order of Tablo's tiles, the windows
//! that were taken out of the main one. Saved in `window.json` under `"layout"`; Settings →
//! «Раскладка» and the panels themselves (drag, resize, right-click) change it through
//! `AppModel::set_layout`.
//!
//! Every field has a default, and each is read on its own: an older, newer or hand-edited file
//! loses only the values it got wrong. Lists skip names they do not know.
//!
//! In `layout/`: `columns` (every column there is), `classic`, `tablo`, `lists` (the orders of files and
//! trackers), `windows`.

mod columns;
mod classic;
mod tablo;
mod lists;
mod windows;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    api::Kind,
    i18n::L,
    model::{Order, PaneTab, ViewMode},
};

pub use columns::{Column, resized, COL_GAP, COL_PAD, NAME_MIN};
use columns::{Divider, COL_MAX, NAME_FAIR, NAME_WIDE};
pub use classic::{
    ClassicLayout, GroupBy, PaneDock, RowOpen, Section, StatusItem, Tool, PANE_H, PANE_MIN, PANE_W,
    PANE_W_MIN, SIDE_MAX, SIDE_MIN, SIDE_W, SPEED_H, SPEED_MAX, SPEED_MIN,
};
pub use tablo::{
    InspectorDock, ListTable, TabloLayout, Tile, INSPECTOR_MAX, INSPECTOR_MIN, INSPECTOR_NARROW,
    INSPECTOR_W, LIST_MIN,
};
pub use lists::{FileKey, FileOrder, TrackerKey, TrackerOrder};
pub use windows::{Panel, Windows};

// ---- reading leniently ----------------------------------------------------------------------

fn object(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// `m[k]` into `slot` when it reads as a `T`; else `slot` keeps its default.
fn pick<T: DeserializeOwned>(m: &Map<String, Value>, k: &str, slot: &mut T) {
    if let Some(x) = m.get(k).and_then(|v| T::deserialize(v).ok()) {
        *slot = x;
    }
}

/// A list of names: the ones it knows, in their order.
fn pick_list<T: DeserializeOwned>(m: &Map<String, Value>, k: &str, slot: &mut Vec<T>) {
    if let Some(Value::Array(a)) = m.get(k) {
        *slot = a.iter().filter_map(|v| T::deserialize(v).ok()).collect();
    }
}

/// A finite number, or the default.
fn pick_f32(m: &Map<String, Value>, k: &str, slot: &mut f32) {
    if let Some(x) = m.get(k).and_then(Value::as_f64).filter(|x| x.is_finite()) {
        *slot = x as f32;
    }
}

/// The widths of a table's columns: those it knows, with a number.
fn pick_widths(m: &Map<String, Value>) -> BTreeMap<Column, f32> {
    let Some(Value::Object(w)) = m.get("widths") else {
        return BTreeMap::new();
    };
    w.iter()
        .filter_map(|(k, v)| {
            let c = Column::deserialize(Value::String(k.clone())).ok()?;
            let x = v.as_f64().filter(|x| x.is_finite())?;
            Some((c, x as f32))
        })
        .collect()
}

/// A saved table lists every column it knew: one of `extra` that came since waits in the menu,
/// as it does in a new layout.
fn hide_new(m: &Map<String, Value>, extra: &[Column], hidden: &mut Vec<Column>) {
    for c in extra {
        let name = serde_json::to_value(c).unwrap_or_default();
        let knew = matches!(m.get("columns"), Some(Value::Array(a)) if a.contains(&name));
        if !knew && !hidden.contains(c) {
            hidden.push(*c);
        }
    }
}

/// Every item of `all` once: those of `order` first, in their order, then the missing ones
/// where the default order has them.
fn complete<T: Copy + PartialEq>(order: &mut Vec<T>, all: &[T]) {
    let mut seen = Vec::with_capacity(all.len());
    order.retain(|x| {
        let fresh = all.contains(x) && !seen.contains(x);
        seen.push(*x);
        fresh
    });
    for (i, x) in all.iter().enumerate() {
        if !order.contains(x) {
            // After the item that comes before it by default, else at the front.
            let at = all[..i]
                .iter()
                .rev()
                .find_map(|prev| order.iter().position(|o| o == prev))
                .map_or(0, |p| p + 1);
            order.insert(at, *x);
        }
    }
}

fn dedup<T: PartialEq>(v: &mut Vec<T>) {
    let mut i = 0;
    while i < v.len() {
        if v[..i].contains(&v[i]) {
            v.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Moves `x` to stand before (`after == false`) or after `target`; `None`: to the end.
fn move_in<T: Copy + PartialEq>(order: &mut Vec<T>, x: T, target: Option<T>, after: bool) {
    if target == Some(x) {
        return;
    }
    order.retain(|o| *o != x);
    let at = match target.and_then(|t| order.iter().position(|o| *o == t)) {
        Some(i) if after => i + 1,
        Some(i) => i,
        None => order.len(),
    };
    order.insert(at, x);
}

fn toggle<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if let Some(i) = v.iter().position(|o| *o == x) {
        v.remove(i);
    } else {
        v.push(x);
    }
}

// ---- all of it --------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct Layout {
    pub classic: ClassicLayout,
    pub tablo: TabloLayout,
    pub windows: Windows,
    /// The title bar's tabs: order, names, merged, Statistics hidden (`tabs.rs`).
    pub tabs: crate::tabs::Tabs,
    /// The order of a torrent's file list, in both looks.
    pub files: FileOrder,
    /// The order of Classic's table of a torrent's trackers.
    pub trackers: TrackerOrder,
}

impl From<Value> for Layout {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut l = Self::default();
        pick(&m, "classic", &mut l.classic);
        pick(&m, "tablo", &mut l.tablo);
        pick(&m, "windows", &mut l.windows);
        pick(&m, "tabs", &mut l.tabs);
        pick(&m, "files", &mut l.files);
        pick(&m, "trackers", &mut l.trackers);
        l
    }
}

/// `--layout`: `default`, or a file with a layout object (or a whole window.json, whose
/// "layout" is taken). A file that cannot be read says so and gives the default.
pub fn from_arg(arg: &str) -> Layout {
    if arg == "default" {
        return Layout::default();
    }
    match std::fs::read_to_string(arg) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(mut m)) if m.contains_key("layout") => {
                Layout::from(m.remove("layout").unwrap_or_default())
            }
            Ok(v) => Layout::from(v),
            Err(e) => {
                eprintln!("{arg} is not JSON ({e}); the default layout is used");
                Layout::default()
            }
        },
        Err(e) => {
            eprintln!("Could not read {arg} ({e}); the default layout is used");
            Layout::default()
        }
    }
}

impl Layout {
    /// The arrangement without the windows' places: «Сбросить раскладку» keeps those.
    pub fn reset(&self) -> Layout {
        Layout {
            windows: self.windows.clone(),
            ..Layout::default()
        }
    }
}
