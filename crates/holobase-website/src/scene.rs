use dioxus::prelude::*;

/// The pictures in `scenes/`. Each of them says in words what it shows.
#[derive(Clone, Copy, PartialEq)]
pub enum Scene {
    Wrong,
    Before,
    Left,
    In,
    Refused,
    Out,
    Asked,
    He,
    She,
    Halfway,
    Dead,
    Again,
    Pillow,
    Inspected,
    Night,
}

impl Scene {
    const fn svg(self) -> &'static str {
        match self {
            Self::Wrong => include_str!("../scenes/wrong.svg"),
            Self::Before => include_str!("../scenes/before.svg"),
            Self::Left => include_str!("../scenes/left.svg"),
            Self::In => include_str!("../scenes/in.svg"),
            Self::Refused => include_str!("../scenes/refused.svg"),
            Self::Out => include_str!("../scenes/out.svg"),
            Self::Asked => include_str!("../scenes/asked.svg"),
            Self::He => include_str!("../scenes/he.svg"),
            Self::She => include_str!("../scenes/she.svg"),
            Self::Halfway => include_str!("../scenes/halfway.svg"),
            Self::Dead => include_str!("../scenes/dead.svg"),
            Self::Again => include_str!("../scenes/again.svg"),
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
