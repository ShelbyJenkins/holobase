mod key_spec {
    #[redbdber::key(spec)]
    struct SpecMode(u64);
}

mod value_spec {
    #[redbdber::value(spec)]
    struct SpecMode(u64);
}

mod duplicate_newtype {
    #[redbdber::key(newtype, newtype)]
    struct DuplicateNewtype(u64);
}

fn main() {}
