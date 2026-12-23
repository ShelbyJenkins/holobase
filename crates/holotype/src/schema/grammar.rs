//! The reserved alphabet shared by every persistent name.
//!
//! A name written into a schema id has to survive being read back out of it, so
//! it may not contain the punctuation the encoding uses to separate its parts.
//! The predicates are here rather than beside one of the readers because the
//! alphabet is a property of the encoding, and several unrelated shapes
//! validate against it.
//!
//! Nothing user-written reaches these checks. Every name they see is a Rust
//! identifier the attribute derived, a path the attribute rendered, or a
//! literal this crate wrote, and all three pass by construction. What they
//! stand against is a forged [`Sealed`](crate::logical::sealed::Sealed) impl
//! handing in a `TS!()` that is none of those. A caller's own name for a record
//! is checked by [`RecordName`](crate::identity::RecordName) instead, against
//! different rules, and never arrives here.
//!
//! That narrow purpose sets the depth. A reserved character breaks readback and
//! is rejected. Anything that merely reads oddly is not this module's problem,
//! so the scan is over bytes and stops at ASCII.

/// Reports whether a byte is punctuation the schema grammar reserves.
///
/// `{` and `}` are unused by the builders today and held anyway, so adding a
/// shape that needs them cannot be blocked by a name already in a database.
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

/// Reports whether a byte is ASCII whitespace or an ASCII control character.
///
/// A byte test rather than a character test, which is exact rather than a
/// shortcut: UTF-8 encodes every multi-byte sequence entirely above `0x7f`, so
/// no byte in this range can belong to one and no decoding is needed to be sure
/// of it. Non-ASCII spacing passes, and is meant to: it renders an id that
/// still reads back correctly.
pub(crate) const fn is_whitespace_or_control(byte: u8) -> bool {
    byte < 0x21 || byte == 0x7f
}

/// Rejects text that cannot appear verbatim in a persistent name.
///
/// `description` names what is being checked so one predicate can serve
/// several shapes without blurring their diagnostics.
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

/// Rejects a terminal token that the grammar has already spoken for.
///
/// A leaf renders as its token with no delimiters around it, so a token equal
/// to a reserved word would render an id that reads back as a different shape.
pub(crate) const fn validate_leaf_token(token: &str) {
    validate_schema_text(token, "schema leaf token");

    if const_str_eq(token, "box")
        || const_str_eq(token, "result")
        || const_str_eq(token, "order")
        || const_str_eq(token, "payload")
    {
        ::const_panic::concat_panic!(
            "\nschema leaf token is reserved by the schema grammar",
            "\ntoken: ",
            token,
        );
    }
}

/// Rejects a nominal wrapper name that is not a `::`-separated path.
///
/// The name is what makes a newtype nominal, so it carries the definition path
/// and is checked against the alphabet with `:` allowed only in pairs.
pub(crate) const fn validate_newtype_name(name: &str) {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        ::const_panic::concat_panic!("\nschema newtype name must not be empty");
    }

    let mut index = 0;
    let mut segment_start = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b':' {
            if index == segment_start || index + 1 >= bytes.len() || bytes[index + 1] != b':' {
                ::const_panic::concat_panic!(
                    "\nschema newtype name must use '::' between non-empty path segments",
                    "\nname: ",
                    name,
                    "\nbyte index: ",
                    index,
                );
            }

            index += 2;
            segment_start = index;
            if segment_start == bytes.len() {
                ::const_panic::concat_panic!(
                    "\nschema newtype name must not end with '::'",
                    "\nname: ",
                    name,
                );
            }
            continue;
        }

        if (byte != b':' && is_schema_delimiter(byte)) || byte == b'#' {
            ::const_panic::concat_panic!(
                "\nschema newtype name contains a reserved schema character",
                "\nname: ",
                name,
                "\nbyte index: ",
                index,
                "\nbyte: ",
                byte,
            );
        }

        if is_whitespace_or_control(byte) {
            ::const_panic::concat_panic!(
                "\nschema newtype name contains whitespace or a control character",
                "\nname: ",
                name,
                "\nbyte index: ",
                index,
            );
        }
        index += 1;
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
