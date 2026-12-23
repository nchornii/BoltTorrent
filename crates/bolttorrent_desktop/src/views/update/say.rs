//! What there is to say of a newer version now, once for every place that says it.

use crate::{
    api::{UpdateFault, UpdateMode, UpdatePhase, UpdatePlace, UpdateView},
    i18n::{L, Lf, here},
};

/// What needs the person before BoltTorrent can go on by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// It runs from the disk image, from Downloads, or from where macOS moved it to.
    Image { can_move: bool },
    /// It may not write where it stands.
    NoRight,
    /// The system did not let it change its files (a Mac's App Management).
    Refused,
    /// The installation did not go through as many times as it is tried.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Say {
    /// Nothing newer, or nothing known yet.
    #[default]
    Nothing,
    /// This version is out, and the person says what next.
    Out(String),
    /// It is on its way, so much of it (0 to 1) is here.
    Coming(String, f32),
    /// It is here: a restart puts it in.
    Ready(String),
    Trouble(Trouble, Option<String>),
}

/// `phase` is the view's own, or, while it looks again, the one before that
/// (`UpdateWatch::phase`): twice a day a version that is here would else be gone for a second.
pub fn say(v: &UpdateView, phase: &UpdatePhase, mode: UpdateMode) -> Say {
    let version = v.found.as_ref().map(|f| f.version.clone());
    if let UpdatePlace::Image { can_move } = v.place {
        return Say::Trouble(Trouble::Image { can_move }, version);
    }
    let Some(version) = version else {
        return Say::Nothing;
    };
    if v.place == UpdatePlace::NoRight {
        return Say::Trouble(Trouble::NoRight, Some(version));
    }
    match phase {
        UpdatePhase::Ready if v.fault == Some(UpdateFault::NotAllowed) => {
            Say::Trouble(Trouble::Refused, Some(version))
        }
        UpdatePhase::Ready if !v.alone => Say::Trouble(Trouble::Failed, Some(version)),
        UpdatePhase::Ready | UpdatePhase::Installing => Say::Ready(version),
        UpdatePhase::Downloading { .. } => Say::Coming(version, phase.share().unwrap_or(0.)),
        // By itself it begins in a moment; a download that broke off waits for the person or for
        // the next try.
        UpdatePhase::Found
            if mode == UpdateMode::Auto && v.fault.is_none() && v.installed() =>
        {
            Say::Coming(version, 0.)
        }
        UpdatePhase::Found => Say::Out(version),
        UpdatePhase::Idle | UpdatePhase::Checking | UpdatePhase::Fresh => Say::Nothing,
    }
}

impl Say {
    /// The newer version it tells of.
    pub fn version(&self) -> Option<&str> {
        match self {
            Say::Nothing => None,
            Say::Out(v) | Say::Coming(v, _) | Say::Ready(v) => Some(v),
            Say::Trouble(_, v) => v.as_deref(),
        }
    }

    /// The word on the pill.
    pub fn word(&self) -> String {
        match self {
            Say::Nothing => String::new(),
            Say::Out(v) | Say::Coming(v, _) => v.clone(),
            Say::Ready(_) => L("Update", "Обновить").to_owned(),
            Say::Trouble(Trouble::Image { .. }, _) => {
                L("Not installed", "Не\u{a0}установлен").to_owned()
            }
            Say::Trouble(Trouble::NoRight, _) => L("No access", "Нет доступа").to_owned(),
            Say::Trouble(Trouble::Refused | Trouble::Failed, _) => L("Not updated", "Не\u{a0}обновился").to_owned(),
        }
    }

    /// What is so, and what a press does.
    pub fn hint(&self) -> String {
        let text = match self {
            Say::Nothing => String::new(),
            Say::Out(v) => Lf!(
                "BoltTorrent {v} is out. Click to see what's new",
                "Вышел BoltTorrent {v}. Щёлкните, чтобы посмотреть, что нового",
            ),
            Say::Coming(v, part) => Lf!(
                "Downloading BoltTorrent {v}: {part}. Click to see what's new",
                "Скачиваем BoltTorrent {v}: {part}. Щёлкните, чтобы посмотреть, что нового",
                part = crate::format::percent(f64::from(*part)),
            ),
            Say::Ready(v) => Lf!(
                "BoltTorrent {v} is downloaded. Click to see what's new and update",
                "BoltTorrent {v} скачан. Щёлкните, чтобы посмотреть, что нового, и\u{a0}обновить",
            ),
            Say::Trouble(Trouble::Image { .. }, _) => L(
                "BoltTorrent runs from the disk image. Click to install it",
                "BoltTorrent запущен с\u{a0}образа диска. Щёлкните, чтобы установить его",
            )
            .to_owned(),
            Say::Trouble(Trouble::NoRight, v) => Lf!(
                "BoltTorrent {v} is out, but BoltTorrent may not change its own files here. Click to see what to do",
                "Вышел BoltTorrent {v}, но заменить свои файлы здесь BoltTorrent не\u{a0}может. Щёлкните, чтобы посмотреть, что делать",
                v = v.as_deref().unwrap_or_default(),
            ),
            Say::Trouble(Trouble::Refused | Trouble::Failed, v) => Lf!(
                "BoltTorrent {v} would not install. Click to see what to do",
                "BoltTorrent {v} не\u{a0}установился. Щёлкните, чтобы посмотреть, что делать",
                v = v.as_deref().unwrap_or_default(),
            ),
        };
        here(text)
    }

    /// The line of the menus and of the palette: it leads to the news when there are some.
    pub fn menu(&self) -> String {
        let look = || L("Check for updates…", "Проверить обновления…").to_owned();
        match self {
            Say::Nothing => look(),
            Say::Trouble(Trouble::Image { .. }, _) => L("Install BoltTorrent…", "Установить BoltTorrent…").to_owned(),
            say => say.version().map_or_else(look, |v| Lf!("Update to {v}…", "Обновить до\u{a0}{v}…")),
        }
    }
}
