#![allow(dead_code)]

mod partial_fields {
    #[redbdber::key]
    struct PartialFields {
        #[redbdber(0)]
        positioned: u64,

        unnumbered: u64,
    }
}

mod partial_variants {
    #[redbdber::key]
    enum PartialVariants {
        #[redbdber(0)]
        Positioned,
        Unnumbered,
    }
}

mod duplicate_child_position {
    #[redbdber::key]
    struct DuplicateChildPosition {
        #[redbdber(0, 1)]
        value: u64,
    }
}

mod duplicate_group_position {
    #[redbdber::key]
    struct DuplicateGroupPosition {
        #[redbdber(0)]
        first: u64,
        #[redbdber(0)]
        second: u64,
    }
}

mod gap_position {
    #[redbdber::key]
    struct GapPosition {
        #[redbdber(1)]
        value: u64,
    }
}

mod suffixed_position {
    #[redbdber::key]
    struct SuffixedPosition {
        #[redbdber(0usize)]
        value: u64,
    }
}

mod negative_position {
    #[redbdber::key]
    struct NegativePosition {
        #[redbdber(-1)]
        value: u64,
    }
}

mod expression_position {
    #[redbdber::key]
    struct ExpressionPosition {
        #[redbdber(1 + 1)]
        value: u64,
    }
}

fn main() {}
