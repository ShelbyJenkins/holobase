use crate::copy::*;
use dioxus::prelude::*;

#[component]
pub fn Opening() -> Element {
    let mut button = use_signal(|| "Copy");
    let copy = move |_| async move {
        button.set(match Copied::text_of("#install").await {
            Copied::Copied => "Copied",
            Copied::Selected => "Selected",
        });
        _ = document::eval("await new Promise((wait) => setTimeout(wait, 2500));").await;
        button.set("Copy");
    };

    rsx! {
        section { id: "top", class: "part first-part",
            div { class: "stack headline",
                h1 { "A typed database for Rust, in one file." }
                p { class: "lead",
                    "holobase keeps your Rust types under keys, in order: get one by its key, or a range of them. Underneath is "
                    a { href: "https://www.redb.org", "redb" }
                    ", a storage engine written in Rust. "
                    a { href: "#server", "No\u{a0}server" }
                    ", "
                    a { href: "#which", "no\u{a0}SQL" }
                    "."
                }
                p {
                    "I built this after wiring up redb for the third time in a personal project. Each time it was the same choice: add SQLite as a dependency, or figure out cross-platform file persistence myself."
                }
            }
            div { class: "facts",
                div {
                    p { class: "small-heading", "1.3 to 3 times faster" }
                    p {
                        "than SQLite at a lookup, and 9 to 21\u{a0}times while another thread writes. "
                        a { href: "#speed", "Slower elsewhere" }
                        ", and "
                        a { href: "#ship", "more memory if you let it" }
                        "."
                    }
                }
                div {
                    p { class: "small-heading", "Pure Rust" }
                    p {
                        "Cargo builds all of it. "
                        a { href: "#ship", "No C compiler to set up, no library to bundle." }
                    }
                }
                div {
                    p { class: "small-heading",
                        code { id: "install", "cargo add holobase" }
                    }
                    p { "From crates.io. Rust 1.92 or newer." }
                    div { class: "actions",
                        button {
                            r#type: "button",
                            aria_live: "polite",
                            onclick: copy,
                            "{button}"
                        }
                        a { href: "#start", "Getting started" }
                    }
                }
            }
            div { class: "stack headline ruled",
                div { class: "stack closer",
                    h2 { class: "small-heading", "What holobase does differently" }
                    p {
                        "redb is essentially a BTreeMap persisted to a file. rkyv lets you read one field of a Rust type without decoding the rest. On top of that:"
                    }
                }
                div { class: "features",
                    div { class: "stack closer",
                        FeatureLink { href: "#bytes", "Read the field, not the record." }
                        Example { code: "book.view().year()",
                            "The year is 2 of the record’s 58\u{a0}bytes. Only those are decoded."
                        }
                    }
                    div { class: "stack closer",
                        FeatureLink { href: "#keys", "Struct keys" }
                        Example { code: "{{ year: 1813, .. }} < {{ year: 1815, .. }}",
                            "A comparison decodes only what it needs. If the year decides, the title is skipped."
                        }
                    }
                    div { class: "stack closer",
                        FeatureLink { href: "#index", "Secondary indexes" }
                        Example { code: "indexes(unique isbn, many author)",
                            "An index is one line. Every write keeps both up to date. With redb, that is your job."
                        }
                    }
                    div { class: "stack closer",
                        FeatureLink { href: "#question", "Compile-time safety" }
                        Example { code: r#"read.books.isbn().get("9780141439518")?"#,
                            "An index is a function: no index, no function. The wrong type of id does not compile."
                        }
                    }
                    div { class: "stack closer double",
                        FeatureLink { href: "#struct", "Schema versioning" }
                        div { class: "examples",
                            div { class: "stack closer",
                                Example { code: "pub year: u32, // was u16",
                                    "The file stores your schema. Change a struct’s fields, and the old file is refused instead of read wrong."
                                }
                            }
                            div { class: "stack closer",
                                Example { code: "old: old::Books<1>, books: Books<2>",
                                    "To change one on purpose, add a "
                                    a { href: "#versions", "new version" }
                                    ". Old and new share the file. You copy, the compiler checks."
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn FeatureLink(href: &'static str, children: Element) -> Element {
    rsx! {
        p {
            a { href,
                strong { {children} }
            }
        }
    }
}

#[component]
fn Example(code: String, children: Element) -> Element {
    rsx! {
        div { class: "listing",
            code { "{code}" }
        }
        p { {children} }
    }
}
