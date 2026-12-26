use crate::scene::*;
use dioxus::prelude::*;

#[component]
pub fn Desk() -> Element {
    let mut at = use_signal(|| 0);
    let Step {
        scene,
        code,
        answer,
        caption,
        button,
    } = Step::ALL[at()];

    rsx! {
        section { class: "part",
            div { class: "grid",
                h2 { class: "all", "Put somebody at the desk." }
                div { class: "right stack",
                    p { "holobase is the desk. You name the boards once, next to the struct:" }
                    pre {
                        "record_table!(\n    u64, Book, pub Books, 1,\n    "
                        strong { class: "marked", "indexes(unique isbn, many author)" }
                        "\n);"
                    }
                    p {
                        code { "unique" }
                        ": one book per isbn. "
                        code { "many" }
                        ": an author may have several. From now on, every write keeps both boards right, or it changes nothing."
                    }
                }
                div { class: "left tall",
                    Picture { scene }
                }
                div { class: "right stack at-end",
                    div { class: "called",
                        code { "{code}" }
                        if let Some(answer) = answer {
                            code { class: "answer", "{answer}" }
                        }
                    }
                    p { class: "caption", aria_live: "polite", "{caption}" }
                    button {
                        r#type: "button",
                        onclick: move |_| at.set((at() + 1) % Step::ALL.len()),
                        "{button}"
                    }
                    p { class: "after-button",
                        "SQLite keeps its indexes right too. Here the row is your struct, a query is a function call, and there is no SQL text to get wrong."
                    }
                }
            }
            div { class: "halves second-story",
                div { class: "stack close",
                    h3 { "Some mistakes do not reach the hotel." }
                    p { "The compiler stops them at home." }
                }
                div { class: "stack close",
                    pre {
                        "read.books.author().get(&ReaderId(7))?\n"
                        strong { "expected `&AuthorId`, found `&ReaderId`" }
                    }
                    pre {
                        "indexes(isbn, many author)\n"
                        strong {
                            "error: write `unique` before the field if no two records may have the same value, or `many` if they may"
                        }
                    }
                }
            }
        }
    }
}

/// The same story with holobase.
struct Step {
    scene: Scene,
    code: &'static str,
    answer: Option<&'static str>,
    caption: &'static str,
    button: &'static str,
}

impl Step {
    const ALL: [Self; 4] = [
        Self {
            scene: Scene::In,
            code: "tx.books.insert(&3, &jane_eyre)?;",
            answer: None,
            caption: "One call. One room, and one entry on each board.",
            button: "Check in Villette with Jane Eyre's isbn",
        },
        Self {
            scene: Scene::Refused,
            code: "tx.books.insert(&4, &villette)?;",
            answer: Some("another record already has this isbn"),
            caption: "Refused. No room, and nothing on the boards.",
            button: "Check out Pride and Prejudice",
        },
        Self {
            scene: Scene::Out,
            code: "tx.books.remove(&1)?;",
            answer: None,
            caption: "The same checkout as before. This time both boards know.",
            button: "Ask for 9780141439518",
        },
        Self {
            scene: Scene::Asked,
            code: r#"read.books.isbn().get("9780141439518")?"#,
            answer: Some("None"),
            caption: "Not here. This time he is told at the desk.",
            button: "Start again",
        },
    ];
}
