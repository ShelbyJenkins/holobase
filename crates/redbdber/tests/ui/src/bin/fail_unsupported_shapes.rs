#![allow(dead_code)]

use redbdber::redbdber;

mod explicit_discriminant {
    use super::redbdber;

    #[redbdber]
    enum Tagged {
        First = 1,
        Second,
    }
}

mod represented_enum {
    use super::redbdber;

    #[redbdber]
    #[repr(u8)]
    enum Tagged {
        First,
        Second,
    }
}

mod conditional_field {
    use super::redbdber;

    #[redbdber]
    struct Conditional {
        #[cfg(any())]
        value: u64,
    }
}

mod conditional_variant {
    use super::redbdber;

    #[redbdber]
    enum Conditional {
        #[cfg(any())]
        Value,
        Other,
    }
}

mod conditional_variant_field {
    use super::redbdber;

    #[redbdber]
    enum Conditional {
        Value(#[cfg(any())] u64),
    }
}

mod conditional_attribute {
    use super::redbdber;

    #[redbdber]
    struct Conditional {
        #[cfg_attr(any(), allow(dead_code))]
        value: u64,
    }
}

mod conditional_synthesized_helper {
    use super::redbdber;

    #[redbdber]
    struct Conditional {
        #[cfg_attr(all(), redbdber(payload))]
        value: u64,
    }
}

mod raw_conditional_field {
    use super::redbdber;

    #[redbdber]
    struct Conditional {
        #[r#cfg(any())]
        value: u64,
    }
}

mod raw_conditional_attribute {
    use super::redbdber;

    #[redbdber]
    struct Conditional {
        #[r#cfg_attr(all(), redbdber(payload))]
        value: u64,
    }
}

mod raw_custom_rkyv {
    use super::redbdber;

    #[redbdber]
    struct CustomRkyv {
        #[r#rkyv(foo)]
        value: u64,
    }
}

mod packed_named {
    use super::redbdber;

    #[redbdber]
    #[repr(packed)]
    struct Packed {
        value: u64,
    }
}

mod packed_tuple {
    use super::redbdber;

    #[redbdber]
    #[repr(packed(2))]
    struct Packed(u64);
}

mod packed_newtype {
    use super::redbdber;

    #[redbdber(newtype)]
    #[repr(packed)]
    struct Packed(u64);
}

fn main() {}
mod raw_packed {
    use super::redbdber;

    #[redbdber]
    #[r#repr(r#packed)]
    struct Packed(u64);
}

