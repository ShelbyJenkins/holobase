mod value_field {
    #[redbdber::value]
    struct Value {
        #[redbdber(payload)]
        data: u64,
    }
}

mod value_variant {
    #[redbdber::value]
    enum Value {
        #[redbdber(0)]
        A,
    }
}

mod rkyv_admitted_field {
    #[derive(redbdber::RkyvAdmitted)]
    struct Nested {
        #[redbdber(desc)]
        value: u64,
    }
}

mod rkyv_admitted_item {
    #[derive(redbdber::RkyvAdmitted)]
    #[redbdber(payload)]
    struct Nested {
        value: u64,
    }
}

mod key_newtype_field {
    #[redbdber::key(newtype)]
    struct KeyNewtype(#[redbdber(desc)] u64);
}

mod value_newtype_field {
    #[redbdber::value(newtype)]
    struct ValueNewtype(#[redbdber(payload)] u64);
}

fn main() {}
