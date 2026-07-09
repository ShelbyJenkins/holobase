// to be deleted - exists to observe how implementations should work.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, ::rkyv::Archive, ::rkyv::Serialize, ::rkyv::Deserialize)]
struct CustomerRecord {
    person: Person,
    id: u64,
    jobs: Vec<ScheduledJob>,
}

unsafe impl RkyvAdmitted for CustomerRecord {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Fields(&[
        StorageField {
            name: "person",
            schema: <Person as RkyvAdmitted>::SCHEMA,
        },
        StorageField {
            name: "id",
            schema: <u64 as RkyvAdmitted>::SCHEMA,
        },
        StorageField {
            name: "jobs",
            schema: <Vec<ScheduledJob> as RkyvAdmitted>::SCHEMA,
        },
    ]);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<Person>();
        assert_admitted::<u64>();
        assert_admitted::<Vec<ScheduledJob>>();
    };
}

impl Storable for CustomerRecord {
    const STORAGE_SCHEMA: &'static StorageSchema = <Self as RkyvAdmitted>::SCHEMA;
    type Input = Self;
    type Owned = Self;
    type View<'a> = &'a ::rkyv::Archived<Self>;
    type Bytes<'a> = &'a [u8];

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        todo!()
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        todo!()
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        todo!()
    }
}

impl Orderable for CustomerRecord {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Fields(&[
        OrderField {
            name: "person",
            schema: <Person as Orderable>::ORDER_SCHEMA,
        },
        OrderField {
            name: "id",
            schema: <u64 as Orderable>::ORDER_SCHEMA,
        },
        OrderField {
            name: "jobs",
            schema: <Vec<ScheduledJob> as Orderable>::ORDER_SCHEMA,
        },
    ]);
}

impl ArchivedFieldOrd for CustomerRecord {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        <Person as ArchivedFieldOrd>::cmp_archived_field(&a.person, &b.person)
            .then_with(|| <u64 as ArchivedFieldOrd>::cmp_archived_field(&a.id, &b.id))
            .then_with(|| {
                <Vec<ScheduledJob> as ArchivedFieldOrd>::cmp_archived_field(&a.jobs, &b.jobs)
            })
    }
}

impl RootOrderable for CustomerRecord {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        <Self as ArchivedFieldOrd>::cmp_archived_field(a, b)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, ::rkyv::Archive, ::rkyv::Serialize, ::rkyv::Deserialize)]
struct Person {
    age: u64,
    name: String,
}

unsafe impl RkyvAdmitted for Person {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Fields(&[
        StorageField {
            name: "age",
            schema: <u64 as RkyvAdmitted>::SCHEMA,
        },
        StorageField {
            name: "name",
            schema: <String as RkyvAdmitted>::SCHEMA,
        },
    ]);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<u64>();
        assert_admitted::<String>();
    };
}

impl Orderable for Person {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Fields(&[
        OrderField {
            name: "age",
            schema: <u64 as Orderable>::ORDER_SCHEMA,
        },
        OrderField {
            name: "name",
            schema: <String as Orderable>::ORDER_SCHEMA,
        },
    ]);
}

impl ArchivedFieldOrd for Person {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        <u64 as ArchivedFieldOrd>::cmp_archived_field(&a.age, &b.age)
            .then_with(|| <String as ArchivedFieldOrd>::cmp_archived_field(&a.name, &b.name))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, ::rkyv::Archive, ::rkyv::Serialize, ::rkyv::Deserialize)]
struct ScheduledJob {
    time: u64,
    other: String,
}

unsafe impl RkyvAdmitted for ScheduledJob {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Fields(&[
        StorageField {
            name: "time",
            schema: <u64 as RkyvAdmitted>::SCHEMA,
        },
        StorageField {
            name: "other",
            schema: <String as RkyvAdmitted>::SCHEMA,
        },
    ]);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<u64>();
        assert_admitted::<String>();
    };
}

impl Storable for ScheduledJob {
    const STORAGE_SCHEMA: &'static StorageSchema = <Self as RkyvAdmitted>::SCHEMA;
    type Input = Self;
    type Owned = Self;
    type View<'a> = &'a ::rkyv::Archived<Self>;
    type Bytes<'a> = &'a [u8];

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        todo!()
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        todo!()
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        todo!()
    }
}

impl Orderable for ScheduledJob {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Fields(&[
        OrderField {
            name: "time",
            schema: <u64 as Orderable>::ORDER_SCHEMA,
        },
        OrderField {
            name: "other",
            schema: <String as Orderable>::ORDER_SCHEMA,
        },
    ]);
}

impl ArchivedFieldOrd for ScheduledJob {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        <u64 as ArchivedFieldOrd>::cmp_archived_field(&a.time, &b.time)
            .then_with(|| <String as ArchivedFieldOrd>::cmp_archived_field(&a.other, &b.other))
    }
}

impl RootOrderable for ScheduledJob {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        <Self as ArchivedFieldOrd>::cmp_archived_field(a, b)
    }
}
