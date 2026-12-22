#![allow(dead_code)]

use holotype::holotype;

mod explicit_discriminant {
    use super::holotype;

    #[holotype]
    enum Tagged {
        First = 1,
        Second,
    }
}

mod represented_enum {
    use super::holotype;

    #[holotype]
    #[repr(u8)]
    enum Tagged {
        First,
        Second,
    }
}

mod conditional_field {
    use super::holotype;

    #[holotype]
    struct Conditional {
        #[cfg(any())]
        value: u64,
    }
}

mod conditional_variant {
    use super::holotype;

    #[holotype]
    enum Conditional {
        #[cfg(any())]
        Value,
        Other,
    }
}

mod conditional_variant_field {
    use super::holotype;

    #[holotype]
    enum Conditional {
        Value(#[cfg(any())] u64),
    }
}

mod conditional_attribute {
    use super::holotype;

    #[holotype]
    struct Conditional {
        #[cfg_attr(any(), allow(dead_code))]
        value: u64,
    }
}

mod conditional_synthesized_helper {
    use super::holotype;

    #[holotype]
    struct Conditional {
        #[cfg_attr(all(), holotype(payload))]
        value: u64,
    }
}

mod raw_conditional_field {
    use super::holotype;

    #[holotype]
    struct Conditional {
        #[r#cfg(any())]
        value: u64,
    }
}

mod raw_conditional_attribute {
    use super::holotype;

    #[holotype]
    struct Conditional {
        #[r#cfg_attr(all(), holotype(payload))]
        value: u64,
    }
}

mod raw_custom_rkyv {
    use super::holotype;

    #[holotype]
    struct CustomRkyv {
        #[r#rkyv(foo)]
        value: u64,
    }
}

mod packed_named {
    use super::holotype;

    #[holotype]
    #[repr(packed)]
    struct Packed {
        value: u64,
    }
}

mod packed_tuple {
    use super::holotype;

    #[holotype]
    #[repr(packed(2))]
    struct Packed(u64);
}

mod packed_newtype {
    use super::holotype;

    #[holotype(newtype)]
    #[repr(packed)]
    struct Packed(u64);
}

fn main() {}
mod raw_packed {
    use super::holotype;

    #[holotype]
    #[r#repr(r#packed)]
    struct Packed(u64);
}

