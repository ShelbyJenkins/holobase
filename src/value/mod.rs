pub mod logical;
pub mod native;
pub mod rkyv;

#[derive(Debug, thiserror::Error)]
#[error("{operation} failed for {type_name}: {message}")]
pub struct ValueSerdeError {
    pub type_name: String,
    pub operation: &'static str,
    pub message: String,
}

impl ValueSerdeError {
    pub fn new(
        type_name: impl Into<String>,
        operation: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            type_name: type_name.into(),
            operation,
            message: message.into(),
        }
    }
}

/// Stable logical type slug for a `redb` key or value byte format.
///
/// This is a storage-format name, not a Rust type name. It should not mirror
/// module paths, struct names, crate names, or version strings. Rust code can
/// be renamed without changing this name as long as the stored byte format is
/// still compatible.
///
/// The accepted syntax is intentionally small: non-empty lowercase ASCII with
/// digits allowed and `-` as the only separator, for example `scheduled-job`,
/// `u64`, `utf8`, or `bytes-fixed`.
///
/// Table identity, schema versioning, migrations, and broader namespace policy
/// are handled by the table layer. This type only identifies the logical
/// key/value format family. Parameterized logical values may still include
/// their parameters in the final `redb::TypeName` returned by `type_name()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct LogicalTypeName(&'static str);

impl LogicalTypeName {
    pub const fn new(value: &'static str) -> Self {
        let bytes = value.as_bytes();

        if bytes.is_empty() {
            ::const_panic::concat_panic!(
                "invalid logical type name: \"",
                value,
                "\": must not be empty"
            );
        }

        let mut index = 0;

        while index < bytes.len() {
            match bytes[index] {
                b'a'..=b'z' | b'0'..=b'9' | b'-' => {}
                byte => {
                    ::const_panic::concat_panic!(
                        "invalid logical type name: \"",
                        value,
                        "\": invalid byte ",
                        byte,
                        " at index ",
                        index,
                        "; only lowercase ASCII letters, digits, and '-' are allowed"
                    );
                }
            }

            index += 1;
        }

        Self(value)
    }

    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}
