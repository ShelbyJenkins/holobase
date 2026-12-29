use dioxus::prelude::*;

#[component]
pub fn Server() -> Element {
    const TERMS: [(&str, &str); 4] = [
        (
            "In Docker",
            "One container, yours. The file needs a volume.",
        ),
        ("Updates", "Come with your program."),
        (
            "Backups",
            "Close the program and copy the file. SQLite also has VACUUM INTO, which works while the program runs.",
        ),
        (
            "If it stops",
            "So has your program. After a crash, holobase reads every record at the next start. SQLite does not have to.",
        ),
    ];

    rsx! {
        section { id: "server", class: "part",
            div { class: "halves",
                hgroup {
                    h2 { "Embedded database" }
                    p { "There is no server." }
                }
                p {
                    "Like SQLite, holobase is a library. It runs inside your program and stops when it stops. A database server such as PostgreSQL is a program of its own. Somebody has to look after it, or be paid to."
                }
            }
            div { class: "halves",
                div { class: "stack snug",
                    h3 { "holobase and SQLite: inside your program" }
                    p { class: "address",
                        code { "library.redb" }
                        "a file"
                    }
                    p { class: "caption", "One address, one thing that has to be right." }
                }
                dl { class: "terms",
                    for (term, meaning) in TERMS {
                        div {
                            dt { "{term}" }
                            dd { "{meaning}" }
                        }
                    }
                }
            }
            p { class: "in-return",
                "What a server gives you: several computers share the data, many can write at once, and every user has rights of their own. holobase does none of that."
            }
        }
    }
}
