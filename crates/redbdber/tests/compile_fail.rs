use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct CompileFailCase {
    name: &'static str,
    source: &'static str,
    main: &'static str,
    expected: &'static [&'static str],
}

struct CompilePassCase {
    name: &'static str,
    source: &'static str,
    main: &'static str,
    features: &'static [&'static str],
}

#[test]
fn redbdber_macro_compile_cases() {
    // These cases share a target dir for speed. Keep them under one test so nested cargo checks
    // cannot contend for that target dir through the outer test runner.
    redbdber_macro_compile_failures();
    redbdber_macro_compile_passes_with_enabled_features();
    redbdber_macro_compile_passes_without_features();
}

fn redbdber_macro_compile_failures() {
    let cases = [
        CompileFailCase {
            name: "over_aligned_field",
            source: r#"
#[repr(C, align(2))]
struct ArchivedBad(u8);

unsafe impl redbdber::rkyv::Portable for ArchivedBad {}

struct Bad(u8);

impl redbdber::rkyv::Archive for Bad {
    type Archived = ArchivedBad;
    type Resolver = ();

    fn resolve(&self, _resolver: Self::Resolver, out: redbdber::rkyv::Place<Self::Archived>) {
        unsafe {
            out.write_unchecked(ArchivedBad(self.0));
        }
    }
}

impl<S: redbdber::rkyv::rancor::Fallible + ?Sized> redbdber::rkyv::Serialize<S> for Bad {
    fn serialize(&self, _serializer: &mut S) -> Result<Self::Resolver, S::Error> {
        Ok(())
    }
}

impl<D: redbdber::rkyv::rancor::Fallible + ?Sized> redbdber::rkyv::Deserialize<Bad, D>
    for ArchivedBad
{
    fn deserialize(&self, _deserializer: &mut D) -> Result<Bad, D::Error> {
        Ok(Bad(self.0))
    }
}

unsafe impl redbdber::__private::RkyvAdmitted for Bad {}

#[redbdber::redbdber(value(encoded))]
struct Payload {
    field: Bad,
}
"#,
            main: "",
            expected: &[
                "type is not admissible",
                "archived alignment",
                "inside `assert_root_align_1::<Payload>`",
            ],
        },
        CompileFailCase {
            name: "non_admitted_field",
            source: r#"
#[derive(
    redbdber::rkyv::Archive,
    redbdber::rkyv::Serialize,
    redbdber::rkyv::Deserialize,
)]
#[rkyv(crate = ::redbdber::rkyv)]
struct Foreign(u64);

#[redbdber::redbdber(value(encoded))]
struct Payload {
    field: Foreign,
}
"#,
            main: r#"
assert_logical_value::<redbdber::Rkyv<Payload>>();
"#,
            expected: &["RkyvAdmitted", "Foreign"],
        },
        CompileFailCase {
            name: "non_admitted_vec_element",
            source: r#"
#[derive(
    redbdber::rkyv::Archive,
    redbdber::rkyv::Serialize,
    redbdber::rkyv::Deserialize,
)]
#[rkyv(crate = ::redbdber::rkyv)]
struct Foreign(u64);

#[redbdber::redbdber(value(encoded))]
struct Payload {
    fields: Vec<Foreign>,
}
"#,
            main: r#"
assert_logical_value::<redbdber::Rkyv<Payload>>();
"#,
            expected: &["RkyvAdmitted", "Foreign"],
        },
        CompileFailCase {
            name: "rkyv_attribute_rejection",
            source: r#"
#[redbdber::redbdber(value(encoded))]
struct Payload {
    #[rkyv(with = redbdber::rkyv::with::AsString)]
    value: String,
}
"#,
            main: "",
            expected: &["custom #[rkyv(...)] attributes are not supported"],
        },
        CompileFailCase {
            name: "unsupported_box_graph",
            source: r#"
#[redbdber::redbdber(value(encoded))]
struct Node {
    next: Option<Box<Node>>,
}
"#,
            main: r#"
assert_logical_value::<redbdber::Rkyv<Node>>();
"#,
            expected: &["RkyvAdmitted", "Box"],
        },
        CompileFailCase {
            name: "recursive_graph",
            source: r#"
#[redbdber::redbdber(value(encoded))]
struct Node {
    children: Vec<Node>,
}
"#,
            main: r#"
assert_logical_value::<redbdber::Rkyv<Node>>();
"#,
            expected: &["RkyvAdmitted"],
        },
        CompileFailCase {
            name: "generic_rkyv_payload",
            source: r#"
#[redbdber::redbdber(value(encoded))]
struct Page<T> {
    items: Vec<T>,
}
"#,
            main: "",
            expected: &["rkyv payloads cannot be generic"],
        },
        CompileFailCase {
            name: "const_generic_rkyv_payload",
            source: r#"
#[redbdber::redbdber(value(encoded))]
struct Fixed<const N: usize> {
    data: [u8; N],
}
"#,
            main: "",
            expected: &["rkyv payloads cannot be const-generic"],
        },
        CompileFailCase {
            name: "native_multi_field",
            source: r#"
#[redbdber::redbdber(key(native))]
struct Pair(u64, u64);
"#,
            main: "",
            expected: &["native storage requires exactly one field"],
        },
        CompileFailCase {
            name: "native_non_native_repr",
            source: r#"
struct Inner(u64);

#[redbdber::redbdber(value(native))]
struct Wrapper(Inner);
"#,
            main: r#"
assert_logical_value::<Wrapper>();
"#,
            expected: &["ValueCodec", "Inner"],
        },
        CompileFailCase {
            name: "bare_attribute",
            source: r#"
#[redbdber::redbdber]
struct Bare(u64);
"#,
            main: "",
            expected: &["needs at least one storage spec", "key(native)"],
        },
        CompileFailCase {
            name: "serde_json_disabled",
            source: r#"
#[redbdber::redbdber(value(encoded(serde_json)))]
struct Payload {
    value: String,
}
"#,
            main: "",
            expected: &["requires the `redbdber/serde-json` feature"],
        },
    ];

    for case in cases {
        assert_compile_fails(case);
    }
}

fn redbdber_macro_compile_passes_with_enabled_features() {
    let cases = [CompilePassCase {
        name: "serde_json_enabled",
        source: r#"
#[redbdber::redbdber(value(encoded(serde_json)))]
struct Payload {
    value: String,
}
"#,
        main: r#"
assert_logical_value::<redbdber::Json<Payload>>();
"#,
        features: &["serde-json"],
    }];

    for case in cases {
        assert_compile_passes(case);
    }
}

fn redbdber_macro_compile_passes_without_features() {
    let cases = [
        CompilePassCase {
            name: "rkyv_value_payload",
            source: r#"
#[redbdber::redbdber(value(encoded))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Payload {
    id: u64,
    name: String,
}
"#,
            main: r#"
assert_logical_value::<redbdber::Rkyv<Payload>>();
"#,
            features: &[],
        },
        CompilePassCase {
            name: "rkyv_key_payload",
            source: r#"
#[redbdber::redbdber(key(encoded))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key(u64);
"#,
            main: r#"
assert_logical_key::<redbdber::Rkyv<Key>>();
"#,
            features: &[],
        },
        CompilePassCase {
            name: "rkyv_nested_generic_container",
            source: r#"
#[redbdber::redbdber(value(encoded))]
struct Tags(Vec<String>);
"#,
            main: r#"
assert_logical_value::<redbdber::Rkyv<Tags>>();
"#,
            features: &[],
        },
        CompilePassCase {
            name: "rkyv_admitted_field_forces_payload_admission",
            source: r#"
#[redbdber::redbdber(value(encoded))]
struct Foreign(u64);

#[redbdber::redbdber(value(encoded))]
struct Payload {
    field: Foreign,
}
"#,
            main: r#"
fn assert_rkyv_admitted<T: redbdber::__private::RkyvAdmitted>() {}
assert_rkyv_admitted::<Payload>();
"#,
            features: &[],
        },
        CompilePassCase {
            name: "native_and_rkyv_value_on_same_type",
            source: r#"
#[redbdber::redbdber(value(native), value(encoded))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Both(u64);
"#,
            main: r#"
assert_logical_value::<Both>();
assert_logical_value::<redbdber::Rkyv<Both>>();
"#,
            features: &[],
        },
        CompilePassCase {
            name: "native_key_newtype",
            source: r#"
#[redbdber::redbdber(key(native))]
struct JobId(u64);
"#,
            main: r#"
assert_logical_key::<JobId>();
"#,
            features: &[],
        },
        CompilePassCase {
            name: "rkyv_enum_value",
            source: r#"
#[redbdber::redbdber(value(encoded))]
enum Event {
    Started { id: u64, name: String },
    Finished(u64),
    Cancelled,
}
"#,
            main: r#"
assert_logical_value::<redbdber::Rkyv<Event>>();
"#,
            features: &[],
        },
        CompilePassCase {
            name: "rkyv_key_and_value_dedup_downstream",
            source: r#"
#[redbdber::redbdber(key(encoded), value(encoded))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Thing(u64);
"#,
            main: r#"
assert_logical_value::<redbdber::Rkyv<Thing>>();
assert_logical_key::<redbdber::Rkyv<Thing>>();
"#,
            features: &[],
        },
    ];

    for case in cases {
        assert_compile_passes(case);
    }
}

fn assert_compile_fails(case: CompileFailCase) {
    let crate_dir = write_case_crate(case.name, case.source, case.main, &[]);
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .arg("check")
        .arg("--manifest-path")
        .arg(crate_dir.join("Cargo.toml"))
        .arg("--quiet")
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TARGET_DIR", ui_root().join("target"))
        .output()
        .unwrap_or_else(|error| panic!("failed to run cargo for {}: {error}", case.name));

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let output_text = format!("{stdout}\n{stderr}");

    assert!(
        !output.status.success(),
        "expected {} to fail, but it passed",
        case.name
    );

    for expected in case.expected {
        assert!(
            output_text.contains(expected),
            "expected output for {} to contain `{}`\n\n{}",
            case.name,
            expected,
            output_text
        );
    }
}

fn assert_compile_passes(case: CompilePassCase) {
    let crate_dir = write_case_crate(case.name, case.source, case.main, case.features);
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .arg("check")
        .arg("--manifest-path")
        .arg(crate_dir.join("Cargo.toml"))
        .arg("--quiet")
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TARGET_DIR", ui_root().join("target"))
        .output()
        .unwrap_or_else(|error| panic!("failed to run cargo for {}: {error}", case.name));

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let output_text = format!("{stdout}\n{stderr}");

    assert!(
        output.status.success(),
        "expected {} to pass, but it failed\n\n{}",
        case.name,
        output_text
    );
}

fn write_case_crate(name: &str, source: &str, main: &str, features: &[&str]) -> PathBuf {
    let root = ui_root().join(format!("{}-{name}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root)
            .unwrap_or_else(|error| panic!("failed to clear {}: {error}", root.display()));
    }
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|error| panic!("failed to create {}: {error}", root.display()));

    let redbdber_path = Path::new(env!("CARGO_MANIFEST_DIR"));
    let redbdber_path = redbdber_path.to_string_lossy().replace('\\', "\\\\");
    let redbdber_dependency = if features.is_empty() {
        format!(r#"{{ path = "{redbdber_path}" }}"#)
    } else {
        let features = features
            .iter()
            .map(|feature| format!(r#""{feature}""#))
            .collect::<Vec<_>>()
            .join(", ");
        format!(r#"{{ path = "{redbdber_path}", features = [{features}] }}"#)
    };

    fs::write(
        root.join("Cargo.toml"),
        format!(
            r#"[package]
name = "redbdber-ui-{name}"
version = "0.0.0"
edition = "2024"

[dependencies]
redbdber = {redbdber_dependency}

[workspace]
"#
        ),
    )
    .unwrap_or_else(|error| panic!("failed to write Cargo.toml for {name}: {error}"));

    fs::write(
        root.join("src/main.rs"),
        format!(
            r#"
{source}

fn assert_logical_value<T: redbdber::logical::adapter::LogicalValue>() {{}}
fn assert_logical_key<T: redbdber::logical::adapter::LogicalKey>() {{}}

fn main() {{
    {main}
}}
"#
        ),
    )
    .unwrap_or_else(|error| panic!("failed to write source for {name}: {error}"));

    root
}

fn ui_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("redbdber crate should be inside the workspace")
        .join("target/redbdber-ui-tests")
}
