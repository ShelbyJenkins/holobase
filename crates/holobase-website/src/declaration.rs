use dioxus::prelude::*;

#[component]
pub fn Declaration() -> Element {
    let mut at = use_signal(|| 0);
    let now = &Edit::ALL[at()];

    rsx! {
        section { class: "part",
            div { class: "halves",
                h2 { "The file remembers the struct." }
                p { "Your program changes. The file does not. Edit the struct, then open the old file:" }
            }
            div { class: "halves",
                div { class: "stack",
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
                        for (i, line) in Edit::DECLARED.into_iter().enumerate() {
                            code { class: if now.changed(i).is_some() { "marked" },
                                "{now.changed(i).unwrap_or(line)}\n"
                            }
                        }
                    }
                }
                div {
                    class: "stack",
                    aria_live: "polite",
                    aria_atomic: "true",
                    match &now.outcome {
                        Outcome::Opens { books } => rsx! {
                            p { class: "badge", "Opens. {books} books." }
                        },
                        Outcome::Refused(Difference { before, stored, declared, after }) => {
                            rsx! {
                                p { class: "badge refused", "Refused" }
                                p { class: "message",
                                    "a stored table differs from its declaration: <Books:1>record:indexed_set:[author:map,isbn:set] has key type u64 and value type <{before}"
                                    strong { "{stored}" }
                                    "{after}, but was opened with key type u64 and value type <{before}"
                                    strong { "{declared}" }
                                    "{after}"
                                }
                            }
                        }
                    }
                    p { class: "caption", "{now.line}" }
                }
            }
            p { class: "narrow",
                "The 1 in "
                code { "record_table!" }
                " is the version. To change the struct, keep the old one and its table. Declare the new ones beside them, with new names and version\u{a0}2, and copy the books over in one write. Nothing moves them for you."
            }
        }
    }
}

/// A change to the declaration, and what the old file says to it.
struct Edit {
    name: &'static str,
    /// The lines that differ from [`Edit::DECLARED`].
    lines: &'static [(usize, &'static str)],
    outcome: Outcome,
    line: &'static str,
}

enum Outcome {
    Opens { books: u8 },
    Refused(Difference),
}

/// The value types in the message: what the file has, what the program has, and what is the
/// same around it. The last part holds the `>` too, because `rsx!` misreads `{after}>`.
struct Difference {
    before: &'static str,
    stored: &'static str,
    declared: &'static str,
    after: &'static str,
}

impl Edit {
    const DECLARED: [&str; 11] = [
        "#[holobase]",
        "pub struct Book {",
        "    pub title: String,",
        "    pub isbn: String,",
        "    pub author: AuthorId,",
        "    pub year: u16,",
        "}",
        "",
        "record_table!(",
        "    u64, Book, pub Books, 1, …",
        ");",
    ];

    const ALL: [Self; 4] = [
        Self {
            name: "year: u32",
            lines: &[(5, "    pub year: u32,")],
            outcome: Outcome::Refused(Difference {
                before: "(title:string),(isbn:string),(author:u64),(year:",
                stored: "u16",
                declared: "u32",
                after: ")>",
            }),
            line: "That is a long way to say that u16 is not\u{a0}u32. Without the check, the year would be 118816768.",
        },
        Self {
            name: "swap title and isbn",
            lines: &[(2, "    pub isbn: String,"), (3, "    pub title: String,")],
            outcome: Outcome::Refused(Difference {
                before: "",
                stored: "(title:string),(isbn:string)",
                declared: "(isbn:string),(title:string)",
                after: ",(author:u64),(year:u16)>",
            }),
            line: "Without the check, the title would be 9780141439518.",
        },
        Self {
            name: "rename Book",
            lines: &[
                (1, "pub struct Novel {"),
                (9, "    u64, Novel, pub Books, 1, …"),
            ],
            outcome: Outcome::Opens { books: 2 },
            line: "The file does not mind what you call them.",
        },
        Self {
            name: "rename the table",
            lines: &[(9, "    u64, Book, pub Tomes, 1, …")],
            outcome: Outcome::Opens { books: 0 },
            line: "A new name is a new, empty table. The books are still under the old one.",
        },
    ];

    fn changed(&self, at: usize) -> Option<&'static str> {
        self.lines
            .iter()
            .find(|(line, _)| *line == at)
            .map(|(_, text)| *text)
    }
}
