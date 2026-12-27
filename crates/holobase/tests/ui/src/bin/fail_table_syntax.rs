use holobase::{database, holobase, record_table};

#[holobase]
struct Record {
    id: u64,
    get: u64,
}

record_table!(u64, Record, NoIndexKind, 1, indexes(id));
record_table!(u64, Record, OneFieldTwice, 1, indexes(unique id, many id));
record_table!(u64, Record, FunctionName, 1, indexes(unique r#get));
record_table!(u64, Record, OtherKeyword, 1, index(unique id));

database! { NoTables<1> {} }
record_table!(u64, Record, Valid, 1);
database! { MissingVersion { records: Valid<1> } }
database! { ZeroVersion<0> { records: Valid<1> } }

// These conditions are true, so nothing but the macros can refuse them.
record_table!(u64, Record, ConditionalIndex, 1, indexes(#[cfg(all())] unique id));
record_table!(#[cfg_attr(all(), cfg(all()))] u64, Record, ConditionalTable, 1);
database! { ConditionalField<1> { #[cfg(all())] records: Valid<1> } }
database! { #[cfg(all())] ConditionalDatabase<1> { records: Valid<1> } }

fn main() {}
