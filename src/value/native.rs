use crate::value::{LogicalTypeName, ValueSerdeError, logical::LogicalValue};

impl LogicalValue for u64 {
    const TYPE_NAME: LogicalTypeName = LogicalTypeName::new("u64");

    type Owned = u64;
    type View<'a> = u64;

    type Bytes<'a>
        = [u8; 8]
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        Some(8)
    }

    fn bytes(&self) -> Result<Self::Bytes<'_>, ValueSerdeError> {
        Ok(self.to_le_bytes())
    }

    #[track_caller]
    fn bytes_or_panic(&self) -> Self::Bytes<'_> {
        self.to_le_bytes()
    }

    fn view<'a>(bytes: &'a [u8]) -> Result<Self::View<'a>, ValueSerdeError> {
        let bytes: [u8; 8] =
            bytes
                .try_into()
                .map_err(|error: ::core::array::TryFromSliceError| {
                    ValueSerdeError::new(Self::TYPE_NAME.as_str(), "view", error.to_string())
                })?;

        Ok(u64::from_le_bytes(bytes))
    }

    #[track_caller]
    fn view_or_panic<'a>(bytes: &'a [u8]) -> Self::View<'a> {
        let bytes: [u8; 8] = bytes
            .try_into()
            .unwrap_or_else(|error| panic!("{} view failed: {error}", Self::TYPE_NAME.as_str()));

        u64::from_le_bytes(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, ValueSerdeError> {
        Ok(view)
    }

    #[track_caller]
    fn to_owned_or_panic(view: Self::View<'_>) -> Self::Owned {
        view
    }
}

impl LogicalValue for str {
    const TYPE_NAME: LogicalTypeName = LogicalTypeName::new("utf8");

    type Owned = String;
    type View<'a> = &'a str;

    type Bytes<'a>
        = &'a [u8]
    where
        Self: 'a;

    fn bytes(&self) -> Result<Self::Bytes<'_>, ValueSerdeError> {
        Ok(self.as_bytes())
    }

    #[track_caller]
    fn bytes_or_panic(&self) -> Self::Bytes<'_> {
        self.as_bytes()
    }

    fn view<'a>(bytes: &'a [u8]) -> Result<Self::View<'a>, ValueSerdeError> {
        ::core::str::from_utf8(bytes).map_err(|error| {
            ValueSerdeError::new(Self::TYPE_NAME.as_str(), "view", error.to_string())
        })
    }

    #[track_caller]
    fn view_or_panic<'a>(bytes: &'a [u8]) -> Self::View<'a> {
        ::core::str::from_utf8(bytes)
            .unwrap_or_else(|error| panic!("{} view failed: {error}", Self::TYPE_NAME.as_str()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, ValueSerdeError> {
        Ok(view.to_owned())
    }

    #[track_caller]
    fn to_owned_or_panic(view: Self::View<'_>) -> Self::Owned {
        view.to_owned()
    }
}

impl LogicalValue for String {
    const TYPE_NAME: LogicalTypeName = LogicalTypeName::new("utf8");

    type Owned = String;
    type View<'a> = &'a str;

    type Bytes<'a>
        = &'a [u8]
    where
        Self: 'a;

    fn bytes(&self) -> Result<Self::Bytes<'_>, ValueSerdeError> {
        Ok(self.as_bytes())
    }

    #[track_caller]
    fn bytes_or_panic(&self) -> Self::Bytes<'_> {
        self.as_bytes()
    }

    fn view<'a>(bytes: &'a [u8]) -> Result<Self::View<'a>, ValueSerdeError> {
        ::core::str::from_utf8(bytes).map_err(|error| {
            ValueSerdeError::new(Self::TYPE_NAME.as_str(), "view", error.to_string())
        })
    }

    #[track_caller]
    fn view_or_panic<'a>(bytes: &'a [u8]) -> Self::View<'a> {
        ::core::str::from_utf8(bytes)
            .unwrap_or_else(|error| panic!("{} view failed: {error}", Self::TYPE_NAME.as_str()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, ValueSerdeError> {
        Ok(view.to_owned())
    }

    #[track_caller]
    fn to_owned_or_panic(view: Self::View<'_>) -> Self::Owned {
        view.to_owned()
    }
}

impl<const N: usize> LogicalValue for [u8; N] {
    const TYPE_NAME: LogicalTypeName = LogicalTypeName::new("bytes-fixed");

    type Owned = [u8; N];
    type View<'a> = &'a [u8; N];

    type Bytes<'a>
        = &'a [u8; N]
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        Some(N)
    }

    fn bytes(&self) -> Result<Self::Bytes<'_>, ValueSerdeError> {
        Ok(self)
    }

    #[track_caller]
    fn bytes_or_panic(&self) -> Self::Bytes<'_> {
        self
    }

    fn view<'a>(bytes: &'a [u8]) -> Result<Self::View<'a>, ValueSerdeError> {
        let bytes: &[u8; N] =
            bytes
                .try_into()
                .map_err(|error: ::core::array::TryFromSliceError| {
                    ValueSerdeError::new(Self::TYPE_NAME.as_str(), "view", error.to_string())
                })?;

        Ok(bytes)
    }

    #[track_caller]
    fn view_or_panic<'a>(bytes: &'a [u8]) -> Self::View<'a> {
        let bytes: &[u8; N] = bytes
            .try_into()
            .unwrap_or_else(|error| panic!("{} view failed: {error}", Self::TYPE_NAME.as_str()));

        bytes
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, ValueSerdeError> {
        Ok(*view)
    }

    #[track_caller]
    fn to_owned_or_panic(view: Self::View<'_>) -> Self::Owned {
        *view
    }

    fn type_name() -> ::redb::TypeName {
        ::redb::TypeName::new(&format!("{}-{N}", Self::TYPE_NAME.as_str()))
    }
}
