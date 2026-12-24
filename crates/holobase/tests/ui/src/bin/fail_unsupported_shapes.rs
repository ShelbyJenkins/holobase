#![allow(dead_code)]

use holobase::holobase;

mod explicit_discriminant {
    use super::holobase;

    #[holobase]
    enum Tagged {
        First = 1,
        Second,
    }
}

mod represented_enum {
    use super::holobase;

    #[holobase]
    #[repr(u8)]
    enum Tagged {
        First,
        Second,
    }
}

mod conditional_field {
    use super::holobase;

    #[holobase]
    struct Conditional {
        #[cfg(any())]
        value: u64,
    }
}

mod conditional_variant {
    use super::holobase;

    #[holobase]
    enum Conditional {
        #[cfg(any())]
        Value,
        Other,
    }
}

mod conditional_variant_field {
    use super::holobase;

    #[holobase]
    enum Conditional {
        Value(#[cfg(any())] u64),
    }
}

mod conditional_attribute {
    use super::holobase;

    #[holobase]
    struct Conditional {
        #[cfg_attr(any(), allow(dead_code))]
        value: u64,
    }
}

mod conditional_synthesized_helper {
    use super::holobase;

    #[holobase]
    struct Conditional {
        #[cfg_attr(all(), holobase(payload))]
        value: u64,
    }
}

mod raw_conditional_field {
    use super::holobase;

    #[holobase]
    struct Conditional {
        #[r#cfg(any())]
        value: u64,
    }
}

mod raw_conditional_attribute {
    use super::holobase;

    #[holobase]
    struct Conditional {
        #[r#cfg_attr(all(), holobase(payload))]
        value: u64,
    }
}

mod raw_custom_rkyv {
    use super::holobase;

    #[holobase]
    struct CustomRkyv {
        #[r#rkyv(foo)]
        value: u64,
    }
}

mod hidden_field_type {
    use super::holobase;

    #[holobase]
    struct Tag {
        value: u64,
    }

    #[holobase]
    enum Hiding {
        Value(Tag),
    }
}

mod hidden_enum {
    use super::holobase;

    #[holobase]
    enum ArchivedTag {
        Value(u64),
    }
}

mod packed_named {
    use super::holobase;

    #[holobase]
    #[repr(packed)]
    struct Packed {
        value: u64,
    }
}

mod packed_tuple {
    use super::holobase;

    #[holobase]
    #[repr(packed(2))]
    struct Packed(u64);
}

mod packed_newtype {
    use super::holobase;

    #[holobase(newtype)]
    #[repr(packed)]
    struct Packed(u64);
}

fn main() {}
mod raw_packed {
    use super::holobase;

    #[holobase]
    #[r#repr(r#packed)]
    struct Packed(u64);
}

