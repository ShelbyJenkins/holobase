use dioxus::prelude::*;

/// What came of a copy.
pub enum Copied {
    Copied,
    /// The browser does not allow it. The text is selected, so that the visitor can copy it.
    Selected,
}

impl Copied {
    /// Copies the text of the element that this CSS selector finds.
    pub async fn text_of(selector: &str) -> Self {
        let copied = document::eval(&format!(
            r#"
    const element = document.querySelector("{selector}");
    try {{
        await navigator.clipboard.writeText(element.innerText);
        return true;
    }} catch {{
        getSelection().selectAllChildren(element);
        return document.execCommand("copy");
    }}
"#
        ));
        match copied.join().await {
            Ok(true) => Self::Copied,
            Ok(false) | Err(_) => Self::Selected,
        }
    }
}
