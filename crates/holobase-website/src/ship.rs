use dioxus::prelude::*;

#[component]
pub fn Ship() -> Element {
    // Measured on 2026-12-26 at `f143120`: megabytes with holobase and with SQLite.
    const MEMORY: [(&str, f64, f64); 4] = [
        ("10,000 records read", 1.26, 0.97),
        ("100,000 records read", 11.12, 2.43),
        ("1,000,000 records read", 110.01, 2.43),
        ("The same, with a cache of 2\u{a0}MB each", 2.69, 2.43),
    ];
    const FIXED: [[&str; 3]; 4] = [
        ["Added to the binary", "1.8 MB", "1.8 MB"],
        ["Memory, just opened", "0.1 MB", "0.2 MB"],
        ["Crates in the binary", "20", "9"],
        ["Crates only for building", "21", "5"],
    ];

    rsx! {
        section { id: "ship", class: "part",
            div { class: "halves",
                h2 { "No C. More\u{a0}memory, if you let it." }
                p {
                    "holobase is one line in Cargo.toml, and Cargo builds all of it. SQLite is C. Most Rust programs compile it in, and then the build needs a C compiler, too, one for every system."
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
                        h4 { "SQLite" }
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
                    for (title, holobase, sqlite) in MEMORY {
                        div { class: "bars",
                            h4 { "{title}" }
                            span { "holobase" }
                            Bar { class: "ours", megabytes: holobase, longest: MEMORY[2].1 }
                            span { "SQLite" }
                            Bar { megabytes: sqlite, longest: MEMORY[2].1 }
                        }
                    }
                    p { class: "caption",
                        "holobase keeps what it has read, up to 1\u{a0}GB, unless you "
                        a { href: "#guide", "say less" }
                        ". Then it goes back to the file more often. SQLite keeps 2\u{a0}MB per connection, unless you say more."
                    }
                }
            }
            div { class: "halves",
                table { class: "fixed", aria_label: "What does not grow with the records",
                    thead {
                        tr {
                            th { scope: "col", "Fixed" }
                            th { scope: "col", "holobase" }
                            th { scope: "col", "SQLite" }
                        }
                    }
                    tbody {
                        for [what, holobase, sqlite] in FIXED {
                            tr {
                                th { scope: "row", "{what}" }
                                td { "{holobase}" }
                                td { "{sqlite}" }
                            }
                        }
                    }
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

#[component]
fn Bar(#[props(default)] class: &'static str, megabytes: f64, longest: f64) -> Element {
    let share = megabytes / longest;
    let decimals = if megabytes < 10.0 { 1 } else { 0 };

    rsx! {
        span { class: "bar {class}",
            span { aria_hidden: "true", style: "--share: {share:.3}" }
            "{megabytes:.decimals$} MB"
        }
    }
}
