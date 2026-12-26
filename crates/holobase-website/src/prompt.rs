use dioxus::prelude::*;

#[component]
pub fn Prompt() -> Element {
    // The prompt before and after the line that is still missing.
    const BEFORE: &str = r#"Add holobase, a typed database layer on top of redb, to this Rust project.

1. Find out what the project stores and how. If it already has a database, stop and ask me.
2. Show me the structs, keys and indexes you plan. Wait for my yes.
3. Add the dependency. It needs Rust 1.92 or newer:
"#;
    const MISSING: &str = "[THIS LINE FOLLOWS WHEN THE REPOSITORY IS PUBLIC]";
    const AFTER: &str = r#"
4. Declare everything like this:

use holobase::{
    database, holobase, record_table,
    logical::TableErr,
};

#[holobase(newtype)]
pub struct AuthorId(pub u64);

#[holobase]
pub struct Book {
    pub title: String,
    pub isbn: String,
    pub author: AuthorId,
    pub year: u16,
}

record_table!(
    u64, Book, pub Books, 1,
    indexes(unique isbn, many author)
);

database! {
    pub Library {
        books: Books<1>,
    }
}

5. Open the file once, at the start:

let library =
    Library::open_or_create(path)?;

6. Write and read like this:

library.write(|tx| {
    tx.books.insert(&1, &emma)?;
    Ok::<_, TableErr>(())
})?;

let read = library.read()?;
let found = read.books.isbn()
    .get("9780141439587")?;
if let Some((id, book)) = found {
    println!("{}", id.view());
    println!("{}", book.view().title());
}

7. Never start a write inside a write. It waits forever.
8. There is no SQL, no join, no async and no automatic migration. Do not invent them.
9. Finish with a test: in one write, insert two records with the same unique value. The write must fail, and neither record may be in the file."#;

    // Says whether the prompt is in the clipboard. If the browser does not allow that, the
    // prompt is selected, and the visitor can copy it.
    const COPY: &str = r##"
    const prompt = document.querySelector("#start pre");
    try {
        await navigator.clipboard.writeText(prompt.innerText);
        return true;
    } catch {
        getSelection().selectAllChildren(prompt);
        return document.execCommand("copy");
    }
"##;

    let mut button = use_signal(|| "Copy the prompt");
    let copy = move |_| async move {
        let copied = document::eval(COPY).join::<bool>().await;
        button.set(match copied {
            Ok(true) => "Copied. Do not go far, it will ask.",
            Ok(false) | Err(_) => "Selected. Now copy it.",
        });
    };

    rsx! {
        section { id: "start", class: "part",
            div { class: "halves",
                h2 { "Getting started" }
                div { class: "stack",
                    p { "Paste this into your coding agent, or follow it yourself." }
                    button { r#type: "button", onclick: copy, "{button}" }
                }
            }
            pre { class: "prompt",
                "{BEFORE}"
                span { "{MISSING}" }
                "{AFTER}"
            }
        }
    }
}
