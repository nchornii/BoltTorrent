//! What a category holds besides its name and its folder, as qBittorrent 5.x has it (issues #27
//! and #33): a folder for its incomplete downloads, share limits and the action at them, speed
//! limits and tags for its new downloads; and the rules that file a new torrent under it by its
//! name or the names of its files (issue #19).
//!
//! Every field has a default that means "as before categories had it": a `seeds.json` from an
//! older build reads as categories that follow the global settings, and a category that keeps
//! the defaults is written as before (name and folder only).
//!
//! A torrent's own setting wins over its category's, and its category's over the global one
//! (`share::resolve`). Air seeds the owner's own releases: nothing of a category but its name
//! applies to it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{
    adding::glob_match,
    share::{CategoryShare, LimitChoice},
    store::{Category, EngineSettings},
};

/// Where a category's downloads stay until they are finished (qBittorrent's "download path").
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadPath {
    /// The global folder for incomplete downloads, when one is set.
    #[default]
    Global,
    /// None: its downloads go straight to their folder, even with a global one set.
    Off,
    /// This folder.
    Folder(PathBuf),
}

impl DownloadPath {
    pub fn is_global(&self) -> bool {
        *self == DownloadPath::Global
    }
}

/// Masks that file a new torrent under the category (issue #19). Empty: never by itself.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoAssign {
    /// Masks for the torrent's name. A mask without `*`, `?` or `[` is a word the name contains
    /// ("podcast"); no case.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// Masks for the names of its files (`*.mkv`); one file that matches is enough. A mask with
    /// `/` is matched against the file's path inside the torrent.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

impl AutoAssign {
    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && self.files.is_empty()
    }

    /// Whether a torrent of this name with these files (paths inside it) matches.
    pub fn matches<'a>(&self, name: &str, mut files: impl Iterator<Item = &'a [String]>) -> bool {
        self.names.iter().any(|m| name_matches(m, name))
            || (!self.files.is_empty()
                && files.any(|path| self.files.iter().any(|m| file_matches(m, path))))
    }

    /// The masks trimmed, without empty ones or repeats.
    fn cleaned(self) -> Self {
        let tidy = |list: Vec<String>| crate::adding::parse_masks(&list.join("\n"));
        Self {
            names: tidy(self.names),
            files: tidy(self.files),
        }
    }
}

fn has_wildcard(mask: &str) -> bool {
    mask.contains(['*', '?', '['])
}

fn name_matches(mask: &str, name: &str) -> bool {
    if has_wildcard(mask) {
        glob_match(mask, name)
    } else {
        name.to_lowercase().contains(&mask.to_lowercase())
    }
}

fn file_matches(mask: &str, path: &[String]) -> bool {
    let Some(file) = path.last() else {
        return false;
    };
    if mask.contains(['/', '\\']) {
        let mask = mask.replace('\\', "/");
        glob_match(&mask, &path.join("/"))
    } else if has_wildcard(mask) {
        glob_match(mask, file)
    } else {
        // A plain word: the file's name contains it, or it is its extension ("mkv").
        let file = file.to_lowercase();
        let word = mask.to_lowercase();
        file.contains(&word) || file.rsplit_once('.').is_some_and(|(_, ext)| ext == word)
    }
}

/// What a category holds besides its name and its folder. Each part left at its default
/// follows the global settings.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CategoryRules {
    /// The folder for its incomplete downloads.
    #[serde(skip_serializing_if = "DownloadPath::is_global")]
    pub download_path: DownloadPath,
    /// Share limits and the action at them, for its torrents whose own follow the global ones.
    #[serde(skip_serializing_if = "CategoryShare::is_default")]
    pub share: CategoryShare,
    /// Speed limits of each of its downloads without limits of their own, KiB/s.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up_limit_kib: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub down_limit_kib: Option<u32>,
    /// Tags its new downloads get.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Masks that file new torrents under it (issue #19).
    #[serde(skip_serializing_if = "AutoAssign::is_empty")]
    pub auto: AutoAssign,
}

impl CategoryRules {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The rules as typed, tidied and checked. `name`: the category's, for the messages.
    pub(crate) fn cleaned(mut self, name: &str) -> anyhow::Result<Self> {
        if let DownloadPath::Folder(f) = &self.download_path {
            anyhow::ensure!(
                f.is_absolute(),
                "The folder for incomplete downloads of category \"{name}\" must be a full path, such as {}Downloads{}incomplete",
                crate::config::EXAMPLE_DIR,
                std::path::MAIN_SEPARATOR
            );
        }
        if let LimitChoice::Own(r) = self.share.ratio {
            anyhow::ensure!(
                r.is_finite() && (0.0..=9998.0).contains(&r),
                "The ratio limit of category \"{name}\" must be between 0 and 9998"
            );
        }
        self.up_limit_kib = self.up_limit_kib.filter(|&k| k > 0);
        self.down_limit_kib = self.down_limit_kib.filter(|&k| k > 0);
        let mut tags: Vec<String> = Vec::new();
        for t in self.tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
            if !tags.iter().any(|x| x == t) {
                tags.push(t.to_owned());
            }
        }
        self.tags = tags;
        self.auto = self.auto.cleaned();
        Ok(self)
    }
}

/// The category of that name; None for none or one not in the list.
pub fn find<'a>(categories: &'a [Category], name: Option<&str>) -> Option<&'a Category> {
    let name = name?;
    categories.iter().find(|c| c.name == name)
}

/// The category's parts from the longest name to the shortest: "A/B/C", "A/B", "A", with what
/// is left after each.
fn ancestors(name: &str) -> impl Iterator<Item = (String, Vec<&str>)> {
    let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
    (1..=parts.len())
        .rev()
        .map(move |cut| (parts[..cut].join("/"), parts[cut..].to_vec()))
}

/// The folder for incomplete downloads of a new download in `category`: the category's own; a
/// subcategory ("A/B") without one takes its parent's with its last part added; else the
/// global one. None: it downloads straight into its folder.
pub fn incomplete_folder(settings: &EngineSettings, category: Option<&str>) -> Option<PathBuf> {
    let global = settings.incomplete_folder.clone();
    let Some(name) = category else {
        return global;
    };
    for (n, rest) in ancestors(name) {
        let Some(c) = find(&settings.categories, Some(&n)) else {
            continue;
        };
        match &c.rules.download_path {
            DownloadPath::Global => continue,
            DownloadPath::Off => return None,
            DownloadPath::Folder(f) => {
                let mut path = f.clone();
                for part in rest {
                    path.push(part);
                }
                return Some(path);
            }
        }
    }
    global
}

/// The category whose masks a new torrent matches first, in the order of the list.
pub fn auto_category<'a>(
    categories: &[Category],
    name: &str,
    files: impl Iterator<Item = &'a [String]> + Clone,
) -> Option<String> {
    categories
        .iter()
        .find(|c| c.rules.auto.matches(name, files.clone()))
        .map(|c| c.name.clone())
}

/// A download's speed limits in effect, KiB/s: its own, else its category's (Intake only).
pub fn speed_limits(seed: &crate::store::Seed, settings: &EngineSettings) -> (Option<u32>, Option<u32>) {
    let cat = (seed.kind == crate::store::Kind::Intake)
        .then(|| find(&settings.categories, seed.category.as_deref()))
        .flatten();
    (
        seed.up_limit_kib.or(cat.and_then(|c| c.rules.up_limit_kib)),
        seed.down_limit_kib.or(cat.and_then(|c| c.rules.down_limit_kib)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        share::ShareAction,
        store::{Kind, Seed},
    };

    fn cat(name: &str, rules: CategoryRules) -> Category {
        Category {
            name: name.into(),
            folder: None,
            rules,
        }
    }

    fn paths(list: &[&str]) -> Vec<Vec<String>> {
        list.iter()
            .map(|p| p.split('/').map(str::to_owned).collect())
            .collect()
    }

    #[test]
    fn a_new_torrent_is_categorized_by_its_name_or_its_files() {
        let videos = cat(
            "Videos",
            CategoryRules {
                auto: AutoAssign {
                    names: vec![],
                    files: vec!["*.mp4".into(), "*.MKV".into()],
                },
                ..CategoryRules::default()
            },
        );
        let podcasts = cat(
            "Podcasts",
            CategoryRules {
                auto: AutoAssign {
                    names: vec!["podcast".into()],
                    files: vec![],
                },
                ..CategoryRules::default()
            },
        );
        let plain = cat("Plain", CategoryRules::default());
        let all = [plain, podcasts, videos];
        let pick = |name: &str, files: &[&str]| {
            let files = paths(files);
            auto_category(&all, name, files.iter().map(Vec::as_slice))
        };
        assert_eq!(pick("Show S01", &["Show/e1.mkv", "Show/info.nfo"]).as_deref(), Some("Videos"));
        assert_eq!(pick("clip", &["clip.mp4"]).as_deref(), Some("Videos"));
        assert_eq!(pick("My PODCAST 12", &["ep.mp3"]).as_deref(), Some("Podcasts"));
        // The first in the list wins: Podcasts before Videos.
        assert_eq!(pick("podcast video", &["v.mkv"]).as_deref(), Some("Podcasts"));
        assert_eq!(pick("Linux ISO", &["linux.iso"]), None);
        // A plain word for files is a part of the name or the extension; a path mask the path.
        let one = AutoAssign {
            names: vec!["[0-9][0-9][0-9][0-9]p*".into()],
            files: vec!["flac".into(), "Extras/*".into()],
        };
        let f = paths(&["a/Track.FLAC"]);
        assert!(one.matches("x", f.iter().map(Vec::as_slice)));
        let f = paths(&["Extras/a.txt"]);
        assert!(one.matches("x", f.iter().map(Vec::as_slice)));
        let f = paths(&["Main/a.txt"]);
        assert!(!one.matches("x", f.iter().map(Vec::as_slice)));
        assert!(one.matches("1080p release", std::iter::empty()));
        assert!(!AutoAssign::default().matches("anything", std::iter::empty()));
    }

    #[test]
    fn a_category_gives_its_folder_for_incomplete_downloads_and_subcategories_inherit_it() {
        let root = std::env::temp_dir();
        let mut s = EngineSettings {
            incomplete_folder: Some(root.join("global")),
            ..EngineSettings::default()
        };
        s.categories = vec![
            cat(
                "Films",
                CategoryRules {
                    download_path: DownloadPath::Folder(root.join("films-tmp")),
                    ..CategoryRules::default()
                },
            ),
            cat("Films/4K", CategoryRules::default()),
            cat(
                "Music",
                CategoryRules {
                    download_path: DownloadPath::Off,
                    ..CategoryRules::default()
                },
            ),
            cat("Other", CategoryRules::default()),
        ];
        assert_eq!(incomplete_folder(&s, None), Some(root.join("global")));
        assert_eq!(incomplete_folder(&s, Some("Other")), Some(root.join("global")));
        assert_eq!(incomplete_folder(&s, Some("Films")), Some(root.join("films-tmp")));
        assert_eq!(
            incomplete_folder(&s, Some("Films/4K")),
            Some(root.join("films-tmp").join("4K"))
        );
        assert_eq!(incomplete_folder(&s, Some("Music")), None);
        s.incomplete_folder = None;
        assert_eq!(incomplete_folder(&s, Some("Other")), None);
        assert_eq!(incomplete_folder(&s, Some("Films")), Some(root.join("films-tmp")));
    }

    #[test]
    fn a_download_without_speed_limits_takes_its_categorys() {
        let s = EngineSettings {
            categories: vec![cat(
                "Slow",
                CategoryRules {
                    up_limit_kib: Some(100),
                    down_limit_kib: Some(200),
                    ..CategoryRules::default()
                },
            )],
            ..EngineSettings::default()
        };
        let mut seed = Seed {
            kind: Kind::Intake,
            category: Some("Slow".into()),
            ..Seed::default()
        };
        assert_eq!(speed_limits(&seed, &s), (Some(100), Some(200)));
        seed.up_limit_kib = Some(5);
        assert_eq!(speed_limits(&seed, &s), (Some(5), Some(200)));
        seed.kind = Kind::Air;
        assert_eq!(speed_limits(&seed, &s), (Some(5), None), "Air takes nothing of a category");
    }

    #[test]
    fn rules_are_tidied_and_checked() {
        let rules = CategoryRules {
            tags: vec![" a ".into(), "a".into(), "".into(), "b".into()],
            up_limit_kib: Some(0),
            auto: AutoAssign {
                names: vec![" x ".into(), "X".into(), "".into()],
                files: vec!["*.mkv;*.mp4".into()],
            },
            share: CategoryShare {
                action: Some(ShareAction::SuperSeed),
                ..CategoryShare::default()
            },
            ..CategoryRules::default()
        };
        let clean = rules.cleaned("c").unwrap();
        assert_eq!(clean.tags, ["a", "b"]);
        assert_eq!(clean.up_limit_kib, None);
        assert_eq!(clean.auto.names, ["x"]);
        assert_eq!(clean.auto.files, ["*.mkv", "*.mp4"]);
        let relative = CategoryRules {
            download_path: DownloadPath::Folder("tmp".into()),
            ..CategoryRules::default()
        };
        assert!(relative.cleaned("c").is_err());
        let ratio = CategoryRules {
            share: CategoryShare {
                ratio: LimitChoice::Own(-1.0),
                ..CategoryShare::default()
            },
            ..CategoryRules::default()
        };
        assert!(ratio.cleaned("c").is_err());
    }

    #[test]
    fn an_old_category_reads_as_following_everything_global_and_is_written_as_before() {
        let old: Category = serde_json::from_str(r#"{"name":"Films","folder":"D:\\Films"}"#).unwrap();
        assert!(old.rules.is_default());
        let json = serde_json::to_value(&old).unwrap();
        assert_eq!(json, serde_json::json!({"name": "Films", "folder": "D:\\Films"}));
        let full = Category {
            name: "S".into(),
            folder: None,
            rules: CategoryRules {
                download_path: DownloadPath::Off,
                share: CategoryShare {
                    ratio: LimitChoice::Own(3.0),
                    seed_time_mins: LimitChoice::Unlimited,
                    action: Some(ShareAction::SuperSeed),
                    match_all: Some(true),
                    ..CategoryShare::default()
                },
                up_limit_kib: Some(10),
                tags: vec!["t".into()],
                auto: AutoAssign {
                    names: vec!["s".into()],
                    files: vec![],
                },
                ..CategoryRules::default()
            },
        };
        let back: Category = serde_json::from_str(&serde_json::to_string(&full).unwrap()).unwrap();
        assert_eq!(back, full);
    }
}
