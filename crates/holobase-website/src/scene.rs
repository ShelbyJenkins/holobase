use dioxus::prelude::*;

/// The pictures in `scenes/`. Each of them says in words what it shows.
#[derive(Clone, Copy, PartialEq)]
pub enum Scene {
    Awake,
    Asleep,
    In,
    Refused,
    Out,
    Asked,
    Pillow,
    Inspected,
    Night,
}

impl Scene {
    const fn svg(self) -> &'static str {
        match self {
            Self::Awake => include_str!("../scenes/awake.svg"),
            Self::Asleep => include_str!("../scenes/asleep.svg"),
            Self::In => include_str!("../scenes/in.svg"),
            Self::Refused => include_str!("../scenes/refused.svg"),
            Self::Out => include_str!("../scenes/out.svg"),
            Self::Asked => include_str!("../scenes/asked.svg"),
            Self::Pillow => include_str!("../scenes/pillow.svg"),
            Self::Inspected => include_str!("../scenes/inspected.svg"),
            Self::Night => include_str!("../scenes/night.svg"),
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
