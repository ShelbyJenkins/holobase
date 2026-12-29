use crate::{
    benchmark::Benchmark, by_hand::ByHand, bytes::Bytes, declaration::Declaration, guide::Guide,
    keys::Keys, opening::Opening, prompt::Prompt, question::Question, server::Server, ship::Ship,
    versions::Versions, which::Which,
};
use dioxus::prelude::*;

const REPOSITORY: &str = "https://github.com/ShelbyJenkins/holobase";
const CRATE: &str = "https://crates.io/crates/holobase";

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

    // The fonts come later and move everything. Where a link led here, it leads here again,
    // unless the visitor has scrolled since.
    const target = document.getElementById(location.hash.slice(1));
    let place = scrollY;
    document.fonts.addEventListener("loadingdone", () => {
        if (scrollY === place) {
            target?.scrollIntoView();
            place = scrollY;
        }
    });
"#;

    use_effect(|| {
        document::eval(TAKE_OVER);
    });

    rsx! {
        header {
            div { class: "ends",
                a { href: "#top", "holobase" }
                nav { aria_label: "Page",
                    a { href: "#start",
                        span { class: "short", "Start" }
                        span { class: "long", "Getting started" }
                    }
                    a { href: "#which",
                        span { class: "short", "Compare" }
                        span { class: "long", "Comparison" }
                    }
                    a { href: REPOSITORY, "GitHub" }
                    a { href: CRATE, "crates.io" }
                }
            }
        }
        main {
            Opening {}
            Bytes {}
            Keys {}
            ByHand {}
            Question {}
            Declaration {}
            Versions {}
            Server {}
            Ship {}
            Which {}
            Benchmark {}
            Prompt {}
            Guide {}
        }
        footer {
            div { class: "part",
                div { class: "ends",
                    strong { "holobase" }
                    nav { aria_label: "End",
                        a { href: "#start", "Getting started" }
                        a { href: "#which", "Comparison" }
                        a { href: REPOSITORY, "GitHub" }
                        a { href: CRATE, "crates.io" }
                    }
                }
                p { class: "quiet",
                    "holobase stands on "
                    a { href: "https://www.redb.org", "redb" }
                    " and "
                    a { href: "https://rkyv.org", "rkyv" }
                    ". MIT or Apache 2.0."
                }
            }
        }
    }
}
