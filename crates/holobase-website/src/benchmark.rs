use crate::case::*;
use dioxus::prelude::*;

#[component]
pub fn Benchmark() -> Element {
    // Says each time that a link leads here.
    const ARRIVALS: &str = r##"
    const here = () => location.hash === "#benchmark" && dioxus.send(null);
    addEventListener("hashchange", here);
    document.addEventListener("click", (event) => {
        if (event.target.closest('a[href="#benchmark"]')) dioxus.send(null);
    });
    here();
    await new Promise(() => {});
"##;

    let mut open = use_signal(|| false);
    let mut other = use_signal(|| Other::Sqlite);
    let mut view = use_signal(|| View::Chart);
    let mut tapped = use_signal(|| None);
    use_future(move || async move {
        let mut arrivals = document::eval(ARRIVALS);
        while arrivals.recv::<()>().await.is_ok() {
            open.set(true);
        }
    });

    let count = |verdict| {
        Case::all()
            .filter_map(|case| case.taken_by(other()))
            .filter(|taken| taken.verdict() == verdict)
            .count()
    };
    let [worse, same, better] = [Verdict::Worse, Verdict::Same, Verdict::Better].map(count);
    let cases = if worse == 1 { "case" } else { "cases" };
    let left_out = Case::all().count() - worse - same - better;
    assert!(left_out <= 1, "the summary knows one case at most");

    rsx! {
        section { id: "benchmark", class: "part continued",
            div { class: "halves ruled centered",
                div { class: "stack closer",
                    h3 { "Benchmark" }
                    p { aria_live: "polite",
                        "Against {other().name()}, holobase is worse in {worse} {cases}, about the same in {same} and better in {better}."
                        if left_out == 1 {
                            " One case is left out."
                        }
                        " Same records, same promise: a commit is on the disk when it returns."
                    }
                }
                div { class: "stack close",
                    button {
                        r#type: "button",
                        aria_expanded: open(),
                        onclick: move |_| open.toggle(),
                        if open() {
                            "Hide the 19 cases"
                        } else {
                            "Show the 19 cases"
                        }
                    }
                    p { class: "quiet",
                        "Every case with its times, against SQLite and against redb without holobase."
                    }
                }
            }
            div { class: "unfolded", hidden: !open(),
                div { class: "titled-choices",
                    div {
                        class: "choices roomy",
                        role: "group",
                        aria_label: "Compared with",
                        for choice in Other::ALL {
                            button {
                                r#type: "button",
                                aria_pressed: choice == other(),
                                onclick: move |_| {
                                    other.set(choice);
                                    tapped.set(None);
                                },
                                "{choice.name()}"
                            }
                        }
                    }
                    p { class: "quiet",
                        match other() {
                            Other::Sqlite => "SQLite 3.55.0 in WAL mode, with synchronous=FULL.",
                            Other::Rkyv => {
                                "redb by hand, with the same tables and indexes. rkyv reads a record in place, after a check of all of its bytes."
                            }
                            Other::Bincode => {
                                "redb by hand, with the same tables and indexes. bincode decodes the whole record on every read."
                            }
                        }
                    }
                }
                div { class: "titled-choices",
                    div {
                        class: "choices roomy",
                        role: "group",
                        aria_label: "Shown as",
                        for (name, choice) in [("Chart", View::Chart), ("Table", View::Table)] {
                            button {
                                r#type: "button",
                                aria_pressed: choice == view(),
                                onclick: move |_| view.set(choice),
                                "{name}"
                            }
                        }
                    }
                    p { class: "quiet", aria_live: "polite",
                        match view() {
                            View::Chart => {
                                "Tap a case for its times. The scale is logarithmic, so that 1.3 times and 21 times fit into one picture."
                            }
                            View::Table => "The same 19 cases as numbers.",
                        }
                    }
                }
                div { class: "halves",
                    for (label, cases) in [
                        ("Get, list, scan and threads", &Case::READS[..]),
                        ("Insert, load, change, remove and file", &Case::WRITES[..]),
                    ]
                    {
                        match view() {
                            View::Chart => rsx! {
                                Chart {
                                    label,
                                    cases,
                                    other: other(),
                                    tapped,
                                }
                            },
                            View::Table => rsx! {
                                Table { label, cases, other: other() }
                            },
                        }
                    }
                }
                div { class: "halves",
                    h4 { "Where holobase loses" }
                    ul { class: "stack close",
                        li {
                            "SQLite can sum a column itself. With holobase your program does the adding."
                        }
                        li {
                            "A holobase file doubles when it is full. In the benchmark it was 2.2 times as large as SQLite’s. Compacted, it is still 1.8 times as large."
                        }
                        li {
                            "Against redb by hand, a whole record in a transaction of its own takes 1.2 times as long. So does the newest 50 of a channel against bincode."
                        }
                    }
                }
                div { class: "halves",
                    h4 { "How it was measured" }
                    div { class: "stack close",
                        p {
                            "Each case ran on 100,000 records. Every set-up could keep up to 1\u{a0}GB in memory, so everything fit. It was one quiet computer with Windows 11, on 27 December 2026. redb was 5.0.1, rkyv 0.8.18 and bincode 1.3.3. SQLite was 3.55.0, in WAL mode with synchronous=FULL."
                        }
                        p {
                            "redb by hand is redb without holobase: its own key types, and the indexes as tables that the program keeps up to date."
                        }
                        p {
                            "Every number is the middle of three runs. A case that you tap shows the lowest and the highest of the three, where they differ. The ratio is taken in every round, so it is not exactly one time divided by the other. Within 10% counts as about the same."
                        }
                        p {
                            "SQLite has faster settings. Locked to one program, it needs 1.74 µs for a transaction each: holobase is then 1.6 times faster, not 3.0. With its file mapped into memory, it needs 1.12 µs beside a writer: 9 times faster, not 21."
                        }
                        p {
                            "Not measured: memory use, files larger than the memory, and several threads that write at once."
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Chart,
    Table,
}

/// A bar for each case. The one that is tapped shows its times, too.
#[component]
fn Chart(
    label: &'static str,
    cases: &'static [Case],
    other: Other,
    tapped: Signal<Option<&'static str>>,
) -> Element {
    rsx! {
        div { role: "group", aria_label: label,
            div { class: "scale", aria_hidden: "true",
                Scale { worse: "holobase is worse", better: "holobase is better" }
            }
            for case in cases {
                button {
                    r#type: "button",
                    class: "case",
                    aria_expanded: tapped() == Some(case.name),
                    onclick: move |_| {
                        let closed = tapped() != Some(case.name);
                        tapped.set(closed.then_some(case.name));
                    },
                    span { class: "ends",
                        span { "{case.name}" }
                        span { class: "result",
                            match case.taken_by(other) {
                                Some(taken) => taken.result(case.unit),
                                None => "left out".into(),
                            }
                        }
                    }
                    Track { times: case.taken_by(other).map_or(1.0, |taken| taken.times) }
                    if tapped() == Some(case.name) {
                        span { class: "times",
                            if let Some(taken) = case.taken_by(other) {
                                "holobase {case.unit.show(case.holobase)}, {other.name()} {case.unit.show(taken.amount)}."
                                if let Some(spread) = taken.spread() {
                                    " In three runs: {spread} times {taken.word(case.unit)}."
                                }
                            } else {
                                "The three runs of {other.name()} were too far apart here."
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Table(label: &'static str, cases: &'static [Case], other: Other) -> Element {
    rsx! {
        table { class: "cases", aria_label: label,
            thead {
                tr {
                    th { scope: "col", "case" }
                    th { scope: "col", "holobase" }
                    th { scope: "col", "{other.name()}" }
                    th { scope: "col", "holobase is" }
                }
            }
            tbody {
                for case in cases {
                    tr {
                        th { scope: "row", "{case.name}" }
                        td { "{case.unit.show(case.holobase)}" }
                        if let Some(taken) = case.taken_by(other) {
                            td { "{case.unit.show(taken.amount)}" }
                            td {
                                "{taken.result(case.unit)}"
                                if let Some(spread) = taken.spread() {
                                    span { "({spread})" }
                                }
                            }
                        } else {
                            td { "uneven" }
                            td { "left out" }
                        }
                    }
                }
            }
        }
    }
}
