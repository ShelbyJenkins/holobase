use crate::scene::*;
use dioxus::prelude::*;

#[component]
pub fn Desk() -> Element {
    let mut at = use_signal(|| 0);
    let Step {
        scene,
        caption,
        button,
    } = Step::ALL[at()];

    rsx! {
        section { class: "part",
            div { class: "grid",
                h2 { class: "all", "If you do not write Rust" }
                div { class: "right stack",
                    p {
                        "The file is a hotel, and books sleep in it. The boards at the desk are the indexes: they say which isbn and which author sleep in which room."
                    }
                    p {
                        "redb has the rooms, but nobody at the desk. holobase is the desk. When a book comes or goes, it puts both boards right. And when you only want to know a year, it does not wake the book."
                    }
                }
                div { class: "left tall",
                    Picture { scene }
                }
                div { class: "right stack at-end",
                    p { class: "caption", aria_live: "polite", "{caption}" }
                    button {
                        r#type: "button",
                        onclick: move |_| at.set((at() + 1) % Step::ALL.len()),
                        "{button}"
                    }
                }
            }
        }
    }
}

struct Step {
    scene: Scene,
    caption: &'static str,
    button: &'static str,
}

impl Step {
    const ALL: [Self; 4] = [
        Self {
            scene: Scene::In,
            caption: "Jane Eyre has checked in. She has room 3, and she is on both boards.",
            button: "Check in Villette with Jane Eyre's isbn",
        },
        Self {
            scene: Scene::Refused,
            caption: "Refused. Another book already has this isbn. No room, and nothing on the boards.",
            button: "Check out Pride and Prejudice",
        },
        Self {
            scene: Scene::Out,
            caption: "Room 1 is free, and both boards know it.",
            button: "Ask for 9780141439518",
        },
        Self {
            scene: Scene::Asked,
            caption: "Not here. He is told at the desk, and not in front of an empty bed.",
            button: "Start again",
        },
    ];
}
