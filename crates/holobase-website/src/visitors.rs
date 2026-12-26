use crate::scene::*;
use dioxus::prelude::*;

#[component]
pub fn Visitors() -> Element {
    const WRITE: &str = "\
library.write(|tx| {
    tx.books.remove(&1)?;
    tx.books.insert(&3, &jane_eyre)?;
    Ok::<_, TableErr>(())
})?;";

    rsx! {
        section { class: "part",
            div { class: "halves",
                h2 { "They disagree. Both are right." }
                div { class: "stack",
                    p {
                        "Back to two books. One write checks out Pride and Prejudice and checks in Jane Eyre:"
                    }
                    pre { "{WRITE}" }
                }
            }
            div { class: "readers",
                figure {
                    Picture { scene: Scene::He }
                    figcaption { class: "caption", "His read began before the write." }
                }
                figure {
                    Picture { scene: Scene::She }
                    figcaption { class: "caption", "Her read began after it." }
                }
            }
            p { class: "narrow",
                "A read shows the file as it was when the read began, for as long as it is open. The readers do not wait for the write, and the write does not wait for them."
            }
            div { class: "grid crash",
                h3 { class: "left", "Kill the program halfway." }
                div { class: "rooms tall",
                    figure {
                        Picture { scene: Scene::Halfway }
                        figcaption { "Book 1 is out." }
                    }
                    figure {
                        Picture { scene: Scene::Dead }
                        figcaption { "The program dies." }
                    }
                    figure {
                        Picture { scene: Scene::Again }
                        figcaption { "The file, opened again." }
                    }
                }
                div { class: "left stack close",
                    p { "As if nothing had happened. Nothing had." }
                    p { class: "quiet",
                        "The snapshots and the crash safety are redb’s work. holobase puts the boards inside the same write."
                    }
                }
            }
        }
    }
}
