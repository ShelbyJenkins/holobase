use std::{
    path::Path,
    process::{Command, Output},
};

/// How many errors each file must give, usually one for each definition.
const FAIL_CASES: &[(&str, usize)] = &[
    ("fail_helper_syntax", 7),
    ("fail_macro_modes", 3),
    ("fail_unsupported_shapes", 16),
    ("fail_clean_item", 1),
    ("fail_unsupported_item", 1),
    ("fail_newtype_shapes", 8),
    ("fail_table_syntax", 16),
    ("fail_table_keys", 4),
    ("fail_table_twice", 1),
    ("fail_declarations", 5),
    ("fail_read_snapshot", 3),
];

#[test]
fn holobase_attribute_compile_fail_ui() {
    let package_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture_manifest = package_dir.join("tests/ui/Cargo.toml");
    let workspace_dir = package_dir
        .parent()
        .and_then(Path::parent)
        .expect("holobase package is nested under the workspace crates directory");
    let target_dir = workspace_dir.join("target/holobase-ui");

    for &(case, expected) in FAIL_CASES {
        let output = cargo_check(&fixture_manifest, &target_dir, case);
        let stderr = String::from_utf8_lossy(&output.stderr);
        // One more is cargo's own.
        assert_eq!(
            stderr.matches("\nerror").count(),
            expected + 1,
            "compile-fail case `{case}`\n{}",
            command_output(&output),
        );
        if case == "fail_declarations" {
            for message in [
                "cannot store a reference",
                "at most 256 variants",
                "cannot be used as a table record",
                "no table was declared for `Rows<2>`",
            ] {
                assert!(stderr.contains(message), "missing `{message}` in {stderr}");
            }
        }
        if case == "fail_read_snapshot" {
            assert!(stderr.contains("error[E0594]"), "{stderr}");
            assert!(stderr.contains("error[E0507]"), "{stderr}");
        }
    }
}

fn cargo_check(manifest: &Path, target_dir: &Path, case: &str) -> Output {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    Command::new(cargo)
        .arg("check")
        .arg("--offline")
        .arg("--manifest-path")
        .arg(manifest)
        .arg("--bin")
        .arg(case)
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TARGET_DIR", target_dir)
        .output()
        .unwrap_or_else(|error| panic!("failed to run Cargo for `{case}`: {error}"))
}

fn command_output(output: &Output) -> String {
    format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    )
}
