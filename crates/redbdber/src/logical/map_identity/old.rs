//! RedbDber - Map Identity
//! =======================
//!
//! Defines the public identity types used by record maps and managed indexes.
//! Their physical-name encoding, parsing, and validation live in the private
//! implementation module.

use core::{cmp::Ordering, num::NonZeroU64};

/// One managed-index declaration embedded in an ordinary record identity.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ManagedIndexSpec<'a> {
    field: &'a str,
    kind: ParseKind,
}

impl<'a> ManagedIndexSpec<'a> {
    pub const fn single(field: &'a str) -> Self {
        Self {
            field,
            kind: ParseKind::Single,
        }
    }

    pub const fn multimap(field: &'a str) -> Self {
        Self {
            field,
            kind: ParseKind::Multimap,
        }
    }

    pub const fn field(self) -> &'a str {
        self.field
    }

    pub const fn kind(self) -> ParseKind {
        self.kind
    }
}

/// Exact storage for a const-encoded ordinary record name.
#[doc(hidden)]
pub struct EncodedRecordMapName<const N: usize>(EncodedRecordName<N>);

/// Exact storage for a const-encoded multimap record name.
#[doc(hidden)]
pub struct EncodedMultimapRecordMapName<const N: usize>(EncodedRecordName<N>);

/// Exact storage for a const-encoded ordinary managed-index name.
#[doc(hidden)]
pub struct EncodedIndexMapName<const N: usize>(EncodedIndexName<N>);

/// Exact storage for a const-encoded managed multimap-index name.
#[doc(hidden)]
pub struct EncodedMultimapIndexMapName<const N: usize>(EncodedIndexName<N>);

/// A typed identity for an ordinary record map.
#[derive(Clone, Copy)]
pub struct RecordMapIdentity<'a>(RecordIdentity<'a>);

impl RecordMapIdentity<'_> {
    pub const fn physical_name_len(
        name: &str,
        version: NonZeroU64,
        indexes: &[ManagedIndexSpec<'_>],
    ) -> usize {
        record_physical_name_len(name, version, ParseKind::Single, indexes)
    }

    #[doc(hidden)]
    pub const fn encode_name<const N: usize>(
        name: &str,
        version: NonZeroU64,
        indexes: &[ManagedIndexSpec<'_>],
    ) -> EncodedRecordMapName<N> {
        EncodedRecordMapName(EncodedRecordName::<N>::new(
            name,
            version,
            ParseKind::Single,
            indexes,
        ))
    }
}

impl<'a> RecordMapIdentity<'a> {
    #[doc(hidden)]
    pub const fn from_encoded<const N: usize>(encoded: &'a EncodedRecordMapName<N>) -> Self {
        Self(RecordIdentity::from_encoded(&encoded.0))
    }

    pub const fn name(self) -> &'a str {
        self.0.name()
    }

    pub const fn version(self) -> NonZeroU64 {
        self.0.record_key().version
    }

    pub const fn kind(self) -> ParseKind {
        ParseKind::Single
    }

    pub const fn physical_name(self) -> &'a str {
        self.0.physical_name()
    }

    pub const fn record_key(self) -> RecordMapKey<'a> {
        self.0.record_key()
    }

    pub fn managed_indexes(self) -> ManagedIndexes<'a> {
        self.0.managed_indexes()
    }

    pub const fn index_count(self) -> usize {
        self.0.index_count()
    }

    pub fn manages<'b, I: Into<PhysicalMapIdentity<'b>>>(self, index: I) -> bool {
        let index = index.into();
        match index {
            PhysicalMapIdentity::Index(index) => self
                .managed_indexes()
                .any(|expected| expected.matches(index)),
            PhysicalMapIdentity::MultimapIndex(index) => self
                .managed_indexes()
                .any(|expected| expected.matches(index)),
            PhysicalMapIdentity::Record(_) | PhysicalMapIdentity::MultimapRecord(_) => false,
        }
    }
}

/// A typed identity for a standalone multimap record map.
#[derive(Clone, Copy)]
pub struct MultimapRecordMapIdentity<'a>(RecordIdentity<'a>);

impl MultimapRecordMapIdentity<'_> {
    pub const fn physical_name_len(name: &str, version: NonZeroU64) -> usize {
        record_physical_name_len(name, version, ParseKind::Multimap, &[])
    }

    #[doc(hidden)]
    pub const fn encode_name<const N: usize>(
        name: &str,
        version: NonZeroU64,
    ) -> EncodedMultimapRecordMapName<N> {
        EncodedMultimapRecordMapName(EncodedRecordName::<N>::new(
            name,
            version,
            ParseKind::Multimap,
            &[],
        ))
    }
}

impl<'a> MultimapRecordMapIdentity<'a> {
    #[doc(hidden)]
    pub const fn from_encoded<const N: usize>(
        encoded: &'a EncodedMultimapRecordMapName<N>,
    ) -> Self {
        Self(RecordIdentity::from_encoded(&encoded.0))
    }

    pub const fn name(self) -> &'a str {
        self.0.name()
    }

    pub const fn version(self) -> NonZeroU64 {
        self.0.record_key().version
    }

    pub const fn kind(self) -> ParseKind {
        ParseKind::Multimap
    }

    pub const fn physical_name(self) -> &'a str {
        self.0.physical_name()
    }

    pub const fn index_count(self) -> usize {
        0
    }
}

/// A typed identity for an ordinary managed index map.
#[derive(Clone, Copy)]
pub struct IndexMapIdentity<'a>(ManagedIndexMapIdentity<'a>);

impl IndexMapIdentity<'_> {
    pub const fn physical_name_len(record: RecordMapIdentity<'_>, field: &str) -> usize {
        index_physical_name_len(record, field, ParseKind::Single)
    }

    #[doc(hidden)]
    pub const fn encode_name<const N: usize>(
        record: RecordMapIdentity<'_>,
        field: &str,
    ) -> EncodedIndexMapName<N> {
        EncodedIndexMapName(EncodedIndexName::<N>::new(record, field, ParseKind::Single))
    }
}

impl<'a> IndexMapIdentity<'a> {
    #[doc(hidden)]
    pub const fn from_encoded<const N: usize>(encoded: &'a EncodedIndexMapName<N>) -> Self {
        Self(ManagedIndexMapIdentity::from_encoded(&encoded.0))
    }

    pub const fn name(self) -> &'a str {
        self.0.name()
    }

    pub const fn version(self) -> NonZeroU64 {
        self.0.record_key().version
    }

    pub const fn field(self) -> &'a str {
        self.0.field()
    }

    pub const fn kind(self) -> ParseKind {
        ParseKind::Single
    }

    pub const fn physical_name(self) -> &'a str {
        self.0.physical_name()
    }

    pub const fn record_key(self) -> RecordMapKey<'a> {
        self.0.record_key()
    }

    pub fn belongs_to(self, record: RecordMapIdentity<'_>) -> bool {
        record.manages(self)
    }
}

/// A typed identity for a managed multimap index map.
#[derive(Clone, Copy)]
pub struct MultimapIndexMapIdentity<'a>(ManagedIndexMapIdentity<'a>);

impl MultimapIndexMapIdentity<'_> {
    pub const fn physical_name_len(record: RecordMapIdentity<'_>, field: &str) -> usize {
        index_physical_name_len(record, field, ParseKind::Multimap)
    }

    #[doc(hidden)]
    pub const fn encode_name<const N: usize>(
        record: RecordMapIdentity<'_>,
        field: &str,
    ) -> EncodedMultimapIndexMapName<N> {
        EncodedMultimapIndexMapName(EncodedIndexName::<N>::new(
            record,
            field,
            ParseKind::Multimap,
        ))
    }
}

impl<'a> MultimapIndexMapIdentity<'a> {
    #[doc(hidden)]
    pub const fn from_encoded<const N: usize>(encoded: &'a EncodedMultimapIndexMapName<N>) -> Self {
        Self(ManagedIndexMapIdentity::from_encoded(&encoded.0))
    }

    pub const fn name(self) -> &'a str {
        self.0.name()
    }

    pub const fn version(self) -> NonZeroU64 {
        self.0.record_key().version
    }

    pub const fn field(self) -> &'a str {
        self.0.field()
    }

    pub const fn kind(self) -> ParseKind {
        ParseKind::Multimap
    }

    pub const fn physical_name(self) -> &'a str {
        self.0.physical_name()
    }

    pub const fn record_key(self) -> RecordMapKey<'a> {
        self.0.record_key()
    }

    pub fn belongs_to(self, record: RecordMapIdentity<'_>) -> bool {
        record.manages(self)
    }
}

macro_rules! impl_identity_traits {
    ($identity:ident) => {
        impl core::fmt::Debug for $identity<'_> {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter
                    .debug_tuple(stringify!($identity))
                    .field(&self.physical_name())
                    .finish()
            }
        }

        impl core::fmt::Display for $identity<'_> {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str(self.physical_name())
            }
        }

        impl PartialEq for $identity<'_> {
            fn eq(&self, other: &Self) -> bool {
                self.physical_name() == other.physical_name()
            }
        }

        impl Eq for $identity<'_> {}

        impl core::hash::Hash for $identity<'_> {
            fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
                core::hash::Hash::hash(self.physical_name(), state);
            }
        }

        impl PartialOrd for $identity<'_> {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        impl Ord for $identity<'_> {
            fn cmp(&self, other: &Self) -> Ordering {
                self.physical_name().cmp(other.physical_name())
            }
        }
    };
}

impl_identity_traits!(RecordMapIdentity);
impl_identity_traits!(MultimapRecordMapIdentity);
impl_identity_traits!(IndexMapIdentity);
impl_identity_traits!(MultimapIndexMapIdentity);

/// The logical record name and version shared by a record and its indexes.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RecordMapKey<'a> {
    name: &'a str,
    version: NonZeroU64,
}

impl<'a> RecordMapKey<'a> {
    pub const fn name(self) -> &'a str {
        self.name
    }

    pub const fn version(self) -> NonZeroU64 {
        self.version
    }
}

/// One index declared by an ordinary record identity.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ManagedIndexDescriptor<'a> {
    record_key: RecordMapKey<'a>,
    field: &'a str,
    kind: ParseKind,
}

impl<'a> ManagedIndexDescriptor<'a> {
    pub const fn record_key(self) -> RecordMapKey<'a> {
        self.record_key
    }

    pub const fn field(self) -> &'a str {
        self.field
    }

    pub const fn kind(self) -> ParseKind {
        self.kind
    }

    pub fn matches<'b>(self, index: impl Into<PhysicalMapIdentity<'b>>) -> bool {
        let index = index.into();
        match index {
            PhysicalMapIdentity::Index(index) => {
                self.record_key == index.record_key()
                    && self.field == index.field()
                    && self.kind == index.kind()
            }
            PhysicalMapIdentity::MultimapIndex(index) => {
                self.record_key == index.record_key()
                    && self.field == index.field()
                    && self.kind == index.kind()
            }
            PhysicalMapIdentity::Record(_) | PhysicalMapIdentity::MultimapRecord(_) => false,
        }
    }
}

/// Iterates over the typed index manifest stored in a record identity.
#[derive(Clone, Debug)]
pub struct ManagedIndexes<'a> {
    record_key: RecordMapKey<'a>,
    remaining: &'a str,
    remaining_count: usize,
}

/// Any typed physical map identity parsed from an on-disk table name.
#[derive(Clone, Copy, Debug)]
pub enum PhysicalMapIdentity<'a> {
    Record(RecordMapIdentity<'a>),
    MultimapRecord(MultimapRecordMapIdentity<'a>),
    Index(IndexMapIdentity<'a>),
    MultimapIndex(MultimapIndexMapIdentity<'a>),
}

impl<'a> PhysicalMapIdentity<'a> {
    pub fn parse(
        physical_name: &'a str,
        actual_kind: ParseKind,
    ) -> Result<Self, PhysicalNameParseErr> {
        if physical_name.is_empty() {
            return Err(PhysicalNameParseErr::PhysicalTableNameEmpty);
        }
        if let Some((byte_index, byte)) = physical_name
            .bytes()
            .enumerate()
            .find(|(_, byte)| !byte.is_ascii())
        {
            return Err(PhysicalNameParseErr::PhysicalTableNameNonAscii {
                physical_name: physical_name.to_owned(),
                byte_index,
                byte,
            });
        }

        let Some(version_separator) = physical_name.find(VERSION_SEPARATOR) else {
            return Err(PhysicalNameParseErr::VersionSeparatorMissing {
                physical_name: physical_name.to_owned(),
            });
        };
        let record_name = &physical_name[..version_separator];

        let version_start = version_separator + VERSION_SEPARATOR.len();
        let Some(role_separator) = physical_name[version_start..].find(COMPONENT_SEPARATOR) else {
            return Err(parse_err("physical map name is missing its map role"));
        };
        let version_end = version_start + role_separator;
        let version = parse_version(&physical_name[version_start..version_end], version_start)?;
        let role_start = version_end + COMPONENT_SEPARATOR.len();
        let role = &physical_name[role_start..];

        if let Some(record) = role.strip_prefix("record:") {
            return parse_record_identity(
                physical_name,
                record_name,
                version,
                role_start + "record:".len(),
                record,
                actual_kind,
            );
        }
        if let Some(index) = role.strip_prefix("index:") {
            return parse_index_identity(
                physical_name,
                record_name,
                version,
                role_start + "index:".len(),
                index,
                actual_kind,
            );
        }

        if role.is_empty() {
            Err(parse_err("physical map name is missing its map role"))
        } else {
            Err(parse_err(format!(
                "physical map name contains an unsupported map role at byte index {role_start}"
            )))
        }
    }

    pub const fn physical_name(self) -> &'a str {
        match self {
            Self::Record(identity) => identity.physical_name(),
            Self::MultimapRecord(identity) => identity.physical_name(),
            Self::Index(identity) => identity.physical_name(),
            Self::MultimapIndex(identity) => identity.physical_name(),
        }
    }

    pub const fn kind(self) -> ParseKind {
        match self {
            Self::Record(_) | Self::Index(_) => ParseKind::Single,
            Self::MultimapRecord(_) | Self::MultimapIndex(_) => ParseKind::Multimap,
        }
    }
}

impl<'a> From<RecordMapIdentity<'a>> for PhysicalMapIdentity<'a> {
    fn from(identity: RecordMapIdentity<'a>) -> Self {
        Self::Record(identity)
    }
}

impl<'a> From<MultimapRecordMapIdentity<'a>> for PhysicalMapIdentity<'a> {
    fn from(identity: MultimapRecordMapIdentity<'a>) -> Self {
        Self::MultimapRecord(identity)
    }
}

impl<'a> From<IndexMapIdentity<'a>> for PhysicalMapIdentity<'a> {
    fn from(identity: IndexMapIdentity<'a>) -> Self {
        Self::Index(identity)
    }
}

impl<'a> From<MultimapIndexMapIdentity<'a>> for PhysicalMapIdentity<'a> {
    fn from(identity: MultimapIndexMapIdentity<'a>) -> Self {
        Self::MultimapIndex(identity)
    }
}

impl core::fmt::Display for PhysicalMapIdentity<'_> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.physical_name())
    }
}

impl PartialEq for PhysicalMapIdentity<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.physical_name() == other.physical_name()
    }
}

impl Eq for PhysicalMapIdentity<'_> {}

impl core::hash::Hash for PhysicalMapIdentity<'_> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        core::hash::Hash::hash(self.physical_name(), state);
    }
}

impl PartialOrd for PhysicalMapIdentity<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PhysicalMapIdentity<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.physical_name().cmp(other.physical_name())
    }
}

const RECORD_NAMESPACE: &str = ":record:";
const INDEX_MANIFEST_PREFIX: &str = ":indexes:[";
const INDEX_MANIFEST_SUFFIX: &str = "]";
const INDEX_NAMESPACE: &str = ":index:";

const MANIFEST_ENTRY_SEPARATOR: &str = ",";

const MAX_INDEX_FIELD_NAME_LEN: usize = 128;

const fn write_bytes<const N: usize>(target: &mut [u8; N], start: usize, source: &[u8]) -> usize {
    let mut source_index = 0;
    while source_index < source.len() {
        target[start + source_index] = source[source_index];
        source_index += 1;
    }
    start + source.len()
}

pub(super) struct EncodedRecordName<const N: usize> {
    bytes: [u8; N],
    record_name_end: usize,
    version: NonZeroU64,
    version_end: usize,
    manifest_start: usize,
    manifest_end: usize,
    index_count: usize,
}

impl<const N: usize> EncodedRecordName<N> {
    pub(super) const fn new(
        name: &str,
        version: NonZeroU64,
        kind: ParseKind,
        indexes: &[ManagedIndexSpec<'_>],
    ) -> Self {
        let physical_name_len = record_physical_name_len(name, version, kind, indexes);
        assert!(
            N == physical_name_len,
            "record map identity buffer length must equal its encoded physical-name length",
        );
        let mut bytes = [0; N];
        let mut write_index = 0;
        write_index = write_bytes(&mut bytes, write_index, name.as_bytes());
        let record_name_end = write_index;
        write_index = write_bytes(&mut bytes, write_index, VERSION_SEPARATOR.as_bytes());

        let version_start = write_index;
        write_index += decimal_digit_count(version.get());
        write_decimal(&mut bytes, version_start, write_index, version.get());
        let version_end = write_index;

        write_index = write_bytes(&mut bytes, write_index, RECORD_NAMESPACE.as_bytes());
        write_index = write_bytes(&mut bytes, write_index, kind.encode().as_bytes());
        write_index = write_bytes(&mut bytes, write_index, INDEX_MANIFEST_PREFIX.as_bytes());
        let manifest_start = write_index;

        let mut index = 0;
        while index < indexes.len() {
            if index != 0 {
                write_index =
                    write_bytes(&mut bytes, write_index, MANIFEST_ENTRY_SEPARATOR.as_bytes());
            }
            write_index = write_bytes(&mut bytes, write_index, indexes[index].field.as_bytes());
            write_index = write_bytes(&mut bytes, write_index, COMPONENT_SEPARATOR.as_bytes());
            write_index = write_bytes(
                &mut bytes,
                write_index,
                indexes[index].kind.encode().as_bytes(),
            );
            index += 1;
        }

        let manifest_end = write_index;
        write_index = write_bytes(&mut bytes, write_index, INDEX_MANIFEST_SUFFIX.as_bytes());
        debug_assert!(write_index == N);
        debug_assert!(record_name_end < version_end);
        debug_assert!(manifest_start <= manifest_end);

        Self {
            bytes,
            record_name_end,
            version,
            version_end,
            manifest_start,
            manifest_end,
            index_count: indexes.len(),
        }
    }
}

pub(super) struct EncodedIndexName<const N: usize> {
    bytes: [u8; N],
    record_name_end: usize,
    version: NonZeroU64,
    field_start: usize,
    field_end: usize,
}

impl<const N: usize> EncodedIndexName<N> {
    pub(super) const fn new(record: RecordMapIdentity<'_>, field: &str, kind: ParseKind) -> Self {
        let physical_name_len = index_physical_name_len(record, field, kind);
        assert!(
            N == physical_name_len,
            "index identity buffer length must equal its encoded physical-name length",
        );

        let mut bytes = [0; N];
        let record_bytes = record.0.physical_name().as_bytes();
        let mut write_index = 0;
        while write_index < record.0.version_prefix_len() {
            bytes[write_index] = record_bytes[write_index];
            write_index += 1;
        }
        write_index = write_bytes(&mut bytes, write_index, INDEX_NAMESPACE.as_bytes());
        let field_start = write_index;
        write_index = write_bytes(&mut bytes, write_index, field.as_bytes());
        let field_end = write_index;
        write_index = write_bytes(&mut bytes, write_index, COMPONENT_SEPARATOR.as_bytes());
        write_index = write_bytes(&mut bytes, write_index, kind.encode().as_bytes());
        debug_assert!(write_index == N);
        debug_assert!(record.0.version_prefix_len() < record.0.physical_name().len());
        debug_assert!(field_start < field_end);

        Self {
            bytes,
            record_name_end: record.0.record_key().name.len(),
            version: record.0.record_key().version,
            field_start,
            field_end,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct RecordIdentity<'a> {
    physical_name: &'a str,
    record_key: RecordMapKey<'a>,
    manifest: &'a str,
    index_count: usize,
}

impl<'a> RecordIdentity<'a> {
    pub(super) const fn from_encoded<const N: usize>(encoded: &'a EncodedRecordName<N>) -> Self {
        let physical_name = match core::str::from_utf8(&encoded.bytes) {
            Ok(physical_name) => physical_name,
            Err(_) => core::panic!("encoded record identity contains only validated ASCII"),
        };
        debug_assert!(encoded.record_name_end < encoded.version_end);
        debug_assert!(encoded.manifest_start <= encoded.manifest_end);
        debug_assert!(encoded.manifest_end < N);
        let (name, _) = physical_name.split_at(encoded.record_name_end);
        let (_, manifest_and_suffix) = physical_name.split_at(encoded.manifest_start);
        let (manifest, _) =
            manifest_and_suffix.split_at(encoded.manifest_end - encoded.manifest_start);
        Self {
            physical_name,
            record_key: RecordMapKey {
                name,
                version: encoded.version,
            },
            manifest,
            index_count: encoded.index_count,
        }
    }

    pub(super) const fn name(self) -> &'a str {
        self.record_key.name
    }

    pub(super) const fn record_key(self) -> RecordMapKey<'a> {
        self.record_key
    }

    pub(super) const fn physical_name(self) -> &'a str {
        self.physical_name
    }

    pub(super) const fn index_count(self) -> usize {
        self.index_count
    }

    pub(super) const fn version_prefix_len(self) -> usize {
        self.record_key.name.len()
            + VERSION_SEPARATOR.len()
            + decimal_digit_count(self.record_key.version.get())
    }

    pub(super) fn managed_indexes(self) -> ManagedIndexes<'a> {
        ManagedIndexes {
            record_key: self.record_key(),
            remaining: self.manifest,
            remaining_count: self.index_count,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ManagedIndexMapIdentity<'a> {
    physical_name: &'a str,
    record_key: RecordMapKey<'a>,
    field: &'a str,
}

impl<'a> ManagedIndexMapIdentity<'a> {
    pub(super) const fn from_encoded<const N: usize>(encoded: &'a EncodedIndexName<N>) -> Self {
        let physical_name = match core::str::from_utf8(&encoded.bytes) {
            Ok(physical_name) => physical_name,
            Err(_) => core::panic!("encoded index identity contains only validated ASCII"),
        };
        debug_assert!(encoded.record_name_end < encoded.field_start);
        debug_assert!(encoded.field_start < encoded.field_end);
        debug_assert!(encoded.field_end < N);
        let (name, _) = physical_name.split_at(encoded.record_name_end);
        let (_, field_and_suffix) = physical_name.split_at(encoded.field_start);
        let (field, _) = field_and_suffix.split_at(encoded.field_end - encoded.field_start);
        Self {
            physical_name,
            record_key: RecordMapKey {
                name,
                version: encoded.version,
            },
            field,
        }
    }

    pub(super) const fn name(self) -> &'a str {
        self.record_key.name
    }

    pub(super) const fn field(self) -> &'a str {
        self.field
    }

    pub(super) const fn physical_name(self) -> &'a str {
        self.physical_name
    }

    pub(super) const fn record_key(self) -> RecordMapKey<'a> {
        self.record_key
    }
}

fn parse_record_identity<'a>(
    physical_name: &'a str,
    record_name: &'a str,
    version: NonZeroU64,
    kind_start: usize,
    record: &'a str,
    actual_kind: ParseKind,
) -> Result<PhysicalMapIdentity<'a>, PhysicalNameParseErr> {
    let Some(kind_end) = record.find(COMPONENT_SEPARATOR) else {
        return Err(parse_err(
            "record identity is missing its ':indexes:[...]' manifest",
        ));
    };
    let kind = ParseKind::try_decode(&record[..kind_end]).map_err(|_| {
        parse_err(format!(
            "record identity contains an unsupported map kind at byte index {kind_start}"
        ))
    })?;
    if kind != actual_kind {
        return Err(parse_err(format!(
            "encoded map kind '{kind}' does not match actual redb map kind '{actual_kind}'"
        )));
    }

    let manifest_prefix_start = kind_start + kind_end;
    let after_kind = &record[kind_end..];
    let Some(manifest) = after_kind.strip_prefix(INDEX_MANIFEST_PREFIX) else {
        return Err(parse_err(
            "record identity is missing its ':indexes:[...]' manifest",
        ));
    };
    let Some(manifest) = manifest.strip_suffix(INDEX_MANIFEST_SUFFIX) else {
        return Err(parse_err("record identity has an unclosed index manifest"));
    };
    let manifest_start = manifest_prefix_start + INDEX_MANIFEST_PREFIX.len();
    let index_count = validate_parsed_manifest(manifest, manifest_start, kind)?;

    let identity = RecordIdentity {
        physical_name,
        record_key: RecordMapKey {
            name: record_name,
            version,
        },
        manifest,
        index_count,
    };
    debug_assert_eq!(identity.managed_indexes().count(), index_count);
    debug_assert_eq!(identity.manifest, manifest);
    Ok(match kind {
        ParseKind::Single => PhysicalMapIdentity::Record(RecordMapIdentity(identity)),
        ParseKind::Multimap => {
            PhysicalMapIdentity::MultimapRecord(MultimapRecordMapIdentity(identity))
        }
    })
}

fn parse_index_identity<'a>(
    physical_name: &'a str,
    record_name: &'a str,
    version: NonZeroU64,
    field_start: usize,
    index: &'a str,
    actual_kind: ParseKind,
) -> Result<PhysicalMapIdentity<'a>, PhysicalNameParseErr> {
    let Some(field_end) = index.find(COMPONENT_SEPARATOR) else {
        return Err(parse_err("index identity is missing its map kind"));
    };
    let field = &index[..field_end];
    validate_parsed_index_field(field, field_start)?;

    let kind_start = field_start + field_end + COMPONENT_SEPARATOR.len();
    let kind =
        ParseKind::try_decode(&index[field_end + COMPONENT_SEPARATOR.len()..]).map_err(|_| {
            parse_err(format!(
                "index identity contains an unsupported map kind at byte index {kind_start}"
            ))
        })?;
    if kind != actual_kind {
        return Err(parse_err(format!(
            "encoded map kind '{kind}' does not match actual redb map kind '{actual_kind}'"
        )));
    }

    let identity = ManagedIndexMapIdentity {
        physical_name,
        record_key: RecordMapKey {
            name: record_name,
            version,
        },
        field,
    };
    debug_assert_eq!(identity.field(), field);
    Ok(match kind {
        ParseKind::Single => PhysicalMapIdentity::Index(IndexMapIdentity(identity)),
        ParseKind::Multimap => {
            PhysicalMapIdentity::MultimapIndex(MultimapIndexMapIdentity(identity))
        }
    })
}

pub(super) const fn record_physical_name_len(
    name: &str,
    version: NonZeroU64,
    kind: ParseKind,
    indexes: &[ManagedIndexSpec<'_>],
) -> usize {
    assert_valid_record_name(name);
    assert_valid_index_manifest(kind, indexes);

    let mut length = name.len()
        + VERSION_SEPARATOR.len()
        + decimal_digit_count(version.get())
        + RECORD_NAMESPACE.len()
        + kind.encode().len()
        + INDEX_MANIFEST_PREFIX.len()
        + INDEX_MANIFEST_SUFFIX.len();

    let mut index = 0;
    while index < indexes.len() {
        if index != 0 {
            length += MANIFEST_ENTRY_SEPARATOR.len();
        }
        length += indexes[index].field.len()
            + COMPONENT_SEPARATOR.len()
            + indexes[index].kind.encode().len();
        index += 1;
    }
    length
}

pub(super) const fn index_physical_name_len(
    record: RecordMapIdentity<'_>,
    field: &str,
    kind: ParseKind,
) -> usize {
    assert_valid_index_field(field);
    if !record_contains_index(record.0, field, kind) {
        panic!("index is not declared by the record map identity");
    }

    record.0.version_prefix_len()
        + INDEX_NAMESPACE.len()
        + field.len()
        + COMPONENT_SEPARATOR.len()
        + kind.encode().len()
}

#[track_caller]
const fn assert_valid_record_name(name: &str) {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        panic!("record map name must not be empty");
    }
    if bytes.len() > MAX_RECORD_NAME_LEN {
        panic!("record map name exceeds RedbDber's maximum length");
    }

    let first = bytes[0];
    if !is_ascii_alphanumeric(first) && first != b'_' {
        panic!("record map name must begin with an ASCII letter, digit, or underscore");
    }

    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if !is_ascii_alphanumeric(byte) && byte != b'_' && byte != b'-' && byte != b'.' {
            panic!("record map name contains an invalid byte");
        }
        index += 1;
    }

    let last = bytes[bytes.len() - 1];
    if last == b'-' || last == b'.' {
        panic!("record map name must not end with '-' or '.'");
    }
}

#[track_caller]
const fn assert_valid_index_manifest(record_kind: ParseKind, indexes: &[ManagedIndexSpec<'_>]) {
    if matches!(record_kind, PhysicalMapKind::Multimap) && !indexes.is_empty() {
        panic!("multimap record maps cannot declare managed indexes");
    }

    let mut index = 0;
    while index < indexes.len() {
        assert_valid_index_field(indexes[index].field);
        if index != 0 && compare_ascii(indexes[index - 1].field, indexes[index].field) >= 0 {
            panic!("managed index fields must be strictly ordered and unique");
        }
        index += 1;
    }
}

fn validate_parsed_manifest(
    manifest: &str,
    byte_offset: usize,
    record_kind: ParseKind,
) -> Result<usize, PhysicalNameParseErr> {
    if manifest.is_empty() {
        return Ok(0);
    }
    if record_kind == ParseKind::Multimap {
        return Err(parse_err(
            "multimap record identities cannot declare managed indexes",
        ));
    }

    let mut entry_start = 0;
    let mut previous_field: Option<&str> = None;
    let mut count = 0;
    loop {
        let remaining = &manifest[entry_start..];
        let entry_len = remaining
            .find(MANIFEST_ENTRY_SEPARATOR)
            .unwrap_or(remaining.len());
        let entry = &remaining[..entry_len];
        if entry.is_empty() {
            return Err(parse_err(format!(
                "index manifest contains an empty entry at byte index {}",
                byte_offset + entry_start
            )));
        }

        let Some(kind_separator) = entry.find(COMPONENT_SEPARATOR) else {
            return Err(parse_err(format!(
                "index manifest entry is missing its map kind at byte index {}",
                byte_offset + entry_start
            )));
        };
        let field = &entry[..kind_separator];
        validate_parsed_index_field(field, byte_offset + entry_start)?;
        let kind_start = entry_start + kind_separator + COMPONENT_SEPARATOR.len();
        ParseKind::try_decode(&entry[kind_separator + COMPONENT_SEPARATOR.len()..])
            .map_err(|_| {
                parse_err(format!(
                    "index manifest entry contains an unsupported map kind at byte index {kind_start}"
                ))
            })?;

        if let Some(previous_field) = previous_field
            && previous_field >= field
        {
            return Err(parse_err(format!(
                "index manifest fields must be strictly ordered and unique at byte index {}",
                byte_offset + entry_start
            )));
        }
        previous_field = Some(field);
        count += 1;

        if entry_len == remaining.len() {
            break;
        }
        entry_start += entry_len + MANIFEST_ENTRY_SEPARATOR.len();
    }
    Ok(count)
}

impl<'a> Iterator for ManagedIndexes<'a> {
    type Item = ManagedIndexDescriptor<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining.is_empty() {
            return None;
        }

        let (entry, remaining) = match self.remaining.split_once(MANIFEST_ENTRY_SEPARATOR) {
            Some(parts) => parts,
            None => (self.remaining, ""),
        };
        self.remaining = remaining;
        debug_assert!(self.remaining_count > 0);
        self.remaining_count -= 1;

        let (field, encoded_kind) = entry
            .split_once(COMPONENT_SEPARATOR)
            .expect("validated manifest entries contain a kind separator");
        let kind = match encoded_kind {
            SINGLE_MAP_TYPE => ParseKind::Single,
            MULTIMAP_MAP_TYPE => ParseKind::Multimap,
            _ => unreachable!("validated manifest entries contain a known map kind"),
        };
        Some(ManagedIndexDescriptor {
            record_key: self.record_key,
            field,
            kind,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining_count, Some(self.remaining_count))
    }
}

impl ExactSizeIterator for ManagedIndexes<'_> {}
impl core::iter::FusedIterator for ManagedIndexes<'_> {}

const fn record_contains_index(record: RecordIdentity<'_>, field: &str, kind: ParseKind) -> bool {
    let manifest = record.manifest.as_bytes();
    let field = field.as_bytes();
    let kind = kind.encode().as_bytes();
    let mut entry_start = 0;

    while entry_start < manifest.len() {
        let mut field_end = entry_start;
        while field_end < manifest.len() && manifest[field_end] != b':' {
            field_end += 1;
        }
        let entry_field_len = field_end - entry_start;
        let mut field_matches = entry_field_len == field.len();
        let mut index = 0;
        while field_matches && index < field.len() {
            field_matches = manifest[entry_start + index] == field[index];
            index += 1;
        }

        let kind_start = field_end + COMPONENT_SEPARATOR.len();
        let mut kind_end = kind_start;
        while kind_end < manifest.len() && manifest[kind_end] != b',' {
            kind_end += 1;
        }
        let entry_kind_len = kind_end - kind_start;
        let mut kind_matches = entry_kind_len == kind.len();
        index = 0;
        while kind_matches && index < kind.len() {
            kind_matches = manifest[kind_start + index] == kind[index];
            index += 1;
        }
        if field_matches && kind_matches {
            return true;
        }
        entry_start = kind_end + MANIFEST_ENTRY_SEPARATOR.len();
    }
    false
}

const fn decimal_digit_count(value: u64) -> usize {
    let mut digits = 1;
    let mut remaining = value;
    while remaining >= 10 {
        digits += 1;
        remaining /= 10;
    }
    digits
}

const fn write_decimal<const N: usize>(target: &mut [u8; N], start: usize, end: usize, value: u64) {
    let mut remaining = value;
    let mut index = end;
    while index > start {
        index -= 1;
        target[index] = b'0' + (remaining % 10) as u8;
        remaining /= 10;
    }
    debug_assert!(remaining == 0);
}

const fn compare_ascii(left: &str, right: &str) -> i8 {
    let left = left.as_bytes();
    let right = right.as_bytes();
    let mut index = 0;
    while index < left.len() && index < right.len() {
        if left[index] < right[index] {
            return -1;
        }
        if left[index] > right[index] {
            return 1;
        }
        index += 1;
    }
    if left.len() < right.len() {
        -1
    } else if left.len() > right.len() {
        1
    } else {
        0
    }
}

const fn is_ascii_alphabetic(byte: u8) -> bool {
    (byte >= b'a' && byte <= b'z') || (byte >= b'A' && byte <= b'Z')
}

const fn is_ascii_digit(byte: u8) -> bool {
    byte >= b'0' && byte <= b'9'
}

const fn is_ascii_alphanumeric(byte: u8) -> bool {
    is_ascii_alphabetic(byte) || is_ascii_digit(byte)
}
