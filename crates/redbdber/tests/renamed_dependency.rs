use std::path::Path;
use std::process::Command;

#[test]
fn macros_resolve_a_renamed_runtime_dependency() {
    assert_fixture_compiles("tests/renamed/Cargo.toml", "redbdber-renamed");
}

#[test]
fn macros_resolve_a_keyword_runtime_dependency_key() {
    assert_fixture_compiles(
        "tests/renamed-keyword/Cargo.toml",
        "redbdber-renamed-keyword",
    );
}

fn assert_fixture_compiles(relative_manifest: &str, target_name: &str) {
    let package_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture_manifest = package_dir.join(relative_manifest);
    let workspace_dir = package_dir
        .parent()
        .and_then(Path::parent)
        .expect("redbdber package is nested under the workspace crates directory");
    let target_dir = workspace_dir.join("target").join(target_name);
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .arg("check")
        .arg("--offline")
        .arg("--manifest-path")
        .arg(fixture_manifest)
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TARGET_DIR", target_dir)
        .output()
        .expect("failed to run Cargo for a renamed-dependency fixture");

    assert!(
        output.status.success(),
        "renamed-dependency fixture failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
