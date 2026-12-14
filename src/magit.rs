//! Asynchronous Magit status-buffer data, section tree, and presentation.

use std::collections::BTreeMap;

#[derive(Default)]
pub struct StatusData {
    pub outputs: BTreeMap<String, String>,
}

impl StatusData {
    pub fn insert(&mut self, key: impl Into<String>, output: String) { self.outputs.insert(key.into(), output); }

    /// Builds the status document from Git data.  The section tree is created alongside
    /// rendering data; it never has to infer structure by searching display text.
    pub fn document(&self) -> StatusDocument {
        let status = self.outputs.get("status").map(String::as_str).unwrap_or_default();
        let subject = self.outputs.get("subject").map(String::as_str).unwrap_or_default().trim();
        let branch = status.lines().next().and_then(|line| line.strip_prefix("## ")).unwrap_or("HEAD");
        let (local, upstream) = branch.split_once("...").unwrap_or((branch, ""));
        let upstream = upstream.split_whitespace().next().unwrap_or_default();
        let mut prefix = format!("Head:     {local} {subject}\n");
        if !upstream.is_empty() {
            let upstream_subject = self.outputs.get("upstream-subject").map(String::as_str).unwrap_or_default().trim();
            prefix.push_str(&format!("Merge:    {upstream} {upstream_subject}\n"));
        }
        prefix.push('\n');

        let entries = status.lines().skip(1).filter_map(parse_status).collect::<Vec<_>>();
        let untracked = entries.iter().filter(|entry| entry.0 == "??").map(|entry| entry.1.to_owned()).collect::<Vec<_>>();
        let unstaged = entries.iter().copied().filter(|entry| entry.0.as_bytes().get(1).is_some_and(|code| *code != b' ' && *code != b'?')).collect::<Vec<_>>();
        let staged = entries.iter().copied().filter(|entry| entry.0.as_bytes().first().is_some_and(|code| *code != b' ' && *code != b'?')).collect::<Vec<_>>();
        let mut sections = Vec::new();
        if !untracked.is_empty() {
            sections.push(group("untracked", "Untracked files", untracked.into_iter().map(|file| leaf("file", file.clone(), format!("{file}\n"))).collect()));
        }
        if !unstaged.is_empty() {
            sections.push(change_group("unstaged", "Unstaged changes", unstaged, self.outputs.get("unstaged-diff").map(String::as_str)));
        }
        if !staged.is_empty() {
            sections.push(change_group("staged", "Staged changes", staged, self.outputs.get("staged-diff").map(String::as_str)));
        }
        let stashes = self.outputs.get("stashes").map(String::as_str).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        if !stashes.is_empty() {
            sections.push(group("stashes", "Stashes", stashes.into_iter().map(|stash| leaf("stash", stash.clone(), format!("{stash}\n"))).collect()));
        }
        let unpushed = self.outputs.get("unpushed").map(String::as_str).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(|line| format!("{} {local} {}", line.split_once(' ').map(|(hash, _)| hash).unwrap_or(line), line.split_once(' ').map(|(_, subject)| subject).unwrap_or_default())).collect::<Vec<_>>();
        if !upstream.is_empty() && !unpushed.is_empty() {
            sections.push(group("unpushed", &format!("Unmerged into {upstream}"), unpushed.into_iter().map(|commit| leaf("commit", commit.clone(), format!("{commit}\n"))).collect()));
        }
        StatusDocument { prefix, sections }
    }

    /// Compatibility convenience for callers that only need initial visible text.
    pub fn render(&self) -> String { let mut document = self.document(); document.render() }
}

#[derive(Clone, Debug)]
pub struct Section {
    pub section_type: String,
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub heading: std::ops::Range<usize>,
    pub children: Vec<Section>,
    pub hidden: bool,
    text: String,
    body: String,
}

impl Section {
    fn new(section_type: &str, value: impl Into<String>, text: String) -> Self {
        Self { section_type: section_type.into(), value: value.into(), start: 0, end: 0, heading: 0..0, children: Vec::new(), hidden: false, text, body: String::new() }
    }
}

/// Parsed Magit status sections. Ranges are Unicode scalar offsets in its current visible text.
pub struct StatusDocument {
    prefix: String,
    pub sections: Vec<Section>,
}

impl StatusDocument {
    pub fn render(&mut self) -> String {
        let mut text = self.prefix.clone();
        for section in &mut self.sections { render_section(section, &mut text); }
        text
    }

    pub fn section_at(&self, point: usize) -> Option<&Section> {
        self.sections.iter().find_map(|section| section_at(section, point))
    }

    pub fn goto(&self, section_type: &str, value: &str) -> Option<usize> {
        self.sections.iter().find_map(|section| find_section(section, section_type, value).map(|section| section.start))
    }

    /// Returns the file section containing point, even when the point is in a nested hunk.
    pub fn file_at(&self, point: usize) -> Option<&Section> {
        self.sections.iter().find_map(|section| file_at(section, point))
    }

    pub fn toggle_at(&mut self, point: usize) -> Option<usize> {
        let path = self.section_path_at(point)?;
        let section = section_mut_at(&mut self.sections, &path)?;
        section.hidden = !section.hidden;
        Some(path.len())
    }

    /// Keeps each section's visibility across a refresh, matching sections by type and value
    /// among siblings, like magit-section's cached visibility (a refresh must not undo TAB).
    pub fn inherit_visibility(&mut self, old: &StatusDocument) { inherit(&mut self.sections, &old.sections); }

    pub fn toggle_and_render(&mut self, point: usize) -> Option<(String, usize)> {
        let path = self.section_path_at(point)?;
        let section = section_mut_at(&mut self.sections, &path)?;
        // `magit-status-show-level-2-all` marks each file's diff body hidden
        // while retaining its heading. TAB therefore expands that file, whereas
        // TAB on a top-level status group hides the group's complete body.
        section.hidden = !section.hidden;
        // magit-section-toggle keeps point, unless the body that now hides contained it.
        let point_in_body = point >= section.heading.end;
        let hiding = section.hidden;
        let text = self.render();
        let section = section_at_path(&self.sections, &path)?;
        Some((text, if hiding && point_in_body { section.start } else { point }))
    }

    pub fn forward(&self, point: usize) -> Result<usize, &'static str> {
        let paths = self.visible_paths();
        if paths.is_empty() { return Err("No next section"); }
        let current = self.section_path_at(point);
        let Some(current) = current else { return Ok(section_at_path(&self.sections, &paths[0]).expect("visible section").start); };
        let index = paths.iter().position(|path| *path == current).expect("current section is visible");
        paths.get(index + 1).and_then(|path| section_at_path(&self.sections, path)).map(|section| section.start).ok_or("No next section")
    }

    pub fn backward(&self, point: usize) -> Result<usize, &'static str> {
        let paths = self.visible_paths();
        let Some(current) = self.section_path_at(point) else { return Err("No previous section"); };
        let section = section_at_path(&self.sections, &current).expect("current section exists");
        if point != section.start { return Ok(section.start); }
        let index = paths.iter().position(|path| *path == current).expect("current section is visible");
        index.checked_sub(1).and_then(|index| section_at_path(&self.sections, &paths[index])).map(|section| section.start).ok_or("No previous section")
    }

    fn section_path_at(&self, point: usize) -> Option<Vec<usize>> {
        path_at(&self.sections, point, &mut Vec::new())
    }

    fn visible_paths(&self) -> Vec<Vec<usize>> {
        let mut paths = Vec::new();
        for (index, section) in self.sections.iter().enumerate() { collect_visible_paths(section, vec![index], &mut paths); }
        paths
    }
}

fn group(section_type: &str, heading: &str, children: Vec<Section>) -> Section {
    let mut section = Section::new(section_type, "nil", format!("{heading} ({})\n", children.len()));
    section.children = children;
    section.body = "\n".into();
    section
}

fn leaf(section_type: &str, value: String, text: String) -> Section { Section::new(section_type, value, text) }

fn change_group(section_type: &str, heading: &str, entries: Vec<(&str, &str)>, diff: Option<&str>) -> Section {
    let mut children = entries.into_iter().map(|entry| {
        let label = if section_type == "unstaged" { worktree_label(entry.0) } else { index_label(entry.0) };
        let mut file = leaf("file", entry.1.to_owned(), format!("{label}   {}\n", entry.1));
        file.children = diff_hunks(diff);
        file.body = visible_diff(diff);
        file.hidden = !file.body.is_empty();
        file
    }).collect::<Vec<_>>();
    // A porcelain entry and a diff file are ordered alike for the recorded status data.
    // The document remains useful when Git omitted a diff: the file is still a section.
    let _ = &mut children;
    group(section_type, heading, children)
}

fn visible_diff(diff: Option<&str>) -> String {
    let mut visible = String::new();
    let mut include = false;
    for line in diff.unwrap_or_default().lines() {
        if line.starts_with("@@") { include = true; }
        if include { visible.push_str(line); visible.push('\n'); }
    }
    visible
}

fn diff_hunks(diff: Option<&str>) -> Vec<Section> {
    let mut hunks = Vec::new();
    let mut current: Option<Section> = None;
    for line in diff.unwrap_or_default().lines() {
        if line.starts_with("@@") {
            if let Some(section) = current.take() { hunks.push(section); }
            let mut section = Section::new("hunk", line.to_owned(), format!("{line}\n"));
            section.hidden = true;
            current = Some(section);
        } else if let Some(section) = current.as_mut() {
            section.body.push_str(line);
            section.body.push('\n');
        }
    }
    if let Some(section) = current { hunks.push(section); }
    hunks
}

fn render_section(section: &mut Section, text: &mut String) {
    section.start = text.chars().count();
    text.push_str(&section.text);
    section.heading = section.start..text.chars().count();
    if !section.hidden {
        // Status starts at level two, where hunk sections are not visible at all;
        // their heading is part of the file's folded diff body rather than a level-two row.
        for child in &mut section.children {
            if child.hidden && child.section_type == "hunk" { continue; }
            render_section(child, text);
        }
        text.push_str(&section.body);
    }
    section.end = text.chars().count();
}

fn section_at(section: &Section, point: usize) -> Option<&Section> {
    if point < section.start || point > section.end { return None; }
    section.children.iter().find_map(|child| section_at(child, point)).or(Some(section))
}

fn find_section<'a>(section: &'a Section, section_type: &str, value: &str) -> Option<&'a Section> {
    if section.section_type == section_type && section.value == value { return Some(section); }
    section.children.iter().find_map(|child| find_section(child, section_type, value))
}

fn file_at(section: &Section, point: usize) -> Option<&Section> {
    if point < section.start || point > section.end { return None; }
    section.children.iter().find_map(|child| file_at(child, point))
        .or_else(|| (section.section_type == "file").then_some(section))
}

fn path_at(sections: &[Section], point: usize, prefix: &mut Vec<usize>) -> Option<Vec<usize>> {
    for (index, section) in sections.iter().enumerate() {
        if point < section.start || point > section.end { continue; }
        prefix.push(index);
        if let Some(path) = path_at(&section.children, point, prefix) { return Some(path); }
        return Some(prefix.clone());
    }
    None
}

fn section_at_path<'a>(sections: &'a [Section], path: &[usize]) -> Option<&'a Section> {
    let (first, rest) = path.split_first()?;
    let section = sections.get(*first)?;
    if rest.is_empty() { Some(section) } else { section_at_path(&section.children, rest) }
}

fn section_mut_at<'a>(sections: &'a mut [Section], path: &[usize]) -> Option<&'a mut Section> {
    let (first, rest) = path.split_first()?;
    let section = sections.get_mut(*first)?;
    if rest.is_empty() { Some(section) } else { section_mut_at(&mut section.children, rest) }
}

fn collect_visible_paths(section: &Section, path: Vec<usize>, paths: &mut Vec<Vec<usize>>) {
    paths.push(path.clone());
    if !section.hidden {
        for (index, child) in section.children.iter().enumerate() {
            let mut child_path = path.clone();
            child_path.push(index);
            collect_visible_paths(child, child_path, paths);
        }
    }
}

fn parse_status(line: &str) -> Option<(&str, &str)> {
    let mut characters = line.chars();
    let first = characters.next()?;
    let second = characters.next()?;
    (characters.next() == Some(' ')).then(|| {
        let status_end = first.len_utf8() + second.len_utf8();
        (&line[..status_end], &line[status_end + 1..])
    })
}
fn worktree_label(status: &str) -> &'static str { match status.as_bytes().get(1) { Some(b'M') => "modified", Some(b'D') => "deleted", _ => "changed" } }
fn index_label(status: &str) -> &'static str { match status.as_bytes().first() { Some(b'A') => "new file", Some(b'M') => "modified", Some(b'D') => "deleted", _ => "changed" } }

fn inherit(new: &mut [Section], old: &[Section]) {
    for section in new {
        if let Some(previous) = old.iter().find(|previous| previous.section_type == section.section_type && previous.value == section.value) {
            section.hidden = previous.hidden;
            inherit(&mut section.children, &previous.children);
        }
    }
}
