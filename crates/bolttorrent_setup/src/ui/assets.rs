//! The pictures the window draws, inside the exe: a few icons of the window's own set («with
//! icons», a line each, solid for what is on or ticked; MIT, `assets/LICENSE-with-icons.txt`, which
//! the payload carries next to the exes; written by `tools/icons/import_icons.py`) and the bolt of the
//! logo (written by `tools/brand/make.py`). GPUI Kit's own assets serve the rest (its controls).

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        &[$((concat!("setup/", $name, ".svg"), include_bytes!(concat!("../../assets/icons/", $name, ".svg")) as &[u8])),*]
    };
}

const OURS: &[(&str, &[u8])] = icons![
    "app-window",
    "arrow-circle-up",
    "check",
    "check-fill",
    "chevron-right",
    "circle",
    "circle-alert",
    "circle-check",
    "download",
    "external-link",
    "folder-open",
    "hard-drive",
    "info",
    "layout-grid",
    "list",
    "loader-circle",
    "lock",
    "magnet",
    "magnet-fill",
    "minus",
    "monitor",
    "monitor-fill",
    "package",
    "power",
    "power-fill",
    "square",
    "trash",
    "triangle-alert",
    "wrench",
    "x",
];

/// The bolt of the program's icon, drawn over its lemon tile.
const MARK: &[u8] = include_bytes!("../../assets/brand/tile-sign.svg");

pub const MARK_PATH: &str = "setup/mark.svg";

/// `icon("check")` → the path of our copy.
pub fn icon(name: &str) -> SharedString {
    format!("setup/{name}.svg").into()
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == MARK_PATH {
            return Ok(Some(Cow::Borrowed(MARK)));
        }
        if let Some((_, bytes)) = OURS.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out = gpui_kit::assets::Assets.list(path)?;
        out.extend(
            OURS.iter()
                .map(|(p, _)| *p)
                .chain([MARK_PATH])
                .filter(|p| p.starts_with(path))
                .map(SharedString::from),
        );
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_inside_and_an_svg() {
        for (path, bytes) in OURS {
            assert!(bytes.starts_with(b"<svg"), "{path}");
            assert_eq!(Assets.load(path).unwrap().unwrap().len(), bytes.len());
        }
        assert!(Assets.load(MARK_PATH).unwrap().is_some());
        assert_eq!(icon("x").as_ref(), "setup/x.svg");
    }
}
