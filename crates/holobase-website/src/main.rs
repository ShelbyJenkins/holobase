//! Holobase Website
//! ================
//!
//! The same program runs twice: in the browser it is the page, and on the computer that
//! builds the site it writes the finished page into `index.html`. So the page can be read
//! before the browser has loaded the program, and by those who never run it.
//!
//! ```text
//! dx build --web --release
//! cargo run -- [the folder it names at the end]/index.html
//! ```
//!
//! `dx` leaves the files of earlier builds in that folder. Delete it before a build that is
//! to be published.

mod benchmark;
mod by_hand;
mod bytes;
mod case;
mod copy;
mod declaration;
mod guide;
mod keys;
mod opening;
mod page;
mod prompt;
mod question;
mod scene;
mod server;
mod ship;
mod versions;
mod which;

use page::Page;

#[cfg(target_arch = "wasm32")]
fn main() {
    dioxus::launch(Page);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::io::Result<()> {
    const EMPTY: &str = r#"<div id="written"></div>"#;

    let path = std::env::args()
        .nth(1)
        .expect("the path of the built `index.html`");
    let html = std::fs::read_to_string(&path)?;
    assert!(
        html.contains(EMPTY),
        "{path} has no empty place for the page"
    );

    let mut page = dioxus::prelude::VirtualDom::new(Page);
    page.rebuild_in_place();
    let page = dioxus::ssr::render(&page);

    std::fs::write(
        path,
        html.replace(EMPTY, &format!(r#"<div id="written">{page}</div>"#)),
    )
}
