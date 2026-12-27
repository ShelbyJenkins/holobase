use dioxus::prelude::*;

#[component]
pub fn Server() -> Element {
    rsx! {
        section { id: "server", class: "part",
            div { class: "halves",
                h2 { "There is no server." }
                p {
                    "holobase and SQLite are libraries. They run inside your program and stop when it stops. PostgreSQL is a program of its own. Somebody has to look after it, or be paid to."
                }
            }
            div { class: "halves",
                div { class: "stack snug",
                    h3 { "Inside your program" }
                    Terms { class: "address", terms: &[("library.redb", "a file")] }
                    p { class: "caption", "One address, one thing that has to be right." }
                    Terms {
                        class: "later",
                        terms: &[
                            ("In Docker", "One container, yours. The file needs a volume."),
                            ("Updates", "Come with your program."),
                            (
                                "Backups",
                                "Close the program and copy the file. SQLite also has VACUUM INTO, which works while the program runs.",
                            ),
                            (
                                "If it stops",
                                "So has your program. After a crash, holobase reads every record at the next start. SQLite does not have to.",
                            ),
                        ],
                    }
                }
                div { class: "stack snug",
                    h3 { "Next to your program" }
                    Terms {
                        class: "address",
                        terms: &[
                            ("postgresql://", "a server that is running"),
                            ("app", "a user"),
                            (":password", "a better password"),
                            ("@localhost", "a computer"),
                            (":5432", "a port"),
                            ("/library", "a database"),
                        ],
                    }
                    p { class: "caption",
                        "One address, up to six things that have to be right. Docker can set them up. Then somebody sets up Docker."
                    }
                    Terms {
                        class: "later",
                        terms: &[
                            ("In Docker", "Two containers. Yours has to find the other one and wait for it."),
                            (
                                "Updates",
                                "A job of their own. A major version is supported for five years, then the data has to be upgraded, too.",
                            ),
                            ("Backups", "With pg_dump, while it runs."),
                            ("If it stops", "Your program has to notice, wait and connect again."),
                        ],
                    }
                }
            }
            p { class: "in-return",
                "What you get for it: several computers share the data, many can write at once, and every user has rights of their own. holobase does none of that."
            }
        }
    }
}

#[component]
fn Terms(class: &'static str, terms: &'static [(&'static str, &'static str)]) -> Element {
    rsx! {
        dl { class,
            for (term, meaning) in terms {
                div {
                    dt { "{term}" }
                    dd { "{meaning}" }
                }
            }
        }
    }
}
