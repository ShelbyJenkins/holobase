use crate::value::{LogicalTypeName, ValueSerdeError, logical::LogicalValue};

pub trait RkyvLogicalValue: ::rkyv::Archive + Sized + 'static {
    const TYPE_NAME: LogicalTypeName;
}

impl<T> LogicalValue for T
where
    T: RkyvLogicalValue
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
    const TYPE_NAME: LogicalTypeName = Self::TYPE_NAME;

    type Owned = T;
    type View<'a> = &'a ::rkyv::Archived<T>;

    type Bytes<'a>
        = ::rkyv::util::AlignedVec
    where
        Self: 'a;

    fn bytes(&self) -> Result<Self::Bytes<'_>, ValueSerdeError> {
        ::rkyv::to_bytes::<::rkyv::rancor::Error>(self).map_err(|error| {
            ValueSerdeError::new(Self::TYPE_NAME.as_str(), "bytes", error.to_string())
        })
    }

    #[track_caller]
    fn bytes_or_panic(&self) -> Self::Bytes<'_> {
        ::rkyv::to_bytes::<::rkyv::rancor::Error>(self)
            .unwrap_or_else(|error| panic!("{} bytes failed: {error}", Self::TYPE_NAME.as_str()))
    }

    fn view<'a>(bytes: &'a [u8]) -> Result<Self::View<'a>, ValueSerdeError> {
        ::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(bytes).map_err(|error| {
            ValueSerdeError::new(Self::TYPE_NAME.as_str(), "view", error.to_string())
        })
    }

    #[track_caller]
    fn view_or_panic<'a>(bytes: &'a [u8]) -> Self::View<'a> {
        ::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(bytes)
            .unwrap_or_else(|error| panic!("{} view failed: {error}", Self::TYPE_NAME.as_str()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, ValueSerdeError> {
        ::rkyv::deserialize::<T, ::rkyv::rancor::Error>(view).map_err(|error| {
            ValueSerdeError::new(Self::TYPE_NAME.as_str(), "to_owned", error.to_string())
        })
    }

    #[track_caller]
    fn to_owned_or_panic(view: Self::View<'_>) -> Self::Owned {
        ::rkyv::deserialize::<T, ::rkyv::rancor::Error>(view)
            .unwrap_or_else(|error| panic!("{} to_owned failed: {error}", Self::TYPE_NAME.as_str()))
    }
}

#[derive(
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, Debug, Clone, PartialEq, Eq, PartialOrd, Ord,
)]
pub struct ScheduledJob {
    pub id: u16,
    pub run_at_ms: u64,
    pub priority: u16,
    pub queue: String,
}

impl RkyvLogicalValue for ScheduledJob {
    const TYPE_NAME: LogicalTypeName = LogicalTypeName::new("scheduled-job");
}
