use crate::scene::*;
use dioxus::prelude::*;

#[component]
pub fn Benchmark() -> Element {
    // What `holobase-bench` measured on 2026-12-25 at `f04c68d`, the middle of three runs: the
    // case, holobase, SQLite, how holobase does, and the lowest and highest ratio of the runs.
    #[rustfmt::skip]
    const READS: [[&str; 5]; 10] = [
        ["get: whole record by id", "439 ns", "652 ns", "1.49 times faster", "1.42 to 1.60"],
        ["get: one field by id", "276 ns", "389 ns", "1.44 times faster", "1.37 to 1.71"],
        ["get: whole record, a transaction each", "1.10 µs", "3.25 µs", "3.03 times faster", "2.93 to 3.10"],
        ["get: whole record by unique index", "850 ns", "1.23 µs", "1.41 times faster", "1.38 to 1.44"],
        ["list: scores of a team of 100", "26.21 µs", "28.38 µs", "about the same", "1.03 to 1.23 times faster"],
        ["list: newest 20 by index", "6.74 µs", "6.54 µs", "about the same", "1.02 to 1.04 times slower"],
        ["list: newest 50 of a channel", "5.58 µs", "6.59 µs", "1.19 times faster", "1.16 to 1.31"],
        ["scan: every field, per user", "82 ns", "159 ns", "1.94 times faster", "1.92 to 1.97"],
        ["scan: sum of one field, per user", "56 ns", "34 ns", "1.69 times slower", "1.49 to 1.76"],
        ["threads: get by id, 4 threads beside a writer", "132 ns", "2.70 µs", "20.90 times faster", "20.51 to 24.92"],
    ];
    #[rustfmt::skip]
    const WRITES: [[&str; 5]; 10] = [
        ["insert: commit of 1 record with 3 indexes", "924.53 µs", "362.84 µs", "2.55 times slower", "2.46 to 2.58"],
        ["insert: bytes written by such a commit", "66.6 kB", "24.7 kB", "2.70 times larger", "2.70 to 2.70"],
        ["load: record with 3 indexes", "4.03 µs", "2.53 µs", "1.59 times slower", "1.55 to 1.61"],
        ["load: small record with a random 32-\u{2060}byte key", "816 ns", "825 ns", "about the same", "1.00 to 1.02 times faster"],
        ["change: one indexed field, 1000 per commit", "25.59 µs", "42.89 µs", "1.68 times faster", "1.68 to 1.69"],
        ["remove: record with 3 indexes, 1000 per commit", "36.78 µs", "71.55 µs", "2.04 times faster", "1.95 to 2.21"],
        ["file: open, get one record, close", "5.73 ms", "1.70 ms", "3.61 times slower", "3.32 to 4.72"],
        ["file: open after a crash, get one record", "67.35 ms", "2.00 ms", "33.79 times slower", "27.33 to 33.92"],
        ["file: open and add an index, per record", "1.67 µs", "468 ns", "3.49 times slower", "3.48 to 3.58"],
        ["file: size per record after replacing half of them", "890 B", "322 B", "2.76 times larger", "2.76 to 2.76"],
    ];

    rsx! {
        section { id: "inspection", class: "part",
            div { class: "halves",
                div { class: "stack",
                    h2 { "The inspector has been." }
                    p {
                        "Against SQLite: worse in 8, about the same in 3, better in 9. Same records, same promise: a commit is on the disk when it returns."
                    }
                }
                Picture { scene: Scene::Inspected }
            }
            div { class: "halves",
                for (label, cases) in [
                    ("Get, list, scan and threads", READS),
                    ("Insert, load, change, remove and file", WRITES),
                ]
                {
                    table { class: "cases", aria_label: label,
                        thead {
                            tr {
                                th { scope: "col", "case" }
                                th { scope: "col", "holobase" }
                                th { scope: "col", "SQLite" }
                                th { scope: "col", "holobase is" }
                            }
                        }
                        tbody {
                            for [case, holobase, sqlite, ratio, runs] in cases {
                                tr {
                                    th { scope: "row", "{case}" }
                                    td { "{holobase}" }
                                    td { "{sqlite}" }
                                    td {
                                        "{ratio}"
                                        br {}
                                        "({runs})"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "halves",
                h3 { "Known before the visit, and not in our favour" }
                ul { class: "stack close",
                    li { "SQLite can sum a column itself. With holobase your program does the adding." }
                    li {
                        "After a crash, or any end that does not close the file, the next open reads every record. SQLite reads only its log. redb has a setting for this that makes commits slower. holobase does not use it."
                    }
                    li {
                        "A holobase file doubles when it is full, so it can be 2 to 3 times as large as SQLite’s. redb can compact a file. holobase has no function for it."
                    }
                }
            }
            div { class: "halves",
                h3 { "What the inspector did" }
                div { class: "stack close",
                    p {
                        "He took 100,000 records, for the file size 20,000. Both databases could keep up to 1\u{a0}GB in memory, so everything fit. It was one quiet computer with Windows 11, on 25 December 2026. redb was 5.0.1. SQLite was 3.55.0, in WAL mode with synchronous=FULL."
                    }
                    p {
                        "Every number is the middle of three visits, and the brackets hold the lowest and the highest ratio of the three. The ratio is taken in every round, so it is not exactly one time divided by the other. Within 10% counts as about the same."
                    }
                    p {
                        "SQLite has faster settings. Locked to one program, it needs 1.79 µs for a transaction each: holobase is then 1.71 times faster, not 3.03. With its file mapped into memory, it needs 1.14 µs beside a writer: 8.75 times faster, not 20.90."
                    }
                    p {
                        "He did not look at memory use, at files larger than the memory, or at several threads that write at once."
                    }
                }
            }
        }
    }
}
