//! Which-key continuation collection and column-major popup formatting (M13 S10).

/// Emacs configuration limits command descriptions to this many characters.
pub const MAX_DESCRIPTION_LENGTH: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding { pub key: String, pub description: String }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Popup { pub prefix: String, pub pages: Vec<Vec<String>>, pub page: usize }

impl Popup {
    /// Formats an injected binding list, allowing the terminal oracle's pages
    /// to exercise layout independently of this editor's smaller keymap.
    pub fn new(prefix: String, mut bindings: Vec<Binding>, columns: usize, rows: usize) -> Self {
        bindings.sort_by(|left, right| key_order(&left.key).cmp(&key_order(&right.key)));
        bindings.dedup_by(|left, right| left.key == right.key);
        let entries = bindings.into_iter().map(|binding| {
            let description = truncate(&binding.description, MAX_DESCRIPTION_LENGTH);
            format!("{} : {description}", binding.key)
        }).collect::<Vec<_>>();
        // The recorded pages size columns by the widest entry of the whole prefix
        // (3 entries whose widest is 33 cells take 2 columns at 80, not 3), then
        // use as few rows as that column count needs, up to the available height.
        let widest = entries.iter().map(|entry| entry.chars().count()).max().unwrap_or(1);
        let columns = ((columns + 1) / (widest + 1)).max(1);
        let rows = entries.len().div_ceil(columns).clamp(1, rows.max(1));
        let per_page = columns * rows;
        let pages = entries.chunks(per_page).map(|page| format_page(page, columns, rows)).collect::<Vec<_>>();
        Self { prefix, pages: if pages.is_empty() { vec![Vec::new()] } else { pages }, page: 0 }
    }

    pub fn rows(&self) -> Vec<String> { self.pages[self.page].clone() }

    pub fn header(&self) -> String {
        let description = if self.prefix == "C-x" { "Control-X-prefix" } else { "" };
        let page = if self.pages.len() > 1 { format!("({} of {}) ", self.page + 1, self.pages.len()) } else { String::new() };
        format!("{}- {description} {page}[C-h paging/help]", self.prefix)
    }

    pub(crate) fn next_page(&mut self) { self.page = (self.page + 1).min(self.pages.len().saturating_sub(1)); }

    pub(crate) fn previous_page(&mut self) { self.page = self.page.saturating_sub(1); }
}

fn key_order(key: &str) -> (usize, &str) {
    match key {
        "DEL" | "ESC" | "RET" | "SPC" | "TAB" => (0, key),
        // Recorded C-c page: `^` precedes `C-b`; modified keys sort after plain ones.
        _ if ["C-", "M-", "s-", "H-", "S-", "A-"].iter().any(|modifier| key.starts_with(modifier)) => (2, key),
        _ => (1, key),
    }
}

fn truncate(value: &str, maximum: usize) -> String {
    if value.chars().count() <= maximum { return value.to_owned(); }
    let mut result = value.chars().take(maximum.saturating_sub(1)).collect::<String>();
    result.push('…');
    result
}

/// Lays out one page column-major, as the recorded which-key pages do: keys are
/// right-aligned within their own column, every cell is padded to its column's
/// widest cell (the last one included), and columns are separated by one space.
fn format_page(entries: &[String], columns: usize, rows: usize) -> Vec<String> {
    let rows = entries.len().div_ceil(columns).min(rows);
    let column_of = |index: usize| index / rows.max(1);
    let key_widths = (0..columns).map(|column| (0..rows).filter_map(|row| entries.get(column * rows + row))
        .filter_map(|entry| entry.find(" : ")).max().unwrap_or(0)).collect::<Vec<_>>();
    let entries = entries.iter().enumerate().map(|(index, entry)| {
        let (key, description) = entry.split_once(" : ").expect("which-key entry has a separator");
        let key_width = key_widths.get(column_of(index)).copied().unwrap_or(0);
        format!("{key:>key_width$} : {}", description.trim_end())
    }).collect::<Vec<_>>();
    let widths = (0..columns).map(|column| (0..rows).filter_map(|row| entries.get(column * rows + row)).map(|entry| entry.chars().count()).max().unwrap_or(0)).collect::<Vec<_>>();
    (0..rows).filter_map(|row| {
        let text = (0..columns).filter_map(|column| entries.get(column * rows + row).map(|entry| {
            let separator = if column + 1 < columns { " " } else { "" };
            format!("{entry:<width$}{separator}", width = widths[column])
        })).collect::<String>();
        (!text.is_empty()).then_some(text)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_alphabetical_columns_and_truncates_descriptions() {
        let popup = Popup::new("C-x".into(), vec![Binding { key: "z".into(), description: "z".repeat(61) }, Binding { key: "a".into(), description: "alpha".into() }], 120, 2);
        assert!(popup.rows()[0].starts_with("a : alpha"), "{:?}", popup.rows());
        assert!(popup.rows()[1].contains('…'));
    }
}
