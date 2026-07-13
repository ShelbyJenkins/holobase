//! Ordering for the key position: redb's `Key` on top of [`Storable`].
//!
//! In redb, comparator equality is key identity, so a key's persistent ordering
//! identity must pin its comparison semantics. RedbDber records that identity by
//! interpreting [`Orderable::cmp`] with synthetic probes, while ordinary key
//! comparison interprets the same program over archived values.
//!
//! # One program, two interpretations
//!
//! [`Orderable`] supplies one pure comparison program parameterized by a sealed
//! [`Mode`](super::order::Mode):
//!
//! - [`Compare`](super::order::Compare) executes the program against archived
//!   values and produces `Ordering`.
//! - [`Record`](super::order::Record) executes every structural branch against
//!   synthetic probes, validates coverage and variant totality, and produces the
//!   stable `{ORDER_ID:...}` payload.
//!
//! [`KeyOrd`] remains the hidden root-view adapter. Native roots such as `u64`
//! still compare decoded [`Storable::View`] values, while rkyv-backed roots
//! delegate their view comparison to the interpreted archived program.
//!
//! Custom types used anywhere in key position are declared with
//! `#[redbdber::key]`. The generated hidden shape prevents comparison code from
//! inspecting values or branching on an interpretation mode; only typed fields,
//! comparison chains, and variant arms are available.

use super::*;

/// The interpreted ordering program for a key-position type.
///
/// Implementations must be pure functions of `left`, `right`, and the ordering
/// combinators. Determinism is the one property the recording interpretation
/// cannot verify.
pub trait Orderable: order::__private::OrderShape + 'static {
    fn cmp<'a, M: order::Mode>(
        left: order::Key<'a, M, Self>,
        right: order::Key<'a, M, Self>,
    ) -> order::Chain<M>;
}

/// Hidden adapter used by redb when a type occupies the root key position.
///
/// Routing comparison through [`Storable::View`] keeps native root byte formats
/// abstract: a native `u64` root compares decoded scalars, while an archived
/// user key can delegate to the interpreted archived program.
#[doc(hidden)]
pub trait KeyOrd: Storable + Orderable {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering;
}

/// Key-position counterpart to `ValueBytes`. A separate type is required because
/// redb exposes one `Value::type_name` per Rust type, while a key carries both a
/// storage identity and an ordering identity.
#[doc(hidden)]
pub struct KeyBytes<S: KeyOrd + ?Sized>(PhantomData<fn() -> *const S>);

impl<S: KeyOrd + ?Sized> core::fmt::Debug for KeyBytes<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("KeyBytes")
    }
}

impl<S: KeyOrd + ?Sized> ::redb::Value for KeyBytes<S> {
    type SelfType<'a>
        = &'a [u8]
    where
        Self: 'a;
    type AsBytes<'a>
        = &'a [u8]
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        S::fixed_width()
    }

    fn from_bytes<'a>(data: &'a [u8]) -> &'a [u8]
    where
        Self: 'a,
    {
        data
    }

    fn as_bytes<'a, 'b: 'a>(v: &'a &'b [u8]) -> &'a [u8]
    where
        Self: 'b,
    {
        *v
    }

    fn type_name() -> ::redb::TypeName {
        let storage = StorageId::new(S::STORAGE_SCHEMA.render()).encoded();
        let recorded = match order::record_order::<S>() {
            Ok(recorded) => recorded,
            Err(error) => panic!("{error}"),
        };
        let order = OrderId::new(recorded.render()).encoded();
        ::redb::TypeName::new(&format!("{storage}{order}"))
    }
}

impl<S: KeyOrd + ?Sized> ::redb::Key for KeyBytes<S> {
    fn compare(a: &[u8], b: &[u8]) -> ::core::cmp::Ordering {
        S::cmp_view(&S::view_or_panic(a), &S::view_or_panic(b))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderId(String);

impl OrderId {
    pub const KEY: &'static str = "ORDER_ID:";

    /// Constructs an ID from a rendered ordering program.
    ///
    /// The payload may contain `ORDER_ID:` because braces, not key text,
    /// delimit the envelope. Empty payloads are not identities, and braces are
    /// reserved for framing; either condition panics.
    #[track_caller]
    pub fn new(id: String) -> Self {
        assert!(
            !id.is_empty() && !id.contains('{') && !id.contains('}'),
            "order id payload must be non-empty and must not contain '{{' or '}}'"
        );
        Self(id)
    }

    pub fn encoded(&self) -> String {
        format!("{{{}{}}}", Self::KEY, &self.0)
    }

    /// Extracts an `OrderId` from a trusted RedbDber type name.
    ///
    /// The input must consist entirely of one or more `{KEY:payload}` segments
    /// with non-empty keys and payloads. A well-formed type name with no order
    /// segment returns `None`. Malformed framing or more than one order segment
    /// is an internal or on-disk invariant violation and intentionally panics
    /// rather than producing a recoverable parse error.
    #[track_caller]
    pub fn try_from_encoded(type_name: &str) -> Option<Self> {
        super::storable::StorageId::extract_id_segment(type_name, Self::KEY)
            .map(|id| Self::new(id.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_id_round_trips_representative_payloads() {
        for payload in [
            "u8",
            "<>",
            "()",
            "[]",
            "(u8,)",
            "<(field:?(u8)),(other:[A:unit|B:(u16,)])>",
            "<(descending:~(u64)),(custom:!semantic-v2)>",
            "<(ORDER_ID:u8),(STORAGE_ID:str)>",
            "schema-\u{03b4}",
        ] {
            let id = OrderId::new(payload.to_owned());
            let encoded = format!("{{{}{payload}}}", OrderId::KEY);

            assert_eq!(id.encoded(), encoded);
            assert_eq!(OrderId::try_from_encoded(&encoded), Some(id));
        }

        let id = OrderId::new("x".repeat(4096));
        let encoded = id.encoded();

        assert_eq!(OrderId::try_from_encoded(&encoded), Some(id));
    }

    #[test]
    fn ids_extract_independently_from_complete_type_names() {
        let storage = StorageId::new("<(STORAGE_ID:u8),(value:string)>".to_owned());
        let order = OrderId::new("<(ORDER_ID:u8),(value:str)>".to_owned());
        let generated = format!("{}{}", storage.encoded(), order.encoded());
        let reversed = format!("{}{}", order.encoded(), storage.encoded());
        let extended = format!(
            "{{FUTURE_ID:alpha}}{}{{AUXILIARY_ID:beta:gamma}}{}",
            storage.encoded(),
            order.encoded(),
        );

        for type_name in [generated, reversed, extended] {
            assert_eq!(
                StorageId::try_from_encoded(&type_name),
                Some(storage.clone())
            );
            assert_eq!(OrderId::try_from_encoded(&type_name), Some(order.clone()));
        }
    }

    #[test]
    fn id_key_text_inside_payloads_is_not_an_envelope_segment() {
        let storage = StorageId::new("<(STORAGE_ID:u8),(ORDER_ID:string)>".to_owned());
        let order = OrderId::new("<(ORDER_ID:u8),(STORAGE_ID:str)>".to_owned());
        let type_name = format!(
            "{{FUTURE_ID:STORAGE_ID:shadow:ORDER_ID:shadow}}{}{}",
            storage.encoded(),
            order.encoded(),
        );

        assert_eq!(
            StorageId::try_from_encoded(&type_name),
            Some(storage.clone())
        );
        assert_eq!(OrderId::try_from_encoded(&type_name), Some(order.clone()));
        assert_eq!(StorageId::try_from_encoded(&order.encoded()), None);
        assert_eq!(OrderId::try_from_encoded(&storage.encoded()), None);
    }

    #[test]
    fn id_constructors_reject_empty_or_braced_payloads() {
        for payload in ["", "{", "}", "before{after", "before}after", "{ID:value}"] {
            assert!(
                std::panic::catch_unwind(|| StorageId::new(payload.to_owned())).is_err(),
                "StorageId accepted invalid payload {payload:?}"
            );
            assert!(
                std::panic::catch_unwind(|| OrderId::new(payload.to_owned())).is_err(),
                "OrderId accepted invalid payload {payload:?}"
            );
        }
    }

    #[test]
    fn id_extractors_reject_malformed_type_names() {
        for type_name in [
            "",
            "plain",
            "{",
            "}",
            "{}",
            "{:payload}",
            "{MISSING_DELIMITER}",
            "{EMPTY_PAYLOAD:}",
            "{STORAGE_ID:}",
            "{ORDER_ID:}",
            "prefix{STORAGE_ID:u8}",
            "{STORAGE_ID:u8}suffix",
            "{STORAGE_ID:u8}between{ORDER_ID:u8}",
            "{STORAGE_ID:u8",
            "{STORAGE_ID:u8}}",
            "}{STORAGE_ID:u8}",
            "{{STORAGE_ID:u8}}",
            "{STORAGE_ID:u8{ORDER_ID:u8}}",
            "{STORAGE_ID:u8}{ORDER_ID:}",
            "{STORAGE_ID:u8}{MISSING_DELIMITER}",
            "{FUTURE_ID:valid}{",
        ] {
            assert!(
                std::panic::catch_unwind(|| StorageId::try_from_encoded(type_name)).is_err(),
                "StorageId accepted malformed type name {type_name:?}"
            );
            assert!(
                std::panic::catch_unwind(|| OrderId::try_from_encoded(type_name)).is_err(),
                "OrderId accepted malformed type name {type_name:?}"
            );
        }
    }

    #[test]
    #[should_panic(expected = "type name contains more than one `ORDER_ID:` segment")]
    fn order_id_rejects_duplicate_segments() {
        let _ = OrderId::try_from_encoded("{ORDER_ID:u8}{FUTURE_ID:middle}{ORDER_ID:str}");
    }
}
