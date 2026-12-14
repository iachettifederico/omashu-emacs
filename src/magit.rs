//! Asynchronous Magit status-buffer data and presentation.

use std::collections::BTreeMap;

#[derive(Default)]
pub struct StatusData {
    pub outputs: BTreeMap<String, String>,
}

impl StatusData {
    pub fn insert(&mut self, key: impl Into<String>, output: String) { self.outputs.insert(key.into(), output); }

    pub fn render(&self) -> String {
        let status = self.outputs.get("status").map(String::as_str).unwrap_or_default();
        let subject = self.outputs.get("subject").map(String::as_str).unwrap_or_default().trim();
        let branch = status.lines().next().and_then(|line| line.strip_prefix("## ")).unwrap_or("HEAD");
        let (local, upstream) = branch.split_once("...").unwrap_or((branch, ""));
        let upstream = upstream.split_whitespace().next().unwrap_or_default();
        let mut text = format!("Head:     {local} {subject}\n");
        if !upstream.is_empty() {
            let upstream_subject = self.outputs.get("upstream-subject").map(String::as_str).unwrap_or_default().trim();
            text.push_str(&format!("Merge:    {upstream} {upstream_subject}\n"));
        }
        text.push('\n');

        let entries = status.lines().skip(1).filter_map(parse_status).collect::<Vec<_>>();
        let untracked = entries.iter().filter(|entry| entry.0 == "??").map(|entry| entry.1.to_owned()).collect::<Vec<_>>();
        let unstaged = entries.iter().filter(|entry| entry.0.as_bytes().get(1).is_some_and(|code| *code != b' ' && *code != b'?')).collect::<Vec<_>>();
        let staged = entries.iter().filter(|entry| entry.0.as_bytes().first().is_some_and(|code| *code != b' ' && *code != b'?')).collect::<Vec<_>>();
        section(&mut text, "Untracked files", untracked.len(), untracked, None);
        section(&mut text, "Unstaged changes", unstaged.len(), unstaged.iter().map(|entry| format!("{}   {}", worktree_label(entry.0), entry.1)).collect(), self.outputs.get("unstaged-diff").map(String::as_str));
        section(&mut text, "Staged changes", staged.len(), staged.iter().map(|entry| format!("{}   {}", index_label(entry.0), entry.1)).collect(), self.outputs.get("staged-diff").map(String::as_str));
        let stashes = self.outputs.get("stashes").map(String::as_str).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        section(&mut text, "Stashes", stashes.len(), stashes, None);
        let unpushed = self.outputs.get("unpushed").map(String::as_str).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(|line| format!("{} {local} {}", line.split_once(' ').map(|(hash, _)| hash).unwrap_or(line), line.split_once(' ').map(|(_, subject)| subject).unwrap_or_default())).collect::<Vec<_>>();
        if !upstream.is_empty() { section(&mut text, &format!("Unmerged into {upstream}"), unpushed.len(), unpushed, None); }
        text
    }
}

fn parse_status(line: &str) -> Option<(&str, &str)> { (line.len() >= 4).then(|| (&line[..2], &line[3..])) }
fn worktree_label(status: &str) -> &'static str { match status.as_bytes().get(1) { Some(b'M') => "modified", Some(b'D') => "deleted", _ => "changed" } }
fn index_label(status: &str) -> &'static str { match status.as_bytes().first() { Some(b'A') => "new file", Some(b'M') => "modified", Some(b'D') => "deleted", _ => "changed" } }

fn section(text: &mut String, heading: &str, count: usize, files: Vec<String>, diff: Option<&str>) {
    if count == 0 { return; }
    text.push_str(&format!("{heading} ({count})\n"));
    for file in files { text.push_str(&file); text.push('\n'); }
    if let Some(diff) = diff {
        let mut include = false;
        for line in diff.lines() {
            if line.starts_with("@@") { include = true; }
            if include { text.push_str(line); text.push('\n'); }
        }
    }
    text.push('\n');
}
