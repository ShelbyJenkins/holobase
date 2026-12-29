use dioxus::prelude::*;

#[component]
pub fn Question() -> Element {
    const DECLARED: &str = "#[holobase(newtype)]
pub struct AuthorId(pub u64);

#[holobase]
pub struct Book {
    pub title: String,
    pub isbn: String,
    pub author: AuthorId,
    pub year: u16,
}";

    let mut at = use_signal(|| 0);
    let now = &Mistake::ALL[at()];

    rsx! {
        section { id: "question", class: "part",
            div { class: "grid titled",
                hgroup { class: "all",
                    h2 { "Compile-time safety" }
                    p { "Some questions do not compile." }
                }
                p { class: "right",
                    "A query is a Rust call. The compiler reads it before the database does."
                }
                pre { class: "left tall", "{DECLARED}" }
                div { class: "right stack close",
                    h3 { "These compile." }
                    div { class: "listing",
                        code { r#"read.books.isbn().get("9780141439518")?"# }
                        code { class: "answer", "1, Pride and Prejudice" }
                        code { class: "second", "read.books.author().get(&AuthorId(7))?" }
                        code { class: "answer", "1, Pride and Prejudice\n2, Emma" }
                    }
                }
            }
            div { class: "stack",
                div { class: "titled-choices",
                    h3 { "These do not." }
                    div { class: "choices",
                        for (i, mistake) in Mistake::ALL.iter().enumerate() {
                            button {
                                r#type: "button",
                                aria_pressed: i == at(),
                                onclick: move |_| at.set(i),
                                "{mistake.name}"
                            }
                        }
                    }
                }
                div { class: "halves", aria_live: "polite",
                    for (title, answered) in [
                        ("SQLite answers.", &now.sqlite),
                        ("With holobase, the compiler answers.", &now.holobase),
                    ]
                    {
                        div { class: "stack close",
                            h4 { "{title}" }
                            pre {
                                code { class: "block", "{answered.question}" }
                                code { class: "block answer", "{answered.answer}" }
                            }
                            p { class: "caption", "{answered.line}" }
                        }
                    }
                }
            }
        }
    }
}

/// A question that is wrong, and what each side says to it.
struct Mistake {
    name: &'static str,
    sqlite: Answered,
    holobase: Answered,
}

struct Answered {
    question: &'static str,
    answer: &'static str,
    line: &'static str,
}

impl Mistake {
    const ALL: [Self; 2] = [
        Self {
            name: "The wrong id",
            sqlite: Answered {
                question: "SELECT title FROM books\nWHERE author = 7 -- a reader's id",
                answer: "Pride and Prejudice\nEmma",
                line: "Two books by author 7. You had the id of reader 7.",
            },
            holobase: Answered {
                question: "let reader = ReaderId(7);\nread.books.author().get(&reader)?",
                answer: "expected `&AuthorId`, found `&ReaderId`",
                line: "In the file, both are a 7. In your program, they are not.",
            },
        },
        Self {
            name: "No index",
            sqlite: Answered {
                question: "SELECT id FROM books\nWHERE title = 'Emma'",
                answer: "2",
                line: "Right, and it read every book to find out.",
            },
            holobase: Answered {
                question: r#"read.books.title().get("Emma")?"#,
                answer: "no method named `title` found for struct `BooksReader<1>`",
                line: "You can still read every book, but then you write the loop.",
            },
        },
    ];
}
