#![allow(dead_code)]

use holobase::holobase;

mod partial_fields {
    use super::holobase;

    #[holobase]
    struct PartialFields {
        #[holobase(0)]
        positioned: u64,
        unpositioned: u64,
    }
}

mod partial_variants {
    use super::holobase;

    #[holobase]
    enum PartialVariants {
        #[holobase(0)]
        Positioned,
        Unpositioned,
    }
}

mod duplicate_child_position_in_one_list {
    use super::holobase;

    #[holobase]
    struct DuplicateChildPosition {
        #[holobase(0, 1)]
        value: u64,
    }
}

mod duplicate_child_position_across_attributes {
    use super::holobase;

    #[holobase]
    struct DuplicateChildPosition {
        #[holobase(0)]
        #[holobase(0)]
        value: u64,
    }
}

mod duplicate_group_position {
    use super::holobase;

    #[holobase]
    struct DuplicateGroupPosition {
        #[holobase(0)]
        first: u64,
        #[holobase(0)]
        second: u64,
    }
}

mod gap_position {
    use super::holobase;

    #[holobase]
    struct GapPosition {
        #[holobase(0)]
        first: u64,
        #[holobase(2)]
        second: u64,
    }
}

mod out_of_range_position {
    use super::holobase;

    #[holobase]
    struct OutOfRangePosition {
        #[holobase(1)]
        value: u64,
    }
}

mod position_above_u64 {
    use super::holobase;

    #[holobase]
    struct PositionAboveU64 {
        #[holobase(18446744073709551616)]
        value: u64,
    }
}

mod suffixed_position {
    use super::holobase;

    #[holobase]
    struct SuffixedPosition {
        #[holobase(0usize)]
        value: u64,
    }
}

mod negative_position {
    use super::holobase;

    #[holobase]
    struct NegativePosition {
        #[holobase(-1)]
        value: u64,
    }
}

mod expression_position {
    use super::holobase;

    #[holobase]
    struct ExpressionPosition {
        #[holobase(1 + 1)]
        value: u64,
    }
}

mod position_on_payload {
    use super::holobase;

    #[holobase]
    struct PositionOnPayload {
        #[holobase(0)]
        #[holobase(payload)]
        value: u64,
    }
}

mod payload_and_position_in_one_list {
    use super::holobase;

    #[holobase]
    struct PayloadAndPosition {
        #[holobase(0, payload)]
        value: u64,
    }
}

#[holobase]
#[holobase(0)]
struct PositionOnItem {
    value: u64,
}

mod trailing_position_punctuation {
    use super::holobase;

    #[rustfmt::skip]
    #[holobase]
    struct TrailingPositionPunctuation {
        #[holobase(0,)]
        value: u64,
    }
}

fn main() {}
