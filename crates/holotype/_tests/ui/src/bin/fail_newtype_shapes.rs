mod enum_shape {
    use holotype::holotype;

    #[holotype(newtype)]
    enum NewtypeEnum {
        Value(u64),
    }
}

mod union_shape {
    use holotype::holotype;

    #[holotype(newtype)]
    union NewtypeUnion {
        value: u64,
    }
}

mod zero_fields {
    use holotype::holotype;

    #[holotype(newtype)]
    struct Empty;
}

mod two_fields {
    use holotype::holotype;

    #[holotype(newtype)]
    struct Pair(u64, u64);
}

mod type_generic {
    use holotype::holotype;

    #[holotype(newtype)]
    struct Generic<T>(T);
}

mod const_generic {
    use holotype::holotype;

    #[holotype(newtype)]
    struct ConstGeneric<const N: usize>([u8; N]);
}

mod lifetime_generic {
    use holotype::holotype;

    #[holotype(newtype)]
    struct Borrowed<'a>(&'a str);
}

fn main() {}
