#![allow(dead_code)]

mod duplicate_desc {
    #[redbdber::key]
    struct DuplicateDescending {
        #[redbdber(desc)]
        #[redbdber(desc)]
        value: u64,
    }
}

mod duplicate_payload {
    #[redbdber::key]
    struct DuplicatePayload {
        #[redbdber(payload)]
        #[redbdber(payload)]
        value: f32,
    }
}

mod payload_position {
    #[redbdber::key]
    struct PayloadWithPosition {
        #[redbdber(0, payload)]
        value: f32,
    }
}

mod payload_desc {
    #[redbdber::key]
    struct DescendingPayload {
        #[redbdber(desc, payload)]
        value: f32,
    }
}

mod variant_desc {
    #[redbdber::key]
    enum DescendingVariant {
        #[redbdber(desc)]
        Variant,
    }
}

mod variant_payload {
    #[redbdber::key]
    enum PayloadVariant {
        #[redbdber(payload)]
        Variant,
    }
}

mod item_helper {
    #[redbdber::key]
    #[redbdber(desc)]
    struct ItemHelper {
        value: u64,
    }
}

mod unknown_field_path {
    #[redbdber::key]
    struct UnknownFieldPath {
        #[redbdber(unknown)]
        value: u64,
    }
}

mod unknown_field_name_value {
    #[redbdber::key]
    struct UnknownFieldNameValue {
        #[redbdber(unknown = 1)]
        value: u64,
    }
}

mod unknown_variant {
    #[redbdber::key]
    enum UnknownVariantHelper {
        #[redbdber(unknown)]
        Variant,
    }
}

mod empty_helper {
    #[redbdber::key]
    struct EmptyHelper {
        #[redbdber()]
        value: u64,
    }
}

fn main() {}
