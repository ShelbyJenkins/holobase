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

mod range;

pub use range::{MultimapRange, MultimapValues, TableRange};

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

    /// Derives an independently versioned index identity from this map identity.
    ///
    /// Generated managed-index declarations use this during const evaluation.
    /// The physical form is
    /// `{map}:v{map_version}:index:{field}:{index_type}:v{index_version}`.
    /// Direct application use is unsupported.
    #[doc(hidden)]
    #[track_caller]
    pub const fn __derive_index(&self, field: &str, index_type: &str, version: u64) -> Self {
        const INDEX_NAMESPACE: &[u8] = b":index:";

        let field = field.as_bytes();
        if field.is_empty() {
            ::const_panic::concat_panic!("\nindex field name must not be empty");
        }

        let index_type = index_type.as_bytes();
        if index_type.is_empty() {
            ::const_panic::concat_panic!("\nindex type name must not be empty");
        }

        let Some(version) = core::num::NonZeroU64::new(version) else {
            ::const_panic::concat_panic!(
                "\nindex table version must be greater than zero",
                "\nversion: ",
                version,
            );
        };

        let mut index = 0;
        while index < field.len() {
            if !field[index].is_ascii() || field[index] == b':' {
                ::const_panic::concat_panic!(
                    "\nindex field names must be ASCII and must not contain ':'",
                    "\nfield: ",
                    field,
                    "\nbyte index: ",
                    index,
                );
            }
            index += 1;
        }

        index = 0;
        while index < index_type.len() {
            if !index_type[index].is_ascii() || index_type[index] == b':' {
                ::const_panic::concat_panic!(
                    "\nindex type names must be ASCII and must not contain ':'",
                    "\nindex type: ",
                    index_type,
                    "\nbyte index: ",
                    index,
                );
            }
            index += 1;
        }

        let mut digit_count = 1;
        let mut remaining = version.get();
        while remaining >= 10 {
            digit_count += 1;
            remaining /= 10;
        }

        let map_name_len = self.physical_name_len as usize;
        let name_len = map_name_len + INDEX_NAMESPACE.len() + field.len() + 1 + index_type.len();
        let physical_name_len = name_len + 2 + digit_count;

        if physical_name_len > Self::MAX_PHYSICAL_NAME_LEN {
            ::const_panic::concat_panic!(
                "\nderived index table name exceeds RedbDber's maximum length",
                "\nlength: ",
                physical_name_len,
                "\nmaximum length: ",
                Self::MAX_PHYSICAL_NAME_LEN,
            );
        }

        let mut physical_name = [0; Self::MAX_PHYSICAL_NAME_LEN];
        let mut write_index = 0;

        while write_index < map_name_len {
            physical_name[write_index] = self.physical_name[write_index];
            write_index += 1;
        }

        index = 0;
        while index < INDEX_NAMESPACE.len() {
            physical_name[write_index] = INDEX_NAMESPACE[index];
            write_index += 1;
            index += 1;
        }

        index = 0;
        while index < field.len() {
            physical_name[write_index] = field[index];
            write_index += 1;
            index += 1;
        }

        physical_name[write_index] = b':';
        write_index += 1;

        index = 0;
        while index < index_type.len() {
            physical_name[write_index] = index_type[index];
            write_index += 1;
            index += 1;
        }

        debug_assert!(write_index == name_len);
        physical_name[write_index] = b':';
        physical_name[write_index + 1] = b'v';

        remaining = version.get();
        let mut digit_index = physical_name_len;
        while remaining != 0 {
            digit_index -= 1;
            physical_name[digit_index] = b'0' + (remaining % 10) as u8;
            remaining /= 10;
        }

        debug_assert!(digit_index == name_len + 2);
        debug_assert!(name_len <= u8::MAX as usize);
        debug_assert!(physical_name_len <= u8::MAX as usize);

        Self {
            physical_name,
            name_len: name_len as u8,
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
