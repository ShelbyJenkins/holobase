use crate::logical::adapter::{LogicalKey, LogicalValue, sealed};
use std::{cmp::Ordering, marker::PhantomData};

/// Which leg of the round-trip a serialization error occurred on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecPhase {
    Bytes,
    View,
    ToOwned,
}

impl core::fmt::Display for CodecPhase {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            CodecPhase::Bytes => "bytes",
            CodecPhase::View => "view",
            CodecPhase::ToOwned => "to_owned",
        })
    }
}

/// A (de)serialization failure for a logical value.
#[derive(Debug, thiserror::Error)]
#[error("logical codec failed during {phase}: {message}")]
pub struct CodecError {
    pub phase: CodecPhase,
    pub message: String,
}

impl CodecError {
    pub(super) fn new(phase: CodecPhase, message: String) -> Self {
        Self { phase, message }
    }
}

/// A storage tag selecting codec `C` for payload `T`. Never constructed.
///
/// Appears only in a table's type, e.g. `LogicalTable<_, Encoded<ScheduledJob, RkyvCodec>>`.
/// Callers still insert a bare `ScheduledJob` (`Input = T`).
pub struct Encoded<T: ?Sized, C>(PhantomData<fn() -> (*const T, C)>);

impl<T, C> sealed::SealedValue for Encoded<T, C>
where
    T: ?Sized + 'static,
    C: ValueCodec<T>,
{
}

impl<T, C> sealed::SealedKey for Encoded<T, C>
where
    T: ?Sized + 'static,
    C: KeyCodec<T>,
{
}

impl<T, C> LogicalValue for Encoded<T, C>
where
    T: ?Sized + 'static,
    C: ValueCodec<T>,
{
    type Input = T;
    type Owned = C::Owned;
    type View<'a>
        = C::View<'a>
    where
        Self: 'a;
    type Bytes<'a>
        = C::Bytes<'a>
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        C::fixed_width()
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        C::bytes(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        C::view(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        C::to_owned(view)
    }
}

impl<T, C> LogicalKey for Encoded<T, C>
where
    T: ?Sized + 'static,
    C: KeyCodec<T>,
{
    fn compare(data1: &[u8], data2: &[u8]) -> Ordering {
        C::compare(data1, data2)
    }
}

/// How to (de)serialize payload `T`. Implemented by zero-sized codec markers.
///
/// Because `Self` is the codec, two backends — say `RkyvCodec` and a future
/// `JsonCodec` — are independent impls with no coherence relationship, even
/// over a shared payload `T`.
pub trait ValueCodec<T: ?Sized + 'static>: 'static {
    type Owned: 'static;
    type View<'a>: 'a
    where
        T: 'a;
    type Bytes<'a>: AsRef<[u8]> + 'a
    where
        T: 'a;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &T) -> Result<Self::Bytes<'_>, CodecError>;
    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError>;
    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError>;
}

/// A codec that also yields a total order over encoded bytes.
///
/// `compare` is infallible (redb requires it), so malformed stored bytes must
/// panic. The order produced here **must** agree with [`ValueCodec::bytes`].
pub trait KeyCodec<T: ?Sized + 'static>: ValueCodec<T> {
    fn compare(data1: &[u8], data2: &[u8]) -> Ordering;
}
