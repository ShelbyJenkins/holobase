use crate::scene::*;
use dioxus::prelude::*;

#[component]
pub fn Opening() -> Element {
    rsx! {
        section { class: "part first-part",
            div { class: "grid",
                div { class: "all stack headline",
                    h1 { "Read the field, not the record." }
                    p { class: "lead",
                        "holobase is a database for Rust structs. One file, "
                        a { href: "#server", "no\u{a0}server" }
                        ", "
                        a { href: "#which", "no\u{a0}SQL" }
                        "."
                    }
                }
                div { class: "all facts",
                    div {
                        p { class: "small-heading", "1.4 to 3 times faster" }
                        p {
                            "than SQLite at a lookup, and 20\u{a0}times while another thread writes. "
                            a { href: "#inspection", "Slower elsewhere." }
                        }
                    }
                    div {
                        p { class: "small-heading", "No C dependency" }
                        p {
                            "Cargo builds all of it. "
                            a { href: "#ship", "More memory, if you let it." }
                        }
                    }
                    div {
                        p { class: "small-heading",
                            code { "cargo add holobase" }
                        }
                        p { "From crates.io. Rust 1.92 or newer." }
                    }
                }
                div { class: "left tall stack",
                    div { class: "stack closer",
                        h2 { class: "small-heading", "What year is Pride and Prejudice?" }
                        p {
                            "The blanket is the record: 58\u{a0}bytes, one square each. Red ones get decoded."
                        }
                    }
                    div { class: "compared",
                        div {
                            h4 { "serde + bincode" }
                            div { class: "listing",
                                code {
                                    "deserialize::<Book>"
                                    wbr {}
                                    "(bytes)?.year"
                                }
                                code { class: "answer", "1813" }
                            }
                            p { class: "caption", "58 bytes decoded." }
                            Picture { scene: Scene::Awake }
                            p { "You wanted a year and got a book." }
                        }
                        div {
                            h4 { "holobase" }
                            div { class: "listing",
                                code { "book.view().year()" }
                                code { class: "answer", "1813" }
                            }
                            p { class: "caption", "2 bytes decoded." }
                            Picture { scene: Scene::Asleep }
                            p { "The book sleeps on." }
                        }
                    }
                }
                div { class: "right stack differences",
                    div { class: "stack closer",
                        h2 { class: "small-heading", "What holobase does differently" }
                        p {
                            "redb looks after the file. rkyv lays out the bytes so that they can be read in place. On top of that:"
                        }
                    }
                    Difference {
                        href: "#keys",
                        title: "Keys are compared as stored.",
                        code: "{{ year: 1813, .. }} < {{ year: 1815, .. }}",
                        "The year decides. The title is never decoded."
                    }
                    Difference {
                        href: "#index",
                        title: "An index is one line.",
                        code: "indexes(unique isbn, many author)",
                        "Every write keeps both up to date. With redb, that is your job."
                    }
                    Difference {
                        href: "#question",
                        title: "An index is a function.",
                        code: r#"read.books.isbn().get("9780141439518")?"#,
                        "No index, no function. The wrong type of id does not compile."
                    }
                    Difference {
                        href: "#struct",
                        title: "The file knows the struct.",
                        code: "pub year: u32, // was u16",
                        "holobase tells redb every field, and redb refuses the old file."
                    }
                    Difference {
                        href: "#versions",
                        title: "Old and new in one file.",
                        code: "old: old::Books<1>, books: Books<2>",
                        "Each version has its own struct. You copy, the compiler checks."
                    }
                }
            }
        }
    }
}

#[component]
fn Difference(href: &'static str, title: &'static str, code: String, children: Element) -> Element {
    rsx! {
        div { class: "stack closer",
            p {
                a { href, "{title}" }
            }
            div { class: "listing",
                code { "{code}" }
            }
            p { {children} }
        }
    }
}
