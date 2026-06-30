use super::{CodecError, CodecPhase, KeyCodec, ValueCodec};
use std::cmp::Ordering;

/// Zero-copy codec backed by rkyv.
pub enum RkyvCodec {}

/// Opt-in: "this payload may be stored with rkyv." Deliberately minimal — the
/// heavy operational bounds live on the codec impls (a trait-level
/// `where Archived<Self>: …` would not propagate to use sites, since `Portable`
/// is sealed), so this stays a one-line impl for conforming types.
pub trait RkyvValue: ::rkyv::Archive + Sized + 'static {}

/// Opt-in for rkyv *keys*. Supplies [`RkyvKey::compare_archived`], which
/// defaults to deserialize-then-[`Ord`] but can be overridden to compare archived
/// data directly.
pub trait RkyvKey: RkyvValue + Ord
where
    ::rkyv::Archived<Self>:
        ::rkyv::Deserialize<Self, ::rkyv::api::high::HighDeserializer<::rkyv::rancor::Error>>,
{
    /// Default: deserialize both sides and compare via [`Ord`].
    ///
    /// Override to order on archived fields without a full deserialize, e.g.
    /// `a.run_at_ms.cmp(&b.run_at_ms)`.
    fn compare_archived(a: &::rkyv::Archived<Self>, b: &::rkyv::Archived<Self>) -> Ordering {
        let a: Self = ::rkyv::deserialize::<Self, ::rkyv::rancor::Error>(a)
            .expect("rkyv key deserialize (lhs)");
        let b: Self = ::rkyv::deserialize::<Self, ::rkyv::rancor::Error>(b)
            .expect("rkyv key deserialize (rhs)");
        a.cmp(&b)
    }
}

impl<T> ValueCodec<T> for RkyvCodec
where
    T: RkyvValue
        + for<'a> ::rkyv::Serialize<
            ::rkyv::api::high::HighSerializer<
                ::rkyv::util::AlignedVec,
                ::rkyv::ser::allocator::ArenaHandle<'a>,
                ::rkyv::rancor::Error,
            >,
        >,
    ::rkyv::Archived<T>: ::rkyv::Portable
        + for<'a> ::rkyv::bytecheck::CheckBytes<
            ::rkyv::api::high::HighValidator<'a, ::rkyv::rancor::Error>,
        > + ::rkyv::Deserialize<T, ::rkyv::api::high::HighDeserializer<::rkyv::rancor::Error>>,
{
    type Owned = T;
    type View<'a>
        = &'a ::rkyv::Archived<T>
    where
        T: 'a;
    type Bytes<'a>
        = ::rkyv::util::AlignedVec
    where
        T: 'a;

    fn bytes(value: &T) -> Result<Self::Bytes<'_>, CodecError> {
        ::rkyv::to_bytes::<::rkyv::rancor::Error>(value)
            .map_err(|e| CodecError::new(CodecPhase::Bytes, e.to_string()))
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        ::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(bytes)
            .map_err(|e| CodecError::new(CodecPhase::View, e.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        ::rkyv::deserialize::<T, ::rkyv::rancor::Error>(view)
            .map_err(|e| CodecError::new(CodecPhase::ToOwned, e.to_string()))
    }
}

// `KeyCodec<T>: ValueCodec<T>` forces `RkyvCodec: ValueCodec<T>`, so the full
// value-side bound set is repeated here (it does not propagate from the marker).
impl<T> KeyCodec<T> for RkyvCodec
where
    T: RkyvKey
        + for<'a> ::rkyv::Serialize<
            ::rkyv::api::high::HighSerializer<
                ::rkyv::util::AlignedVec,
                ::rkyv::ser::allocator::ArenaHandle<'a>,
                ::rkyv::rancor::Error,
            >,
        >,
    ::rkyv::Archived<T>: ::rkyv::Portable
        + for<'a> ::rkyv::bytecheck::CheckBytes<
            ::rkyv::api::high::HighValidator<'a, ::rkyv::rancor::Error>,
        > + ::rkyv::Deserialize<T, ::rkyv::api::high::HighDeserializer<::rkyv::rancor::Error>>,
{
    fn compare(data1: &[u8], data2: &[u8]) -> Ordering {
        let a = ::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(data1)
            .expect("rkyv key access (lhs)");
        let b = ::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(data2)
            .expect("rkyv key access (rhs)");
        T::compare_archived(a, b)
    }
}
