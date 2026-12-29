use dioxus::prelude::*;

#[component]
pub fn Versions() -> Element {
    const BEFORE: &str = "mod old { /* Book, Books, version 1 */ }

record_table!(
    u64, Book, pub Books, 2,
    indexes(unique isbn, many author)
);

database! {
    pub Library<1> {
        ";
    const AFTER: &str = "
        books: Books<2>,
    }
}";
    const COPY: &str = "library.write(|tx| {
    for row in tx.old.range(..)? {
        let (id, old) = row?;
        let new = Book::from(old.to_owned());
        tx.books.insert(&id.view(), &new)?;
    }
    Ok::<_, TableErr>(())
})?;";

    rsx! {
        section { id: "versions", class: "part continued",
            div { class: "halves ruled",
                hgroup {
                    h3 { "A new version" }
                    p { "Old and new in one file." }
                }
                p {
                    "To change a struct, keep the old one in a module and declare the new one as version\u{a0}2. Both live in the same file, each with its own type, and an old program still finds its books. Nothing moves by itself. You write the loop."
                }
            }
            div { class: "halves",
                div { class: "stack close",
                    div { class: "listing", style: "--fit: 3.6cqi",
                        code {
                            "{BEFORE}"
                            strong { class: "marked", "old: old::Books<1>," }
                            "{AFTER}"
                        }
                    }
                    p { class: "caption",
                        "Leave out the marked line, and the program opens with no books. They are still in the file."
                    }
                    p {
                        "Library keeps its 1. With a 2, or another name, holobase refuses the old file."
                    }
                }
                div { class: "stack close",
                    div { class: "listing", style: "--fit: 3.6cqi",
                        code { "{COPY}" }
                    }
                    p { class: "caption",
                        "The compiler checks both ends. All books are copied, or none. Run it once: the second time, the ids are taken."
                    }
                }
            }
        }
    }
}
