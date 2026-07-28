use std::{
    path::Path,
    process::{Command, Output},
};

const FAIL_CASES: &[(&str, &[(&str, usize)])] = &[
    (
        "fail_helper_syntax",
        &[
            ("duplicate `payload` on this field", 1),
            ("the first `payload` was specified here", 1),
            ("`payload` applies to fields, not enum variants", 1),
            ("`payload` applies to fields, not the item", 1),
            (
                "field helper must be `#[redbdber(payload)]` or `#[redbdber(<position>)]`",
                3,
            ),
            ("field helpers accept `payload` or an integer position", 3),
        ],
    ),
    (
        "fail_helper_ownership",
        &[
            ("`#[derive(RkyvAdmitted)]` has been retired", 3),
            (
                "`#[redbdber(newtype)]` delegates schema and ordering and does not accept helpers",
                2,
            ),
        ],
    ),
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
            ("duplicate ordering position on this child", 2),
            ("the first ordering position was specified here", 3),
            ("ordering positions must be a unique permutation of 0..N", 3),
            ("position 0 is duplicated", 1),
            (
                "ordering positions must be unsuffixed nonnegative integer literals representable as `u64`",
                4,
            ),
            (
                "`payload` fields are stored but are not part of ordering and cannot also be positioned",
                2,
            ),
            ("the ordering position was specified here", 2),
            (
                "ordering positions apply to fields and enum variants, not the item",
                1,
            ),
            (
                "field helper must be `#[redbdber(payload)]` or `#[redbdber(<position>)]`",
                1,
            ),
        ],
    ),
    (
        "fail_macro_modes",
        &[
            ("unknown `redbdber` mode", 1),
            ("duplicate `newtype` mode", 1),
            ("duplicate `admitted` mode", 1),
            ("conflicting `redbdber` modes", 1),
            (
                "trailing punctuation is not accepted in `#[redbdber(...)]`",
                2,
            ),
        ],
    ),
    (
        "fail_unsupported_shapes",
        &[
            ("explicit enum discriminants are not supported", 1),
            ("enum `repr` attributes are not supported", 1),
            ("conditional members are not supported", 7),
            ("custom `#[rkyv(...)]` attributes are not supported", 1),
            ("#[repr(packed)] is not supported", 4),
        ],
    ),
    (
        "fail_removed_derive",
        &[("`#[derive(RkyvAdmitted)]` has been retired", 1)],
    ),
    ("fail_clean_item", &[("unknown `redbdber` mode", 1)]),
    (
        "fail_local_newtype",
        &[("cannot find type `Id` in module `self`", 2)],
    ),
    (
        "fail_unsupported_item",
        &[("expected one of: `struct`, `enum`, `union`", 1)],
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
    (
        "fail_orderability",
        &[("ArchivedOrd", 1), ("AdmissionOnly", 1)],
    ),
];

#[test]
fn redbdber_attribute_compile_fail_ui() {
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

        if matches!(*case, "fail_helper_ownership" | "fail_unsupported_shapes") {
            assert!(
                !stderr.contains("cannot find attribute"),
                "helper-ownership case `{case}` leaked rustc's unknown-attribute diagnostic\n{}",
                command_output(&output),
            );
        }

        if matches!(*case, "fail_clean_item" | "fail_unsupported_item") {
            assert!(
                !stderr.contains("cannot find type"),
                "clean-item case `{case}` dropped the annotated type after a macro error\n{}",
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
