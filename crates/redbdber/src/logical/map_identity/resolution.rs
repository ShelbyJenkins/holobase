// first we build the maps from coded database definition
// then we push an iteration of typed database tables
// then we reconcile/validate/generate errors

//
// types
//

/// Shared identifier for a record that may be shared with indexes.
/// '<{name}:{version}>'
struct RecordIdentifier<'a> {
    record_name: &'a str,
    version: NonZeroU64,
}

impl<'a> RecordIdentifier<'a> {
    fn new(id: &'a str) -> Result<Self, PhysicalTableNameParseErr> {
        let Some((record_name, version)) = id.split_once(COMPONENT_SEPARATOR) else {
            return Err(PhysicalTableNameParseErr::RoleSeparatorMissing {
                physical_name: id.to_owned(),
            });
        };

        let bytes = record_name.as_bytes();

        let Some(first) = bytes.first().copied() else {
            return Err(PhysicalTableNameParseErr::RecordNameEmpty);
        };

        if bytes.len() > MAX_RECORD_NAME_LEN {
            return Err(PhysicalTableNameParseErr::RecordNameExceedsMaxLength {
                length: bytes.len(),
            });
        }

        if !first.is_ascii_alphanumeric() && first != b'_' {
            return Err(PhysicalTableNameParseErr::RecordNameInvalidFirstByte { byte: first });
        }

        if let Some(byte) = bytes.iter().copied().find(|byte| {
            !byte.is_ascii_alphanumeric() && *byte != b'_' && *byte != b'-' && *byte != b'.'
        }) {
            return Err(PhysicalTableNameParseErr::RecordNameInvalidByte { byte });
        }

        let last = bytes[bytes.len() - 1];
        if last == b'-' || last == b'.' {
            return Err(PhysicalTableNameParseErr::RecordNameInvalidFinalByte { byte: last });
        }

        if version.is_empty()
            || version.starts_with('0')
            || !version.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(PhysicalTableNameParseErr::VersionInvalidFormat);
        }

        let version = version
            .parse::<NonZeroU64>()
            .map_err(|_| PhysicalTableNameParseErr::VersionExceedsMaxValue)?;

        Ok(Self {
            record_name,
            version,
        })
    }
}

enum Role {
    Record,
    Index,
}

impl Role {
    const RECORD: &str = "record";
    const INDEX: &str = "index";

    fn try_decode(encoded: &str) -> Result<Self, PhysicalTableNameParseErr> {
        match encoded {
            Self::RECORD => Ok(Self::Record),
            Self::INDEX => Ok(Self::Index),
            _ => Err(PhysicalTableNameParseErr::MapRoleDecoding(
                encoded.to_owned(),
            )),
        }
    }
}

struct SingleRecord {
    physical_table_name: String,
    indexes: Option<HashSet<Index>>,
}

impl SingleRecord {
    fn reconcile(&self, indexes_str: &str) {
        match (self.0, Self::index_iter(indexes_str)) {
            (None, None) => return Self { indexes: None },
            (Some(_), None) => todo!("declared indexes present in code but not on disk"),
            (None, Some(_)) => todo!("on disk record indexes present but not in code declaration"),
            (Some(existing), Some(indexes)) => {
                if self.0.len() != indexes.len() {
                    todo!("on disk record indexes count mismatch with code declaration");
                }
                for (index_str, existing) in indexes.zip(self.0.iter()) {
                    let index = Index::new(index_str);
                    if index.field != existing.field || index.kind != existing.kind {
                        todo!("on disk record index mismatch with code declaration");
                    }
                }
            }
        }
    }
}

//
// behavior
//

struct ResolutionRecords {
    records: HashMap<RecordIdentifier, Record>,
}

impl ResolutionRecords {
    fn push(&mut self, physical_table_name: &str) {
        let Some(rest) = physical_table_name.strip_prefix('<') else {
            return Err(
                PhysicalTableNameParseErr::RecordIdentifierOpenBracketMissing {
                    physical_name: physical_table_name.to_owned(),
                },
            );
        };

        let Some((id, rest)) = rest.split_once('>') else {
            return Err(
                PhysicalTableNameParseErr::RecordIdentifierCloseBracketMissing {
                    physical_name: physical_table_name.to_owned(),
                },
            );
        };

        let record_id = RecordIdentifier::new(id)?;
        let Some((role, rest)) = rest.split_once(':') else {
            return Err(PhysicalTableNameParseErr::RolePayloadMissing {
                physical_name: physical_table_name.to_owned(),
            });
        };
        let role = Role::try_decode(role)?;
        let Some((kind, rest)) = rest.split_once(':') else {
            return Err(PhysicalTableNameParseErr::RolePayloadMissing {
                physical_name: physical_table_name.to_owned(),
            });
        };
        let (kind, rest) = match rest.split_once(':') {
            Some((kind, rest)) => (kind, Some(rest)),
            None => (rest, None),
        };
    }
}

enum ResolutionRecord {
    Single(SingleRecord),
    Multi(MultimapRecord),
}

impl ResolutionRecord {
    fn try_decode(physical_table_name: &str, role: Role, kind: Kind, rest: &str) {
        match kind {
            Kind::Single => {
                todo!()
            }
            Kind::Multi => {
                todo!()
            }
        }
    }

    fn try_insert(&mut self, physical_table_name: &str, role: Role, kind: Kind, rest: &str) {
        let Some((kind, payload)) = rest.split_once(':') else {
            return Err(PhysicalTableNameParseErr::RolePayloadMissing {
                physical_name: physical_table_name.to_owned(),
            });
        };
        match Kind::try_decode(kind) {
            Kind::Single => match self {
                Self::Single(existing) => {}
                Self::Multi(existing) => {
                    todo!("err")
                }
            },
            Kind::Mult => match self {
                Self::Single(existing) => {}
                Self::Multi(existing) => {
                    todo!("err")
                }
            },
        }
    }
}

enum StateContext {
    Declaration,
    Physical,
}

enum State {
    Declared(Declared),
    Exists(Exists),
    DeclaredAndExists(DeclaredAndExists),
}

struct Declared {
    count: NonZeroU64,
}

struct Exists {
    count: NonZeroU64,
}

struct DeclaredAndExists {
    declared_count: NonZeroU64,
    exists_count: NonZeroU64,
}
