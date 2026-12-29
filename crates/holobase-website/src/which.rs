use crate::case::*;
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
            div { id: "speed", class: "halves ruled",
                h3 { "Speed by use" }
                div { class: "stack close",
                    p {
                        "Lookups are faster, 1.3 to 3 times. A commit costs more: 0.83\u{a0}ms against 0.33. So it depends on how often your program commits."
                    }
                    p {
                        "In an app with one user, you will not notice the difference: a lookup takes microseconds, a commit less than a millisecond. Speed is an argument for servers."
                    }
                }
            }
            div { class: "halves",
                div { class: "stack close",
                    h4 { "Programs" }
                    Speeds { uses: &Use::PROGRAMS }
                }
                div { class: "stack close",
                    h4 { "AI tools" }
                    p { class: "quiet",
                        "A model call takes a second or more, the database a millisecond at most. So speed rarely decides here."
                    }
                    Speeds { uses: &Use::AI_TOOLS }
                }
            }
            p { class: "quiet",
                "Each line is one step from the "
                a { href: "#benchmark", "benchmark" }
                ", on 100,000 records. It is not a whole program. SQLite ran in WAL mode with synchronous=FULL. With its file mapped into memory, the 21 times become 9."
            }
            div { class: "halves ruled",
                div { class: "reasons ours",
                    h3 { "Take holobase for" }
                    ul {
                        Reason { name: "Data made of structs, enums and lists",
                            "They stay what they are in Rust, as keys too."
                        }
                        Reason { name: "A program that is never finished",
                            "A renamed field, a wrong id or a missing index does not compile. Old files need a "
                            a { href: "#versions", "new version" }
                            ", though."
                        }
                        Reason { name: "Code that an agent writes",
                            "The same errors stop its mistakes before the program runs."
                        }
                        Reason { name: "One program for many systems",
                            "No C compiler to set up and no library to bundle for each of them."
                        }
                    }
                }
                div { class: "reasons",
                    h3 { "Take SQLite for" }
                    ul {
                        Reason { name: "Advanced queries",
                            "Joins, sums, and queries built at run time. holobase has no query language, only lookups and ranges."
                        }
                        Reason { name: "Searching text",
                            "SQLite has full-text search built in. With holobase you add a search library, and then two things need love and care."
                        }
                        Reason { name: "A file that others open",
                            "Other programs, other languages, ready-made tools, all at the same time. holobase lets one program in, so agents that run as separate programs cannot share its file."
                        }
                        Reason { name: "Data that has to outlive you",
                            "SQLite still reads files from 2004 and plans to be here in 2050. holobase is version 0.1, and its file format can still change."
                        }
                        Reason { name: "Very little disk space",
                            "A holobase file is "
                            a { href: "#ship", "about twice as large" }
                            ": 71\u{a0}MB against 32 for 100,000 records, or 41 against 23 when both are compacted. Both are small, so this rarely decides."
                        }
                    }
                }
            }
        }
    }
}

/// How fast each step of each use is, next to SQLite.
#[component]
fn Speeds(uses: &'static [Use]) -> Element {
    rsx! {
        div { class: "speeds",
            div { class: "scale gauge", aria_hidden: "true",
                div {
                    Scale { worse: "slower", better: "faster" }
                }
                span { "holobase is" }
            }
            ul {
                for Use { name, steps, note } in uses {
                    li {
                        strong { "{name}" }
                        for step in *steps {
                            Speed { step }
                        }
                        if let Some(note) = note {
                            p { class: "quiet", "{note}" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Speed(step: &'static Step) -> Element {
    let case = Case::all()
        .find(|case| case.name == step.case)
        .expect("a step is a case of the benchmark");
    let sqlite = case
        .taken_by(Other::Sqlite)
        .expect("SQLite took every case");
    // A commit is said in milliseconds, as the text above says it.
    let show = |nanoseconds| match nanoseconds {
        100_000.. => format!("{:.2} ms", f64::from(nanoseconds) / 1e6),
        _ => case.unit.show(nanoseconds),
    };

    rsx! {
        div { class: "step",
            div { "{step.what}" }
            div { class: "gauge",
                Track { times: sqlite.times }
                span { "{sqlite.result(case.unit)}" }
            }
            div { class: "times",
                "holobase {show(case.holobase)}, SQLite {show(sqlite.amount)}"
                if step.each {
                    " for each"
                }
            }
        }
    }
}

#[component]
fn Reason(name: &'static str, children: Element) -> Element {
    rsx! {
        li {
            strong { "{name}" }
            {children}
        }
    }
}

/// What somebody builds, and the steps of it that the benchmark has measured.
#[derive(PartialEq)]
struct Use {
    name: &'static str,
    steps: &'static [Step],
    note: Option<&'static str>,
}

#[derive(PartialEq)]
struct Step {
    what: &'static str,
    /// The name of the case.
    case: &'static str,
    /// Whether its times are for one of many records.
    each: bool,
}

impl Use {
    const PROGRAMS: [Self; 6] = [
        Self {
            name: "A catalogue",
            steps: &[
                Step::one("Gets a book by its number", "get: whole record by id"),
                Step::one(
                    "Gets it by its isbn, a unique index",
                    "get: whole record by unique index",
                ),
            ],
            note: None,
        },
        Self {
            name: "A chat app",
            steps: &[
                Step::one(
                    "Opens a channel: the newest 50 messages",
                    "list: newest 50 of a channel",
                ),
                Step::one(
                    "Sends a message: a commit of its own",
                    "insert: commit of 1 record with 3 indexes",
                ),
            ],
            note: None,
        },
        Self {
            name: "A game server",
            steps: &[
                Step::one(
                    "Four threads get players while a fifth saves",
                    "threads: get by id, 4 threads beside a writer",
                ),
                Step::each(
                    "Changes 1,000 players in one commit",
                    "change: one indexed field, 1000 per commit",
                ),
            ],
            note: None,
        },
        Self {
            name: "A command-line tool",
            steps: &[Step::one(
                "Opens the file, gets one record, quits",
                "file: open, get one record, close",
            )],
            note: None,
        },
        Self {
            name: "A bulk import",
            steps: &[Step::each(
                "Loads 100,000 records with 3 indexes",
                "load: record with 3 indexes",
            )],
            note: None,
        },
        Self {
            name: "A report",
            steps: &[
                Step::each("Reads every record whole", "scan: every field, per user"),
                Step::each(
                    "Adds up one field of every record",
                    "scan: sum of one field, per user",
                ),
            ],
            note: Some("SQLite can sum a column itself."),
        },
    ];

    const AI_TOOLS: [Self; 4] = [
        Self {
            name: "A store that many agents share",
            steps: &[Step::one(
                "Four read while a fifth writes",
                "threads: get by id, 4 threads beside a writer",
            )],
            note: Some("One server has to own the file, because holobase lets one program in."),
        },
        Self {
            name: "Memory, or a conversation log",
            steps: &[
                Step::one(
                    "Reads the newest 50 entries",
                    "list: newest 50 of a channel",
                ),
                Step::one(
                    "Saves each entry in a commit of its own",
                    "insert: commit of 1 record with 3 indexes",
                ),
            ],
            note: None,
        },
        Self {
            name: "Retrieval",
            steps: &[
                Step::each(
                    "Gets the records that a search found",
                    "get: whole record by id",
                ),
                Step::each("Gets only one field of each", "get: one field by id"),
            ],
            note: Some("The search itself is not in holobase: no text search, no vectors."),
        },
        Self {
            name: "A cache keyed by a hash",
            steps: &[Step::each(
                "Fills it with small records under 32-byte keys",
                "load: small record with a random 32-byte key",
            )],
            note: None,
        },
    ];
}

impl Step {
    const fn one(what: &'static str, case: &'static str) -> Self {
        Self {
            what,
            case,
            each: false,
        }
    }

    const fn each(what: &'static str, case: &'static str) -> Self {
        Self {
            what,
            case,
            each: true,
        }
    }
}
