use crate::scene::*;
use dioxus::prelude::*;
use std::ops::Range;

#[component]
pub fn Bytes() -> Element {
    let mut at = use_signal(|| 0);
    let now = &Ask::ALL[at()];

    rsx! {
        section { id: "bytes", class: "part",
            div { class: "halves",
                h2 { "Only the bytes you ask for." }
                p {
                    "SQL could always fetch one column. A struct stored with serde comes back whole. holobase fetches one field, and a whole Book only if you ask for one."
                }
            }
            div { class: "halves",
                div {
                    role: "img",
                    aria_label: "The 58 stored bytes. {now.name} decodes {now.line}",
                    Picture { scene: Scene::Pillow }
                    div { class: "bytes",
                        for (at, byte) in Ask::STORED.iter().enumerate() {
                            div { class: if now.reads(at) { "read" },
                                span { "{byte:02x}" }
                                span {
                                    if Ask::TEXTS.contains(&at) && *byte != b' ' {
                                        "{*byte as char}"
                                    } else {
                                        "\u{a0}"
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "stack",
                    div { class: "choices code",
                        for (i, ask) in Ask::ALL.iter().enumerate() {
                            button {
                                r#type: "button",
                                aria_pressed: i == at(),
                                onclick: move |_| at.set(i),
                                "{ask.name}"
                            }
                        }
                    }
                    div { class: "answered", aria_live: "polite",
                        code { "{now.call}" }
                        p { class: "value", "{now.answer}" }
                        p { class: "caption", "{now.line}" }
                    }
                    div { class: "stack closer just-rkyv",
                        h3 { "Is this just rkyv?" }
                        p {
                            "Half of it. rkyv lays the bytes out so that they can be read in place, and it does the checking. Its usual safe call, "
                            code { "access" }
                            ", checks the whole record first, here 48 of the 58\u{a0}bytes. It can also check one field, if you work out where that field is. holobase works it out."
                        }
                    }
                }
            }
        }
    }
}

/// A question, and the bytes that answer it.
struct Ask {
    name: &'static str,
    call: &'static str,
    answer: &'static str,
    line: &'static str,
    value: Range<usize>,
    /// For a text, the bytes that say where it is.
    place: Option<Range<usize>>,
}

impl Ask {
    /// Pride and Prejudice as holobase stores it: both texts, where they are, the author, the year.
    const STORED: &[u8; 58] = b"Pride and Prejudice9780141439518\
        \x93\0\0\0\xe0\xff\xff\xff\x8d\0\0\0\xeb\xff\xff\xff\x07\0\0\0\0\0\0\0\x15\x07";
    const TEXTS: Range<usize> = 0..32;

    const ALL: [Self; 5] = [
        Self {
            name: "year()",
            call: "book.view().year()",
            answer: "1813",
            line: "2 bytes: 0715 in hex, low byte first.",
            value: 56..58,
            place: None,
        },
        Self {
            name: "author()",
            call: "book.view().author()",
            answer: "AuthorId(7)",
            line: "8 bytes, for a 7. There is room for more authors.",
            value: 48..56,
            place: None,
        },
        Self {
            name: "isbn()",
            call: "book.view().isbn()",
            answer: r#""9780141439518""#,
            line: "21 bytes: 13 of isbn, and 8 that say where it is.",
            value: 19..32,
            place: Some(40..48),
        },
        Self {
            name: "title()",
            call: "book.view().title()",
            answer: r#""Pride and Prejudice""#,
            line: "27 bytes: 19 of title, and 8 that say where it is.",
            value: 0..19,
            place: Some(32..40),
        },
        Self {
            name: "to_owned()",
            call: "book.to_owned()",
            answer: "Book { .. }",
            line: "All 58. Now it is awake, and there are two.",
            value: 0..58,
            place: None,
        },
    ];

    fn reads(&self, at: usize) -> bool {
        self.value.contains(&at) || self.place.as_ref().is_some_and(|place| place.contains(&at))
    }
}
