//! The categories: their list, and the torrents filed under them. Downloads in automatic mode
//! follow a changed folder (`placing.rs`).

use std::path::MAIN_SEPARATOR;

use super::*;
use crate::adding::Filed;

impl Engine {
    /// The name shown in the list (None = the torrent's own; files are not renamed), the
    /// category (one of the engine's) and the tags.
    pub fn set_torrent_meta(
        &self,
        hash: &str,
        name: Option<String>,
        category: Option<String>,
        tags: Vec<String>,
    ) -> Answer<()> {
        let hash = hash.to_owned();
        // A download in automatic mode follows its new category (`placing.rs`).
        self.run(|sh| async move {
            let edit = TorrentMeta {
                hash,
                name,
                category,
                tags,
            };
            sh.set_meta_following(vec![edit]).await?.one().map(drop)
        })
    }

    /// Replaces the categories. Torrents in a category that is gone lose their category.
    pub fn set_categories(&self, categories: Vec<Category>) -> Answer<()> {
        // Downloads in automatic mode follow a changed category folder (`placing.rs`).
        self.run(|sh| async move { sh.set_categories_following(categories).await })
    }

    /// Renames a category with all that is filed under it: its torrents, the watched folders
    /// that use it and the categories inside it ("Films/Old" of "Films").
    pub fn rename_category(&self, from: &str, to: &str) -> Answer<()> {
        let (from, to) = (from.to_owned(), to.to_owned());
        self.run(|sh| async move { sh.rename_category(&from, &to).await })
    }

    /// Replaces the categories like [`Engine::set_categories`] and files torrents as `filed`
    /// says they were: what taking back the removal of a category needs.
    pub fn restore_categories(&self, categories: Vec<Category>, filed: Vec<Filed>) -> Answer<()> {
        self.run(|sh| async move { sh.restore_categories(categories, filed).await })
    }
}

impl Shared {
    /// The categories with their names trimmed, or what is wrong with them.
    pub(super) fn clean_categories(categories: Vec<Category>) -> anyhow::Result<Vec<Category>> {
        let mut clean: Vec<Category> = Vec::new();
        for category in categories {
            let name = category.name.trim().to_owned();
            ensure!(!name.is_empty(), "Give every category a name");
            ensure!(
                !clean.iter().any(|c| c.name.eq_ignore_ascii_case(&name)),
                "There are two categories named \"{name}\". Give them different names"
            );
            let folder = category.folder.filter(|f| !f.as_os_str().is_empty());
            if let Some(folder) = &folder {
                ensure!(
                    folder.is_absolute(),
                    "The folder of category \"{name}\" must be a full path, such as {EXAMPLE_DIR}Downloads{MAIN_SEPARATOR}{name}"
                );
            }
            let rules = category.rules.cleaned(&name)?;
            clean.push(Category { name, folder, rules });
        }
        Ok(clean)
    }

    /// Keeps the categories; torrents whose category is gone lose it, and those of `filed` get
    /// back what they had.
    pub(super) async fn set_categories(
        &self,
        categories: Vec<Category>,
        filed: &[Filed],
    ) -> anyhow::Result<()> {
        let clean = Self::clean_categories(categories)?;
        let _guard = self.op_lock.lock().await;
        {
            let mut store = self.store.lock();
            let before = (store.settings.categories.clone(), store.seeds.clone());
            store.settings.categories = clean;
            let names: HashSet<String> = store
                .settings
                .categories
                .iter()
                .map(|c| c.name.clone())
                .collect();
            for f in filed {
                // Filed elsewhere since: that stays.
                if let Some(seed) = store.seeds.iter_mut().find(|s| s.info_hash == f.info_hash)
                    && seed.category.as_ref().is_none_or(|c| *c == f.category)
                {
                    seed.category = Some(f.category.clone());
                    // A folder pointed at by hand since stays where it is.
                    seed.auto_tmm |= f.auto_tmm && !seed.folder_by_hand;
                }
            }
            for seed in &mut store.seeds {
                if seed.category.as_ref().is_some_and(|c| !names.contains(c)) {
                    seed.category = None;
                }
            }
            if let Err(e) = store.save() {
                (store.settings.categories, store.seeds) = before;
                return Err(e);
            }
        }
        // Downloads without speed limits of their own take their category's as they are now.
        self.apply_speed_limits(None);
        self.publish();
        Ok(())
    }
}
