//! Where a schema id is built, and the only place its punctuation appears.
//!
//! Every builder here takes children that are *already rendered* and returns
//! the shape containing them. That is what keeps the grammar in one file: a
//! caller supplies names and child ids, never a delimiter, so changing how a
//! shape renders is changing one function rather than every macro expansion
//! that ever ran.
//!
//! Ids compose because a child is read, not re-rendered. `Vec<Vec<u8>>` reads
//! `Vec<u8>`'s id, which read `u8`'s, and no shape ever walks a structure it
//! did not build.
//!
//! # Two paths, and why there have to be two
//!
//! A shape whose members are known concretely can *measure* its id and then
//! write straight into an array of exactly that length. Nothing is copied twice
//! and no maximum applies. That is [`fields_len`]/[`fields_into`] and its
//! siblings, and every `#[redbdber]` expansion takes it.
//!
//! A shape that is generic cannot, because an array's length is part of its
//! type and `2 + T::SCHEMA_ID.len()` is not a length the compiler can name. It
//! has nowhere to put the bytes but a buffer of one fixed size, so it gets
//! [`Encoded`] and the ceiling that comes with it. Only the containers below
//! are in that position. [`const_schema_id`](crate::const_schema_id) is that
//! constraint written out as code, including the version that does not compile.

use super::{
    catalog::{FieldDesc, VariantDesc},
    grammar::{validate_leaf_token, validate_newtype_name, validate_schema_text},
};

// ------------------------------------------------------------------------- //
// The exact path: concrete shapes, measured then written
// ------------------------------------------------------------------------- //
//
// Each shape is a pair. The two halves walk the same members in the same order
// and are the one place their delimiters appear, so a change has to be made
// twice — which is why every renderer ends by checking the length it produced
// against the length that was measured.

/// A project-owned terminal token, such as `u64`.
///
/// A leaf is its token, so there is nothing to render: it validates and hands
/// the token back.
pub const fn leaf(token: &'static str) -> &'static str {
    validate_leaf_token(token);
    token
}

/// The length of the nominal wrapper `!name(inner)`.
pub const fn newtype_len(name: &str, inner: &str) -> usize {
    validate_newtype_name(name);
    // '!', '(' and ')'.
    3 + name.len() + inner.len()
}

/// Renders `!name(inner)`, sized by [`newtype_len`].
///
/// `name` is definition-qualified, which is what makes the wrapper nominal:
/// two newtypes with the same inner type and different paths are different
/// schemas.
pub const fn newtype_into<const LENGTH: usize>(name: &str, inner: &str) -> [u8; LENGTH] {
    let mut rendered = [0u8; LENGTH];
    let mut at = 0;

    at = write_str(&mut rendered, at, "!");
    at = write_str(&mut rendered, at, name);
    at = write_str(&mut rendered, at, "(");
    at = write_str(&mut rendered, at, inner);
    at = write_str(&mut rendered, at, ")");

    assert_rendered(at, LENGTH);
    rendered
}

/// The length of `<(name:id),...>` for a record's declared fields.
pub const fn fields_len<Owner: ?Sized>(declared: &[FieldDesc<Owner>]) -> usize {
    // '<' and '>'.
    let mut length = 2;

    let mut position = 0;
    while position < declared.len() {
        if position != 0 {
            length += 1;
        }

        let field = &declared[position];
        validate_schema_text(field.name().encode(), "schema field name");
        // '(', the separator, and ')'.
        length += 3 + field.name().len() + field.value_id().len();
        position += 1;
    }

    length
}

/// Renders `<(name:id),...>`, sized by [`fields_len`].
///
/// A field comparison skips renders `(name|id)` instead of `(name:id)`.
pub const fn fields_into<Owner: ?Sized, const LENGTH: usize>(
    declared: &[FieldDesc<Owner>],
) -> [u8; LENGTH] {
    let mut rendered = [0u8; LENGTH];
    let mut at = write_str(&mut rendered, 0, "<");

    let mut position = 0;
    while position < declared.len() {
        if position != 0 {
            at = write_str(&mut rendered, at, ",");
        }

        let field = &declared[position];
        at = write_str(&mut rendered, at, "(");
        at = write_str(&mut rendered, at, field.name().encode());
        at = write_str(
            &mut rendered,
            at,
            if field.is_compared() { ":" } else { "|" },
        );
        at = write_str(&mut rendered, at, field.value_id());
        at = write_str(&mut rendered, at, ")");
        position += 1;
    }

    at = write_str(&mut rendered, at, ">");
    assert_rendered(at, LENGTH);
    rendered
}

/// The length of `[name:id|...]` for an enum's declared variants.
pub const fn variants_len<Owner: ?Sized>(declared: &[VariantDesc<Owner>]) -> usize {
    // '[' and ']'.
    let mut length = 2;

    let mut position = 0;
    while position < declared.len() {
        if position != 0 {
            length += 1;
        }

        let variant = &declared[position];
        validate_schema_text(variant.name().encode(), "schema variant name");
        // ':'.
        length += 1 + variant.name().len() + variant.payload_id().len();
        position += 1;
    }

    length
}

/// Renders `[name:id|...]`, sized by [`variants_len`].
pub const fn variants_into<Owner: ?Sized, const LENGTH: usize>(
    declared: &[VariantDesc<Owner>],
) -> [u8; LENGTH] {
    let mut rendered = [0u8; LENGTH];
    let mut at = write_str(&mut rendered, 0, "[");

    let mut position = 0;
    while position < declared.len() {
        if position != 0 {
            at = write_str(&mut rendered, at, "|");
        }

        let variant = &declared[position];
        at = write_str(&mut rendered, at, variant.name().encode());
        at = write_str(&mut rendered, at, ":");
        at = write_str(&mut rendered, at, variant.payload_id());
        position += 1;
    }

    at = write_str(&mut rendered, at, "]");
    assert_rendered(at, LENGTH);
    rendered
}

const fn write_str(rendered: &mut [u8], mut at: usize, text: &str) -> usize {
    let text = text.as_bytes();
    let mut index = 0;
    while index < text.len() {
        if at == rendered.len() {
            ::const_panic::concat_panic!(
                "\nrendered schema id is longer than its measured length",
                "\nmeasured: ",
                rendered.len(),
            );
        }
        rendered[at] = text[index];
        at += 1;
        index += 1;
    }
    at
}

const fn assert_rendered(written: usize, expected: usize) {
    ::const_panic::concat_assert!(
        written == expected,
        "\nrendered schema id length does not match its measured length",
        "\nmeasured: ",
        expected,
        "\nrendered: ",
        written,
    );
}

/// Materializes a record's schema id, sized exactly.
///
/// One macro per shape, rather than one macro that takes the shape as a word.
/// The shape decides which measure/render pair expands, and a pair has to be
/// named together — a caller pairing them by hand could pair them wrongly — so
/// the choice belongs in the name of the thing being invoked rather than in an
/// argument nothing checks. The argument that is left is a type, and naming a
/// type that is not a record is a trait-bound error against
/// [`FieldsSchema`](super::catalog::FieldsSchema).
///
/// Concrete only, which is the shape of the problem rather than a limitation:
/// the `const LENGTH` inside is a separate item and cannot see an enclosing
/// generic parameter.
#[macro_export]
macro_rules! fields_schema_id {
    ($owner:ty) => {{
        use $crate::schema::__private as __schema;
        const DECLARED: &[__schema::FieldDesc<$owner>] = <$owner as __schema::FieldsSchema>::FIELDS;
        const LENGTH: usize = __schema::fields_len(DECLARED);
        const RENDERED: [u8; LENGTH] = __schema::fields_into::<$owner, LENGTH>(DECLARED);
        __schema::finish(&RENDERED)
    }};
}

/// Materializes an enum's schema id, sized exactly.
///
/// The [`fields_schema_id!`](crate::fields_schema_id) of enums, and separate
/// from it for the same reason.
#[macro_export]
macro_rules! variants_schema_id {
    ($owner:ty) => {{
        use $crate::schema::__private as __schema;
        const DECLARED: &[__schema::VariantDesc<$owner>] =
            <$owner as __schema::VariantsSchema>::VARIANTS;
        const LENGTH: usize = __schema::variants_len(DECLARED);
        const RENDERED: [u8; LENGTH] = __schema::variants_into::<$owner, LENGTH>(DECLARED);
        __schema::finish(&RENDERED)
    }};
}

/// Materializes a nominal wrapper's schema id, sized exactly.
///
/// The one shape whose id is not decided by its type alone: `name` is the
/// definition path, which is what makes the wrapper nominal, and a path is a
/// `&'static str` expression rather than something a type can carry.
#[macro_export]
macro_rules! newtype_schema_id {
    ($name:expr, $inner:ty) => {{
        use $crate::schema::__private as __schema;
        const INNER: &str = <$inner as $crate::logical::Storable>::SCHEMA_ID;
        const LENGTH: usize = __schema::newtype_len($name, INNER);
        const RENDERED: [u8; LENGTH] = __schema::newtype_into::<LENGTH>($name, INNER);
        __schema::finish(&RENDERED)
    }};
}

/// Borrows a rendered id, rejecting the one way it can be malformed.
///
/// Separate from the macros so each one stays three lines a reader can check.
pub const fn finish(rendered: &'static [u8]) -> &'static str {
    match core::str::from_utf8(rendered) {
        Ok(id) => id,
        Err(_) => panic!("rendered schema id is not valid UTF-8"),
    }
}

// ------------------------------------------------------------------------- //
// The buffered path: generic containers only
// ------------------------------------------------------------------------- //

/// Capacity of the buffer a *generic* shape renders into.
///
/// Nothing concrete is bounded by this. A container is, because it has no other
/// option: it cannot size an array by its own parameter, so it needs one width
/// that fits every instantiation. Exceeding it is a compile error naming the
/// type that overflowed, and the fix is to raise this number — it costs nothing
/// at runtime and only const-eval scratch at build time.
pub const SCHEMA_ID_CAPACITY: usize = 512;

/// A generic container's schema id.
///
/// Every method is `const` and takes `self` by value, so a container renders as
/// one expression and the result is an associated const rather than something a
/// caller could append to later.
#[derive(Copy, Clone)]
pub struct Encoded {
    bytes: [u8; SCHEMA_ID_CAPACITY],
    len: usize,
}

impl Encoded {
    /// Starts an empty id.
    pub const fn new() -> Self {
        Self {
            bytes: [0; SCHEMA_ID_CAPACITY],
            len: 0,
        }
    }

    /// Appends one ASCII delimiter.
    pub const fn push(mut self, byte: u8) -> Self {
        if self.len == SCHEMA_ID_CAPACITY {
            ::const_panic::concat_panic!(
                "\nschema id exceeds the container buffer capacity",
                "\ncapacity: ",
                SCHEMA_ID_CAPACITY,
            );
        }
        self.bytes[self.len] = byte;
        self.len += 1;
        self
    }

    /// Appends an already-rendered id.
    pub const fn push_str(mut self, text: &str) -> Self {
        let text = text.as_bytes();
        let mut index = 0;
        while index < text.len() {
            self = self.push(text[index]);
            index += 1;
        }
        self
    }

    /// Appends a decimal length, for the shape whose arity is part of its id.
    pub const fn push_usize(mut self, value: usize) -> Self {
        if value >= 10 {
            self = self.push_usize(value / 10);
        }
        self.push(b'0' + (value % 10) as u8)
    }

    /// The rendered length.
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Whether nothing has been rendered.
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Borrows the rendered id out of the buffer.
    pub const fn as_str(&self) -> &str {
        let (rendered, _) = self.bytes.split_at(self.len);
        match core::str::from_utf8(rendered) {
            Ok(id) => id,
            Err(_) => panic!("rendered schema id is not valid UTF-8"),
        }
    }
}

impl Default for Encoded {
    fn default() -> Self {
        Self::new()
    }
}

/// An out-of-line boxed child, rendered as `box(inner)`.
pub const fn boxed(inner: &str) -> Encoded {
    Encoded::new().push_str("box(").push_str(inner).push(b')')
}

/// A repeated child whose length is not part of the schema, rendered as
/// `(inner)`.
pub const fn sequence(item: &str) -> Encoded {
    Encoded::new().push(b'(').push_str(item).push(b')')
}

/// An optional child, rendered as `?(inner)`.
pub const fn optional(inner: &str) -> Encoded {
    Encoded::new().push_str("?(").push_str(inner).push(b')')
}

/// A fixed-length repeated child, rendered as `(inner;length)`.
pub const fn array(item: &str, length: usize) -> Encoded {
    Encoded::new()
        .push(b'(')
        .push_str(item)
        .push(b';')
        .push_usize(length)
        .push(b')')
}

/// Positional children, rendered as `()`, `(u8,)`, or `(u8,string)`.
///
/// A one-element tuple keeps a trailing comma so it cannot be read back as a
/// parenthesized single schema.
pub const fn tuple(elements: &[&str]) -> Encoded {
    let mut encoded = Encoded::new().push(b'(');

    let mut position = 0;
    while position < elements.len() {
        if position != 0 {
            encoded = encoded.push(b',');
        }
        encoded = encoded.push_str(elements[position]);
        position += 1;
    }

    if elements.len() == 1 {
        encoded = encoded.push(b',');
    }
    encoded.push(b')')
}

/// Named variants, for the one enum that is generic where it is declared.
///
/// The buffered twin of [`variants_into`]. `Result<T, E>` cannot size an array
/// by `T` and `E`, so it renders here; a `#[redbdber]` enum does not.
pub const fn variants<Owner: ?Sized>(declared: &[VariantDesc<Owner>]) -> Encoded {
    let mut encoded = Encoded::new().push(b'[');

    let mut position = 0;
    while position < declared.len() {
        if position != 0 {
            encoded = encoded.push(b'|');
        }

        let variant = &declared[position];
        validate_schema_text(variant.name().encode(), "schema variant name");
        encoded = encoded
            .push_str(variant.name().encode())
            .push(b':')
            .push_str(variant.payload_id());
        position += 1;
    }

    encoded.push(b']')
}
