use dioxus::prelude::*;

/// The pictures in `scenes/`. Each of them says in words what it shows.
#[derive(Clone, Copy, PartialEq)]
pub enum Scene {
    Awake,
    Asleep,
    Pillow,
}

impl Scene {
    const fn svg(self) -> &'static str {
        match self {
            Self::Awake => include_str!("../scenes/awake.svg"),
            Self::Asleep => include_str!("../scenes/asleep.svg"),
            Self::Pillow => include_str!("../scenes/pillow.svg"),
        }
    }
}

/// Puts the drawing into the page and not behind an `img`, so that it can use the fonts.
#[component]
pub fn Picture(scene: Scene) -> Element {
    rsx! {
        div { class: "picture", dangerous_inner_html: scene.svg() }
    }
}
