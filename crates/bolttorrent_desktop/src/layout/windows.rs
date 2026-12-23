//! Panels that stand in windows of their own, and where.

use super::*;

/// A panel that opens in its own window: whether it was open and where.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct Detached {
    pub open: bool,
    /// Logical pixels: x, y, width, height.
    pub bounds: Option<[f32; 4]>,
    /// The id of the display it is on (`PlatformDisplay::uuid`); none in older files.
    pub display: Option<String>,
}

impl From<Value> for Detached {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut d = Self::default();
        pick(&m, "open", &mut d.open);
        d.bounds = m
            .get("bounds")
            .and_then(|b| <[f32; 4]>::deserialize(b).ok())
            .filter(|b| b.iter().all(|x| x.is_finite()) && b[2] >= 200. && b[3] >= 150.);
        pick(&m, "display", &mut d.display);
        d
    }
}

/// The panels that can live in a window of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    Stats,
    Details,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct Windows {
    pub stats: Detached,
    pub details: Detached,
}

impl From<Value> for Windows {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut w = Self::default();
        pick(&m, "stats", &mut w.stats);
        pick(&m, "details", &mut w.details);
        w
    }
}

impl Windows {
    pub fn get(&self, p: Panel) -> &Detached {
        match p {
            Panel::Stats => &self.stats,
            Panel::Details => &self.details,
        }
    }

    pub fn get_mut(&mut self, p: Panel) -> &mut Detached {
        match p {
            Panel::Stats => &mut self.stats,
            Panel::Details => &mut self.details,
        }
    }
}
