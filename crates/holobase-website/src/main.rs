//! Holobase Website
//! ================
//!
//! The same program runs twice: in the browser it is the page, and on the computer that
//! builds the site it writes the finished page into `index.html`. So the page can be read
//! before the browser has loaded the program, and by those who never run it.
//!
//! ```text
//! cargo run              builds the website, with `dx`
//! cargo run -- publish   builds it and puts it on the branch `gh-pages` on GitHub
//! ```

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
#[cfg(not(target_arch = "wasm32"))]
mod site;
mod versions;
mod which;

#[cfg(target_arch = "wasm32")]
fn main() {
    dioxus::launch(page::Page);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::io::Result<()> {
    let publish = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("publish") => true,
        Some(other) => panic!("`{other}` is not `publish`"),
    };

    let site = site::Site::build()?;
    println!("Built {}", site.folder.display());
    if publish {
        site.publish();
        println!("Published to gh-pages");
    }
    Ok(())
}
