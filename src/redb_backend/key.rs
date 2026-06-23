use crate::api::MigrationErr;

#[doc(hidden)]
pub use paste;
#[doc(hidden)]
pub use rkyv;

pub use rkyv::{
    Archive as RkyvArchive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key<T, C, const VERSION: usize> {
    value: T,
    codec: std::marker::PhantomData<fn() -> C>,
}

impl<T, C, const VERSION: usize> Key<T, C, VERSION> {
    pub fn into_inner(self) -> T {
        self.value
    }

    pub fn as_inner(&self) -> &T {
        &self.value
    }
}

impl<T, C, const VERSION: usize> Key<T, C, VERSION>
where
    Self: VersionedKey,
{
    pub const fn assert_schema() {
        assert_version_chain::<Self>();
    }
}

impl<T, C, const VERSION: usize> From<T> for Key<T, C, VERSION>
where
    T: VersionedKey<Codec = C>,
{
    fn from(value: T) -> Self {
        Self {
            value,
            codec: std::marker::PhantomData,
        }
    }
}

pub trait VersionedKey: Sized {
    type Codec;
    type Previous: VersionedKey<Codec = Self::Codec>;

    /// Stable logical name for this key.
    const NAME: &'static str;

    /// Logical schema version for this key.
    ///
    /// This is the version used for migration ordering, type names, and error
    /// reporting. For value types, this is the source of truth.
    ///
    /// `Key<T, C, VERSION>` forwards this from `T`, so the logical version is
    /// still owned by the value type rather than by the storage wrapper.
    const VERSION: usize;

    /// Storage-wrapper version, when this `VersionedKey` is a `Key<T, C, VERSION>`.
    ///
    /// Most `VersionedKey` impls are written for value types such as `JobId` or
    /// `ScheduledJob`. Those types do not have a const-generic wrapper version,
    /// so this defaults to `None`.
    ///
    /// The blanket impl for `Key<T, C, VERSION>` overrides this with
    /// `Some(VERSION)`. That lets explicit schema checks verify that the
    /// wrapper's const-generic version matches the value type's logical
    /// `VERSION`.
    ///
    /// In other words:
    ///
    /// - `VERSION` is the logical key schema version.
    /// - `KEY_VERSION` is the wrapper's const-generic version, if there is one.
    #[doc(hidden)]
    const WRAPPER_VERSION: Option<usize> = None;

    fn migration_error(message: impl Into<String>) -> MigrationErr {
        MigrationErr::new(
            "key",
            Self::NAME,
            Self::Previous::VERSION,
            Self::VERSION,
            message.into(),
        )
    }

    fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr>;
}

impl<T, C, const VERSION: usize> VersionedKey for Key<T, C, VERSION>
where
    T: VersionedKey<Codec = C>,
{
    type Codec = C;
    type Previous = T::Previous;

    const NAME: &'static str = T::NAME;
    const VERSION: usize = T::VERSION;
    const WRAPPER_VERSION: Option<usize> = Some(VERSION);

    fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr> {
        T::migrate_from_previous(previous).map(Self::from)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Native;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rkyv;

pub trait NativeKey:
    VersionedKey<Codec = Native> + std::fmt::Debug + Ord + Sized + 'static
{
    type N;

    fn from_native(value: Self::N) -> Self;

    fn as_native(&self) -> &Self::N;
}

pub trait RkyvKey: VersionedKey<Codec = Rkyv> + std::fmt::Debug + Ord + Sized + 'static {
    const FIXED_WIDTH: Option<usize> = None;

    fn compare_with_partial_deserialization(
        left: &rkyv::Archived<Self>,
        right: &rkyv::Archived<Self>,
    ) -> std::cmp::Ordering
    where
        Self: rkyv::Archive,
        rkyv::Archived<Self>:
            rkyv::Deserialize<Self, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
    {
        let left: Self = rkyv::deserialize::<Self, rkyv::rancor::Error>(left)
            .expect("failed to deserialize archived left key");

        let right: Self = rkyv::deserialize::<Self, rkyv::rancor::Error>(right)
            .expect("failed to deserialize archived right key");

        left.cmp(&right)
    }
}

impl<T, const VERSION: usize> ::redb::Value for Key<T, Native, VERSION>
where
    T: NativeKey,
    T::N: ::redb::Key,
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
            <Self as VersionedKey>::NAME,
            <Self as VersionedKey>::VERSION,
        ))
    }
}

impl<T, const VERSION: usize> ::redb::Key for Key<T, Native, VERSION>
where
    T: NativeKey,
    T::N: ::redb::Key,
    for<'a> T::N: ::redb::Value<SelfType<'a> = T::N>,
{
    fn compare(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
        <T::N as ::redb::Key>::compare(left, right)
    }
}

impl<T, const VERSION: usize> ::redb::Value for Key<T, Rkyv, VERSION>
where
    T: RkyvKey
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
        debug_assert!(T::FIXED_WIDTH.is_none() || data.len() == T::FIXED_WIDTH.unwrap());

        Self::from(
            rkyv::from_bytes::<T, rkyv::rancor::Error>(data).expect("invalid rkyv key bytes"),
        )
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(value.as_inner())
            .expect("failed to serialize rkyv key");

        debug_assert!(T::FIXED_WIDTH.is_none() || bytes.len() == T::FIXED_WIDTH.unwrap());

        bytes
    }

    fn type_name() -> ::redb::TypeName {
        ::redb::TypeName::new(&format!(
            "{}@{}",
            <Self as VersionedKey>::NAME,
            <Self as VersionedKey>::VERSION,
        ))
    }
}

impl<T, const VERSION: usize> ::redb::Key for Key<T, Rkyv, VERSION>
where
    T: RkyvKey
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
    fn compare(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
        let left_archived = rkyv::access::<rkyv::Archived<T>, rkyv::rancor::Error>(left)
            .expect("invalid archived left key");

        let right_archived = rkyv::access::<rkyv::Archived<T>, rkyv::rancor::Error>(right)
            .expect("invalid archived right key");

        let ordering = T::compare_with_partial_deserialization(left_archived, right_archived);

        #[cfg(debug_assertions)]
        {
            if let Some(fixed_width) = T::FIXED_WIDTH {
                assert_eq!(
                    left.len(),
                    fixed_width,
                    "fixed-width archived left key has the wrong length",
                );

                assert_eq!(
                    right.len(),
                    fixed_width,
                    "fixed-width archived right key has the wrong length",
                );
            }

            let left: T = rkyv::deserialize::<T, rkyv::rancor::Error>(left_archived)
                .expect("failed to deserialize archived left key");

            let right: T = rkyv::deserialize::<T, rkyv::rancor::Error>(right_archived)
                .expect("failed to deserialize archived right key");

            assert_eq!(
                ordering,
                left.cmp(&right),
                "archived comparison disagrees with Ord",
            );
        }

        ordering
    }
}

pub const fn assert_version_chain<T>()
where
    T: VersionedKey,
{
    if T::NAME.is_empty() {
        panic!("key NAME must not be empty");
    }

    if let Some(wrapper_version) = T::WRAPPER_VERSION {
        if wrapper_version != T::VERSION {
            panic!("Key's const VERSION must match the value type's VersionedKey::VERSION");
        }
    }

    if T::VERSION != 0 {
        let previous = <T::Previous as VersionedKey>::VERSION;

        let next = match previous.checked_add(1) {
            Some(next) => next,
            None => panic!("previous version overflowed"),
        };

        if next != T::VERSION {
            panic!("previous version must be exactly current version minus one");
        }

        assert_version_chain::<T::Previous>();
    }
}
/// Defines the storage alias and key-trait implementations for a value type.
///
/// The generated alias is named `<Type>KeyV<VERSION>`. For example, version 2
/// of `JobId` produces `JobIdKeyV2`.
#[macro_export]
macro_rules! define_key {
    (
    $(#[$alias_attribute:meta])*
    $alias_visibility:vis key $value:ident {
        name = $name:expr;

        codec = native($native:ty) {
            from_native($native_value:ident) $from_native:block
            as_native($native_reference:ident) $as_native:block
        }
    }
) => {
    $crate::define_key! {
        $(#[$alias_attribute])*
        $alias_visibility key $value {
            name = $name;
            version = 0;
            previous = Self;

            migrate(previous) {
                ::core::result::Result::Ok(previous)
            }

            codec = native($native) {
                from_native($native_value) $from_native
                as_native($native_reference) $as_native
            }
        }
    }
};

(
    $(#[$alias_attribute:meta])*
    $alias_visibility:vis key $value:ident {
        name = $name:expr;

        codec = rkyv {
            $(fixed_width = $fixed_width:expr;)?
            $(compare($left:ident, $right:ident) $compare:block)?
        }
    }
) => {
    $crate::define_key! {
        $(#[$alias_attribute])*
        $alias_visibility key $value {
            name = $name;
            version = 0;
            previous = Self;

            migrate(previous) {
                ::core::result::Result::Ok(previous)
            }

            codec = rkyv {
                $(fixed_width = $fixed_width;)?
                $(compare($left, $right) $compare)?
            }
        }
    }
};

    (
        $(#[$alias_attribute:meta])*
        $alias_visibility:vis key $value:ident {
            name = $name:expr;
            version = $version:literal;
            previous = $previous:ty;

            migrate($previous_value:ident) $migrate:block

            codec = native($native:ty) {
                from_native($native_value:ident) $from_native:block
                as_native($native_reference:ident) $as_native:block
            }
        }
    ) => {
        $crate::redb_backend::key::paste::paste! {
            $(#[$alias_attribute])*
            $alias_visibility type [<$value Key V $version>] =
                $crate::redb_backend::key::Key<
                    $value,
                    $crate::redb_backend::key::Native,
                    $version,
                >;

            impl $crate::redb_backend::key::VersionedKey for $value {
                type Codec = $crate::redb_backend::key::Native;
                type Previous = $previous;

                const NAME: &'static str = $name;
                const VERSION: usize = $version;

                fn migrate_from_previous(
                    $previous_value: Self::Previous,
                ) -> ::core::result::Result<Self, $crate::api::MigrationErr>
                $migrate
            }

            impl $crate::redb_backend::key::NativeKey for $value {
                type N = $native;

                fn from_native($native_value: Self::N) -> Self
                $from_native

                fn as_native(&self) -> &Self::N {
                    let $native_reference = self;
                    $as_native
                }
            }

            const _: () = {
                [<$value Key V $version>]::assert_schema();
            };
        }
    };

    (
        $(#[$alias_attribute:meta])*
        $alias_visibility:vis key $value:ident {
            name = $name:expr;
            version = $version:literal;
            previous = $previous:ty;

            migrate($previous_value:ident) $migrate:block

            codec = rkyv {
                $(fixed_width = $fixed_width:expr;)?
                $(compare($left:ident, $right:ident) $compare:block)?
            }
        }
    ) => {
        $crate::redb_backend::key::paste::paste! {
            $(#[$alias_attribute])*
            $alias_visibility type [<$value Key V $version>] =
                $crate::redb_backend::key::Key<
                    $value,
                    $crate::redb_backend::key::Rkyv,
                    $version,
                >;

            impl $crate::redb_backend::key::VersionedKey for $value {
                type Codec = $crate::redb_backend::key::Rkyv;
                type Previous = $previous;

                const NAME: &'static str = $name;
                const VERSION: usize = $version;

                fn migrate_from_previous(
                    $previous_value: Self::Previous,
                ) -> ::core::result::Result<Self, $crate::api::MigrationErr>
                $migrate
            }

            impl $crate::redb_backend::key::RkyvKey for $value {
                $(
                    const FIXED_WIDTH: ::core::option::Option<usize> = $fixed_width;
                )?

                $(
                    fn compare_with_partial_deserialization(
                        $left: &$crate::redb_backend::key::rkyv::Archived<Self>,
                        $right: &$crate::redb_backend::key::rkyv::Archived<Self>,
                    ) -> ::core::cmp::Ordering
                    where
                        Self: $crate::redb_backend::key::rkyv::Archive,
                        $crate::redb_backend::key::rkyv::Archived<Self>:
                            $crate::redb_backend::key::rkyv::Deserialize<
                                Self,
                                $crate::redb_backend::key::rkyv::api::high::HighDeserializer<
                                    $crate::redb_backend::key::rkyv::rancor::Error,
                                >,
                            >,
                    $compare
                )?
            }

            const _: () = {
                [<$value Key V $version>]::assert_schema();
            };
        }
    };
}

pub use crate::define_key;
