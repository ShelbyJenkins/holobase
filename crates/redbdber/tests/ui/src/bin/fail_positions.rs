#![allow(dead_code)]

use redbdber::redbdber;

mod partial_fields {
    use super::redbdber;

    #[redbdber]
    struct PartialFields {
        #[redbdber(0)]
        positioned: u64,
        unpositioned: u64,
    }
}

mod partial_variants {
    use super::redbdber;

    #[redbdber]
    enum PartialVariants {
        #[redbdber(0)]
        Positioned,
        Unpositioned,
    }
}

mod duplicate_child_position_in_one_list {
    use super::redbdber;

    #[redbdber]
    struct DuplicateChildPosition {
        #[redbdber(0, 1)]
        value: u64,
    }
}

mod duplicate_child_position_across_attributes {
    use super::redbdber;

    #[redbdber]
    struct DuplicateChildPosition {
        #[redbdber(0)]
        #[redbdber(0)]
        value: u64,
    }
}

mod duplicate_group_position {
    use super::redbdber;

    #[redbdber]
    struct DuplicateGroupPosition {
        #[redbdber(0)]
        first: u64,
        #[redbdber(0)]
        second: u64,
    }
}

mod gap_position {
    use super::redbdber;

    #[redbdber]
    struct GapPosition {
        #[redbdber(0)]
        first: u64,
        #[redbdber(2)]
        second: u64,
    }
}

mod out_of_range_position {
    use super::redbdber;

    #[redbdber]
    struct OutOfRangePosition {
        #[redbdber(1)]
        value: u64,
    }
}

mod position_above_u64 {
    use super::redbdber;

    #[redbdber]
    struct PositionAboveU64 {
        #[redbdber(18446744073709551616)]
        value: u64,
    }
}

mod suffixed_position {
    use super::redbdber;

    #[redbdber]
    struct SuffixedPosition {
        #[redbdber(0usize)]
        value: u64,
    }
}

mod negative_position {
    use super::redbdber;

    #[redbdber]
    struct NegativePosition {
        #[redbdber(-1)]
        value: u64,
    }
}

mod expression_position {
    use super::redbdber;

    #[redbdber]
    struct ExpressionPosition {
        #[redbdber(1 + 1)]
        value: u64,
    }
}

mod position_on_payload {
    use super::redbdber;

    #[redbdber]
    struct PositionOnPayload {
        #[redbdber(0)]
        #[redbdber(payload)]
        value: u64,
    }
}

mod payload_and_position_in_one_list {
    use super::redbdber;

    #[redbdber]
    struct PayloadAndPosition {
        #[redbdber(0, payload)]
        value: u64,
    }
}

#[redbdber]
#[redbdber(0)]
struct PositionOnItem {
    value: u64,
}

mod trailing_position_punctuation {
    use super::redbdber;

    #[rustfmt::skip]
    #[redbdber]
    struct TrailingPositionPunctuation {
        #[redbdber(0,)]
        value: u64,
    }
}

fn main() {}
