//! What a line of the tables is made of: `Pref`, the `pref!` that writes one, and the ways a setting
//! is told and taken.

use serde_json::{Value, json};

use bolttorrent_core::TmmChange;

use super::{super::api::{ApiError, bad}, Json, table::{from_0, opt_u32}};
use crate::state::AppState;

pub(super) type Taken = Result<(), ApiError>;

/// One preference of the settings `T`.
pub(super) struct Pref<T> {
    pub(super) key: &'static str,
    pub(super) tell: fn(&T, &AppState) -> Value,
    pub(super) take: fn(&mut T, &Json) -> Taken,
}

/// A line of a table: the name and the setting, and between them, where its type does not say it
/// all, the way it is told (`=> Limit`, `in LIST`: its place there, `named LIST`: its name there).
/// Or two closures: told, and taken from what was sent; with the first alone it is taken with a
/// neighbour.
macro_rules! pref {
    ($key:literal, $($f:ident).+) => { pref!($key, $($f).+ => Plain) };
    ($key:literal, $($f:ident).+ => $kind:ident) => {
        Pref {
            key: $key,
            tell: |s, _| $kind::tell(&s.$($f).+),
            take: |s, j| $kind::take(&mut s.$($f).+, $key, j),
        }
    };
    ($key:literal, $($f:ident).+ in $list:ident) => {
        Pref {
            key: $key,
            tell: |s, _| $list.iter().position(|v| *v == s.$($f).+).unwrap_or(0).into(),
            take: |s, j| {
                j.with_i64($key, |n| {
                    let known = usize::try_from(n).ok().and_then(|n| $list.get(n));
                    s.$($f).+ = *known.unwrap_or(&$list[0]);
                })
            },
        }
    };
    ($key:literal, $($f:ident).+ named $list:ident) => {
        Pref {
            key: $key,
            tell: |s, _| $list.iter().find(|(v, _)| *v == s.$($f).+).map_or("", |(_, name)| name).into(),
            take: |s, j| {
                j.with_str($key, |sent| {
                    let known = $list.iter().find(|(_, name)| *name == sent);
                    s.$($f).+ = known.unwrap_or(&$list[0]).0;
                })
            },
        }
    };
    ($key:literal, |$s:pat_param| $tell:expr) => {
        Pref { key: $key, tell: |$s, _| $tell, take: |_, _| Ok(()) }
    };
    ($key:literal, |$s:pat_param| $tell:expr, |$n:ident, $j:ident| $take:expr) => {
        Pref { key: $key, tell: |$s, _| $tell, take: |$n, $j| $take }
    };
    ($key:literal, |$s:ident, $state:ident| $tell:expr, |$n:ident, $j:ident| $take:expr) => {
        Pref { key: $key, tell: |$s, $state| $tell, take: |$n, $j| $take }
    };
}
pub(super) use pref;

/// A setting told as it is. What was sent and does not fit its type leaves it as it was, but for a
/// port, which is refused.
pub(super) trait Plain: serde::Serialize {
    fn tell(&self) -> Value {
        json!(self)
    }
    fn take(&mut self, key: &'static str, j: &Json) -> Taken;
}

impl Plain for bool {
    fn take(&mut self, key: &'static str, j: &Json) -> Taken {
        j.with_bool(key, |v| *self = v)
    }
}

impl Plain for String {
    fn take(&mut self, key: &'static str, j: &Json) -> Taken {
        j.with_str(key, |v| *self = v.to_owned())
    }
}

impl Plain for u32 {
    fn take(&mut self, key: &'static str, j: &Json) -> Taken {
        j.with_i64(key, |v| *self = u32::try_from(v.max(0)).unwrap_or(*self))
    }
}

/// A port.
impl Plain for u16 {
    fn take(&mut self, key: &'static str, j: &Json) -> Taken {
        if let Some(v) = j.i64(key) {
            *self = u16::try_from(v).map_err(|_| bad("Invalid port"))?;
        }
        Ok(())
    }
}

/// A small number of I2P's; out of range, the engine says which it takes.
impl Plain for u8 {
    fn take(&mut self, key: &'static str, j: &Json) -> Taken {
        j.with_i64(key, |v| *self = u8::try_from(v).unwrap_or(u8::MAX))
    }
}

/// Text without the blanks around it.
pub(super) struct Trimmed;

impl Trimmed {
    pub(super) fn tell(v: &String) -> Value {
        json!(v)
    }
    pub(super) fn take(v: &mut String, key: &'static str, j: &Json) -> Taken {
        j.with_str(key, |sent| *v = sent.trim().to_owned())
    }
}

/// A number from 1 on; -1 is no limit, and so is 0.
pub(super) struct Limit;

impl Limit {
    pub(super) fn tell(v: &Option<u32>) -> Value {
        v.map_or(-1, i64::from).into()
    }
    pub(super) fn take(v: &mut Option<u32>, key: &'static str, j: &Json) -> Taken {
        j.with_i64(key, |n| *v = opt_u32(n))
    }
}

/// A number from 0 on; -1 is no limit.
pub(super) struct LimitFrom0;

impl LimitFrom0 {
    pub(super) fn tell(v: &Option<u32>) -> Value {
        Limit::tell(v)
    }
    pub(super) fn take(v: &mut Option<u32>, key: &'static str, j: &Json) -> Taken {
        j.with_i64(key, |n| *v = from_0(n))
    }
    /// One with a switch beside it, `on`.
    pub(super) fn take_switched(v: &mut Option<u32>, on: &'static str, key: &'static str, j: &Json) -> Taken {
        if j.any(&[on, key]) {
            *v = match (j.bool(on).unwrap_or(true), j.i64(key)) {
                (false, _) => None,
                (true, Some(n)) => from_0(n),
                (true, None) => *v,
            };
        }
        Ok(())
    }
}

/// "Relocate" of automatic management, or leave where it is.
pub(super) struct Relocate;

impl Relocate {
    pub(super) fn tell(v: &TmmChange) -> Value {
        (*v == TmmChange::Relocate).into()
    }
    pub(super) fn take(v: &mut TmmChange, key: &'static str, j: &Json) -> Taken {
        j.with_bool(key, |on| *v = if on { TmmChange::Relocate } else { TmmChange::Manual })
    }
}
