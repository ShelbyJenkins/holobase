use dioxus::prelude::*;

#[component]
pub fn Ship() -> Element {
    rsx! {
        section { id: "ship", class: "part",
            div { class: "halves",
                h2 { "Build, size and\u{a0}memory" }
                p {
                    "holobase is one line in Cargo.toml, and Cargo builds all of it. SQLite is C. Your build either compiles it, and needs a C compiler for every system, or takes a ready-made library, and has to bundle it where the system has none."
                }
            }
            div { class: "halves",
                div { class: "stack snug",
                    h3 { "The build" }
                    p {
                        "The same program on a Windows computer, checked for Linux:"
                        br {}
                        code { "cargo check --target x86_64-unknown-linux-gnu" }
                    }
                    div { class: "stack closer",
                        h4 { "holobase" }
                        div { class: "tried",
                            code { "holobase = \"0.1\"" }
                            code { "Finished" }
                        }
                    }
                    div { class: "stack closer",
                        h4 { "SQLite, compiled in" }
                        div { class: "tried",
                            code { "rusqlite = {{ version = \"0.44\", features = [\"bundled\"] }}" }
                            code { class: "failed",
                                "failed to find tool \"x86_64-linux-gnu-gcc\": program not found"
                            }
                        }
                    }
                }
                div { class: "stack snug",
                    h3 { "The memory" }
                    p {
                        "What a database keeps in memory, it does not read from the file again. How much it keeps is a setting. holobase keeps up to 1\u{a0}GB, unless you "
                        a { href: "#guide", "say less" }
                        ". SQLite keeps 2\u{a0}MB per connection, unless you say more, and leaves the rest to the system."
                    }
                    // Measured on 2026-12-26 at `f143120`, as the fixed sizes below.
                    Figures {
                        label: "Memory after reading a million records",
                        heading: "After 1,000,000 records read",
                        rows: &[
                            ["As they come: 1\u{a0}GB and 2\u{a0}MB", "110 MB", "2.4 MB"],
                            ["With 2\u{a0}MB each", "2.7 MB", "2.4 MB"],
                        ],
                    }
                    p { class: "quiet",
                        "The speeds in the benchmark were measured with 1\u{a0}GB for both."
                    }
                }
            }
            div { class: "halves",
                div { class: "stack snug",
                    h3 { "The file" }
                    // Measured on 2026-12-27 and 28 by `holobase-bench`.
                    Figures {
                        label: "The stored file",
                        heading: "100,000 records stored",
                        rows: &[
                            ["The file", "71\u{a0}MB", "32\u{a0}MB"],
                            ["For each record", "713 B", "324 B"],
                            ["Then compacted", "41\u{a0}MB", "23\u{a0}MB"],
                        ],
                    }
                }
                div { class: "stack close",
                    p { class: "quiet",
                        "From the "
                        a { href: "#benchmark", "benchmark" }
                        ": records of about 170 bytes of data with three indexes, after half of them were replaced."
                    }
                    p { class: "quiet",
                        code { "App::compact(path)" }
                        " shrinks a closed file, and writing grows it again. So it is for a file that is shipped, mostly read, or has lost many records. SQLite’s was shrunk with VACUUM."
                    }
                }
            }
            div { class: "halves",
                Figures {
                    label: "What does not grow with the records",
                    heading: "Fixed",
                    rows: &[
                        ["Added to the binary", "1.8 MB", "1.8 MB"],
                        ["Memory, just opened", "0.1 MB", "0.2 MB"],
                        ["Crates in the binary", "20", "9"],
                        ["Crates only for building", "21", "5"],
                    ],
                }
                div { class: "stack close",
                    p { class: "quiet",
                        "Measured on 64-bit Windows on 26\u{a0}December 2026, each time minus the same program without a database: one table with two indexes, 68 bytes of data per record, every record read once by id. Another table adds 0.5\u{a0}MB of code, or 0.1 with "
                        code { "lto = true" }
                        "."
                    }
                    p { class: "quiet",
                        "Without "
                        code { "bundled" }
                        ", SQLite is a ready-made library, and the binary grows by only 0.1\u{a0}MB. Macs, iPhones and many Linux systems have one. On Windows you ship it along. To finish a program for another system, both need a linker for it."
                    }
                }
            }
        }
    }
}

/// What it is, for holobase and for SQLite.
#[component]
fn Figures(
    label: &'static str,
    heading: &'static str,
    rows: &'static [[&'static str; 3]],
) -> Element {
    rsx! {
        table { aria_label: label,
            thead {
                tr {
                    th { scope: "col", "{heading}" }
                    th { scope: "col", "holobase" }
                    th { scope: "col", "SQLite" }
                }
            }
            tbody {
                for [what, holobase, sqlite] in rows {
                    tr {
                        th { scope: "row", "{what}" }
                        td { "{holobase}" }
                        td { "{sqlite}" }
                    }
                }
            }
        }
    }
}
