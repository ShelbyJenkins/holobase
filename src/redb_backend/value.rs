use crate::api::MigrationErr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value<T, C, const VERSION: usize> {
    value: T,
    codec: std::marker::PhantomData<fn() -> C>,
}

impl<T, C, const VERSION: usize> Value<T, C, VERSION> {
    pub const VALUE_VERSION: usize = VERSION;

    pub fn into_inner(self) -> T {
        self.value
    }

    pub fn as_inner(&self) -> &T {
        &self.value
    }
}

impl<T, C, const VERSION: usize> Value<T, C, VERSION>
where
    Self: VersionedValue,
{
    pub const fn assert_schema() {
        assert_value_version_chain::<Self>();
    }
}

impl<T, C, const VERSION: usize> From<T> for Value<T, C, VERSION>
where
    T: VersionedValue<Codec = C>,
{
    fn from(value: T) -> Self {
        Self {
            value,
            codec: std::marker::PhantomData,
        }
    }
}

pub trait VersionedValue: Sized {
    type Codec;
    type Previous: VersionedValue<Codec = Self::Codec>;

    /// Stable logical name for this value.
    const NAME: &'static str;

    /// Logical schema version for this value.
    ///
    /// This is the version used for migration ordering, type names, and error
    /// reporting. For value types, this is the source of truth.
    ///
    /// `Value<T, C, VERSION>` forwards this from `T`, so the logical version is
    /// still owned by the value type rather than by the storage wrapper.
    const VERSION: usize;

    /// Storage-wrapper version, when this `VersionedValue` is a
    /// `Value<T, C, VERSION>`.
    #[doc(hidden)]
    const VALUE_VERSION: Option<usize> = None;

    fn migration_error(message: impl Into<String>) -> MigrationErr {
        MigrationErr::new(
            "value",
            Self::NAME,
            Self::Previous::VERSION,
            Self::VERSION,
            message.into(),
        )
    }

    fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr>;
}

impl<T, C, const VERSION: usize> VersionedValue for Value<T, C, VERSION>
where
    T: VersionedValue<Codec = C>,
{
    type Codec = C;
    type Previous = T::Previous;

    const NAME: &'static str = T::NAME;
    const VERSION: usize = T::VERSION;
    const VALUE_VERSION: Option<usize> = Some(VERSION);

    fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr> {
        T::migrate_from_previous(previous).map(Self::from)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NativeValueMarker {}

pub trait NativeValue:
    VersionedValue<Codec = NativeValueMarker> + std::fmt::Debug + Sized + 'static
{
    type N;

    fn from_native(value: Self::N) -> Self;

    fn as_native(&self) -> &Self::N;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RkyvValueMarker {}

pub trait RkyvValue:
    VersionedValue<Codec = RkyvValueMarker> + std::fmt::Debug + Sized + 'static
{
    const FIXED_WIDTH: Option<usize> = None;
}

impl<T, const VERSION: usize> ::redb::Value for Value<T, NativeValueMarker, VERSION>
where
    T: NativeValue,
    T::N: ::redb::Value,
    for<'a> T::N: ::redb::Value<SelfType<'a> = T::N>,
{
    type SelfType<'a>
        = Self
    where
        Self: 'a;

    type AsBytes<'a>
        = <T::N as ::redb::Value>::AsBytes<'a>
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        <T::N as ::redb::Value>::fixed_width()
    }

    fn from_bytes<'a>(data: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        Self::from(T::from_native(<T::N as ::redb::Value>::from_bytes(data)))
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        <T::N as ::redb::Value>::as_bytes(value.as_inner().as_native())
    }

    fn type_name() -> ::redb::TypeName {
        ::redb::TypeName::new(&format!(
            "{}@{}",
            <Self as VersionedValue>::NAME,
            <Self as VersionedValue>::VERSION,
        ))
    }
}

impl<T, const VERSION: usize> ::redb::Value for Value<T, RkyvValueMarker, VERSION>
where
    T: RkyvValue
        + rkyv::Archive
        + for<'a> rkyv::Serialize<
            rkyv::api::high::HighSerializer<
                rkyv::util::AlignedVec,
                rkyv::ser::allocator::ArenaHandle<'a>,
                rkyv::rancor::Error,
            >,
        >,
    rkyv::Archived<T>: for<'a> rkyv::bytecheck::CheckBytes<rkyv::api::high::HighValidator<'a, rkyv::rancor::Error>>
        + rkyv::Deserialize<T, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
{
    type SelfType<'a>
        = Self
    where
        Self: 'a;

    type AsBytes<'a>
        = rkyv::util::AlignedVec
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        T::FIXED_WIDTH
    }

    fn from_bytes<'a>(data: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        if let Some(fixed_width) = T::FIXED_WIDTH {
            assert_eq!(
                data.len(),
                fixed_width,
                "fixed-width rkyv value received bytes with the wrong length",
            );
        }

        Self::from(
            rkyv::from_bytes::<T, rkyv::rancor::Error>(data).expect("invalid rkyv value bytes"),
        )
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(value.as_inner())
            .expect("failed to serialize rkyv value");

        if let Some(fixed_width) = T::FIXED_WIDTH {
            assert_eq!(
                bytes.as_ref().len(),
                fixed_width,
                "fixed-width rkyv value serialized to the wrong length",
            );
        }

        bytes
    }

    fn type_name() -> ::redb::TypeName {
        ::redb::TypeName::new(&format!(
            "{}@{}",
            <Self as VersionedValue>::NAME,
            <Self as VersionedValue>::VERSION,
        ))
    }
}

pub const fn assert_value_version_chain<T>()
where
    T: VersionedValue,
{
    if let Some(value_version) = T::VALUE_VERSION {
        if value_version != T::VERSION {
            panic!("Value's const VERSION must match the value type's VersionedValue::VERSION");
        }
    }

    if T::VERSION != 0 {
        let previous = <T::Previous as VersionedValue>::VERSION;

        let next = match previous.checked_add(1) {
            Some(next) => next,
            None => panic!("previous version overflowed"),
        };

        if next != T::VERSION {
            panic!("previous version must be exactly current version minus one");
        }

        assert_value_version_chain::<T::Previous>();
    }
}
