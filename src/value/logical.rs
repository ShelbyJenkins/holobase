use crate::value::{LogicalTypeName, ValueSerdeError};

pub trait LogicalValue: 'static {
    const TYPE_NAME: LogicalTypeName;

    type Owned: 'static;
    type View<'a>: 'a;
    type Bytes<'a>: AsRef<[u8]> + 'a
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(&self) -> Result<Self::Bytes<'_>, ValueSerdeError>;

    #[track_caller]
    fn bytes_or_panic(&self) -> Self::Bytes<'_>;

    fn view<'a>(bytes: &'a [u8]) -> Result<Self::View<'a>, ValueSerdeError>;

    #[track_caller]
    fn view_or_panic<'a>(bytes: &'a [u8]) -> Self::View<'a>;

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, ValueSerdeError>;

    #[track_caller]
    fn to_owned_or_panic(view: Self::View<'_>) -> Self::Owned;

    fn type_name() -> ::redb::TypeName {
        ::redb::TypeName::new(Self::TYPE_NAME.as_str())
    }
}

#[doc(hidden)]
pub struct LogicalValueBytes<V: ?Sized>(::core::marker::PhantomData<*const V>);

impl<V: ?Sized> ::core::fmt::Debug for LogicalValueBytes<V> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str("LogicalValueBytes")
    }
}

impl<V: LogicalValue + ?Sized> ::redb::Value for LogicalValueBytes<V> {
    type SelfType<'a>
        = &'a [u8]
    where
        Self: 'a;

    type AsBytes<'a>
        = &'a [u8]
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        V::fixed_width()
    }

    fn from_bytes<'a>(data: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        data
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        *value
    }

    fn type_name() -> ::redb::TypeName {
        V::type_name()
    }
}

pub struct LogicalAccess<'a, V: LogicalValue + ?Sized> {
    guard: ::redb::AccessGuard<'a, LogicalValueBytes<V>>,
}

impl<'a, V: LogicalValue + ?Sized> LogicalAccess<'a, V> {
    pub fn new(guard: ::redb::AccessGuard<'a, LogicalValueBytes<V>>) -> Self {
        Self { guard }
    }

    pub fn view(&self) -> Result<V::View<'_>, ValueSerdeError> {
        V::view(self.guard.value())
    }

    #[track_caller]
    pub fn view_or_panic(&self) -> V::View<'_> {
        V::view_or_panic(self.guard.value())
    }

    pub fn to_owned(&self) -> Result<V::Owned, ValueSerdeError> {
        V::to_owned(self.view()?)
    }

    #[track_caller]
    pub fn to_owned_or_panic(&self) -> V::Owned {
        V::to_owned_or_panic(self.view_or_panic())
    }
}
