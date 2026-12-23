use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[path = "../windows_app.rs"]
mod windows_app;

fn main() {
    icon_table();
    trophy_table();
    windows_app::embed("bolttorrent", "BoltTorrent");
}

/// `include_bytes!` of a file of this crate, found from the crate that is built: mbx gives what this
/// script wrote in one worktree to the others, and a path of its own would lead to that worktree,
/// or nowhere once it is deleted.
fn included(manifest_dir: &Path, file: &Path) -> String {
    let within = file.strip_prefix(manifest_dir).expect("a file of this crate");
    let within = within.to_string_lossy().replace('\\', "/");
    format!("include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {:?}))", format!("/{within}"))
}

/// Writes `$OUT_DIR/icon_assets.rs`: `FILES`, every SVG under `assets/icons/` as
/// `(asset path, include_bytes!)`, sorted by path (`src/icons.rs` looks paths up by binary search).
fn icon_table() {
    println!("cargo:rerun-if-changed=assets/icons");
    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let mut files = Vec::new();
    collect_svgs(&manifest_dir.join("assets").join("icons"), "icons", &mut files);
    files.sort();
    let mut code = String::from("/// Every bundled icon: `(asset path, SVG)`, sorted by path.\n");
    code.push_str("pub static FILES: &[(&str, &[u8])] = &[\n");
    for (path, file) in &files {
        code.push_str(&format!(
            "    ({path:?}, {}),\n",
            included(&manifest_dir, file)
        ));
    }
    code.push_str("];\n");
    fs::write(out_dir.join("icon_assets.rs"), code).expect("failed to write icon_assets.rs");
}

/// Writes `$OUT_DIR/trophy_assets.rs`: `TROPHIES`, every `assets/trophies/<key>.tgs` as
/// `(key, include_bytes!)`, sorted by key (`views/achievements/art.rs` looks them up).
fn trophy_table() {
    println!("cargo:rerun-if-changed=assets/trophies");
    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"));
    let dir = manifest_dir.join("assets").join("trophies");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let mut files: Vec<(String, PathBuf)> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            Some((name.strip_suffix(".tgs")?.to_owned(), e.path()))
        })
        .collect();
    files.sort();
    let mut code = String::from("/// Every bundled trophy: `(key, .tgs)`, sorted by key.\n");
    code.push_str("pub static TROPHIES: &[(&str, &[u8])] = &[\n");
    for (key, file) in &files {
        code.push_str(&format!(
            "    ({key:?}, {}),\n",
            included(&manifest_dir, file)
        ));
    }
    code.push_str("];\n");
    fs::write(out_dir.join("trophy_assets.rs"), code).expect("failed to write trophy_assets.rs");
}

fn collect_svgs(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            collect_svgs(&path, &format!("{prefix}/{name}"), out);
        } else if name.ends_with(".svg") {
            out.push((format!("{prefix}/{name}"), path));
        }
    }
}
