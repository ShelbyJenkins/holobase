use dioxus::prelude::*;

#[component]
pub fn ByHand() -> Element {
    const BEFORE: &str = "fn replace(
    tx: &WriteTransaction, id: u64, new: &Book,
) -> Result<(), Error> {
    let mut isbns = tx.open_table(ISBNS)?;
    let mut authors =
        tx.open_multimap_table(AUTHORS)?;

    let old = tx.open_table(BOOKS)?
        .insert(id, new)?
        .ok_or(Error::Missing)?.value();
    ";
    const FORGOTTEN: &str = "isbns.remove(&*old.isbn)?;";
    const AFTER: &str = "
    if isbns.insert(&*new.isbn, id)?.is_some() {
        return Err(Error::Taken);
    }
    authors.remove(old.author.0, id)?;
    authors.insert(new.author.0, id)?;
    Ok(())
}
";

    rsx! {
        section { id: "index", class: "part",
            div { class: "halves",
                hgroup {
                    h2 { "Secondary indexes" }
                    p { "Easier for a human to write, harder for an AI to get wrong." }
                }
                p {
                    "Why not just redb? It does the hard part: one file, transactions, crash recovery, and reads that see the file as it was when they began. But it has no indexes. You keep one more table for each, by hand."
                }
            }
            div { class: "halves",
                div { class: "stack close",
                    h3 { "redb, by hand" }
                    div { class: "listing", style: "--fit: 3.35cqi",
                        code {
                            "{BEFORE}"
                            strong { class: "marked", "{FORGOTTEN}" }
                            "{AFTER}"
                            span { class: "comment", "// and one each for insert and remove" }
                        }
                    }
                    p { class: "caption",
                        "Forget the marked line, and the old isbn still finds the book. It compiles."
                    }
                }
                div { class: "stack close",
                    h3 { "holobase" }
                    div { class: "listing", style: "--fit: 3.35cqi",
                        code {
                            "record_table!(\n    u64, Book, pub Books, 1,\n    "
                            strong { class: "marked", "indexes(unique isbn, many author)" }
                            "\n);\n\nlet found = tx.books.replace(&2, &emma)?;"
                        }
                    }
                    p { class: "caption", "The indexes have no line to forget." }
                }
            }
        }
    }
}
