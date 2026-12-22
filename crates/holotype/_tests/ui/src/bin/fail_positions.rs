#![allow(dead_code)]

use holotype::holotype;

mod partial_fields {
    use super::holotype;

    #[holotype]
    struct PartialFields {
        #[holotype(0)]
        positioned: u64,
        unpositioned: u64,
    }
}

mod partial_variants {
    use super::holotype;

    #[holotype]
    enum PartialVariants {
        #[holotype(0)]
        Positioned,
        Unpositioned,
    }
}

mod duplicate_child_position_in_one_list {
    use super::holotype;

    #[holotype]
    struct DuplicateChildPosition {
        #[holotype(0, 1)]
        value: u64,
    }
}

mod duplicate_child_position_across_attributes {
    use super::holotype;

    #[holotype]
    struct DuplicateChildPosition {
        #[holotype(0)]
        #[holotype(0)]
        value: u64,
    }
}

mod duplicate_group_position {
    use super::holotype;

    #[holotype]
    struct DuplicateGroupPosition {
        #[holotype(0)]
        first: u64,
        #[holotype(0)]
        second: u64,
    }
}

mod gap_position {
    use super::holotype;

    #[holotype]
    struct GapPosition {
        #[holotype(0)]
        first: u64,
        #[holotype(2)]
        second: u64,
    }
}

mod out_of_range_position {
    use super::holotype;

    #[holotype]
    struct OutOfRangePosition {
        #[holotype(1)]
        value: u64,
    }
}

mod position_above_u64 {
    use super::holotype;

    #[holotype]
    struct PositionAboveU64 {
        #[holotype(18446744073709551616)]
        value: u64,
    }
}

mod suffixed_position {
    use super::holotype;

    #[holotype]
    struct SuffixedPosition {
        #[holotype(0usize)]
        value: u64,
    }
}

mod negative_position {
    use super::holotype;

    #[holotype]
    struct NegativePosition {
        #[holotype(-1)]
        value: u64,
    }
}

mod expression_position {
    use super::holotype;

    #[holotype]
    struct ExpressionPosition {
        #[holotype(1 + 1)]
        value: u64,
    }
}

mod position_on_payload {
    use super::holotype;

    #[holotype]
    struct PositionOnPayload {
        #[holotype(0)]
        #[holotype(payload)]
        value: u64,
    }
}

mod payload_and_position_in_one_list {
    use super::holotype;

    #[holotype]
    struct PayloadAndPosition {
        #[holotype(0, payload)]
        value: u64,
    }
}

#[holotype]
#[holotype(0)]
struct PositionOnItem {
    value: u64,
}

mod trailing_position_punctuation {
    use super::holotype;

    #[rustfmt::skip]
    #[holotype]
    struct TrailingPositionPunctuation {
        #[holotype(0,)]
        value: u64,
    }
}

fn main() {}
