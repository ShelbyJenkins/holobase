#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OrderId {
    Unit,
    Semantic(String),
}

impl OrderId {
    const KEY: &'static str = "ORDER_ID:";
    const NO_SEMANTIC_DATA: &'static str = "~";

    fn new(id: &'static str) -> Self {
        debug_assert!(
            !id.is_empty()
                && id != Self::NO_SEMANTIC_DATA
                && !id.contains('{')
                && !id.contains('}')
                && !id.contains(Self::KEY),
            "This exists to prove that the id should never be empty, the unit marker, '{{', '}}', or the key."
        );

        Self::Semantic(id.to_owned())
    }

    pub(crate) fn unit() -> Self {
        Self::Unit
    }

    pub(crate) fn try_from_encoded(value: &str) -> Option<Self> {
        debug_assert!(
            !value.contains('{') && !value.contains('}'),
            "This exists to prove that the value should never contain '{{', or '}}'."
        );

        let id = value.strip_prefix(Self::KEY)?;

        debug_assert!(
            !id.is_empty(),
            "This exists to prove that the id should never be empty."
        );

        if id == Self::NO_SEMANTIC_DATA {
            return Some(Self::Unit);
        }

        Some(Self::Semantic(id.to_owned()))
    }

    pub(crate) fn encoded(&self) -> String {
        match self {
            Self::Unit => format!("{}{}", Self::KEY, Self::NO_SEMANTIC_DATA),
            Self::Semantic(id) => format!("{}{}", Self::KEY, id),
        }
    }

    pub(crate) fn push_field(&mut self, name: &'static str, child: OrderId) {
        let id = match self {
            Self::Unit => {
                *self = Self::Semantic(String::new());

                let Self::Semantic(id) = self else {
                    unreachable!();
                };

                id
            }
            Self::Semantic(id) => id,
        };

        if !id.is_empty() {
            id.push(',');
        }

        id.push_str(name);

        if let Self::Semantic(child) = child {
            id.push('(');
            id.push_str(&child);
            id.push(')');
        }
    }
}

pub(crate) trait Orderable {
    const ORDER_ID: &'static str;

    fn order_id() -> OrderId;

    fn cmp(&self, other: &Self) -> ::core::cmp::Ordering;
}

macro_rules! orderable {
    ($ty:ty;) => {
        impl Orderable for $ty {
            const ORDER_ID: &'static str = OrderId::NO_SEMANTIC_DATA;

            fn order_id() -> OrderId {
                OrderId::unit()
            }

            fn cmp(&self, _other: &Self) -> ::core::cmp::Ordering {
                ::core::cmp::Ordering::Equal
            }
        }
    };

    ($ty:ty; $first:ident $(, $rest:ident)* $(,)?) => {
        impl Orderable for $ty {
            const ORDER_ID: &'static str = concat!(
                stringify!($first),
                $(
                    ",", stringify!($rest)
                ),*
            );

            fn order_id() -> OrderId {
                fn push_field<T, F>(id: &mut OrderId, name: &'static str, _field: F)
                where
                    T: Orderable,
                    F: for<'a> Fn(&'a $ty) -> &'a T,
                {
                    id.push_field(name, T::order_id());
                }

                let mut id = OrderId::unit();

                push_field(&mut id, stringify!($first), |value: &$ty| &value.$first);

                $(
                    push_field(&mut id, stringify!($rest), |value: &$ty| &value.$rest);
                )*

                id
            }

            fn cmp(&self, other: &Self) -> ::core::cmp::Ordering {
                Orderable::cmp(&self.$first, &other.$first)
                    $(
                        .then_with(|| {
                            Orderable::cmp(&self.$rest, &other.$rest)
                        })
                    )*
            }
        }
    };
}
