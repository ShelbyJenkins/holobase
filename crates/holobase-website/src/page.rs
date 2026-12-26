use crate::{
    benchmark::Benchmark, bytes::Bytes, declaration::Declaration, desk::Desk, guide::Guide,
    prompt::Prompt, scene::*, visitors::Visitors, wrong_room::WrongRoom,
};
use dioxus::prelude::*;

const REPOSITORY: &str = "https://github.com/ShelbyJenkins/holobase";

// In the head of `index.html`, so that the page never shows without it.
const _: Asset = asset!(
    "/assets/main.css",
    AssetOptions::css().with_static_head(true)
);

#[component]
pub fn Page() -> Element {
    // Only now, below the same page: if it went first, the browser would lose its place. The
    // link or button with the keyboard focus passes it on to its twin.
    const TAKE_OVER: &str = r#"
    const written = document.getElementById("written");
    const stops = (page) => [...page.querySelectorAll("a, button")];
    const focused = stops(written).indexOf(document.activeElement);
    written.remove();
    stops(document)[focused]?.focus({ preventScroll: true });
"#;

    use_effect(|| {
        document::eval(TAKE_OVER);
    });

    rsx! {
        header { class: "top",
            strong { "holobase" }
            nav { aria_label: "Page",
                a { href: "#guide", "Guide" }
                a { href: "#start", "Getting started" }
                a { href: REPOSITORY, "GitHub" }
            }
        }
        main {
            WrongRoom {}
            Desk {}
            Visitors {}
            Bytes {}
            Declaration {}
            NotHere {}
            Benchmark {}
            Prompt {}
            Guide {}
        }
        Night {}
    }
}

#[component]
fn NotHere() -> Element {
    rsx! {
        section { id: "not-here", class: "part halves",
            h2 { "Not in this hotel" }
            div { class: "stack missing",
                ul { class: "rows",
                    li { "SQL" }
                    li { "Joins, filters, a query planner" }
                    li { "Async" }
                    li { "Migrations that run by themselves" }
                    li { "A second program in the same file. Threads are welcome." }
                }
                p {
                    "If you need SQL, joins or a second program in the same file, stay at SQLite. It is very good."
                }
            }
        }
    }
}

#[component]
fn Night() -> Element {
    rsx! {
        footer { class: "night",
            div { class: "part",
                Picture { scene: Scene::Night }
                p { class: "last-words",
                    span { "9780141439518?" }
                    " Not here."
                }
                nav { aria_label: "Page, again",
                    a { href: "#start", "Getting started" }
                    a { href: "#guide", "Guide" }
                    a { href: REPOSITORY, "GitHub" }
                }
                p { class: "quiet", "holobase stands on redb and rkyv. MIT or Apache 2.0." }
            }
        }
    }
}
