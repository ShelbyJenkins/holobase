use super::{
    CodecError, KeyCodec, ValueCodec,
    native::{NativeCodec, NativePayload},
};
use std::cmp::Ordering;

pub trait NativeNewtype: Sized + 'static {
    type Repr: NativePayload + ?Sized;

    type View<'a>: 'a
    where
        Self: 'a;

    fn as_repr(&self) -> &Self::Repr;

    fn view_from_repr<'a>(
        view: <NativeCodec as ValueCodec<Self::Repr>>::View<'a>,
    ) -> Result<Self::View<'a>, CodecError>
    where
        Self::Repr: 'a,
        NativeCodec: ValueCodec<Self::Repr>;

    fn to_owned_from_view(view: Self::View<'_>) -> Result<Self, CodecError>;
}

impl<N: NativeNewtype> NativePayload for N {}

impl<N> ValueCodec<N> for NativeCodec
where
    N: NativeNewtype,
    NativeCodec: ValueCodec<N::Repr>,
{
    type Owned = N;

    type View<'a>
        = N::View<'a>
    where
        N: 'a;

    type Bytes<'a>
        = <NativeCodec as ValueCodec<N::Repr>>::Bytes<'a>
    where
        N: 'a;

    fn fixed_width() -> Option<usize> {
        <NativeCodec as ValueCodec<N::Repr>>::fixed_width()
    }

    fn bytes(value: &N) -> Result<Self::Bytes<'_>, CodecError> {
        <NativeCodec as ValueCodec<N::Repr>>::bytes(value.as_repr())
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        let view = <NativeCodec as ValueCodec<N::Repr>>::view(bytes)?;
        N::view_from_repr(view)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        N::to_owned_from_view(view)
    }
}

impl<N> KeyCodec<N> for NativeCodec
where
    N: NativeNewtype,
    NativeCodec: KeyCodec<N::Repr>,
{
    fn compare(data1: &[u8], data2: &[u8]) -> Ordering {
        <NativeCodec as KeyCodec<N::Repr>>::compare(data1, data2)
    }
}
