//! THIS IS MEANT TO BE A REPRESENTATION OF A POTENTIAL FINAL FORMAT AND SHOULD NOT BE CONSTRUED AS THE FINAL API
//! RedbDber - Logical table access
//! =================================
//!
//! Adapts logical [`Storable`] values to redb's ordinary and multimap table
//! interfaces. Table identities encode a stable application name and explicit
//! version into the physical redb table name. redb's typed open validates each
//! column's logical schema identity, and returned handles are checked for the
//! requested physical name before entering the logical API.
//!
//! Comparator equality, not byte equality, defines key and multimap-member
//! identity. Comparison follows the logical structure in resolved local order.
//! Fields marked `#[redbdber(payload)]` remain serialized but do not
//! participate in comparison.
//!
//! For ordinary tables, non-identifying data should normally live in the value
//! column. Inserting a comparator-equal key updates that value normally, but redb
//! does not specify which equal key encoding remains stored. Key payload read-back
//! is therefore indeterminate and is not an update channel.
//!
//! Payload fields are primarily useful for multimap members. A member has no
//! separate value column, so payload stores data alongside the member without
//! including that data in its logical identity. Member payload is effectively
//! write-once: a comparator-equal insert is a no-op. Updating it requires removing
//! the logical member and inserting its replacement, preferably in one write
//! transaction.
//!
//! A nominal newtype wrapper contributes its identifier to its logical schema.
//! Renaming one therefore changes its schema identity and causes typed table open
//! to reject the incompatible column interpretation.

use super::*;

const MAX_PHYSICAL_TABLE_NAME_LEN: usize = 255;

/// A logical table operation failure.
#[derive(Debug, thiserror::Error)]
pub enum TableErr {
    #[error(transparent)]
    Codec(#[from] CodecErr),
    #[error("opened table name mismatch: expected {expected:?}, found {actual:?}")]
    NameMismatch { expected: String, actual: String },
    #[error("table {table:?} kind mismatch: expected {expected}, found {actual}")]
    KindMismatch {
        table: String,
        expected: &'static str,
        actual: &'static str,
    },
    #[error(
        "table {table:?} schema mismatch: expected key {expected_key:?} and value \
         {expected_value:?}, found key {actual_key:?} and value {actual_value:?}"
    )]
    SchemaMismatch {
        table: String,
        expected_key: String,
        actual_key: String,
        expected_value: String,
        actual_value: String,
    },
    #[error(
        "table {table:?} type definition {type_name:?} was rejected by redb \
         (alignment {alignment}, width {width:?})"
    )]
    TypeDefinitionChanged {
        table: String,
        type_name: String,
        alignment: usize,
        width: Option<usize>,
    },
    #[error("table operation {operation} failed: {message}")]
    Backend {
        operation: &'static str,
        message: String,
    },
}

impl TableErr {
    pub(crate) fn backend(operation: &'static str, error: impl core::fmt::Display) -> Self {
        Self::Backend {
            operation,
            message: error.to_string(),
        }
    }
}

/// A table's stable application name and explicit physical version.
///
/// Declare identities in a `const` so invalid names or versions fail during
/// compilation. The physical redb name is encoded as `{name}:v{version}`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TableIdentity {
    physical_name: [u8; MAX_PHYSICAL_TABLE_NAME_LEN],
    name_len: u8,
    physical_name_len: u8,
    version: core::num::NonZeroU64,
}

impl TableIdentity {
    /// Maximum encoded table-name length accepted by RedbDber.
    ///
    /// This is a project-owned bound for the inline identity representation,
    /// not a claim about redb's own maximum.
    pub const MAX_PHYSICAL_NAME_LEN: usize = MAX_PHYSICAL_TABLE_NAME_LEN;

    /// Maximum stable application-name length.
    ///
    /// The remaining bytes are reserved for `:v` and the twenty decimal digits
    /// needed to encode any nonzero `u64` version.
    pub const MAX_NAME_LEN: usize = Self::MAX_PHYSICAL_NAME_LEN - 2 - 20;

    /// Creates a persistent table identity.
    ///
    /// Names must be non-empty ASCII identifiers. The first and last bytes must
    /// be an ASCII letter, digit, or underscore. Interior bytes may additionally
    /// be `-` or `.`. Versions begin at one.
    #[track_caller]
    pub const fn new(name: &str, version: u64) -> Self {
        let name_bytes = name.as_bytes();

        if name_bytes.is_empty() {
            ::const_panic::concat_panic!("\ntable name must not be empty");
        }
        if name_bytes.len() > Self::MAX_NAME_LEN {
            ::const_panic::concat_panic!(
                "\ntable name exceeds RedbDber's maximum length",
                "\nname: ",
                name,
                "\nlength: ",
                name_bytes.len(),
                "\nmaximum length: ",
                Self::MAX_NAME_LEN,
            );
        }

        let first = name_bytes[0];
        let first_is_valid = (first >= b'a' && first <= b'z')
            || (first >= b'A' && first <= b'Z')
            || (first >= b'0' && first <= b'9')
            || first == b'_';
        if !first_is_valid {
            ::const_panic::concat_panic!(
                "\ntable name must begin with an ASCII letter, digit, or underscore",
                "\nname: ",
                name,
                "\nfirst byte: ",
                first,
            );
        }

        let mut index = 0;
        while index < name_bytes.len() {
            let byte = name_bytes[index];
            let is_valid = (byte >= b'a' && byte <= b'z')
                || (byte >= b'A' && byte <= b'Z')
                || (byte >= b'0' && byte <= b'9')
                || byte == b'_'
                || byte == b'-'
                || byte == b'.';
            if !is_valid {
                ::const_panic::concat_panic!(
                    "\ntable name may contain only ASCII letters, digits, '_', '-', and '.'",
                    "\nname: ",
                    name,
                    "\nbyte index: ",
                    index,
                    "\nbyte: ",
                    byte,
                );
            }
            index += 1;
        }

        let last = name_bytes[name_bytes.len() - 1];
        if last == b'-' || last == b'.' {
            ::const_panic::concat_panic!(
                "\ntable name must not end with '-' or '.'",
                "\nname: ",
                name,
                "\nlast byte: ",
                last,
            );
        }

        let Some(version) = core::num::NonZeroU64::new(version) else {
            ::const_panic::concat_panic!(
                "\ntable version must be greater than zero",
                "\nversion: ",
                version,
            );
        };

        let mut digit_count = 1;
        let mut remaining = version.get();
        while remaining >= 10 {
            digit_count += 1;
            remaining /= 10;
        }

        let physical_name_len = name_bytes.len() + 2 + digit_count;
        let mut physical_name = [0; Self::MAX_PHYSICAL_NAME_LEN];

        index = 0;
        while index < name_bytes.len() {
            physical_name[index] = name_bytes[index];
            index += 1;
        }
        physical_name[index] = b':';
        physical_name[index + 1] = b'v';

        remaining = version.get();
        let mut digit_index = physical_name_len;
        while remaining != 0 {
            digit_index -= 1;
            physical_name[digit_index] = b'0' + (remaining % 10) as u8;
            remaining /= 10;
        }

        #[cfg(debug_assertions)]
        {
            let mut check_index = 0;

            while check_index < name_bytes.len() {
                debug_assert!(
                    physical_name[check_index] == name_bytes[check_index],
                    "physical table-name prefix must preserve the stable application name"
                );
                check_index += 1;
            }

            debug_assert!(
                physical_name[name_bytes.len()] == b':'
                    && physical_name[name_bytes.len() + 1] == b'v',
                "physical table name must place the ':v' delimiter immediately after the stable name"
            );

            debug_assert!(
                physical_name[name_bytes.len() + 2] != b'0',
                "physical table-name version suffix must use canonical decimal without a leading zero"
            );

            let mut decoded_version = 0u64;
            check_index = name_bytes.len() + 2;

            while check_index < physical_name_len {
                let digit = physical_name[check_index];

                debug_assert!(
                    digit >= b'0' && digit <= b'9',
                    "physical table-name version suffix must contain only decimal digits"
                );

                decoded_version = decoded_version * 10 + (digit - b'0') as u64;
                check_index += 1;
            }

            debug_assert!(
                decoded_version == version.get(),
                "physical table-name version suffix must decode to the stored version"
            );

            while check_index < Self::MAX_PHYSICAL_NAME_LEN {
                debug_assert!(
                    physical_name[check_index] == 0,
                    "unused physical table-name bytes must remain zero for canonical Eq and Hash"
                );
                check_index += 1;
            }
        }

        debug_assert!(
            name_bytes.len() <= u8::MAX as usize,
            "validated table name length must fit the stored u8 name length"
        );
        debug_assert!(
            physical_name_len <= u8::MAX as usize,
            "encoded physical table name length must fit the stored u8 physical-name length"
        );

        Self {
            physical_name,
            name_len: name_bytes.len() as u8,
            physical_name_len: physical_name_len as u8,
            version,
        }
    }

    /// The stable application-assigned portion of this identity.
    pub fn name(&self) -> &str {
        core::str::from_utf8(&self.physical_name[..self.name_len as usize])
            .expect("TableIdentity contains only validated ASCII")
    }

    /// The explicit physical-table version.
    pub const fn version(&self) -> u64 {
        self.version.get()
    }

    /// The complete name passed to redb.
    pub fn physical_name(&self) -> &str {
        core::str::from_utf8(&self.physical_name[..self.physical_name_len as usize])
            .expect("TableIdentity contains only validated ASCII")
    }

    fn validate_physical_name(&self, actual: &str) -> Result<(), TableErr> {
        let expected = self.physical_name();
        if expected == actual {
            Ok(())
        } else {
            Err(TableErr::NameMismatch {
                expected: expected.to_owned(),
                actual: actual.to_owned(),
            })
        }
    }
}

impl core::fmt::Debug for TableIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TableIdentity")
            .field("name", &self.name())
            .field("version", &self.version())
            .field("physical_name", &self.physical_name())
            .finish()
    }
}

impl core::fmt::Display for TableIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.physical_name())
    }
}

/// The persistent definition of an ordinary `K -> V` table.
///
/// Keys equal under their [`Storable`] comparator address one entry. A later
/// insert with different key payload bytes updates the ordinary value at that
/// logical key. Which comparator-equal key encoding remains stored is unspecified,
/// so non-identifying data should live in `V` and key payload read-back must not
/// be used as an update channel.
pub struct TableDefinition<K: Storable + ?Sized, V: Storable + ?Sized> {
    identity: TableIdentity,
    marker: PhantomData<fn() -> (*const K, *const V)>,
}

impl<K: Storable + ?Sized, V: Storable + ?Sized> TableDefinition<K, V> {
    pub const fn new(identity: TableIdentity) -> Self {
        Self {
            identity,
            marker: PhantomData,
        }
    }

    pub const fn identity(&self) -> &TableIdentity {
        &self.identity
    }

    pub fn name(&self) -> &str {
        self.identity.name()
    }

    pub const fn version(&self) -> u64 {
        self.identity.version()
    }

    pub fn physical_name(&self) -> &str {
        self.identity.physical_name()
    }

    /// The persistent redb type name expected for the key column.
    pub fn key_type_name(&self) -> String {
        <ValueBytes<K> as ::redb::Value>::type_name()
            .name()
            .to_owned()
    }

    /// The persistent redb type name expected for the value column.
    pub fn value_type_name(&self) -> String {
        <ValueBytes<V> as ::redb::Value>::type_name()
            .name()
            .to_owned()
    }

    /// Opens or creates this table and validates its persistent identity.
    ///
    /// The typed redb open compares the persisted table kind and key/value type
    /// names before returning a handle. The returned physical name is checked
    /// separately before the handle enters the logical API.
    pub(crate) fn open<'txn>(
        &self,
        transaction: &'txn ::redb::WriteTransaction,
    ) -> Result<Table<'txn, K, V>, TableErr> {
        K::SCHEMA.validate();
        V::SCHEMA.validate();

        let inner = transaction
            .open_table(self.redb_definition())
            .map_err(|error| self.open_err(error))?;

        Table::from_redb(*self, inner)
    }

    fn redb_definition(&self) -> ::redb::TableDefinition<'_, ValueBytes<K>, ValueBytes<V>> {
        ::redb::TableDefinition::new(self.physical_name())
    }

    fn validate_redb_table(
        &self,
        table: &::redb::Table<'_, ValueBytes<K>, ValueBytes<V>>,
    ) -> Result<(), TableErr> {
        self.identity
            .validate_physical_name(::redb::TableHandle::name(table))
    }

    fn open_err(&self, error: ::redb::TableError) -> TableErr {
        match error {
            ::redb::TableError::TableTypeMismatch { table, key, value } => {
                if let Err(error) = self.identity.validate_physical_name(&table) {
                    return error;
                }

                let expected_key = self.key_type_name();
                let expected_value = self.value_type_name();
                let actual_key = key.name().to_owned();
                let actual_value = value.name().to_owned();

                debug_assert!(
                    expected_key != actual_key || expected_value != actual_value,
                    "redb reported a table type mismatch for matching type names"
                );

                TableErr::SchemaMismatch {
                    table,
                    expected_key,
                    actual_key,
                    expected_value,
                    actual_value,
                }
            }
            ::redb::TableError::TableIsMultimap(table) => {
                if let Err(error) = self.identity.validate_physical_name(&table) {
                    return error;
                }

                TableErr::KindMismatch {
                    table,
                    expected: "ordinary",
                    actual: "multimap",
                }
            }
            ::redb::TableError::TypeDefinitionChanged {
                name,
                alignment,
                width,
            } => TableErr::TypeDefinitionChanged {
                table: self.physical_name().to_owned(),
                type_name: name.name().to_owned(),
                alignment,
                width,
            },
            error => TableErr::backend("open ordinary table", error),
        }
    }
}

impl<K: Storable + ?Sized, V: Storable + ?Sized> Clone for TableDefinition<K, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Storable + ?Sized, V: Storable + ?Sized> Copy for TableDefinition<K, V> {}

/// The persistent definition of a `K -> {V}` multimap table.
///
/// Multimap values form an ordered set. Comparator-equal values are one logical
/// member and cannot coexist under the same key. A payload field is the built-in
/// way to store non-identifying data alongside a member because it has no
/// separate value column. Member payload is effectively write-once: a
/// comparator-equal insert does not replace the
/// stored member encoding. Update it by removing the logical member and inserting
/// the replacement, preferably in one write transaction.
pub struct MultimapTableDefinition<K: Storable + ?Sized, V: Storable + ?Sized> {
    identity: TableIdentity,
    marker: PhantomData<fn() -> (*const K, *const V)>,
}

impl<K: Storable + ?Sized, V: Storable + ?Sized> MultimapTableDefinition<K, V> {
    pub const fn new(identity: TableIdentity) -> Self {
        Self {
            identity,
            marker: PhantomData,
        }
    }

    pub const fn identity(&self) -> &TableIdentity {
        &self.identity
    }

    pub fn name(&self) -> &str {
        self.identity.name()
    }

    pub const fn version(&self) -> u64 {
        self.identity.version()
    }

    pub fn physical_name(&self) -> &str {
        self.identity.physical_name()
    }

    /// The persistent redb type name expected for the key column.
    pub fn key_type_name(&self) -> String {
        <ValueBytes<K> as ::redb::Value>::type_name()
            .name()
            .to_owned()
    }

    /// The persistent redb type name expected for the ordered value column.
    pub fn value_type_name(&self) -> String {
        <ValueBytes<V> as ::redb::Value>::type_name()
            .name()
            .to_owned()
    }

    /// Opens or creates this multimap and validates its persistent identity.
    ///
    /// The typed redb open compares the persisted table kind and key/value type
    /// names before returning a handle. The returned physical name is checked
    /// separately before the handle enters the logical API.
    pub(crate) fn open<'txn>(
        &self,
        transaction: &'txn ::redb::WriteTransaction,
    ) -> Result<MultimapTable<'txn, K, V>, TableErr> {
        K::SCHEMA.validate();
        V::SCHEMA.validate();

        let inner = transaction
            .open_multimap_table(self.redb_definition())
            .map_err(|error| self.open_err(error))?;

        MultimapTable::from_redb(*self, inner)
    }

    fn redb_definition(&self) -> ::redb::MultimapTableDefinition<'_, ValueBytes<K>, ValueBytes<V>> {
        ::redb::MultimapTableDefinition::new(self.physical_name())
    }

    fn validate_redb_table(
        &self,
        table: &::redb::MultimapTable<'_, ValueBytes<K>, ValueBytes<V>>,
    ) -> Result<(), TableErr> {
        self.identity
            .validate_physical_name(::redb::MultimapTableHandle::name(table))
    }

    fn open_err(&self, error: ::redb::TableError) -> TableErr {
        match error {
            ::redb::TableError::TableTypeMismatch { table, key, value } => {
                if let Err(error) = self.identity.validate_physical_name(&table) {
                    return error;
                }

                let expected_key = self.key_type_name();
                let expected_value = self.value_type_name();
                let actual_key = key.name().to_owned();
                let actual_value = value.name().to_owned();

                debug_assert!(
                    expected_key != actual_key || expected_value != actual_value,
                    "redb reported a multimap type mismatch for matching type names"
                );

                TableErr::SchemaMismatch {
                    table,
                    expected_key,
                    actual_key,
                    expected_value,
                    actual_value,
                }
            }
            ::redb::TableError::TableIsNotMultimap(table) => {
                if let Err(error) = self.identity.validate_physical_name(&table) {
                    return error;
                }

                TableErr::KindMismatch {
                    table,
                    expected: "multimap",
                    actual: "ordinary",
                }
            }
            ::redb::TableError::TypeDefinitionChanged {
                name,
                alignment,
                width,
            } => TableErr::TypeDefinitionChanged {
                table: self.physical_name().to_owned(),
                type_name: name.name().to_owned(),
                alignment,
                width,
            },
            error => TableErr::backend("open multimap table", error),
        }
    }
}

impl<K: Storable + ?Sized, V: Storable + ?Sized> Clone for MultimapTableDefinition<K, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Storable + ?Sized, V: Storable + ?Sized> Copy for MultimapTableDefinition<K, V> {}

impl<S: Storable + ?Sized> ValueBytes<S> {
    fn encode_bounds<'a, Q, R>(
        range: &'a R,
    ) -> Result<
        (
            core::ops::Bound<S::Bytes<'a>>,
            core::ops::Bound<S::Bytes<'a>>,
        ),
        CodecErr,
    >
    where
        Q: ?Sized + core::borrow::Borrow<S::Input> + 'a,
        R: core::ops::RangeBounds<Q>,
    {
        let start = match <R as core::ops::RangeBounds<Q>>::start_bound(range) {
            core::ops::Bound::Included(key) => core::ops::Bound::Included(Self::encode(
                <Q as core::borrow::Borrow<S::Input>>::borrow(key),
            )?),
            core::ops::Bound::Excluded(key) => core::ops::Bound::Excluded(Self::encode(
                <Q as core::borrow::Borrow<S::Input>>::borrow(key),
            )?),
            core::ops::Bound::Unbounded => core::ops::Bound::Unbounded,
        };
        let end = match <R as core::ops::RangeBounds<Q>>::end_bound(range) {
            core::ops::Bound::Included(key) => core::ops::Bound::Included(Self::encode(
                <Q as core::borrow::Borrow<S::Input>>::borrow(key),
            )?),
            core::ops::Bound::Excluded(key) => core::ops::Bound::Excluded(Self::encode(
                <Q as core::borrow::Borrow<S::Input>>::borrow(key),
            )?),
            core::ops::Bound::Unbounded => core::ops::Bound::Unbounded,
        };

        Ok((start, end))
    }

    fn byte_bound<B: AsRef<[u8]>>(bound: &core::ops::Bound<B>) -> core::ops::Bound<&[u8]> {
        match bound {
            core::ops::Bound::Included(bytes) => core::ops::Bound::Included(bytes.as_ref()),
            core::ops::Bound::Excluded(bytes) => core::ops::Bound::Excluded(bytes.as_ref()),
            core::ops::Bound::Unbounded => core::ops::Bound::Unbounded,
        }
    }
}

/// Typed, lazy read access over a stored value's bytes.
pub struct StorableAccess<'a, S: Storable + ?Sized> {
    guard: ::redb::AccessGuard<'a, ValueBytes<S>>,
}

impl<'a, S: Storable + ?Sized> StorableAccess<'a, S> {
    pub(crate) fn new(guard: ::redb::AccessGuard<'a, ValueBytes<S>>) -> Self {
        Self { guard }
    }

    pub fn view(&self) -> Result<S::View<'_>, CodecErr> {
        S::view(self.guard.value())
    }

    #[track_caller]
    pub fn view_or_panic(&self) -> S::View<'_> {
        S::view_or_panic(self.guard.value())
    }

    pub fn to_owned(&self) -> Result<S::Owned, CodecErr> {
        S::to_owned(self.view()?)
    }

    #[track_caller]
    pub fn to_owned_or_panic(&self) -> S::Owned {
        S::to_owned_or_panic(self.view_or_panic())
    }
}

/// Typed, lazy read access over one stored ordered key or multimap value.
///
/// The guarded bytes are not a canonical representative of every source
/// value that compares equal. In particular, payload read from an
/// ordinary-table key is indeterminate. For a multimap
/// member, payload changes only after removing the logical member and inserting
/// its replacement.
pub struct KeyAccess<'a, S: Storable + ?Sized> {
    guard: ::redb::AccessGuard<'a, ValueBytes<S>>,
}

impl<'a, S: Storable + ?Sized> KeyAccess<'a, S> {
    pub(crate) fn new(guard: ::redb::AccessGuard<'a, ValueBytes<S>>) -> Self {
        Self { guard }
    }

    pub fn view(&self) -> Result<S::View<'_>, CodecErr> {
        S::view(self.guard.value())
    }

    #[track_caller]
    pub fn view_or_panic(&self) -> S::View<'_> {
        S::view_or_panic(self.guard.value())
    }

    pub fn to_owned(&self) -> Result<S::Owned, CodecErr> {
        S::to_owned(self.view()?)
    }

    #[track_caller]
    pub fn to_owned_or_panic(&self) -> S::Owned {
        S::to_owned_or_panic(self.view_or_panic())
    }
}

/// A lazy ordinary-table range or full-table iterator.
pub struct TableRange<'a, K: Storable + ?Sized, V: Storable + ?Sized> {
    inner: ::redb::Range<'a, ValueBytes<K>, ValueBytes<V>>,
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> TableRange<'a, K, V> {
    fn new(inner: ::redb::Range<'a, ValueBytes<K>, ValueBytes<V>>) -> Self {
        Self { inner }
    }
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> Iterator for TableRange<'a, K, V> {
    type Item = Result<(KeyAccess<'a, K>, StorableAccess<'a, V>), TableErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|entry| {
            entry
                .map(|(key, value)| (KeyAccess::new(key), StorableAccess::new(value)))
                .map_err(|error| TableErr::backend("iterate", error))
        })
    }
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> DoubleEndedIterator for TableRange<'a, K, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(|entry| {
            entry
                .map(|(key, value)| (KeyAccess::new(key), StorableAccess::new(value)))
                .map_err(|error| TableErr::backend("iterate", error))
        })
    }
}

/// A lazy iterator over all ordered values stored for one multimap key.
pub struct MultimapValues<'a, V: Storable + ?Sized> {
    inner: ::redb::MultimapValue<'a, ValueBytes<V>>,
}

impl<'a, V: Storable + ?Sized> MultimapValues<'a, V> {
    fn new(inner: ::redb::MultimapValue<'a, ValueBytes<V>>) -> Self {
        Self { inner }
    }
}

impl<'a, V: Storable + ?Sized> Iterator for MultimapValues<'a, V> {
    type Item = Result<KeyAccess<'a, V>, TableErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|value| {
            value
                .map(KeyAccess::new)
                .map_err(|error| TableErr::backend("iterate multimap values", error))
        })
    }
}

impl<'a, V: Storable + ?Sized> DoubleEndedIterator for MultimapValues<'a, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(|value| {
            value
                .map(KeyAccess::new)
                .map_err(|error| TableErr::backend("iterate multimap values", error))
        })
    }
}

/// A lazy multimap range or full-table iterator.
pub struct MultimapRange<'a, K: Storable + ?Sized, V: Storable + ?Sized> {
    inner: ::redb::MultimapRange<'a, ValueBytes<K>, ValueBytes<V>>,
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> MultimapRange<'a, K, V> {
    fn new(inner: ::redb::MultimapRange<'a, ValueBytes<K>, ValueBytes<V>>) -> Self {
        Self { inner }
    }
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> Iterator for MultimapRange<'a, K, V> {
    type Item = Result<(KeyAccess<'a, K>, MultimapValues<'a, V>), TableErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|entry| {
            entry
                .map(|(key, values)| (KeyAccess::new(key), MultimapValues::new(values)))
                .map_err(|error| TableErr::backend("iterate multimap", error))
        })
    }
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> DoubleEndedIterator
    for MultimapRange<'a, K, V>
{
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(|entry| {
            entry
                .map(|(key, values)| (KeyAccess::new(key), MultimapValues::new(values)))
                .map_err(|error| TableErr::backend("iterate multimap", error))
        })
    }
}

/// Read and write access to an ordinary table in a write transaction.
pub struct Table<'txn, K: Storable + ?Sized, V: Storable + ?Sized> {
    inner: ::redb::Table<'txn, ValueBytes<K>, ValueBytes<V>>,
}

impl<'txn, K: Storable + ?Sized, V: Storable + ?Sized> Table<'txn, K, V> {
    fn from_redb(
        definition: TableDefinition<K, V>,
        inner: ::redb::Table<'txn, ValueBytes<K>, ValueBytes<V>>,
    ) -> Result<Self, TableErr> {
        definition.validate_redb_table(&inner)?;
        Ok(Self { inner })
    }

    pub fn get(&self, key: &K::Input) -> Result<Option<StorableAccess<'_, V>>, TableErr> {
        let key = ValueBytes::<K>::encode(key)?;
        let value = ::redb::ReadableTable::get(&self.inner, key.as_ref())
            .map_err(|error| TableErr::backend("get", error))?;

        Ok(value.map(StorableAccess::new))
    }

    pub fn range<Q, R>(&self, range: R) -> Result<TableRange<'_, K, V>, TableErr>
    where
        Q: ?Sized + core::borrow::Borrow<K::Input>,
        R: core::ops::RangeBounds<Q>,
    {
        let (start, end) = ValueBytes::<K>::encode_bounds::<Q, R>(&range)?;
        let start = ValueBytes::<K>::byte_bound(&start);
        let end = ValueBytes::<K>::byte_bound(&end);
        let inner = ::redb::ReadableTable::<ValueBytes<K>, ValueBytes<V>>::range::<
            <ValueBytes<K> as ::redb::Value>::SelfType<'_>,
        >(&self.inner, (start, end))
        .map_err(|error| TableErr::backend("range", error))?;

        Ok(TableRange::new(inner))
    }

    pub fn iter(&self) -> Result<TableRange<'_, K, V>, TableErr> {
        let inner = ::redb::ReadableTable::iter(&self.inner)
            .map_err(|error| TableErr::backend("iterate", error))?;

        Ok(TableRange::new(inner))
    }

    pub fn first(&self) -> Result<Option<(KeyAccess<'_, K>, StorableAccess<'_, V>)>, TableErr> {
        let entry = ::redb::ReadableTable::first(&self.inner)
            .map_err(|error| TableErr::backend("first", error))?;

        Ok(entry.map(|(key, value)| (KeyAccess::new(key), StorableAccess::new(value))))
    }

    pub fn last(&self) -> Result<Option<(KeyAccess<'_, K>, StorableAccess<'_, V>)>, TableErr> {
        let entry = ::redb::ReadableTable::last(&self.inner)
            .map_err(|error| TableErr::backend("last", error))?;

        Ok(entry.map(|(key, value)| (KeyAccess::new(key), StorableAccess::new(value))))
    }

    pub fn len(&self) -> Result<u64, TableErr> {
        ::redb::ReadableTableMetadata::len(&self.inner)
            .map_err(|error| TableErr::backend("len", error))
    }

    pub fn is_empty(&self) -> Result<bool, TableErr> {
        ::redb::ReadableTableMetadata::is_empty(&self.inner)
            .map_err(|error| TableErr::backend("is_empty", error))
    }

    /// Inserts or replaces the ordinary value at the key's logical identity.
    ///
    /// Ordering-equal keys address the same entry even when their encoded bytes
    /// differ. The previous ordinary value is returned and the new ordinary value
    /// is stored, but redb does not specify which equal key encoding remains.
    /// Non-identifying data should therefore live in the value column rather than
    /// being read back from key payload.
    pub fn insert(
        &mut self,
        key: &K::Input,
        value: &V::Input,
    ) -> Result<Option<StorableAccess<'_, V>>, TableErr> {
        let key = ValueBytes::<K>::encode(key)?;
        let value = ValueBytes::<V>::encode(value)?;
        let previous = self
            .inner
            .insert(key.as_ref(), value.as_ref())
            .map_err(|error| TableErr::backend("insert", error))?;

        Ok(previous.map(StorableAccess::new))
    }

    pub fn remove(&mut self, key: &K::Input) -> Result<Option<StorableAccess<'_, V>>, TableErr> {
        let key = ValueBytes::<K>::encode(key)?;
        let previous = self
            .inner
            .remove(key.as_ref())
            .map_err(|error| TableErr::backend("remove", error))?;

        Ok(previous.map(StorableAccess::new))
    }
}

/// Read and write access to a multimap table in a write transaction.
///
/// Payload fields are primarily useful on multimap members because a member has
/// no separate value column. A comparator-equal insert does not replace stored
/// member payload. Remove the logical member and insert its replacement to update
/// payload, preferably within the same transaction.
pub struct MultimapTable<'txn, K: Storable + ?Sized, V: Storable + ?Sized> {
    inner: ::redb::MultimapTable<'txn, ValueBytes<K>, ValueBytes<V>>,
}

impl<'txn, K: Storable + ?Sized, V: Storable + ?Sized> MultimapTable<'txn, K, V> {
    fn from_redb(
        definition: MultimapTableDefinition<K, V>,
        inner: ::redb::MultimapTable<'txn, ValueBytes<K>, ValueBytes<V>>,
    ) -> Result<Self, TableErr> {
        definition.validate_redb_table(&inner)?;
        Ok(Self { inner })
    }

    pub fn get(&self, key: &K::Input) -> Result<MultimapValues<'_, V>, TableErr> {
        let key = ValueBytes::<K>::encode(key)?;
        let values = ::redb::ReadableMultimapTable::get(&self.inner, key.as_ref())
            .map_err(|error| TableErr::backend("multimap get", error))?;

        Ok(MultimapValues::new(values))
    }

    pub fn range<Q, R>(&self, range: R) -> Result<MultimapRange<'_, K, V>, TableErr>
    where
        Q: ?Sized + core::borrow::Borrow<K::Input>,
        R: core::ops::RangeBounds<Q>,
    {
        let (start, end) = ValueBytes::<K>::encode_bounds::<Q, R>(&range)?;
        let start = ValueBytes::<K>::byte_bound(&start);
        let end = ValueBytes::<K>::byte_bound(&end);
        let inner = ::redb::ReadableMultimapTable::<ValueBytes<K>, ValueBytes<V>>::range::<
            <ValueBytes<K> as ::redb::Value>::SelfType<'_>,
        >(&self.inner, (start, end))
        .map_err(|error| TableErr::backend("multimap range", error))?;

        Ok(MultimapRange::new(inner))
    }

    pub fn iter(&self) -> Result<MultimapRange<'_, K, V>, TableErr> {
        let inner = ::redb::ReadableMultimapTable::iter(&self.inner)
            .map_err(|error| TableErr::backend("iterate multimap", error))?;

        Ok(MultimapRange::new(inner))
    }

    pub fn len(&self) -> Result<u64, TableErr> {
        ::redb::ReadableTableMetadata::len(&self.inner)
            .map_err(|error| TableErr::backend("multimap len", error))
    }

    pub fn is_empty(&self) -> Result<bool, TableErr> {
        ::redb::ReadableTableMetadata::is_empty(&self.inner)
            .map_err(|error| TableErr::backend("multimap is_empty", error))
    }

    /// Inserts a logical member under `key`.
    ///
    /// Returns `false` when a new logical member is inserted. Returns `true` when
    /// a comparator-equal member already exists; that case is a no-op and does not
    /// replace its payload bytes.
    pub fn insert(&mut self, key: &K::Input, value: &V::Input) -> Result<bool, TableErr> {
        let key = ValueBytes::<K>::encode(key)?;
        let value = ValueBytes::<V>::encode(value)?;

        self.inner
            .insert(key.as_ref(), value.as_ref())
            .map_err(|error| TableErr::backend("multimap insert", error))
    }

    /// Removes the logical member identified by `value` under `key`.
    ///
    /// A comparator-equal representation identifies the member even when its
    /// encoded payload bytes differ. Returns `true` when a member was removed and
    /// `false` when none was present. To update payload, remove and reinsert the
    /// replacement in the same write transaction.
    pub fn remove(&mut self, key: &K::Input, value: &V::Input) -> Result<bool, TableErr> {
        let key = ValueBytes::<K>::encode(key)?;
        let value = ValueBytes::<V>::encode(value)?;

        self.inner
            .remove(key.as_ref(), value.as_ref())
            .map_err(|error| TableErr::backend("multimap remove", error))
    }

    pub fn remove_all(&mut self, key: &K::Input) -> Result<MultimapValues<'_, V>, TableErr> {
        let key = ValueBytes::<K>::encode(key)?;
        let values = self
            .inner
            .remove_all(key.as_ref())
            .map_err(|error| TableErr::backend("multimap remove_all", error))?;

        Ok(MultimapValues::new(values))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::redbdber;

    const TABLE_IDENTITY: TableIdentity = TableIdentity::new("adapter_contract", 1);

    #[redbdber(newtype)]
    struct OriginalName(u64);

    #[redbdber(newtype)]
    struct MovedOrRenamed(u64);

    struct InvalidSchema;

    impl Storable for InvalidSchema {
        const SCHEMA: &'static Schema = &Schema::Leaf("box(u8)");

        type Input = ();
        type Owned = ();
        type View<'a> = ();
        type Bytes<'a> = &'a [u8];

        fn cmp_view(_: &Self::View<'_>, _: &Self::View<'_>) -> core::cmp::Ordering {
            core::cmp::Ordering::Equal
        }

        fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
            Ok(&[])
        }

        fn view(_: &[u8]) -> Result<Self::View<'_>, CodecErr> {
            Ok(())
        }

        fn to_owned(_: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
            Ok(())
        }
    }

    struct WrongWidth;

    impl Storable for WrongWidth {
        const SCHEMA: &'static Schema = &Schema::Leaf("wrong_width_table_fixture");

        type Input = ();
        type Owned = ();
        type View<'a> = ();
        type Bytes<'a> = &'a [u8];

        fn cmp_view(_: &Self::View<'_>, _: &Self::View<'_>) -> core::cmp::Ordering {
            core::cmp::Ordering::Equal
        }

        fn fixed_width() -> Option<usize> {
            Some(1)
        }

        fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
            Ok(&[0, 1])
        }

        fn view(_: &[u8]) -> Result<Self::View<'_>, CodecErr> {
            Ok(())
        }

        fn to_owned(_: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
            Ok(())
        }
    }

    fn database() -> ::redb::Database {
        ::redb::Database::builder()
            .create_with_backend(::redb::backends::InMemoryBackend::new())
            .expect("in-memory database creation must succeed")
    }

    #[test]
    fn invalid_manual_schema_fails_before_table_creation() {
        let database = database();
        let transaction = database.begin_write().unwrap();
        let definition = TableDefinition::<InvalidSchema, ()>::new(TABLE_IDENTITY);

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            definition.open(&transaction)
        }));

        assert!(result.is_err());
    }

    #[test]
    fn wrong_fixed_width_fails_before_redb_receives_the_key() {
        let database = database();
        let transaction = database.begin_write().unwrap();
        let definition = TableDefinition::<WrongWidth, ()>::new(TABLE_IDENTITY);
        let mut table = definition.open(&transaction).unwrap();

        let error = match table.insert(&(), &()) {
            Err(TableErr::Codec(error)) => error,
            Err(error) => panic!("wrong-width key returned the wrong failure: {error}"),
            Ok(_) => panic!("wrong-width key unexpectedly reached redb"),
        };

        assert_eq!(error.phase, CodecPhase::Bytes);
        assert!(table.is_empty().unwrap());
    }

    #[test]
    fn moving_or_renaming_a_newtype_causes_table_open_mismatch() {
        let database = database();
        let transaction = database.begin_write().unwrap();
        let original = TableDefinition::<OriginalName, ()>::new(TABLE_IDENTITY);

        {
            let _table = original.open(&transaction).unwrap();
        }
        transaction.commit().unwrap();

        let transaction = database.begin_write().unwrap();
        let moved = TableDefinition::<MovedOrRenamed, ()>::new(TABLE_IDENTITY);
        let Err(error) = moved.open(&transaction) else {
            panic!("renamed newtype unexpectedly opened the existing table");
        };

        assert!(matches!(error, TableErr::SchemaMismatch { .. }));
    }
}
