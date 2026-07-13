mod enum_shape {
    #[redbdber::value(newtype)]
    enum NewtypeEnum {
        Value(u64),
    }
}

mod union_shape {
    #[redbdber::value(newtype)]
    union NewtypeUnion {
        value: u64,
    }
}

mod zero_fields {
    #[redbdber::value(newtype)]
    struct Empty;
}

mod two_fields {
    #[redbdber::value(newtype)]
    struct Pair(u64, u64);
}

mod type_generic {
    #[redbdber::value(newtype)]
    struct Generic<T>(T);
}

mod const_generic {
    #[redbdber::value(newtype)]
    struct ConstGeneric<const N: usize>([u8; N]);
}

mod lifetime_generic {
    #[redbdber::value(newtype)]
    struct Borrowed<'a>(&'a str);
}

fn main() {}
