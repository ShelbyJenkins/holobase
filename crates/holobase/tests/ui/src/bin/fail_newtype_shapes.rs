mod enum_shape {
    use holobase::holobase;

    #[holobase(newtype)]
    enum NewtypeEnum {
        Value(u64),
    }
}

mod union_shape {
    use holobase::holobase;

    #[holobase(newtype)]
    union NewtypeUnion {
        value: u64,
    }
}

mod zero_fields {
    use holobase::holobase;

    #[holobase(newtype)]
    struct Empty;
}

mod two_fields {
    use holobase::holobase;

    #[holobase(newtype)]
    struct Pair(u64, u64);
}

mod type_generic {
    use holobase::holobase;

    #[holobase(newtype)]
    struct Generic<T>(T);
}

mod const_generic {
    use holobase::holobase;

    #[holobase(newtype)]
    struct ConstGeneric<const N: usize>([u8; N]);
}

mod lifetime_generic {
    use holobase::holobase;

    #[holobase(newtype)]
    struct Borrowed<'a>(&'a str);
}

mod payload_helper {
    use holobase::holobase;

    #[holobase(newtype)]
    struct Newtype(#[holobase(payload)] u64);
}

fn main() {}
