use dioxus::prelude::*;

#[component]
pub fn Declaration() -> Element {
    let mut at = use_signal(|| 0);
    let now = &Edit::ALL[at()];

    rsx! {
        section { id: "struct", class: "part",
            div { class: "halves",
                hgroup {
                    h2 { "Schema versioning" }
                    p { "A schema change is caught when the file opens." }
                }
                p {
                    "Your structs are the schema, and the file stores it: every field, its type and its place. When the program changes and the file does not, the two no longer fit. holobase tells redb every field, and redb refuses the file before a record is read. To change a struct on purpose, give the table a "
                    a { href: "#versions", "new version" }
                    ". Edit the struct, then open the old file:"
                }
            }
            div { class: "halves",
                div { class: "stack snug",
                    div { class: "choices",
                        for (i, edit) in Edit::ALL.iter().enumerate() {
                            button {
                                r#type: "button",
                                aria_pressed: i == at(),
                                onclick: move |_| at.set(i),
                                "{edit.name}"
                            }
                        }
                    }
                    pre { class: "lines",
                        for (i, line) in now.code.lines().enumerate() {
                            code { class: if now.changed.contains(&i) { "marked" }, "{line}\n" }
                        }
                    }
                }
                div {
                    class: "stack",
                    aria_live: "polite",
                    aria_atomic: "true",
                    match now.outcome {
                        Outcome::Opens { books } => rsx! {
                            p { class: "badge", "Opens. {books} books." }
                        },
                        Outcome::Refused(message) => rsx! {
                            p { class: "badge refused", "Refused" }
                            p { class: "message",
                                for (i, part) in message.iter().enumerate() {
                                    if i % 2 == 1 {
                                        strong { "{part}" }
                                    } else {
                                        "{part}"
                                    }
                                }
                            }
                        },
                    }
                    p { class: "caption", "{now.line}" }
                }
            }
        }
    }
}

/// A change to the declaration, and what the old file says to it.
struct Edit {
    name: &'static str,
    code: &'static str,
    /// The changed lines of the code.
    changed: &'static [usize],
    outcome: Outcome,
    line: &'static str,
}

enum Outcome {
    Opens {
        books: u8,
    },
    /// The message. Every second part of it is the difference.
    Refused(&'static [&'static str]),
}

impl Edit {
    const ALL: [Self; 4] = [
        Self {
            name: "year: u32",
            code: "#[holobase]
pub struct Book {
    pub title: String,
    pub isbn: String,
    pub author: AuthorId,
    pub year: u32,
}

record_table!(
    u64, Book, pub Books, 1,
    indexes(unique isbn, many author)
);",
            changed: &[5],
            outcome: Outcome::Refused(&[
                "a stored table differs from its declaration: <Books:1>record:indexed_set:[author:map,isbn:set] has key type u64 and value type <(title:string),(isbn:string),(author:u64),(year:",
                "u16",
                ")>, but was opened with key type u64 and value type <(title:string),(isbn:string),(author:u64),(year:",
                "u32",
                ")>",
            ]),
            line: "That is a long way to say that u16 is not\u{a0}u32. Without the check, the year would be 118816768: two bytes of the author, then the year.",
        },
        Self {
            name: "swap two fields",
            code: "#[holobase]
pub struct Book {
    pub isbn: String,
    pub title: String,
    pub author: AuthorId,
    pub year: u16,
}

record_table!(
    u64, Book, pub Books, 1,
    indexes(unique isbn, many author)
);",
            changed: &[2, 3],
            outcome: Outcome::Refused(&[
                "a stored table differs from its declaration: <Books:1>record:indexed_set:[author:map,isbn:set] has key type u64 and value type <",
                "(title:string),(isbn:string)",
                ",(author:u64),(year:u16)>, but was opened with key type u64 and value type <",
                "(isbn:string),(title:string)",
                ",(author:u64),(year:u16)>",
            ]),
            line: "Without the check, the title would be 9780141439518.",
        },
        Self {
            name: "index the year",
            code: "#[holobase]
pub struct Book {
    pub title: String,
    pub isbn: String,
    pub author: AuthorId,
    pub year: u16,
}

record_table!(
    u64, Book, pub Books, 1,
    indexes(unique isbn, many author,
            many year)
);",
            changed: &[11],
            outcome: Outcome::Refused(&[
                "<Books:1>record:indexed_set:[author:map,isbn:set] is now declared as <Books:1>record:indexed_set:[author:map,isbn:set",
                ",year:map",
                "], ",
                "opening with `reconcile` changes its indexes",
            ]),
            line: "It does not guess. Library::reconcile(path) adds the index and fills it.",
        },
        Self {
            name: "author: ReaderId",
            code: "#[holobase]
pub struct Book {
    pub title: String,
    pub isbn: String,
    pub author: ReaderId,
    pub year: u16,
}

record_table!(
    u64, Book, pub Books, 1,
    indexes(unique isbn, many author)
);",
            changed: &[4],
            outcome: Outcome::Opens { books: 2 },
            line: "The file has a u64 there, and no idea whose.",
        },
    ];
}
