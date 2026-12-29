//! The characters that separate the parts of a schema id, which no name in it
//! may contain.
//!
//! Field and variant names are Rust identifiers, so only an implementation
//! written by hand can fail these checks.

/// Whether a schema id uses this byte as punctuation. `!`, `{` and `}` are only
/// reserved.
pub(crate) const fn is_schema_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b'!' | b'('
            | b')'
            | b'?'
            | b';'
            | b','
            | b':'
            | b'<'
            | b'>'
            | b'['
            | b']'
            | b'|'
            | b'{'
            | b'}'
    )
}

/// Whether this byte is an ASCII space or control character. UTF-8 never uses such a
/// byte inside another character.
pub(crate) const fn is_whitespace_or_control(byte: u8) -> bool {
    byte < 0x21 || byte == 0x7f
}

/// Rejects text that is empty or contains punctuation, a space or a control character.
/// `description` names the text in the message.
pub(crate) const fn validate_schema_text(text: &str, description: &str) {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        ::const_panic::concat_panic!("\n", description, " must not be empty");
    }

    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if is_schema_delimiter(byte) || byte == b'#' {
            ::const_panic::concat_panic!(
                "\n",
                description,
                " contains a reserved schema character",
                "\nvalue: ",
                text,
                "\nbyte index: ",
                index,
                "\nbyte: ",
                byte,
            );
        }

        if is_whitespace_or_control(byte) {
            ::const_panic::concat_panic!(
                "\n",
                description,
                " contains whitespace or a control character",
                "\nvalue: ",
                text,
                "\nbyte index: ",
                index,
            );
        }

        index += 1;
    }
}

/// Rejects a type name that a schema id already uses for `box(..)` or `result(..)`.
pub(crate) const fn validate_leaf_token(token: &str) {
    validate_schema_text(token, "schema leaf token");

    if const_str_eq(token, "box") || const_str_eq(token, "result") {
        ::const_panic::concat_panic!(
            "\nschema leaf token is reserved by the schema grammar",
            "\ntoken: ",
            token,
        );
    }
}

const fn const_str_eq(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len() != right.len() {
        return false;
    }

    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}
