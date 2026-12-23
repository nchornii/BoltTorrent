//! The list of BoltTorrent's texts for the translators, and the translations that follow it.
//!
//! ```text
//! cargo run -p bolttorrent-words                 gathers the texts and brings every translation up to date
//! cargo run -p bolttorrent-words -- check        tells what is wrong with the translations and how much they have
//! cargo run -p bolttorrent-words -- new hu       begins a translation: languages/hu.po
//! ```
//!
//! `languages/bolttorrent.pot` is written by this program alone. In a translation (`hu.po`) it adds
//! the new texts, keeps the words of the old ones, marks as fuzzy those whose English changed, and
//! puts the ones that are gone at the end.

use std::{fs, path::PathBuf, process::ExitCode};

use bolttorrent_lang::{check::check, po::Po};

mod gather;
mod languages;
mod merge;

/// The folder of the translations.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../languages")
}

const TEMPLATE: &str = "bolttorrent.pot";

fn read(path: &std::path::Path) -> Result<Po, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Po::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The translations, by their codes.
fn translations() -> Result<Vec<(String, PathBuf, Po)>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(folder()).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "po") {
            let code = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let po = read(&path)?;
            out.push((code, path, po));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn write(path: &std::path::Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn update() -> Result<(), String> {
    let template = gather::template()?;
    write(&folder().join(TEMPLATE), &template.write())?;
    println!("{} texts", template.entries.len());
    let mut table = Vec::new();
    for (code, path, po) in translations()? {
        let po = merge::merge(&template, po);
        write(&path, &po.write())?;
        let said = merge::Count::of(&po);
        println!("{code}: {said}");
        table.push((code, languages::name_of(&po), said));
    }
    languages::write_table(&folder().join("README.md"), &table)
}

fn told() -> Result<bool, String> {
    let mut right = true;
    for (code, _, po) in translations()? {
        println!("{code}: {}", merge::Count::of(&po));
        for wrong in check(&code, &po) {
            println!("  {wrong}");
            right = false;
        }
    }
    Ok(right)
}

fn begin(code: &str) -> Result<(), String> {
    let path = folder().join(format!("{code}.po"));
    if path.exists() {
        return Err(format!("{} is there already", path.display()));
    }
    let template = read(&folder().join(TEMPLATE))?;
    let po = merge::merge(&template, languages::empty(code)?);
    write(&path, &po.write())?;
    println!("languages/{code}.po: open it in Poedit, or in any text editor");
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        [] | ["update"] => update().map(|()| true),
        ["check"] => told(),
        ["new", code] => begin(code).map(|()| true),
        _ => Err("words [update] | check | new <code>".to_owned()),
    };
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
