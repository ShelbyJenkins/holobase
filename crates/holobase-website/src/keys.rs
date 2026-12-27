use dioxus::prelude::*;

#[component]
pub fn Keys() -> Element {
    const SHELF: &str = "#[holobase]
pub struct Shelf {
    pub year: u16,
    pub title: String,
}";

    rsx! {
        section { id: "keys", class: "part",
            div { class: "halves",
                h2 { "Keys are compared as stored." }
                p {
                    "A key can be a struct. Every lookup, insert and range compares it with many others. holobase compares the stored bytes, field by field, and stops at the first that differs. redb does the same for its own tuples. For a struct, its derive decodes both sides first."
                }
            }
            div { class: "halves",
                div { class: "stack close",
                    pre { "{SHELF}" }
                    p { class: "caption",
                        "By year, then by title, as derive(Ord) would sort it. Enums and lists work, too."
                    }
                }
                div { class: "stack close",
                    pre { class: "quiet-code",
                        mark { "1813" }
                        " Pride and Prejudice\n"
                        mark { "1815" }
                        " Emma"
                    }
                    p { class: "caption",
                        "Red decides: 1813 comes first. Nobody looked at the titles."
                    }
                    pre { class: "quiet-code second",
                        mark { "1847" }
                        " "
                        mark { class: "letter", "A" }
                        "gnes Grey\n"
                        mark { "1847" }
                        " "
                        mark { class: "letter", "J" }
                        "ane Eyre"
                    }
                    p { class: "caption",
                        "Same year, so the titles decide. The first letter is enough."
                    }
                }
            }
        }
    }
}
