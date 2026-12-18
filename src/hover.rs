//! LSP hover popup state and recorded Markdown presentation (M15 S3).

/// Pixel limits recorded from `eldoc-box` in the user's Emacs configuration.
pub const MAX_WIDTH_PX: f32 = 800.0;
pub const MAX_HEIGHT_PX: f32 = 600.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Popup { pub text: String }

/// Wraps the recorded displayed text by Unicode scalar cells and caps rows. Empty
/// Markdown paragraphs remain a row, matching the child-frame documentation buffer.
pub fn wrapped_rows(text: &str, width: usize, max_rows: usize) -> Vec<String> {
    let width = width.max(1); let mut rows = Vec::new();
    for line in text.split('\n') {
        if line.is_empty() { rows.push(String::new()); }
        else { let characters = line.chars().collect::<Vec<_>>(); for chunk in characters.chunks(width) { rows.push(chunk.iter().collect()); if rows.len() >= max_rows { return rows; } } }
        if rows.len() >= max_rows { return rows; }
    }
    rows
}

/// Eglot forwards MarkupContent's value to Eldoc.  The recorded gfm-view-mode
/// keeps fenced code delimiters in the displayed string, so retain Markdown
/// source rather than silently dropping one-line or code-block documentation.
pub fn text(result: &serde_json::Value) -> Option<String> {
    let contents = result.get("contents")?;
    match contents {
        serde_json::Value::String(value) => Some(value.clone()),
        serde_json::Value::Object(object) => object.get("value")?.as_str().map(str::to_owned),
        serde_json::Value::Array(values) => values.iter().filter_map(|value| match value {
            serde_json::Value::String(value) => Some(value.clone()),
            serde_json::Value::Object(object) => object.get("value").and_then(serde_json::Value::as_str).map(str::to_owned),
            _ => None,
        }).reduce(|mut all, value| { all.push_str("\n\n"); all.push_str(&value); all }),
        _ => None,
    }.filter(|value| !value.trim().is_empty())
}
