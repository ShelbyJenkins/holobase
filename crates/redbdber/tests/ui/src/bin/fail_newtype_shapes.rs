mod enum_shape {
    use redbdber::redbdber;

    #[redbdber(newtype)]
    enum NewtypeEnum {
        Value(u64),
    }
}

mod union_shape {
    use redbdber::redbdber;

    #[redbdber(newtype)]
    union NewtypeUnion {
        value: u64,
    }
}

mod zero_fields {
    use redbdber::redbdber;

    #[redbdber(newtype)]
    struct Empty;
}

mod two_fields {
    use redbdber::redbdber;

    #[redbdber(newtype)]
    struct Pair(u64, u64);
}

mod type_generic {
    use redbdber::redbdber;

    #[redbdber(newtype)]
    struct Generic<T>(T);
}

mod const_generic {
    use redbdber::redbdber;

    #[redbdber(newtype)]
    struct ConstGeneric<const N: usize>([u8; N]);
}

mod lifetime_generic {
    use redbdber::redbdber;

    #[redbdber(newtype)]
    struct Borrowed<'a>(&'a str);
}

fn main() {}
