use crate::scene::*;
use dioxus::prelude::*;

#[component]
pub fn WrongRoom() -> Element {
    let mut at = use_signal(|| 0);
    let Step {
        scene,
        caption,
        button,
    } = Step::ALL[at()];

    rsx! {
        section { class: "part first-part grid",
            h1 { class: "all", "Make Redb a DB." }
            div { class: "right stack",
                p { class: "hook",
                    "Gets a record "
                    a { href: "#inspection", "1.4 to 20 times faster" }
                    " than SQLite."
                    br {}
                    "No C dependency."
                    br {}
                    code { "cargo add holobase" }
                }
                p {
                    "holobase is a typed database layer for Rust. Your structs and their indexes live in one file, on top of redb, a key-value store. No server and "
                    a { href: "#not-here", "no SQL" }
                    "."
                }
            }
            div { class: "left tall",
                Picture { scene }
            }
            div { class: "right stack at-end",
                p { class: "caption", aria_live: "polite", "{caption}" }
                button {
                    r#type: "button",
                    onclick: move |_| at.set((at() + 1) % Step::ALL.len()),
                    "{button}"
                }
                p { class: "after-button", "This is redb on its own:" }
                pre {
                    "books.remove(1)?;\n"
                    s { "by_isbn.remove(\"9780141439518\")?;" }
                    "  "
                    strong { class: "note", "forgotten" }
                }
                p {
                    "No warning, no error. redb removed the book it was told to remove. The board is an index, a second table, and keeping it right was your job."
                }
            }
        }
    }
}

/// The story without holobase. The visitor goes through it with one button, in a circle.
struct Step {
    scene: Scene,
    caption: &'static str,
    button: &'static str,
}

impl Step {
    const ALL: [Self; 3] = [
        Self {
            scene: Scene::Wrong,
            caption: "He asked for 9780141439518. The board said room 1.",
            button: "What happened?",
        },
        Self {
            scene: Scene::Before,
            caption: "Two books, and a board that says where each isbn sleeps.",
            button: "Remove book 1",
        },
        Self {
            scene: Scene::Left,
            caption: "Book 1 leaves. Nobody tells the board.",
            button: "Ask for 9780141439518",
        },
    ];
}
