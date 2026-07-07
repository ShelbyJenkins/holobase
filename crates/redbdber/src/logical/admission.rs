//! Admission for the direct redb-backed rkyv path.
//!
//! [`Storable`](super::Storable) says how a *root* is stored. Admission
//! answers a different question about *every* type reachable from that root
//! through the archived graph: does its archived form need only byte
//! alignment? Roots and reachable types are different sets, so this lives on
//! its own marker rather than on `Storable` — a nested type like `String`
//! already has a native `Storable` meaning that has nothing to do with its
//! archived shape.
//!
//! The division of responsibility:
//!
//! - **This module** owns the marker, the compile-time checks, and the
//!   audited floor of foreign types.
//! - **`#[derive(RkyvAdmitted)]`** (from `redbdber-derive`) owns the one
//!   thing ordinary code cannot do: reading a struct or enum and listing its
//!   field and variant payload types, so those types can be required to be
//!   members. It emits the membership impl (with one bound per field), the
//!   eager root witness, and the size-sum cross-check.

use super::*;

/// Membership marker for the direct redb-backed rkyv path.
///
/// # Safety
///
/// Implementing this asserts that `Archived<Self>` and every archived object
/// reachable from it have alignment 1 under the pinned rkyv config
/// (little-endian, 32-bit pointer width, unaligned).
///
/// Use `#[derive(RkyvAdmitted)]` for your own structs and enums: it emits
/// this impl with a membership bound per field, plus the eager witnesses, so
/// the claim is discharged mechanically. A hand-written impl is a hand
/// audit, which means:
///
/// - putting an eager root witness beside the impl:
///   `const _: () = assert_root_align_1::<MyType>();`
/// - checking that every field type — and every type reached out-of-line
///   through containers — is itself `RkyvAdmitted`.
///
/// # Compile-time checks
///
/// Three `const fn`s carry this trait's machine-checked side. They are free
/// functions rather than associated items because their bodies need
/// `Self: Archive` bounds the marker deliberately does not impose, because
/// associated consts are evaluated lazily (each admission would still need
/// its own eager anchor), and because `const fn` cannot appear in a trait on
/// stable — see the functions themselves for their roles:
///
/// - [`assert_root_align_1`] — the root witness; emitted at every admitted
///   type's definition (by the derive, or by hand beside a manual impl).
/// - [`assert_archived_size_sum`] — the no-padding/completeness cross-check;
///   emitted by the derive for structs.
/// - [`assert_admitted`] — the membership gate + root backstop; emitted by
///   `#[derive(Storable)]` (or written by hand) at the top of `Storable::bytes` and
///   `Storable::view`.
pub unsafe trait RkyvAdmitted {
    /// Structural schema for identity rendering. NOTE: the `unsafe` on this
    /// trait still covers *only* the alignment/reachability promise. A wrong
    /// SCHEMA is a migration-detection bug, never UB.
    const SCHEMA: &'static Schema;
}

pub enum Schema {
    Leaf(&'static str),
    List(&'static Schema),
    Optional(&'static Schema),
    Array(u64, &'static Schema),
    Tuple(&'static [&'static Schema]),
    Struct(&'static [Field]),
    Enum(&'static [Variant]),
}

impl Schema {
    pub fn render(&self) -> String {
        match self {
            Schema::Leaf(tok) => tok.to_string(),
            Schema::List(inner) => format!("({})", inner.render()),
            Schema::Optional(inner) => format!("?({})", inner.render()),
            Schema::Array(n, inner) => format!("({};{})", inner.render(), n),
            Schema::Tuple(elems) => {
                let inner = elems
                    .iter()
                    .map(|e| e.render())
                    .collect::<Vec<_>>()
                    .join(",");
                if elems.len() == 1 {
                    format!("({inner},)")
                } else {
                    format!("({inner})")
                }
            }
            Schema::Struct(fields) => fields
                .iter()
                .map(|f| f.render())
                .collect::<Vec<_>>()
                .join(","),
            Schema::Enum(variants) => format!(
                "[{}]",
                variants
                    .iter()
                    .map(|v| v.render())
                    .collect::<Vec<_>>()
                    .join("|")
            ),
        }
    }
}

pub struct Field {
    pub name: &'static str,
    pub schema: &'static Schema,
}

impl Field {
    pub fn render(&self) -> String {
        format!("({}:{})", self.name, self.schema.render())
    }
}

pub struct Variant {
    pub name: &'static str,
    /// Payload shape. The derive maps unit variants to `&Schema::Leaf("unit")`,
    /// tuple variants to `Schema::Tuple`, and struct variants to `Schema::Struct`.
    pub schema: &'static Schema,
}

impl Variant {
    pub fn render(&self) -> String {
        format!("{}:{}", self.name, self.schema.render())
    }
}

/// Compile-time assertion that `Archived<T>`'s root has alignment 1.
///
/// By the alignment max rule this also proves every *inline* archived
/// sub-object of `T` (struct fields, enum payloads, array/tuple elements)
/// has alignment 1. Out-of-line data (vector elements, string bytes) is
/// covered separately: each such element type is required to be
/// [`RkyvAdmitted`], and every admitted type has its own root checked here —
/// derived types by the witness the derive emits at their definition, floor
/// types by a witness next to their impl.
pub const fn assert_root_align_1<T>()
where
    T: ::rkyv::Archive,
    ::rkyv::Archived<T>: Sized,
{
    let archived_align = ::core::mem::align_of::<::rkyv::Archived<T>>();
    ::const_panic::concat_assert!(
        archived_align == 1,
        "\ntype is not admissible on the direct redb rkyv path",
        "\nrequired alignment: 1",
        "\narchived alignment: ",
        archived_align,
    );
}

/// Compile-time assertion that `Archived<T>`'s size equals the sum of its
/// archived field sizes, i.e. that the archived struct has no padding and
/// that its inline layout is exactly the types the membership bounds
/// describe.
///
/// With every archived object at alignment 1 there is nothing to pad, so any
/// mismatch means the emitted field list and the real layout have drifted —
/// for example, a serialization override that slipped past the derive's
/// rejections. `#[derive(RkyvAdmitted)]` emits a call to this for structs;
/// the identity does not hold for enums (tag + max payload, not a sum).
pub const fn assert_archived_size_sum<T>(field_size_sum: usize)
where
    T: ::rkyv::Archive,
    ::rkyv::Archived<T>: Sized,
{
    let archived_size = ::core::mem::size_of::<::rkyv::Archived<T>>();
    ::const_panic::concat_assert!(
        archived_size == field_size_sum,
        "\narchived struct layout does not match its declared fields",
        "\narchived size: ",
        archived_size,
        "\nsum of archived field sizes: ",
        field_size_sum,
    );
}

/// The gate a hand-written rkyv [`Storable`](super::Storable) impl calls at
/// the top of `bytes` and `view`:
///
/// ```text
/// const { assert_admitted::<MyType>() };
/// ```
///
/// This is the enforcement point tying storage to admission: the bound fails
/// to compile for a non-admitted type, and the root check runs again as a
/// backstop in case the eager witness beside a hand-written admission was
/// forgotten.
pub const fn assert_admitted<T>()
where
    T: RkyvAdmitted + ::rkyv::Archive,
    ::rkyv::Archived<T>: Sized,
{
    assert_root_align_1::<T>();
}

// --- the floor ---------------------------------------------------------- //
//
// Hand-audited admissions for foreign types: things that can be *nested* in
// a stored type but cannot annotate themselves. Scoped to the storage
// engine's value palette; it does not grow with the domain model, because
// every struct and enum a user writes registers itself through the derive.

/// Admits a leaf type and forces its root witness. A leaf can be reached
/// *only* out-of-line (e.g. solely as a vector element), in which case
/// nothing else would ever force its alignment — the witness forces it
/// regardless.
macro_rules! admit_leaf {
    ($($t:ty => $token:literal),* $(,)?) => {$(
        unsafe impl RkyvAdmitted for $t {
            const SCHEMA: &'static Schema = &Schema::Leaf($token);
        }
        const _: () = assert_root_align_1::<$t>();
    )*};
}

// exactly redb's scalar Value palette
admit_leaf!(
    u8 => "u8", u16 => "u16", u32 => "u32", u64 => "u64", u128 => "u128",
    i8 => "i8", i16 => "i16", i32 => "i32", i64 => "i64", i128 => "i128",
    f32 => "f32", f64 => "f64", bool => "bool", char => "char", () => "unit",
);

unsafe impl RkyvAdmitted for String {
    const SCHEMA: &'static Schema = &Schema::Leaf("str");
}
const _: () = assert_root_align_1::<String>();

// T is erased on purpose — a marker's identity must not leak into storage id.
unsafe impl<T: ?Sized + 'static> RkyvAdmitted for PhantomData<T> {
    const SCHEMA: &'static Schema = &Schema::Leaf("phantom");
}
const _: () = assert_root_align_1::<PhantomData<()>>();

// Out-of-line container: the header (relative pointer + length) does not
// depend on the element type, so one concrete witness validates it for all
// elements. Element alignment rides on `T: RkyvAdmitted`.
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Vec<T> {
    const SCHEMA: &'static Schema = &Schema::List(T::SCHEMA);
}
const _: () = assert_root_align_1::<Vec<u8>>();

// Inline-tagged: the archived form adds a discriminant beyond its inline
// payload. The witness checks the tag's shape; the payload rides on
// `T: RkyvAdmitted` and that type's own root witness.
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Option<T> {
    const SCHEMA: &'static Schema = &Schema::Optional(T::SCHEMA);
}
const _: () = assert_root_align_1::<Option<u8>>();

// Inline payload-only: no witness. The archived alignment is the maximum of
// the payloads' alignments, which bubbles into any containing root and rides
// on each payload's own self-check; a concrete witness would prove only a
// single instantiation and give false confidence.
unsafe impl<T: RkyvAdmitted, const N: usize> RkyvAdmitted for [T; N] {
    const SCHEMA: &'static Schema = &Schema::Array(N as u64, T::SCHEMA);
}

macro_rules! admit_tuple {
    ($($n:ident),+ $(,)?) => {
        unsafe impl<$($n: RkyvAdmitted),+> RkyvAdmitted for ($($n,)+) {
            const SCHEMA: &'static Schema = &Schema::Tuple(&[$($n::SCHEMA),+]);
        }
    };
}
admit_tuple!(A);
admit_tuple!(A, B);
admit_tuple!(A, B, C);
admit_tuple!(A, B, C, D);
admit_tuple!(A, B, C, D, E);
admit_tuple!(A, B, C, D, E, F);
admit_tuple!(A, B, C, D, E, F, G);
admit_tuple!(A, B, C, D, E, F, G, H);
admit_tuple!(A, B, C, D, E, F, G, H, I);
admit_tuple!(A, B, C, D, E, F, G, H, I, J);
admit_tuple!(A, B, C, D, E, F, G, H, I, J, K);
admit_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
