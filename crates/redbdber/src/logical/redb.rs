use super::*;

/// redb sees every storable column as opaque bytes; the [`Storable`] impl
/// does the rest.
///
/// Its redb type name contains one [`SchemaId`] for every column role. Payload
/// markers and non-default ordering metadata participate in that identity,
/// while payload values remain ordinary encoded record data and are skipped
/// only by generated comparison.
///
/// This wrapper exists because a `Storable` type cannot implement
/// `redb::Value` directly (foreign trait, bare type parameter — orphan rule;
/// and redb already implements `Value` for the native types). It also keeps
/// redb's infallible, eager `from_bytes` a no-op so that all real decoding
/// happens in the logical layer, where errors have somewhere to go.
pub(crate) struct ValueBytes<S: Storable + ?Sized>(PhantomData<fn() -> *const S>);

impl<S: Storable + ?Sized> ValueBytes<S> {
    pub(crate) fn encode<'a>(value: &'a S::Input) -> Result<S::Bytes<'a>, CodecErr> {
        let bytes = S::bytes(value)?;

        if let Some(expected_width) = S::fixed_width() {
            let actual_width = bytes.as_ref().len();
            if actual_width != expected_width {
                return Err(CodecErr::new(
                    CodecPhase::Bytes,
                    format!(
                        "encoded byte length {actual_width} does not match fixed width \
                         {expected_width}"
                    ),
                ));
            }
        }

        Ok(bytes)
    }
}

impl<S: Storable + ?Sized> core::fmt::Debug for ValueBytes<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ValueBytes")
    }
}

impl<S: Storable + ?Sized> ::redb::Value for ValueBytes<S> {
    type SelfType<'a>
        = &'a [u8]
    where
        Self: 'a;
    type AsBytes<'a>
        = &'a [u8]
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        S::fixed_width()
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
        // Rendering is what runs the grammar checks: every shape validates its
        // own tokens as it writes them, so an id that reaches redb has already
        // been checked. The old `Schema::validate()` call site was here because
        // the data-shaped schema had to be walked separately first.
        ::redb::TypeName::new(&S::schema_id())
    }
}

// Only an ordered root reaches a redb key position. redb keys ordinary-table
// keys, multimap keys, and multimap members through this impl, so restricting
// it is what makes an unordered column unrepresentable rather than silently
// collapsed to one entry.
impl<S: Orderable> ::redb::Key for ValueBytes<S> {
    fn compare(left: &[u8], right: &[u8]) -> ::core::cmp::Ordering {
        const {
            assert_ordered::<S>();
        }

        // SAFETY: redb compares only bytes it holds, and every byte it holds
        // reached it through `ValueBytes::encode`, which builds it from a live
        // value. Validation stays on the paths that read foreign bytes:
        // `Storable::view`, which every caller-facing read goes through.
        unsafe { S::cmp_view(&S::view_for_cmp(left), &S::view_for_cmp(right)) }
    }
}

/// Guarded access to bytes read from a redb value position.
pub struct StorableAccess<'guard, S: Storable + ?Sized> {
    guard: ::redb::AccessGuard<'guard, ValueBytes<S>>,
}

impl<'guard, S: Storable + ?Sized> StorableAccess<'guard, S> {
    pub(crate) fn new(guard: ::redb::AccessGuard<'guard, ValueBytes<S>>) -> Self {
        Self { guard }
    }

    /// Decodes a view borrowing this access.
    pub fn view(&self) -> Result<S::View<'_>, CodecErr> {
        S::view(self.guard.value())
    }

    /// Decodes a view borrowing this access, panicking on malformed bytes.
    #[track_caller]
    pub fn view_or_panic(&self) -> S::View<'_> {
        S::view_or_panic(self.guard.value())
    }

    /// Reconstructs an owned value from the guarded bytes.
    pub fn to_owned(&self) -> Result<S::Owned, CodecErr> {
        S::to_owned(self.view()?)
    }

    /// Reconstructs an owned value, panicking on malformed bytes.
    #[track_caller]
    pub fn to_owned_or_panic(&self) -> S::Owned {
        S::to_owned_or_panic(self.view_or_panic())
    }
}

/// Guarded access to bytes read from an ordered key or multimap-member position.
///
/// These bytes are a persisted representative of values that compare equal,
/// not necessarily a canonical encoding of that comparison class.
pub struct KeyAccess<'guard, S: Storable + ?Sized> {
    guard: ::redb::AccessGuard<'guard, ValueBytes<S>>,
}

impl<'guard, S: Storable + ?Sized> KeyAccess<'guard, S> {
    pub(crate) fn new(guard: ::redb::AccessGuard<'guard, ValueBytes<S>>) -> Self {
        Self { guard }
    }

    /// Decodes a view borrowing this access.
    pub fn view(&self) -> Result<S::View<'_>, CodecErr> {
        S::view(self.guard.value())
    }

    /// Decodes a view borrowing this access, panicking on malformed bytes.
    #[track_caller]
    pub fn view_or_panic(&self) -> S::View<'_> {
        S::view_or_panic(self.guard.value())
    }

    /// Reconstructs an owned value from the guarded bytes.
    pub fn to_owned(&self) -> Result<S::Owned, CodecErr> {
        S::to_owned(self.view()?)
    }

    /// Reconstructs an owned value, panicking on malformed bytes.
    #[track_caller]
    pub fn to_owned_or_panic(&self) -> S::Owned {
        S::to_owned_or_panic(self.view_or_panic())
    }
}
