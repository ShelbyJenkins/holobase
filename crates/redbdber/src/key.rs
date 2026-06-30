use crate::api::MigrationErr;

#[doc(hidden)]
pub use paste;
#[doc(hidden)]
pub use rkyv;

pub use rkyv::{
    Archive as RkyvArchive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize,
};

/// A versioned, codec-tagged wrapper around a key value type.
///
/// The logical schema version is owned by the value type `T` (via its
/// [`VersionedKey`] impl), not by this wrapper. `C` is a zero-sized codec
/// marker ([`Native`] or [`Rkyv`]) that selects the storage encoding; it only
/// ever appears behind `PhantomData`, so it imposes no requirements on values
/// of this type.
pub struct Key<T, C> {
    value: T,
    // `fn() -> C` keeps `Key` covariant in `C` and unconditionally
    // `Send`/`Sync`, regardless of what `C` is.
    codec: std::marker::PhantomData<fn() -> C>,
}

// NOTE: these impls are written by hand rather than `#[derive]`d on purpose.
// Deriving would synthesize bounds like `C: Clone`, `C: Ord`, etc., even though
// `C` lives only behind `PhantomData` and never participates. The codec marker
// is always trivially `Copy`/`Ord`/..., so we forward each impl to `T` alone.

impl<T: Clone, C> Clone for Key<T, C> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            codec: std::marker::PhantomData,
        }
    }
}

impl<T: Copy, C> Copy for Key<T, C> {}

impl<T: std::fmt::Debug, C> std::fmt::Debug for Key<T, C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Key").field(&self.value).finish()
    }
}

impl<T: PartialEq, C> PartialEq for Key<T, C> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: Eq, C> Eq for Key<T, C> {}

impl<T: PartialOrd, C> PartialOrd for Key<T, C> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.value.partial_cmp(&other.value)
    }
}

impl<T: Ord, C> Ord for Key<T, C> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl<T, C> Key<T, C> {
    pub fn into_inner(self) -> T {
        self.value
    }

    pub const fn as_inner(&self) -> &T {
        &self.value
    }

    fn validate_width(data: &[u8], fixed_width: Option<usize>, message: &str) {
        if let Some(fixed_width) = fixed_width {
            assert_eq!(data.len(), fixed_width, "{}", message);
        }
    }
}

impl<T, C> Key<T, C>
where
    Self: VersionedKey,
{
    pub const fn assert_schema() {
        assert_version_chain::<Self>();
    }
}

impl<T, C> From<T> for Key<T, C>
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
    ///
    /// This must be identical across every version in the chain; renaming a key
    /// across versions is not supported and is rejected by
    /// [`assert_version_chain`].
    const NAME: &'static str;

    /// Logical schema version for this key.
    ///
    /// This is the version used for migration ordering, type names, and error
    /// reporting, and is owned by the value type rather than by the storage
    /// wrapper. `Key<T, C>` forwards it from `T`.
    const VERSION: usize;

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

impl<T, C> VersionedKey for Key<T, C>
where
    T: VersionedKey<Codec = C>,
{
    type Codec = C;
    type Previous = T::Previous;

    const NAME: &'static str = T::NAME;
    const VERSION: usize = T::VERSION;

    fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr> {
        T::migrate_from_previous(previous).map(Self::from)
    }
}

pub trait GenerateKey: VersionedKey {}

pub mod native_key {

    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum NativeKeyMarker {}

    pub trait NativeKey:
        VersionedKey<Codec = NativeKeyMarker> + std::fmt::Debug + Ord + Sized + 'static
    {
        /// The redb-native type this key serializes through (e.g. `u64`).
        type N;

        /// Wrap a native value. The generic `redb::Value` impl needs a
        /// trait-visible constructor, since it cannot reach a private field of `T`
        /// from `T: NativeKey` alone.
        ///
        /// Both native macros generate this as `Self(value)`: `define_native_key!`
        /// also defines the wrapper newtype, while `define_native_newtype_key!`
        /// expects an existing single-field tuple newtype over [`N`](Self::N).
        fn from_native(value: Self::N) -> Self;

        /// Borrow the wrapped native value. Generated as `&self.0`; see
        /// [`from_native`](Self::from_native) for why this lives on the trait.
        fn as_native(&self) -> &Self::N;
    }

    impl<T> ::redb::Value for Key<T, NativeKeyMarker>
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

    impl<T> ::redb::Key for Key<T, NativeKeyMarker>
    where
        T: NativeKey,
        T::N: ::redb::Key,
        for<'a> T::N: ::redb::Value<SelfType<'a> = T::N>,
    {
        fn compare(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
            <T::N as ::redb::Key>::compare(left, right)
        }
    }

    impl<T> Key<T, NativeKeyMarker>
    where
        T: GenerateKey + NativeKey<N = uuid::Uuid>,
    {
        pub fn new() -> Self {
            Self::from(T::from_native(uuid::Uuid::now_v7()))
        }
    }
}

pub mod rkyv_key {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum RkyvKeyMarker {}

    pub trait RkyvKey:
        VersionedKey<Codec = RkyvKeyMarker> + std::fmt::Debug + Ord + Sized + 'static
    {
        const FIXED_WIDTH: Option<usize> = None;

        /// Compare two archived keys.
        ///
        /// The default implementation fully deserializes both sides and compares
        /// via [`Ord`]. Override this when the archived representation supports a
        /// cheaper zero-copy / partial-deserialization comparison (e.g. comparing
        /// archived fields directly without materializing the owned value); the
        /// override is the only path that actually realizes that optimization.
        fn compare_archived(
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

    impl<T> ::redb::Value for Key<T, RkyvKeyMarker>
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
        rkyv::Archived<T>: for<'a> rkyv::bytecheck::CheckBytes<
                rkyv::api::high::HighValidator<'a, rkyv::rancor::Error>,
            > + rkyv::Deserialize<T, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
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
            Self::validate_width(
                data,
                T::FIXED_WIDTH,
                "fixed-width rkyv key received bytes with the wrong length",
            );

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

            Self::validate_width(
                bytes.as_ref(),
                T::FIXED_WIDTH,
                "fixed-width rkyv key serialized to the wrong length",
            );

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

    impl<T> ::redb::Key for Key<T, RkyvKeyMarker>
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
        rkyv::Archived<T>: for<'a> rkyv::bytecheck::CheckBytes<
                rkyv::api::high::HighValidator<'a, rkyv::rancor::Error>,
            > + rkyv::Deserialize<T, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
    {
        fn compare(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
            let left_archived = rkyv::access::<rkyv::Archived<T>, rkyv::rancor::Error>(left)
                .expect("invalid archived left key");

            let right_archived = rkyv::access::<rkyv::Archived<T>, rkyv::rancor::Error>(right)
                .expect("invalid archived right key");

            let ordering = T::compare_archived(left_archived, right_archived);

            #[cfg(debug_assertions)]
            {
                Self::validate_width(
                    left,
                    T::FIXED_WIDTH,
                    "fixed-width archived left key has the wrong length",
                );

                Self::validate_width(
                    right,
                    T::FIXED_WIDTH,
                    "fixed-width archived right key has the wrong length",
                );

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
}

pub const fn assert_version_chain<T: VersionedKey>() {
    if T::NAME.is_empty() {
        panic!("key NAME must not be empty");
    }

    if T::VERSION != 0 {
        let current_name = T::NAME.as_bytes();
        let previous_name = <T::Previous as VersionedKey>::NAME.as_bytes();

        if current_name.len() != previous_name.len() {
            panic!("key NAME must be stable across the entire version chain");
        }

        let mut i = 0;
        while i < current_name.len() {
            if current_name[i] != previous_name[i] {
                panic!("key NAME must be stable across the entire version chain");
            }

            i += 1;
        }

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

// All three `define_*_key!` macros generate a storage alias named
// `<Type>KeyV<VERSION>` (e.g. version 2 of `JobId` produces `JobIdKeyV2`), the
// `VersionedKey` impl, the codec-specific key-trait impl, and a compile-time
// `assert_schema()` call. Pick the macro that matches the codec:
//
// * [`define_native_key!`]         — native codec; *defines* the newtype wrapper
//                                    for you. The `key <Type>` ident is the
//                                    generated type's name, and the redb key
//                                    name is derived from it.
// * [`define_native_newtype_key!`] — native codec; wraps a newtype you have
//                                    *already defined*. Takes an explicit
//                                    `key_name` (the version-stable redb key
//                                    name, distinct from the Rust type name).
// * [`define_rkyv_key!`]           — rkyv codec. Also takes a `key_name`.

/// Defines a native-codec key over a primitive native type, **generating the
/// wrapper newtype for you**.
///
/// You give it a type name (the `key <Type>` identifier) and a redb-native type;
/// the macro emits a `struct <Type>(pub <native>)` (deriving the usual traits),
/// wires up the codec, and creates the `<Type>KeyV<VERSION>` alias. Because the
/// macro owns the type, the version-stable redb key name (`VersionedKey::NAME`)
/// is simply the stringified type name. If you already have your own newtype, or
/// want a redb key name that differs from the type name, use
/// [`define_native_newtype_key!`].
///
/// ```ignore
/// // generates `pub struct JobId(pub u16);`; redb key name is "JobId"
/// define_native_key! {
///     pub key JobId {
///         native = u16;
///     }
/// }
/// ```
#[macro_export]
macro_rules! define_native_key {
    // v0 shorthand: no version / previous / migrate.
    (
        $(#[$alias_attribute:meta])*
        $alias_visibility:vis key $value:ident {
            native = $native:ty;
        }
    ) => {
        $crate::define_native_key! {
            $(#[$alias_attribute])*
            $alias_visibility key $value {
                version = 0;
                previous = Self;

                migrate(previous) {
                    ::core::result::Result::Ok(previous)
                }

                native = $native;
            }
        }
    };

    // Full form.
    (
        $(#[$alias_attribute:meta])*
        $alias_visibility:vis key $value:ident {
            version = $version:literal;
            previous = $previous:ty;

            migrate($previous_value:ident) $migrate:block

            native = $native:ty;
        }
    ) => {
        #[derive(
            ::core::fmt::Debug,
            ::core::clone::Clone,
            ::core::marker::Copy,
            ::core::cmp::PartialEq,
            ::core::cmp::Eq,
            ::core::cmp::PartialOrd,
            ::core::cmp::Ord,
        )]
        $alias_visibility struct $value(pub $native);

        $crate::key::paste::paste! {
            $(#[$alias_attribute])*
            $alias_visibility type [<$value Key V $version>] =
                $crate::key::Key<$value, $crate::key::native_key::NativeKeyMarker>;

            impl $crate::key::VersionedKey for $value {
                type Codec = $crate::key::native_key::NativeKeyMarker;
                type Previous = $previous;

                const NAME: &'static str = ::core::stringify!($value);
                const VERSION: usize = $version;

                fn migrate_from_previous(
                    $previous_value: Self::Previous,
                ) -> ::core::result::Result<Self, $crate::api::MigrationErr>
                $migrate
            }

            impl $crate::key::native_key::NativeKey for $value {
                type N = $native;

                fn from_native(value: Self::N) -> Self {
                    Self(value)
                }

                fn as_native(&self) -> &Self::N {
                    &self.0
                }
            }

            const _: () = {
                [<$value Key V $version>]::assert_schema();
            };
        }
    };
}

/// Defines a native-codec key from a newtype you have **already defined**.
///
/// `key_name` is the version-stable redb key name (`VersionedKey::NAME`); it is
/// kept separate from the Rust type name (the `key <Type>` identifier) because
/// an existing domain type may want a different on-disk name. By default the
/// wrapping is generated as `Self(value)` / `&self.0`; if the field is private
/// (constructed / read through methods), supply optional `from_native` and
/// `as_native` blocks. To have the wrapper generated for you, use
/// [`define_native_key!`].
///
/// ```ignore
/// #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
/// pub struct JobId(pub u64);
/// define_native_newtype_key! {
///     pub key JobId {
///         key_name = "job_id";
///         native = u64;
///     }
/// }
///
/// // explicit wrapping for a private field
/// define_native_newtype_key! {
///     pub key AccountId {
///         key_name = "account_id";
///         native = u64;
///         from_native(value) { AccountId::new(value) }
///         as_native(this) { this.inner() }
///     }
/// }
/// ```
#[macro_export]
macro_rules! define_native_newtype_key {
    // v0 shorthand. The `from_native` / `as_native` block is optional and, when
    // present, is forwarded to the full form below.
    (
        $(#[$alias_attribute:meta])*
        $alias_visibility:vis key $value:ident {
            key_name = $key_name:expr;
            native = $native:ty;
            $(
                from_native($native_value:ident) $from_native:block
                as_native($native_reference:ident) $as_native:block
            )?
        }
    ) => {
        $crate::define_native_newtype_key! {
            $(#[$alias_attribute])*
            $alias_visibility key $value {
                key_name = $key_name;
                version = 0;
                previous = Self;

                migrate(previous) {
                    ::core::result::Result::Ok(previous)
                }

                native = $native;
                $(
                    from_native($native_value) $from_native
                    as_native($native_reference) $as_native
                )?
            }
        }
    };

    // Full form with explicit wrapping — use this when the newtype's field is
    // private and constructed / read through methods.
    (
        $(#[$alias_attribute:meta])*
        $alias_visibility:vis key $value:ident {
            key_name = $key_name:expr;
            version = $version:literal;
            previous = $previous:ty;

            migrate($previous_value:ident) $migrate:block

            native = $native:ty;
            from_native($native_value:ident) $from_native:block
            as_native($native_reference:ident) $as_native:block
        }
    ) => {
        $crate::key::paste::paste! {
            $(#[$alias_attribute])*
            $alias_visibility type [<$value Key V $version>] =
                $crate::key::Key<$value, $crate::key::native_key::NativeKeyMarker>;

            impl $crate::key::VersionedKey for $value {
                type Codec = $crate::key::native_key::NativeKeyMarker;
                type Previous = $previous;

                const NAME: &'static str = $key_name;
                const VERSION: usize = $version;

                fn migrate_from_previous(
                    $previous_value: Self::Previous,
                ) -> ::core::result::Result<Self, $crate::api::MigrationErr>
                $migrate
            }

            impl $crate::key::native_key::NativeKey for $value {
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

    // Full form with the default wrapping (`Self(value)` / `&self.0`).
    (
        $(#[$alias_attribute:meta])*
        $alias_visibility:vis key $value:ident {
            key_name = $key_name:expr;
            version = $version:literal;
            previous = $previous:ty;

            migrate($previous_value:ident) $migrate:block

            native = $native:ty;
        }
    ) => {
        $crate::key::paste::paste! {
            $(#[$alias_attribute])*
            $alias_visibility type [<$value Key V $version>] =
                $crate::key::Key<$value, $crate::key::native_key::NativeKeyMarker>;

            impl $crate::key::VersionedKey for $value {
                type Codec = $crate::key::native_key::NativeKeyMarker;
                type Previous = $previous;

                const NAME: &'static str = $key_name;
                const VERSION: usize = $version;

                fn migrate_from_previous(
                    $previous_value: Self::Previous,
                ) -> ::core::result::Result<Self, $crate::api::MigrationErr>
                $migrate
            }

            impl $crate::key::native_key::NativeKey for $value {
                type N = $native;

                fn from_native(value: Self::N) -> Self {
                    Self(value)
                }

                fn as_native(&self) -> &Self::N {
                    &self.0
                }
            }

            const _: () = {
                [<$value Key V $version>]::assert_schema();
            };
        }
    };
}

/// Defines an rkyv-codec key.
///
/// `key_name` is the version-stable redb key name (`VersionedKey::NAME`),
/// separate from the Rust type name. `fixed_width` and a `compare` override are
/// both optional; supplying `compare` overrides [`RkyvKey::compare_archived`]
/// for a zero-copy comparison, and omitting it falls back to the default (full
/// deserialize + `Ord`).
///
/// ```ignore
/// define_rkyv_key! {
///     pub key RkId {
///         key_name = "rk_id";
///         version = 1;
///         previous = RkIdV0;
///         migrate(prev) { Ok(RkId(prev.0)) }
///
///         fixed_width = Some(8);
///         compare(l, r) { l.0.cmp(&r.0) }
///     }
/// }
/// ```
#[macro_export]
macro_rules! define_rkyv_key {
    // v0 shorthand.
    (
        $(#[$alias_attribute:meta])*
        $alias_visibility:vis key $value:ident {
            key_name = $key_name:expr;
            $(fixed_width = $fixed_width:expr;)?
            $(compare($left:ident, $right:ident) $compare:block)?
        }
    ) => {
        $crate::define_rkyv_key! {
            $(#[$alias_attribute])*
            $alias_visibility key $value {
                key_name = $key_name;
                version = 0;
                previous = Self;

                migrate(previous) {
                    ::core::result::Result::Ok(previous)
                }

                $(fixed_width = $fixed_width;)?
                $(compare($left, $right) $compare)?
            }
        }
    };

    // Full form.
    (
        $(#[$alias_attribute:meta])*
        $alias_visibility:vis key $value:ident {
            key_name = $key_name:expr;
            version = $version:literal;
            previous = $previous:ty;

            migrate($previous_value:ident) $migrate:block

            $(fixed_width = $fixed_width:expr;)?
            $(compare($left:ident, $right:ident) $compare:block)?
        }
    ) => {
        $crate::key::paste::paste! {
            $(#[$alias_attribute])*
            $alias_visibility type [<$value Key V $version>] =
                $crate::key::Key<$value, $crate::key::rkyv_key::RkyvKeyMarker>;

            impl $crate::key::VersionedKey for $value {
                type Codec = $crate::key::rkyv_key::RkyvKeyMarker;
                type Previous = $previous;

                const NAME: &'static str = $key_name;
                const VERSION: usize = $version;

                fn migrate_from_previous(
                    $previous_value: Self::Previous,
                ) -> ::core::result::Result<Self, $crate::api::MigrationErr>
                $migrate
            }

            impl $crate::key::rkyv_key::RkyvKey for $value {
                $(
                    const FIXED_WIDTH: ::core::option::Option<usize> = $fixed_width;
                )?

                $(
                    fn compare_archived(
                        $left: &$crate::key::rkyv::Archived<Self>,
                        $right: &$crate::key::rkyv::Archived<Self>,
                    ) -> ::core::cmp::Ordering
                    where
                        Self: $crate::key::rkyv::Archive,
                        $crate::key::rkyv::Archived<Self>:
                            $crate::key::rkyv::Deserialize<
                                Self,
                                $crate::key::rkyv::api::high::HighDeserializer<
                                    $crate::key::rkyv::rancor::Error,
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

pub use crate::{define_native_key, define_native_newtype_key, define_rkyv_key};
