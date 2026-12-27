//! Puts every file of the profile library into the program, so that adding one takes no programming.

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../profiles");
    println!("cargo::rerun-if-changed={}", folder.display());
    let entries = fs::read_dir(&folder).expect("the profiles folder is in the repository");
    let mut files: Vec<PathBuf> = entries
        .map(|entry| entry.expect("the folder can be read").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    let list: String = files
        .iter()
        .map(|file| format!("include_str!({:?}),\n", file.display().to_string()))
        .collect();
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("library.rs");
    fs::write(out, format!("&[\n{list}]")).expect("the build folder can be written");
}
