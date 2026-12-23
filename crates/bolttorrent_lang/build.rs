//! Packs the files of `languages/` into the exe: one file there is one language, nothing else has
//! to be told about it.

use std::{env, fmt::Write as _, fs, io::Write as _, path::Path};

#[path = "src/po.rs"]
#[allow(dead_code)]
mod po;

fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../languages");
    let out = env::var("OUT_DIR").unwrap();
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-changed=src/po.rs");
    println!("cargo:rerun-if-changed=build.rs");

    let read = |path: &Path| {
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        po::Po::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let mut files: Vec<_> = fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort();
    let with = |ending: &str| {
        let ending = ending.to_owned();
        files.iter().filter(move |f| f.extension().is_some_and(|e| *e == *ending))
    };
    let all = with("pot").map(|f| read(f).entries.len()).max().unwrap_or(0);

    let mut list = format!("/// How many texts the program has.\npub const TEXTS: usize = {all};\n\n");
    list.push_str("/// The code, the language's name in itself, how many texts it has, and those texts.\npub const PACKED: &[(&str, &str, usize, &[u8])] = &[\n");
    for file in with("po") {
        let code = file.file_stem().unwrap().to_str().expect("a file of languages/ is named by its code");
        let mut own = read(file);
        // Only what the window says: the notes and the texts nobody has translated stay behind.
        own.entries.retain(po::Entry::done);
        own.notes.clear();
        for e in &mut own.entries {
            *e = po::Entry {
                ctx: e.ctx.take(),
                id: std::mem::take(&mut e.id),
                plural: e.plural.take(),
                text: std::mem::take(&mut e.text),
                ..Default::default()
            };
        }
        // Apart from the texts: a list of the languages does not read each of them for its name.
        let name = own.entries.iter().find(|e| e.id == "English" && e.ctx.is_some());
        let name = name.map_or(code, |e| e.text[0].as_str());
        let mut pack = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        pack.write_all(own.write().as_bytes()).unwrap();
        let packed = Path::new(&out).join(format!("{code}.z"));
        fs::write(&packed, pack.finish().unwrap()).unwrap();
        // By its place in the folder of this build: mbx gives what this script wrote in one worktree
        // to the others, and a whole path would lead back to that one, or nowhere once it is gone.
        let bytes = format!("include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{code}.z\"))");
        writeln!(list, "    ({code:?}, {name:?}, {}, {bytes}),", own.entries.len()).unwrap();
    }
    list.push_str("];\n");
    fs::write(Path::new(&out).join("packed.rs"), list).unwrap();
}
