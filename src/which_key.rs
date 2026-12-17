//! Which-key continuation collection and column-major popup formatting (M13 S10).

/// Emacs configuration limits command descriptions to this many characters.
pub const MAX_DESCRIPTION_LENGTH: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding { pub key: String, pub description: String }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Popup { pub prefix: String, pub pages: Vec<Vec<String>>, pub page: usize }

impl Popup {
    pub fn new(prefix: String, mut bindings: Vec<Binding>, columns: usize, rows: usize) -> Self {
        bindings.sort_by(|left, right| left.key.cmp(&right.key));
        bindings.dedup_by(|left, right| left.key == right.key);
        let entries = bindings.into_iter().map(|binding| {
            let description = truncate(&binding.description, MAX_DESCRIPTION_LENGTH);
            format!("{} → {description}", binding.key)
        }).collect::<Vec<_>>();
        let rows = rows.max(1);
        let width = entries.iter().map(|entry| entry.chars().count()).max().unwrap_or(1) + 2;
        let fit = (columns / width).max(1);
        let columns = fit.min(entries.len().max(1));
        let per_page = columns * rows;
        let pages = entries.chunks(per_page).map(|page| format_page(page, columns, rows)).collect::<Vec<_>>();
        Self { prefix, pages: if pages.is_empty() { vec![Vec::new()] } else { pages }, page: 0 }
    }

    pub fn rows(&self) -> Vec<String> {
        let mut rows = self.pages[self.page].clone();
        if self.pages.len() > 1 { rows.push(format!("[{} / {}]", self.page + 1, self.pages.len())); }
        rows
    }
}

fn truncate(value: &str, maximum: usize) -> String {
    if value.chars().count() <= maximum { return value.to_owned(); }
    let mut result = value.chars().take(maximum.saturating_sub(1)).collect::<String>();
    result.push('…');
    result
}

fn format_page(entries: &[String], columns: usize, rows: usize) -> Vec<String> {
    let widths = (0..columns).map(|column| (0..rows).filter_map(|row| entries.get(column * rows + row)).map(|entry| entry.chars().count()).max().unwrap_or(0)).collect::<Vec<_>>();
    (0..rows).filter_map(|row| {
        let text = (0..columns).filter_map(|column| entries.get(column * rows + row).map(|entry| {
            if column + 1 == columns { entry.clone() } else { format!("{entry:<width$}", width = widths[column] + 2) }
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
        assert!(popup.rows()[0].starts_with("a → alpha"));
        assert!(popup.rows()[1].contains('…'));
    }
}
