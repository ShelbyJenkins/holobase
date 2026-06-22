//! Both types will be wrapped around new types that implement the version as a const generic usize.
//! Non-zero versions will require the implemention of a previous versions
//! as well as a migration function between from the previous version to the new version.
//! This allows a migration chain from version 0 to the latest version.
//!
//!
//! avoid where clauses like
//! ```
//! impl<T> ::redb::Value for Key<T>
//! where
//!     T: DbKey,
//! {}
//! ```
//! instead do
//! ```
//! impl<T: DbKey> ::redb::Value for Key<T> {}
//! ```
//
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key<T> {
    value: T,
}

impl<T> Key<T> {
    pub fn into_inner(self) -> T {
        self.value
    }

    pub fn as_inner(&self) -> &T {
        &self.value
    }
}

impl<T> From<T> for Key<T> {
    fn from(value: T) -> Self {
        Self { value }
    }
}

pub trait DbKey: std::fmt::Debug + Ord + Sized + 'static {
    type Codec: codec::KeyCodec<Self>;

    const NAME: &'static str;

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

pub mod codec {
    use super::DbKey;

    #[doc(hidden)]
    pub trait KeyCodec<T>
    where
        T: std::fmt::Debug + Ord + Sized + 'static,
    {
        type AsBytes<'a>: AsRef<[u8]> + 'a
        where
            T: 'a;

        fn fixed_width() -> Option<usize>;

        fn from_bytes(data: &[u8]) -> T;

        fn as_bytes<'a>(value: &'a T) -> Self::AsBytes<'a>;

        fn compare(left: &[u8], right: &[u8]) -> std::cmp::Ordering;
    }

    pub trait AsNative<N>: std::fmt::Debug + Sized {
        fn from_native(value: N) -> Self;

        fn as_native(&self) -> &N;
    }

    pub struct Native<N>(std::marker::PhantomData<fn() -> N>);

    pub struct Rkyv;

    impl<T, N> KeyCodec<T> for Native<N>
    where
        T: AsNative<N> + std::fmt::Debug + Ord + Sized + 'static,
        N: ::redb::Key + std::fmt::Debug + Sized + 'static,
        for<'a> N: ::redb::Value<SelfType<'a> = N>,
    {
        type AsBytes<'a>
            = <N as ::redb::Value>::AsBytes<'a>
        where
            T: 'a;

        fn fixed_width() -> Option<usize> {
            <N as ::redb::Value>::fixed_width()
        }

        fn from_bytes(data: &[u8]) -> T {
            T::from_native(<N as ::redb::Value>::from_bytes(data))
        }

        fn as_bytes<'a>(value: &'a T) -> Self::AsBytes<'a> {
            <N as ::redb::Value>::as_bytes(value.as_native())
        }

        fn compare(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
            <N as ::redb::Key>::compare(left, right)
        }
    }

    impl<T> KeyCodec<T> for Rkyv
    where
        T: DbKey + rkyv::Archive,
        T: for<'a> rkyv::Serialize<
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
        type AsBytes<'a>
            = rkyv::util::AlignedVec
        where
            T: 'a;

        fn fixed_width() -> Option<usize> {
            None
        }

        fn from_bytes(data: &[u8]) -> T {
            rkyv::from_bytes::<T, rkyv::rancor::Error>(data).expect("invalid rkyv key bytes")
        }

        fn as_bytes<'a>(value: &'a T) -> Self::AsBytes<'a> {
            rkyv::to_bytes::<rkyv::rancor::Error>(value).expect("failed to serialize rkyv key")
        }

        fn compare(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
            // SAFETY:
            // - These bytes are expected to have been produced by this codec.
            // - The configured rkyv format uses `unaligned`, so redb's byte
            //   slice does not need additional alignment.
            //
            // This assumes the persisted database bytes are not corrupted.
            // Use `rkyv::access` here instead if validation is required for
            // every comparison.
            let left_archived = unsafe { rkyv::access_unchecked::<rkyv::Archived<T>>(left) };

            let right_archived = unsafe { rkyv::access_unchecked::<rkyv::Archived<T>>(right) };

            let ordering = <T as DbKey>::compare_archived(left_archived, right_archived);

            #[cfg(debug_assertions)]
            {
                let left: T = rkyv::deserialize::<T, rkyv::rancor::Error>(left_archived)
                    .expect("failed to deserialize archived left key");

                let right: T = rkyv::deserialize::<T, rkyv::rancor::Error>(right_archived)
                    .expect("failed to deserialize archived right key");

                debug_assert_eq!(
                    ordering,
                    left.cmp(&right),
                    "archived comparison disagrees with Ord",
                );
            }

            ordering
        }
    }

    pub struct Postcard;

    impl<T> KeyCodec<T> for Postcard
    where
        T: std::fmt::Debug + Ord + serde::Serialize + serde::de::DeserializeOwned + Sized + 'static,
    {
        type AsBytes<'a>
            = Vec<u8>
        where
            T: 'a;

        fn fixed_width() -> Option<usize> {
            None
        }

        fn from_bytes(data: &[u8]) -> T {
            let (value, remaining): (T, &[u8]) =
                postcard::take_from_bytes(data).expect("invalid postcard key bytes");

            assert!(
                remaining.is_empty(),
                "postcard key bytes contained trailing data",
            );

            value
        }

        fn as_bytes<'a>(value: &'a T) -> Self::AsBytes<'a> {
            postcard::to_allocvec(value).expect("failed to serialize postcard key")
        }

        fn compare(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
            let left: T = <Self as KeyCodec<T>>::from_bytes(left);

            let right: T = <Self as KeyCodec<T>>::from_bytes(right);

            left.cmp(&right)
        }
    }
}

impl<T> ::redb::Value for Key<T>
where
    T: DbKey,
{
    type SelfType<'a>
        = Self
    where
        Self: 'a;

    type AsBytes<'a>
        = <T::Codec as codec::KeyCodec<T>>::AsBytes<'a>
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        <T::Codec as codec::KeyCodec<T>>::fixed_width()
    }

    fn from_bytes<'a>(data: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        Self::from(<T::Codec as codec::KeyCodec<T>>::from_bytes(data))
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        <T::Codec as codec::KeyCodec<T>>::as_bytes(&value.value)
    }

    fn type_name() -> ::redb::TypeName {
        ::redb::TypeName::new(T::NAME)
    }
}

impl<T> ::redb::Key for Key<T>
where
    T: DbKey,
{
    fn compare(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
        <T::Codec as codec::KeyCodec<T>>::compare(left, right)
    }
}

#[cfg(test)]
mod tests {
    #![allow(dead_code)]

    #[derive(
        rkyv::Archive,
        rkyv::Serialize,
        rkyv::Deserialize,
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        PartialOrd,
        Ord,
    )]
    pub struct JobId(u64);

    impl super::codec::AsNative<u64> for JobId {
        fn from_native(value: u64) -> Self {
            Self(value)
        }

        fn as_native(&self) -> &u64 {
            &self.0
        }
    }

    impl super::DbKey for JobId {
        type Codec = super::codec::Native<u64>;

        const NAME: &'static str = "myapp::JobId";
    }

    #[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, Debug, Clone, PartialEq, Eq)]
    pub struct ScheduledJob {
        id: JobId,
        run_at_ms: u64,
        priority: u16,
        queue: String,
    }

    impl Ord for ScheduledJob {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            self.run_at_ms
                .cmp(&other.run_at_ms)
                .then_with(|| other.priority.cmp(&self.priority))
                .then_with(|| self.id.cmp(&other.id))
                .then_with(|| self.queue.cmp(&other.queue))
        }
    }

    impl PartialOrd for ScheduledJob {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }

    impl super::DbKey for ScheduledJob {
        type Codec = super::codec::Rkyv;

        const NAME: &'static str = "myapp::ScheduledJob";

        fn compare_archived(
            left: &rkyv::Archived<Self>,
            right: &rkyv::Archived<Self>,
        ) -> std::cmp::Ordering
        where
            Self: rkyv::Archive,
            rkyv::Archived<Self>:
                rkyv::Deserialize<Self, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
        {
            left.run_at_ms
                .to_native()
                .cmp(&right.run_at_ms.to_native())
                .then_with(|| left.id.0.to_native().cmp(&right.id.0.to_native()))
        }
    }

    fn key_type_check_owned<T>(key: T)
    where
        T: ::redb::Key + 'static,
        for<'a> T: ::redb::Value<SelfType<'a> = T>,
    {
        let bytes = <T as ::redb::Value>::as_bytes(&key);

        let _ = <T as ::redb::Value>::from_bytes(bytes.as_ref());
    }

    fn key_type_check_borrowed<T>(key: &T)
    where
        T: ::redb::Key + 'static,
        for<'a> T: ::redb::Value<SelfType<'a> = T>,
    {
        let _ = <T as ::redb::Value>::as_bytes(key);
    }

    #[test]
    fn native_newtype_uses_u64_codec() {
        key_type_check_owned(super::Key::from(JobId(42)));

        let key = super::Key::from(JobId(7));
        key_type_check_borrowed(&key);

        let wrapped_key = super::Key::from(JobId(42));

        let wrapped_bytes = <super::Key<JobId> as ::redb::Value>::as_bytes(&wrapped_key);

        let native_bytes = <u64 as ::redb::Value>::as_bytes(&42_u64);

        assert_eq!(wrapped_bytes.as_ref(), native_bytes.as_ref(),);
    }

    #[test]
    fn rkyv_key_round_trips() {
        let job = ScheduledJob {
            id: JobId(1),
            run_at_ms: 1_725_000_000_000,
            priority: 10,
            queue: String::from("critical"),
        };

        key_type_check_owned(super::Key::from(job.clone()));

        let key = super::Key::from(job);

        let bytes = <super::Key<ScheduledJob> as ::redb::Value>::as_bytes(&key);

        let decoded = <super::Key<ScheduledJob> as ::redb::Value>::from_bytes(bytes.as_ref());

        assert_eq!(decoded, key);
    }

    #[test]
    fn archived_compare_matches_ord() {
        let first = super::Key::from(ScheduledJob {
            id: JobId(1),
            run_at_ms: 1_725_000_000_000,
            priority: 10,
            queue: String::from("critical"),
        });

        let second = super::Key::from(ScheduledJob {
            id: JobId(2),
            run_at_ms: 1_725_000_000_000,
            priority: 5,
            queue: String::from("default"),
        });

        let first_bytes = <super::Key<ScheduledJob> as ::redb::Value>::as_bytes(&first);

        let second_bytes = <super::Key<ScheduledJob> as ::redb::Value>::as_bytes(&second);

        let ordering = <super::Key<ScheduledJob> as ::redb::Key>::compare(
            first_bytes.as_ref(),
            second_bytes.as_ref(),
        );

        assert_eq!(ordering, first.as_inner().cmp(second.as_inner()),);
    }

    #[test]
    fn type_name_comes_from_db_key() {
        let job_id = <super::Key<JobId> as ::redb::Value>::type_name();

        let scheduled_job = <super::Key<ScheduledJob> as ::redb::Value>::type_name();

        assert_eq!(job_id.name(), "myapp::JobId");
        assert_eq!(scheduled_job.name(), "myapp::ScheduledJob",);
    }
}
