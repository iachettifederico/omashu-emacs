//! Asynchronous Magit status-buffer data, section tree, and presentation.

use std::collections::BTreeMap;

#[derive(Default)]
pub struct StatusData {
    pub outputs: BTreeMap<String, String>,
}

/// The completed asynchronous `git log` stream and its Magit presentation.
pub struct LogData {
    pub output: String,
}

/// Completed asynchronous reads that Magit combines into a revision buffer.
#[derive(Default)]
pub struct RevisionData {
    pub headers: String,
    pub contained: String,
    pub diff: String,
    /// Git's `--stat-width`, supplied from the visible revision window.
    pub stat_width: usize,
}

impl RevisionData {
    /// Renders the sections inserted by `magit-insert-revision-headers`,
    /// `magit-insert-revision-message`, and `magit-insert-revision-diff`.
    pub fn document(&self) -> (StatusDocument, Vec<(usize, usize, String)>) {
        let fields = self.headers.splitn(6, '\x1f').collect::<Vec<_>>();
        let field = |index: usize| fields.get(index).copied().unwrap_or_default().trim_end();
        let hash = field(0);
        // The status `d d` and commit-diff buffers reuse this renderer with no
        // revision headers; their document begins directly with the diffstat.
        let (mut sections, mut faces, mut offset) = if self.headers.is_empty() {
            (Vec::new(), Vec::new(), 0)
        } else {
            let header = format!("{hash}\nAuthor:     {}\nAuthorDate: {}\nCommit:     {}\nCommitDate: {}\n\n", field(1), field(2), field(3), field(4));
            let contained = self.contained.lines().map(|line| line.trim_start_matches("* ").trim()).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ");
            let related = if contained.is_empty() { String::new() } else { format!("Contained:  {contained}\n\n") };
            let message = format!("{}\n\n", field(5));
            let sections = vec![leaf("headers", "nil".into(), format!("{header}{related}")), leaf("commit-message", hash.into(), message.clone())];
            let mut faces = vec![(0, hash.chars().count(), "magit-hash".into())];
            let mut offset = header.chars().count();
            if !contained.is_empty() {
                let branch_start = offset + "Contained:  ".chars().count();
                faces.push((branch_start, branch_start + contained.chars().count(), "magit-branch-local".into()));
                offset += related.chars().count();
            }
            let summary_end = offset + message.lines().next().unwrap_or_default().chars().count() + 1;
            faces.push((offset, summary_end, "(magit-diff-revision-summary)".into()));
            offset += message.chars().count();
            (sections, faces, offset)
        };

        let split = self.diff.find("diff --git ").unwrap_or(self.diff.len());
        // `magit-insert-revision-diff` requests `--numstat` alongside `--stat`;
        // Magit consumes those tab-delimited rows to associate diffstat files.
        let mut lines = self.diff[..split].lines().filter(|line| !line.is_empty() && line.matches('\t').count() < 2).map(|line| line.trim_start().to_owned()).collect::<Vec<_>>();
        let blocks = diff_blocks(&self.diff[split..]);
        if !lines.is_empty() {
            let summary = lines.iter().position(|line| line.contains(" changed")).map(|index| lines.remove(index));
            if let Some(summary) = summary { lines.insert(0, summary); }
            // Magit passes `--stat-width` equal to the visible window width
            // (magit-diff.el:2623-2626).  Git's default stat graph occupies
            // 50 columns; its separator and count prefix occupy four more.
            // `magit-diff-wash-diffstat` (2670-2709) retains that filename
            // field while decoding it, so mirror the resulting Git layout.
            const GIT_DEFAULT_STAT_GRAPH_WIDTH: usize = 50;
            const GIT_STAT_SEPARATOR_AND_COUNT_WIDTH: usize = 4;
            if self.stat_width > 0 {
                let name_width = self.stat_width.saturating_sub(
                    GIT_DEFAULT_STAT_GRAPH_WIDTH + GIT_STAT_SEPARATOR_AND_COUNT_WIDTH,
                );
                lines = lines.into_iter().map(|line| match line.split_once(" | ") {
                    Some((file, changes)) => format!("{file:<name_width$} | {changes}"),
                    None => line,
                }).collect();
            }
            let mut stat = String::new();
            for line in &lines { stat.push_str(line); stat.push('\n'); }
            let stat_start = offset;
            for line in &lines {
                let line_start = offset;
                let filename = line.split(" | ").next().unwrap_or_default().trim_end();
                if line.contains(" changed") { faces.push((line_start, line_start + line.chars().count() + 1, "magit-diff-file-heading".into())); }
                else if line.contains(" | ") {
                    faces.push((line_start, line_start + filename.chars().count(), "magit-filename".into()));
                    if let Some(plus) = line.rfind('+') { let plus = line[..plus].chars().count(); faces.push((line_start + plus, line_start + plus + 1, "magit-diffstat-added".into())); }
                }
                offset += line.chars().count() + 1;
            }
            stat.push('\n');
            offset += 1;
            sections.push(leaf("diffstat", "nil".into(), stat));
            debug_assert_eq!(stat_start + sections.last().expect("diffstat").text.chars().count(), offset);
        }
        let block_count = blocks.len();
        for (block_index, block) in blocks.into_iter().enumerate() {
            let Some(path) = diff_block_path(&block) else { continue; };
            let kind = if block.lines().any(|line| line.starts_with("new file mode")) { "new file" } else if block.lines().any(|line| line.starts_with("deleted file mode")) { "deleted" } else { "modified" };
            let heading = format!("{kind}   {path}\n");
            faces.push((offset, offset + heading.trim_end().chars().count(), "magit-diff-file-heading".into()));
            offset += heading.chars().count();
            let mut file = leaf("file", path, heading);
            file.children = diff_hunks(&block);
            for hunk in &mut file.children {
                hunk.hidden = false;
                faces.push((offset, offset + hunk.text.chars().count(), "magit-diff-hunk-heading".into()));
                offset += hunk.text.chars().count();
                for line in hunk.body.split_inclusive('\n') {
                    let face = if line.starts_with('+') { "magit-diff-added" } else if line.starts_with('-') { "magit-diff-removed" } else { "magit-diff-context" };
                    faces.push((offset, offset + line.chars().count(), face.into()));
                    offset += line.chars().count();
                }
            }
            if block_index + 1 == block_count { file.body = "\n".into(); }
            sections.push(file);
        }
        let mut document = StatusDocument { prefix: String::new(), sections };
        let _ = document.render();
        // Adjacent patch lines with one face are one Emacs face property span.
        let mut merged_faces: Vec<(usize, usize, String)> = Vec::new();
        for (start, end, face) in faces {
            if let Some((_, previous_end, previous_face)) = merged_faces.last_mut()
                && *previous_end == start && *previous_face == face
            {
                *previous_end = end;
            } else { merged_faces.push((start, end, face)); }
        }
        (document, merged_faces)
    }
}

impl LogData {
    /// Renders the default `magit-log-current` graph.  Git supplies graph prefixes and
    /// full ref decorations; Magit places the complete graph prefix after the abbreviated
    /// hash and formats each decoration as a separately faced ref label.
    pub fn document(&self) -> (StatusDocument, Vec<(usize, usize, String)>) {
        let mut sections = Vec::new();
        let mut faces = Vec::new();
        let mut offset = 0;
        // Graph-only continuation rows align after the abbreviated hash and its
        // separating space; Git may choose an abbreviation wider than fixtures.
        let mut graph_column = 0;
        for line in self.output.lines().filter(|line| !line.is_empty()) {
            let mut fields = line.split('\x0c');
            let graph_hash = fields.next().unwrap_or_default();
            let Some(hash_start) = graph_hash.find(|character: char| character.is_ascii_hexdigit()) else {
                // `git log --graph` emits continuation rows such as `|\\` without a
                // commit.  Magit retains these, aligning them below the hash column.
                let text = format!("{}{}\n", " ".repeat(graph_column), graph_hash);
                offset += text.chars().count();
                sections.push(leaf("graph", graph_hash.to_owned(), text));
                continue;
            };
            let refs = fields.next().unwrap_or_default();
            // The format reserves author and date fields for margins, which are disabled
            // in the recorded terminal setup.
            let _author = fields.next();
            let _date = fields.next();
            let subject = fields.next().unwrap_or_default();
            let hash = graph_hash[hash_start..].split_whitespace().next().unwrap_or_default();
            if hash.is_empty() { continue; }
            graph_column = hash.chars().count() + 1;

            let mut text = format!("{hash} {}", &graph_hash[..hash_start]);
            faces.push((offset, offset + hash.chars().count(), "magit-hash".into()));
            for (label, face) in log_ref_labels(refs) {
                let start = offset + text.chars().count();
                text.push_str(&label);
                faces.push((start, start + label.chars().count(), face));
                text.push(' ');
            }
            text.push_str(subject);
            text.push('\n');
            offset += text.chars().count();
            sections.push(leaf("commit", hash.to_owned(), text));
        }
        let mut document = StatusDocument { prefix: String::new(), sections };
        let _ = document.render();
        (document, faces)
    }
}

/// The subset of `magit-format-ref-labels` used by the log's full decorations.
/// Decorations are ordered as Git supplied them, with `HEAD ->` deciding whether a
/// local branch gets the current-branch face rather than the ordinary local face.
fn log_ref_labels(refs: &str) -> Vec<(String, String)> {
    let mut current = None;
    let mut branches = Vec::new();
    let mut remotes = Vec::new();
    let mut tags = Vec::new();
    for reference in refs.split(", ") {
        let (reference, is_current) = match reference.strip_prefix("HEAD -> ") {
            Some(reference) => (reference, true),
            None => (reference, false),
        };
        if let Some(name) = reference.strip_prefix("refs/heads/") {
            if is_current { current = Some(name.to_owned()); }
            else { branches.push(name.to_owned()); }
        } else if let Some(name) = reference.strip_prefix("refs/remotes/") {
            // `magit-format-ref-labels` omits remote symbolic refs.  `origin/HEAD`
            // is metadata for a remote's default branch, not a commit decoration.
            if !name.ends_with("/HEAD") { remotes.push(name.to_owned()); }
        } else if let Some(name) = reference.strip_prefix("tag: refs/tags/") {
            tags.push(name.to_owned());
        }
    }

    let mut labels = Vec::new();
    if let Some(current) = current {
        labels.push((current, "magit-branch-current".into()));
    }
    labels.extend(tags.into_iter().map(|name| (name, "magit-tag".into())));
    labels.extend(branches.into_iter().map(|name| (name, "magit-branch-local".into())));
    labels.extend(remotes.into_iter().map(|name| (name, "magit-branch-remote".into())));
    labels
}

impl StatusData {
    pub fn insert(&mut self, key: impl Into<String>, output: String) { self.outputs.insert(key.into(), output); }

    /// The branch and upstream discovered by the asynchronous status read.  Remote
    /// transients use this completed data rather than running Git on the UI thread.
    pub fn branch_and_upstream(&self) -> (String, String) {
        let branch = self.outputs.get("status").and_then(|status| status.lines().next())
            .and_then(|line| line.strip_prefix("## ")).unwrap_or("HEAD");
        let (branch, upstream) = branch.split_once("...").unwrap_or((branch, ""));
        (branch.to_owned(), upstream.split_whitespace().next().unwrap_or("").to_owned())
    }

    /// Builds the status document from Git data.  The section tree is created alongside
    /// rendering data; it never has to infer structure by searching display text.
    pub fn document(&self) -> StatusDocument {
        let status = self.outputs.get("status").map(String::as_str).unwrap_or_default();
        let subject = self.outputs.get("subject").map(String::as_str).unwrap_or_default().trim();
        let branch = status.lines().next().and_then(|line| line.strip_prefix("## ")).unwrap_or("HEAD");
        let (local, upstream) = branch.split_once("...").unwrap_or((branch, ""));
        let upstream = upstream.split_whitespace().next().unwrap_or_default();
        let stopped_rebase = !self.outputs.get("rebase-patch").map(String::as_str).unwrap_or_default().is_empty();
        let mut prefix = String::new();
        if let Some(error) = self.outputs.get("rebase-error").filter(|error| !error.is_empty()) { prefix.push_str(error); prefix.push('\n'); }
        // During a rebase HEAD is detached.  Magit uses the detached commit
        // header, rather than porcelain's literal `HEAD (no branch)`.
        let mut onto = self.outputs.get("rebase-onto").map(String::as_str).unwrap_or_default().trim().split('\0');
        let onto_full = onto.next().unwrap_or_default();
        let onto_short = onto.next().unwrap_or_default();
        let onto_subject = onto.next().unwrap_or_default();
        if stopped_rebase && !onto_short.is_empty() { prefix.push_str(&format!("Head:     {onto_short} {onto_subject}\n")); }
        else { prefix.push_str(&format!("Head:     {local} {subject}\n")); }
        let mut revert_head = self.outputs.get("revert-head").map(String::as_str).unwrap_or_default().trim().split('\0');
        let revert_hash = revert_head.next().unwrap_or_default();
        let revert_subject = revert_head.next().unwrap_or_default();
        let mut revert_onto = self.outputs.get("revert-onto").map(String::as_str).unwrap_or_default().trim().split('\0');
        let revert_onto_hash = revert_onto.next().unwrap_or_default();
        let revert_onto_subject = revert_onto.next().unwrap_or_default();
        if !revert_hash.is_empty() {
            prefix.push_str(&format!("\nReverting\nwork {revert_hash} {revert_subject}\nonto {revert_onto_hash} {revert_onto_subject}\n"));
        }
        if stopped_rebase {
            let branch = self.outputs.get("rebase-branch").map(String::as_str).unwrap_or("HEAD").trim();
            let mut current = self.outputs.get("rebase-head").map(String::as_str).unwrap_or_default().trim().split('\0');
            let current_hash = current.next().unwrap_or_default();
            let current_subject = current.next().unwrap_or_default();
            // Magit calls the currently conflicting commit `join`; once its resolution
            // is staged it is the sequencer's working commit (`work`).
            let step = if status.lines().skip(1).any(|line| line.starts_with("UU ")) { "join" } else { "work" };
            if !onto_full.is_empty() && !current_hash.is_empty() {
                prefix.push_str(&format!("\nRebasing {branch} onto {onto_full}\n{step} {current_hash} {current_subject}\nonto {onto_short} {onto_subject}\n"));
            }
        }
        if !upstream.is_empty() {
            let upstream_subject = self.outputs.get("upstream-subject").map(String::as_str).unwrap_or_default().trim();
            prefix.push_str(&format!("Merge:    {upstream} {upstream_subject}\n"));
        }
        let push_target = self.push_target(local);
        if let Some(push_target) = push_target.as_deref() {
            let push_subject = self.outputs.get("push-subject").map(String::as_str).unwrap_or_default().trim();
            prefix.push_str(&format!("Push:     {push_target} {push_subject}\n"));
        }
        prefix.push('\n');

        let entries = status.lines().skip(1).filter_map(parse_status).collect::<Vec<_>>();
        let untracked = entries.iter().filter(|entry| entry.0 == "??").map(|entry| entry.1.clone()).collect::<Vec<_>>();
        let unstaged = entries.iter().filter(|entry| entry.0.as_bytes().get(1).is_some_and(|code| *code != b' ' && *code != b'?'))
            .map(|(status, file)| (*status, file.as_str())).collect::<Vec<_>>();
        let staged = entries.iter().filter(|entry| entry.0.as_bytes().first().is_some_and(|code| *code != b' ' && *code != b'?'))
            .map(|(status, file)| (*status, file.as_str())).collect::<Vec<_>>();
        let mut sections = Vec::new();
        if !untracked.is_empty() {
            sections.push(group("untracked", "Untracked files", untracked.into_iter().map(|file| leaf("file", file.clone(), format!("{file}\n"))).collect()));
        }
        if !unstaged.is_empty() {
            let mut diff = self.outputs.get("unstaged-diff").cloned().unwrap_or_default();
            // `git diff --cc` prints ordinary `diff --git` blocks for paths without conflicts
            // (already in the unstaged diff); only its combined `diff --cc` blocks are unmerged.
            let unmerged = self.outputs.get("unmerged-diff").map(String::as_str).unwrap_or_default();
            let mut in_combined = false;
            for line in unmerged.split_inclusive('\n') {
                if line.starts_with("diff --") { in_combined = line.starts_with("diff --cc "); }
                if in_combined { diff.push_str(line); }
            }
            sections.push(change_group("unstaged", "Unstaged changes", unstaged, Some(&diff)));
        }
        if !staged.is_empty() {
            let mut section = change_group("staged", "Staged changes", staged, self.outputs.get("staged-diff").map(String::as_str));
            // Sequencer status is inserted before changes; its refreshed staged
            // file details stay expanded with the active sequence, as in Magit.
            if stopped_rebase || !revert_hash.is_empty() { for file in &mut section.children { file.hidden = false; } }
            sections.push(section);
        }
        let stashes = self.outputs.get("stashes").map(String::as_str).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        if !stashes.is_empty() {
            sections.push(group("stashes", "Stashes", stashes.into_iter().map(|stash| leaf("stash", stash.clone(), format!("{stash}\n"))).collect()));
        }
        let unpushed = self.outputs.get("unpushed").map(String::as_str).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(|line| {
            let mut fields = line.split('\0');
            let hash = fields.next().unwrap_or_default();
            let refs = parse_refs(fields.next().unwrap_or_default());
            let subject = fields.next().unwrap_or_default();
            ([hash, &refs.join(" "), subject].into_iter().filter(|field| !field.is_empty()).collect::<Vec<_>>().join(" "), refs)
        }).collect::<Vec<_>>();
        if !upstream.is_empty() && !unpushed.is_empty() {
            let mut section = group("unpushed", &format!("Unmerged into {upstream}"), Vec::new());
            section.children = unpushed.into_iter().map(|(commit, refs)| commit_leaf(commit, refs)).collect();
            section.text = format!("Unmerged into {upstream} ({})\n", section.children.len());
            sections.push(section);
        } else {
            let recent = self.outputs.get("recent").map(String::as_str).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(|line| {
                let mut fields = line.split('\0'); let hash = fields.next().unwrap_or_default();
                // Magit displays local refs before remote refs even when Git's
                // decoration order puts the remote first after an update-ref.
                let refs = parse_refs(fields.next().unwrap_or_default());
                let subject = fields.next().unwrap_or_default();
                ([hash, &refs.join(" "), subject].into_iter().filter(|field| !field.is_empty()).collect::<Vec<_>>().join(" "), refs)
            }).collect::<Vec<_>>();
            if !recent.is_empty() { sections.push(recent_group(recent)); }
        }
        let unpulled = self.outputs.get("unpulled").map(String::as_str).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(|line| {
            let mut fields = line.split('\0');
            let hash = fields.next().unwrap_or_default();
            let refs = parse_refs(fields.next().unwrap_or_default());
            let subject = fields.next().unwrap_or_default();
            ([hash, &refs.join(" "), subject].into_iter().filter(|field| !field.is_empty()).collect::<Vec<_>>().join(" "), refs)
        }).collect::<Vec<_>>();
        if !upstream.is_empty() && !unpulled.is_empty() {
            let mut section = group("unpulled", &format!("Unpulled from {upstream}"), Vec::new());
            section.children = unpulled.into_iter().map(|(commit, refs)| commit_leaf(commit, refs)).collect();
            section.text = format!("Unpulled from {upstream} ({})\n", section.children.len());
            sections.push(section);
        }
        StatusDocument { prefix, sections }
    }

    /// Magit derives the push branch from `branch.<name>.pushRemote`, falling
    /// back to `remote.pushDefault`; without either it omits the header.
    fn push_target(&self, branch: &str) -> Option<String> {
        let branch_remote = self.outputs.get("push-remotes").and_then(|output| output.lines().find_map(|line| {
            let (key, remote) = line.split_once(' ')?;
            (key == format!("branch.{branch}.pushRemote")).then_some(remote)
        }));
        branch_remote.or_else(|| self.outputs.get("push-default").map(String::as_str).filter(|remote| !remote.trim().is_empty()))
            .map(|remote| format!("{}/{}", remote.trim(), branch))
    }

    /// The default message Magit offers when creating a stash.  An empty
    /// minibuffer answer selects this complete `On BRANCH: HASH SUBJECT` value.
    pub fn stash_message_default(&self) -> String {
        let branch = self.branch_and_upstream().0;
        let (hash, subject) = self.outputs.get("recent").and_then(|recent| recent.lines().next()).map(|line| {
            let mut fields = line.split('\0');
            (fields.next().unwrap_or_default(), fields.nth(1).unwrap_or_default())
        }).unwrap_or(("", ""));
        if hash.is_empty() { format!("On {branch}: ") } else { format!("On {branch}: {hash} {subject}") }
    }

    /// The default stash selection and its display text.  Git's porcelain
    /// `stash push -m MESSAGE` stores `On BRANCH: MESSAGE`; Magit's plumbing
    /// stores MESSAGE directly, so normalize the former to the same UI value.
    pub fn stash_default(&self) -> Option<(String, String)> {
        let branch = self.branch_and_upstream().0;
        let stash = self.outputs.get("stashes")?.lines().next()?;
        let (reference, message) = stash.split_once(' ')?;
        let message = message.strip_prefix(&format!("On {branch}: ")).unwrap_or(message);
        Some((reference.to_owned(), format!("{reference} {message}")))
    }

    /// The most recently committed local branch other than the checked-out one.
    /// `magit-read-other-branch-or-commit` uses that previous branch after excluding
    /// the current branch and any branch at point.  The status read's decorated
    /// recent commits already supplies this without another blocking Git query.
    pub fn previous_branch(&self) -> Option<String> {
        let current = self.branch_and_upstream().0;
        self.outputs.get("recent")?.lines().find_map(|line| {
            let mut fields = line.split('\0');
            let _hash = fields.next()?;
            fields.next()?.split(", ").find_map(|reference| {
                let branch = reference.strip_prefix("HEAD -> ").unwrap_or(reference)
                    .strip_prefix("refs/heads/").unwrap_or(reference);
                (!branch.contains(' ') && !branch.starts_with("tag: ") && branch != current).then(|| branch.to_owned())
            })
        })
    }

    /// Exact status face spans, including folded diff text.  Emacs keeps that
    /// text in the buffer with invisible properties, so its face coordinates do
    /// not collapse when a file section is folded.
    pub fn faces(&self) -> Vec<(usize, usize, String)> { self.faces_at_point(None) }

    /// Faces are laid out against Magit's complete status text, including the
    /// level-two hunk bodies whose visibility is tracked separately by sections.
    pub fn faces_at_point(&self, point: Option<usize>) -> Vec<(usize, usize, String)> {
        let mut document = self.document();
        show_all(&mut document.sections);
        let _ = document.render();
        document.faces_at_point(point)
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
    patch: Option<String>,
    /// Ref labels on a recent-commit row, retained separately from its normalized text.
    refs: Vec<String>,
}

impl Section {
    fn new(section_type: &str, value: impl Into<String>, text: String) -> Self {
        Self { section_type: section_type.into(), value: value.into(), start: 0, end: 0, heading: 0..0, children: Vec::new(), hidden: false, text, body: String::new(), patch: None, refs: Vec::new() }
    }
}

/// Point information captured before a status refresh.  The identity is the
/// root-to-leaf `(type, value)` lineage used by `magit-section-ident`.
#[derive(Clone, Debug)]
pub(crate) struct SectionPosition {
    identity: Vec<(String, String)>,
    next: Vec<Vec<(String, String)>>,
    line: usize,
    column: usize,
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

    /// Face spans used by Magit's status presentation.  The ranges are character
    /// offsets, matching buffer point and Emacs text properties.
    pub fn faces(&self) -> Vec<(usize, usize, String)> { self.faces_at_point(None) }

    /// Status hunk bodies are painted after redisplay.  Compute that display
    /// layer from the same document spans the public accessor and renderer use.
    pub fn faces_at_point(&self, point: Option<usize>) -> Vec<(usize, usize, String)> {
        let mut faces = Vec::new();
        let mut offset = 0;
        for line in self.prefix.lines() {
            if let Some(branch) = line.strip_prefix("Head:     ").and_then(|line| line.split_whitespace().next()) {
                let start = offset + "Head:     ".chars().count();
                let face = if branch.chars().all(|character| character.is_ascii_hexdigit()) { "magit-hash" } else { "magit-branch-local" };
                faces.push((start, start + branch.chars().count(), face.into()));
            }
            if let Some(error) = line.strip_prefix("GitError! ") {
                faces.push((offset, offset + "GitError! ".chars().count(), "magit-section-heading".into()));
                let message_end = error.find("  [Type $").unwrap_or(error.len());
                let message_start = offset + "GitError! ".chars().count();
                faces.push((message_start, message_start + error[..message_end].chars().count(), "error".into()));
                if let Some(key) = line.find('$') { faces.push((offset + key, offset + key + 1, "help-key-binding".into())); }
            }
            if line.starts_with("Rebasing ") || line == "Reverting" { faces.push((offset, offset + line.chars().count(), "magit-section-heading".into())); }
            if let Some(hash) = line.strip_prefix("join ").and_then(|line| line.split_whitespace().next()) {
                faces.push((offset, offset + "join".chars().count(), "magit-sequence-part".into()));
                let start = offset + "join ".chars().count(); faces.push((start, start + hash.chars().count(), "magit-hash".into()));
            }
            if let Some(hash) = line.strip_prefix("onto ").and_then(|line| line.split_whitespace().next()) {
                faces.push((offset, offset + "onto".chars().count(), "magit-sequence-head".into()));
                let start = offset + "onto ".chars().count(); faces.push((start, start + hash.chars().count(), "magit-hash".into()));
            }
            if let Some(remote) = line.strip_prefix("Merge:    ").or_else(|| line.strip_prefix("Push:     ")) {
                let remote = remote.split_whitespace().next().unwrap_or_default();
                let label = if line.starts_with("Merge:") { "Merge:    " } else { "Push:     " };
                let start = offset + label.chars().count();
                faces.push((start, start + remote.chars().count(), "magit-branch-remote".into()));
            }
            offset += line.chars().count() + 1;
        }
        let current = self.prefix.lines().find_map(|line| line.strip_prefix("Head:     ")).and_then(|line| line.split_whitespace().next()).unwrap_or_default();
        let upstream = self.prefix.lines().find_map(|line| line.strip_prefix("Merge:    ")).and_then(|line| line.split_whitespace().next()).unwrap_or_default();
        for section in &self.sections { status_faces(section, current, upstream, point, &mut faces); }
        faces
    }

    /// Returns the file section containing point, even when the point is in a nested hunk.
    pub fn file_at(&self, point: usize) -> Option<&Section> {
        self.sections.iter().find_map(|section| file_at(section, point))
    }

    pub fn change_at(&self, point: usize) -> Option<(&str, &Section, Option<&str>)> {
        let group = self.sections.iter().find(|section| point >= section.start && point < section.end)?;
        let file = file_at(group, point)?;
        let patch = section_at(group, point).and_then(|section| (section.section_type == "hunk").then_some(section.patch.as_deref()).flatten());
        Some((&group.section_type, file, patch))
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

    /// Captures the current section identity and relative line/column before a refresh.
    /// This mirrors `magit-section-get-relative-position` and preserves the old tree's
    /// sibling relationships for `magit-section-goto-successor` fallback.
    pub(crate) fn capture_position(&self, point: usize, contents: &str) -> Option<SectionPosition> {
        let path = self.section_path_at(point)?;
        let section = section_at_path(&self.sections, &path)?;
        let before = contents.chars().skip(section.start).take(point.saturating_sub(section.start)).collect::<String>();
        let line = before.chars().filter(|character| *character == '\n').count();
        let column = before.chars().rev().take_while(|character| *character != '\n').count();
        let mut next = Vec::new();
        self.related_identities(&path, &mut next);
        Some(SectionPosition { identity: self.identity_at_path(&path), next, line, column })
    }

    /// Implements magit-section-goto-successor: same identity at the old relative
    /// position, then a status related section, next sibling, previous sibling, or parent.
    pub(crate) fn goto_successor(&self, saved: &SectionPosition, contents: &str) -> Option<usize> {
        if let Some(section) = self.section_for_identity(&saved.identity) {
            return Some(relative_point(contents, section, saved.line, saved.column));
        }
        saved.next.iter().find_map(|identity| self.section_for_identity(identity).map(|section| section.start))
    }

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

    fn identity_at_path(&self, path: &[usize]) -> Vec<(String, String)> {
        let mut sections = &self.sections;
        let mut identity = Vec::with_capacity(path.len());
        for index in path {
            let section = &sections[*index];
            identity.push((section.section_type.clone(), section.value.clone()));
            sections = &section.children;
        }
        identity
    }

    fn section_for_identity(&self, identity: &[(String, String)]) -> Option<&Section> {
        let (first, rest) = identity.split_first()?;
        let section = self.sections.iter().find(|section| section.section_type == first.0 && section.value == first.1)?;
        section_for_identity(section, rest)
    }

    fn related_identities(&self, path: &[usize], related: &mut Vec<Vec<(String, String)>>) {
        let section = section_at_path(&self.sections, path).expect("captured section exists");
        if let Some(other) = match section.section_type.as_str() {
            "staged" => Some("unstaged"),
            "unstaged" => Some("staged"),
            // A detached stopped rebase has no upstream range, so Magit's
            // unpushed section becomes Recent commits after the refresh.
            "unpushed" => Some("recent"),
            _ => None,
        } {
            related.push(vec![(other.into(), "nil".into())]);
        }
        let (index, parent) = path.split_last().expect("section path is nonempty");
        let siblings = if parent.is_empty() { &self.sections } else { &section_at_path(&self.sections, parent).expect("parent exists").children };
        if let Some(sibling) = siblings.get(index + 1) {
            let mut identity = self.identity_at_path(parent);
            identity.push((sibling.section_type.clone(), sibling.value.clone()));
            related.push(identity);
        }
        if let Some(index) = index.checked_sub(1) {
            let sibling = &siblings[index];
            let mut identity = self.identity_at_path(parent);
            identity.push((sibling.section_type.clone(), sibling.value.clone()));
            related.push(identity);
        }
        if !parent.is_empty() {
            related.push(self.identity_at_path(parent));
            self.related_identities(parent, related);
        }
    }
}

fn section_for_identity<'a>(section: &'a Section, identity: &[(String, String)]) -> Option<&'a Section> {
    let Some((first, rest)) = identity.split_first() else { return Some(section); };
    let child = section.children.iter().find(|child| child.section_type == first.0 && child.value == first.1)?;
    section_for_identity(child, rest)
}

fn relative_point(contents: &str, section: &Section, line: usize, column: usize) -> usize {
    let characters = contents.chars().collect::<Vec<_>>();
    let mut point = section.start;
    for _ in 0..line {
        let newline = characters[point..section.end].iter().position(|character| *character == '\n');
        let Some(newline) = newline else { return section.end.saturating_sub(1); };
        point += newline + 1;
    }
    let line_end = characters[point..section.end].iter().position(|character| *character == '\n').map(|offset| point + offset).unwrap_or(section.end);
    (point + column).min(line_end).min(section.end.saturating_sub(1))
}

fn status_faces(section: &Section, current_branch: &str, upstream_branch: &str, point: Option<usize>, faces: &mut Vec<(usize, usize, String)>) {
    match section.section_type.as_str() {
        "untracked" | "unstaged" | "staged" | "stashes" | "unpushed" | "unpulled" | "recent" => {
            let heading = section.text.trim_end();
            let name = heading.split(" (").next().unwrap_or(heading);
            let name_end = section.start + name.chars().count();
            if let Some(prefix) = match section.section_type.as_str() {
                "unpushed" => Some("Unmerged into "),
                "unpulled" => Some("Unpulled from "),
                _ => None,
            } {
                faces.push((section.start, section.start + prefix.chars().count(), "magit-section-heading".into()));
                faces.push((section.start + prefix.chars().count(), name_end, "magit-branch-remote".into()));
            } else { faces.push((section.start, name_end, "magit-section-heading".into())); }
            if !matches!(section.section_type.as_str(), "unpushed" | "unpulled") && let Some(count) = heading.strip_prefix(name).and_then(|suffix| suffix.strip_prefix(' ')) {
                let count_start = name_end;
                if matches!(section.section_type.as_str(), "stashes" | "untracked") {
                    // The stash and untracked headings' complete ` (N)` carry one child-count face.
                    faces.push((count_start, count_start + count.chars().count() + 1, "magit-section-child-count".into()));
                } else if count.len() >= 2 {
                    // Magit's other section headings split the count before the closing paren.
                    faces.push((count_start, count_start + count.chars().count() - 1, "magit-section-child-count".into()));
                    faces.push((count_start + count.chars().count(), count_start + count.chars().count() + 1, "magit-section-child-count".into()));
                }
            }
        }
        "stash" => {
            let reference = section.text.split_whitespace().next().unwrap_or_default();
            faces.push((section.start, section.start + reference.chars().count(), "magit-hash".into()));
        }
        "file" => {
            let face = if section.text == format!("{}\n", section.value) { "magit-filename" } else { "magit-diff-file-heading" };
            faces.push((section.start, section.heading.end.saturating_sub(1), face.into()));
        }
        "hunk" if section.start < section.end => {
            faces.push((section.start, section.heading.end, "magit-diff-hunk-heading".into()));
            let highlight = point.is_some_and(|point| section.start <= point && point < section.end);
            let mut offset = section.heading.end;
            for line in section.body.split_inclusive('\n') {
                let Some(face) = (match line.chars().next() {
                    Some('+') => Some("magit-diff-added"),
                    Some('-') => Some("magit-diff-removed"),
                    Some(' ') => Some("magit-diff-context"),
                    _ => None,
                }) else { offset += line.chars().count(); continue; };
                let face = if highlight { format!("{face}-highlight") } else { face.into() };
                faces.push((offset, offset + line.chars().count(), face));
                offset += line.chars().count();
            }
        }
        "hunk" => {},
        "commit" => {
            let hash = section.text.split_whitespace().next().unwrap_or_default();
            if !hash.is_empty() {
                let hash_end = section.start + hash.chars().count();
                faces.push((section.start, hash_end, "magit-hash".into()));
                let mut start = hash_end + 1;
                for branch in &section.refs {
                    let face = if branch == "@" { "magit-head" }
                        else if branch == current_branch { "magit-branch-current" }
                        else if branch == upstream_branch {
                            if branch.contains('/') { "(magit-branch-upstream magit-branch-remote)" }
                            else { "(magit-branch-upstream magit-branch-local)" }
                        }
                        else if branch.starts_with("tag: ") { "magit-tag" }
                        else if branch.contains('/') && current_branch.chars().all(|character| character.is_ascii_hexdigit()) { "magit-branch-remote-head" }
                        else if branch.contains('/') { "magit-branch-remote" }
                        else { "magit-branch-local" };
                    faces.push((start, start + branch.chars().count(), face.into()));
                    start += branch.chars().count() + 1;
                }
            }
        }
        _ => {}
    }
    for child in &section.children { status_faces(child, current_branch, upstream_branch, point, faces); }
}

fn show_all(sections: &mut [Section]) {
    for section in sections {
        // A status file's folded body already carries the hunk text.  Hunk
        // children remain folded so rendering does not insert it a second time.
        if section.section_type != "hunk" { section.hidden = false; }
        show_all(&mut section.children);
    }
}

fn group(section_type: &str, heading: &str, children: Vec<Section>) -> Section {
    let mut section = Section::new(section_type, "nil", format!("{heading} ({})\n", children.len()));
    section.children = children;
    section.body = "\n".into();
    section
}

fn leaf(section_type: &str, value: String, text: String) -> Section { Section::new(section_type, value, text) }
fn parse_refs(output: &str) -> Vec<String> {
    let mut refs = output.split(", ").filter(|reference| !reference.is_empty()).map(|reference| {
        let reference = reference.strip_prefix("HEAD -> ").unwrap_or(reference);
        if reference == "HEAD" { "@".into() } else { reference.strip_prefix("refs/heads/").unwrap_or(reference).to_owned() }
    }).filter(|reference| !reference.ends_with("/HEAD")).collect::<Vec<_>>();
    refs.sort_by_key(|reference| reference.starts_with("refs/remotes/") || reference.contains('/'));
    refs
}

fn commit_leaf(commit: String, refs: Vec<String>) -> Section {
    let mut section = leaf("commit", commit.clone(), format!("{commit}\n"));
    section.refs = refs;
    section
}

fn recent_group(commits: Vec<(String, Vec<String>)>) -> Section {
    let mut section = Section::new("recent", "nil", "Recent commits\n".into());
    section.children = commits.into_iter().map(|(commit, refs)| commit_leaf(commit, refs)).collect();
    section.body = "\n".into(); section
}

fn change_group(section_type: &str, heading: &str, entries: Vec<(&str, &str)>, diff: Option<&str>) -> Section {
    let mut children = entries.into_iter().map(|entry| {
        let label = if section_type == "unstaged" { worktree_label(entry.0) } else { index_label(entry.0) };
        let mut file = leaf("file", entry.1.to_owned(), format!("{label}   {}\n", entry.1));
        let diff = diff_for_file(diff.unwrap_or_default(), entry.1);
        file.children = diff_hunks(&diff);
        file.body = visible_diff(Some(&diff));
        // Magit exposes a combined conflict diff at status level two even
        // though ordinary file diffs start folded.
        file.hidden = label != "unmerged" && !file.body.is_empty();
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

/// Gets the new-side filename from Git's `diff --git` header.  Prefer the
/// `+++` line because Git may quote either header form depending on its config.
fn diff_header_path(header: &str) -> Option<String> {
    if let Some(path) = header.strip_prefix("diff --cc ") { return Some(path.to_owned()); }
    let paths = header.strip_prefix("diff --git ")?;
    if paths.starts_with('"') {
        let (_, paths) = git_path_token(paths)?;
        let (new_path, _) = git_path_token(paths)?;
        return new_path.strip_prefix("b/").map(str::to_owned);
    }
    paths.split_once(" b/").map(|(_, new_path)| format!("b/{new_path}"))
        .and_then(|path| path.strip_prefix("b/").map(str::to_owned))
}

fn diff_file_path(line: &str, prefix: &str) -> Option<String> {
    let path = line.strip_prefix(prefix)?;
    let path = if path.starts_with('"') { git_path_token(path)?.0 } else { path.trim_end_matches('\t').to_owned() };
    // Revision buffers request `--no-prefix`, whereas status diffs retain
    // Git's a/b paths.  The side selected below is the side that exists.
    Some(path.strip_prefix("a/").or_else(|| path.strip_prefix("b/")).unwrap_or(&path).to_owned())
}

/// Decodes one Git pathname token.  Quoted tokens use Git's C-style escapes;
/// octal escapes are bytes and are decoded as UTF-8 only after collection.
fn git_path_token(input: &str) -> Option<(String, &str)> {
    let input = input.strip_prefix(' ' ).unwrap_or(input);
    if !input.starts_with('"') {
        let end = input.find(' ').unwrap_or(input.len());
        return Some((input[..end].to_owned(), &input[end..]));
    }
    let bytes = input.as_bytes();
    let mut decoded = Vec::new();
    let mut index = 1;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => return String::from_utf8(decoded).ok().map(|path| (path, &input[index + 1..])),
            b'\\' => {
                index += 1;
                let escaped = *bytes.get(index)?;
                match escaped {
                    b't' => decoded.push(b'\t'),
                    b'n' => decoded.push(b'\n'),
                    b'"' => decoded.push(b'"'),
                    b'\\' => decoded.push(b'\\'),
                    b'0'..=b'7' => {
                        let second = *bytes.get(index + 1)?;
                        let third = *bytes.get(index + 2)?;
                        if !matches!(second, b'0'..=b'7') || !matches!(third, b'0'..=b'7') { return None; }
                        decoded.push((escaped - b'0') * 64 + (second - b'0') * 8 + third - b'0');
                        index += 2;
                    }
                    _ => return None,
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    None
}

/// Splits Git's complete diff stream into its file blocks once.  Status and revision
/// renderers both use the same path and hunk parsers on these blocks.
fn diff_blocks(diff: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current = String::new();
    for line in diff.split_inclusive('\n') {
        if line.starts_with("diff --git ") && !current.is_empty() {
            blocks.push(current);
            current = String::new();
        }
        current.push_str(line);
    }
    if !current.is_empty() { blocks.push(current); }
    blocks
}

fn diff_for_file(diff: &str, file: &str) -> String {
    // `git diff --cc` begins a combined conflict block with `diff --cc`,
    // which lacks the ordinary `diff --git` two-path header.
    let combined = format!("diff --cc {file}\n");
    if let Some(start) = diff.find(&combined) {
        let rest = &diff[start..];
        let end = rest[combined.len()..].find("\ndiff --").map(|offset| combined.len() + offset + 1).unwrap_or(rest.len());
        return rest[..end].to_owned();
    }
    diff_blocks(diff).into_iter().find(|block| diff_block_path(block).as_deref() == Some(file)).unwrap_or_default()
}

/// Git's `+++ b/<name>` is unambiguous for a complete diff block.  The
/// `diff --git` header remains the fallback for binary or otherwise header-only
/// blocks, where its two paths are parsed below.
fn diff_block_path(block: &str) -> Option<String> {
    let old = block.lines().find_map(|line| diff_file_path(line, "--- "));
    let new = block.lines().find_map(|line| diff_file_path(line, "+++ "));
    new.filter(|path| path != "/dev/null").or_else(|| old.filter(|path| path != "/dev/null"))
        .or_else(|| block.lines().next().and_then(diff_header_path))
}

fn diff_hunks(diff: &str) -> Vec<Section> {
    let mut hunks = Vec::new();
    let mut header = String::new();
    let mut current: Option<Section> = None;
    for line in diff.split_inclusive('\n') {
        if line.starts_with("@@") {
            if let Some(section) = current.take() { hunks.push(section); }
            let mut section = Section::new("hunk", hunk_value(line), line.to_owned());
            section.hidden = true;
            section.patch = Some(format!("{header}{line}"));
            current = Some(section);
        } else if let Some(section) = current.as_mut() {
            section.body.push_str(line);
            section.patch.as_mut().expect("hunk has patch").push_str(line);
        } else {
            header.push_str(line);
        }
    }
    if let Some(section) = current { hunks.push(section); }
    hunks
}

fn hunk_value(line: &str) -> String {
    let mut ranges = line.split_whitespace().filter(|part| part.starts_with('-') || part.starts_with('+'));
    match (ranges.next(), ranges.next()) {
        (Some(old), Some(new)) => {
            let old = &old[1..];
            let new = &new[1..];
            let (old_start, old_count) = old.split_once(',').unwrap_or((old, "1"));
            let (new_start, new_count) = new.split_once(',').unwrap_or((new, "1"));
            format!("(nil ({old_start} {old_count}) ({new_start} {new_count}))")
        }
        _ => line.trim_end().to_owned(),
    }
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
        let body_start = text.chars().count();
        text.push_str(&section.body);
        // Folded hunk sections are represented by the file's diff body at status
        // level two, but still need accurate character ranges for commands at point.
        if section.section_type == "file" {
            let mut offset = 0;
            for hunk in &mut section.children {
                let length = hunk.text.chars().count() + hunk.body.chars().count();
                hunk.start = body_start + offset;
                hunk.heading = hunk.start..hunk.start + hunk.text.chars().count();
                hunk.end = hunk.start + length;
                offset += length;
            }
        }
    }
    section.end = text.chars().count();
}

fn section_at(section: &Section, point: usize) -> Option<&Section> {
    if point < section.start || point >= section.end { return None; }
    section.children.iter().find_map(|child| section_at(child, point)).or(Some(section))
}

fn find_section<'a>(section: &'a Section, section_type: &str, value: &str) -> Option<&'a Section> {
    if section.section_type == section_type && section.value == value { return Some(section); }
    section.children.iter().find_map(|child| find_section(child, section_type, value))
}

fn file_at(section: &Section, point: usize) -> Option<&Section> {
    if point < section.start || point >= section.end { return None; }
    section.children.iter().find_map(|child| file_at(child, point))
        .or_else(|| (section.section_type == "file").then_some(section))
}

fn path_at(sections: &[Section], point: usize, prefix: &mut Vec<usize>) -> Option<Vec<usize>> {
    for (index, section) in sections.iter().enumerate() {
        if point < section.start || point >= section.end { continue; }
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

fn parse_status(line: &str) -> Option<(&str, String)> {
    let mut characters = line.chars();
    let first = characters.next()?;
    let second = characters.next()?;
    (characters.next() == Some(' ')).then(|| {
        let status_end = first.len_utf8() + second.len_utf8();
        let path = &line[status_end + 1..];
        git_path_token(path).map(|(path, _)| (&line[..status_end], path))
    }).flatten()
}
fn worktree_label(status: &str) -> &'static str { if status.contains('U') { "unmerged" } else { match status.as_bytes().get(1) { Some(b'M') => "modified", Some(b'D') => "deleted", _ => "changed" } } }
fn index_label(status: &str) -> &'static str { if status.contains('U') { "unmerged" } else { match status.as_bytes().first() { Some(b'A') => "new file", Some(b'M') => "modified", Some(b'D') => "deleted", _ => "changed" } } }

fn inherit(new: &mut [Section], old: &[Section]) {
    for section in new {
        if let Some(previous) = old.iter().find(|previous| previous.section_type == section.section_type && previous.value == section.value) {
            section.hidden = previous.hidden;
            inherit(&mut section.children, &previous.children);
        }
    }
}
