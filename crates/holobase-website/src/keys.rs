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
                hgroup {
                    h2 { "Struct keys" }
                    p { "Only the fields that decide are decoded." }
                }
                div { class: "stack",
                    p {
                        "A key can be a struct. Every lookup, insert and range compares it with many others, so a comparison has to be cheap. holobase compares the stored bytes, field by field, and stops at the first that differs. Neither key is decoded into a struct, and the fields after that one are skipped. redb does the same for its own tuples. For a struct, its derive decodes both sides first."
                    }
                    p { class: "quiet",
                        "Records are decoded as needed, too. "
                        a { href: "#bytes", "Reading one" }
                        " decodes only the fields you ask for. And an indexed field is the key of its index, so it is compared like any other key."
                    }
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
                        "Only the marked part is compared. The years differ, so 1813 comes first, and nobody looks at the titles."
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
