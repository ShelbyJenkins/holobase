use dioxus::prelude::*;

#[component]
pub fn Guide() -> Element {
    rsx! {
        section { id: "guide", class: "part",
            h2 { "Guide" }
            div { class: "topics",
                Topic { title: "Open",
                    Call { code: "Library::open_or_create(path)?", "The library. Threads can share it." }
                    Call { code: "Library::open_existing(path)?",
                        "The same, but a missing file is an error."
                    }
                    Call { code: "Library::builder()\n    .cache_size(50_000_000)\n    .open_or_create(path)?",
                        "The same, but it keeps at most 50\u{a0}MB of what it has read, not 1\u{a0}GB."
                    }
                }
                Topic { title: "Write",
                    Call { code: "library.write(|tx| ...)?", "All of it, or nothing." }
                    Call { code: "tx.books.insert(&1, &emma)?",
                        "Refused if the key or a unique value is taken."
                    }
                    Call { code: "tx.books.replace(&1, &emma)?",
                        "false if there is no book 1. Refused if a unique value is taken."
                    }
                    Call { code: "tx.books.remove(&1)?", "false if there was none." }
                }
                Topic { title: "Read",
                    Call { code: "let read = library.read()?;",
                        "The file as it is now, until you drop it."
                    }
                    Call { code: "read.books.get(&1)?", "A book or None." }
                    Call { code: "book.view().title()", "One field." }
                    Call { code: "book.to_owned()", "The whole struct." }
                }
                Topic { title: "Find",
                    Call { code: r#"read.books.isbn().get("...")?"#, "The key and the book, or None." }
                    Call { code: "read.books.author().get(&AuthorId(7))?",
                        "Every book by author 7, each with its key. Every row needs its own "
                        code { "?" }
                        "."
                    }
                    Call { code: "read.books.range(1..10)?",
                        "Keys 1 to 9 in order, with their books. The same "
                        code { "?" }
                        " for every row."
                    }
                }
            }
            div { class: "halves limits",
                h3 { "Limits" }
                ul { class: "stack close",
                    li {
                        "One write at a time, the next one waits. A write inside a write waits for itself, forever."
                    }
                    li { "Nothing is async. A commit waits for the disk." }
                    li {
                        "A new index: "
                        code { "Library::reconcile(path)?" }
                        " adds it and fills it."
                    }
                    li {
                        "A file that has lost many records: "
                        code { "Library::compact(path)?" }
                        " shrinks it. It needs the file for itself."
                    }
                    li {
                        "Reading damaged bytes can panic, or give you a wrong value. "
                        code { "Library::check_integrity(path)?" }
                        " reads the whole file and finds damage. Call it before you open the library: it needs the file for itself, and a later write can hide the damage."
                    }
                }
            }
        }
    }
}

#[component]
fn Topic(title: &'static str, children: Element) -> Element {
    rsx! {
        div { class: "stack topic",
            h3 { "{title}" }
            dl { {children} }
        }
    }
}

#[component]
fn Call(code: &'static str, children: Element) -> Element {
    rsx! {
        div {
            dt {
                code { class: if code.contains('\n') { "block" }, "{code}" }
            }
            dd { {children} }
        }
    }
}
