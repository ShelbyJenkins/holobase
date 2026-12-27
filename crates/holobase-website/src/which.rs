use dioxus::prelude::*;

#[component]
pub fn Which() -> Element {
    rsx! {
        section { id: "which", class: "part",
            div { class: "halves",
                h2 { "holobase or SQLite?" }
                p {
                    "holobase is for one Rust program that knows its questions. SQLite is for everyone else. It is very good."
                }
            }
            div { class: "halves",
                div { class: "uses ours",
                    h3 { "Take holobase for" }
                    ul {
                        Use { name: "A game server",
                            "Four threads fetch players while a fifth one saves: 20 times faster in the test."
                        }
                        Use { name: "A catalogue",
                            "Fetched by number or by isbn all day, changed now and then. Lookups are 1.4 to 3 times faster."
                        }
                        Use { name: "Data made of structs, enums and lists",
                            "They stay what they are in Rust, as keys too."
                        }
                        Use { name: "A program that is never finished",
                            "A renamed field, a wrong id or a missing index does not compile. Old files need a "
                            a { href: "#versions", "new version" }
                            ", though."
                        }
                        Use { name: "One program for many systems",
                            "No C compiler to set up for each of them."
                        }
                    }
                }
                div { class: "uses",
                    h3 { "Take SQLite for" }
                    ul {
                        Use { name: "A report",
                            "Joins, sums, and questions nobody had when the program was written."
                        }
                        Use { name: "Searching text",
                            "SQLite has full-text search built in. With holobase you add a search library, and then two things need love and care."
                        }
                        Use { name: "A file that others open",
                            "Other programs, other languages, ready-made tools, all at the same time. holobase lets one program in."
                        }
                        Use { name: "Many small saves",
                            "One record per commit takes SQLite 0.36\u{a0}ms and holobase 0.92."
                        }
                        Use { name: "A small device",
                            "SQLite’s file is smaller. holobase’s can be "
                            a { href: "#inspection", "2 to 3 times as large" }
                            "."
                        }
                        Use { name: "Data that has to outlive you",
                            "SQLite still reads files from 2004 and plans to be here in 2050. holobase is version 0.1, and its file format can still change."
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Use(name: &'static str, children: Element) -> Element {
    rsx! {
        li {
            strong { "{name}" }
            {children}
        }
    }
}
