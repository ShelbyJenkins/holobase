use std::path::Path;
use std::process::{Command, Output};

const FAIL_CASES: &[(&str, &[(&str, usize)])] = &[
    (
        "fail_positions",
        &[
            (
                "once one field in this group has a position, every ordering field must have one",
                1,
            ),
            (
                "once one variant has a position, every variant must have one",
                1,
            ),
            ("duplicate ordering position on this child", 1),
            ("ordering positions must be a unique permutation of 0..N", 2),
            ("is duplicated", 1),
            (
                "ordering positions must be unsuffixed nonnegative integer literals representable as `usize`",
                3,
            ),
        ],
    ),
    (
        "fail_helper_syntax",
        &[
            ("duplicate `desc` on this child", 1),
            ("the first `desc` was specified here", 1),
            ("duplicate `payload` on this child", 1),
            ("the first `payload` was specified here", 1),
            (
                "`payload` fields are stored but are not part of ordering and cannot also be positioned",
                1,
            ),
            (
                "`payload` fields are stored but are not part of ordering and cannot also be descending",
                1,
            ),
            ("`desc` applies to fields, not enum variants", 1),
            ("`payload` applies to fields, not enum variants", 1),
            (
                "ordering helper attributes apply to fields and enum variants, not the key item",
                1,
            ),
            (
                "ordering helpers accept an integer position, `desc`, or `payload`",
                2,
            ),
            (
                "enum variant ordering helpers accept only an integer position",
                1,
            ),
            (
                "`#[redbdber(...)]` requires a position, `desc`, or `payload`",
                1,
            ),
        ],
    ),
    (
        "fail_helper_ownership",
        &[
            ("ordering helpers require #[redbdber::key]", 5),
            (
                "`#[redbdber::key(newtype)]` delegates ordering and does not accept ordering helper attributes",
                1,
            ),
        ],
    ),
    (
        "fail_macro_modes",
        &[
            ("`#[redbdber::key]` accepts no argument or `newtype`", 1),
            ("`#[redbdber::value]` accepts no argument or `newtype`", 1),
            ("duplicate `newtype` mode", 1),
        ],
    ),
    (
        "fail_newtype_shapes",
        &[
            (
                "`newtype` mode requires a single-field struct; enums are not supported",
                1,
            ),
            ("redbdber does not support unions", 1),
            (
                "`newtype` mode requires exactly one field; this type has none",
                1,
            ),
            (
                "`newtype` mode requires exactly one field; this type has more than one",
                1,
            ),
            (
                "redbdber newtype mode does not support generic type parameters",
                1,
            ),
            (
                "redbdber newtype mode does not support const generic parameters",
                1,
            ),
            (
                "redbdber payloads with lifetime parameters are not supported",
                1,
            ),
        ],
    ),
    ("fail_orderability", &[("ArchivedOrd", 1), ("f32", 1)]),
];

#[test]
fn ordering_annotation_compile_fail_ui() {
    let package_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture_manifest = package_dir.join("tests/ui/Cargo.toml");
    let workspace_dir = package_dir
        .parent()
        .and_then(Path::parent)
        .expect("redbdber package is nested under the workspace crates directory");
    let target_dir = workspace_dir.join("target/redbdber-ui");

    for (case, expected) in FAIL_CASES {
        let output = cargo_check(&fixture_manifest, &target_dir, case);
        assert!(
            !output.status.success(),
            "compile-fail case `{case}` unexpectedly succeeded\n{}",
            command_output(&output),
        );

        let stderr = String::from_utf8_lossy(&output.stderr);
        for &(required, minimum) in *expected {
            let actual = stderr.matches(required).count();
            assert!(
                actual >= minimum,
                "compile-fail group `{case}` contained `{required}` {actual} times; expected at \
                 least {minimum}\n{}",
                command_output(&output),
            );
        }

        if *case == "fail_helper_ownership" {
            assert!(
                !stderr.contains("cannot find attribute `redbdber`"),
                "helper-ownership case `{case}` leaked rustc's unknown-attribute diagnostic\n{}",
                command_output(&output),
            );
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
