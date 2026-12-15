//! Transient popup menus, laid out the way Emacs 31.1 `transient.el` draws them.
//!
//! A menu is a list of top-level groups separated by blank lines.  A column group prints its
//! heading on its own line and one element per line.  A columns group prints its optional heading,
//! then its columns side by side: every cell is aligned to its column's stop, and each stop is the
//! previous stop plus that column's widest cell plus two (`transient--column-stops`).  An empty
//! element still aligns to its stop, so it leaves trailing spaces; a missing cell inserts nothing.
//! Elements above the default display level (4) are not listed here; their column headings stay.

pub type Text = std::borrow::Cow<'static, str>;

/// One element of a group.
#[derive(Clone, Debug)]
pub enum Item {
    /// A switch such as `-a` / `--all`.
    Switch { key: Text, description: Text, argument: Text },
    /// An option such as `-A` / `--author=`, optionally with a default value.
    Option { key: Text, description: Text, argument: Text, value: Option<Text> },
    /// Mutually exclusive switches such as `--[topo|author-date|date]-order`.
    Choices { key: Text, description: Text, prefix: Text, choices: &'static [&'static str], suffix: Text },
    /// A command that exits the popup (`stack` when it opens another prefix).
    Suffix { key: Text, description: Text, stack: bool },
    /// An unavailable suffix, drawn by transient with its no-op and inapt faces.
    Inapt { key: Text, description: Text },
    /// A Git variable with its configured/default value and finite choices.
    Config { key: Text, description: Text, choices: Text, value: Text, default: Option<Text> },
    /// A Git variable whose value is not chosen from a finite list.  The key is absent for
    /// `branch.<name>.remote`, which Magit presents as the continuation of its merge row.
    Value { key: Option<Text>, description: Text, value: Text, exit: bool, inactive: bool },
    /// The empty string element, used by Magit to leave a row blank.
    Blank,
}

/// A group of elements.
#[derive(Clone, Debug)]
pub enum Group {
    Column { heading: Option<Text>, items: Vec<Item> },
    Columns { heading: Option<Text>, columns: Vec<Group> },
}

/// A complete transient prefix.
#[derive(Clone, Debug)]
pub struct Menu {
    pub key: char,
    pub groups: Vec<Group>,
    /// Arguments enabled when the popup opens (the prefix's `:value`).
    pub defaults: &'static [&'static str],
}

/// A face run over character offsets of the rendered text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceRun {
    pub start: usize,
    pub end: usize,
    pub face: &'static str,
}

/// What a key does in an open popup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyResult {
    /// The key starts a multi-event infix key (`-`, `=`, `+`); wait for the next event.
    Pending,
    /// An infix changed; redraw.
    Toggled,
    /// A suffix ran; close the popup and run it with the current arguments.
    Suffix(Text),
    /// No binding: transient reports it and stays open.
    Unbound,
}

/// An open popup: its menu, enabled arguments and any pending infix prefix.
#[derive(Clone, Debug)]
pub struct Active {
    pub menu: Menu,
    arguments: Vec<String>,
    pending: String,
}

struct Rendered {
    text: String,
    faces: Vec<FaceRun>,
}

impl Rendered {
    fn new() -> Self { Self { text: String::new(), faces: Vec::new() } }
    fn column(&self) -> usize { self.text.rsplit('\n').next().unwrap_or("").chars().count() }
    fn push(&mut self, text: &str, face: Option<&'static str>) {
        let start = self.text.chars().count();
        self.text.push_str(text);
        if let Some(face) = face.filter(|_| !text.is_empty()) {
            self.faces.push(FaceRun { start, end: start + text.chars().count(), face });
        }
    }
    fn append(&mut self, other: Rendered) {
        let offset = self.text.chars().count();
        self.text.push_str(&other.text);
        self.faces.extend(other.faces.into_iter().map(|run| FaceRun { start: run.start + offset, end: run.end + offset, face: run.face }));
    }
    fn align_to(&mut self, stop: usize) {
        let column = self.column();
        if column < stop { self.text.push_str(&" ".repeat(stop - column)); }
    }
}

impl Active {
    pub fn new(menu: Menu) -> Self {
        let arguments = menu.defaults.iter().map(|argument| (*argument).to_owned()).collect();
        Self { menu, arguments, pending: String::new() }
    }

    /// Enabled arguments in menu order, as Magit passes them to git.
    pub fn arguments(&self) -> Vec<String> { self.arguments.clone() }

    pub fn is_enabled(&self, argument: &str) -> bool { self.arguments.iter().any(|enabled| enabled == argument) }

    /// Feeds one key event (a single character) to the popup.
    pub fn key(&mut self, character: char) -> KeyResult {
        let sequence = format!("{}{}", self.pending, character);
        let mut prefix_of_some = false;
        let mut found = None;
        each_item(&self.menu.groups, &mut |item| {
            let key = item_key(item);
            if key.is_empty() { return; }
            if key == sequence && found.is_none() { found = Some(item.clone()); }
            else if key.starts_with(&sequence) { prefix_of_some = true; }
        });
        match found {
            Some(Item::Switch { argument, .. }) => {
                self.pending.clear();
                if let Some(index) = self.arguments.iter().position(|enabled| enabled == argument.as_ref()) { self.arguments.remove(index); }
                else { self.arguments.push(argument.into_owned()); }
                KeyResult::Toggled
            }
            Some(Item::Suffix { key, .. }) => { self.pending.clear(); KeyResult::Suffix(key) }
            Some(Item::Value { key: Some(key), exit: true, .. }) => { self.pending.clear(); KeyResult::Suffix(key) }
            // Options, choices, and staying variable rows read a value from the minibuffer; not supported yet.
            Some(_) => { self.pending.clear(); KeyResult::Unbound }
            None if prefix_of_some => { self.pending = sequence; KeyResult::Pending }
            None => { self.pending.clear(); KeyResult::Unbound }
        }
    }

    /// The popup buffer text.
    pub fn render(&self) -> String { self.render_with_faces().0 }

    /// The popup buffer text and its face runs.
    pub fn render_with_faces(&self) -> (String, Vec<FaceRun>) {
        let mut out = Rendered::new();
        for (index, group) in self.menu.groups.iter().enumerate() {
            if index > 0 { out.push("\n", None); }
            self.insert_group(&mut out, group);
        }
        (out.text, out.faces)
    }

    /// Lines the popup occupies (its window shows exactly its text).
    pub fn height(&self) -> usize { self.render().matches('\n').count() }

    fn insert_group(&self, out: &mut Rendered, group: &Group) {
        match group {
            Group::Column { heading, items } => {
                if let Some(heading) = heading { self.heading(out, heading); out.push("\n", None); }
                for item in items {
                    let cell = self.format(item);
                    if cell.text.is_empty() { continue; }
                    out.append(cell);
                    out.push("\n", None);
                }
            }
            Group::Columns { heading, columns } => {
                if let Some(heading) = heading { self.heading(out, heading); out.push("\n", None); }
                let cells: Vec<Vec<Rendered>> = columns.iter().map(|column| self.column_cells(column)).collect();
                let mut stops = Vec::with_capacity(cells.len());
                let mut stop = 0;
                for column in &cells {
                    stops.push(stop);
                    stop += column.iter().map(|cell| cell.text.chars().count()).max().unwrap_or(0) + 2;
                }
                let rows = cells.iter().map(Vec::len).max().unwrap_or(0);
                let mut cells: Vec<std::vec::IntoIter<Rendered>> = cells.into_iter().map(Vec::into_iter).collect();
                for _ in 0..rows {
                    let mut line = Rendered::new();
                    for (column, stop) in cells.iter_mut().zip(&stops) {
                        if let Some(cell) = column.next() {
                            line.align_to(*stop);
                            line.append(cell);
                        }
                    }
                    out.append(line);
                    out.push("\n", None);
                }
            }
        }
    }

    fn heading(&self, out: &mut Rendered, heading: &str) {
        if let Some(branch) = heading.strip_prefix("Configure ").filter(|branch| !branch.contains(' ')) {
            out.push("Configure ", Some("transient-heading"));
            out.push(branch, Some("magit-branch-local"));
            return;
        }
        if heading.starts_with("Pull into ") && heading.contains('/') && heading.ends_with(" from") {
            out.push("Pull into ", Some("transient-heading"));
            out.push(&heading[10..heading.len() - 5], Some("magit-branch-remote"));
            out.push(" from", Some("transient-heading"));
            return;
        }
        for (prefix, suffix) in [("Push ", " to"), ("Pull into ", " from"), ("Rebase ", " onto")] {
            // Magit prints a missing branch as a plain `nil` inside the heading face.
            if let Some(branch) = heading.strip_prefix(prefix).and_then(|text| text.strip_suffix(suffix)).filter(|branch| *branch != "nil") {
                out.push(prefix, Some("transient-heading"));
                out.push(branch, Some("magit-branch-local"));
                out.push(suffix, Some("transient-heading"));
                return;
            }
        }
        out.push(heading, Some("transient-heading"));
    }

    fn column_cells(&self, column: &Group) -> Vec<Rendered> {
        let Group::Column { heading, items } = column else { return Vec::new(); };
        let mut cells = Vec::new();
        if let Some(heading) = heading {
            let mut cell = Rendered::new();
            cell.push(heading, Some("transient-heading"));
            cells.push(cell);
        }
        cells.extend(items.iter().map(|item| self.format(item)));
        cells
    }

    fn format(&self, item: &Item) -> Rendered {
        let mut out = Rendered::new();
        match item {
            Item::Config { key, description, choices, value, default } => {
                out.push(" ", None); out.push(key, Some("transient-key-stay")); out.push(" ", None); out.push(description, None);
                // magit--git-variable:choices: a configured choice is active; when there is
                // a default, an unset value selects it.  Variables without a default keep all
                // choices inactive while unset.
                out.push(" ", None);
                let active = (!value.is_empty()).then_some(value.as_ref()).or(default.as_deref());
                let mut inactive = String::from("[");
                for (index, choice) in choices.split('|').chain(default.iter().map(|value| value.as_ref())).enumerate() {
                    if index > 0 { inactive.push('|'); }
                    if Some(choice) == active {
                        out.push(&inactive, Some("transient-inactive-value"));
                        inactive.clear();
                        out.push(choice, Some("transient-value"));
                    } else { inactive.push_str(choice); }
                }
                inactive.push(']');
                out.push(&inactive, Some("transient-inactive-value"));
            }
            Item::Value { key, description, value, exit, inactive } => {
                match key {
                    Some(key) => {
                        out.push(" ", None);
                        out.push(key, Some(if *exit { "transient-key-exit" } else { "transient-key-stay" }));
                        out.push(" ", None);
                    }
                    None => out.push("   ", None),
                }
                out.push(description, None);
                out.push(" ", None);
                out.push(value, Some(if *inactive { "transient-inactive-value" } else { "transient-argument" }));
            }
            Item::Blank => {}
            Item::Suffix { key, description, stack } => {
                out.push(" ", None);
                let stack = *stack || ((*key == "C" || (*key == "m" && self.menu.key == 'f')) && matches!(self.menu.key, 'P' | 'F' | 'f'));
                out.push(key, Some(if stack { "transient-key-stack" } else { "transient-key-exit" }));
                out.push(" ", None);
                // A remote not configured yet is a bold placeholder followed by what the suffix
                // will do about it ("pushRemote, setting that", "@{upstream}, creating it").
                if matches!(self.menu.key, 'P' | 'F' | 'f' | 'r') && matches!(&**key, "p" | "u") && description.contains(", ") {
                    let (remote, rest) = description.split_once(',').unwrap_or((description, ""));
                    out.push(remote, Some("bold"));
                    if !rest.is_empty() { out.push(",", None); }
                    out.push(rest, None);
                } else {
                    let face = (matches!(self.menu.key, 'P' | 'F' | 'f' | 'r') && matches!(&**key, "p" | "u")).then_some("magit-branch-remote");
                    out.push(description, face);
                }
            }
            Item::Inapt { key, description } => {
                out.push(" ", None);
                out.push(key, Some("transient-key-noop"));
                out.push(" ", None);
                out.push(description, Some("transient-inapt-suffix"));
            }
            Item::Switch { key, description, argument } => {
                self.infix_head(&mut out, key, description);
                let face = if self.is_enabled(argument) { "transient-argument" } else { "transient-inactive-argument" };
                out.push(argument, Some(face));
                out.push(")", None);
            }
            Item::Option { key, description, argument, value } => {
                self.infix_head(&mut out, key, description);
                match value {
                    Some(value) => { out.push(argument, Some("transient-argument")); out.push(value, Some("transient-value")); }
                    None => out.push(argument.strip_suffix('=').unwrap_or(argument), Some("transient-inactive-argument")),
                }
                out.push(")", None);
            }
            Item::Choices { key, description, prefix, choices, suffix } => {
                self.infix_head(&mut out, key, description);
                out.push(prefix, Some("transient-inactive-argument"));
                out.push("[", Some("transient-delimiter"));
                for (index, choice) in choices.iter().enumerate() {
                    if index > 0 { out.push("|", Some("transient-delimiter")); }
                    out.push(choice, Some("transient-inactive-value"));
                }
                out.push("]", Some("transient-delimiter"));
                out.push(suffix, Some("transient-inactive-argument"));
                out.push(")", None);
            }
        }
        out
    }

    fn infix_head(&self, out: &mut Rendered, key: &str, description: &str) {
        out.push(" ", None);
        out.push(key, Some("transient-key-stay"));
        out.push(" ", None);
        out.push(description, None);
        out.push(" (", None);
    }
}

fn item_key(item: &Item) -> &str {
    match item {
        Item::Switch { key, .. } | Item::Option { key, .. } | Item::Choices { key, .. } | Item::Suffix { key, .. } | Item::Config { key, .. } => key,
        Item::Inapt { .. } => "",
        Item::Value { key: Some(key), .. } => key,
        Item::Value { key: None, .. } | Item::Blank => "",
    }
}

fn each_item(groups: &[Group], visit: &mut impl FnMut(&Item)) {
    for group in groups {
        match group {
            Group::Column { items, .. } => items.iter().for_each(&mut *visit),
            Group::Columns { columns, .. } => each_item(columns, visit),
        }
    }
}

fn switch(key: impl Into<Text>, description: impl Into<Text>, argument: impl Into<Text>) -> Item { Item::Switch { key: key.into(), description: description.into(), argument: argument.into() } }
fn option(key: impl Into<Text>, description: impl Into<Text>, argument: impl Into<Text>) -> Item { Item::Option { key: key.into(), description: description.into(), argument: argument.into(), value: None } }
fn suffix(key: impl Into<Text>, description: impl Into<Text>) -> Item { Item::Suffix { key: key.into(), description: description.into(), stack: false } }
fn column(heading: impl Into<Text>, items: Vec<Item>) -> Group { Group::Column { heading: Some(heading.into()), items } }
fn bare(items: Vec<Item>) -> Group { Group::Column { heading: None, items } }

/// Builds the repository-dependent remote menus after the asynchronous status gather has
/// established the checked-out branch and its upstream.
pub fn remote_menu(key: char, branch: &str, upstream: &str, rebase: &str, push_remote: &str) -> Option<Menu> {
    let branch = branch.to_owned();
    let no_upstream = upstream.is_empty();
    let upstream = upstream.to_owned();
    let remote = upstream.split_once('/').map(|(remote, _)| remote.to_owned()).unwrap_or_else(|| "origin".into());
    let push_remote: Text = if push_remote.is_empty() { "pushRemote, setting that".into() } else if key == 'f' { push_remote.to_owned().into() } else { format!("{push_remote}/{branch}").into() };
    let push_upstream: Text = if no_upstream { "@{upstream}, creating it".into() } else { upstream.clone().into() };
    let pull_upstream: Text = if no_upstream { "@{upstream}, setting that".into() } else { upstream.clone().into() };
    let pull_target: Text = if no_upstream { "nil".into() } else { upstream.into() };
    let menu = match key {
        'P' => Menu { key, defaults: &[], groups: vec![
            column("Arguments", vec![switch("-f", "Force with lease", "--force-with-lease"), switch("-F", "Force", "--force"), switch("-h", "Disable hooks", "--no-verify"), switch("-n", "Dry run", "--dry-run"), switch("-T", "Include all tags", "--tags"), switch("-t", "Include related annotated tags", "--follow-tags")]),
            column(format!("Push {branch} to"), vec![suffix("p", push_remote), suffix("u", push_upstream), suffix("e", "elsewhere")]),
            Group::Columns { heading: Some("Push".into()), columns: vec![bare(vec![suffix("o", "another branch"), suffix("r", "explicit refspecs"), suffix("m", "matching branches")]), bare(vec![suffix("T", "a tag"), suffix("t", "all tags")])] },
            column("Configure", vec![suffix("C", "Set variables...")]),
        ]},
        'F' => Menu { key, defaults: &[], groups: vec![
            column("Arguments", vec![switch("-f", "Fast-forward only", "--ff-only"), option("-r", "Rebase local commits", "--rebase="), switch("-F", "Force", "--force")]),
            column(format!("Pull into {branch} from"), vec![suffix("p", push_remote.clone()), suffix("u", pull_upstream), suffix("e", "elsewhere")]),
            column(format!("Pull into {pull_target} from"), vec![]),
            column("Configure", vec![Item::Config { key: "r".into(), description: format!("branch.{branch}.rebase").into(), choices: "true|merges|interactive|false".into(), value: rebase.to_owned().into(), default: Some("default:false".into()) }, suffix("C", "variables...")]),
        ]},
        'f' => Menu { key, defaults: &[], groups: vec![
            column("Arguments", vec![switch("-p", "Prune deleted branches", "--prune"), switch("-t", "Fetch all tags", "--tags"), switch("-F", "Force", "--force")]),
            column("Fetch from", vec![suffix("p", push_remote), suffix("u", remote), suffix("e", "elsewhere"), suffix("a", "all remotes")]),
            column("Fetch", vec![suffix("o", "another branch"), suffix("r", "explicit refspec"), suffix("m", "submodules")]),
            column("Configure", vec![suffix("C", "variables...")]),
        ]},
        _ => return None,
    };
    Some(menu)
}

/// Builds `magit-branch` after its asynchronous configuration reads complete.
/// Builds `magit-rebase` after the asynchronous remote context has established
/// its upstream and push-remote targets.
pub fn rebase_menu(branch: &str, upstream: &str, push_remote: &str) -> Menu {
    let push_remote: Text = if push_remote.is_empty() { "pushRemote, setting that".into() } else { format!("{push_remote}/{branch}").into() };
    let upstream: Text = if upstream.is_empty() { "@{upstream}, setting that".into() } else { upstream.to_owned().into() };
    Menu { key: 'r', defaults: &["--autostash"], groups: vec![
        column("Arguments", vec![
            switch("-k", "Keep empty commits", "--keep-empty"),
            switch("-r", "Rebase merges", "--rebase-merges"),
            switch("-u", "Update branches", "--update-refs"),
            switch("-d", "Use author date as committer date", "--committer-date-is-author-date"),
            switch("-t", "Use current time as author date", "--ignore-date"),
            switch("-a", "Autosquash", "--autosquash"),
            switch("-A", "Autostash", "--autostash"),
            switch("-i", "Interactive", "--interactive"),
            switch("-h", "Disable hooks", "--no-verify"),
        ]),
        column(format!("Rebase {branch} onto"), vec![suffix("p", push_remote), suffix("u", upstream), suffix("e", "elsewhere")]),
        Group::Columns { heading: Some("Rebase".into()), columns: vec![
            bare(vec![suffix("i", "interactively"), suffix("s", "a subset")]),
            bare(vec![suffix("m", "to modify a commit"), suffix("w", "to reword a commit"), suffix("k", "to remove a commit")]),
            bare(vec![suffix("f", "to autosquash")]),
        ] },
    ] }
}

/// Builds Magit's reduced sequencer menu while a rebase is stopped.
pub fn rebase_in_progress_menu() -> Menu {
    Menu { key: 'r', defaults: &[], groups: vec![column("Actions", vec![
        suffix("r", "Continue"), suffix("s", "Skip"), suffix("e", "Edit"), suffix("a", "Abort"),
    ])] }
}

/// Builds `magit-revert`'s sequencer variant while `REVERT_HEAD` exists.
pub fn revert_in_progress_menu() -> Menu {
    Menu { key: 'V', defaults: &[], groups: vec![column("Actions", vec![
        suffix("V", "Continue"), suffix("s", "Skip"), suffix("a", "Abort"),
    ])] }
}

pub fn branch_menu(branch: &str, values: &std::collections::HashMap<String, String>) -> Menu {
    let value = |name: &str| values.get(name).filter(|value| !value.is_empty()).cloned().unwrap_or_else(|| "unset".into());
    // Magit labels an explicit Git `false` as its `default:false` choice, rather than
    // treating it as a configured branch/repository override.
    let configured = |name: &str| values.get(name).filter(|value| value.as_str() != "false").cloned().unwrap_or_default();
    // The asynchronous context read supplies every configured remote; the
    // transient must not fit its variable choices to the fixture's `origin`.
    let remotes = values.get("remotes").map(|remotes| remotes.lines().filter(|remote| !remote.is_empty()).collect::<Vec<_>>().join("|")).unwrap_or_default();
    Menu { key: 'b', defaults: &[], groups: vec![
        column(format!("Configure {branch}"), vec![
            Item::Value { key: Some("d".into()), description: format!("branch.{branch}.description").into(), value: value("description").into(), exit: true, inactive: true },
            Item::Value { key: Some("u".into()), description: format!("branch.{branch}.merge").into(), value: value("merge").into(), exit: false, inactive: false },
            Item::Value { key: None, description: format!("branch.{branch}.remote").into(), value: value("remote").into(), exit: false, inactive: false },
            Item::Config { key: "r".into(), description: format!("branch.{branch}.rebase").into(), choices: "true|merges|interactive|false".into(), value: configured("rebase").into(), default: Some("default:false".into()) },
            Item::Config { key: "p".into(), description: format!("branch.{branch}.pushRemote").into(), choices: remotes.clone().into(), value: configured("push-remote").into(), default: None },
        ]),
        column("Configure repository defaults", vec![
            Item::Config { key: "R".into(), description: "pull.rebase".into(), choices: "true|merges|interactive|false".into(), value: configured("pull-rebase").into(), default: Some("default:false".into()) },
            Item::Config { key: "P".into(), description: "remote.pushDefault".into(), choices: remotes.into(), value: configured("push-default").into(), default: None }, 
            suffix("B", "Update default branch"),
        ]),
        // Both real infixes are above transient's default level four, so the heading remains
        // while its body is empty.
        column("Arguments", vec![]),
        Group::Columns { heading: None, columns: vec![
            column("Checkout", vec![suffix("b", "branch/revision"), suffix("l", "local branch")]),
            column("", vec![suffix("c", "new branch"), suffix("s", "new spin-off")]),
            column("Create", vec![suffix("n", "new branch"), suffix("S", "new spin-out")]),
            column("Do", vec![Item::Suffix { key: "C".into(), description: "configure...".into(), stack: true }, suffix("m", "rename"), suffix("x", "reset"), suffix("k", "delete")]),
            // The source's final all-hidden column still contributes its empty first cell,
            // which leaves the trailing heading padding produced by transient's column stops.
            bare(vec![Item::Blank]),
        ]},
    ] }
}

/// The Magit prefix bound to `key` in a status buffer, for the menus implemented so far.
pub fn menu(key: char) -> Option<Menu> {
    let menu = match key {
        // magit-commit.el `magit-commit`.
        'c' => Menu { key, defaults: &["--verbose"], groups: vec![
            column("Arguments", vec![
                switch("-a", "Stage all modified and deleted files", "--all"),
                switch("-e", "Allow empty commit", "--allow-empty"),
                switch("-v", "Show diff of changes to be committed", "--verbose"),
                switch("-n", "Disable hooks", "--no-verify"),
                switch("-R", "Claim authorship and reset author date", "--reset-author"),
                option("-A", "Override the author", "--author="),
                option("-C", "Reuse commit message", "--reuse-message="),
                option("-c", "Reedit commit message", "--reedit-message="),
            ]),
            Group::Columns { heading: None, columns: vec![
                column("Create", vec![suffix("c", "Commit")]),
                column("Edit HEAD", vec![suffix("e", "Extend"), Item::Blank, suffix("a", "Amend"), Item::Blank, suffix("w", "Reword")]),
                column("Edit", vec![suffix("f", "Fixup"), suffix("s", "Squash"), suffix("A", "Alter"), suffix("n", "Augment"), suffix("W", "Revise")]),
                column("Edit and rebase", vec![suffix("F", "Instant fixup"), suffix("S", "Instant squash"), Item::Blank, Item::Blank]),
                column("Spread across commits", vec![]),
            ]},
        ]},
        // magit-log.el `magit-log`.
        'l' => Menu { key, defaults: &["-n256", "--graph", "--decorate"], groups: vec![
            column("Commit limiting", vec![
                Item::Option { key: "-n".into(), description: "Limit number of commits".into(), argument: "-n".into(), value: Some("256".into()) },
                option("-A", "Limit to author", "--author="),
                option("-F", "Search messages", "--grep="),
                option("-G", "Search changes", "-G"),
                option("-S", "Search occurrences", "-S"),
                option("-L", "Trace line evolution", "-L"),
            ]),
            column("History simplification", vec![
                switch("-D", "Simplify by decoration", "--simplify-by-decoration"),
                option("--", "Limit to files", "--"),
                switch("-f", "Follow renames when showing single-file log", "--follow"),
            ]),
            column("Commit ordering", vec![
                Item::Choices { key: "-o".into(), description: "Order commits by".into(), prefix: "--".into(), choices: &["topo", "author-date", "date"], suffix: "-order".into() },
                switch("-r", "Reverse order", "--reverse"),
            ]),
            column("Formatting", vec![
                switch("-g", "Show graph", "--graph"),
                switch("-c", "Show graph in color", "--color"),
                switch("-d", "Show refnames", "--decorate"),
                switch("=S", "Show signatures", "--show-signature"),
                switch("-h", "Show header", "++header"),
                switch("-p", "Show diffs", "--patch"),
                switch("-s", "Show diffstats", "--stat"),
            ]),
            Group::Columns { heading: None, columns: vec![
                column("Log", vec![suffix("l", "current"), suffix("o", "other"), suffix("u", "related")]),
                column("", vec![suffix("L", "local branches"), suffix("b", "all branches"), suffix("a", "all references")]),
                column("Reflog", vec![suffix("r", "current"), suffix("O", "other"), suffix("H", "HEAD")]),
                column("Other", vec![Item::Suffix { key: "s".into(), description: "shortlog".into(), stack: true }]),
            ]},
        ]},
        // magit-diff.el `magit-diff`.
        'd' => Menu { key, defaults: &["--no-ext-diff", "--stat"], groups: vec![
            column("Limit arguments", vec![
                option("--", "Limit to files", "--"),
                option("-i", "Ignore submodules", "--ignore-submodules="),
                switch("-b", "Ignore whitespace changes", "--ignore-space-change"),
                switch("-w", "Ignore all whitespace", "--ignore-all-space"),
            ]),
            column("Context arguments", vec![
                option("-U", "Context lines", "-U"),
                switch("-W", "Show surrounding functions", "--function-context"),
            ]),
            column("Tune arguments", vec![
                option("-A", "Diff algorithm", "--diff-algorithm="),
                option("-X", "Diff merges", "--diff-merges="),
                option("-M", "Detect renames", "-M"),
                switch("-x", "Disallow external diff drivers", "--no-ext-diff"),
                switch("-s", "Show stats", "--stat"),
                switch("=g", "Show signature", "--show-signature"),
            ]),
            Group::Columns { heading: Some("Actions".into()), columns: vec![
                bare(vec![suffix("d", "Dwim"), suffix("r", "Diff range"), suffix("p", "Diff paths")]),
                bare(vec![suffix("u", "Diff unstaged"), suffix("s", "Diff staged"), suffix("w", "Diff worktree")]),
                bare(vec![suffix("c", "Show commit"), suffix("t", "Show stash")]),
            ]},
        ]},

        // magit-stash.el `magit-stash`.
        'z' => Menu { key, defaults: &[], groups: vec![
            column("Arguments", vec![
                switch("-u", "Also save untracked files", "--include-untracked"),
                switch("-a", "Also save untracked and ignored files", "--all"),
            ]),
            Group::Columns { heading: None, columns: vec![
                column("Stash", vec![suffix("z", "both"), suffix("i", "index"), suffix("w", "worktree"), suffix("x", "keeping index")]),
                column("Snapshot", vec![suffix("Z", "both"), suffix("I", "index"), suffix("W", "worktree"), suffix("r", "to wip ref")]),
                column("Use", vec![suffix("a", "Apply"), suffix("p", "Pop"), suffix("k", "Drop")]),
                column("Inspect", vec![suffix("l", "List"), suffix("v", "Show")]),
                column("Transform", vec![suffix("b", "Branch"), suffix("B", "Branch here"), suffix("f", "Format patch")]),
            ]},
        ]},
        // magit-gitignore.el `magit-gitignore`.
        'i' => Menu { key, defaults: &[], groups: vec![
            column("Gitignore", vec![
                suffix("t", "shared at toplevel (.gitignore)"),
                suffix("s", "shared in subdirectory (path/to/.gitignore)"),
                suffix("p", "privately (.git/info/exclude)"),
                Item::Inapt { key: "g".into(), description: "privately for all repositories (core.excludesfile is not set)".into() },
            ]),
            column("Skip worktree", vec![]),
            column("Assume unchanged", vec![]),
        ]},
        // magit-sequence.el `magit-revert`.
        'V' => Menu { key, defaults: &["--edit"], groups: vec![
            column("Arguments", vec![
                option("-m", "Replay merge relative to parent", "--mainline="),
                switch("-e", "Edit commit message", "--edit"),
                switch("-E", "Don't edit commit message", "--no-edit"),
                option("=s", "Strategy", "--strategy="),
            ]),
            column("Actions", vec![suffix("V", "Revert commit(s)"), suffix("v", "Revert changes")]),
        ]},
        _ => return None,
    };
    Some(menu)
}
