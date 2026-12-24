#![deny(warnings)]

#[path = "contracts/codec.rs"]
mod codec;
#[path = "contracts/compile.rs"]
mod compile;
#[path = "contracts/database.rs"]
mod database;
#[path = "contracts/identity.rs"]
mod identity;
#[path = "contracts/ordering.rs"]
mod ordering;
#[path = "contracts/tables.rs"]
mod tables;

/// A path in the `target` folder that has no file yet.
fn new_path(name: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_file(&path);

    path
}
