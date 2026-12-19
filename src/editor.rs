//! Window-independent editor core: buffer, keys, echo area, and mruby.

use std::{
    cell::{Ref, RefCell, RefMut},
    collections::{HashMap, HashSet},
    fs,
    io,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    str::FromStr,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    buffer::Buffer,
    buffers::BufferList,
    clipboard::{Clipboard, SystemClipboard},
    keys::{default_global_keymap, run_builtin, DispatchOutcome, Dispatcher, Key, KeyBase, KeySequence, Keymap, Modifiers},
    mouse::{click_count, MouseButton, MouseEvent, MouseEventKind, MouseKey, MousePosition, Press, Tracker, WheelDirection, WheelEvent},
    killring::KillRing,
    minibuffer::{InputResult, Minibuffer, MinibufferKind, MinibufferView},
    multiple_cursors::Cursor,
    ruby::Ruby,
    scratch::{self, Evaluation},
    render::{FaceRun, FakeCursorRenderInput, WindowRenderInput, WindowRenderLayout},
    git::{GitCommand, GitManager},
    process::{run_with_stdin, ProcessCompletion, ProcessManager},
    direnv::Manager as DirenvManager,
    lsp::{Manager as LspManager, ServerKey},
    windows::{Axis, WindowSnapshot, Windows},
};

/// Runs OPERATION through the sudo-compatible COMMAND without ever letting the
/// password reach it.  A cached credential (or a NOPASSWD rule) makes sudo run
/// the operation without reading stdin, so the password goes only to a separate
/// validation (`-k` ignores the cache, `-v` runs nothing), and the operation runs
/// with `-n`, which fails instead of reading a password from its input.
fn sudo_run(command: &[String], password: &str, operation: &[String], input: &[u8]) -> Result<Vec<u8>, String> {
    let mut validate = command.to_vec();
    validate.extend(["-k", "-p", "", "-v"].map(String::from));
    let mut secret = password.as_bytes().to_vec();
    secret.push(b'\n');
    run_with_stdin(&validate, &secret)?;
    let mut run = command.to_vec();
    run.push("-n".into());
    run.extend(operation.iter().cloned());
    run_with_stdin(&run, input)
}

fn canonical_server_path(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    fs::canonicalize(path).or_else(|_| {
        if path.is_absolute() { Ok(path.to_path_buf()) } else { std::env::current_dir().map(|directory| directory.join(path)) }
    }).unwrap_or_else(|_| path.to_path_buf())
}

struct UndoVisualizerSession {
    source: String,
    opening_node: usize,
    saved_windows: Windows,
}

struct RspecSession {
    process_id: u64,
    generation: u64,
    directory: PathBuf,
    errors: Vec<(PathBuf, usize)>,
    error_index: usize,
}

struct SibSession {
    process_id: u64,
    generation: u64,
    buffer_id: u64,
    buffer_name: String,
    line: usize,
    column: usize,
    revision: u64,
    stdout: String,
}

struct BabelSession {
    process_id: u64,
    generation: u64,
    buffer_id: u64,
    buffer_name: String,
    revision: u64,
    end: usize,
    old_results_end: usize,
    results: String,
    result: Option<String>,
    raw_result: bool,
    stdout: String,
}

struct State {
    buffers: BufferList,
    windows: Windows,
    /// Frame size in columns and window-area lines (same units as `window_layout`). Defaults to
    /// the 80x24 frame the window recordings were made in; the front end reports the real size.
    frame_size: (usize, usize),
    /// Usable text cells of the selected window, excluding its line-number margin.
    word_wrap_width: usize,
    /// Desired display cell for successive visual C-n/C-p motions.
    visual_goal_column: Option<usize>,
    /// Bounded wrapped-row checkpoints for hot visual motion and mouse queries.
    row_index: crate::wrap::RowIndex,
    keymap: Keymap,
    mode_keymaps: HashMap<String, Keymap>,
    org_global_cycle: usize,
    /// Numeric universal argument supplied before the next command.
    prefix_argument: Option<usize>,
    prefix_argument_has_digits: bool,
    dispatcher: Dispatcher,
    echo_message: String,
    /// A prefix becomes visible after the user's recorded 0.4 second idle delay.
    which_key_due: Option<Instant>,
    which_key: Option<crate::which_key::Popup>,
    /// Corfu's 0.05-second idle deadline; completion scanning happens only when it fires.
    corfu_due: Option<Instant>,
    corfu_popup: Option<crate::corfu::Popup>,
    /// Eldoc-box hover waits 0.6 seconds after point settles.
    hover_due: Option<Instant>,
    hover_suppressed_until: Option<Instant>,
    hover_popup: Option<crate::hover::Popup>,
    /// C-h opens which-key's one-key paging dispatcher.
    which_key_paging: bool,
    /// Echo text visible before the current dispatched key cleared the area.
    /// Commands with no message can retain it, as Emacs's command loop does.
    previous_echo_message: String,
    last_command_error: Option<String>,
    ruby_commands: Vec<String>,
    /// In-session Emacs minibuffer histories, newest accepted item first.
    minibuffer_history: Vec<String>,
    extended_command_history: Vec<String>,
    file_name_history: Vec<PathBuf>,
    advised_commands: HashSet<String>,
    global_minor_modes: HashMap<String, bool>,
    after_init_ran: bool,
    winner_enabled: bool,
    winner_history: Vec<Windows>,
    winner_index: usize,
    /// ivy-count-format set from Ruby (`Editor.counter_format = ...`); None = ivy default.
    counter_format: Option<String>,
    /// Privilege helper prefix, configured from Ruby. Passwords are always stdin.
    sudo_command: Vec<String>,
    should_quit: bool,
    /// Opt-in application data directory; library editors leave this unset and never write $HOME.
    data_directory: Option<PathBuf>,
    /// Most-recent-first saved file places, loaded only after `set_data_directory`.
    saved_places: Vec<crate::save_place::Place>,
    /// Most-recent-first visited files for Consult's recent-file source.
    recent_files: Vec<PathBuf>,
    kill_ring: KillRing,
    clipboard: Option<Box<dyn Clipboard>>,
    last_clipboard_text: Option<String>,
    clipboard_failure_reported: bool,
    /// An active keyboard-created region awaiting lazy PRIMARY publication.
    primary_selection_due: Option<Instant>,
    /// Text last published to PRIMARY, so an unchanged region is not published again.
    last_primary_text: Option<String>,
    last_yank: Option<YankState>,
    last_command_was_kill: bool,
    last_command_was_self_insert: bool,
    /// Additional cursors, keyed by buffer name. Their offsets are Rope character offsets.
    /// A cursor set is deliberately buffer-local, like multiple-cursors overlays in Emacs.
    multiple_cursors: HashMap<String, Vec<Cursor>>,
    /// Point/mark pairs before each expand; any unrelated command clears it.
    expand_region_history: Vec<(usize, Option<usize>)>,
    minibuffer: Option<(Minibuffer, MinibufferCallback)>,
    embark_menu: Option<EmbarkTarget>,
    ruby_request: Option<RubyRequest>,
    ruby_command_waiting_for_minibuffer: bool,
    ruby_command_dispatch: bool,
    ruby_key_read: Option<RubyKeyRead>,
    org_export_dispatcher: Option<OrgExportDispatcher>,
    ripgrep: Option<RipgrepSearch>,
    /// Original text and writable fields while an Embark grep export is in wgrep.
    wgrep: Option<crate::wgrep::Session>,
    next_ripgrep_generation: u64,
    yank_preview: Option<YankState>,
    /// Default for newly opened Dired buffers. Each listing retains its own toggle state.
    dired_omit: bool,
    dired_listings: HashMap<String, crate::dired::Listing>,
    /// Last global-auto-revert metadata sweep; checks are bounded to once per interval.
    last_auto_revert_check: Instant,
    /// User-confirmed divergence (mouse-m10 L4): C-wheel scale is frame-wide.
    text_scale_amount: i32,
    /// Default face height in tenths of a point, as Emacs's `:height` uses it.
    /// Integer tenths preserve exact 0.5-point H-[ / H-] round trips.
    default_font_size_tenths: i32,
    magit_status: Option<MagitStatusSession>,
    magit_log: Option<MagitLogSession>,
    magit_revision: Option<MagitRevisionSession>,
    magit_diff: Option<MagitDiffSession>,
    next_magit_request_id: u64,
    /// Monotonic owner identity for serialized multi-step Magit workflows.
    next_magit_operation_id: u64,
    /// A completed stash refresh returns to the beginning of the status buffer,
    /// matching Magit's refresh after creating or popping a stash.
    reset_magit_status_point: bool,
    magit_stash: Option<MagitStashSession>,
    magit_stash_recovery: Option<String>,
    magit_spin: Option<MagitSpinSession>,
    /// A Magit spin-out guard message that must outlive its successful Git completion.
    magit_spin_notice: Option<String>,
    magit_remote_context: Option<MagitRemoteContext>,
    magit_completion: Option<MagitCompletionSession>,
    /// A private ignore rule awaiting Git's worktree-aware exclude-file path.
    magit_ignore: Option<MagitIgnoreSession>,
    /// The log-style commit selector used before an interactive rebase.
    magit_interactive_select: Option<MagitInteractiveSelect>,
    transient: Option<TransientSession>,
    undo_visualizer: Option<UndoVisualizerSession>,
    /// One with-editor-style Git session.  Commit, rebase continuation, and future
    /// editor-backed Magit commands all hand their message file through this channel.
    magit_editor: Option<MagitWaitingEditorSession>,
    /// Base environment for Git processes that need one (Emacs's `process-environment`);
    /// None inherits the editor's own environment.
    process_environment: Option<Vec<(std::ffi::OsString, std::ffi::OsString)>>,
    /// Files opened by waiting server clients; only these are eligible for C-x #.
    server_buffers: HashSet<PathBuf>,
    /// Waiting-client buffers that did not exist before the server opened them.
    /// C-x # kills these, while it only buries buffers the user already visited.
    server_created_buffers: HashSet<PathBuf>,
    /// File selected by C-x # for the editor server to release waiting clients.
    server_edit: Option<PathBuf>,
    /// Ruby major-mode hooks enqueue commands here; Editor starts them after the hook returns.
    lsp_start_requests: Vec<Vec<String>>,
    /// Buffer-local Ruby formatter procs enqueue JSON-RPC work for the next poll.
    lsp_format_requests: Vec<u64>,
    /// One recorded rspec-mode compilation, replaced without asking (M15 L7).
    rspec: Option<RspecSession>,
    next_rspec_generation: u64,
    /// Tests may override the portable default `$HOME/code/screencasts` through Ruby.
    rspec_screencasts_root: Option<PathBuf>,
    /// rspec-mode's last directory and command; `rspec-rerun` repeats it verbatim.
    last_rspec_command: Option<(PathBuf, Vec<String>)>,
    last_rspec_failure: Option<String>,
    /// User snippets: config dir first, then the read-only Emacs fallback. Tests override both through Editor.set_default.
    snippets_config_dir: Option<PathBuf>,
    snippets_fallback_dir: Option<PathBuf>,
    snippet_session: Option<crate::snippets::Session>,
    /// One current-buffer Seeing Is Believing invocation (M15 S6).
    sib: Option<SibSession>,
    next_sib_generation: u64,
    babel: Option<BabelSession>,
    next_babel_generation: u64,
}

#[derive(Clone)]
struct MagitRemoteContext {
    request_id: u64,
    repository: PathBuf,
    key: char,
    branch: String,
    pending: usize,
    values: HashMap<String, String>,
    queued_keys: Vec<Key>,
}

/// An asynchronous read which supplies an Ivy Magit prompt.  Magit obtains
/// completion candidates before entering the minibuffer; retaining that
/// boundary keeps Git work off the UI thread.
struct MagitCompletionSession {
    request_id: u64,
    repository: PathBuf,
    kind: MagitCompletionKind,
}

enum MagitCompletionKind {
    Checkout { arguments: Vec<String>, default: String },
    StartingPoint { arguments: Vec<String>, default: String },
    RebaseTarget { arguments: Vec<String> },
    RevertCommit { arguments: Vec<String>, default: String, no_commit: bool },
    StashPop,
}

/// Carries the user-selected rule across the asynchronous Git path lookup.
struct MagitIgnoreSession {
    repository: PathBuf,
    target: String,
    rule: Option<String>,
    operation_id: u64,
}

/// The ordered Git phases of `magit--branch-spinoff`.  Each mutation is only
/// queued after the previous one succeeds, so moving the source ref can never
/// make commits unreachable when branch creation or upstream setup fails.
struct MagitSpinSession {
    repository: PathBuf,
    current: String,
    branch: String,
    checkout: bool,
    notice: Option<String>,
    upstream: Option<String>,
    base: Option<String>,
    phase: MagitSpinPhase,
    operation_id: u64,
}

#[derive(Clone, Copy)]
enum MagitSpinPhase { CheckExisting, CheckModified, MergeBase, Create, MoveSource }

struct TransientSession {
    active: crate::transient::Active,
    saved_windows: Windows,
    buffer_name: String,
}

struct MagitInteractiveSelect {
    repository: PathBuf,
    buffer_name: String,
    /// The rebase transient's active infixes, retained through commit selection.
    arguments: Vec<String>,
    faces: Vec<(usize, usize, String)>,
}

struct MagitStashSession {
    repository: PathBuf,
    message: String,
    object: Option<String>,
    push_with_untracked: bool,
    operation_id: u64,
}

struct MagitWaitingEditorSession {
    repository: PathBuf,
    saved_windows: Windows,
    /// Private directory where git's waiting editor announces the file and reads its exit status.
    channel: PathBuf,
    /// The Git completion tag that owns this session.
    tag: String,
    operation_id: u64,
    /// COMMIT_EDITMSG once git announced it.
    file: Option<PathBuf>,
    /// The editor's exit status once C-c C-c (0) or C-c C-k (1) released it.
    outcome: Option<i32>,
}

/// `git-rebase-mode-show-keybindings` (git-rebase.el:854-903) replaces Git's
/// generated Commands section with descriptions of the active mode bindings.
/// Keep the command/key relation here, rather than trusting the Git version's
/// changing help prose.
/// Font-lock subset from git-rebase.el:803-852.  Offsets are character offsets,
/// matching Emacs buffer properties and the editor's Magit face API.
fn git_rebase_faces(text: &str) -> Vec<(usize, usize, String)> {
    let mut faces = Vec::new(); let mut offset = 0; let mut fixup_description = false; let mut commands = false;
    for line in text.split_inclusive('\n') {
        let line = line.strip_suffix('\n').unwrap_or(line); let len = line.chars().count();
        if let Some((action, rest)) = line.split_once(' ') && !line.starts_with('#') && matches!(action, "pick" | "reword" | "edit" | "squash" | "fixup" | "drop") {
            faces.push((offset, offset + action.chars().count(), if action == "drop" { "git-rebase-killed-action" } else { "git-rebase-action" }.into()));
            if action != "drop" { let hash = rest.split_whitespace().next().unwrap_or_default(); let hash_start = offset + action.chars().count() + 1; faces.push((hash_start, hash_start + hash.chars().count(), "git-rebase-hash".into())); if let Some(description) = rest.strip_prefix(hash).and_then(|tail| tail.strip_prefix(" # ")) { let comment = hash_start + hash.chars().count() + 1; faces.push((comment, comment + 2, "font-lock-comment-face".into())); faces.push((comment + 2, comment + 2 + description.chars().count(), "git-rebase-description".into())); } }
        } else if line.starts_with("# Rebase ") {
            let first = "# Rebase ".chars().count(); faces.push((offset, offset + first, "font-lock-comment-face".into()));
            let fields = line[first..].split_whitespace().collect::<Vec<_>>(); if let Some(hash) = fields.first() { let start = offset + first; faces.push((start, start + hash.chars().count(), "git-rebase-comment-hash".into())); if let Some(second) = fields.get(2) { let second_start = start + hash.chars().count() + " onto ".chars().count(); faces.push((start + hash.chars().count(), second_start, "font-lock-comment-face".into())); faces.push((second_start, second_start + second.chars().count(), "git-rebase-comment-hash".into())); faces.push((second_start + second.chars().count(), offset + len, "font-lock-comment-face".into())); } }
        } else if line == "# Commands:" { commands = true; faces.push((offset, offset + 2, "font-lock-comment-face".into())); faces.push((offset + 2, offset + len, "git-rebase-comment-heading".into()));
        } else if let Some(body) = line.strip_prefix("# ") {
            // git-rebase-mode-show-keybindings' `line` regexp (854-903) requires
            // a non-space key before `,`; its rewritten descriptions use two
            // spaces after that displayed key.  Continuation rows begin spaces,
            // so stay ordinary syntax comments.
            if let Some(key_end) = body.find("  ").filter(|end| *end > 0) {
                let key = &body[..key_end];
                fixup_description = matches!(key, "S" | "f" | "F");
                // git-rebase-mode-show-keybindings replaces these descriptions
                // after font-lock has handled the leading comment.  The inserted
                // padding is unpropertized; only the #, key, and description are
                // drawn with faces (git-rebase.el:895-901).
                if (body.contains(" = ") || key == "M M") && !matches!(key, "S" | "f" | "F") {
                    faces.push((offset, offset + 1, "font-lock-comment-face".into()));
                    faces.push((offset + 2, offset + 2 + key.chars().count(), "help-key-binding".into()));
                    faces.push((offset + 10, offset + len, "font-lock-comment-face".into()));
                } else {
                    // Ordinary keybindings retain their syntactic comment face,
                    // including the row newline.
                    let key_end = offset + 2 + key_end;
                    faces.push((offset, offset + 2, "font-lock-comment-face".into()));
                    faces.push((offset + 2, key_end, "help-key-binding".into()));
                    faces.push((key_end, offset + len + 1, "font-lock-comment-face".into()));
                }
            } else if fixup_description {
                // The fixup descriptions are inserted with a comment face;
                // continuations of rewritten ordinary descriptions are plain.
                faces.push((offset, offset + len + 1, "font-lock-comment-face".into()));
            }
        } else if line == "#" && !commands { faces.push((offset, offset + len, "font-lock-comment-face".into())); }
        offset += len + 1;
    }
    // next-single-property-change reports one run for adjacent equal faces;
    // no newline is invented here—only rewritten rows carried one above.
    let mut merged: Vec<(usize, usize, String)> = Vec::new();
    for (start, end, face) in faces { if let Some((_, previous_end, previous_face)) = merged.last_mut() && *previous_end == start && *previous_face == face { *previous_end = end; } else { merged.push((start, end, face)); } }
    merged
}

fn git_rebase_mode_keybindings(todo: String) -> String {
    let Some(start) = todo.find("# Commands:\n") else { return todo; };
    let Some(end) = todo[start..].find("# These lines can be re-ordered;").map(|offset| start + offset) else { return todo; };
    let commands = [
        ("C-c C-c", "tell Git to make it happen"), ("C-c C-k", "tell Git that you changed your mind, i.e., abort"),
        ("p", "move point to previous line"), ("n", "move point to next line"), ("M-p", "move the commit at point up"), ("M-n", "move the commit at point down"),
        ("SPC", "show the commit at point in another buffer"), ("RET", "show the commit at point in another buffer and select its window"),
        ("C-_", "undo last change"), ("d", "drop the commit at point"), ("k", "un-/comment current line"), ("y", "insert a line for an arbitrary commit"), ("z", "add noop action at point"),
    ];
    let actions = [
        ("c", "pick <commit> = use commit"), ("r", "reword <commit> = use commit, but edit the commit message"), ("m", "edit <commit> = use commit, but stop for amending"), ("s", "squash <commit> = use commit, but meld into previous commit"),
        ("S", "fixup -c <commit> = use commit, but meld into previous commit,\n#          dropping previous commit's message, and open the editor"),
        ("f", "fixup <commit> = use commit, but meld into previous commit,\n#          dropping <commit>'s message"), ("F", "fixup -C <commit> = use commit, but meld into previous commit,\n#          dropping previous commit's message"),
        ("x", "exec <command> = run command (the rest of the line) using shell"), ("b", "break = stop here (continue rebase later with 'git rebase --continue')"), ("d", "drop <commit> = remove commit"), ("l", "label <label> = label current HEAD with a name"), ("t", "reset <label> = reset HEAD to a label"),
        ("M M", "merge [-C <commit> | -c <commit>] <label> [# <oneline>]\n#          create a merge commit using the original merge commit's\n#          message (or the oneline, if no original merge commit was\n#          specified); use -c <commit> to reword the commit message"),
        ("u", "update-ref <ref> = track a placeholder for the <ref> to be updated\n#          to this position in the new commits. The <ref> is\n#          updated at the end of the rebase"),
    ];
    let mut replacement = String::from("# Commands:\n");
    for (key, description) in commands.into_iter().chain(actions) {
        for (index, line) in description.lines().enumerate() {
            if index == 0 { replacement.push_str("# "); replacement.push_str(&format!("{key:<9}{line}\n")); }
            else { replacement.push_str(line); replacement.push('\n'); }
        }
    }
    replacement.push_str("#\n");
    format!("{}{}{}", &todo[..start], replacement, &todo[end..])
}

struct MagitLogSession {
    repository: PathBuf,
    buffer_name: String,
    /// Layout before the log replaced the full-frame status buffer.
    saved_windows: Windows,
    request_id: u64,
    document: Option<crate::magit::StatusDocument>,
    /// Commit identity retained across an asynchronous refresh, if the log initiated it.
    point_before_refresh: Option<String>,
    faces: Vec<(usize, usize, String)>,
}

struct MagitDiffSession {
    repository: PathBuf,
    buffer_name: String,
    /// Layout before the diff split below its invoking buffer.
    saved_windows: Windows,
    request_id: u64,
    document: Option<crate::magit::StatusDocument>,
    faces: Vec<(usize, usize, String)>,
}

struct MagitRevisionSession {
    repository: PathBuf,
    buffer_name: String,
    /// Layout before the revision split below its log buffer.
    saved_windows: Windows,
    request_id: u64,
    pending: usize,
    data: crate::magit::RevisionData,
    document: Option<crate::magit::StatusDocument>,
    faces: Vec<(usize, usize, String)>,
}

/// Every asynchronous git read a Magit status refresh issues, keyed by the result name the
/// status renderer consumes.  The refresh waits for all of them; tests that deliver results by
/// hand run exactly this list, so it can't fall out of sync with the gather.
pub const MAGIT_STATUS_READS: &[(&str, &[&str])] = &[
    ("status", &["-c", "core.quotepath=false", "status", "--porcelain=v1", "--branch"]),
    ("subject", &["log", "-1", "--format=%s"]),
    ("upstream-subject", &["log", "-1", "--format=%s", "@{upstream}"]),
    ("unstaged-diff", &["-c", "core.quotepath=false", "diff", "--no-ext-diff", "--unified=3"]),
    // A regular diff omits unmerged paths.  Magit washes the combined
    // conflict diff separately, retaining it below the unstaged file.
    ("unmerged-diff", &["-c", "core.quotepath=false", "diff", "--cc", "--no-ext-diff", "--unified=3"]),
    ("staged-diff", &["-c", "core.quotepath=false", "diff", "--cached", "--no-ext-diff", "--unified=3"]),
    // Magit renders the stash reflog subject (`%gs`), which preserves
    // both its own stored message and Git's `On BRANCH:` prefix.
    ("stashes", &["stash", "list", "--format=%gd %gs"]),
    ("unpushed", &["log", "--format=%h%x00%D%x00%s", "@{upstream}..HEAD"]),
    ("unpulled", &["log", "--format=%h%x00%D%x00%s", "HEAD..@{upstream}"]),
    ("recent", &["log", "-10", "--format=%h%x00%D%x00%s"]),
    ("push-remotes", &["config", "--get-regexp", "^branch\\..*\\.pushRemote$"]),
    ("push-default", &["config", "--get", "remote.pushDefault"]),
    ("push-subject", &["log", "-1", "--format=%s", "@{push}"]),
    // `--show-current-patch` only succeeds during a stopped rebase; its
    // content is intentionally not rendered, but makes the state read part
    // of the asynchronous gather rather than a UI-thread filesystem probe.
    ("rebase-patch", &["rebase", "--show-current-patch"]),
    ("rebase-branch", &["name-rev", "--name-only", "--no-undefined", "ORIG_HEAD"]),
    ("rebase-head", &["show", "-s", "--format=%h%x00%s", "REBASE_HEAD"]),
    ("rebase-onto", &["show", "-s", "--format=%H%x00%h%x00%s", "HEAD"]),
    // `REVERT_HEAD` is Magit's sequencer-in-progress marker for a no-commit revert.
    ("revert-head", &["show", "-s", "--format=%h%x00%s", "REVERT_HEAD"]),
    ("revert-onto", &["show", "-s", "--format=%h%x00%s", "HEAD"]),
];

struct MagitStatusSession {
    repository: PathBuf,
    buffer_name: String,
    saved_windows: Windows,
    request_id: u64,
    pending: usize,
    data: crate::magit::StatusData,
    document: Option<crate::magit::StatusDocument>,
    faces: Vec<(usize, usize, String)>,
    point_before_refresh: Option<crate::magit::SectionPosition>,
    reset_point: bool,
}

type RustMinibufferCallback = dyn FnOnce(&mut Editor, Option<String>);
type HighlightSpan = (usize, usize, usize, String);

#[derive(Clone, Copy)]
struct YankState {
    start: usize,
    length: usize,
    ring_index: usize,
}

enum RubyRequest {
    RunCommand(String),
    KeySequence(String),
}

struct RubyKeyRead {
    prompt: String,
    keys: Vec<Key>,
    dispatcher: Dispatcher,
}

#[derive(Clone, Copy)]
enum OrgExportDispatcher { Export, Html }

#[derive(Clone)]
enum ConsultBufferSource {
    Buffer(String),
    RecentFile(PathBuf),
    Bookmark { name: String, path: PathBuf, position: usize },
}

impl ConsultBufferSource {
    fn label(&self) -> String {
        match self {
            Self::Buffer(name) => name.clone(),
            Self::RecentFile(path) => path.display().to_string(),
            Self::Bookmark { name, .. } => name.clone(),
        }
    }
}

enum EmbarkTarget {
    File(PathBuf),
    Command(String),
    Ripgrep { directory: PathBuf, candidates: Vec<String>, input: String },
    Buffers(Vec<String>),
    Symbol(String),
    Url(String),
}

enum MinibufferCallback {
    Rust(Box<RustMinibufferCallback>),
    /// Completing-read callers whose accepted values belong to minibuffer-history.
    RustWithHistory(Box<RustMinibufferCallback>),
    Ruby,
    Command,
    FindFile { directory: PathBuf },
    FindFileOtherWindow { directory: PathBuf },
    SwitchBuffer,
    SwitchBufferOtherWindow,
    ConsultBuffer { original: String, windows: Windows, sources: Vec<ConsultBufferSource> },
    ConsultFind { root: PathBuf, candidates: Vec<String> },
    ConsultImenu { original_point: usize, entries: Vec<String>, positions: Vec<usize> },
    YankPop,
    ProjectFindFile { root: PathBuf },
    ConsultLine { original_point: usize, line_starts: Vec<usize> },
    Dired { default_directory: PathBuf },
    DiredNarrow { buffer_name: String },
    Ripgrep { directory: PathBuf, original: String, original_point: usize, preview_initial: bool },
}

struct RipgrepSearch {
    directory: PathBuf,
    generation: u64,
    process_id: Option<crate::process::ProcessId>,
    input: String,
    due: Instant,
    started: bool,
    candidates: Vec<String>,
}

const QUIT_COMMAND: &str = "save-buffers-kill-terminal";
/// S8 ("Simple y/n only"): one question for all modified file buffers; the y/n
/// minibuffer appends " (y or n) ".
const QUIT_SAVE_QUESTION: &str = "Save modified buffers before quitting?";

/// multiple-cursors' default commands that must only affect the real cursor.
fn multiple_cursor_run_once(name: &str) -> bool {
    matches!(name,
        "mc/mark-all-like-this" | "mc/mark-next-like-this" | "mc/mark-previous-like-this"
        | "mc/skip-to-next-like-this" | "mc/edit-lines" | "undo-tree-undo" | "undo-tree-redo"
        | "keyboard-quit" | "save-buffer" | "other-window" | "split-window-below"
        | "split-window-right" | "delete-other-windows" | "windmove-left" | "windmove-right"
        | "windmove-up" | "windmove-down" | "execute-extended-command" | "electric-pair-mode"
        | "universal-argument")
}

fn early_dispatch_command(name: &str) -> bool {
    matches!(name,
        "server-edit" | "hover-help-at-point" | "yas-expand" | "yas-insert-snippet"
        | "yas-recompile-all" | "seeing-is-believing-run" | "seeing-is-believing-mark"
        | "indent-for-tab-command")
}

fn record_current_place(state: &mut State) {
    if !state.global_minor_modes.get("save-place-mode").copied().unwrap_or(true) { return; }
    let name = state.buffers.current().name().to_owned();
    if let Some(listing) = state.dired_listings.get(&name) {
        let filename = listing.entry_on_line(state.buffers.current().point().0).map(|entry| listing.directory.join(&entry.name));
        crate::save_place::record_dired(&mut state.saved_places, &listing.directory, filename);
    } else if let Some(path) = state.buffers.current().file_path().map(Path::to_path_buf) {
        crate::save_place::record(&mut state.saved_places, &path, state.buffers.current().point_char_index());
    }
    write_places(state);
}

fn record_all_places(state: &mut State) {
    if !state.global_minor_modes.get("save-place-mode").copied().unwrap_or(true) { return; }
    for (path, point) in state.buffers.file_places() { crate::save_place::record(&mut state.saved_places, &path, point); }
    for (name, listing) in &state.dired_listings {
        if let Some(buffer) = state.buffers.get(name) {
            let filename = listing.entry_on_line(buffer.point().0).map(|entry| listing.directory.join(&entry.name));
            crate::save_place::record_dired(&mut state.saved_places, &listing.directory, filename);
        }
    }
    write_places(state);
}

fn restore_current_place(state: &mut State) {
    let Some(path) = state.buffers.current().file_path().map(Path::to_path_buf) else { return; };
    let size = state.buffers.current().size();
    if let Some(point) = crate::save_place::restore(&state.saved_places, &path, size) { let _ = state.buffers.current_mut().set_point(point); }
}

fn write_places(state: &mut State) {
    if let Some(directory) = &state.data_directory { crate::save_place::write(&directory.join("places"), &mut state.saved_places); }
}

fn remove_cursor_markers(buffer: &mut Buffer, cursors: Vec<Cursor>) {
    for cursor in cursors {
        buffer.remove_marker(cursor.point_marker);
        if let Some(marker) = cursor.mark_marker { buffer.remove_marker(marker); }
    }
}

/// The front-end-independent editor state and its Ruby configuration VM.
/// Face spans owned by a Magit presentation buffer, including the transient popup.
fn rspec_faces(contents: &str) -> Vec<(usize, usize, String)> {
    let mut runs = Vec::new(); let mut offset = 0;
    for line in contents.split_inclusive('\n') {
        let text = line.strip_suffix('\n').unwrap_or(line); let end = offset + text.chars().count();
        if text == "Failures:" { runs.push((offset, end, "font-lock-function-name-face".into())); }
        if text.contains("examples,") && text.contains("failures") && text.contains("0 failures") { runs.push((offset, end, "compilation-info".into())); }
        offset += line.chars().count();
    }
    runs
}

fn magit_faces_for(state: &State, buffer_name: &str, contents: &str) -> Vec<(usize, usize, String)> {
    state.magit_status.as_ref().filter(|session| buffer_name == session.buffer_name)
        .map(|session| session.data.faces_at_point(state.buffers.get(buffer_name).map(|buffer| buffer.point_char_index())))
        .or_else(|| state.magit_log.as_ref().filter(|session| buffer_name == session.buffer_name).map(|session| session.faces.clone()))
        .or_else(|| state.magit_revision.as_ref().filter(|session| buffer_name == session.buffer_name).map(|session| session.faces.clone()))
        .or_else(|| state.magit_diff.as_ref().filter(|session| buffer_name == session.buffer_name).map(|session| session.faces.clone()))
        .or_else(|| state.magit_interactive_select.as_ref().filter(|session| buffer_name == session.buffer_name).map(|session| session.faces.clone()))
        .or_else(|| state.transient.as_ref().filter(|session| buffer_name == session.buffer_name).map(|session| session.active.render_with_faces().1.into_iter().map(|run| (run.start, run.end, run.face.into())).collect()))
        .or_else(|| (state.buffers.get(buffer_name).is_some_and(|buffer| buffer.mode_name() == "Git Rebase")).then(|| git_rebase_faces(contents)))
        .unwrap_or_default()
}

/// Converts buffer-global face offsets to viewport-local runs after horizontal scrolling.
fn visible_magit_face_runs(contents: &str, faces: &[(usize, usize, String)], first_line: usize, hscroll: usize, lines: &[String]) -> Vec<FaceRun> {
    lines.iter().enumerate().flat_map(|(line, text)| {
        let source_line = first_line + line;
        let line_start = contents.lines().take(source_line).map(|line| line.chars().count() + 1).sum::<usize>();
        let start = line_start + hscroll;
        let end = start + text.chars().count();
        faces.iter().filter_map(move |(face_start, face_end, face)| {
            let run_start = (*face_start).max(start);
            let run_end = (*face_end).min(end);
            // Face runs remain relative to the unscrolled source line.  The
            // renderer later subtracts the visible row's source start exactly once.
            (run_start < run_end).then(|| FaceRun { line, start: run_start - line_start, end: run_end - line_start, face: face.clone() })
        }).collect::<Vec<_>>()
    }).collect()
}

struct LspBuffer { key: ServerKey, uri: String, text: String, version: u64, incremental: bool, opened: bool, completion: bool, formatting: bool, hover: bool }
enum LspPending { Initialize(ServerKey), Completion { buffer_id: u64, revision: u64 }, Hover { buffer_id: u64, revision: u64, point: usize }, Formatting { buffer_id: u64 } }

fn lsp_scalar_offset(text: &str, line: usize, character: usize) -> Option<usize> {
    let start = text.split_inclusive('\n').take(line).map(|part| part.chars().count()).sum::<usize>();
    let line_text = text.split_inclusive('\n').nth(line)?;
    let mut units = 0; let mut offset = start;
    for value in line_text.chars() { if units == character { return Some(offset); } units += value.len_utf16(); offset += 1; if units > character { return None; } }
    (units == character).then_some(offset)
}

fn apply_lsp_edits(buffer: &mut Buffer, mut edits: Vec<(usize, usize, String)>) {
    edits.sort_by_key(|(start, _, _)| *start);
    let original_point = buffer.point_char_index(); let mut point = original_point;
    for (start, end, text) in &edits { if original_point >= *end { point = (point as isize + text.chars().count() as isize - (*end - *start) as isize).max(0) as usize; } else if original_point > *start { point = start + text.chars().count(); } }
    for (start, end, text) in edits.into_iter().rev() { let _ = buffer.delete_range(start, end); let _ = buffer.set_point(start); buffer.insert_str(&text); }
    let _ = buffer.set_point(point);
}

pub struct Editor {
    state: Rc<RefCell<State>>,
    ruby: Ruby,
    processes: ProcessManager,
    git: GitManager,
    direnv: DirenvManager,
    lsp: LspManager,
    lsp_buffers: HashMap<u64, LspBuffer>,
    lsp_pending: HashMap<u64, LspPending>,
    mouse: Tracker,
}

/// Usable cells for a window at its retained logical start.  This mirrors the
/// renderer's gutter calculation without materializing a buffer-wide layout.
fn window_text_width(state: &State, window: &WindowSnapshot) -> usize {
    let Some(buffer) = state.buffers.get(&window.buffer) else { return 1; };
    let body_rows = window.edges[3].saturating_sub(window.edges[1]).saturating_sub(1);
    let last_line = window.top_line.saturating_add(body_rows).min(buffer.line_count()).max(1);
    window.edges[2].saturating_sub(window.edges[0])
        .saturating_sub(crate::render::line_number_gutter_columns(last_line))
        .max(1)
}

/// Keeps a retained window start valid without materializing a whole logical
/// line.  In particular, self-insert must not rewrap a minified buffer for
/// every key: only rows that could fit in this viewport are inspected.
fn keep_window_point_visible(state: &mut State, window: &WindowSnapshot) {
    let Some(buffer) = state.buffers.get(&window.buffer) else { return; };
    let line_count = buffer.line_count();
    if line_count == 0 { return; }
    let body_rows = window.edges[3].saturating_sub(window.edges[1]).saturating_sub(1);
    if body_rows == 0 { return; }
    let top = window.top_line.min(line_count - 1);
    let point = buffer.position(window.point.saturating_sub(1)).unwrap_or((0, 0));
    let width = window_text_width(state, window);

    // Invisible ranges change the geometry from source scalars to projected
    // display scalars. RowIndex owns that mapping while the plain path below
    // remains the original bounded suffix layout.
    if !buffer.invisible_ranges().is_empty() {
        let State { row_index, .. } = state;
        let current = row_index.row_containing(buffer, top, width, window.wrap_source).expect("window start is a projected row boundary");
        let target = row_index.row_containing(buffer, point.0, width, point.1).expect("point is in projected row");
        if point.0 < top {
            state.windows.set_top_screen_row_source(window.id, point.0, target.0, target.1.start);
            return;
        }
        if point.0 == top {
            if target.0 < current.0 {
                state.windows.set_top_screen_row_source(window.id, top, target.0, target.1.start);
                return;
            }
            let distance = target.0 - current.0;
            if distance < body_rows { return; }
            let shift = distance + 1 - body_rows;
            let row = row_index.row_start(buffer, top, width, current.0 + shift).expect("projected row exists");
            state.windows.set_top_screen_row_source(window.id, top, current.0 + shift, row.start);
            return;
        }
        let mut screen_row = 0;
        for line in top..=point.0 {
            let first_row = if line == top { current.0 } else { 0 };
            let last_row = if line == point.0 { target.0 } else { usize::MAX };
            for row in first_row..=last_row {
                let Some(_) = row_index.row_start(buffer, line, width, row) else { break; };
                if line == point.0 && row == target.0 {
                    if screen_row < body_rows { return; }
                    state.windows.set_top_screen_row_source(window.id, point.0, target.0, target.1.start);
                    return;
                }
                screen_row += 1;
            }
        }
        state.windows.set_top_screen_row_source(window.id, point.0, target.0, target.1.start);
        return;
    }

    // A retained source boundary is authoritative for the current first row.
    // Materialize just enough following text to cover the viewport plus one
    // look-ahead row.  `IncrementalRows` remains the sole wrapping algorithm.
    // Continue across short logical lines: a point on a later physical line
    // can already be visible without moving the window start.
    if point.0 >= top {
        let limit = width.saturating_mul(body_rows.saturating_add(2)).saturating_add(2);
        // Looking one viewport beyond the current start preserves Emacs's
        // just-enough scroll: a point one screen row below the body advances
        // the retained start by one row, rather than jumping to point.
        let maximum_rows = body_rows.saturating_mul(2);
        let mut rows = Vec::with_capacity(maximum_rows);
        'lines: for line in top..=point.0 {
            let start = if line == top { window.wrap_source.min(buffer.line_char_len(line).unwrap_or(0)) } else { 0 };
            let length = buffer.line_char_len(line).unwrap_or(0);
            let Some((text, _)) = buffer.line_slice(line, start..start.saturating_add(limit).min(length)) else { break; };
            let continuing = start > 0 && buffer.line_start(line).and_then(|line_start| buffer.char_at(line_start + start - 1).zip(buffer.char_at(line_start + start)))
                .is_some_and(|(previous, at)| crate::wrap::continues_overlong(previous, at));
            for layout in crate::wrap::IncrementalRows::at_row_source(&text, width, 0, continuing) {
                let row_start = start + layout.start;
                let row_end = start + layout.end;
                let row = rows.len();
                rows.push((line, row_start));
                if line == point.0 && point.1 >= row_start
                    && (point.1 < row_end || (point.1 == row_end && row_end == length))
                {
                    if row < body_rows { return; }
                    if line == top && row < maximum_rows {
                        let shift = row + 1 - body_rows;
                        let (new_top, new_source) = rows[shift];
                        let wrap_row = if new_top == top { window.wrap_row + shift } else { 0 };
                        state.windows.set_top_screen_row_source(window.id, new_top, wrap_row, new_source);
                        return;
                    }
                    break 'lines;
                }
                if rows.len() >= maximum_rows { break 'lines; }
            }
        }
    }

    // A distant jump resolves the containing true row boundary once per
    // revision.  Retaining an arbitrary point would make suffix layout and
    // upward wheel motion disagree with the authoritative wrapper.
    let containing = state.row_index.row_containing(buffer, point.0, width, point.1)
        .expect("point is in an indexed wrapped row");
    state.windows.set_top_screen_row_source(window.id, point.0, containing.0, containing.1.start);
}

impl Editor {
    /// Creates an editor-owned Ruby scratch buffer for a no-file startup.
    pub fn new_scratch() -> Result<Self, String> { Self::new(Buffer::scratch()) }

    /// Creates an editor around a caller-supplied buffer without changing it, with the
    /// standard global key bindings and a private in-memory clipboard. Library users and
    /// tests never touch the user's system clipboard (navigation-m6 L4); the application
    /// uses `with_system_clipboard`.
    pub fn new(buffer: Buffer) -> Result<Self, String> {
        Self::with_clipboard(buffer, Box::new(crate::clipboard::InMemoryClipboard::new()))
    }

    /// Creates the application's editor, synchronized with the system clipboard (S1).
    pub fn with_system_clipboard(buffer: Buffer) -> Result<Self, String> {
        Self::with_clipboard(buffer, Box::new(SystemClipboard::new()))
    }

    /// Creates an editor with an explicit clipboard, primarily for deterministic tests.
    pub fn with_clipboard(buffer: Buffer, clipboard: Box<dyn Clipboard>) -> Result<Self, String> {
        let mut keymap = default_global_keymap();
        keymap.bind("H-e".parse().expect("static expand binding is valid"), "expand-region");
        keymap.bind("H-E".parse().expect("static contract binding is valid"), "contract-region");
        keymap.bind("C-x h".parse().expect("static select-all binding is valid"), "mark-whole-buffer");
        // Backups stay off until the program sets the data directory (main.rs), so tests never write to $HOME.
        let buffers = BufferList::new(buffer);
        let windows = Windows::new(buffers.current().name(), buffers.current().point_char_index());
        let state = Rc::new(RefCell::new(State {
            buffers,
            windows,
            frame_size: (80, 24),
            word_wrap_width: 80,
            visual_goal_column: None,
            row_index: crate::wrap::RowIndex::new(),
            dispatcher: Dispatcher::new(keymap.clone()),
            keymap,
            mode_keymaps: HashMap::new(),
            org_global_cycle: 0,
            prefix_argument: None,
            prefix_argument_has_digits: false,
            echo_message: String::new(),
            which_key_due: None,
            which_key: None,
            corfu_due: None,
            corfu_popup: None,
            hover_due: None,
            hover_suppressed_until: None,
            hover_popup: None,
            which_key_paging: false,
            previous_echo_message: String::new(),
            last_command_error: None,
            ruby_commands: Vec::new(),
            minibuffer_history: Vec::new(),
            extended_command_history: Vec::new(),
            file_name_history: Vec::new(),
            advised_commands: HashSet::new(),
            global_minor_modes: HashMap::new(),
            after_init_ran: false,
            winner_enabled: false,
            winner_history: Vec::new(),
            winner_index: 0,
            counter_format: None,
            sudo_command: vec!["sudo".into(), "-S".into()],
            should_quit: false,
            data_directory: None,
            saved_places: Vec::new(),
            recent_files: Vec::new(),
            kill_ring: KillRing::new(),
            clipboard: Some(clipboard),
            last_clipboard_text: None,
            clipboard_failure_reported: false,
            primary_selection_due: None,
            last_primary_text: None,
            last_yank: None,
            last_command_was_kill: false,
            last_command_was_self_insert: false,
            multiple_cursors: HashMap::new(),
            expand_region_history: Vec::new(),
            minibuffer: None,
            embark_menu: None,
            ruby_request: None,
            ruby_command_waiting_for_minibuffer: false,
            ruby_command_dispatch: false,
            ruby_key_read: None,
            org_export_dispatcher: None,
            ripgrep: None,
            wgrep: None,
            next_ripgrep_generation: 1,
            yank_preview: None,
            dired_omit: true,
            dired_listings: HashMap::new(),
            last_auto_revert_check: Instant::now(),
            text_scale_amount: 0,
            default_font_size_tenths: 150,
            magit_status: None,
            magit_log: None,
            magit_revision: None,
            magit_diff: None,
            next_magit_request_id: 1,
            next_magit_operation_id: 1,
            reset_magit_status_point: false,
            magit_stash: None,
            magit_stash_recovery: None,
            magit_spin: None,
            magit_spin_notice: None,
            magit_remote_context: None,
            magit_completion: None,
            magit_ignore: None,
            magit_interactive_select: None,
            transient: None,
            undo_visualizer: None,
            magit_editor: None,
            process_environment: None,
            server_buffers: HashSet::new(),
            server_created_buffers: HashSet::new(),
            server_edit: None,
            lsp_start_requests: Vec::new(),
            lsp_format_requests: Vec::new(),
            rspec: None,
            next_rspec_generation: 1,
            rspec_screencasts_root: None,
            last_rspec_command: None,
            last_rspec_failure: None,
            snippets_config_dir: None,
            snippets_fallback_dir: None,
            snippet_session: None,
            sib: None,
            next_sib_generation: 1,
            babel: None,
            next_babel_generation: 1,
        }));
        let host_state = Rc::clone(&state);
        let mut ruby = Ruby::new(Box::new(move |name, args| host_action(&host_state, name, args)))?;
        ruby.load_editing_runtime()?;
        let mut editor = Self { state, ruby, processes: ProcessManager::new(), git: GitManager::new(), direnv: DirenvManager::new(), lsp: LspManager::new(), lsp_buffers: HashMap::new(), lsp_pending: HashMap::new(), mouse: Tracker::default() };
        editor.refresh_current_direnv();
        editor.bind_global("H-o h", "hover-help-at-point").expect("static hover binding is valid");
        for (keys, command) in [("S-<tab>", "yas-expand"), ("C-<tab>", "yas-insert-snippet"), ("S-<f7>", "yas-recompile-all")] { editor.bind_global(keys, command).expect("static snippet binding is valid"); }
        for (keys, command) in [("RET", "rspec-goto-error"), ("n", "rspec-next-error"), ("p", "rspec-previous-error")] { editor.bind_in_mode("rspec-compilation-mode", keys, command).expect("static rspec binding is valid"); }
        for (keys, command) in [("TAB", "org-cycle"), ("S-<tab>", "org-global-cycle"), ("C-c C-c", "org-ctrl-c-ctrl-c"), ("C-c C-e", "org-export-dispatcher")] { editor.bind_in_mode("org-mode", keys, command).expect("static Org binding is valid"); }
        for mode in ["ruby-mode", "ruby-ts-mode"] {
            for (keys, command) in [("C-c C-c", "seeing-is-believing-run"), ("H-;", "seeing-is-believing-mark")] {
                editor.bind_in_mode(mode, keys, command).expect("static SiB binding is valid");
            }
        }
        for (keys, command) in [
            ("C-x C-e", "scratch-eval-line-or-region"),
            ("C-j", "scratch-eval-print-line-or-region"),
            ("C-M-x", "scratch-eval-top-level"),
            ("C-c C-b", "scratch-eval-buffer"),
        ] {
            editor.bind_in_mode("ruby-mode", keys, command).expect("static scratch binding is valid");
        }
        for (keys, command) in [
            ("p", "undo-tree-visualize-parent"), ("n", "undo-tree-visualize-child"),
            ("b", "undo-tree-visualize-branch-left"), ("f", "undo-tree-visualize-branch-right"),
            ("q", "undo-tree-visualize-quit"), ("C-q", "undo-tree-visualize-abort"),
        ] {
            editor.bind_in_mode("undo-tree-visualizer-mode", keys, command).expect("static undo visualizer binding is valid");
        }
        Ok(editor)
    }

    /// Feeds a front-end-independent key event to the editor.
    pub fn handle_key(&mut self, key: Key) {
        let key = crate::keys::translate_hyper(key);
        let hover_before = { let state = self.state.borrow(); (state.buffers.current().id(), state.buffers.current().point_char_index(), state.buffers.current().revision()) };
        let keyboard_quit = key.to_string() == "C-g";
        if self.handle_org_export_dispatcher(&key) {
            return;
        }
        if self.handle_ruby_key_read(key.clone()) {
            return;
        }
        if self.handle_transient_key(&key) {
            return;
        }
        if self.handle_which_key_key(&key) {
            return;
        }
        if self.handle_corfu_key(&key) {
            return;
        }
        if self.handle_embark_key(&key) {
            return;
        }
        if self.state.borrow().minibuffer.is_some()
            && key == Key::from_str("C-.").expect("static key is valid")
        {
            self.embark_act();
            return;
        }
        if self.state.borrow().minibuffer.is_some()
            && key == Key::from_str("C-;").expect("static key is valid")
        {
            self.embark_dwim();
            return;
        }
        if self.state.borrow().minibuffer.is_some() {
            // Minibuffers have no `<return>` binding, so their generic GUI-key
            // fallback is RET before their ordinary input dispatcher sees it.
            self.handle_minibuffer_key(crate::keys::gui_return_fallback(key));
            return;
        }
        if self.handle_prefix_argument(&key) { return; }
        let mc_active = self.current_multiple_cursor_count() > 0;
        let mut mc_keymap = Keymap::new();
        if mc_active {
            mc_keymap.bind("<return>".parse().expect("static mc Return binding is valid"), "exit-multiple-cursors");
        }
        let outcome = {
            let mut state = self.state.borrow_mut();
            let previous_echo_message = state.echo_message.clone();
            state.previous_echo_message = previous_echo_message;
            state.echo_message.clear();
            state.last_command_error = None;
            let mode_keymap = state.mode_keymaps.get(state.buffers.current().mode_name()).cloned();
            let global_keymap = state.keymap.clone();
            let mut keymaps = Vec::new();
            if mc_active { keymaps.push(&mc_keymap); }
            if let Some(mode_keymap) = &mode_keymap { keymaps.push(mode_keymap); }
            keymaps.push(&global_keymap);
            state.dispatcher.feed_keymaps(&keymaps, key)
        };
        match outcome {
            DispatchOutcome::Run(name) => {
                { let mut state = self.state.borrow_mut(); state.which_key_due = None; state.which_key = None; }
                self.dispatch_command(&name);
                self.state.borrow_mut().last_command_was_self_insert = false;
            }
            DispatchOutcome::SelfInsert(character) => {
                { let mut state = self.state.borrow_mut(); state.which_key_due = None; state.which_key = None; state.expand_region_history.clear(); }
                if self.wgrep_rejects_edit() {
                    let mut state = self.state.borrow_mut();
                    state.echo_message = "Text is read-only".into();
                    state.prefix_argument = None;
                    state.prefix_argument_has_digits = false;
                    return;
                }

                let amalgamate = self.state.borrow().last_command_was_self_insert;
                let point_before = self.state.borrow().buffers.current().point_char_index();
                if self.current_multiple_cursor_count() == 0 {
                    self.record_edit(amalgamate, |editor| {
                        let mut state = editor.state.borrow_mut();
                        if state.global_minor_modes.get("electric-pair-mode").copied().unwrap_or(true) { crate::electric::self_insert(state.buffers.current_mut(), character); }
                        else { state.buffers.current_mut().insert_str(&character.to_string()); }
                        state.buffers.current_mut().deactivate_mark();
                        state.last_command_was_kill = false;
                    });
                } else {
                    self.record_edit(false, |editor| editor.insert_at_all_cursors(character));
                }
                // Rendering takes its cursor and mode-line position from the selected
                // window's saved point, so keep that per-window state current after
                // edits as well as after dispatched commands and window switches.
                self.normalize_current_point_after_command(point_before);
                let mut state = self.state.borrow_mut();
                let point = state.buffers.current().point_char_index();
                state.windows.save_selected_point(point);
                state.last_command_was_self_insert = true;
                state.prefix_argument = None;
                state.prefix_argument_has_digits = false;
                drop(state);
                self.schedule_corfu_popup();
                self.refresh_snippet_after_edit();
            }
            DispatchOutcome::Pending(message) => {
                let mut state = self.state.borrow_mut();
                state.echo_message = message;
                state.which_key_due = Some(Instant::now() + Duration::from_millis(400));
                state.which_key = None;
                state.last_command_was_self_insert = false;
            }
            DispatchOutcome::Undefined(message) => {
                let mut state = self.state.borrow_mut();
                state.echo_message = message;
                state.which_key_due = None;
                state.which_key = None;
                state.last_command_was_self_insert = false;
            }
        }
        self.keep_selected_point_visible();
        self.schedule_primary_selection();
        self.sync_current_lsp();
        let hover_changed = { let state = self.state.borrow(); (state.buffers.current().id(), state.buffers.current().point_char_index(), state.buffers.current().revision()) != hover_before };
        // Dismissing hover is a pure UI-state operation after normal command
        // processing; it must never alter mark/deactivate-mark semantics.
        if keyboard_quit || hover_changed { self.hide_hover(true); }
        if !keyboard_quit { self.schedule_hover_popup(); }
    }

    /// Handles a GUI mouse event using the rendered line-number gutter.
    pub fn handle_mouse(&mut self, event: MouseEvent) { self.handle_mouse_with_gutter(event, true); }

    /// Handles a cell event with the gutter state of the frame that produced it. Replay
    /// passes the recorded setup's state, while GUI input always uses the renderer's gutter.
    pub fn handle_mouse_with_gutter(&mut self, event: MouseEvent, gutter_visible: bool) {
        let before = self.state.borrow().buffers.current().point_char_index();
        self.handle_mouse_with_gutter_impl(event, gutter_visible);
        self.normalize_current_point_after_command(before);
    }

    fn handle_mouse_with_gutter_impl(&mut self, event: MouseEvent, gutter_visible: bool) {
        let down_key = match event.button { MouseButton::Left => MouseKey::DownMouse1, MouseButton::Middle => MouseKey::DownMouse2, MouseButton::Right => MouseKey::DownMouse3 };
        let modifiers = crate::keys::translate_hyper(Key::new(event.modifiers, KeyBase::Mouse(down_key))).modifiers;
        if event.button == MouseButton::Left {
            if let Some(index) = self.minibuffer_candidate_at(event.position) {
                // Keep the row selected while the mouse button is held; the matching
                // release accepts it, so both click phases address the same candidate.
                if event.kind == MouseEventKind::Down { self.select_minibuffer_candidate_index(index); }
                if event.kind == MouseEventKind::Up { self.select_minibuffer_candidate(index); }
                return;
            }
            if event.kind == MouseEventKind::Down && let Some(axis) = self.mouse_resize_axis(event.position) {
                self.mouse.press = Some(Press { button: event.button, point: match axis { Axis::Vertical => event.position.column, Axis::Horizontal => event.position.row + 1 }, cell: event.position, at: event.at, dragged: false, resize: Some(axis) });
                return;
            }
            if let Some(press) = self.mouse.press.filter(|press| press.button == event.button && press.resize.is_some()) {
                if matches!(event.kind, MouseEventKind::Drag | MouseEventKind::Up) {
                    let axis = press.resize.expect("resize press");
                    let coordinate = match axis { Axis::Vertical => event.position.column, Axis::Horizontal => event.position.row };
                    let (width, height) = self.state.borrow().frame_size;
                    if self.state.borrow_mut().windows.resize_boundary(axis, press.point, coordinate, width, height) {
                        self.mouse.press = Some(Press { point: coordinate, cell: event.position, ..press });
                    }
                }
                if event.kind == MouseEventKind::Up { self.mouse.press = None; self.record_window_layout(); }
                return;
            }
        }
        let Some((window, point)) = self.mouse_target(event.position, gutter_visible) else { return; };
        if event.button == MouseButton::Left {
            match event.kind {
                MouseEventKind::Down => {
                    if !modifiers.hyper { self.select_mouse_window(window, point); }
                    self.mouse.press = Some(Press { button: event.button, point, cell: event.position, at: event.at, dragged: false, resize: None });
                }
                MouseEventKind::Drag => {
                    if let Some(press) = self.mouse.press.filter(|press| press.button == event.button) {
                        let dragged = press.cell.column.abs_diff(event.position.column) > 1 || press.cell.row.abs_diff(event.position.row) > 1;
                        if dragged && !modifiers.hyper { self.select_mouse_window(window, point); self.drag_mouse_region(press.point, point); }
                        self.mouse.press = Some(Press { dragged: press.dragged || dragged, ..press });
                    }
                }
                MouseEventKind::Up => {
                    let Some(press) = self.mouse.press.take().filter(|press| press.button == event.button) else { return; };
                    if modifiers.hyper { self.toggle_mouse_cursor(point); }
                    else if press.dragged {
                        self.select_mouse_window(window, point);
                        self.drag_mouse_region(press.point, point);
                        self.publish_active_region_to_primary();
                    } else {
                        self.select_mouse_window(window, point);
                        if event.at.saturating_sub(press.at) <= Duration::from_millis(450) && self.dired_entry_at_point().is_some() {
                            self.dired_find_file_other_window();
                        } else {
                            let count = click_count(&mut self.mouse, event.position, event.at);
                            match count { 2 => self.select_mouse_word(), 3 => self.select_mouse_line(), _ => self.state.borrow_mut().buffers.current_mut().clear_mark() }
                            self.publish_active_region_to_primary();
                        }
                    }
                }
            }
            return;
        }

        match event.kind {
            MouseEventKind::Down => {
                self.mouse.press = Some(Press { button: event.button, point, cell: event.position, at: event.at, dragged: false, resize: None });
                if let Some(command) = self.mouse_binding(down_key, modifiers) { self.dispatch_command(&command); }
            }
            MouseEventKind::Drag => {
                if let Some(press) = self.mouse.press.filter(|press| press.button == event.button) {
                    let dragged = press.cell.column.abs_diff(event.position.column) > 1 || press.cell.row.abs_diff(event.position.row) > 1;
                    self.mouse.press = Some(Press { dragged: press.dragged || dragged, ..press });
                    if !dragged { return; }
                    let key = match event.button { MouseButton::Middle => MouseKey::DragMouse2, MouseButton::Right => MouseKey::DragMouse3, MouseButton::Left => unreachable!() };
                    if let Some(command) = self.mouse_binding(key, modifiers) { self.dispatch_command(&command); }
                }
            }
            MouseEventKind::Up => {
                let Some(press) = self.mouse.press.take().filter(|press| press.button == event.button) else { return; };
                let key = match (event.button, press.dragged) {
                    (MouseButton::Middle, false) => MouseKey::Mouse2,
                    (MouseButton::Middle, true) => MouseKey::DragMouse2,
                    (MouseButton::Right, false) => MouseKey::Mouse3,
                    (MouseButton::Right, true) => MouseKey::DragMouse3,
                    (MouseButton::Left, _) => unreachable!(),
                };
                let command = self.mouse_binding(key, modifiers);
                match command.as_deref() {
                    Some("mouse-yank-primary") => { self.select_mouse_window(window, point); self.mouse_yank_primary(); }
                    Some("mouse-save-then-kill") => self.mouse_save_then_kill(event.position, point),
                    Some(command) => self.dispatch_command(command),
                    None => {}
                }
            }
        }
    }

    fn mouse_binding(&self, mouse: MouseKey, modifiers: crate::keys::Modifiers) -> Option<String> {
        let state = self.state.borrow();
        let key = Key::new(modifiers, KeyBase::Mouse(mouse));
        let sequence = KeySequence::from(key);
        let mode = state.mode_keymaps.get(state.buffers.current().mode_name());
        match mode.map(|keymap| keymap.lookup(&sequence)).filter(|lookup| !matches!(lookup, crate::keys::Lookup::Unbound))
            .unwrap_or_else(|| state.keymap.lookup(&sequence))
        {
            crate::keys::Lookup::Command(command) => Some(command),
            _ => None,
        }
    }

    /// `mouse-save-then-kill` keeps the first right click as a selection operation.
    /// A consecutive click at exactly the same cell kills that active region, matching
    /// the terminal Emacs recording (rather than `mouse-drag-copy-region`).
    fn mouse_save_then_kill(&mut self, position: MousePosition, point: usize) {
        let kill = self.mouse.last_right_click == Some(position) && self.state.borrow().buffers.current().region_active();
        if kill {
            let mut state = self.state.borrow_mut();
            let killed = state.buffers.current_mut().delete_region();
            state.buffers.current_mut().clear_mark();
            if let Some(killed) = killed { state.kill_ring.kill_new(killed); sync_kill_to_clipboard(&mut state); }
            self.mouse.last_right_click = None;
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            let buffer = state.buffers.current_mut();
            if let Some(mark) = buffer.active_mark_char_index() {
                let endpoint = if point.abs_diff(buffer.point_char_index()) <= point.abs_diff(mark) { buffer.point_char_index() } else { mark };
                if endpoint == buffer.point_char_index() { let _ = buffer.set_point(point); } else { let _ = buffer.set_mark_at(point); }
            } else {
                let original = buffer.point_char_index();
                let _ = buffer.set_mark_at(original);
                let _ = buffer.set_point(point);
            }
        }
        self.mouse.last_right_click = Some(position);
        self.publish_active_region_to_primary();
    }

    fn mouse_yank_primary(&mut self) {
        let text = { let mut state = self.state.borrow_mut(); clipboard_get_primary(&mut state) };
        match text {
            Ok(text) => self.state.borrow_mut().buffers.current_mut().insert_str(&text),
            Err(error) => { let mut state = self.state.borrow_mut(); report_clipboard_failure(&mut state, error); }
        }
    }

    /// Mouse-completed regions are stable at button release and therefore publish at once.
    fn publish_active_region_to_primary(&mut self) {
        let mut state = self.state.borrow_mut();
        // Like select-active-regions: only a non-empty region (use-region-p) is published, and only
        // when its text changed; an empty region would otherwise clear every other app's selection.
        let Some(text) = state.buffers.current().region_text().filter(|text| !text.is_empty()) else { return; };
        if state.last_primary_text.as_deref() == Some(text.as_str()) { return; }
        match clipboard_set_primary(&mut state, text.clone()) {
            Ok(()) => state.last_primary_text = Some(text),
            Err(error) => report_clipboard_failure(&mut state, error),
        }
    }

    /// Defers keyboard PRIMARY extraction until the active region has been stable briefly.
    /// This stores only a deadline per command; extracting the (potentially large) region
    /// happens once from `tick`, never on every extension keystroke.
    fn schedule_primary_selection(&mut self) {
        let mut state = self.state.borrow_mut();
        // A new selection always publishes, even if it has the same text as the previous one.
        if !state.buffers.current().region_active() { state.last_primary_text = None; }
        state.primary_selection_due = state.buffers.current().region_active()
            .then(|| Instant::now() + Duration::from_millis(200));
    }

    /// Publishes an active region synchronously before a destructive kill can remove it.
    fn publish_primary_before_region_kill(&mut self) {
        if self.state.borrow().buffers.current().region_active() {
            self.publish_active_region_to_primary();
        }
    }

    /// Handles one bindable Emacs-style wheel notch without selecting its target window.
    pub fn handle_wheel(&mut self, event: WheelEvent) {
        let before = self.state.borrow().buffers.current().point_char_index();
        self.handle_wheel_impl(event);
        self.normalize_current_point_after_command(before);
    }

    fn handle_wheel_impl(&mut self, event: WheelEvent) {
        if self.minibuffer_candidate_at(event.position).is_some() {
            let key = match event.direction { WheelDirection::Up => Key::named(KeyBase::Up), WheelDirection::Down => Key::named(KeyBase::Down) };
            self.handle_minibuffer_key(key);
            return;
        }
        // Wheel scrolling only needs the target window, not a text hit test.
        // Avoid materializing even a viewport slice merely to resolve its id.
        let window = {
            let state = self.state.borrow();
            let (columns, rows) = state.frame_size;
            let Some(column) = event.position.column.checked_sub(1) else { return; };
            state.windows.snapshots(columns, rows).into_iter().find(|snapshot|
                snapshot.edges[0] <= column && column < snapshot.edges[2]
                    && snapshot.edges[1] <= event.position.row && event.position.row < snapshot.edges[3])
                .or_else(|| state.windows.snapshots(columns, rows).into_iter().find(|snapshot|
                    snapshot.selected && snapshot.edges[0] <= column && column < snapshot.edges[2]))
                .map(|snapshot| snapshot.id)
        };
        let Some(window) = window else { return; };
        let mouse = match event.direction { WheelDirection::Up => MouseKey::WheelUp, WheelDirection::Down => MouseKey::WheelDown };
        let key = Key::new(event.modifiers, KeyBase::Mouse(mouse));
        let command = {
            let state = self.state.borrow();
            let sequence = KeySequence::from(key);
            let mode = state.mode_keymaps.get(state.buffers.current().mode_name());
            mode.map(|keymap| keymap.lookup(&sequence)).filter(|lookup| !matches!(lookup, crate::keys::Lookup::Unbound))
                .unwrap_or_else(|| state.keymap.lookup(&sequence))
        };
        let crate::keys::Lookup::Command(command) = command else { return; };
        let mut state = self.state.borrow_mut();
        let snapshot = state.windows.snapshots(state.frame_size.0, state.frame_size.1).into_iter().find(|snapshot| snapshot.id == window).expect("mouse target window exists");
        let default_font_size = state.default_font_size_tenths as f32 * 2.0 / 15.0;
        // Stop at the largest font instead of growing without bound (mouse-m10 L10).
        if command == "text-scale-increase" { if state.text_scale_amount < crate::render::max_text_scale_amount(default_font_size) { state.text_scale_amount += 1; } return; }
        // Stop at the smallest readable font instead of shrinking toward zero (mouse-m10 L9).
        if command == "text-scale-decrease" { if state.text_scale_amount > crate::render::min_text_scale_amount(default_font_size) { state.text_scale_amount -= 1; } return; }
        if command != "mwheel-scroll" { return; }
        // Emacs retains window-hscroll even when visual-line wrapping is active
        // (M12 L23).  Horizontal scrolling is orthogonal to choosing wrapped rows.
        if event.modifiers.shift {
            let hscroll = state.windows.window_hscroll(window);
            state.windows.set_hscroll(window, match event.direction {
                WheelDirection::Down => hscroll.saturating_add(1),
                WheelDirection::Up => hscroll.saturating_sub(1),
            });
            return;
        }
        let line_count = state.buffers.get(&snapshot.buffer).expect("window buffer exists").line_count();
        let text_width = snapshot.edges[2].saturating_sub(snapshot.edges[0]).saturating_sub(crate::render::line_number_gutter_columns((snapshot.top_line + snapshot.edges[3].saturating_sub(snapshot.edges[1]).saturating_sub(1)).min(line_count).max(1))).max(1);
        let State { buffers, row_index, .. } = &mut *state;
        let buffer = buffers.get(&snapshot.buffer).expect("window buffer exists");
        let (top, wrap_row, wrap_source) = match event.direction {
            // Downward scrolling starts from the retained visual-row boundary.
            // It never asks RowIndex to rediscover that boundary from line zero.
            WheelDirection::Down => {
                let current = row_index.row_containing(buffer, snapshot.top_line, text_width, snapshot.wrap_source)
                    .expect("window wrap source is a row boundary");
                if let Some(next) = row_index.next_row(buffer, snapshot.top_line, text_width, current.0) {
                    (snapshot.top_line, current.0 + 1, next.start)
                } else if snapshot.top_line + 1 < line_count {
                    (snapshot.top_line + 1, 0, 0)
                } else {
                    (snapshot.top_line, current.0, current.1.start)
                }
            }
            WheelDirection::Up => {
                let current = row_index.row_containing(buffer, snapshot.top_line, text_width, snapshot.wrap_source)
                    .expect("window wrap source is a row boundary");
                let point_is_at_line_end = buffer.position(snapshot.point.saturating_sub(1))
                    .is_ok_and(|(line, column)| line == snapshot.top_line && column == buffer.line_char_len(line).unwrap_or(0));
                if current.1.end == buffer.line_char_len(snapshot.top_line).unwrap_or(0)
                    && buffer.line_char_len(snapshot.top_line).unwrap_or(0) > 4_096
                    && point_is_at_line_end {
                    (snapshot.top_line, current.0, current.1.start)
                } else if let Some(previous) = row_index.previous_row(buffer, snapshot.top_line, text_width, current.0) {
                    (snapshot.top_line, current.0 - 1, previous.start)
                } else if snapshot.top_line > 0 {
                    let previous_line = snapshot.top_line - 1;
                    let last = row_index.row_containing(buffer, previous_line, text_width, buffer.line_char_len(previous_line).unwrap_or(0))
                        .expect("previous line has a wrapped row");
                    (previous_line, last.0, last.1.start)
                } else { (0, 0, 0) }
            }
        };
        let offset = if event.direction == WheelDirection::Down && top != snapshot.top_line {
            let point_line = buffer.position(snapshot.point.saturating_sub(1)).map(|position| position.0).unwrap_or(0);
            if point_line < top {
                let mut offset = 0;
                for _ in 0..top { offset = buffer.line_end_at(offset).unwrap_or(offset).saturating_add(1); }
                Some(offset)
            } else { None }
        } else { None };
        state.windows.set_top_screen_row_source(window, top, wrap_row, wrap_source);
        if let Some(offset) = offset {
            if snapshot.selected { let _ = state.buffers.current_mut().set_point(offset); }
            state.windows.save_selected_point(offset);
        }
    }

    /// Returns the user-confirmed frame-wide C-wheel text-scale amount.
    pub fn text_scale_amount(&self) -> i32 { self.state.borrow().text_scale_amount }
    /// Returns the frame's text scale using Emacs's 1.2 step.
    pub fn text_scale_factor(&self) -> f32 { crate::render::TEXT_SCALE_STEP.powi(self.text_scale_amount()) }
    /// The frame-wide default face height, in points.
    pub fn default_font_size_points(&self) -> f32 { self.state.borrow().default_font_size_tenths as f32 / 10.0 }
    /// Default face height in logical pixels at 96 DPI (one point is 4/3 pixels).
    pub fn default_font_size_pixels(&self) -> f32 { self.default_font_size_points() * 4.0 / 3.0 }
    /// Default face height after the independent C-wheel text scale is applied.
    pub fn render_font_size_pixels(&self) -> f32 { self.default_font_size_pixels() * self.text_scale_factor() }

    /// Returns the buffer character position below a cell in the selected frame.
    pub fn mouse_hit_test(&self, position: MousePosition, gutter_visible: bool) -> Option<usize> {
        self.mouse_target(position, gutter_visible).map(|(_, point)| point)
    }

    fn mouse_target(&self, position: MousePosition, gutter_visible: bool) -> Option<(usize, usize)> {
        let state = self.state.borrow();
        let (columns, rows) = state.frame_size;
        let column = position.column.checked_sub(1)?;
        let snapshots = state.windows.snapshots(columns, rows);
        let snapshot = snapshots.iter().find(|window| window.edges[0] <= column && column < window.edges[2] && window.edges[1] <= position.row && position.row < window.edges[3])
            .or_else(|| snapshots.iter().find(|window| window.selected && window.edges[0] <= column && column < window.edges[2]))?;
        let buffer = state.buffers.get(&snapshot.buffer)?;
        let body_rows = snapshot.edges[3].saturating_sub(snapshot.edges[1]).saturating_sub(1);
        // SGR rows are one-based terminal cells while window edges reserve row zero
        // for the hidden menu bar.  Their shared origin is therefore `edges.top`.
        let relative_row = position.row.saturating_sub(snapshot.edges[1]);
        if relative_row >= body_rows { return Some((snapshot.id, buffer.size())); }
        let gutter = if gutter_visible { crate::render::line_number_gutter_columns((snapshot.top_line + body_rows).min(buffer.line_count()).max(1)) } else { 0 };
        let text_width = snapshot.edges[2].saturating_sub(snapshot.edges[0]).saturating_sub(gutter).max(1);
        let text_column = column.saturating_sub(snapshot.edges[0] + gutter).saturating_add(snapshot.hscroll);
        // Start at the same retained source boundary as the renderer.  A click
        // therefore addresses the rows on screen after a distant jump, without
        // re-laying out the preceding portion of a minified logical line.
        let mut screen_row = 0;
        for line in snapshot.top_line..buffer.line_count() {
            let start = if line == snapshot.top_line { snapshot.wrap_source } else { 0 };
            let length = buffer.line_char_len(line)?;
            let remaining_rows = body_rows.saturating_sub(screen_row);
            let limit = text_width.saturating_mul(remaining_rows.saturating_add(2)).saturating_add(2);
            let line_start = buffer.line_start(line)?;
            let end = if buffer.invisible_ranges().is_empty() { start.saturating_add(limit).min(length) } else { length };
            let (text, source_map) = if let Some(projected) = buffer.visible_projection(line_start + start, line_start + end) {
                (projected.text, Some(projected.source_offsets))
            } else {
                (buffer.line_slice(line, start..start.saturating_add(limit).min(length))?.0, None)
            };
            if text.is_empty() && length > 0 { continue; }
            let continuing = start > 0 && buffer.line_start(line).and_then(|line_start| buffer.char_at(line_start + start - 1).zip(buffer.char_at(line_start + start)))
                .is_some_and(|(previous, at)| crate::wrap::continues_overlong(previous, at));
            for row in crate::wrap::IncrementalRows::at_row_source(&text, text_width, 0, continuing) {
                if screen_row == relative_row {
                    let display = crate::wrap::row_source_at(&text, row, text_column);
                    let source = source_map.as_ref().map_or(line_start + start + display, |map| map[display]);
                    return Some((snapshot.id, source));
                }
                screen_row += 1;
                if screen_row >= body_rows { return Some((snapshot.id, buffer.size())); }
            }
        }
        Some((snapshot.id, buffer.size()))
    }

    fn minibuffer_candidate_at(&self, position: MousePosition) -> Option<usize> {
        let state = self.state.borrow();
        let (minibuffer, _) = state.minibuffer.as_ref()?;
        let view = minibuffer.view();
        // Use the renderer's bottom-area layout directly: terminal SGR rows are
        // one-based cells, while BottomAreaLayout rows are zero-based frame rows.
        let layout = crate::render::bottom_area_layout(state.frame_size.1, "", Some(&view));
        let candidate_row = position.row.checked_sub(layout.buffer_rows + 1)?;
        let selected_row = view.candidates.iter().position(|candidate| candidate.selected)?;
        let first_index = minibuffer.selected_index()?.saturating_sub(selected_row);
        (candidate_row < view.candidates.len()).then_some(first_index + candidate_row)
    }

    fn select_minibuffer_candidate_index(&mut self, index: usize) {
        if let Some((minibuffer, _)) = self.state.borrow_mut().minibuffer.as_mut() {
            minibuffer.select_completion_index(index);
        }
    }

    fn select_minibuffer_candidate(&mut self, index: usize) {
        self.select_minibuffer_candidate_index(index);
        self.handle_minibuffer_key(Key::named(KeyBase::Return));
    }

    fn mouse_resize_axis(&self, position: MousePosition) -> Option<Axis> {
        let state = self.state.borrow();
        let (width, height) = state.frame_size;
        let snapshots = state.windows.snapshots(width, height);
        if snapshots.iter().any(|window| position.row + 1 == window.edges[3]) { return Some(Axis::Horizontal); }
        snapshots.iter().any(|window| position.column == window.edges[2]).then_some(Axis::Vertical)
    }

    fn select_mouse_window(&mut self, id: usize, point: usize) {
        let mut state = self.state.borrow_mut();
        let old = state.buffers.current().point_char_index();
        state.windows.save_selected_point(old);
        if !state.windows.select(id) { return; }
        let name = state.windows.selected_buffer().to_owned();
        if state.buffers.switch_to(&name) { let _ = state.buffers.current_mut().set_point(point); state.windows.save_selected_point(point); }
    }

    fn drag_mouse_region(&mut self, mark: usize, point: usize) {
        let mut state = self.state.borrow_mut();
        let buffer = state.buffers.current_mut();
        let _ = buffer.set_mark_at(mark); let _ = buffer.set_point(point);
    }

    fn select_mouse_word(&mut self) {
        let mut state = self.state.borrow_mut(); let buffer = state.buffers.current_mut(); let point = buffer.point_char_index();
        let word = |character: char| character.is_alphanumeric() || character == '_';
        let mut start = point.min(buffer.size()); while start > 0 && buffer.char_at(start - 1).is_some_and(word) { start -= 1; }
        let mut end = point.min(buffer.size()); while buffer.char_at(end).is_some_and(word) { end += 1; }
        let _ = buffer.set_mark_at(start); let _ = buffer.set_point(end);
    }

    fn select_mouse_line(&mut self) {
        let mut state = self.state.borrow_mut(); let buffer = state.buffers.current_mut(); let point = buffer.point_char_index();
        let start = buffer.line_beginning_at(point).unwrap_or(0); let end = buffer.line_end_at(point).unwrap_or(buffer.size());
        let end = if end < buffer.size() && buffer.char_at(end) == Some('\n') { end + 1 } else { end };
        let _ = buffer.set_mark_at(start); let _ = buffer.set_point(end);
    }

    fn toggle_mouse_cursor(&mut self, point: usize) {
        let mut state = self.state.borrow_mut(); let name = state.buffers.current().name().to_owned();
        let existing = state.multiple_cursors.get(&name).and_then(|cursors| cursors.iter().position(|cursor| state.buffers.current().marker_position(cursor.point_marker) == Some(point)));
        if let Some(index) = existing { let cursor = state.multiple_cursors.get_mut(&name).unwrap().remove(index); state.buffers.current_mut().remove_marker(cursor.point_marker); if let Some(mark) = cursor.mark_marker { state.buffers.current_mut().remove_marker(mark); } }
        else { let marker = state.buffers.current_mut().create_marker(point); state.multiple_cursors.entry(name).or_default().push(Cursor::new(marker, None, false)); }
    }

    /// Installs the GUI wake callback used by reader threads. This does not spawn a process.
    pub fn set_process_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.processes.set_wake(Some(Arc::clone(&wake)));
        self.git.set_wake(Some(wake));
    }

    /// Starts Git work without blocking the GUI; [`Self::poll_processes`] installs its result.
    pub fn run_git(&mut self, command: GitCommand) -> Result<(), String> {
        let environment = self.process_environment_for(&command.repository);
        self.git.run(command.with_default_environment(environment))
    }

    fn begin_git_workflow(&mut self, command: GitCommand, operation_id: u64) -> Result<(), String> {
        let environment = self.process_environment_for(&command.repository);
        self.git.begin_workflow(command.with_default_environment(environment), operation_id)
    }

    fn next_magit_operation_id(&mut self) -> u64 {
        let mut state = self.state.borrow_mut();
        let id = state.next_magit_operation_id;
        state.next_magit_operation_id += 1;
        id
    }

    fn finish_magit_workflow(&mut self, repository: &Path, operation_id: u64) {
        self.git.finish_workflow(repository, operation_id);
    }

    /// Runs pending deadline work once. Front ends call this when their timer expires.
    pub fn tick(&mut self, now: Instant) -> bool {
        let which_key = if self.state.borrow().global_minor_modes.get("which-key-mode").copied().unwrap_or(true) { self.show_due_which_key(now) } else { false };
        let corfu = self.show_due_corfu(now);
        let hover = self.show_due_hover(now);
        let started = self.start_due_ripgrep(now);
        let publish_primary = {
            let mut state = self.state.borrow_mut();
            state.primary_selection_due.filter(|due| *due <= now).map(|_| {
                state.primary_selection_due = None;
            }).is_some()
        };
        if publish_primary { self.publish_active_region_to_primary(); }
        let due = {
            let mut state = self.state.borrow_mut();
            state.dired_listings.iter_mut().filter_map(|(name, listing)| listing.auto_revert_due(now).then(|| name.clone())).collect::<Vec<_>>()
        };
        for name in &due { self.refresh_dired_listing(name, false); }
        let reverted = if self.state.borrow().global_minor_modes.get("global-auto-revert-mode").copied().unwrap_or(true) { self.auto_revert_file_buffers(now) } else { false };
        let editor_opened = self.open_ready_magit_editor();
        which_key || corfu || hover || started || publish_primary || !due.is_empty() || reverted || editor_opened
    }

    fn hide_hover(&mut self, suppress: bool) {
        let mut state = self.state.borrow_mut();
        state.hover_due = None; state.hover_popup = None;
        if suppress { state.hover_suppressed_until = Some(Instant::now() + Duration::from_millis(500)); }
    }

    fn schedule_hover_popup(&mut self) {
        let mut state = self.state.borrow_mut();
        let id = state.buffers.current().id();
        let ruby = matches!(state.buffers.current().mode_name(), "ruby-mode" | "ruby-ts-mode");
        // The recorded 0.5-second movement suppression is shorter than the
        // 0.6-second Eldoc idle delay, so retain this pending deadline; by the
        // time it fires the suppression has elapsed.
        state.hover_due = (ruby && self.lsp_buffers.get(&id).is_some_and(|buffer| buffer.hover && self.lsp.initialized(&buffer.key)))
            .then(|| Instant::now() + Duration::from_millis(600));
    }

    fn show_due_hover(&mut self, now: Instant) -> bool {
        if !self.state.borrow().hover_due.is_some_and(|due| due <= now) { return false; }
        self.state.borrow_mut().hover_due = None;
        self.request_hover()
    }

    fn request_hover(&mut self) -> bool {
        let (id, key, uri, line, character, revision, point) = {
            let state = self.state.borrow(); let buffer = state.buffers.current(); let id = buffer.id();
            if !matches!(buffer.mode_name(), "ruby-mode" | "ruby-ts-mode") { return false; }
            let Some(session) = self.lsp_buffers.get(&id).filter(|session| session.hover && self.lsp.initialized(&session.key)) else { return false; };
            let (line, character) = crate::lsp::utf16_position(&buffer.contents(), buffer.point_char_index());
            (id, session.key.clone(), session.uri.clone(), line, character, buffer.revision(), buffer.point_char_index())
        };
        self.lsp.request(&key, "textDocument/hover", serde_json::json!({"textDocument":{"uri":uri},"position":{"line":line,"character":character}})).map(|request| { self.lsp_pending.insert(request, LspPending::Hover { buffer_id: id, revision, point }); true }).unwrap_or(false)
    }

    /// Handles Corfu's deliberately small transient keymap.  TAB is absent so
    /// it falls through to M12's ordinary `indent-for-tab-command`.
    fn handle_corfu_key(&mut self, key: &Key) -> bool {
        let notation = key.to_string();
        let popup = {
            let mut state = self.state.borrow_mut();
            state.corfu_due = None;
            state.corfu_popup.take()
        };
        let Some(mut popup) = popup else { return false; };
        match notation.as_str() {
            "M-n" | "<down>" => { popup.next(); self.state.borrow_mut().corfu_popup = Some(popup); true }
            "M-p" | "<up>" => { popup.previous(); self.state.borrow_mut().corfu_popup = Some(popup); true }
            "RET" => {
                let candidate = popup.selected().to_owned();
                let replacement = popup.selected_replacement().cloned();
                let before = self.state.borrow().buffers.current().point_char_index();
                self.record_edit(false, |editor| {
                    let mut state = editor.state.borrow_mut();
                    let buffer = state.buffers.current_mut();
                    let (start, end, text) = replacement.map(|edit| (edit.start, edit.end, edit.text)).unwrap_or((popup.prefix_start, popup.prefix_end, candidate));
                    let _ = buffer.delete_range(start, end);
                    let _ = buffer.set_point(start);
                    buffer.insert_str(&text);
                });
                self.normalize_current_point_after_command(before);
                let mut state = self.state.borrow_mut();
                let point = state.buffers.current().point_char_index();
                state.windows.save_selected_point(point);
                state.last_command_was_self_insert = false;
                true
            }
            "C-g" => true,
            // Any ordinary editor command, including TAB, dismisses the popup
            // before the standard keymaps receive it.
            _ => false,
        }
    }

    fn schedule_corfu_popup(&mut self) {
        let mut state = self.state.borrow_mut();
        state.corfu_popup = None;
        state.corfu_due = crate::corfu::has_word_prefix(state.buffers.current())
            .then(|| Instant::now() + Duration::from_millis(50));
    }

    fn show_due_corfu(&mut self, now: Instant) -> bool {
        let mut state = self.state.borrow_mut();
        if !state.corfu_due.is_some_and(|due| now >= due) { return false; }
        state.corfu_due = None;
        let id = state.buffers.current().id();
        let lsp_request = self.lsp_buffers.get(&id).filter(|buffer| buffer.completion && self.lsp.initialized(&buffer.key)).map(|buffer| {
            (buffer.key.clone(), buffer.uri.clone(), crate::lsp::utf16_position(state.buffers.current().contents().as_str(), state.buffers.current().point_char_index()), state.buffers.current().revision())
        });
        if let Some((key, uri, (line, character), revision)) = lsp_request {
            drop(state);
            if let Ok(request) = self.lsp.request(&key, "textDocument/completion", serde_json::json!({"textDocument":{"uri":uri},"position":{"line":line,"character":character}})) {
                self.lsp_pending.insert(request, LspPending::Completion { buffer_id: id, revision });
            }
            return false;
        }
        state.corfu_popup = crate::corfu::Popup::from_buffer(state.buffers.current());
        state.corfu_popup.is_some()
    }

    fn handle_which_key_key(&mut self, key: &Key) -> bool {
        let notation = key.to_string();
        let mut state = self.state.borrow_mut();
        if state.which_key.is_none() { return false; }
        if notation == "C-h" {
            state.which_key_paging = true;
            return true;
        }
        if !state.which_key_paging { return false; }
        let popup = state.which_key.as_mut().expect("popup checked above");
        match notation.as_str() {
            "n" => popup.next_page(),
            "p" => popup.previous_page(),
            _ => return false,
        }
        state.echo_message = popup.header();
        state.which_key_paging = false;
        true
    }

    fn show_due_which_key(&mut self, now: Instant) -> bool {
        let mut state = self.state.borrow_mut();
        if !state.which_key_due.is_some_and(|due| now >= due) { return false; }
        let Some(prefix) = state.dispatcher.pending_sequence() else { state.which_key_due = None; return false; };
        let mode = state.mode_keymaps.get(state.buffers.current().mode_name());
        let mut bindings = mode.into_iter().chain(std::iter::once(&state.keymap)).flat_map(|map| map.continuations(&prefix))
            .map(|(key, description)| crate::which_key::Binding { key: key.to_string(), description }).collect::<Vec<_>>();
        bindings.sort_by(|left, right| left.key.cmp(&right.key));
        bindings.dedup_by(|left, right| left.key == right.key);
        let columns = state.frame_size.0;
        let rows = (state.frame_size.1 / 4).max(1);
        let popup = crate::which_key::Popup::new(prefix.to_string(), bindings, columns, rows);
        state.echo_message = popup.header();
        state.which_key = Some(popup);
        state.which_key_paging = false;
        state.which_key_due = None;
        true
    }

    /// Sweeps file buffers after Emacs's five-second `auto-revert-interval`.
    /// Metadata is probed once per buffer; contents are read only after a changed stamp.
    fn auto_revert_file_buffers(&mut self, now: Instant) -> bool {
        let mut state = self.state.borrow_mut();
        if now.duration_since(state.last_auto_revert_check) < Duration::from_secs(5) { return false; }
        state.last_auto_revert_check = now;
        let mut reverted = None;
        let mut error = None;
        for buffer in state.buffers.file_buffers_mut() {
            match buffer.auto_revert_if_changed() {
                Ok(true) => reverted = Some(buffer.name().to_owned()),
                Ok(false) => {}
                Err(current) => error = Some(current.to_string()),
            }
        }
        if let Some(error) = error { state.last_command_error = Some(error); }
        if let Some(name) = reverted { state.echo_message = format!("Reverting buffer ‘{name}’"); true } else { false }
    }

    /// Revert-buffer's Dired behavior remains its existing explicit listing refresh.
    fn revert_current_buffer(&mut self) {
        let (name, path, modified, is_dired) = {
            let state = self.state.borrow();
            let buffer = state.buffers.current();
            (buffer.name().to_owned(), buffer.file_path().map(Path::to_path_buf), buffer.is_modified(), state.dired_listings.contains_key(buffer.name()))
        };
        if is_dired { self.refresh_dired_listing(&name, true); return; }
        let Some(path) = path else { return; };
        let prompt = if modified { format!("Discard edits and reread from {}? ", path.display()) } else { format!("Revert buffer from file {}? ", path.display()) };
        self.start_minibuffer(prompt, MinibufferKind::YesOrNo, MinibufferCallback::Rust(Box::new(move |editor, answer| {
            if answer.as_deref() != Some("y") { return; }
            let result = editor.state.borrow_mut().buffers.current_mut().revert_from_disk();
            if let Err(error) = result { editor.command_error(error.to_string()); }
        })));
    }

    fn start_sib(&mut self) {
        let (buffer_id, buffer_name, input, line, column, revision, directory) = {
            let state = self.state.borrow(); let buffer = state.buffers.current();
            let (line, column) = buffer.point(); (buffer.id(), buffer.name().to_owned(), buffer.contents(), line, column, buffer.revision(), buffer.default_directory().map(Path::to_path_buf).unwrap_or_else(|| buffer.file_path().and_then(Path::parent).unwrap_or(Path::new("/")).to_path_buf()))
        };
        let root = crate::project::root_from_directory(&directory).unwrap_or(directory);
        let mut command = Command::new("seeing_is_believing");
        command.args(["--xmpfilter-style", "--alignment-strategy", "chunk"]).current_dir(&root).env_clear().envs(self.process_environment_for(&root));
        let generation = { let mut state = self.state.borrow_mut(); let generation = state.next_sib_generation; state.next_sib_generation += 1; generation };
        match self.processes.spawn_with_input(&mut command, generation, input.into_bytes()) {
            Ok(process_id) => self.state.borrow_mut().sib = Some(SibSession { process_id, generation, buffer_id, buffer_name, line, column, revision, stdout: String::new() }),
            Err(error) if error.starts_with("Searching for program:") => self.command_error("seeing_is_believing not found".into()),
            Err(error) => self.command_error(error),
        }
    }

    fn finish_sib(&mut self, completion: ProcessCompletion) {
        let Some(session) = self.state.borrow().sib.as_ref().filter(|session| session.process_id == completion.id && session.generation == completion.generation).map(|session| (session.buffer_id, session.buffer_name.clone(), session.line, session.column, session.revision, session.stdout.clone())) else { return; };
        self.state.borrow_mut().sib = None;
        if !(completion.status.success() || completion.status.code() == Some(1)) {
            let message = if completion.stderr.is_empty() { session.5 } else { completion.stderr };
            self.command_error(message); return;
        }
        if self.state.borrow().buffers.get(&session.1).is_none_or(|buffer| buffer.id() != session.0 || buffer.revision() != session.4) {
            self.state.borrow_mut().echo_message = "Buffer changed while seeing_is_believing ran; result discarded".into(); return;
        }
        let replacement = crate::sib::merge_output(&session.5);
        self.record_edit(false, |editor| {
            let mut state = editor.state.borrow_mut();
            let Some(buffer) = state.buffers.get_mut(&session.1).filter(|buffer| buffer.id() == session.0) else { return; };
            let size = buffer.size(); let _ = buffer.delete_range(0, size); buffer.insert_str(&replacement);
            let point = buffer.line_start(session.2).map(|start| start + session.3.min(buffer.line_char_len(session.2).unwrap_or(0))).unwrap_or_else(|| buffer.size()); let _ = buffer.set_point(point);
        });
    }

    /// S6 divergence: native export identifies itself as omashu-emacs rather than Emacs.
    fn start_org_export_dispatcher(&mut self) {
        let mut state = self.state.borrow_mut();
        state.org_export_dispatcher = Some(OrgExportDispatcher::Export);
        state.echo_message = "Export: [h] HTML".into();
    }

    fn handle_org_export_dispatcher(&mut self, key: &Key) -> bool {
        let stage = self.state.borrow().org_export_dispatcher;
        let Some(stage) = stage else { return false; };
        let choice = key.to_string();
        match (stage, choice.as_str()) {
            (_, "C-g") => {
                let mut state = self.state.borrow_mut();
                state.org_export_dispatcher = None;
                state.echo_message = "Quit".into();
            }
            (OrgExportDispatcher::Export, "h") => {
                let mut state = self.state.borrow_mut();
                state.org_export_dispatcher = Some(OrgExportDispatcher::Html);
                state.echo_message = "HTML: [h] to file  [H] to buffer".into();
            }
            (OrgExportDispatcher::Html, "h" | "H") => {
                self.state.borrow_mut().org_export_dispatcher = None;
                self.export_org_html(choice == "H");
            }
            _ => {
                let mut state = self.state.borrow_mut();
                state.org_export_dispatcher = None;
                state.echo_message = "Quit".into();
            }
        }
        true
    }

    fn export_org_html(&mut self, buffer_output: bool) {
        let (source, path, title, author) = {
            let buffer = self.buffer();
            let source = buffer.contents();
            let metadata = crate::org_export::metadata_from_org(&source, "omashu-emacs 0.1.0");
            (source, buffer.file_path().map(Path::to_path_buf), metadata.title, metadata.author)
        };
        let html = crate::org_export::full(&source, crate::org_export::Metadata { title, author, generator: "omashu-emacs 0.1.0".into() });
        if buffer_output {
            let name = "*Org HTML Export*";
            let mut state = self.state.borrow_mut();
            let buffer = state.buffers.get_or_create(name); buffer.set_read_only(false); let size = buffer.size(); let _ = buffer.delete_range(0, size); buffer.insert_str(&html); let _ = buffer.set_point(0); buffer.set_read_only(true);
            state.buffers.switch_to(name); state.windows.set_selected_buffer(name, 0);
        } else {
            let Some(path) = path else { self.command_error("Current buffer is not visiting a file".into()); return; };
            let output = path.with_extension("html");
            match fs::write(&output, html) { Ok(()) => self.state.borrow_mut().echo_message = format!("Wrote {}", output.display()), Err(error) => self.command_error(error.to_string()) }
        }
    }

    fn start_org_babel(&mut self) {
        let block = { let state = self.state.borrow(); crate::org_babel::block_at(state.buffers.current().rope(), state.buffers.current().point_char_index()) };
        let Some(block) = block else { return; };
        match block.language.as_str() {
            "mermaid" => self.run_mermaid_babel(block),
            "ruby" | "emacs-lisp" | "org" => {
                let language = block.language.clone(); let prompt = format!("Evaluate this {language} code block on your system? ");
                self.start_minibuffer(prompt, MinibufferKind::YesOrNo, MinibufferCallback::Rust(Box::new(move |editor, answer| {
                    if answer.as_deref() == Some("y") { match language.as_str() { "ruby" => editor.run_ruby_babel(block), "emacs-lisp" => editor.run_elisp_babel(block), "org" => editor.run_org_babel(block), _ => unreachable!() }; }
                    else { editor.state.borrow_mut().echo_message = format!("Evaluation of this {language} code block is aborted."); }
                })));
            }
            _ => self.command_error(format!("No Babel executor for {}", block.language)),
        }
    }

    fn run_ruby_babel(&mut self, block: crate::org_babel::Block) {
        let (buffer_id, buffer_name, revision, directory) = { let state = self.state.borrow(); let buffer = state.buffers.current(); (buffer.id(), buffer.name().to_owned(), buffer.revision(), buffer.default_directory().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("/"))) };
        let input = if block.results == "output" { block.body.clone() } else { format!("print((begin\n{}\nend).inspect)", block.body) };
        let generation = { let mut state = self.state.borrow_mut(); let generation = state.next_babel_generation; state.next_babel_generation += 1; generation };
        let mut command = Command::new("ruby"); command.current_dir(&directory).env_clear().envs(self.process_environment_for(&directory));
        match self.processes.spawn_with_input(&mut command, generation, input.into_bytes()) {
            Ok(process_id) => {
                self.state.borrow_mut().babel = Some(BabelSession { process_id, generation, buffer_id, buffer_name, revision, end: block.end, old_results_end: block.old_results_end, results: block.results, result: None, raw_result: false, stdout: String::new() });
                self.state.borrow_mut().echo_message = "Evaluating ruby code block...".into();
            }
            Err(error) => self.command_error(error),
        }
    }

    fn run_elisp_babel(&mut self, block: crate::org_babel::Block) {
        let value = { let state = self.state.borrow(); let buffer = state.buffers.current(); let context = crate::elisp_subset::Context { file_name: buffer.file_path().and_then(|path| path.to_str()), buffer_name: buffer.name(), yas_text: "" };
            match crate::elisp_subset::evaluate_value(&block.body, &context) { Ok(crate::elisp_subset::Value::Text(value)) => value, Ok(crate::elisp_subset::Value::Choice(_)) | Err(_) => format!("elisp-subset: unsupported form {}", block.body) }
        };
        self.insert_babel_result(block, value, false);
    }

    fn run_org_babel(&mut self, block: crate::org_babel::Block) { self.state.borrow_mut().echo_message = block.body.trim_end_matches('\n').into(); }

    fn run_mermaid_babel(&mut self, block: crate::org_babel::Block) {
        let Some(file) = block.file.as_deref() else { self.command_error("mermaid requires a \":file\" header argument".into()); return; };
        let (buffer_id, buffer_name, revision, directory) = { let state = self.state.borrow(); let buffer = state.buffers.current(); (buffer.id(), buffer.name().to_owned(), buffer.revision(), buffer.default_directory().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("/"))) };
        let generation = { let mut state = self.state.borrow_mut(); let generation = state.next_babel_generation; state.next_babel_generation += 1; generation };
        let input = mermaid_input_path(generation);
        if let Err(error) = fs::write(&input, &block.body) { self.command_error(error.to_string()); return; }
        let output = directory.join(file); let mut command = Command::new("mmdc"); command.args(["-i", input.to_string_lossy().as_ref(), "-o", output.to_string_lossy().as_ref()]).current_dir(&directory).env_clear().envs(self.process_environment_for(&directory));
        match self.processes.spawn_with_input(&mut command, generation, Vec::new()) {
            Ok(process_id) => self.state.borrow_mut().babel = Some(BabelSession { process_id, generation, buffer_id, buffer_name, revision, end: block.end, old_results_end: block.old_results_end, results: "value".into(), result: Some(format!("[[file:{file}]]")), raw_result: true, stdout: String::new() }),
            Err(error) if error.starts_with("Searching for program:") => { let _ = fs::remove_file(&input); self.command_error("mmdc not found; install mermaid-cli".into()) }
            Err(error) => { let _ = fs::remove_file(&input); self.command_error(error) }
        }
    }

    fn insert_babel_result(&mut self, block: crate::org_babel::Block, value: String, raw: bool) {
        if block.results == "silent" { self.state.borrow_mut().echo_message = value.trim_end_matches('\n').into(); return; }
        let result = if raw { crate::org_babel::raw_result_text(&value) } else { crate::org_babel::result_text(&value) };
        self.record_edit(false, |editor| { let mut state = editor.state.borrow_mut(); let buffer = state.buffers.current_mut(); let _ = buffer.delete_range(block.end, block.old_results_end); let _ = buffer.set_point(block.end); buffer.insert_str(&result); });
    }

    fn finish_babel(&mut self, completion: ProcessCompletion) {
        let Some(session) = self.state.borrow().babel.as_ref().filter(|session| session.process_id == completion.id && session.generation == completion.generation).map(|session| (session.buffer_id, session.buffer_name.clone(), session.revision, session.end, session.old_results_end, session.results.clone(), session.result.clone(), session.raw_result, session.stdout.clone())) else { return; };
        // Only mermaid writes an input file; removing an absent one is a no-op.
        let _ = fs::remove_file(mermaid_input_path(completion.generation));
        self.state.borrow_mut().babel = None;
        if !completion.status.success() { self.command_error(if completion.stderr.is_empty() { session.8 } else { completion.stderr }); return; }
        let value = session.6.unwrap_or(session.8);
        if session.5 == "silent" { self.state.borrow_mut().echo_message = value.trim_end_matches('\n').into(); return; }
        if self.state.borrow().buffers.get(&session.1).is_none_or(|buffer| buffer.id() != session.0 || buffer.revision() != session.2) { self.state.borrow_mut().echo_message = "Buffer changed while Babel ran; result discarded".into(); return; }
        let result = if session.7 { crate::org_babel::raw_result_text(&value) } else { crate::org_babel::result_text(&value) };
        self.record_edit(false, |editor| { let mut state = editor.state.borrow_mut(); let buffer = state.buffers.get_mut(&session.1).expect("Babel buffer remains open"); let _ = buffer.delete_range(session.3, session.4); let _ = buffer.set_point(session.3); buffer.insert_str(&result); });
    }

    fn mark_sib_line(&mut self) {
        let (line, column, text) = { let buffer = self.buffer(); let (line, column) = buffer.point(); (line, column, buffer.contents()) };
        let mut lines = text.lines().map(str::to_owned).collect::<Vec<_>>();
        if lines.get(line).is_none_or(|current| !current.contains("# =>")) && let Some(current) = lines.get_mut(line) { current.push_str(" # =>"); }
        let mut replacement = lines.join("\n"); if text.ends_with('\n') { replacement.push('\n'); }
        replacement = crate::sib::align_chunk_at(&replacement, line);
        self.record_edit(false, |editor| {
            let mut state = editor.state.borrow_mut(); let buffer = state.buffers.current_mut(); let size = buffer.size(); let _ = buffer.delete_range(0, size); buffer.insert_str(&replacement);
            let point = buffer.line_start(line).map(|start| start + column.min(buffer.line_char_len(line).unwrap_or(0))).unwrap_or_else(|| buffer.size()); let _ = buffer.set_point(point);
        });
    }

    fn start_rspec(&mut self, action: crate::rspec::Action) {
        let previous = self.state.borrow().last_rspec_command.clone();
        let (root, argv) = match (action, previous) {
            (crate::rspec::Action::Rerun, Some(previous)) => previous,
            (crate::rspec::Action::Rerun, None) => { self.command_error("No previous RSpec run to rerun".into()); return; }
            _ => {
                let context = {
                    let state = self.state.borrow(); let buffer = state.buffers.current();
                    buffer.file_path().map(|file| (file.to_path_buf(), buffer.default_directory().map(Path::to_path_buf), state.rspec_screencasts_root.clone(), state.last_rspec_failure.clone()))
                };
                let Some((file, configured_directory, root_override, last_failure)) = context else { self.command_error("Current buffer is not visiting a file".into()); return; };
                let directory = configured_directory.unwrap_or_else(|| file.parent().unwrap_or(Path::new("/")).to_path_buf());
                let line = self.buffer().position(self.buffer().point_char_index()).map(|(line, _)| line + 1).unwrap_or(1);
                let screencasts = crate::rspec::screencasts_root(root_override.as_deref());
                crate::rspec::command(action, &file, line, &directory, &screencasts, last_failure.as_deref())
            }
        };
        self.state.borrow_mut().last_rspec_command = Some((root.clone(), argv.clone()));
        let Some((program, arguments)) = argv.split_first() else { return; };
        // L7: never ask; this is the user's intended compilation-always-kill behavior.
        if let Some(old) = self.state.borrow_mut().rspec.take() { self.processes.kill(old.process_id); }
        let generation = { let mut state = self.state.borrow_mut(); let generation = state.next_rspec_generation; state.next_rspec_generation += 1; generation };
        let mut command = Command::new(program); command.args(arguments).current_dir(&root).env_clear().envs(self.process_environment_for(&root));
        match self.processes.spawn(&mut command, generation) {
            Ok(process_id) => {
                let mut state = self.state.borrow_mut();
                let buffer = state.buffers.get_or_create("*rspec-compilation*"); buffer.set_mode_name("rspec-compilation-mode"); buffer.set_default_directory(Some(root.clone())); buffer.set_read_only(false);
                let size = buffer.size(); let _ = buffer.delete_range(0, size);
                buffer.insert_str(&format!("-*- mode: rspec-compilation; default-directory: \\\"{}/\\\" -*-\nRSpec Compilation started\n\n", root.display()));
                buffer.set_read_only(true);
                state.rspec = Some(RspecSession { process_id, generation, directory: root, errors: Vec::new(), error_index: 0 });
                let name = "*rspec-compilation*".to_owned(); state.buffers.switch_to(&name); let point = state.buffers.current().point_char_index(); state.windows.set_selected_buffer(name, point);
            }
            Err(error) => self.command_error(error),
        }
    }

    fn rspec_toggle(&mut self) {
        let (path, directory) = { let state = self.state.borrow(); let buffer = state.buffers.current(); (buffer.file_path().map(Path::to_path_buf), buffer.default_directory().map(Path::to_path_buf)) };
        let Some(path) = path else { self.command_error("Current buffer is not visiting a file".into()); return; };
        let root = crate::rspec::project_root(directory.as_deref().unwrap_or_else(|| path.parent().unwrap_or(Path::new("/"))));
        match crate::rspec::toggle(&path, &root) { Some(target) => { if let Err(error) = self.find_file(target) { self.command_error(error.to_string()); } } None => self.command_error("No corresponding spec or source file".into()) }
    }

    fn rspec_move_error(&mut self, next: bool) {
        let (relative, line, directory) = {
            let mut state = self.state.borrow_mut();
            let Some(session) = state.rspec.as_mut() else { return; };
            if session.errors.is_empty() { return; }
            if next { session.error_index = (session.error_index + 1) % session.errors.len(); }
            let (path, line) = session.errors[session.error_index].clone();
            (path, line, session.directory.clone())
        };
        if self.find_file(directory.join(relative)).is_ok() { let line_start = self.buffer().line_start(line.saturating_sub(1)).unwrap_or(0); let _ = self.goto_char(line_start); }
    }

    /// Drains completed process output without blocking.
    pub fn poll_processes(&mut self) -> bool {
        let started = self.tick(Instant::now());
        let lsp_changed = self.poll_lsp();
        let direnv_changed = self.direnv.poll();
        if direnv_changed { self.refresh_current_direnv(); }
        let (generation, process_id, directory, preview_initial) = {
            let state = self.state.borrow();
            let preview_initial = matches!(state.minibuffer.as_ref().map(|(_, callback)| callback), Some(MinibufferCallback::Ripgrep { preview_initial: true, .. }));
            state.ripgrep.as_ref().map(|search| (Some(search.generation), search.process_id, Some(search.directory.clone()), preview_initial))
                .unwrap_or((None, None, None, false))
        };
        let mut received = Vec::new();
        let mut rspec_received = Vec::new();
        let mut sib_received = Vec::new();
        let mut sib_completed = Vec::new();
        let mut babel_received = Vec::new();
        let mut babel_completed = Vec::new();
        let rspec_identity = self.state.borrow().rspec.as_ref().map(|session| (session.generation, session.process_id));
        let sib_identity = self.state.borrow().sib.as_ref().map(|session| (session.generation, session.process_id));
        let babel_identity = self.state.borrow().babel.as_ref().map(|session| (session.generation, session.process_id));
        let changed = self.processes.drain_with_completion(|output| {
            if Some(output.generation) == generation && Some(output.id) == process_id
                && let Some(candidate) = crate::ripgrep::candidate(&output.line)
            {
                let candidate = directory.as_ref().and_then(|directory| candidate.strip_prefix(directory.to_string_lossy().as_ref())
                    .and_then(|candidate| candidate.strip_prefix('/')).map(str::to_owned)).unwrap_or(candidate);
                received.push(candidate);
            }
            if Some((output.generation, output.id)) == rspec_identity { rspec_received.push(output.line); }
            else if Some((output.generation, output.id)) == sib_identity { sib_received.push(output.line); }
            else if Some((output.generation, output.id)) == babel_identity { babel_received.push(output.line); }
        }, |completion| {
            if Some((completion.generation, completion.id)) == sib_identity { sib_completed.push(completion); }
            else if Some((completion.generation, completion.id)) == babel_identity { babel_completed.push(completion); }
        });
        if !sib_received.is_empty() && let Some(session) = self.state.borrow_mut().sib.as_mut() {
            for line in &sib_received { session.stdout.push_str(line); session.stdout.push('\n'); }
        }
        if !babel_received.is_empty() && let Some(session) = self.state.borrow_mut().babel.as_mut() {
            for line in &babel_received { session.stdout.push_str(line); session.stdout.push('\n'); }
        }
        for completion in sib_completed { self.finish_sib(completion); }
        for completion in babel_completed { self.finish_babel(completion); }
        if !rspec_received.is_empty() {
            let mut state = self.state.borrow_mut();
            let directory = state.rspec.as_ref().map(|session| session.directory.clone());
            let mut errors = Vec::new();
            if state.buffers.get("*rspec-compilation*").is_some() {
                let buffer = state.buffers.get_or_create("*rspec-compilation*"); buffer.set_read_only(false);
                for line in &rspec_received { buffer.insert_str(line); buffer.insert_str("\n"); if let Some(error) = crate::rspec::error_at(line) { errors.push(error); } }
                buffer.set_read_only(true);
            }
            let last_failure = errors.last().map(|(path, line)| format!("{}:{}", path.display(), line));
            if let Some(session) = state.rspec.as_mut() { session.errors.extend(errors.iter().cloned()); if !errors.is_empty() { session.error_index = session.errors.len() - 1; } }
            if last_failure.is_some() { state.last_rspec_failure = last_failure; }
            let _ = directory;
        }
        let finished_rspec = self.state.borrow().rspec.as_ref().map(|session| (session.process_id, session.generation)).filter(|(id, _)| !self.processes.is_live(*id));
        if let Some((process_id, generation)) = finished_rspec {
            let mut state = self.state.borrow_mut();
            if state.rspec.as_ref().is_some_and(|session| session.process_id == process_id && session.generation == generation) {
                let buffer = state.buffers.get_or_create("*rspec-compilation*"); buffer.set_read_only(false);
                if !buffer.contents().contains("RSpec Compilation finished") { buffer.insert_str("RSpec Compilation finished, duration 0.01 s\n"); }
                buffer.set_read_only(true);
            }
        }
        if !received.is_empty() {
            let mut state = self.state.borrow_mut();
            let update = state.ripgrep.as_mut().map(|search| {
                search.candidates.extend(received);
                // Ripgrep output arrives in nondeterministic process order. Keep both
                // project and directory searches readable and deterministic before
                // applying Consult's local filter or updating the display.
                search.candidates.sort_by(|left, right| crate::ripgrep::compare_candidates(left, right));
                let (_, _, filter) = crate::ripgrep::split_input(&search.input).unwrap_or_default();
                (search.candidates.clone(), filter)
            });
            if let Some((candidates, filter)) = update
                && let Some((minibuffer, MinibufferCallback::Ripgrep { .. })) = state.minibuffer.as_mut()
            {
                minibuffer.set_completion_candidates(candidates, &filter);
            }
            drop(state);
            if preview_initial { self.preview_ripgrep_current_file(); }
        }
        let mut git_completed = Vec::new();
        let git_changed = self.git.poll(|completion| git_completed.push(completion));
        for completion in git_completed {
            if let Some(repository) = completion.repository.as_ref()
                && let Some(log) = self.git.process_buffer(repository)
            {
                let mut state = self.state.borrow_mut();
                let buffer = state.buffers.get_or_create(completion.process_buffer_name());
                buffer.set_mode_name("magit-process-mode");
                buffer.set_default_directory(Some(repository.clone()));
                buffer.set_read_only(false);
                let size = buffer.size();
                let _ = buffer.delete_range(0, size);
                buffer.insert_str(log);
                buffer.set_read_only(true);
            }
            // Status reads fail normally (no upstream, no stash) and Magit ignores them; a commit
            // whose editor was cancelled exits non-zero by design.
            let quiet = completion.tag.as_deref().is_some_and(|tag| tag.starts_with("magit-status:") || tag.starts_with("magit-remote-context:"))
                || (completion.tag.as_deref() == Some("magit-commit")
                    && self.state.borrow().magit_editor.as_ref().is_some_and(|session| session.outcome == Some(1)))
                // Cancelling the interactive sequence editor intentionally makes
                // Git exit 1; the completion handler refreshes status as success.
                || (completion.tag.as_deref() == Some("magit-rebase-interactive") && completion.status == 1);
            self.receive_magit_completion(&completion);
            let mut message = completion.echo_message();
            if let Some(recovery) = self.state.borrow_mut().magit_stash_recovery.take() { message.push_str(&recovery); }
            if !message.is_empty() && !quiet { self.state.borrow_mut().echo_message = message; }
            if completion.tag.as_deref() == Some("magit-spin") {
                let notice = {
                    let mut state = self.state.borrow_mut();
                    state.magit_spin.is_none().then(|| state.magit_spin_notice.take()).flatten()
                };
                if let Some(notice) = notice { self.state.borrow_mut().echo_message = notice; }
            }
        }
        started || changed || git_changed || direnv_changed || lsp_changed
    }

    /// Begins loading the selected buffer's nearest `.envrc` without waiting for it.
    pub fn refresh_current_direnv(&mut self) {
        let (path, directory) = { let state = self.state.borrow(); let buffer = state.buffers.current(); (buffer.file_path().map(Path::to_path_buf), buffer.default_directory().map(Path::to_path_buf)) };
        let status = self.direnv.request(path.as_deref(), directory.as_deref());
        let mut state = self.state.borrow_mut();
        match status {
            crate::direnv::Status::Denied => state.echo_message = "direnv: denied".into(),
            crate::direnv::Status::None if crate::direnv::Manager::directory(path.as_deref(), directory.as_deref()).is_some() => state.echo_message = "direnv: direnv executable not found".into(),
            _ => {}
        }
    }

    /// Requests a fresh async `direnv export json` after an `.envrc` edit or allow.
    pub fn reload_direnv(&mut self) { let (path, directory) = { let state = self.state.borrow(); let buffer = state.buffers.current(); (buffer.file_path().map(Path::to_path_buf), buffer.default_directory().map(Path::to_path_buf)) }; self.direnv.invalidate(path.as_deref(), directory.as_deref()); self.refresh_current_direnv(); }

    /// Runs `direnv allow <directory>` and reloads without blocking the editor.
    pub fn allow_direnv(&mut self) {
        let (path, directory) = { let state = self.state.borrow(); let buffer = state.buffers.current(); (buffer.file_path().map(Path::to_path_buf), buffer.default_directory().map(Path::to_path_buf)) };
        let status = self.direnv.allow(path.as_deref(), directory.as_deref());
        if status == crate::direnv::Status::None { self.state.borrow_mut().echo_message = "direnv: direnv executable not found".into(); }
    }

    /// The selected buffer's recorded envrc mode-line state.
    pub fn direnv_lighter(&self) -> &'static str { let state = self.state.borrow(); let buffer = state.buffers.current(); self.direnv.status(buffer.file_path(), buffer.default_directory()).lighter() }

    /// Resolves the cached direnv environment for a process working in `directory`.
    ///
    /// An export that is still loading deliberately uses the base environment: like
    /// Emacs envrc, the next process sees the loaded environment without blocking UI.
    pub fn process_environment_for(&self, directory: &Path) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
        let mut environment = self.state.borrow().process_environment.clone().unwrap_or_else(|| std::env::vars_os().collect());
        if let Some(export) = self.direnv.environment(None, Some(directory)) {
            for (name, value) in export {
                if let Some((_, existing)) = environment.iter_mut().find(|(existing, _)| existing == &name) { *existing = value; }
                else { environment.push((name, value)); }
            }
        }
        environment
    }

    /// Testable view of the effective environment a selected-buffer process inherits.
    pub fn process_environment_value(&self, name: &str) -> Option<String> {
        let directory = self.current_directory();
        self.process_environment_for(&directory).iter().find_map(|(key, value)| (key == name).then(|| value.to_string_lossy().into_owned()))
    }

    pub fn process_live_count(&self) -> usize { self.processes.live_count() }

    /// Saves the selected buffer and sends the LSP save notification after a successful write.
    pub fn save_buffer(&mut self) -> Result<(), String> {
        let (id, uri) = { let state = self.state.borrow(); (state.buffers.current().id(), state.buffers.current().file_path().map(|path| format!("file://{}", path.display()))) };
        self.state.borrow_mut().buffers.current_mut().save().map_err(|error| error.to_string())?;
        if let (Some(session), Some(uri)) = (self.lsp_buffers.get(&id), uri) { let _ = self.lsp.notify(&session.key, "textDocument/didSave", serde_json::json!({"textDocument":{"uri":uri}})); }
        Ok(())
    }

    /// Requests orderly LSP shutdown for embedding hosts and editor exit.
    pub fn quit_lsp(&mut self) { self.lsp.shutdown_all(); self.lsp.exit_all(); }
    /// Testable readiness state for the selected managed buffer.
    pub fn lsp_initialized(&self) -> bool { self.lsp_buffers.get(&self.state.borrow().buffers.current().id()).is_some_and(|buffer| self.lsp.initialized(&buffer.key)) }

    fn notify_lsp_saved(&mut self) {
        let id = self.state.borrow().buffers.current().id();
        if let Some(buffer) = self.lsp_buffers.get(&id) && self.lsp.initialized(&buffer.key) { let _ = self.lsp.notify(&buffer.key, "textDocument/didSave", serde_json::json!({"textDocument":{"uri":buffer.uri}})); }
    }
    /// Number of asynchronous Git subprocesses still running.
    pub fn git_live_count(&self) -> usize { self.git.live_count() }

    /// Earliest GUI wakeup for debounced searches and Dired's once-per-second auto-revert probes.
    pub fn next_deadline(&self) -> Option<Instant> {
        let state = self.state.borrow();
        state.ripgrep.as_ref().filter(|search| !search.started).map(|search| search.due)
            .into_iter()
            .chain(state.primary_selection_due)
            .chain(state.which_key_due)
            .chain(state.corfu_due)
            .chain(state.hover_due)
            .chain(state.dired_listings.values().map(crate::dired::Listing::next_auto_revert_deadline))
            .chain(state.buffers.has_file_buffer().then(|| state.last_auto_revert_check + Duration::from_secs(5)))
            // Waiting for Git to hand over COMMIT_EDITMSG.
            .chain(state.magit_editor.as_ref().filter(|session| session.file.is_none())
                .map(|_| Instant::now() + std::time::Duration::from_millis(20)))
            // stdin processes can exit after closing stdout; no reader event then
            // remains to wake the GUI, so retain a bounded idle poll until reaped.
            .chain(self.processes.has_input_processes().then(|| Instant::now() + Duration::from_millis(20)))
            .min()
    }

    /// True once the user asked to quit; the front end should close.
    pub fn should_quit(&self) -> bool {
        self.state.borrow().should_quit
    }

    /// Evaluates Ruby source, showing any error in the echo area.
    pub fn eval(&mut self, code: &str, filename: &str) {
        if let Err(error) = self.eval_result(code, filename) {
            self.state.borrow_mut().echo_message = error;
        }
    }

    /// Evaluates Ruby for an embedding host and returns mruby's inspected result.
    pub fn eval_result(&mut self, code: &str, filename: &str) -> Result<String, String> {
        self.ruby.eval(code, filename)
    }

    /// Runs lifecycle hooks without letting a configuration error unwind a file visit.
    fn run_ruby_hooks(&mut self, event: &str) {
        if let Err(error) = self.ruby.eval(&format!("Editor.__run_hooks({event:?})"), "<omashu-emacs hooks>") {
            self.state.borrow_mut().echo_message = error;
        }
    }

    fn start_lsp_requests(&mut self) {
        let requests = std::mem::take(&mut self.state.borrow_mut().lsp_start_requests);
        for mut command in requests {
            let (path, directory, id) = { let state = self.state.borrow(); let buffer = state.buffers.current(); (buffer.file_path().map(Path::to_path_buf), buffer.default_directory().map(Path::to_path_buf), buffer.id()) };
            let Some(path) = path else { continue; };
            let directory = directory.unwrap_or_else(|| path.parent().unwrap_or(Path::new("/")).to_path_buf());
            let root = crate::project::root_from_directory(&directory).unwrap_or(directory);
            let key = ServerKey { root: root.clone(), language: "ruby".into() };
            command.extend(["--root".into(), root.display().to_string(), "lsp".into()]);
            let environment = self.process_environment_for(&root);
            if let Err(error) = self.lsp.start(key.clone(), &command, &environment) { self.state.borrow_mut().echo_message = error; continue; }
            let inserted = !self.lsp_buffers.contains_key(&id);
            let (incremental, completion, formatting, hover) = self.lsp_buffers.values().find(|buffer| buffer.key == key).map(|buffer| (buffer.incremental, buffer.completion, buffer.formatting, buffer.hover)).unwrap_or((true, false, false, false));
            self.lsp_buffers.entry(id).or_insert_with(|| LspBuffer { key: key.clone(), uri: format!("file://{}", path.display()), text: self.state.borrow().buffers.current().contents(), version: 0, incremental, opened: false, completion, formatting, hover });
            if inserted && self.lsp.initialized(&key) {
                self.open_lsp_buffers(&key);
                if formatting { let _ = self.ruby.eval("Editor::Formatting.lsp_formatter = proc { Editor.__host(\"lsp_format\") }", "<lsp formatter>"); }
            }
            if !self.lsp.initialized(&key) && !self.lsp_pending.values().any(|pending| matches!(pending, LspPending::Initialize(existing) if existing == &key)) {
                let params = serde_json::json!({"processId": std::process::id(), "rootUri": format!("file://{}", root.display()), "capabilities": {"general": {"positionEncodings": ["utf-16"]}, "textDocument": {"synchronization": {"dynamicRegistration": false}, "completion": {}, "hover": {}, "formatting": {}}}});
                if let Ok(id) = self.lsp.request(&key, "initialize", params) { self.lsp_pending.insert(id, LspPending::Initialize(key)); }
            }
        }
    }

    fn install_lsp_formatters(&mut self, key: &ServerKey) {
        let selected = self.state.borrow().buffers.current().name().to_owned();
        let names = self.state.borrow().buffers.names().into_iter().filter(|name| self.state.borrow().buffers.get(name).is_some_and(|buffer| self.lsp_buffers.get(&buffer.id()).is_some_and(|session| session.key == *key && session.formatting))).collect::<Vec<_>>();
        for name in names { self.switch_to_buffer(&name); let _ = self.ruby.eval("Editor::Formatting.lsp_formatter = proc { Editor.__host(\"lsp_format\") }", "<lsp formatter>"); }
        self.switch_to_buffer(&selected);
    }

    fn open_lsp_buffers(&mut self, key: &ServerKey) {
        let open = self.lsp_buffers.values_mut().filter(|buffer| &buffer.key == key && !buffer.opened).map(|buffer| { buffer.opened = true; (buffer.uri.clone(), buffer.text.clone(), buffer.version) }).collect::<Vec<_>>();
        for (uri, text, version) in open { let _ = self.lsp.notify(key, "textDocument/didOpen", serde_json::json!({"textDocument":{"uri":uri,"languageId":"ruby","version":version,"text":text}})); }
    }

    fn sync_current_lsp(&mut self) {
        let id = self.state.borrow().buffers.current().id();
        if !self.lsp_buffers.contains_key(&id) { return; }
        let text = self.state.borrow().buffers.current().contents();
        let Some(buffer) = self.lsp_buffers.get_mut(&id) else { return; };
        if buffer.text == text || !self.lsp.initialized(&buffer.key) { return; }
        buffer.version += 1;
        let change = if buffer.incremental {
            let old_chars = buffer.text.chars().collect::<Vec<_>>(); let new_chars = text.chars().collect::<Vec<_>>();
            let prefix = old_chars.iter().zip(&new_chars).take_while(|(left, right)| left == right).count();
            let suffix = old_chars[prefix..].iter().rev().zip(new_chars[prefix..].iter().rev()).take_while(|(left, right)| left == right).count();
            let old_end = old_chars.len() - suffix; let new_end = new_chars.len() - suffix;
            let (start_line, start_character) = crate::lsp::utf16_position(&buffer.text, prefix); let (end_line, end_character) = crate::lsp::utf16_position(&buffer.text, old_end);
            serde_json::json!({"range":{"start":{"line":start_line,"character":start_character},"end":{"line":end_line,"character":end_character}},"text":new_chars[prefix..new_end].iter().collect::<String>()})
        } else { serde_json::json!({"text":text.clone()}) };
        let _ = self.lsp.notify(&buffer.key, "textDocument/didChange", serde_json::json!({"textDocument":{"uri":buffer.uri,"version":buffer.version},"contentChanges":[change]}));
        buffer.text = text;
    }

    fn start_lsp_format_requests(&mut self) {
        let requests = std::mem::take(&mut self.state.borrow_mut().lsp_format_requests);
        for buffer_id in requests {
            let Some(buffer) = self.lsp_buffers.get(&buffer_id).filter(|buffer| buffer.formatting && self.lsp.initialized(&buffer.key)) else { continue; };
            let key = buffer.key.clone(); let uri = buffer.uri.clone();
            if let Ok(request) = self.lsp.request(&key, "textDocument/formatting", serde_json::json!({"textDocument":{"uri":uri},"options":{"tabSize":2,"insertSpaces":true}})) {
                self.lsp_pending.insert(request, LspPending::Formatting { buffer_id });
            }
        }
    }

    fn poll_lsp(&mut self) -> bool {
        self.start_lsp_format_requests();
        let events = self.lsp.drain(); let changed = !events.is_empty();
        for (key, message) in events {
            if message["method"] == "$/omashu-emacs-crashed" { self.lsp_buffers.retain(|_, buffer| buffer.key != key); self.state.borrow_mut().echo_message = format!("LSP server crashed for {}", key.root.display()); continue; }
            if let (Some(id), Some(method)) = (message.get("id").cloned(), message.get("method").and_then(serde_json::Value::as_str)) {
                let result = match method { "window/workDoneProgress/create" => serde_json::Value::Null, "workspace/configuration" => serde_json::json!([]), _ => serde_json::Value::Null };
                let _ = self.lsp.respond(&key, id, result); continue;
            }
            let Some(id) = message.get("id").and_then(serde_json::Value::as_u64) else { continue; };
            match self.lsp_pending.remove(&id) {
                Some(LspPending::Initialize(_)) => {
                    let capabilities = &message["result"]["capabilities"];
                    let incremental = capabilities.pointer("/textDocumentSync/change").and_then(serde_json::Value::as_u64) == Some(2) || capabilities.get("textDocumentSync").and_then(serde_json::Value::as_u64) == Some(2);
                    let completion = capabilities.get("completionProvider").is_some(); let formatting = capabilities.get("documentFormattingProvider").and_then(serde_json::Value::as_bool) == Some(true); let hover = capabilities.get("hoverProvider").is_some();
                    for buffer in self.lsp_buffers.values_mut().filter(|buffer| buffer.key == key) { buffer.incremental = incremental; buffer.completion = completion; buffer.formatting = formatting; buffer.hover = hover; }
                    self.lsp.set_initialized(&key); let _ = self.lsp.notify(&key, "initialized", serde_json::json!({})); self.open_lsp_buffers(&key); if formatting { self.install_lsp_formatters(&key); }
                }
                Some(LspPending::Completion { buffer_id, revision }) => {
                    let popup = self.lsp_buffers.get(&buffer_id).and_then(|_| {
                        let state = self.state.borrow();
                        (state.buffers.current().id() == buffer_id && state.buffers.current().revision() == revision).then(|| {
                            let buffer = state.buffers.current();
                            let items = message.pointer("/result/items").and_then(serde_json::Value::as_array).or_else(|| message.get("result").and_then(serde_json::Value::as_array)).into_iter().flatten().filter_map(|item| {
                                let label = item.get("label")?.as_str()?.to_owned(); let filter_text = item.get("filterText").and_then(serde_json::Value::as_str).unwrap_or(&label).to_owned(); let sort_text = item.get("sortText").and_then(serde_json::Value::as_str).unwrap_or(&label).to_owned();
                                let replacement = item.get("textEdit").and_then(|edit| Some((edit.get("range")?, edit.get("newText")?.as_str()?))).and_then(|(range, text)| Some(crate::corfu::Replacement { start: lsp_scalar_offset(&buffer.contents(), range.pointer("/start/line")?.as_u64()? as usize, range.pointer("/start/character")?.as_u64()? as usize)?, end: lsp_scalar_offset(&buffer.contents(), range.pointer("/end/line")?.as_u64()? as usize, range.pointer("/end/character")?.as_u64()? as usize)?, text: text.to_owned() })).or_else(|| item.get("insertText").and_then(serde_json::Value::as_str).map(|text| crate::corfu::Replacement { start: buffer.point_char_index(), end: buffer.point_char_index(), text: text.to_owned() }));
                                Some(crate::corfu::LspItem { label, filter_text, sort_text, replacement })
                            }).collect(); crate::corfu::Popup::from_lsp(buffer, items)
                        }).flatten()
                    });
                    if let Some(popup) = popup { self.state.borrow_mut().corfu_popup = Some(popup); }
                }
                Some(LspPending::Hover { buffer_id, revision, point }) => {
                    let text = crate::hover::text(&message["result"]);
                    let state = self.state.borrow();
                    if state.buffers.current().id() == buffer_id && state.buffers.current().revision() == revision && state.buffers.current().point_char_index() == point {
                        drop(state);
                        if let Some(text) = text { self.state.borrow_mut().hover_popup = Some(crate::hover::Popup { text }); }
                    }
                }
                Some(LspPending::Formatting { buffer_id }) => {
                    if let Some(error) = message.get("error").and_then(|error| error.get("message")).and_then(serde_json::Value::as_str) { self.state.borrow_mut().echo_message = format!("LSP formatting failed: {error}"); continue; }
                    let edits = message.get("result").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
                    let current = self.state.borrow().buffers.current().id();
                    if current != buffer_id { continue; }
                    let converted = { let state = self.state.borrow(); let buffer = state.buffers.current(); edits.iter().filter_map(|edit| Some((lsp_scalar_offset(&buffer.contents(), edit.pointer("/range/start/line")?.as_u64()? as usize, edit.pointer("/range/start/character")?.as_u64()? as usize)?, lsp_scalar_offset(&buffer.contents(), edit.pointer("/range/end/line")?.as_u64()? as usize, edit.pointer("/range/end/character")?.as_u64()? as usize)?, edit.get("newText")?.as_str()?.to_owned()))).collect::<Vec<_>>() };
                    self.record_edit(false, |editor| apply_lsp_edits(editor.state.borrow_mut().buffers.current_mut(), converted));
                }
                None => {}
            }
        }
        changed
    }

    /// Opens a file for the server, optionally placing point at one-based line and column.
    pub fn server_open(&mut self, path: &Path, line: Option<usize>, column: Option<usize>, wait: bool) -> Result<PathBuf, String> {
        let path = canonical_server_path(path);
        let was_visited = self.state.borrow().buffers.visits_file(&path);
        self.find_file(&path).map_err(|error| format!("could not open {}: {error}", path.display()))?;
        if let Some(line) = line {
            let mut state = self.state.borrow_mut();
            let buffer = state.buffers.current_mut();
            let line = line.saturating_sub(1).min(buffer.line_count().saturating_sub(1));
            // emacsclient columns are one-based; Buffer offsets are zero-based.
            let point = buffer.line_start(line).unwrap_or(0).saturating_add(column.unwrap_or(1).saturating_sub(1));
            let point = point.min(buffer.line_end_at(point).unwrap_or(buffer.size()));
            buffer.set_point(point).map_err(|error| error.to_string())?;
            state.windows.save_selected_point(point);
        }
        let mut state = self.state.borrow_mut();
        if wait {
            state.server_buffers.insert(path.clone());
            if !was_visited { state.server_created_buffers.insert(path.clone()); }
            state.echo_message = "When done with a buffer, type C-x #".into();
        }
        Ok(path)
    }

    /// Takes a completed server buffer notification, if C-x # was invoked.
    pub fn take_server_edit(&mut self) -> Option<PathBuf> { self.state.borrow_mut().server_edit.take() }

    fn server_edit(&mut self) {
        let completion = {
            let state = self.state.borrow();
            state.buffers.current().file_path().map(canonical_server_path)
                .filter(|path| state.server_buffers.contains(path))
                .map(|path| (path, state.buffers.current().is_modified()))
        };
        match completion {
            Some((path, true)) => {
                // Emacs asks before completing a modified server buffer.
                let prompt = format!("Save file {}? ", path.display());
                self.start_minibuffer(prompt, MinibufferKind::YesOrNo, MinibufferCallback::Rust(Box::new(move |editor, answer| {
                    match answer.as_deref() {
                        Some("y") => match editor.save_server_buffer(&path) {
                            Ok(()) => { editor.complete_server_edit(path); }
                            Err(error) => editor.state.borrow_mut().echo_message = error,
                        },
                        Some("n") => { editor.complete_server_edit(path); }
                        None => {} // C-g leaves the server client waiting.
                        _ => unreachable!("YesOrNo only returns y, n, or cancellation"),
                    }
                })));
            }
            Some((path, false)) => self.complete_server_edit(path),
            None => self.state.borrow_mut().echo_message = "No server editing buffers exist".into(),
        }
    }

    fn save_server_buffer(&mut self, path: &Path) -> Result<(), String> {
        self.state.borrow_mut().buffers.save_file_buffer(path)
    }

    fn complete_server_edit(&mut self, path: PathBuf) {
        let mut state = self.state.borrow_mut();
        // A prompt can outlive the buffer it was opened for.  Keep the waiter pending
        // rather than completing an unrelated current buffer.
        if !state.buffers.visits_file(&path) { return; }
        state.server_buffers.remove(&path);
        let created = state.server_created_buffers.remove(&path);
        let was_current = state.buffers.current().file_path().is_some_and(|file| canonical_server_path(file) == path);
        if created { state.buffers.remove_file_buffer(&path); }
        else if was_current { let _ = state.buffers.switch_to("*scratch*"); }
        if was_current {
            let name = state.buffers.current().name().to_owned();
            let point = state.buffers.current().point_char_index();
            state.windows.set_selected_buffer(name, point);
        }
        // server-buffer-done switches or buries after saving; unlike save-buffer,
        // completing C-x # leaves no write notification in the echo area.
        state.echo_message.clear();
        state.server_edit = Some(path);
    }

    /// Loads an explicitly requested init file, reporting read and Ruby errors in the echo area.
    pub fn load_init(&mut self, path: impl AsRef<Path>) {
        let path = path.as_ref();
        match fs::read_to_string(path) {
            Ok(source) => {
                self.eval(&source, &path.display().to_string());
                self.run_after_init_hook();
            }
            Err(error) => self.state.borrow_mut().echo_message = format!("could not load {}: {error}", path.display()),
        }
    }

    fn run_after_init_hook(&mut self) {
        if self.state.borrow().after_init_ran { return; }
        self.state.borrow_mut().after_init_ran = true;
        if let Err(error) = self.ruby.eval("Editor.__run_hooks(:after_init)", "<after-init>") { self.command_error(error); }
    }

    /// Loads a default init file, silently ignoring a missing file.
    pub fn load_default_init(&mut self, path: impl AsRef<Path>) {
        let path = path.as_ref();
        match fs::read_to_string(path) {
            Ok(source) => self.eval(&source, &path.display().to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => self.state.borrow_mut().echo_message = format!("could not load {}: {error}", path.display()),
        }
        self.run_after_init_hook();
    }

    /// Returns the default XDG configuration location for `init.rb`.
    pub fn default_init_path() -> Option<PathBuf> {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .map(|directory| directory.join("omashu-emacs/init.rb"))
    }

    /// Which-key popup rows, rendered above the echo area after its idle delay.
    pub fn which_key_rows(&self) -> Vec<String> { self.state.borrow().which_key.as_ref().map(crate::which_key::Popup::rows).unwrap_or_default() }

    /// In-buffer Corfu completion popup state, if its auto timer has fired.
    pub fn corfu_popup(&self) -> Option<crate::corfu::Popup> { self.state.borrow().corfu_popup.clone() }
    /// LSP hover child-frame content, visible only for managed Ruby buffers.
    pub fn hover_popup(&self) -> Option<crate::hover::Popup> { self.state.borrow().hover_popup.clone() }

    /// Borrows the current buffer for drawing or inspection.
    pub fn buffer(&self) -> Ref<'_, Buffer> {
        Ref::map(self.state.borrow(), |state| state.buffers.current())
    }

    /// Sets whether the current buffer rejects text modifications.
    pub fn set_current_buffer_read_only(&mut self, read_only: bool) {
        self.state.borrow_mut().buffers.current_mut().set_read_only(read_only);
    }

    /// Sets the current buffer's major mode, primarily for fixture replay and embedding.
    pub fn set_current_mode_name(&mut self, mode_name: impl Into<String>) {
        let mode_name = mode_name.into();
        self.state.borrow_mut().buffers.current_mut().set_mode_name(mode_name.clone());
        self.run_ruby_hooks(&mode_name.replace('-', "_"));
        self.start_lsp_requests();
    }

    /// Borrows the internal (non-system) kill ring.
    pub fn kill_ring(&self) -> Ref<'_, KillRing> {
        Ref::map(self.state.borrow(), |state| &state.kill_ring)
    }

    /// Borrows the internal kill ring mutably, primarily for embedding setup.
    pub fn kill_ring_mut(&self) -> RefMut<'_, KillRing> {
        RefMut::map(self.state.borrow_mut(), |state| &mut state.kill_ring)
    }

    /// Returns open buffer names in most-recently-selected order.
    pub fn buffer_names(&self) -> Vec<String> {
        self.state.borrow().buffers.names()
    }

    /// Ensures an existing non-file buffer is available without changing selection order.
    /// This mirrors Emacs `(get-buffer-create NAME)` for fixture setup.
    pub fn get_or_create_buffer(&mut self, name: &str) {
        self.state.borrow_mut().buffers.get_or_create(name);
    }

    /// Selects an existing buffer or creates it in the selected window.
    /// This is the public primitive used by fixture setup and embedding hosts.
    pub fn select_or_create_buffer(&mut self, name: &str) {
        self.hide_hover(true);
        let mut state = self.state.borrow_mut();
        let old_point = state.buffers.current().point_char_index();
        state.windows.save_selected_point(old_point);
        if !state.buffers.switch_to(name) { state.buffers.get_or_create(name); state.buffers.switch_to(name); }
        let point = state.buffers.current().point_char_index();
        state.windows.set_selected_buffer(name, point);
    }

    /// Sets the selected buffer's directory for commands and deterministic fixture setup.
    pub fn set_current_default_directory(&mut self, directory: PathBuf) { self.state.borrow_mut().buffers.current_mut().set_default_directory(Some(directory)); }

    /// Sets the editor data directory; backups live below it and S6 places live in `places`.
    /// Embedding tests use this to keep all persisted data outside the real home directory.
    pub fn set_data_directory(&mut self, directory: PathBuf) {
        let mut state = self.state.borrow_mut();
        state.buffers.set_backup_directory(Some(directory.join("backup-files")));
        state.buffers.set_undo_directory(Some(directory.join("undo")));
        state.saved_places = crate::save_place::load(&directory.join("places"));
        state.recent_files = crate::recentf::load(&directory.join("recentf"));
        state.data_directory = Some(directory);
        restore_current_place(&mut state);
    }

    /// Erases the selected buffer without changing its window association.
    pub fn erase_current_buffer(&mut self) -> Result<(), String> {
        let mut state = self.state.borrow_mut(); let size = state.buffers.current().size();
        state.buffers.current_mut().delete_range(0, size)?; state.buffers.current_mut().set_point(0)
    }

    /// Inserts fixture or embedding text at point.
    pub fn insert_current_text(&mut self, text: &str) { self.state.borrow_mut().buffers.current_mut().insert_str(text); }

    /// Moves point to a zero-based buffer character position.
    pub fn goto_char(&mut self, position: usize) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        state.buffers.current_mut().set_point(position)?;
        state.windows.save_selected_point(position);
        drop(state);
        self.keep_selected_point_visible();
        self.hide_hover(true);
        self.schedule_hover_popup();
        Ok(())
    }

    /// Sets the selected window's usable text width in display cells.  The desktop
    /// renderer supplies this after subtracting the line-number margin.
    pub fn set_word_wrap_width(&mut self, width: usize) {
        let mut state = self.state.borrow_mut();
        state.word_wrap_width = width.max(1);
        state.visual_goal_column = None;
    }

    /// Display cell `[column, row]` for an arbitrary buffer character boundary.
    /// This inspection API is used by the Emacs fixture replay; hot key handling
    /// lays out only the current logical line in `visual_move`.
    pub fn visual_cell_at(&self, position: usize) -> [usize; 2] {
        let state = self.state.borrow();
        let buffer = state.buffers.current();
        if let Some(projected) = buffer.display_line(buffer.line_index_at(position).unwrap_or(0)) {
            let display = projected.source_offsets.partition_point(|source| *source < position).min(projected.source_offsets.len().saturating_sub(1));
            let cell = crate::wrap::WrapLayout::new(&projected.text, state.word_wrap_width).position(display);
            return [cell.column, cell.row];
        }
        let layout = crate::wrap::WrapLayout::new(&buffer.contents(), state.word_wrap_width);
        let cell = layout.position(position);
        [cell.column, cell.row]
    }

    /// Display cell of point using the selected window's current text width.
    pub fn visual_cursor_cell(&self) -> [usize; 2] {
        self.visual_cell_at(self.state.borrow().buffers.current().point_char_index())
    }

    /// Logical (unwrapped) display column at a source-character boundary.
    pub fn logical_column_at(&self, position: usize) -> usize {
        let state = self.state.borrow();
        let buffer = state.buffers.current();
        let start = buffer.line_start(buffer.line_index_at(position).unwrap_or(0)).unwrap_or(0);
        (start..position.min(buffer.size())).fold(0, |column, source| match buffer.char_at(source) {
            Some('\t') => (column / 2 + 1) * 2,
            _ => column + 1,
        })
    }

    fn visual_move(&mut self, down: bool) {
        let mut state = self.state.borrow_mut();
        let width = state.word_wrap_width;
        let previous_goal = state.visual_goal_column;
        let (target, goal) = {
            let State { buffers, row_index, .. } = &mut *state;
            let buffer = buffers.current();
            let point = buffer.point_char_index();
            let line = buffer.line_index_at(point).unwrap_or(0);
            let start = buffer.line_start(line).unwrap_or(0);
            let offset = point.saturating_sub(start);
            let Some((row_number, row)) = row_index.row_containing(buffer, line, width, offset) else { return; };
            let goal = previous_goal.unwrap_or_else(|| buffer.display_line(line).map_or_else(|| {
                let (prefix, _) = buffer.line_slice(line, row.start..offset.min(row.end)).expect("point is in indexed row");
                crate::wrap::display_width(&prefix, 0, prefix.chars().count())
            }, |projected| {
                let display = projected.source_offsets.partition_point(|source| *source < point).min(projected.cell_columns.len().saturating_sub(1));
                let row_display = projected.source_offsets.partition_point(|source| *source < start + row.start).min(projected.cell_columns.len().saturating_sub(1));
                // Tabs expand from each wrapped row's own column zero, so measure from the row start.
                crate::wrap::display_width(&projected.text, row_display, display)
            }));
            let target_row = if down { row_number.saturating_add(1) } else { row_number.saturating_sub(1) };
            let target = if target_row != row_number { row_index.source_at(buffer, line, width, target_row, goal).map(|source| start + source) } else { None };
            (target, goal)
        };
        if let Some(target) = target {
            let _ = state.buffers.current_mut().set_point(target);
            state.visual_goal_column = Some(goal);
        } else {
            state.visual_goal_column = None;
            if down { state.buffers.current_mut().next_line(); } else { state.buffers.current_mut().previous_line(); }
        }
    }

    /// Window edges for an arbitrary terminal frame in columns and lines.
    /// Split proportions are retained; new splits require 10 columns or 4 lines per child.
    pub fn window_layout(&self, columns: usize, lines: usize) -> Vec<WindowSnapshot> {
        let state = self.state.borrow();
        let echo_lines = crate::render::echo_area_height(columns, lines, &state.echo_message);
        // The ordinary one-line echo area occupies the frame's established baseline.
        // Additional wrapped lines grow the mini-window upward; at the configured
        // maximum its whole capped height is reserved from the ordinary window.
        let lost_rows = if echo_lines <= 1 { 0 } else if echo_lines == lines / 4 { echo_lines } else { echo_lines - 1 };
        state.windows.snapshots_with_bottom_shrink(columns, lines, lost_rows)
    }

    /// Tells the editor the real frame size (columns and total frame lines) so splitting,
    /// balancing and windmove use it. The front end calls this on every layout; until then
    /// the 80x24 recording frame is assumed.
    pub fn set_frame_size(&mut self, columns: usize, lines: usize) {
        let mut state = self.state.borrow_mut();
        let (columns, lines) = (columns.max(1), lines.max(2));
        state.frame_size = (columns, lines);
        let snapshots = state.windows.snapshots(columns, lines);
        for snapshot in &snapshots { keep_window_point_visible(&mut state, snapshot); }
        if let Some(selected) = snapshots.iter().find(|snapshot| snapshot.selected) {
            state.word_wrap_width = window_text_width(&state, selected).max(1);
            // Prime only a small viewport's worth of row checkpoints. This is
            // still lazy (no logical-line layout) and keeps the first wheel
            // gesture as bounded as subsequent ones.
            let width = state.word_wrap_width;
            let State { buffers, row_index, .. } = &mut *state;
            if let Some(buffer) = buffers.get(&selected.buffer) {
                for row in selected.wrap_row..selected.wrap_row.saturating_add(64) {
                    if row_index.row_start(buffer, selected.top_line, width, row).is_none() { break; }
                }
            }
        }
    }

    fn keep_selected_point_visible(&mut self) {
        let mut state = self.state.borrow_mut();
        let (columns, lines) = state.frame_size;
        let snapshot = state.windows.snapshots(columns, lines).into_iter().find(|snapshot| snapshot.selected);
        if let Some(snapshot) = snapshot { keep_window_point_visible(&mut state, &snapshot); }
    }

    /// Window edges in the current frame. The minibuffer owns selection while it is active,
    /// so no ordinary window is selected in that snapshot.
    pub fn window_snapshots(&self) -> Vec<WindowSnapshot> {
        let (columns, lines) = self.state.borrow().frame_size;
        let mut snapshots = self.window_layout(columns, lines);
        if let Some((minibuffer, _)) = self.state.borrow().minibuffer.as_ref() {
            // Ivy's candidates occupy rows directly above the minibuffer, shrinking
            // the visible selected window by their count in recorded layouts.
            let candidate_rows = minibuffer.view().candidates.len();
            for snapshot in &mut snapshots {
                snapshot.selected = false;
                snapshot.edges[3] = snapshot.edges[3].saturating_sub(candidate_rows);
            }
        }
        snapshots
    }

    /// Per-window `(id, window-start character offset, hscroll)` for fixture replay.
    pub fn window_scroll_offsets(&self, columns: usize, lines: usize) -> Vec<(usize, usize, usize)> {
        let state = self.state.borrow();
        state.windows.snapshots(columns, lines).into_iter().filter_map(|window| {
            let buffer = state.buffers.get(&window.buffer)?;
            let mut offset = 0;
            for _ in 0..window.top_line { offset = buffer.line_end_at(offset).ok()?.saturating_add(1); }
            let text_width = columns.saturating_sub(crate::render::line_number_gutter_columns((window.top_line + lines).min(buffer.line_count()).max(1))).max(1);
            let text = buffer.line_text(window.top_line)?;
            let layout = crate::wrap::WrapLayout::new(&text, text_width);
            let row = layout.rows().get(window.wrap_row)?;
            Some((window.id, offset + row.start, window.hscroll))
        }).collect()
    }

    /// Produces viewport-only buffer snapshots for rendering each window.
    pub fn render_window_inputs(&self, columns: usize, lines: usize) -> Vec<WindowRenderInput> {
        // Window-start updates happen with navigation, scrolling, and resize.
        // Rendering must be read-only: re-laying out a whole logical line here
        // made every frame quadratic for minified files.
        let state = self.state.borrow();
        state.windows.snapshots(columns, lines).into_iter().filter_map(|window| {
            let buffer = state.buffers.get(&window.buffer)?;
            // Window snapshots use one-based points so zero is representable in layout history.
            let point = buffer.position(window.point.saturating_sub(1)).ok()?;
            let body_rows = window.edges[3].saturating_sub(window.edges[1]).saturating_sub(1);
            let line_count = buffer.line_count();
            // A viewport begins at its retained screen-row position, not merely at
            // a logical line.  One extra source line covers a first line whose
            // retained wrapped-row offset consumed part of the body.
            let first_line = window.top_line.min(line_count.saturating_sub(1));
            let width = window_text_width(&state, &window);
            // One row of look-ahead lets IncrementalRows decide whether the
            // final visible token continues.  The rope slice is scalar-indexed;
            // only this bounded viewport is materialized.
            let slice_limit = width.saturating_mul(body_rows.saturating_add(2)).saturating_add(2);
            let mut source_lines = Vec::new();
            let mut contributing_lines = 0;
            let mut line = first_line;
            while line < line_count && contributing_lines < body_rows.saturating_add(1) {
                let start = if line == first_line { window.wrap_source } else { 0 };
                let length = buffer.line_char_len(line)?;
                // Projection must be bounded in visible cells, never source scalars:
                // a long hidden target before a short description still belongs here.
                let end = if buffer.invisible_ranges().is_empty() { start.saturating_add(slice_limit).min(length) } else { length };
                let line_start = buffer.line_start(line)?;
                let (text, map) = if let Some(projected) = buffer.visible_projection(line_start + start, line_start + end) {
                    (projected.text, Some(projected.source_offsets.into_iter().map(|offset| offset - line_start).collect::<Vec<_>>()))
                } else {
                    (buffer.line_slice(line, start..end).expect("line slice is valid").0, None)
                };
                // Hidden logical lines contribute no rows, so retain reading until
                // the body is actually full or the buffer ends.
                if !text.is_empty() || length == 0 { contributing_lines += 1; }
                source_lines.push((text, start, map));
                line += 1;
            }
            // Header suffixes are display-only, but they must be part of the raw
            // source passed to the wrapper or its rendered row would discard them.
            if first_line == 0 && buffer.mode_name() == "dired-mode"
                && let Some(listing) = state.dired_listings.get(buffer.name())
                && let Some((header, start, _)) = source_lines.first_mut()
            {
                // The header is short and always starts at zero; retain Dired's
                // display-only suffix when it is in the viewport.
                if *start == 0 {
                    if let Some(free) = listing.free_space_hint() { header.push_str(&free); }
                    let hidden = listing.hidden_count();
                    if hidden > 0 { header.push_str(&format!(" ({hidden} hidden — . to show)")); }
                }
            }
            // Keep this public viewport input's established horizontally-scrolled rows
            // for callers and recordings.  The unshifted source is retained privately
            // below so wrapped-row geometry still uses the original layout.
            let lines = source_lines.iter().map(|(text, _, _)| text.chars().skip(window.hscroll).collect::<String>()).collect::<Vec<_>>();
            let dired_decorations = state.dired_listings.get(buffer.name()).map(|listing| listing.visible_line_decorations().into_iter().skip(first_line).take(lines.len()).collect()).unwrap_or_else(|| vec![None; lines.len()]);
            let has_magit_faces = state.magit_status.as_ref().is_some_and(|session| buffer.name() == session.buffer_name)
                || state.magit_log.as_ref().is_some_and(|session| buffer.name() == session.buffer_name)
                || state.magit_revision.as_ref().is_some_and(|session| buffer.name() == session.buffer_name)
                || state.magit_diff.as_ref().is_some_and(|session| buffer.name() == session.buffer_name)
                || state.magit_interactive_select.as_ref().is_some_and(|session| buffer.name() == session.buffer_name)
                || state.transient.as_ref().is_some_and(|session| buffer.name() == session.buffer_name)
                || buffer.mode_name() == "Git Rebase";
            let mut face_runs = if has_magit_faces {
                let contents = buffer.contents();
                let magit_faces = magit_faces_for(&state, buffer.name(), &contents);
                visible_magit_face_runs(&contents, &magit_faces, first_line, window.hscroll, &lines)
            } else if buffer.mode_name() == "rspec-compilation-mode" {
                let contents = buffer.contents(); let faces = rspec_faces(&contents);
                visible_magit_face_runs(&contents, &faces, first_line, window.hscroll, &lines)
            } else { Vec::new() };
            if buffer.name() == state.buffers.current().name()
                && let Some(session) = state.snippet_session.as_ref()
                && let Some(number) = session.active.get(session.index)
                && let Some(field) = session.fields.iter().find(|field| field.number == *number)
                && let (Ok((start_line, start_column)), Ok((end_line, end_column))) = (buffer.position(session.start + field.start), buffer.position(session.start + field.end))
            {
                for line in start_line..=end_line {
                    let start = if line == start_line { start_column } else { 0 };
                    let end = if line == end_line { end_column } else { buffer.line_char_len(line).unwrap_or(0) };
                    if start < end { face_runs.push(FaceRun { line: line.saturating_sub(first_line), start, end, face: "yas-field-highlight-face".into() }); }
                }
            }
            // Private render metadata: do not change the public input shape used by
            // existing pure-layout callers.  `start` is the first wrapped row to draw.
            face_runs.push(FaceRun { line: usize::MAX, start: window.wrap_row, end: window.hscroll, face: "__word_wrap_start".into() });
            face_runs.push(FaceRun { line: usize::MAX, start: 0, end: 0, face: format!("__direnv_lighter:{}", self.direnv.status(buffer.file_path(), buffer.default_directory()).lighter()) });
            if let Some(session) = self.lsp_buffers.get(&buffer.id()).filter(|session| self.lsp.initialized(&session.key)) { let project = session.key.root.file_name().and_then(|name| name.to_str()).unwrap_or_default(); face_runs.push(FaceRun { line: usize::MAX, start: 0, end: 0, face: format!("__lsp_lighter: [eglot:{project}]") }); }
            // Syntax is queried only for source lines that can contribute rows to this
            // viewport.  The metadata stays private, like the wrap source above, so
            // pure WindowRenderInput constructors retain their stable shape.
            let indent_bars = if state.global_minor_modes.get("indent-bars-mode").copied().unwrap_or(true) { buffer.indent_bar_lines(first_line, first_line + source_lines.len(), window.point.saturating_sub(1)) } else { Vec::new() };
            face_runs.extend(indent_bars.into_iter().filter(|line| !line.levels.is_empty()).map(|line| FaceRun {
                line: line.line - first_line, start: 0, end: 0, face: crate::indent_bars::metadata(&line.levels, line.current),
            }));
            face_runs.extend(source_lines.into_iter().enumerate().flat_map(|(line, (text, start, map))| {
                let raw_length = buffer.line_char_len(first_line + line).unwrap_or(0);
                let hidden_line = raw_length > 0 && text.is_empty();
                let continuing = start > 0 && buffer.line_start(first_line + line).and_then(|line_start| buffer.char_at(line_start + start - 1).zip(buffer.char_at(line_start + start)))
                    .is_some_and(|(previous, at)| crate::wrap::continues_overlong(previous, at));
                let needed = map.is_some() || start > 0 || window.wrap_row > 0 || window.hscroll > 0;
                let mut metadata = Vec::new();
                if needed {
                    metadata.push(FaceRun { line, start, end: 0, face: format!("__word_wrap_source:{text}") });
                    metadata.push(FaceRun { line, start, end: usize::from(continuing), face: "__word_wrap_source_offset".into() });
                }
                if let Some(map) = map { metadata.push(FaceRun { line, start: 0, end: 0, face: format!("__invisible_source_map:{}", map.iter().map(usize::to_string).collect::<Vec<_>>().join(",")) }); }
                if hidden_line { metadata.push(FaceRun { line, start: 0, end: 0, face: "__invisible_line".into() }); }
                metadata
            }));
            Some(WindowRenderInput {
                id: window.id,
                edges: window.edges,
                buffer_name: window.buffer,
                first_line,
                line_count,
                lines,
                dired_decorations,
                face_runs,
                point,
                region: window.selected.then(|| buffer.region()).flatten(),
                selected: window.selected,
                modified: buffer.is_modified(),
            })
        }).collect()
    }

    /// Retains per-window scrolling calculated by the pure rendering layout.
    /// Requests syntax captures only for the body lines visible in each rendered window.
    pub fn visible_highlights(&self, windows: &[WindowRenderLayout]) -> Vec<(usize, Vec<HighlightSpan>)> {
        let state = self.state.borrow();
        windows.iter().filter_map(|layout| {
            let snapshot = state.windows.snapshots(state.frame_size.0, state.frame_size.1).into_iter().find(|snapshot| snapshot.id == layout.id)?;
            let buffer = state.buffers.get(&snapshot.buffer)?;
            let body_rows = layout.rows.len().saturating_sub(1);
            let mut highlights = buffer.highlights(layout.top_line, layout.top_line + body_rows);
            if state.global_minor_modes.get("show-paren-mode").copied().unwrap_or(true) && let Some(range) = crate::show_paren::matching_delimiter(buffer.rope(), buffer.point_char_index())
                && let (Ok((line, start)), Ok((end_line, end))) = (buffer.position(range.start), buffer.position(range.end))
                && line == end_line
            {
                highlights.push((line, start, end, "show-paren-match".into()));
            }
            Some((layout.id, highlights))
        }).collect()
    }

    /// Returns only fake cursors that intersect each rendered viewport. Marker positions
    /// change after every edit and cursor sets preserve command order, so they are not
    /// sorted by line; filtering is O(total cursors) per displayed buffer (not O(lines)).
    /// The returned render work itself is O(visible cursors).
    pub fn render_fake_cursors(&self, windows: &[WindowRenderLayout]) -> Vec<FakeCursorRenderInput> {
        let state = self.state.borrow();
        let snapshots = state.windows.snapshots(state.frame_size.0, state.frame_size.1);
        windows.iter().flat_map(|window| {
            let Some(snapshot) = snapshots.iter().find(|snapshot| snapshot.id == window.id) else { return Vec::new(); };
            let Some(buffer) = state.buffers.get(&snapshot.buffer) else { return Vec::new(); };
            state.multiple_cursors.get(&snapshot.buffer).into_iter().flatten().filter_map(|cursor| {
                let point = buffer.marker_position(cursor.point_marker).and_then(|point| buffer.position(point).ok())?;
                let region = cursor.active.then(|| cursor.mark_marker.and_then(|mark| buffer.marker_position(mark)).and_then(|mark| {
                    let mark = buffer.position(mark).ok()?;
                    Some((point.min(mark), point.max(mark)))
                })).flatten();
                let visible = window.visible_rows.iter().any(|row| {
                    let point_visible = row.source_line == point.0 && row.source_start <= point.1 && point.1 <= row.source_end;
                    let region_visible = region.is_some_and(|(start, end)| (start.0, start.1) <= (row.source_line, row.source_end) && (row.source_line, row.source_start) <= (end.0, end.1));
                    point_visible || region_visible
                });
                visible.then_some(FakeCursorRenderInput { window_id: window.id, point, region })
            }).collect()
        }).collect()
    }

    pub fn save_window_top_lines(&mut self, windows: &[WindowRenderLayout]) {
        let mut state = self.state.borrow_mut();
        for window in windows {
            let (wrap_row, wrap_source) = state.windows.snapshots(state.frame_size.0, state.frame_size.1).into_iter().find(|snapshot| snapshot.id == window.id)
                .map_or((0, 0), |snapshot| (snapshot.wrap_row, snapshot.wrap_source));
            state.windows.set_top_screen_row_source(window.id, window.top_line, wrap_row, wrap_source);
        }
    }

    /// Enables layout history, corresponding to `(winner-mode 1)` in the fixture.
    pub fn enable_winner_mode(&mut self) {
        let mut state = self.state.borrow_mut();
        state.winner_enabled = true;
        state.winner_history = vec![state.windows.clone()];
        state.winner_index = 0;
    }

    /// The built-in M-x command names, before init-defined Ruby commands.
    pub fn builtin_command_names() -> Vec<String> { crate::keys::command_names() }

    /// Selects an open buffer by name.
    pub fn switch_to_buffer(&mut self, name: &str) -> bool {
        self.hide_hover(true);
        let mut state = self.state.borrow_mut();
        let point = state.buffers.current().point_char_index();
        state.windows.save_selected_point(point);
        if !state.buffers.switch_to(name) { return false; }
        let name = state.buffers.current().name().to_owned();
        let point = state.buffers.current().point_char_index();
        state.windows.set_selected_buffer(name, point);
        drop(state);
        self.refresh_current_direnv();
        true
    }

    /// Selects the editor-owned Ruby scratch buffer, recreating its welcome text if killed.
    fn switch_to_scratch(&mut self) {
        let mut state = self.state.borrow_mut();
        let point = state.buffers.current().point_char_index();
        state.windows.save_selected_point(point);
        state.buffers.switch_to_scratch();
        let name = state.buffers.current().name().to_owned();
        let point = state.buffers.current().point_char_index();
        state.windows.set_selected_buffer(name, point);
    }

    /// Evaluates selected Ruby in the editor's live mruby VM and reports its inspected result.
    fn evaluate_scratch(&mut self, evaluation: Evaluation, print: bool) {
        let source = {
            let state = self.state.borrow();
            scratch::source(state.buffers.current(), evaluation)
        };
        let Ok((end, source)) = source else {
            self.command_error(source.expect_err("source is an error"));
            return;
        };
        match self.ruby.eval(&source, "*scratch*") {
            Ok(value) => {
                if print {
                    let mut state = self.state.borrow_mut();
                    let buffer = state.buffers.current_mut();
                    let _ = buffer.set_point(end);
                    if end > 0 && buffer.char_at(end - 1) != Some('\n') { buffer.insert_str("\n"); }
                    buffer.insert_str(&format!("# => {value}"));
                }
                self.state.borrow_mut().echo_message = value;
            }
            Err(error) => self.command_error(error),
        }
    }

    /// Opens `path`, or selects its existing buffer when it is already open.
    pub fn find_file(&mut self, path: impl AsRef<Path>) -> io::Result<()> {
        find_file_in_state(&mut self.state.borrow_mut(), path.as_ref())?;
        self.refresh_current_direnv();
        self.run_ruby_hooks("find_file");
        let mode = self.state.borrow().buffers.current().mode_name().replace('-', "_");
        self.run_ruby_hooks(&mode);
        self.start_lsp_requests();
        Ok(())
    }

    /// Kills the selected buffer and selects the next most-recent buffer.
    /// Embedders use this to close the final file buffer and stop its idle polling.
    pub fn kill_current_buffer(&mut self) -> bool {
        let killed_id = {
            let mut state = self.state.borrow_mut();
            record_current_place(&mut state);
            let killed_name = state.buffers.current().name().to_owned();
            let killed_id = state.buffers.current().id();
            if !state.buffers.kill_current() { return false; }
            state.dired_listings.remove(&killed_name);
            let name = state.buffers.current().name().to_owned();
            let point = state.buffers.current().point_char_index();
            state.windows.set_selected_buffer(name, point);
            killed_id
        };
        if let Some(session) = self.lsp_buffers.remove(&killed_id) {
            if self.lsp.initialized(&session.key) { let _ = self.lsp.notify(&session.key, "textDocument/didClose", serde_json::json!({"textDocument":{"uri":session.uri}})); }
            if !self.lsp_buffers.values().any(|buffer| buffer.key == session.key) { self.lsp.shutdown(&session.key); self.lsp.exit(&session.key); }
        }
        if self.lsp_buffers.is_empty() { self.quit_lsp(); }
        // Proc locals are VM-owned, so release their entry as the Buffer dies.
        if let Err(error) = self.ruby.eval(&format!("Editor.__forget_buffer({killed_id})"), "<omashu-emacs buffer cleanup>") {
            self.state.borrow_mut().echo_message = error;
        }
        true
    }

    /// Binds `keys` globally, replacing an Emacs default wheel binding when requested.
    pub fn bind_global(&mut self, keys: &str, command: impl Into<String>) -> Result<(), String> {
        let sequence = KeySequence::from_str(keys)?;
        let mut state = self.state.borrow_mut();
        state.keymap.bind(sequence, command);
        state.dispatcher = Dispatcher::new(state.keymap.clone());
        Ok(())
    }

    /// Binds `keys` to `command` in the keymap for `mode`. The mode-local map
    /// is searched before the global map only while a buffer using that mode is current.
    pub fn bind_in_mode(&mut self, mode: impl Into<String>, keys: &str, command: impl Into<String>) -> Result<(), String> {
        let sequence = KeySequence::from_str(keys)?;
        self.state.borrow_mut().mode_keymaps.entry(mode.into()).or_default().bind(sequence, command);
        Ok(())
    }

    /// Remaps an inherited command in a major-mode keymap, matching Emacs's
    /// `[remap COMMAND]` entries without rebinding each inherited key.
    pub fn remap_in_mode(&mut self, mode: impl Into<String>, command: impl Into<String>, replacement: impl Into<String>) {
        self.state.borrow_mut().mode_keymaps.entry(mode.into()).or_default().remap(command, replacement);
    }

    /// Selects whether subsequently opened Dired listings hide the configured omit pattern.
    /// The interactive toggle changes only the current listing.
    pub fn set_dired_omit(&mut self, omit: bool) { self.state.borrow_mut().dired_omit = omit; }

    /// Returns display-only Dired header suffixes. Free space precedes the hidden-count
    /// hint, matching Emacs's `dired-free-space = first` after the directory name.
    pub fn dired_header_hint(&self) -> Option<String> {
        let state = self.state.borrow();
        state.dired_listings.get(state.buffers.current().name()).and_then(|listing| {
            let mut hint = listing.free_space_hint().unwrap_or_default();
            let hidden = listing.hidden_count();
            if hidden > 0 { hint.push_str(&format!(" ({hidden} hidden — . to show)")); }
            (!hint.is_empty()).then_some(hint)
        })
    }

    /// Snapshots fake cursor point/mark pairs for the selected buffer in buffer order.
    /// Rendering S4 consumes the same buffer-local state later.
    pub fn multiple_cursor_positions(&self) -> Vec<(usize, Option<usize>, bool)> {
        let state = self.state.borrow();
        let buffer = state.buffers.current();
        state.multiple_cursors.get(buffer.name()).map(|cursors| {
            let mut positions = cursors.iter().filter_map(|cursor| {
                buffer.marker_position(cursor.point_marker).map(|point| (point, cursor.mark_marker.and_then(|mark| buffer.marker_position(mark)), cursor.active))
            }).collect::<Vec<_>>();
            positions.sort_by_key(|(point, _, _)| *point);
            positions
        }).unwrap_or_default()
    }

    /// Number of live fake-cursor markers in the current buffer.
    pub fn live_marker_count(&self) -> usize { self.state.borrow().buffers.current().live_marker_count() }

    fn current_multiple_cursor_count(&self) -> usize {
        let state = self.state.borrow();
        state.multiple_cursors.get(state.buffers.current().name()).map_or(0, Vec::len)
    }

    /// Returns the type and value of the innermost rendered Magit section at point.
    pub fn magit_section_at_point(&self) -> Option<(String, String)> {
        let state = self.state.borrow();
        let point = state.buffers.current().point_char_index();
        if let Some(session) = state.magit_status.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name)
            && let Some(document) = session.document.as_ref()
        {
            return document.section_at(point).map(|section| (section.section_type.clone(), section.value.clone())).or_else(|| {
                if point == 0 {
                    state.buffers.current().contents().lines().next().and_then(|line| line.strip_prefix("Head:     "))
                        .map(|line| ("branch".into(), line.split_whitespace().next().unwrap_or("HEAD").into()))
                } else { Some(("status".into(), "nil".into())) }
            });
        }
        if let Some(session) = state.magit_log.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name)
            && let Some(document) = session.document.as_ref()
        {
            return document.section_at(point).map(|section| (section.section_type.clone(), section.value.clone()))
                .or(Some(("logbuf".into(), "nil".into())));
        }
        if let Some(session) = state.magit_revision.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name)
            && let Some(document) = session.document.as_ref()
        {
            return document.section_at(point).map(|section| (section.section_type.clone(), section.value.clone()));
        }
        state.magit_diff.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name)
            .and_then(|session| session.document.as_ref())
            .and_then(|document| document.section_at(point).map(|section| (section.section_type.clone(), section.value.clone()))
                .or(Some(("diffbuf".into(), "nil".into()))))
    }

    /// Correlation id for the current asynchronous Magit status gather.
    pub fn magit_status_request_id(&self) -> Option<u64> { self.state.borrow().magit_status.as_ref().map(|session| session.request_id) }

    /// Exact face spans assigned by the active Magit buffer's presentation layer.
    /// Exact face spans assigned to the selected recorded RSpec compilation buffer.
    pub fn rspec_buffer_faces(&self) -> Vec<(usize, usize, String)> {
        let state = self.state.borrow(); let buffer = state.buffers.current();
        if buffer.mode_name() == "rspec-compilation-mode" { rspec_faces(&buffer.contents()) } else { Vec::new() }
    }

    pub fn magit_buffer_faces(&self) -> Vec<(usize, usize, String)> {
        let state = self.state.borrow();
        let buffer = state.buffers.current();
        let contents = buffer.contents();
        magit_faces_for(&state, buffer.name(), &contents)
    }

    /// Delivers one correlated status result through the same public editor handoff used by
    /// asynchronous Git completions. Embedders can use this to marshal process results.
    pub fn deliver_magit_status_result(&mut self, request_id: u64, key: &str, output: String) {
        self.finish_magit_status_result(request_id, key, output);
    }

    /// Moves point to a rendered Magit section, for fixture replay and embedding hosts.
    pub fn goto_magit_section(&mut self, section_type: &str, value: &str) -> Option<()> {
        let mut state = self.state.borrow_mut();
        let point = state.magit_status.as_ref()?.document.as_ref()?.goto(section_type, value)?;
        state.buffers.current_mut().set_point(point).ok()?;
        state.windows.save_selected_point(point);
        Some(())
    }

    /// Returns the current echo-area message.
    pub fn echo_message(&self) -> String {
        self.state.borrow().echo_message.clone()
    }

    /// Current yasnippet field number, exposed for deterministic replay.
    pub fn snippet_active_field(&self) -> Option<usize> { let state = self.state.borrow(); state.snippet_session.as_ref().and_then(|session| session.active.get(session.index).copied()) }
    pub fn snippet_active(&self) -> bool { self.state.borrow().snippet_session.is_some() }

    fn snippet_candidates(&self) -> Vec<crate::snippets::Snippet> { let state=self.state.borrow(); crate::snippets::load(&crate::snippets::directories(state.snippets_config_dir.as_deref(), state.snippets_fallback_dir.as_deref()), state.buffers.current().mode_name()) }
    fn snippet_eval(&self, expression:&str, yas_text:&str) -> Result<String,String> {
        let state=self.state.borrow(); let buffer=state.buffers.current();
        let context=crate::elisp_subset::Context { file_name:buffer.file_path().and_then(|path|path.to_str()), buffer_name:buffer.name(), yas_text };
        match crate::elisp_subset::evaluate_value(expression,&context) { Ok(crate::elisp_subset::Value::Text(text))=>Ok(text), Ok(crate::elisp_subset::Value::Choice(choices))=>Ok(choices.into_iter().next().unwrap_or_default()), Err(error)=>Ok(error.to_string()) }
    }
    fn snippet_choice(&self, template: &crate::snippets::Template, selected: &[(String, String)]) -> Option<(String, Vec<String>)> {
        crate::snippets::expressions(template).into_iter().find_map(|expression| {
            if selected.iter().any(|(chosen, _)| chosen == expression) { return None; }
            let state = self.state.borrow(); let buffer = state.buffers.current();
            let context = crate::elisp_subset::Context { file_name: buffer.file_path().and_then(|path| path.to_str()), buffer_name: buffer.name(), yas_text: "" };
            match crate::elisp_subset::evaluate_value(expression, &context) {
                Ok(crate::elisp_subset::Value::Choice(choices)) => Some((expression.to_owned(), choices)),
                Ok(crate::elisp_subset::Value::Text(_)) | Err(_) => None,
            }
        })
    }
    fn expand_snippet_key(&mut self) { let point=self.buffer().point_char_index(); let before=self.buffer().substring(0,point).unwrap_or_default(); let key=before.rsplit(|c:char|c.is_whitespace()).next().unwrap_or_default(); if let Some(snippet)=self.snippet_candidates().into_iter().find(|snippet|snippet.key==key) { self.expand_snippet(snippet,point.saturating_sub(key.chars().count())); } }
    fn set_snippet_field(&mut self, session:&crate::snippets::Session, number:usize, point_at_end:bool) { let Some(field)=session.fields.iter().find(|field|field.number==number) else{return}; let mut state=self.state.borrow_mut(); let buffer=state.buffers.current_mut(); if point_at_end { let _=buffer.set_mark_at(session.start+field.end); let _=buffer.set_point(session.start+field.start); } else { let _=buffer.set_mark_at(session.start+field.start); let _=buffer.set_point(session.start+field.start); } }
    fn expand_snippet(&mut self, snippet:crate::snippets::Snippet,start:usize) { self.expand_snippet_with_choices(snippet, start, Vec::new()); }
    fn expand_snippet_with_choices(&mut self, snippet: crate::snippets::Snippet, start: usize, selected: Vec<(String, String)>) {
        let template = crate::snippets::parse(&snippet.body);
        if let Some((expression, choices)) = self.snippet_choice(&template, &selected) {
            let default = choices.first().cloned().unwrap_or_default();
            self.start_minibuffer("Choose: ".into(), MinibufferKind::Completion(crate::completion::Completion::new(choices)), MinibufferCallback::RustWithHistory(Box::new(move |editor, answer| {
                let mut selected = selected;
                selected.push((expression, answer.unwrap_or(default)));
                editor.expand_snippet_with_choices(snippet, start, selected);
            })));
            return;
        }
        let result=crate::snippets::instantiate_expansion(&template,|expression,yas_text| selected.iter().find(|(chosen, _)| chosen == expression).map_or_else(||self.snippet_eval(expression,yas_text), |(_, value)|Ok(value.clone()))); let Ok((expansion,snippet_state))=result else{return}; let crate::snippets::Expansion { text,fields,exit_offset,.. }=expansion;
        let mut active=fields.iter().map(|field|field.number).filter(|number|*number>0).collect::<Vec<_>>(); active.sort_unstable(); active.dedup();
        let session=crate::snippets::Session { start,end:start+text.chars().count(),state:snippet_state,fields,active,index:0,final_offset:exit_offset.unwrap_or_else(||text.chars().count()) };
        { let mut state=self.state.borrow_mut(); let end=state.buffers.current().point_char_index(); let buffer=state.buffers.current_mut(); let _=buffer.delete_range(start,end); buffer.insert_str(&text); state.snippet_session=(!session.active.is_empty()).then_some(session.clone()); }
        if let Some(number)=session.active.first(){self.set_snippet_field(&session,*number,true)}else{let _=self.state.borrow_mut().buffers.current_mut().set_point(session.end);}
    }
    fn refresh_snippet_after_edit(&mut self) {
        let Some(mut session)=self.state.borrow().snippet_session.clone() else{return}; let Some(number)=session.active.get(session.index).copied() else{return};
        let Some(field)=session.fields.iter().find(|field|field.number==number).cloned() else{return}; let point=self.buffer().point_char_index(); let contents=self.buffer().contents(); let absolute_start=session.start+field.start; let absolute_end=session.start+field.end;
        if point<absolute_start || point>absolute_end.saturating_add(1){self.state.borrow_mut().snippet_session=None;return}
        let field_end=if absolute_end>contents.chars().count(){point}else{point.max(absolute_end)}; let value=contents.chars().skip(absolute_start).take(field_end-absolute_start).collect::<String>(); let relative=point.saturating_sub(absolute_start).min(value.chars().count());
        let Ok(expansion)=crate::snippets::recompute(&mut session.state,number,value,|expression,yas_text|self.snippet_eval(expression,yas_text)) else{return}; session.fields=expansion.fields; session.end=session.start+expansion.text.chars().count(); session.final_offset=expansion.exit_offset.unwrap_or_else(||expansion.text.chars().count());
        { let mut state=self.state.borrow_mut(); let buffer=state.buffers.current_mut(); let _=buffer.delete_range(session.start,session.end.min(buffer.size())); buffer.insert_str(&expansion.text); if let Some(field)=session.fields.iter().find(|field|field.number==number){let _=buffer.set_point(session.start+field.start+relative);} buffer.deactivate_mark(); } self.state.borrow_mut().snippet_session=Some(session);
    }
    fn next_snippet_field(&mut self)->bool { let Some(mut session)=self.state.borrow_mut().snippet_session.take() else{return false}; session.index+=1; if session.index>=session.active.len(){let _=self.state.borrow_mut().buffers.current_mut().set_point(session.start+session.final_offset);return true} let number=session.active[session.index]; self.set_snippet_field(&session,number,true); self.state.borrow_mut().snippet_session=Some(session);true }

    fn insert_snippet_prompt(&mut self) {
        let snippets=self.snippet_candidates(); let names=snippets.iter().map(|snippet| snippet.name.clone()).collect();
        self.start_minibuffer("Choose a snippet: ".into(), MinibufferKind::Completion(crate::completion::Completion::new(names)), MinibufferCallback::RustWithHistory(Box::new(move |editor, answer| { if let Some(answer)=answer && let Some(snippet)=snippets.iter().find(|snippet| snippet.name==answer).cloned() { let point=editor.buffer().point_char_index(); editor.expand_snippet(snippet, point); } })));
    }

    /// Runs a command by its M-x name, returning its command error when it fails.
    ///
    /// This follows the same dispatch path as a selected `execute-extended-command`
    /// candidate, without opening a minibuffer.
    pub fn run_command_by_name(&mut self, name: &str) -> Result<(), String> {
        {
            let mut state = self.state.borrow_mut();
            state.echo_message.clear();
            state.last_command_error = None;
        }
        self.dispatch_command(name);
        self.state.borrow_mut().last_command_was_self_insert = false;
        self.state.borrow().last_command_error.clone().map_or(Ok(()), Err)
    }

    /// Returns the error produced by the most recently dispatched command, if any.
    pub fn last_command_error(&self) -> Option<String> {
        self.state.borrow().last_command_error.clone()
    }

    /// Returns a rendering snapshot of the active minibuffer, if any.
    pub fn minibuffer(&self) -> Option<MinibufferView> {
        self.state.borrow().minibuffer.as_ref().map(|(minibuffer, _)| minibuffer.view())
    }

    /// Marginalia face spans for a raw completion candidate in the active minibuffer.
    pub fn minibuffer_candidate_face_spans(&self, candidate: &str) -> Vec<crate::marginalia::FaceSpan> {
        self.state.borrow().minibuffer.as_ref().map(|(minibuffer, _)| minibuffer.candidate_face_spans(candidate)).unwrap_or_default()
    }

    /// Display-only marginalia spans for the visible candidates, used by the desktop renderer.
    pub fn minibuffer_render_spans(&self) -> Vec<(usize, Vec<crate::marginalia::FaceSpan>)> {
        let state = self.state.borrow();
        let Some((minibuffer, _)) = state.minibuffer.as_ref() else { return Vec::new(); };
        minibuffer.view().candidates.into_iter().filter_map(|line| {
            let candidate = minibuffer.completion()?.matches().into_iter().find(|candidate| line.text.starts_with(candidate))?;
            minibuffer.candidate_annotation_column(&candidate).map(|column| (column, minibuffer.candidate_face_spans(&candidate)))
        }).collect()
    }

    /// Opens a Dired listing for an embedding host or deterministic fixture setup.
    pub fn open_dired_directory(&mut self, directory: PathBuf) { self.open_dired(normalize_directory(&directory)); }

    /// Opens a Vertico-style file prompt rooted at `directory` for an embedding host or fixture.
    pub fn prompt_find_file(&mut self, directory: PathBuf) { self.start_find_file_with_callback(directory, false, false); }

    /// Starts an asynchronous minibuffer request. Its callback runs after the
    /// minibuffer has closed, with `None` when the user types C-g.
    pub fn read<F>(&mut self, prompt: impl Into<String>, kind: MinibufferKind, on_done: F)
    where F: FnOnce(&mut Editor, Option<String>) + 'static {
        self.start_minibuffer(prompt.into(), kind, MinibufferCallback::RustWithHistory(Box::new(on_done)));
    }

    /// C-x C-c: quit at once when no file buffer is modified; otherwise ask once
    /// whether to save them all (y saves and quits, n quits, C-g cancels).
    fn save_buffers_kill_terminal(&mut self) {
        if !self.state.borrow().buffers.has_modified_file_buffer() {
            let mut state = self.state.borrow_mut();
            record_all_places(&mut state);
            state.should_quit = true;
            return;
        }
        self.read(QUIT_SAVE_QUESTION, MinibufferKind::YesOrNo, |editor, answer| {
            if answer.as_deref() != Some("y") {
                if answer.is_some() { editor.state.borrow_mut().should_quit = true; }
                return;
            }
            let sudo_targets = {
                let mut state = editor.state.borrow_mut();
                match state.buffers.save_modified_file_buffers() {
                    Ok(()) => state.buffers.modified_sudo_targets(),
                    Err(error) => { state.echo_message = error; return; }
                }
            };
            editor.save_sudo_buffers_then_quit(sudo_targets);
        });
    }

    /// Forces an mruby collection; exposed for embedding and GC-safety tests.
    pub fn full_gc(&mut self) { self.ruby.full_gc(); }

    /// Executes a named command at an undo boundary. Undo and redo themselves
    /// move through history and must not become new history nodes.
    fn dispatch_command(&mut self, name: &str) {
        let point_before = self.state.borrow().buffers.current().point_char_index();
        let (advised, native_redispatch) = { let state = self.state.borrow(); (state.advised_commands.contains(name), state.ruby_command_dispatch) };
        if (!advised || native_redispatch) && name == "server-edit" { self.server_edit(); self.finish_dispatched_command(name, point_before); return; }
        if (!advised || native_redispatch) && name == "hover-help-at-point" { self.hide_hover(false); self.request_hover(); self.finish_dispatched_command(name, point_before); return; }
        if (!advised || native_redispatch) && name == "yas-expand" { self.expand_snippet_key(); self.finish_dispatched_command(name, point_before); return; }
        if (!advised || native_redispatch) && name == "yas-insert-snippet" { self.insert_snippet_prompt(); self.finish_dispatched_command(name, point_before); return; }
        if (!advised || native_redispatch) && name == "yas-recompile-all" { self.state.borrow_mut().echo_message = "Snippets reloaded".into(); self.finish_dispatched_command(name, point_before); return; }
        if (!advised || native_redispatch) && name == "seeing-is-believing-run" { self.start_sib(); self.finish_dispatched_command(name, point_before); return; }
        if (!advised || native_redispatch) && name == "seeing-is-believing-mark" { self.mark_sib_line(); self.finish_dispatched_command(name, point_before); return; }
        if (!advised || native_redispatch) && matches!(name, "indent-for-tab-command") && self.next_snippet_field() { self.finish_dispatched_command(name, point_before); return; }
        if !matches!(name, "expand-region" | "contract-region") { self.state.borrow_mut().expand_region_history.clear(); }
        let mirror = self.current_multiple_cursor_count() > 0 && !multiple_cursor_run_once(name) && (!advised || self.state.borrow().ruby_command_dispatch);
        if matches!(name, "undo-tree-undo" | "undo-tree-redo" | "undo-tree-visualize" | "undo-tree-visualize-parent" | "undo-tree-visualize-child" | "undo-tree-visualize-branch-left" | "undo-tree-visualize-branch-right" | "undo-tree-visualize-quit" | "undo-tree-visualize-abort") {
            self.run_command(name);
        } else {
            self.record_edit(false, |editor| {
                editor.run_command(name);
                if mirror { editor.run_command_for_fake_cursors(name); }
            });
        }
        self.finish_dispatched_command(name, point_before);
    }

    fn finish_dispatched_command(&mut self, name: &str, point_before: usize) {
        self.normalize_current_point_after_command(point_before);
        let mut state = self.state.borrow_mut();
        if name != "execute-extended-command" && name != "universal-argument" {
            state.prefix_argument = None;
            state.prefix_argument_has_digits = false;
        }
        let point = state.buffers.current().point_char_index();
        state.windows.save_selected_point(point);
        drop(state);
        self.keep_selected_point_visible();
        self.schedule_primary_selection();
    }

    fn handle_prefix_argument(&mut self, key: &Key) -> bool {
        let Key { modifiers, base: KeyBase::Char(digit) } = key else { return false; };
        if *modifiers != Modifiers::default() || !digit.is_ascii_digit() { return false; }
        let mut state = self.state.borrow_mut();
        let Some(argument) = state.prefix_argument else { return false; };
        let digit = digit.to_digit(10).expect("ASCII digit") as usize;
        state.prefix_argument = Some(if state.prefix_argument_has_digits { argument * 10 + digit } else { digit });
        state.prefix_argument_has_digits = true;
        true
    }

    /// Normalizes source-only locations exactly once after a public command.
    fn normalize_current_point_after_command(&mut self, before: usize) {
        self.state.borrow_mut().buffers.current_mut().normalize_point_after_command(before);
    }

    /// Runs one command as an undo boundary: every buffer collects the edits the
    /// command makes (recorded where text changes, so cost follows the edit size,
    /// not the buffer size), and each buffer's edits become one undo group.
    fn record_edit(&mut self, amalgamate: bool, action: impl FnOnce(&mut Self)) {
        self.state.borrow_mut().buffers.begin_undo_groups();
        action(self);
        let rejected = self.state.borrow_mut().buffers.finish_undo_groups(amalgamate);
        if let Some(name) = rejected {
            self.state.borrow_mut().echo_message = format!("Buffer is read-only: #<buffer {name}>");
        }
    }

    fn start_sudo_save(&mut self) {
        let target = self.state.borrow().buffers.current().sudo_target().map(Path::to_path_buf);
        let Some(target) = target else { return; };
        self.start_minibuffer("Password: ".into(), MinibufferKind::Password, MinibufferCallback::Rust(Box::new(move |editor, password| {
            let Some(password) = password else { return; };
            if let Err(error) = editor.save_sudo_buffer(&target, &password) { editor.command_error(error); }
        })));
    }

    fn save_sudo_buffer(&mut self, target: &Path, password: &str) -> Result<(), String> {
        let (command, contents) = {
            let state = self.state.borrow();
            (state.sudo_command.clone(), state.buffers.sudo_contents(target).ok_or_else(|| "sudo buffer is no longer open".to_owned())?)
        };
        sudo_run(&command, password, &["tee".into(), target.display().to_string()], contents.as_bytes())?;
        self.state.borrow_mut().buffers.mark_sudo_saved(target);
        self.state.borrow_mut().echo_message = format!("Wrote {}", target.display());
        Ok(())
    }

    fn save_sudo_buffers_then_quit(&mut self, mut targets: Vec<PathBuf>) {
        let Some(target) = targets.pop() else {
            let mut state = self.state.borrow_mut();
            record_all_places(&mut state);
            state.should_quit = true;
            return;
        };
        self.start_minibuffer("Password: ".into(), MinibufferKind::Password, MinibufferCallback::Rust(Box::new(move |editor, password| {
            let Some(password) = password else { return; };
            if let Err(error) = editor.save_sudo_buffer(&target, &password) { editor.command_error(error); return; }
            editor.save_sudo_buffers_then_quit(targets);
        })));
    }

    fn start_minibuffer(&mut self, prompt: String, kind: MinibufferKind, callback: MinibufferCallback) {
        let mut state = self.state.borrow_mut();
        if state.minibuffer.is_some() {
            state.echo_message = "Command attempted to use minibuffer while in minibuffer".into();
            return;
        }
        let mut kind = kind;
        if let MinibufferKind::Completion(completion) = &mut kind {
            let history = match &callback {
                MinibufferCallback::Command => Some(state.extended_command_history.clone()),
                MinibufferCallback::RustWithHistory(_) | MinibufferCallback::Ruby if !completion.is_file_style() => Some(state.minibuffer_history.clone()),
                _ => None,
            };
            if let Some(history) = history { completion.set_display_sort(crate::completion::DisplaySort::HistoryLengthAlpha(history)); }
            if let Some(format) = &state.counter_format { completion.set_counter_format(format.clone()); }
        }
        state.minibuffer = Some((Minibuffer::new(prompt, kind), callback));
    }

    fn handle_minibuffer_key(&mut self, key: Key) {
        let before = self.state.borrow().buffers.current().point_char_index();
        self.handle_minibuffer_key_impl(key);
        self.normalize_current_point_after_command(before);
    }

    fn handle_minibuffer_key_impl(&mut self, key: Key) {
        let parent_directory = {
            let state = self.state.borrow();
            match state.minibuffer.as_ref() {
                Some((minibuffer, MinibufferCallback::FindFile { directory }))
                    if minibuffer.is_empty() && key == Key::from_str("DEL").expect("static key is valid") =>
                    directory.parent().map(Path::to_path_buf),
                _ => None,
            }
        };
        if let Some(directory) = parent_directory {
            self.state.borrow_mut().minibuffer.take();
            self.start_find_file(directory);
            return;
        }
        let is_tab = key == Key::from_str("TAB").expect("static key is valid");
        let result = {
            let mut state = self.state.borrow_mut();
            let (minibuffer, callback) = state.minibuffer.as_mut().expect("active minibuffer checked");
            let result = minibuffer.handle_key(key);
            // A typed path ending in `/` is a directory name, not the selected
            // completion row (which may be an entry inside that directory).
            if matches!(result, InputResult::Finish(_))
                && matches!(&*callback, MinibufferCallback::FindFile { .. } | MinibufferCallback::FindFileOtherWindow { .. })
                && !minibuffer.input().is_empty()
                && minibuffer.input().ends_with('/')
            {
                InputResult::Finish(Some(minibuffer.input().to_owned()))
            } else {
                // ivy-partial-or-done in find-file: TAB that completes to a single directory
                // enters it (recorded "find-file enter directory TAB"). Plain completion only
                // completes the text.
                match (&result, &*callback, minibuffer.completion()) {
                    (InputResult::Continue { .. }, MinibufferCallback::FindFile { .. }, Some(completion))
                        if is_tab
                            && completion.input().ends_with('/')
                            && completion.matches() == [completion.input().to_owned()] =>
                    {
                        InputResult::Finish(Some(completion.input().to_owned()))
                    }
                    _ => result,
                }
            }
        };
        match result {
            InputResult::Continue { selection_changed, input_changed } => {
                if input_changed {
                    self.refresh_file_prompt_candidates();
                    self.refresh_ripgrep_input();
                    self.refresh_dired_narrow_input();
                }
                let preview = selection_changed.as_ref().and_then(|_| {
                    let state = self.state.borrow();
                    let (minibuffer, callback) = state.minibuffer.as_ref()?;
                    let MinibufferCallback::ConsultLine { line_starts, .. } = callback else { return None; };
                    minibuffer.selected_index().and_then(|index| line_starts.get(index).copied())
                });
                if let Some(point) = preview { let _ = self.state.borrow_mut().buffers.current_mut().set_point(point); }
                let yank_preview = if selection_changed.is_some() && matches!(self.state.borrow().minibuffer.as_ref().map(|(_, callback)| callback), Some(MinibufferCallback::YankPop)) {
                    self.state.borrow().minibuffer.as_ref().and_then(|(minibuffer, _)| minibuffer.selected_completion())
                } else { None };
                if let Some(text) = yank_preview { self.preview_yank_pop(&text); }
                let consult_find = if input_changed { self.state.borrow().minibuffer.as_ref().and_then(|(minibuffer, callback)| match callback { MinibufferCallback::ConsultFind { root, candidates } => Some((root.clone(), candidates.clone(), minibuffer.input().trim_start_matches('#').to_owned())), _ => None }) } else { None };
                if let Some((root, candidates, filter)) = consult_find { self.refresh_consult_find(root, candidates, &filter); }
                let consult_preview = (input_changed || selection_changed.is_some()).then(|| self.state.borrow().minibuffer.as_ref().and_then(|(minibuffer, callback)| match callback {
                    MinibufferCallback::ConsultBuffer { sources, .. } => minibuffer.selected_completion().and_then(|selected| sources.iter().find(|source| source.label() == selected).cloned()),
                    _ => None,
                })).flatten();
                if let Some(ConsultBufferSource::Buffer(name)) = consult_preview { let _ = self.switch_to_buffer(&name); }
                let imenu_preview = (input_changed || selection_changed.is_some()).then(|| self.state.borrow().minibuffer.as_ref().and_then(|(minibuffer, callback)| match callback {
                    MinibufferCallback::ConsultImenu { entries, positions, .. } => minibuffer.selected_completion().and_then(|selected| entries.iter().position(|entry| entry == &selected)).and_then(|index| positions.get(index)).copied(),
                    _ => None,
                })).flatten();
                if let Some(point) = imenu_preview { let _ = self.state.borrow_mut().buffers.current_mut().set_point(point); }
                let ripgrep_preview = selection_changed.is_some() && matches!(self.state.borrow().minibuffer.as_ref().map(|(_, callback)| callback), Some(MinibufferCallback::Ripgrep { .. }));
                if ripgrep_preview { self.preview_ripgrep_current_file(); }
            }
            InputResult::Message(message) => self.state.borrow_mut().echo_message = message,
            InputResult::Finish(answer) => {
                let (callback, typed_file_directory, file_completion) = {
                    let (minibuffer, callback) = self.state.borrow_mut().minibuffer.take().expect("active minibuffer checked");
                    (callback, !minibuffer.input().is_empty() && minibuffer.input().ends_with('/'), minibuffer.is_file_completion())
                };
                if let Some(answer) = answer.as_ref() {
                    let mut state = self.state.borrow_mut();
                    if file_completion {
                        let directory = match &callback {
                            MinibufferCallback::FindFile { directory } | MinibufferCallback::FindFileOtherWindow { directory } => directory.clone(),
                            _ => state.dired_listings.get(state.buffers.current().name()).map(|listing| listing.directory.clone())
                                .or_else(|| state.buffers.current().file_path().and_then(Path::parent).map(Path::to_path_buf))
                                .unwrap_or_else(|| PathBuf::from("/")),
                        };
                        record_history(&mut state.file_name_history, dired_destination(&directory, answer));
                    } else if matches!(callback, MinibufferCallback::Command) {
                        record_history(&mut state.extended_command_history, answer.clone());
                    } else if matches!(callback, MinibufferCallback::RustWithHistory(_) | MinibufferCallback::Ruby) {
                        record_history(&mut state.minibuffer_history, answer.clone());
                    }
                }
                if answer.is_none() { self.state.borrow_mut().echo_message = "Quit".into(); }
                match callback {
                    MinibufferCallback::Ripgrep { directory, original, original_point, .. } => {
                        let pattern = self.state.borrow().ripgrep.as_ref().and_then(|search| crate::ripgrep::split_input(&search.input)).map(|(pattern, _, _)| pattern).unwrap_or_default();
                        self.cancel_ripgrep();
                        if let Some(answer) = answer { self.finish_ripgrep(directory, &answer, &pattern); }
                        else if self.switch_to_buffer(&original) { let _ = self.state.borrow_mut().buffers.current_mut().set_point(original_point); }
                    }
                    MinibufferCallback::Rust(callback) | MinibufferCallback::RustWithHistory(callback) => callback(self, answer),
                    MinibufferCallback::Ruby => self.resume_ruby(answer.as_deref()),
                    MinibufferCallback::Command => {
                        if let Some(name) = answer { self.dispatch_command(&name); }
                    }
                    MinibufferCallback::FindFile { directory } => {
                        if let Some(answer) = answer { self.finish_find_file(directory, &answer, !typed_file_directory && answer == "../"); }
                    }
                    MinibufferCallback::FindFileOtherWindow { directory } => {
                        if let Some(answer) = answer { let _ = self.split_window(Axis::Vertical); self.other_window(); self.finish_find_file(directory, &answer, !typed_file_directory && answer == "../"); }
                    }
                    MinibufferCallback::ConsultBuffer { original, windows, sources } => {
                        if let Some(answer) = answer {
                            if let Some(source) = sources.iter().find(|source| source.label() == answer) {
                                self.activate_consult_buffer_source(source);
                            } else {
                                self.select_or_create_buffer(&answer);
                            }
                        } else {
                            let mut state = self.state.borrow_mut();
                            state.windows = windows;
                            let name = state.windows.selected_buffer().to_owned();
                            let point = state.windows.selected_point();
                            let _ = state.buffers.switch_to(&name);
                            let _ = state.buffers.current_mut().set_point(point);
                            // `original` is retained as the command's source buffer; restoring
                            // the saved layout must select it for the ordinary one-window case.
                            debug_assert_eq!(name, original);
                        }
                    }
                    MinibufferCallback::ConsultFind { root, .. } => {
                        if let Some(answer) = answer { self.finish_find_file(root, &answer, true); }
                    }
                    MinibufferCallback::ConsultImenu { original_point, entries, positions } => {
                        if answer.is_none() { let _ = self.state.borrow_mut().buffers.current_mut().set_point(original_point); }
                        else if let Some(point) = answer.as_ref().and_then(|answer| entries.iter().position(|entry| entry == answer)).and_then(|index| positions.get(index)).copied() { let _ = self.state.borrow_mut().buffers.current_mut().set_point(point); }
                    }
                    MinibufferCallback::SwitchBuffer | MinibufferCallback::SwitchBufferOtherWindow => {
                        if let Some(name) = answer {
                            if matches!(callback, MinibufferCallback::SwitchBufferOtherWindow) {
                                let _ = self.split_window(Axis::Vertical);
                                self.other_window();
                            }
                            let mut state = self.state.borrow_mut();
                            if !state.buffers.switch_to(&name) { state.buffers.get_or_create(&name); state.buffers.switch_to(&name); }
                            let point = state.buffers.current().point_char_index();
                            state.windows.set_selected_buffer(name, point);
                        }
                    }
                    MinibufferCallback::YankPop => {
                        if answer.is_none() { self.remove_yank_preview(); }
                        else if let Some(text) = answer {
                            let index = self.state.borrow().kill_ring.entries().iter().position(|entry| entry == &text).unwrap_or(0);
                            if self.state.borrow().yank_preview.is_none() { self.insert_yank(&text, index); }
                            else {
                                let mut state = self.state.borrow_mut();
                                if let Some(yank) = state.yank_preview.take() {
                                    state.buffers.current_mut().deactivate_mark();
                                    state.last_yank = Some(YankState { ring_index: index, ..yank });
                                }
                            }
                        }
                    }
                    MinibufferCallback::ProjectFindFile { root } => {
                        if let Some(answer) = answer { self.finish_find_file(root, &answer, true); }
                    }
                    MinibufferCallback::ConsultLine { original_point, line_starts: _ } => {
                        if answer.is_none() { let _ = self.state.borrow_mut().buffers.current_mut().set_point(original_point); }
                    }
                    MinibufferCallback::Dired { default_directory } => {
                        let directory = answer.filter(|answer| !answer.is_empty()).map(PathBuf::from).unwrap_or(default_directory);
                        self.open_dired(normalize_directory(&directory));
                    }
                    MinibufferCallback::DiredNarrow { buffer_name } => {
                        if answer.is_none() { self.set_dired_narrow_filter(&buffer_name, None); }
                    }
                }
                self.resume_ruby_command_after_minibuffer();
            }
        }
    }

    fn handle_ruby_key_read(&mut self, key: Key) -> bool {
        if self.state.borrow().ruby_key_read.is_none() {
            return false;
        }
        if key == Key::from_str("C-g").expect("static key is valid") {
            self.state.borrow_mut().ruby_key_read = None;
            self.state.borrow_mut().echo_message = "Quit".into();
            self.resume_ruby(None);
            return true;
        }

        let answer = {
            let mut state = self.state.borrow_mut();
            let mode_keymap = state.mode_keymaps.get(state.buffers.current().mode_name()).cloned();
            let global_keymap = state.keymap.clone();
            let mut read = state.ruby_key_read.take().expect("active Ruby key read checked");
            read.keys.push(key.clone());
            let mut keymaps = Vec::new();
            if let Some(mode_keymap) = &mode_keymap { keymaps.push(mode_keymap); }
            keymaps.push(&global_keymap);
            match read.dispatcher.feed_keymaps(&keymaps, key) {
                DispatchOutcome::Pending(_) => {
                    state.echo_message = format!("{}{}", read.prompt, KeySequence::new(read.keys.clone()).expect("key read has a key"));
                    state.ruby_key_read = Some(read);
                    None
                }
                DispatchOutcome::Run(_) | DispatchOutcome::SelfInsert(_) | DispatchOutcome::Undefined(_) =>
                    Some(KeySequence::new(read.keys).expect("key read has a key").to_string()),
            }
        };
        if let Some(answer) = answer { self.resume_ruby(Some(&answer)); }
        true
    }

    fn process_ruby_request(&mut self) {
        let request = self.state.borrow_mut().ruby_request.take();
        match request {
            Some(RubyRequest::RunCommand(name)) => {
                self.state.borrow_mut().ruby_command_dispatch = true;
                self.dispatch_command(&name);
                self.state.borrow_mut().ruby_command_dispatch = false;
                if self.state.borrow().minibuffer.is_some() {
                    self.state.borrow_mut().ruby_command_waiting_for_minibuffer = true;
                } else {
                    self.resume_ruby(None);
                }
            }
            Some(RubyRequest::KeySequence(prompt)) => {
                let keymap = self.state.borrow().keymap.clone();
                let mut state = self.state.borrow_mut();
                state.echo_message.clone_from(&prompt);
                state.ruby_key_read = Some(RubyKeyRead { prompt, keys: Vec::new(), dispatcher: Dispatcher::new(keymap) });
            }
            None => {}
        }
    }

    fn resume_ruby_command_after_minibuffer(&mut self) {
        let should_resume = {
            let mut state = self.state.borrow_mut();
            if state.ruby_command_waiting_for_minibuffer && state.minibuffer.is_none() {
                state.ruby_command_waiting_for_minibuffer = false;
                true
            } else {
                false
            }
        };
        if should_resume { self.resume_ruby(None); }
    }

    fn resume_ruby(&mut self, answer: Option<&str>) {
        let before = self.state.borrow().buffers.current().point_char_index();
        let mut result = Ok(());
        self.record_edit(false, |editor| result = editor.ruby.resume(answer));
        self.normalize_current_point_after_command(before);
        match result {
            Ok(()) => self.process_ruby_request(),
            Err(error) if error.starts_with("Editor::Quit") => {}
            Err(error) => self.command_error(error),
        }
    }

    fn run_command(&mut self, name: &str) {
        if !self.state.borrow().ruby_command_dispatch && self.state.borrow().advised_commands.contains(name) {
            match self.ruby.run_command(name) {
                Ok(()) => self.process_ruby_request(),
                Err(error) => self.command_error(error),
            }
            return;
        }
        if name == "universal-argument" {
            let mut state = self.state.borrow_mut();
            state.prefix_argument = Some(state.prefix_argument.unwrap_or(1) * 4);
            state.prefix_argument_has_digits = false;
            return;
        }
        if name == "envrc-reload" { self.reload_direnv(); return; }
        if name == "envrc-allow" { self.allow_direnv(); return; }
        if name == "exit-multiple-cursors" {
            let mut state = self.state.borrow_mut();
            let buffer_name = state.buffers.current().name().to_owned();
            if let Some(cursors) = state.multiple_cursors.remove(&buffer_name) {
                remove_cursor_markers(state.buffers.current_mut(), cursors);
            }
            return;
        }
        if name == "keyboard-quit" && self.current_multiple_cursor_count() > 0 {
            let name = self.state.borrow().buffers.current().name().to_owned();
            let mut state = self.state.borrow_mut();
            let active = state.buffers.current().region_active()
                || state.multiple_cursors.get(&name).is_some_and(|cursors| cursors.iter().any(|cursor| cursor.active));
            if active {
                state.buffers.current_mut().deactivate_mark();
                if let Some(cursors) = state.multiple_cursors.get_mut(&name) {
                    for cursor in cursors { cursor.active = false; }
                }
            } else if let Some(cursors) = state.multiple_cursors.remove(&name) {
                remove_cursor_markers(state.buffers.current_mut(), cursors);
            }
            return;
        }
        let cancelling_magit_selector = if name == "keyboard-quit" {
            self.state.borrow().magit_interactive_select.is_some()
        } else { false };
        if cancelling_magit_selector {
            self.cancel_magit_interactive_select();
            self.state.borrow_mut().echo_message = "Quit".into();
            return;
        }
        if matches!(name, "delete-backward-char" | "delete-forward-char" | "delete-char" | "newline") && self.wgrep_rejects_command(name) {
            self.state.borrow_mut().echo_message = "Text is read-only".into();
            return;
        }
        match name {
            "mc/mark-all-like-this" => { self.mark_all_like_this(); return; }
            "mc/mark-next-like-this" => { self.mark_more_like_this(true, false); return; }
            "mc/mark-previous-like-this" => { self.mark_more_like_this(false, false); return; }
            "mc/skip-to-next-like-this" => { self.mark_more_like_this(true, true); return; }
            "mc/edit-lines" => { self.edit_lines(); return; }
            "org-cycle" => {
                // yas-keymap is an overlay keymap in Emacs, so an active snippet field shadows org-mode-map's TAB.
                if self.snippet_active() { self.dispatch_command("indent-for-tab-command"); return; }
                let message = self.state.borrow_mut().buffers.current_mut().org_cycle();
                if let Some(message) = message { self.state.borrow_mut().echo_message = message.into(); return; }
                let (table, tempo_prefix) = { let state = self.state.borrow(); let buffer = state.buffers.current(); let line = buffer.line_text(buffer.point().0).unwrap_or_default(); (line.starts_with('|'), line == "<s") };
                // org-tempo is not loaded: its `<s TAB` expansion is absent.
                if tempo_prefix { return; }
                // Off headings, org-cycle falls back to the ordinary TAB command and its snippet/corfu chain.
                self.dispatch_command("indent-for-tab-command");
                if table { self.state.borrow_mut().echo_message = "EMPTY ENTRY".into(); }
                return;
            }
            "org-global-cycle" => {
                let mut state = self.state.borrow_mut();
                let phase = state.org_global_cycle;
                let message = state.buffers.current_mut().org_global_cycle(phase);
                state.org_global_cycle = (phase + 1) % 3;
                state.echo_message = message.into();
                return;
            }
            "expand-region" => {
                let mut state = self.state.borrow_mut();
                let (previous, expanded) = {
                    let buffer = state.buffers.current_mut();
                    let previous = (buffer.point_char_index(), buffer.active_mark_char_index());
                    (previous, crate::expand_region::expand(buffer))
                };
                if expanded { state.expand_region_history.push(previous); }
                return;
            }
            "contract-region" => {
                let previous = self.state.borrow_mut().expand_region_history.pop();
                if let Some((point, mark)) = previous {
                    let mut state = self.state.borrow_mut();
                    let buffer = state.buffers.current_mut();
                    let _ = buffer.set_point(point);
                    if let Some(mark) = mark { let _ = buffer.set_mark_at(mark); } else { buffer.deactivate_mark(); }
                }
                return;
            }
            "execute-extended-command" => { self.start_command_prompt(); return; }
            "embark-act" => { self.embark_act(); return; }
            "embark-dwim" => { self.embark_dwim(); return; }
            "embark-bindings" => { self.start_embark_bindings(); return; }
            "grep-goto-error" => { self.grep_goto_error(); return; }
            "grep-next-error" => { self.grep_move_error(true); return; }
            "grep-previous-error" => { self.grep_move_error(false); return; }
            "rspec-rerun" => { self.start_rspec(crate::rspec::Action::Rerun); return; }
            "rspec-toggle" => { self.rspec_toggle(); return; }
            "rspec-verify" => { self.start_rspec(crate::rspec::Action::Verify); return; }
            "rspec-verify-all" => { self.start_rspec(crate::rspec::Action::VerifyAll); return; }
            "rspec-verify-single" => { self.start_rspec(crate::rspec::Action::VerifySingle); return; }
            "rspec-last-failed" => { self.start_rspec(crate::rspec::Action::LastFailed); return; }
            "rspec-goto-error" => { self.rspec_move_error(false); return; }
            "rspec-next-error" => { self.rspec_move_error(true); return; }
            "rspec-previous-error" => { self.rspec_move_error(false); return; }
            "wgrep-change-to-wgrep-mode" => { self.wgrep_change_to_edit_mode(); return; }
            "wgrep-finish-edit" => { self.wgrep_finish_edit(); return; }
            "wgrep-abort-changes" => { self.wgrep_abort_changes(); return; }
            "wgrep-mark-deletion" => { self.wgrep_mark_deletion(); return; }
            "wgrep-insert-p" => { self.wgrep_insert('p'); return; }
            "wgrep-insert-n" => { self.wgrep_insert('n'); return; }
            "ibuffer-visit-buffer" => { self.ibuffer_visit_buffer(); return; }
            "increase-font" | "decrease-font" => {
                let mut state = self.state.borrow_mut();
                let step = if name == "increase-font" { 5 } else { -5 };
                let min = (crate::render::MIN_FONT_SIZE * 3.0 / 4.0 * 10.0).ceil() as i32;
                let max = (crate::render::MAX_FONT_SIZE * 3.0 / 4.0 * 10.0).floor() as i32;
                state.default_font_size_tenths = (state.default_font_size_tenths + step).clamp(min, max);
                let default_font_size = state.default_font_size_tenths as f32 * 2.0 / 15.0;
                state.text_scale_amount = state.text_scale_amount.clamp(
                    crate::render::min_text_scale_amount(default_font_size),
                    crate::render::max_text_scale_amount(default_font_size),
                );
                return;
            }
            "find-file" => { self.start_find_file(self.current_directory()); return; }
            "dired" => { self.start_dired(); return; }
            "magit-status" => { self.start_magit_status(); return; }
            "beginning-of-buffer" => { self.move_to_buffer_end(true); return; }
            "end-of-buffer" => { self.move_to_buffer_end(false); return; }
            "next-line" => { self.visual_move(true); return; }
            "previous-line" => { self.visual_move(false); return; }
            "magit-section-forward" => { self.magit_move_section(true); return; }
            "magit-section-backward" => { self.magit_move_section(false); return; }
            "magit-section-toggle" => { self.magit_toggle_section(); return; }
            "magit-visit-thing" => { self.magit_visit_thing(); return; }
            "magit-refresh" => { self.start_magit_status(); return; }
            "magit-quit-session" => { self.magit_quit_session(); return; }
            "magit-stage" => { self.magit_stage(); return; }
            "magit-unstage" => { self.magit_unstage(); return; }
            "magit-discard" => { self.magit_discard(); return; }
            "magit-commit-finish" => { self.finish_magit_commit(); return; }
            "magit-commit-cancel" => { self.cancel_magit_commit(); return; }
            "git-rebase-finish" => { self.release_magit_editor(0); return; }
            "git-rebase-cancel" => { self.release_magit_editor(1); return; }
            "git-rebase-move-down" => { self.git_rebase_move(true); return; }
            "git-rebase-move-up" => { self.git_rebase_move(false); return; }
            "git-rebase-next-line" => { self.git_rebase_next_line(); return; }
            "git-rebase-pick" => { self.git_rebase_set_action("pick"); return; }
            "git-rebase-reword" => { self.git_rebase_set_action("reword"); return; }
            "git-rebase-edit" => { self.git_rebase_set_action("edit"); return; }
            "git-rebase-squash" => { self.git_rebase_set_action("squash"); return; }
            "git-rebase-fixup" => { self.git_rebase_set_action("fixup"); return; }
            "git-rebase-kill" => { self.git_rebase_kill(); return; }
            "magit-interactive-rebase-finish" => { self.finish_magit_interactive_select(); return; }
            "magit-interactive-rebase-cancel" => { self.cancel_magit_interactive_select(); return; }
            "magit-commit" | "magit-push" | "magit-pull" | "magit-fetch" | "magit-log" | "magit-diff" | "magit-branch" | "magit-stash" | "magit-rebase" | "magit-revert" | "magit-ignore" => {
                let key = match name { "magit-commit" => 'c', "magit-push" => 'P', "magit-pull" => 'F', "magit-fetch" => 'f', "magit-log" => 'l', "magit-diff" => 'd', "magit-branch" => 'b', "magit-stash" => 'z', "magit-rebase" => 'r', "magit-revert" => 'V', _ => 'i' };
                self.start_magit_transient(key);
                return;
            }
            "dired-toggle-details" => { self.toggle_dired_details(); return; }
            "dired-omit-mode" => { self.toggle_dired_omit(); return; }
            "dired-narrow" => { self.start_dired_narrow(); return; }
            "dired-next-line" => { self.dired_move_line(1); return; }
            "dired-previous-line" => { self.dired_move_line(-1); return; }
            "fiachetti/dired-top" => { self.dired_top(); return; }
            "fiachetti/dired-bottom" => { self.dired_bottom(); return; }
            "dired-find-file" => { self.dired_find_file(false); return; }
            "dired-find-alternate-file" => { self.dired_find_file(true); return; }
            "dired-up-directory" => { self.dired_up_directory(); return; }
            "dired-mark" => { self.dired_mark('*'); return; }
            "dired-unmark" => { self.dired_unmark(); return; }
            "dired-unmark-all-marks" => { self.dired_unmark_all(); return; }
            "dired-flag-file-deletion" => { self.dired_mark('D'); return; }
            "dired-do-flagged-delete" => { self.dired_delete_flagged(); return; }
            "dired-do-delete" => { self.dired_delete_at_point(); return; }
            "dired-create-directory" => { self.dired_create_directory(); return; }
            "dired-do-rename" => { self.dired_rename(); return; }
            "dired-do-copy" => { self.dired_copy(); return; }
            "revert-buffer" => { self.revert_current_buffer(); return; }
            "undo-tree-visualize" => { self.open_undo_visualizer(); return; }
            "undo-tree-visualize-parent" => { self.navigate_undo_visualizer(|buffer| buffer.undo_tree_parent().map(|_| ())); return; }
            "undo-tree-visualize-child" => { self.navigate_undo_visualizer(|buffer| buffer.undo_tree_child().map(|_| ())); return; }
            "undo-tree-visualize-branch-left" => { self.navigate_undo_visualizer(|buffer| { buffer.undo_tree_select_sibling(1); Ok(()) }); return; }
            "undo-tree-visualize-branch-right" => { self.navigate_undo_visualizer(|buffer| { buffer.undo_tree_select_sibling(-1); Ok(()) }); return; }
            "undo-tree-visualize-quit" => { self.close_undo_visualizer(false); return; }
            "undo-tree-visualize-abort" => { self.close_undo_visualizer(true); return; }
            "scratch-eval-line-or-region" => { self.evaluate_scratch(Evaluation::LineOrRegion, false); return; }
            "scratch-eval-print-line-or-region" => { self.evaluate_scratch(Evaluation::LineOrRegion, true); return; }
            "scratch-eval-top-level" => { self.evaluate_scratch(Evaluation::TopLevel, false); return; }
            "scratch-eval-buffer" => { self.evaluate_scratch(Evaluation::Buffer, false); return; }
            "org-ctrl-c-ctrl-c" => { self.start_org_babel(); return; }
            "org-export-dispatcher" => { self.start_org_export_dispatcher(); return; }
            "project-find-file" => { self.start_project_find_file(); return; }
            "fiachetti/consult-ripgrep-project" => { self.start_consult_ripgrep_project(false); return; }
            "fiachetti/consult-ripgrep-dir" => { self.start_consult_ripgrep_dir(false); return; }
            "consult-line" => { self.start_consult_line(); return; }
            "consult-buffer" => { self.start_consult_buffer(false); return; }
            "consult-buffer-other-window" => { self.start_consult_buffer(true); return; }
            "consult-find" => { self.start_consult_find(); return; }
            "consult-ripgrep" => { self.start_consult_ripgrep_project(true); return; }
            "consult-imenu" => { self.start_consult_imenu(); return; }
            "find-file-other-window" => { self.start_find_file_other_window(self.current_directory()); return; }
            "switch-to-buffer" => { self.start_switch_buffer(); return; }
            "switch-to-scratch" => { self.switch_to_scratch(); return; }
            "switch-to-buffer-other-window" => { self.start_switch_buffer_other_window(); return; }
            "split-window-below" => { if let Err(error) = self.split_window(Axis::Horizontal) { self.command_error(error); } return; }
            "split-window-right" => { if let Err(error) = self.split_window(Axis::Vertical) { self.command_error(error); } return; }
            "other-window" => { self.other_window(); return; }
            "windmove-left" => { self.windmove(crate::windows::Direction::Left); return; }
            "windmove-right" => { self.windmove(crate::windows::Direction::Right); return; }
            "windmove-up" => { self.windmove(crate::windows::Direction::Up); return; }
            "windmove-down" => { self.windmove(crate::windows::Direction::Down); return; }
            "balance-windows" => {
                let (columns, lines) = self.state.borrow().frame_size;
                self.state.borrow_mut().windows.balance(columns, lines);
                self.record_window_layout();
                return;
            }
            "winner-undo" => { self.winner_undo(); return; }
            "winner-redo" => { self.winner_redo(); return; }
            "delete-window" => { if let Err(error) = self.delete_window() { self.command_error(error); } return; }
            "delete-other-windows" => { self.state.borrow_mut().windows.delete_other_windows(); self.record_window_layout(); return; }
            _ => {}
        }
        if name == "save-buffer" && self.state.borrow().buffers.current().sudo_target().is_some() {
            self.start_sudo_save();
            return;
        }
        if name == QUIT_COMMAND {
            self.cancel_ripgrep();
            self.quit_lsp();
            self.save_buffers_kill_terminal();
            return;
        }
        if let Some(result) = self.run_editing_command(name) {
            if let Err(error) = result {
                let mut state = self.state.borrow_mut();
                state.echo_message = error.clone();
                state.last_command_error = Some(error);
            }
            return;
        }
        let builtin = {
            let mut state = self.state.borrow_mut();
            let deleting = matches!(name, "delete-backward-char" | "delete-forward-char") && state.buffers.current().region().is_some();
            let electric_handled = state.global_minor_modes.get("electric-pair-mode").copied().unwrap_or(true) && !deleting && match name {
                "delete-backward-char" => crate::electric::delete_backward(state.buffers.current_mut()),
                "newline" => crate::electric::newline_between_pairs(state.buffers.current_mut()),
                _ => false,
            };
            let result = if deleting { state.buffers.current_mut().delete_region(); Some(Ok(None)) }
                else if electric_handled { Some(Ok(None)) }
                else { run_builtin(name, state.buffers.current_mut()) };
            if result.is_some() {
                if matches!(name, "newline" | "delete-backward-char" | "delete-char" | "delete-forward-char") { state.buffers.current_mut().deactivate_mark(); }
                if name == "keyboard-quit" { state.buffers.current_mut().deactivate_mark(); }
                state.last_command_was_kill = false;
            }
            result
        };
        match builtin {
            Some(Ok(Some(message))) => { if name == "save-buffer" { self.notify_lsp_saved(); } self.state.borrow_mut().echo_message = message }
            Some(Ok(None)) => {}
            Some(Err(error)) => {
                let mut state = self.state.borrow_mut();
                state.echo_message = error.clone();
                state.last_command_error = Some(error);
            }
            None => {
                let result = if self.state.borrow().ruby_command_dispatch {
                    self.ruby.run_command_bridge(name)
                } else {
                    self.ruby.run_command(name)
                };
                match result {
                    Ok(()) => self.process_ruby_request(),
                    Err(error) => self.command_error(error),
                }
            }
        }
    }

    /// Runs a normal command for every fake cursor. Fake cursor state is loaded
    /// from markers, dispatched through the ordinary command path, then saved.
    fn run_command_for_fake_cursors(&mut self, name: &str) {
        self.with_fake_cursors(|editor| editor.run_command(name));
    }

    fn with_fake_cursors(&mut self, mut command: impl FnMut(&mut Self)) {
        let buffer_name = self.state.borrow().buffers.current().name().to_owned();
        let cursors = self.state.borrow_mut().multiple_cursors.remove(&buffer_name).unwrap_or_default();
        let (real_point_marker, real_mark_marker, real_active, real_kill) = {
            let mut state = self.state.borrow_mut();
            let point = state.buffers.current().point_char_index();
            let mark = state.buffers.current().mark_char_index();
            let active = state.buffers.current().region_active();
            let buffer = state.buffers.current_mut();
            (buffer.create_marker(point), mark.map(|mark| buffer.create_marker(mark)), active, std::mem::replace(&mut state.kill_ring, KillRing::new()))
        };
        // mc runs each fake cursor inside ignore-errors: a failing command drops that cursor and its
        // error never reaches the echo area, so the real cursor's outcome is kept.
        let (real_message, real_error) = { let state = self.state.borrow(); (state.echo_message.clone(), state.last_command_error.clone()) };
        let mut finished = Vec::with_capacity(cursors.len());
        for mut cursor in cursors {
            {
                let mut state = self.state.borrow_mut();
                let buffer = state.buffers.current_mut();
                let _ = buffer.set_point(buffer.marker_position(cursor.point_marker).unwrap_or(0));
                if let Some(mark) = cursor.mark_marker.and_then(|marker| buffer.marker_position(marker)) { let _ = buffer.set_mark_at(mark); }
                if !cursor.active { buffer.deactivate_mark(); }
                std::mem::swap(&mut state.kill_ring, &mut cursor.kill_ring);
            }
            let before = self.state.borrow().buffers.current().point_char_index();
            self.state.borrow_mut().last_command_error = None;
            command(self);
            self.normalize_current_point_after_command(before);
            let failed = self.state.borrow().last_command_error.is_some();
            {
                let mut state = self.state.borrow_mut();
                let buffer = state.buffers.current_mut();
                if failed {
                    buffer.remove_marker(cursor.point_marker);
                    if let Some(marker) = cursor.mark_marker { buffer.remove_marker(marker); }
                } else {
                    buffer.set_marker(cursor.point_marker, buffer.point_char_index());
                    if let Some(marker) = cursor.mark_marker { buffer.set_marker(marker, buffer.mark_char_index().unwrap_or(buffer.point_char_index())); }
                    cursor.active = buffer.region_active();
                }
                std::mem::swap(&mut state.kill_ring, &mut cursor.kill_ring);
            }
            if !failed { finished.push(cursor); }
        }
        { let mut state = self.state.borrow_mut(); state.echo_message = real_message; state.last_command_error = real_error; }
        let mut state = self.state.borrow_mut();
        let buffer = state.buffers.current_mut();
        let _ = buffer.set_point(buffer.marker_position(real_point_marker).unwrap_or(0));
        if let Some(marker) = real_mark_marker.and_then(|marker| buffer.marker_position(marker)) { let _ = buffer.set_mark_at(marker); }
        if !real_active { buffer.deactivate_mark(); }
        buffer.remove_marker(real_point_marker);
        if let Some(marker) = real_mark_marker { buffer.remove_marker(marker); }
        state.kill_ring = real_kill;
        state.multiple_cursors.insert(buffer_name, finished);
    }

    /// Inserts at every cursor through the same electric self-insert path.
    fn insert_at_all_cursors(&mut self, character: char) {
        let electric_pair = self.state.borrow().global_minor_modes.get("electric-pair-mode").copied().unwrap_or(true);
        let insert = |state: &mut State| {
            state.buffers.current_mut().deactivate_mark();
            if electric_pair { crate::electric::self_insert(state.buffers.current_mut(), character); }
            else { state.buffers.current_mut().insert_str(&character.to_string()); }
        };
        insert(&mut self.state.borrow_mut());
        self.with_fake_cursors(|editor| insert(&mut editor.state.borrow_mut()));
    }

    /// Finds exact character matches without converting Rope character offsets into bytes.
    fn matching_regions(buffer: &Buffer, needle: &[char]) -> Vec<(usize, usize)> {
        if needle.is_empty() { return Vec::new(); }
        let mut matches = Vec::new();
        let mut start = 0;
        while start + needle.len() <= buffer.size() {
            if needle.iter().enumerate().all(|(offset, character)| buffer.char_at(start + offset) == Some(*character)) {
                matches.push((start, start + needle.len()));
                start += needle.len();
            } else { start += 1; }
        }
        matches
    }

    fn mark_all_like_this(&mut self) {
        let mut state = self.state.borrow_mut();
        let buffer = state.buffers.current();
        let Some((start, end)) = buffer.active_mark_char_index().map(|mark| (mark.min(buffer.point_char_index()), mark.max(buffer.point_char_index()))) else {
            state.last_command_error = Some("Mark a region to match first.".into());
            state.echo_message = "Mark a region to match first.".into();
            return;
        };
        let needle = (start..end).filter_map(|index| buffer.char_at(index)).collect::<Vec<_>>();
        let point_at_end = buffer.point_char_index() > buffer.active_mark_char_index().unwrap_or(0);
        let real_point = buffer.point_char_index();
        let positions = Self::matching_regions(buffer, &needle).into_iter().filter_map(|(match_start, match_end)| {
            let point = if point_at_end { match_end } else { match_start };
            let mark = if point_at_end { match_start } else { match_end };
            (point != real_point).then_some((point, mark))
        }).collect::<Vec<_>>();
        let name = state.buffers.current().name().to_owned();
        if let Some(previous) = state.multiple_cursors.remove(&name) {
            remove_cursor_markers(state.buffers.current_mut(), previous);
        }
        let buffer = state.buffers.current_mut();
        let cursors = positions.into_iter().map(|(point, mark)| Cursor::new(buffer.create_marker(point), Some(buffer.create_marker(mark)), true)).collect();
        state.multiple_cursors.insert(name, cursors);
        state.echo_message = "Mark set".into();
    }

    fn mark_more_like_this(&mut self, forward: bool, skip: bool) {
        let mut state = self.state.borrow_mut();
        let buffer = state.buffers.current();
        let point = buffer.point_char_index();
        let Some(mark) = buffer.active_mark_char_index() else {
            let line = buffer.line_index_at(point).unwrap_or(0);
            let target = if forward { line + 1 } else { line.saturating_sub(1) };
            if let Some(position) = buffer.line_start(target) {
                let name = buffer.name().to_owned();
                let marker = state.buffers.current_mut().create_marker(position);
                state.multiple_cursors.entry(name).or_default().push(Cursor::new(marker, None, false));
            }
            return;
        };
        let start = point.min(mark);
        let end = point.max(mark);
        let needle = (start..end).filter_map(|index| buffer.char_at(index)).collect::<Vec<_>>();
        let mut regions = Self::matching_regions(buffer, &needle);
        let name = buffer.name().to_owned();
        let existing = state.multiple_cursors.get(&name).map(|cursors| cursors.iter().filter_map(|cursor| {
            let point = buffer.marker_position(cursor.point_marker)?;
            Some((point, cursor.mark_marker.and_then(|marker| buffer.marker_position(marker)).unwrap_or(point)))
        }).collect::<Vec<_>>()).unwrap_or_default();
        let directional = existing.iter().enumerate().filter(|(_, (cursor_point, cursor_mark))| {
            if forward { (*cursor_point).max(*cursor_mark) > end } else { (*cursor_point).min(*cursor_mark) < start }
        }).map(|(index, _)| index).next_back();
        if skip && directional.is_none() {
            state.last_command_error = Some("No cursors to be skipped".into());
            return;
        }
        if forward {
            let after = existing.iter().map(|(point, mark)| (*point).max(*mark)).max().unwrap_or(end).max(end);
            regions.retain(|(match_start, _)| *match_start >= after);
        } else {
            let before = existing.iter().map(|(point, mark)| (*point).min(*mark)).min().unwrap_or(start).min(start);
            regions.retain(|(_, match_end)| *match_end <= before);
            regions.reverse();
        }
        if let Some(index) = skip.then_some(directional).flatten() {
            let cursor = state.multiple_cursors.get_mut(&name).expect("directional cursor exists").remove(index);
            let buffer = state.buffers.current_mut();
            buffer.remove_marker(cursor.point_marker);
            if let Some(marker) = cursor.mark_marker { buffer.remove_marker(marker); }
        }
        if let Some((match_start, match_end)) = regions.into_iter().next() {
            let cursor_point = if point > mark { match_end } else { match_start };
            let cursor_mark = if point > mark { match_start } else { match_end };
            let buffer = state.buffers.current_mut();
            let cursor = Cursor::new(buffer.create_marker(cursor_point), Some(buffer.create_marker(cursor_mark)), true);
            state.multiple_cursors.entry(name).or_default().push(cursor);
            state.echo_message = "Mark set".into();
        } else {
            let error = if skip { "No cursors to be skipped" } else { "no more matches found." };
            state.last_command_error = Some(error.into());
        }
    }

    fn edit_lines(&mut self) {
        let mut state = self.state.borrow_mut();
        let buffer = state.buffers.current();
        let Some(mark) = buffer.active_mark_char_index() else {
            state.last_command_error = Some("Mark a set of lines first".into());
            state.echo_message = "Mark a set of lines first".into();
            return;
        };
        let point = buffer.point_char_index();
        // mc/edit-lines starts at the mark (exchange-point-and-mark) and moves by logical lines toward
        // point, so the goal column is the mark's column, clipped to each shorter line.
        let mark_line = buffer.line_index_at(mark).unwrap_or(0);
        let column = mark - buffer.line_start(mark_line).unwrap_or(mark);
        let first = buffer.line_index_at(point.min(mark)).unwrap_or(0);
        let last = buffer.line_index_at(point.max(mark)).unwrap_or(first);
        let point_line = buffer.line_index_at(point).unwrap_or(first);
        let positions = (first..=last).filter_map(|line| {
            let start = buffer.line_start(line)?;
            let end = buffer.line_end_at(start).ok()?;
            let position = start + column.min(end - start);
            (line != point_line).then_some(position)
        }).collect::<Vec<_>>();
        let name = state.buffers.current().name().to_owned();
        if let Some(previous) = state.multiple_cursors.remove(&name) {
            remove_cursor_markers(state.buffers.current_mut(), previous);
        }
        let buffer = state.buffers.current_mut();
        let cursors = positions.into_iter().map(|position| Cursor::new(buffer.create_marker(position), Some(buffer.create_marker(point)), false)).collect();
        state.multiple_cursors.insert(name, cursors);
        state.buffers.current_mut().deactivate_mark();
    }

    /// Runs stateful region and kill-ring commands. `None` means another layer owns the command.
    fn run_editing_command(&mut self, name: &str) -> Option<Result<(), String>> {
        if matches!(name, "consult-yank-pop" | "yank" | "kill-region" | "kill-line" | "kill-whole-line" | "undo-tree-undo" | "undo-tree-redo")
            && self.state.borrow().buffers.current().is_read_only()
        {
            let name = self.state.borrow().buffers.current().name().to_owned();
            let mut state = self.state.borrow_mut();
            state.echo_message = format!("Buffer is read-only: #<buffer {name}>");
            state.last_command_was_kill = false;
            return Some(Ok(()));
        }
        if name == "consult-yank-pop" {
            self.consult_yank_pop();
            return Some(Ok(()));
        }
        let mut state = self.state.borrow_mut();
        if name != "yank" { state.last_yank = None; }
        match name {
            "undo-tree-undo" => {
                let multiple_cursors = state.multiple_cursors.get(state.buffers.current().name()).is_some_and(|cursors| !cursors.is_empty());
                if multiple_cursors {
                    // mc wraps every fake execution with undo hooks.  Its undo command first
                    // reverses that final fake edit, retaining the real cursor's edit and point.
                    // The command-loop error is recorded without an echo-area message.
                    match state.buffers.current_mut().undo_last_change() {
                        Ok(()) => state.last_command_error = Some("Wrong type argument: listp, t".into()),
                        Err(error) => return Some(Err(error)),
                    }
                    state.last_command_was_kill = false;
                    return Some(Ok(()));
                }
                let result = state.buffers.current_mut().undo();
                state.last_command_was_kill = false;
                Some(result)
            }
            "undo-tree-redo" => {
                let result = state.buffers.current_mut().redo();
                state.last_command_was_kill = false;
                Some(result)
            }
            "mark-whole-buffer" => {
                let buffer = state.buffers.current_mut();
                let _ = buffer.set_mark_at(0);
                let _ = buffer.set_point(buffer.size());
                state.last_command_was_kill = false; Some(Ok(()))
            }
            "set-mark-command" => {
                state.buffers.current_mut().set_mark();
                state.echo_message = "Mark set".into(); state.last_command_was_kill = false; Some(Ok(()))
            }
            "exchange-point-and-mark" => {
                state.buffers.current_mut().exchange_point_and_mark();
                state.last_command_was_kill = false; Some(Ok(()))
            }
            "kill-region" => {
                drop(state);
                self.publish_primary_before_region_kill();
                let mut state = self.state.borrow_mut();
                let killed = { let buffer = state.buffers.current_mut(); let killed = buffer.delete_region(); buffer.deactivate_mark(); killed };
                if let Some(killed) = killed {
                    if state.last_command_was_kill { state.kill_ring.kill_append(&killed); } else { state.kill_ring.kill_new(killed); }
                    sync_kill_to_clipboard(&mut state);
                    state.last_command_was_kill = true;
                } else { state.last_command_was_kill = false; }
                Some(Ok(()))
            }
            "kill-ring-save" => {
                // Emacs copies the empty inactive region retained by a preceding kill, which
                // makes its cursor-local ring's newest entry empty rather than preserving a kill.
                let text = { let buffer = state.buffers.current_mut(); let text = buffer.region_text().or_else(|| buffer.mark_char_index().map(|_| String::new())); buffer.deactivate_mark(); text };
                if let Some(text) = text { state.kill_ring.kill_new(text); sync_kill_to_clipboard(&mut state); }
                state.last_command_was_kill = false; Some(Ok(()))
            }
            "kill-line" => {
                let killed = { let buffer = state.buffers.current_mut(); let result = buffer.kill_line(); if result.is_ok() { buffer.deactivate_mark(); } result };
                match killed {
                    Ok(killed) => {
                        if state.last_command_was_kill { state.kill_ring.kill_append(&killed); } else { state.kill_ring.kill_new(killed); }
                        sync_kill_to_clipboard(&mut state);
                        state.last_command_was_kill = true; Some(Ok(()))
                    }
                    Err(error) => { state.last_command_was_kill = false; Some(Err(error)) }
                }
            }
            "kill-whole-line" => {
                let killed = { let buffer = state.buffers.current_mut(); let killed = buffer.kill_whole_line(); buffer.deactivate_mark(); killed };
                if state.last_command_was_kill { state.kill_ring.kill_append(&killed); } else { state.kill_ring.kill_new(killed); }
                sync_kill_to_clipboard(&mut state);
                state.last_command_was_kill = true; Some(Ok(()))
            }
            "yank" => {
                sync_clipboard_to_kill_ring(&mut state);
                let text = state.kill_ring.latest().map(str::to_owned);
                if let Some(text) = text {
                    let start = state.buffers.current().point_char_index();
                    let length = text.chars().count();
                    let buffer = state.buffers.current_mut();
                    buffer.set_mark(); buffer.insert_str(&text); buffer.deactivate_mark();
                    state.last_yank = Some(YankState { start, length, ring_index: 0 });
                    if !state.echo_message.ends_with("clipboard operation timed out") { state.echo_message = "Mark set".into(); }
                }
                state.last_command_was_kill = false; Some(Ok(()))
            }
            _ => None,
        }
    }

    fn consult_yank_pop(&mut self) {
        let yank = {
            let mut state = self.state.borrow_mut();
            sync_clipboard_to_kill_ring(&mut state);
            state.last_yank
        };
        if let Some(yank) = yank {
            let replacement = {
                let state = self.state.borrow();
                if state.kill_ring.is_empty() { None } else {
                    let index = (yank.ring_index + 1) % state.kill_ring.len();
                    state.kill_ring.get(index).map(|text| (index, text.to_owned()))
                }
            };
            if let Some((index, text)) = replacement {
                let mut state = self.state.borrow_mut();
                let buffer = state.buffers.current_mut();
                let _ = buffer.delete_range(yank.start, yank.start + yank.length);
                let _ = buffer.set_point(yank.start);
                buffer.set_mark();
                buffer.insert_str(&text);
                buffer.deactivate_mark();
                state.last_yank = Some(YankState { start: yank.start, length: text.chars().count(), ring_index: index });
                state.echo_message = "Mark set".into();
            }
            return;
        }
        let candidates = self.state.borrow().kill_ring.entries();
        self.start_minibuffer("Yank from kill-ring: ".into(), MinibufferKind::Completion(crate::completion::Completion::new(candidates)), MinibufferCallback::YankPop);
    }

    fn insert_yank(&mut self, text: &str, ring_index: usize) {
        let mut state = self.state.borrow_mut();
        let start = state.buffers.current().point_char_index();
        let buffer = state.buffers.current_mut();
        buffer.set_mark();
        buffer.insert_str(text);
        buffer.deactivate_mark();
        state.last_yank = Some(YankState { start, length: text.chars().count(), ring_index });
        state.echo_message = "Mark set".into();
    }

    fn preview_yank_pop(&mut self, text: &str) {
        let mut state = self.state.borrow_mut();
        let preview = state.yank_preview.take();
        let start = if let Some(yank) = preview {
            let _ = state.buffers.current_mut().delete_range(yank.start, yank.start + yank.length);
            yank.start
        } else { state.buffers.current().point_char_index() };
        let _ = state.buffers.current_mut().set_point(start);
        state.buffers.current_mut().insert_str(text);
        state.yank_preview = Some(YankState { start, length: text.chars().count(), ring_index: 0 });
    }

    fn remove_yank_preview(&mut self) {
        let mut state = self.state.borrow_mut();
        if let Some(yank) = state.yank_preview.take() {
            let _ = state.buffers.current_mut().delete_range(yank.start, yank.start + yank.length);
            let _ = state.buffers.current_mut().set_point(yank.start);
        }
    }

    fn start_command_prompt(&mut self) {
        let mut names = crate::keys::command_names();
        names.extend(self.state.borrow().ruby_commands.iter().cloned());
        names.sort();
        names.dedup();
        let mut completion = crate::completion::Completion::new(names.clone());
        completion.set_annotations(names.into_iter().filter_map(|name| crate::marginalia::command(&name).map(|annotation| (name, annotation))).collect());
        self.start_minibuffer("M-x ".into(), MinibufferKind::Completion(completion), MinibufferCallback::Command);
    }

    fn embark_target(&self) -> Option<EmbarkTarget> {
        let state = self.state.borrow();
        if let Some((minibuffer, callback)) = state.minibuffer.as_ref() {
            let candidate = minibuffer.selected_completion()?;
            return match callback {
                MinibufferCallback::FindFile { directory } | MinibufferCallback::FindFileOtherWindow { directory } => Some(EmbarkTarget::File(directory.join(candidate))),
                MinibufferCallback::Command => Some(EmbarkTarget::Command(candidate)),
                MinibufferCallback::Ripgrep { directory, .. } => state.ripgrep.as_ref().map(|search| EmbarkTarget::Ripgrep {
                    directory: directory.clone(), candidates: search.candidates.clone(), input: search.input.clone(),
                }),
                MinibufferCallback::ConsultBuffer { .. } | MinibufferCallback::SwitchBuffer | MinibufferCallback::SwitchBufferOtherWindow => {
                    Some(EmbarkTarget::Buffers(minibuffer.completion().expect("completion callback has completion").matches()))
                }
                _ => None,
            };
        }
        let text = state.buffers.current().contents();
        let point = state.buffers.current().point_char_index();
        let chars = text.chars().collect::<Vec<_>>();
        let mut start = point.min(chars.len());
        while start > 0 && !chars[start - 1].is_whitespace() { start -= 1; }
        let mut end = point.min(chars.len());
        while end < chars.len() && !chars[end].is_whitespace() { end += 1; }
        let target = chars[start..end].iter().collect::<String>();
        if target.is_empty() { return None; }
        if target.starts_with("http://") || target.starts_with("https://") { Some(EmbarkTarget::Url(target)) }
        else if Path::new(&target).is_file() { Some(EmbarkTarget::File(PathBuf::from(target))) }
        else { Some(EmbarkTarget::Symbol(target)) }
    }

    fn embark_act(&mut self) {
        let Some(target) = self.embark_target() else { self.state.borrow_mut().echo_message = "No target at point".into(); return; };
        self.state.borrow_mut().embark_menu = Some(target);
    }

    fn embark_dwim(&mut self) {
        let Some(target) = self.embark_target() else { self.state.borrow_mut().echo_message = "No target at point".into(); return; };
        self.embark_default(target);
    }

    fn embark_default(&mut self, target: EmbarkTarget) {
        match target {
            EmbarkTarget::File(path) => { if let Err(error) = self.find_file(path) { self.command_error(error.to_string()); } }
            EmbarkTarget::Command(name) | EmbarkTarget::Symbol(name) => self.show_embark_help(&name),
            EmbarkTarget::Ripgrep { .. } | EmbarkTarget::Buffers(_) => self.state.borrow_mut().echo_message = "Use E to export".into(),
            EmbarkTarget::Url(url) => self.state.borrow_mut().echo_message = format!("No browser action for {url}"),
        }
    }

    fn handle_embark_key(&mut self, key: &Key) -> bool {
        let menu = self.state.borrow_mut().embark_menu.take();
        let Some(target) = menu else { return false; };
        if *key == Key::from_str("C-g").expect("static key is valid") { self.state.borrow_mut().echo_message = "Quit".into(); return true; }
        let character = match (&key.modifiers, &key.base) { (modifiers, KeyBase::Char(character)) if *modifiers == Default::default() => *character, _ => { self.state.borrow_mut().embark_menu = Some(target); return true; } };
        match (character, target) {
            ('d', EmbarkTarget::File(path)) => {
                self.state.borrow_mut().minibuffer.take();
                self.start_minibuffer(format!("Delete {}?", path.display()), MinibufferKind::YesOrNo, MinibufferCallback::Rust(Box::new(move |editor, answer| {
                    if answer.as_deref() == Some("y") { match fs::remove_file(&path) { Ok(()) => editor.state.borrow_mut().echo_message = format!("Deleted {}", path.display()), Err(error) => editor.command_error(error.to_string()) } }
                })));
            }
            ('r', EmbarkTarget::File(path)) => {
                self.state.borrow_mut().minibuffer.take();
                self.start_minibuffer("Rename to: ".into(), MinibufferKind::String, MinibufferCallback::Rust(Box::new(move |editor, answer| {
                    if let Some(answer) = answer.filter(|answer| !answer.is_empty()) { let destination = path.parent().unwrap_or_else(|| Path::new(".")).join(answer); if let Err(error) = fs::rename(&path, destination) { editor.command_error(error.to_string()); } }
                })));
            }
            ('h', EmbarkTarget::Command(name)) | ('h', EmbarkTarget::Symbol(name)) => { self.state.borrow_mut().minibuffer.take(); self.show_embark_help(&name); }
            ('e', target) | ('\n', target) => { self.state.borrow_mut().minibuffer.take(); self.embark_default(target); }
            ('E', EmbarkTarget::Ripgrep { directory, candidates, input }) => { self.state.borrow_mut().minibuffer.take(); self.export_ripgrep(directory, candidates, input); }
            ('E', EmbarkTarget::Buffers(names)) => { self.state.borrow_mut().minibuffer.take(); self.export_buffers(names); }
            ('E', target) => self.state.borrow_mut().embark_menu = Some(target),
            (_, target) => self.state.borrow_mut().embark_menu = Some(target),
        }
        true
    }

    fn export_ripgrep(&mut self, directory: PathBuf, mut candidates: Vec<String>, input: String) {
        candidates.sort_by(|left, right| crate::ripgrep::compare_candidates(left, right));
        let name = format!("*Embark Export: nil - {input}*");
        {
            let mut state = self.state.borrow_mut();
            state.wgrep = None;
            let buffer = state.buffers.get_or_create(&name);
            buffer.set_read_only(false);
            let size = buffer.size();
            let _ = buffer.delete_range(0, size);
            buffer.set_mode_name("grep-mode");
            buffer.set_default_directory(Some(directory));
            buffer.insert_str("Exported grep results:\n\n");
            for candidate in candidates { buffer.insert_str(&candidate); buffer.insert_str("\n"); }
            let _ = buffer.set_point(0);
            buffer.set_read_only(true);
        }
        let _ = self.switch_to_buffer(&name);
        for (keys, command) in [("RET", "grep-goto-error"), ("n", "grep-next-error"), ("p", "grep-previous-error"), ("C-c C-e", "wgrep-change-to-wgrep-mode")] {
            self.bind_in_mode("grep-mode", keys, command).expect("static grep export binding is valid");
        }
    }

    fn export_buffers(&mut self, names: Vec<String>) {
        let name = "*Embark Export: nil - *";
        let (rows, total_size) = {
            let state = self.state.borrow();
            let mut names = names.into_iter().filter(|name| state.buffers.get(name).is_some()).collect::<Vec<_>>();
            names.sort_by_key(|name| (name.starts_with('*'), name == "*Messages*"));
            let rows = names.into_iter().filter_map(|name| state.buffers.get(&name).map(|buffer| {
                let mode = match buffer.mode_name() { "fundamental-mode" => "Fundamental", "ruby-mode" => "Ruby", other => other.trim_end_matches("-mode") };
                let marks = format!("{}{}", if buffer.is_modified() { '*' } else { ' ' }, if name == "*Messages*" { '%' } else { ' ' });
                (name, buffer.size(), mode.to_owned(), marks)
            })).collect::<Vec<_>>();
            let total_size = rows.iter().map(|(_, size, _, _)| *size).sum::<usize>();
            (rows, total_size)
        };
        let mut text = String::from(" MRL Name                    Size Mode             Filename/Process\n --- ----                    ---- ----             ----------------\n[ Default ]\n");
        for (buffer_name, size, mode, marks) in &rows {
            text.push_str(&format!(" {marks}  {buffer_name:<24} {size:>4} {mode:<16} \n"));
        }
        text.push_str(&format!("\n     {} buffers                {total_size:<4}                 No files, no processes", rows.len()));
        {
            let mut state = self.state.borrow_mut();
            let buffer = state.buffers.get_or_create(name);
            buffer.set_read_only(false);
            let size = buffer.size();
            let _ = buffer.delete_range(0, size);
            buffer.set_mode_name("ibuffer-mode");
            buffer.insert_str(&text);
            let _ = buffer.set_point(0);
            buffer.set_read_only(true);
        }
        let _ = self.switch_to_buffer(name);
        self.bind_in_mode("ibuffer-mode", "RET", "ibuffer-visit-buffer").expect("static ibuffer export binding is valid");
    }

    fn wgrep_rejects_edit(&self) -> bool {
        let state = self.state.borrow();
        state.wgrep.as_ref().is_some_and(|session| !session.editable_at(state.buffers.current(), state.buffers.current().point_char_index()))
    }

    fn wgrep_rejects_command(&self, command: &str) -> bool {
        let state = self.state.borrow();
        let Some(session) = state.wgrep.as_ref() else { return false; };
        let buffer = state.buffers.current();
        let point = buffer.point_char_index();
        match command {
            "delete-backward-char" => point == 0 || !session.editable_at(buffer, point) || !session.editable_at(buffer, point - 1),
            "delete-forward-char" | "delete-char" => !session.editable_at(buffer, point) || !session.editable_at(buffer, point + 1),
            "newline" => true,
            _ => false,
        }
    }

    fn wgrep_change_to_edit_mode(&mut self) {
        let mut state = self.state.borrow_mut();
        if state.buffers.current().mode_name() != "grep-mode" || state.wgrep.is_some() { return; }
        state.wgrep = Some(crate::wgrep::Session::new(state.buffers.current()));
        state.buffers.current_mut().set_read_only(false);
        state.echo_message = "Press C-x C-s when finished or C-c C-k to abort changes.".into();
        drop(state);
        for (keys, command) in [("C-c C-c", "wgrep-finish-edit"), ("C-x C-s", "wgrep-finish-edit"), ("C-c C-k", "wgrep-abort-changes"), ("C-c C-d", "wgrep-mark-deletion"), ("p", "wgrep-insert-p"), ("n", "wgrep-insert-n")] {
            self.bind_in_mode("grep-mode", keys, command).expect("static wgrep binding is valid");
        }
    }

    fn wgrep_insert(&mut self, character: char) {
        if self.wgrep_rejects_edit() {
            self.state.borrow_mut().echo_message = "Text is read-only".into();
            return;
        }
        self.state.borrow_mut().buffers.current_mut().insert_str(&character.to_string());
    }

    fn wgrep_abort_changes(&mut self) {
        let mut state = self.state.borrow_mut();
        let Some(session) = state.wgrep.take() else { return; };
        let buffer = state.buffers.current_mut();
        let size = buffer.size();
        let _ = buffer.delete_range(0, size);
        buffer.insert_str(session.original());
        buffer.set_read_only(true);
        state.echo_message = "Changes discarded".into();
        drop(state);
        self.restore_grep_navigation_bindings();
    }

    fn wgrep_mark_deletion(&mut self) {
        let mut state = self.state.borrow_mut();
        let Some(session) = state.wgrep.as_ref() else { return; };
        let Some((start, end)) = session.deletion_at_point(state.buffers.current()) else {
            state.echo_message = "Not a grep result".into();
            return;
        };
        let line = state.buffers.current().point().0;
        let text = state.buffers.current().line_text(line).expect("wgrep line exists");
        let (path, number) = crate::ripgrep::selection(&text).expect("wgrep result was checked");
        let prefix = format!("{path}:{number}:");
        let content_start = start + prefix.chars().count();
        let _ = state.buffers.current_mut().delete_range(content_start, end.saturating_sub(1));
        let _ = state.buffers.current_mut().set_point(content_start);
    }

    fn wgrep_finish_edit(&mut self) {
        let (edits, grep_name) = {
            let state = self.state.borrow();
            let Some(session) = state.wgrep.as_ref() else { return; };
            let buffer = state.buffers.current();
            let Some(directory) = buffer.default_directory() else { return; };
            (session.edits(buffer, directory), buffer.name().to_owned())
        };
        let mut grouped: HashMap<PathBuf, Vec<crate::wgrep::Edit>> = HashMap::new();
        for edit in edits { grouped.entry(edit.path.clone()).or_default().push(edit); }
        let mut done = 0;
        let mut rejected = Vec::new();
        let mut applied = Vec::new();
        for (path, mut file_edits) in grouped {
            file_edits.sort_by_key(|edit| std::cmp::Reverse(edit.line));
            let was_open = self.state.borrow().buffers.visits_file(&path);
            let mut file_applied = Vec::new();
            let mut save_failed = false;
            let mut saved_buffer = None;
            {
                let mut state = self.state.borrow_mut();
                match state.buffers.find_file(&path) {
                    Ok(buffer) if was_open && buffer.file_changed_since_read() => {
                        rejected.extend(file_edits.iter().map(|edit| format!("{}:{}", edit.name, edit.line)));
                    }
                    Ok(buffer) => {
                        let mut changed_file = false;
                        for edit in file_edits {
                            if edit.conflict {
                                rejected.push(format!("{}:{} (conflicting edits)", edit.name, edit.line));
                                continue;
                            }
                            let line = edit.line.saturating_sub(1);
                            let buffer_old = buffer.line_text(line);
                            if buffer_old.as_deref().map(|text| text.trim_end_matches('\r')) != Some(edit.old.trim_end_matches('\r')) {
                                rejected.push(format!("{}:{}", edit.name, edit.line));
                                continue;
                            }
                            let start = buffer.line_start(line).expect("existing target line has start");
                            match edit.new {
                                Some(mut new) => {
                                    if buffer_old.is_some_and(|old| old.ends_with('\r')) && !new.ends_with('\r') { new.push('\r'); }
                                    let end = buffer.line_end_at(start).expect("target line end exists");
                                    let _ = buffer.delete_range(start, end);
                                    let _ = buffer.set_point(start);
                                    buffer.insert_str(&new);
                                }
                                None => {
                                    let end = buffer.line_after(line).expect("existing target line has end");
                                    let _ = buffer.delete_range(start, end);
                                }
                            }
                            changed_file = true;
                            file_applied.push((edit.name, edit.line));
                        }
                        if changed_file && buffer.save().is_err() {
                            save_failed = true;
                            rejected.extend(file_applied.iter().map(|(name, line)| format!("{name}:{line} (save failed)")));
                        } else if changed_file { saved_buffer = Some(buffer.id()); }
                    }
                    Err(_) => rejected.extend(file_edits.iter().map(|edit| format!("{}:{}", edit.name, edit.line))),
                }
            }
            if let Some(id) = saved_buffer.and_then(|id| self.lsp_buffers.get(&id)) { let _ = self.lsp.notify(&id.key, "textDocument/didSave", serde_json::json!({"textDocument":{"uri":id.uri}})); }
            if !save_failed {
                done += file_applied.len();
                applied.extend(file_applied);
            }
        }
        let mut state = self.state.borrow_mut();
        let _ = state.buffers.switch_to(&grep_name);
        let grep_contents = state.buffers.current().contents();
        if let Some(session) = state.wgrep.as_mut() { session.mark_applied(&applied, &grep_contents); }
        let finished = rejected.is_empty();
        if finished { state.wgrep.take(); }
        state.buffers.current_mut().set_read_only(finished);
        state.echo_message = if rejected.is_empty() {
            format!("Successfully finished. ({done} changed)")
        } else if rejected.len() == 1 {
            format!("There is an unapplied change in {}. ({done} changed)", rejected[0])
        } else {
            format!("There are {} unapplied changes in {}. ({done} changed)", rejected.len(), rejected.join(", "))
        };
        drop(state);
        if finished { self.restore_grep_navigation_bindings(); }
    }

    fn restore_grep_navigation_bindings(&mut self) {
        for (keys, command) in [("n", "grep-next-error"), ("p", "grep-previous-error")] {
            self.bind_in_mode("grep-mode", keys, command).expect("static grep binding is valid");
        }
    }

    fn grep_goto_error(&mut self) {
        let (directory, line) = { let buffer = self.buffer(); (buffer.default_directory().map(Path::to_path_buf), buffer.line_text(buffer.point().0)) };
        let Some((directory, line)) = directory.zip(line) else { return; };
        let Some((path, line)) = crate::ripgrep::selection(&line) else { return; };
        if self.find_file(directory.join(path)).is_ok() {
            let mut state = self.state.borrow_mut();
            let buffer = state.buffers.current_mut();
            let _ = buffer.set_point(0);
            buffer.forward_line(line.saturating_sub(1) as isize);
        }
    }

    fn grep_move_error(&mut self, forward: bool) {
        let mut state = self.state.borrow_mut();
        let buffer = state.buffers.current_mut();
        let line_count = buffer.line_count();
        let mut line = buffer.point().0;
        while if forward { line + 1 < line_count } else { line > 0 } {
            line = if forward { line + 1 } else { line - 1 };
            if buffer.line_text(line).is_some_and(|text| crate::ripgrep::selection(&text).is_some()) {
                let _ = buffer.set_point(0);
                buffer.forward_line(line as isize);
                break;
            }
        }
    }

    fn ibuffer_visit_buffer(&mut self) {
        let line = { let buffer = self.buffer(); buffer.line_text(buffer.point().0) };
        let Some(line) = line else { return; };
        let target = self.state.borrow().buffers.names().into_iter().find(|name| name != "*Embark Export: nil - *" && line.contains(name));
        if let Some(target) = target { let _ = self.switch_to_buffer(&target); }
    }

    fn show_embark_help(&mut self, name: &str) {
        let mut state = self.state.borrow_mut();
        let help = state.buffers.get_or_create("*Help*");
        help.set_read_only(false);
        let length = help.size();
        let _ = help.delete_range(0, length);
        help.insert_str(&format!("{name}\n\nDocumentation for {name}.\n"));
        help.set_read_only(true);
    }

    fn start_embark_bindings(&mut self) {
        let bindings = {
            let state = self.state.borrow();
            let mut bindings = state.keymap.bindings();
            if let Some(mode) = state.mode_keymaps.get(state.buffers.current().mode_name()) {
                for (sequence, command) in mode.bindings() { if !bindings.iter().any(|(global, _)| global == &sequence) { bindings.push((sequence, command)); } }
            }
            bindings
        };
        let mut candidates = bindings.into_iter().map(|(sequence, command)| format!("{sequence}  {command}")).collect::<Vec<_>>();
        candidates.sort();
        self.start_minibuffer("Command: ".into(), MinibufferKind::Completion(crate::completion::Completion::new(candidates)), MinibufferCallback::Rust(Box::new(|editor, answer| {
            if let Some(command) = answer.and_then(|answer| answer.split_once("  ").map(|(_, command)| command.to_owned())) { editor.dispatch_command(&command); }
        })));
    }

    /// The current buffer's `default-directory` (buffer-local, set when the buffer was created:
    /// a file's directory, a dired buffer's directory, or inherited); the process working
    /// directory only for buffers created outside any directory (dired-m7 L25).
    fn current_directory(&self) -> PathBuf {
        self.buffer().default_directory().map(Path::to_path_buf)
            .unwrap_or_else(|| std::env::current_dir().expect("current directory is available"))
    }

    /// Consumes keys while a transient popup is displayed.  The popup is non-selected,
    /// so its bindings must be intercepted before the selected status buffer's keymap.
    fn handle_transient_key(&mut self, key: &Key) -> bool {
        if self.state.borrow().transient.is_none() {
            let cancel = *key == Key::from_str("C-g").expect("static transient quit key is valid");
            let mut state = self.state.borrow_mut();
            if state.magit_remote_context.as_ref().is_some_and(|context| context.pending > 0) {
                if cancel { state.magit_remote_context = None; } else { state.magit_remote_context.as_mut().expect("pending context").queued_keys.push(key.clone()); }
                return true;
            }
            return false;
        }
        if *key == Key::from_str("C-g").expect("static transient quit key is valid") {
            self.close_magit_transient();
            return true;
        }
        let character = match key {
            Key { modifiers, base: KeyBase::Char(character) } if *modifiers == Default::default() => Some(*character),
            _ => None,
        };
        // Any other event is an unbound suffix in transient: reported, and the popup stays.
        let Some(character) = character else { return true; };
        let (prefix, result) = {
            let mut state = self.state.borrow_mut();
            let session = state.transient.as_mut().expect("open transient");
            (session.active.menu.key, session.active.key(character))
        };
        match result {
            crate::transient::KeyResult::Toggled => self.redraw_magit_transient(),
            crate::transient::KeyResult::Suffix(suffix) => {
                let arguments = self.close_magit_transient();
                if (prefix, suffix.as_ref()) == ('c', "c") { self.start_magit_commit(arguments); }
                else if (prefix, suffix.as_ref()) == ('l', "l") { self.start_magit_log(arguments); }
                else if (prefix, suffix.as_ref()) == ('d', "d") { self.start_magit_diff(arguments); }
                else if (prefix, suffix.as_ref()) == ('b', "b") { self.start_magit_checkout(arguments); }
                else if (prefix, suffix.as_ref()) == ('b', "c") { self.start_magit_branch_and_checkout(arguments); }
                else if (prefix, suffix.as_ref()) == ('b', "s") { self.start_magit_branch_spin(true); }
                else if (prefix, suffix.as_ref()) == ('b', "S") { self.start_magit_branch_spin(false); }
                else if (prefix, suffix.as_ref()) == ('z', "z") { self.start_magit_stash(arguments); }
                else if (prefix, suffix.as_ref()) == ('z', "p") { self.start_magit_stash_pop(); }
                else if matches!(prefix, 'P' | 'F' | 'f') && matches!(suffix.as_ref(), "u" | "p" | "a") { self.start_magit_remote(prefix, suffix.as_ref(), arguments); }
                else if prefix == 'r' && matches!(suffix.as_ref(), "u" | "p") { self.start_magit_rebase(suffix.as_ref(), arguments); }
                else if (prefix, suffix.as_ref()) == ('r', "i") { self.start_magit_interactive_select(arguments); }
                else if (prefix, suffix.as_ref()) == ('r', "e") { self.start_magit_rebase_elsewhere(arguments); }
                else if prefix == 'r' && matches!(suffix.as_ref(), "a" | "s" | "r") { self.start_magit_rebase_sequencer(suffix.as_ref()); }
                else if prefix == 'V' && matches!(suffix.as_ref(), "V" | "s" | "a") && self.state.borrow().magit_status.as_ref().is_some_and(|session| !session.data.outputs.get("revert-head").map(String::as_str).unwrap_or_default().trim().is_empty()) { self.start_magit_revert_sequencer(suffix.as_ref()); }
                else if (prefix, suffix.as_ref()) == ('V', "V") { self.start_magit_revert_commit(arguments, false); }
                else if (prefix, suffix.as_ref()) == ('V', "v") { self.start_magit_revert_commit(arguments, true); }
                else if prefix == 'i' && matches!(suffix.as_ref(), "t" | "p") { self.start_magit_ignore(suffix.as_ref()); }
            }
            crate::transient::KeyResult::Pending | crate::transient::KeyResult::Unbound => {}
        }
        true
    }

    /// Replaces the environment Git commands start from, like setting `process-environment`.
    pub fn set_process_environment(&mut self, environment: Vec<(std::ffi::OsString, std::ffi::OsString)>) {
        self.state.borrow_mut().process_environment = Some(environment);
    }

    /// The open transient popup's text and face runs, if a popup is displayed.
    pub fn transient_popup(&self) -> Option<(String, Vec<crate::transient::FaceRun>)> {
        self.state.borrow().transient.as_ref().map(|session| session.active.render_with_faces())
    }

    fn start_magit_transient(&mut self, key: char) {
        if key == 'r' && self.state.borrow().magit_status.as_ref().is_some_and(|session| !session.data.outputs.get("rebase-patch").map(String::as_str).unwrap_or_default().is_empty()) {
            self.open_magit_transient(crate::transient::rebase_in_progress_menu());
            return;
        }
        if key == 'V' && self.state.borrow().magit_status.as_ref().is_some_and(|session| !session.data.outputs.get("revert-head").map(String::as_str).unwrap_or_default().trim().is_empty()) {
            self.open_magit_transient(crate::transient::revert_in_progress_menu());
            return;
        }
        if matches!(key, 'P' | 'F' | 'f' | 'b' | 'r') { self.start_magit_remote_context(key); return; }
        if let Some(menu) = crate::transient::menu(key) { self.open_magit_transient(menu); }
    }

    fn start_magit_remote_context(&mut self, key: char) {
        let Some((repository, branch)) = self.state.borrow().magit_status.as_ref().map(|session| {
            (session.repository.clone(), session.data.branch_and_upstream().0)
        }) else { self.command_error("No Magit status".into()); return; };
        let (request_id, commands) = {
            let mut state = self.state.borrow_mut();
            let request_id = state.next_magit_request_id; state.next_magit_request_id += 1;
            let commands = vec![
                ("description", vec!["config".into(), "--get".into(), format!("branch.{branch}.description")]),
                ("rebase", vec!["config".into(), "--get".into(), format!("branch.{branch}.rebase")]),
                ("pull-rebase", vec!["config".into(), "--get".into(), "pull.rebase".into()]),
                ("push-remote", vec!["config".into(), "--get".into(), format!("branch.{branch}.pushRemote")]),
                ("push-default", vec!["config".into(), "--get".into(), "remote.pushDefault".into()]),
                ("remote", vec!["config".into(), "--get".into(), format!("branch.{branch}.remote")]),
                ("merge", vec!["config".into(), "--get".into(), format!("branch.{branch}.merge")]),
                ("remotes", vec!["remote".into()]),
            ];
            state.magit_remote_context = Some(MagitRemoteContext { request_id, repository: repository.clone(), key, branch: branch.clone(), pending: commands.len(), values: HashMap::new(), queued_keys: Vec::new() });
            (request_id, commands)
        };
        for (name, args) in commands {
            let command = GitCommand::new(&repository, args, crate::git::GitCommandKind::Read)
                .with_request_id(request_id).with_tag(format!("magit-remote-context:{name}"));
            let _ = self.run_git(command);
        }
    }

    fn open_magit_transient(&mut self, menu: crate::transient::Menu) {
        let mut state = self.state.borrow_mut();
        if state.transient.is_some() {
            return;
        }
        let saved_windows = state.windows.clone();
        let buffer_name = " *transient*".to_owned();
        let (width, height) = state.frame_size;
        if state
            .windows
            .split_selected(Axis::Horizontal, width, height)
            .is_err()
        {
            return;
        }
        // The popup window shows exactly its text (no mode line in a terminal frame); the
        // window above keeps at least four lines (window-min-height plus its mode line).
        let popup_lines = crate::transient::Active::new(menu.clone()).height();
        let current = state.windows.snapshots(width, height).iter().map(|window| window.edges[1]).max().unwrap_or(1);
        let desired = height.saturating_sub(popup_lines).max(1 + 4);
        let _ = state.windows.resize_boundary(Axis::Horizontal, current, desired, width, height);
        state.windows.other_window();
        let buffer = state.buffers.get_or_create(&buffer_name);
        buffer.set_mode_name("transient-mode");
        buffer.set_read_only(false);
        let size = buffer.size();
        let _ = buffer.delete_range(0, size);
        let active = crate::transient::Active::new(menu);
        buffer.insert_str(&active.render());
        buffer.set_read_only(true);
        state.windows.set_selected_buffer(&buffer_name, 0);
        state.windows.other_window();
        state.transient = Some(TransientSession {
            active,
            saved_windows,
            buffer_name,
        });
    }

    fn redraw_magit_transient(&mut self) {
        let mut state = self.state.borrow_mut();
        let Some(session) = state.transient.as_ref() else {
            return;
        };
        let contents = session.active.render();
        let name = session.buffer_name.clone();
        let buffer = state
            .buffers
            .get_mut(&name)
            .expect("transient buffer exists");
        buffer.set_read_only(false);
        let size = buffer.size();
        let _ = buffer.delete_range(0, size);
        buffer.insert_str(&contents);
        buffer.set_read_only(true);
    }

    fn close_magit_transient(&mut self) -> Vec<String> {
        let mut state = self.state.borrow_mut();
        let Some(session) = state.transient.take() else {
            return Vec::new();
        };
        let arguments = session
            .active
            .arguments()
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect();
        state.windows.restore(session.saved_windows);
        let selected = state.windows.selected_buffer().to_owned();
        let _ = state.buffers.switch_to(&selected);
        state.buffers.remove_noncurrent(&session.buffer_name);
        arguments
    }

    /// Starts a Git mutation whose `GIT_EDITOR` must be mediated by the editor, like
    /// with-editor.  The one session type deliberately serves commits, rebase continuation,
    /// and later editor-backed sequencer actions.
    fn start_magit_waiting_editor(&mut self, repository: PathBuf, command: Vec<String>, tag: &str) {
        if self.state.borrow().magit_editor.is_some() { self.state.borrow_mut().echo_message = "Git is busy".into(); return; }
        let operation_id = self.next_magit_operation_id();
        static NEXT_SESSION: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let session = NEXT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let channel = std::env::temp_dir().join(format!("omashu-emacs-editor-{}-{session}", std::process::id()));
        if let Err(error) = fs::create_dir_all(&channel) { self.command_error(error.to_string()); return; }
        let editor = String::from("sh -c 'rm -f \"$OMASHU_EMACS_EDITOR_CHANNEL/done\" \"$OMASHU_EMACS_EDITOR_CHANNEL/ready\"; printf %s \"$1\" > \"$OMASHU_EMACS_EDITOR_CHANNEL/ready\"; \
            while [ ! -e \"$OMASHU_EMACS_EDITOR_CHANNEL/done\" ]; do sleep 0.02; kill -0 \"$OMASHU_EMACS_PID\" 2>/dev/null || exit 1; done; \
            exit \"$(cat \"$OMASHU_EMACS_EDITOR_CHANNEL/done\")\"' omashu-emacs-editor");
        let mut environment: Vec<(std::ffi::OsString, std::ffi::OsString)> = self.process_environment_for(&repository).into_iter()
            .filter(|(name, _)| name != "GIT_EDITOR" && name != "GIT_SEQUENCE_EDITOR" && name != "OMASHU_EMACS_EDITOR_CHANNEL" && name != "OMASHU_EMACS_PID").collect();
        environment.push(("GIT_EDITOR".into(), editor.clone().into()));
        environment.push(("GIT_SEQUENCE_EDITOR".into(), editor.into()));
        environment.push(("OMASHU_EMACS_EDITOR_CHANNEL".into(), channel.clone().into()));
        environment.push(("OMASHU_EMACS_PID".into(), std::process::id().to_string().into()));
        let saved_windows = self.state.borrow().windows.clone();
        let waiting_editor = MagitWaitingEditorSession { repository: repository.clone(), saved_windows, channel: channel.clone(), tag: tag.into(), operation_id, file: None, outcome: None };
        if let Err(error) = self.begin_git_workflow(GitCommand::new(repository.clone(), command, crate::git::GitCommandKind::Mutation).with_environment(environment).with_tag(tag), operation_id) {
            let _ = fs::remove_dir_all(channel);
            self.command_error(error);
            return;
        }
        self.state.borrow_mut().magit_editor = Some(waiting_editor);
    }

    fn start_magit_commit(&mut self, arguments: Vec<String>) {
        let repository = self.state.borrow().magit_status.as_ref().map(|session| session.repository.clone()).unwrap_or_else(|| self.current_directory());
        let mut command = vec!["commit".to_owned()];
        command.extend(arguments);
        self.start_magit_waiting_editor(repository, command, "magit-commit");
    }

    /// Opens COMMIT_EDITMSG once Git's waiting editor announced it.  Returns true when it opened.
    fn open_ready_magit_editor(&mut self) -> bool {
        let ready = {
            let state = self.state.borrow();
            let Some(session) = state.magit_editor.as_ref().filter(|session| session.file.is_none() && session.outcome.is_none()) else { return false; };
            let Ok(path) = fs::read_to_string(session.channel.join("ready")) else { return false; };
            if path.is_empty() { return false; }
            session.repository.join(path)
        };
        let Ok(mut template) = fs::read_to_string(&ready) else { return false; };
        if ready.file_name().is_some_and(|name| name == "git-rebase-todo") { return self.open_magit_rebase_todo(ready, template); }
        // git-commit-ensure-comment-gap: an initial empty line before a comment gets a second one,
        // so typed text is not tacked onto the comment.
        if template.starts_with("\n#") { template.insert(0, '\n'); }
        let mut state = self.state.borrow_mut();
        let session = state.magit_editor.as_ref().expect("waiting editor session");
        let repository = session.repository.clone();
        let (width, height) = state.frame_size;
        // `with-editor' splits while the mini-window still has its baseline
        // height.  git-commit-mode's wrapping usage message then grows it,
        // taking rows from the bottom window rather than rescaling this split.
        let _ = state.windows.split_selected(Axis::Horizontal, width, height);
        state.echo_message = "Type C-c C-c to finish, C-c C-k to cancel, and M-p and M-n to recover older messages".into();
        // Rebase continuations use the same selected-window halving rule as
        // commit and revert editors.  Echo-area growth is applied later when
        // layouts are rendered, shrinking only the bottom window.
        let commit = state.buffers.get_or_create("COMMIT_EDITMSG");
        commit.set_mode_name("git-commit-mode");
        commit.set_default_directory(Some(repository.clone()));
        commit.set_read_only(false);
        let size = commit.size();
        let _ = commit.delete_range(0, size);
        commit.insert_str(&template);
        let _ = commit.set_point(0);
        state.windows.set_selected_buffer("COMMIT_EDITMSG", 0);
        // magit-commit-diff shows what is being committed beside the message (filled by T8).
        let diff_name = format!("magit-diff: {}", repository.file_name().unwrap_or_default().to_string_lossy());
        let diff = state.buffers.get_or_create(&diff_name);
        diff.set_mode_name("magit-diff-mode");
        diff.set_read_only(true);
        state.windows.other_window();
        state.windows.set_selected_buffer(&diff_name, 0);
        state.windows.other_window();
        let _ = state.buffers.switch_to("COMMIT_EDITMSG");
        state.magit_editor.as_mut().expect("waiting editor session").file = Some(ready);
        drop(state);
        self.bind_in_mode("git-commit-mode", "C-c C-c", "magit-commit-finish").expect("static commit binding valid");
        self.bind_in_mode("git-commit-mode", "C-c C-k", "magit-commit-cancel").expect("static commit binding valid");
        // `magit-commit-diff`: fill the existing lower window asynchronously,
        // using the same stat-plus-patch rendering as `d d`.
        let command = GitCommand::new(&repository, vec!["-c".into(), "core.quotepath=false".into(), "diff".into(), "--cached".into(), "--no-ext-diff".into(), "--stat".into(), "--unified=3".into()], crate::git::GitCommandKind::Read)
            .with_tag("magit-commit-diff");
        if let Err(error) = self.run_git(command) { self.state.borrow_mut().echo_message = error; }
        true
    }

    fn open_magit_rebase_todo(&mut self, ready: PathBuf, template: String) -> bool {
        let template = git_rebase_mode_keybindings(template);
        let mut state = self.state.borrow_mut();
        let repository = state.magit_editor.as_ref().expect("waiting editor session").repository.clone();
        let todo = state.buffers.get_or_create("git-rebase-todo");
        todo.set_mode_name("Git Rebase"); todo.set_default_directory(Some(repository)); todo.set_read_only(false);
        let size = todo.size(); let _ = todo.delete_range(0, size); todo.insert_str(&template); let _ = todo.set_point(0);
        state.windows.set_selected_buffer("git-rebase-todo", 0); let _ = state.buffers.switch_to("git-rebase-todo");
        state.magit_editor.as_mut().expect("waiting editor session").file = Some(ready);
        drop(state);
        for (keys, command) in [("M-n", "git-rebase-move-down"), ("M-p", "git-rebase-move-up"), ("n", "git-rebase-next-line"), ("p", "git-rebase-pick"), ("r", "git-rebase-reword"), ("e", "git-rebase-edit"), ("s", "git-rebase-squash"), ("f", "git-rebase-fixup"), ("k", "git-rebase-kill"), ("C-c C-c", "git-rebase-finish"), ("C-c C-k", "git-rebase-cancel")] { self.bind_in_mode("Git Rebase", keys, command).expect("static rebase binding valid"); }
        true
    }

    fn git_rebase_line(&self) -> Option<(usize, usize)> { let buffer = self.buffer(); let point = buffer.point_char_index(); Some((buffer.line_beginning_at(point).ok()?, buffer.line_end_at(point).ok()?)) }
    fn git_rebase_move(&mut self, down: bool) {
        let Some((start, end)) = self.git_rebase_line() else { return; }; let mut state = self.state.borrow_mut(); let buffer = state.buffers.current_mut();
        let next_end = buffer.line_end_at(end.saturating_add(1)).ok(); let previous_start = start.checked_sub(1).and_then(|at| buffer.line_beginning_at(at).ok());
        if down { let Some(next_end) = next_end else { return; }; let line = buffer.contents().chars().skip(start).take(end + 1 - start).collect::<String>(); let next = buffer.contents().chars().skip(end + 1).take(next_end + 1 - (end + 1)).collect::<String>(); let _ = buffer.delete_range(start, next_end + 1); buffer.insert_str(&format!("{next}{line}")); let _ = buffer.set_point(start + next.chars().count()); }
        else { let Some(previous_start) = previous_start else { return; }; let previous = buffer.contents().chars().skip(previous_start).take(start - previous_start).collect::<String>(); let line = buffer.contents().chars().skip(start).take(end + 1 - start).collect::<String>(); let _ = buffer.delete_range(previous_start, end + 1); buffer.insert_str(&format!("{line}{previous}")); let _ = buffer.set_point(previous_start); }
        let point = buffer.point_char_index(); state.windows.save_selected_point(point);
    }
    fn git_rebase_next_line(&mut self) {
        let Some((_, end)) = self.git_rebase_line() else { return; };
        let mut state = self.state.borrow_mut();
        let point = {
            let buffer = state.buffers.current_mut();
            let _ = buffer.set_point((end + 1).min(buffer.size()));
            buffer.point_char_index()
        };
        state.windows.save_selected_point(point);
    }

    fn git_rebase_set_action(&mut self, action: &str) {
        let Some((start, end)) = self.git_rebase_line() else { return; }; let mut state = self.state.borrow_mut(); let buffer = state.buffers.current_mut(); let line = buffer.contents().chars().skip(start).take(end - start).collect::<String>(); if line.starts_with('#') { return; }
        let Some((_, rest)) = line.split_once(' ') else { return; }; let replacement = format!("{action} {rest}"); let _ = buffer.delete_range(start, end); buffer.insert_str(&replacement); let _ = buffer.set_point((start + replacement.chars().count() + 1).min(buffer.size())); let point = buffer.point_char_index(); state.windows.save_selected_point(point);
    }
    fn git_rebase_kill(&mut self) {
        let Some((start, end)) = self.git_rebase_line() else { return; };
        let mut state = self.state.borrow_mut();
        let buffer = state.buffers.current_mut();
        let line = buffer.contents().chars().skip(start).take(end - start).collect::<String>();
        let action = line.strip_prefix("# ").unwrap_or(&line).split_once(' ').map(|(action, _)| action);
        if !matches!(action, Some("pick" | "reword" | "edit" | "squash" | "fixup" | "drop")) { return; }
        if line.starts_with("# ") { let _ = buffer.delete_range(start, start + 2); }
        else { buffer.insert_str("# "); let _ = buffer.set_point(start + 2); }
        let point = buffer.point_char_index();
        state.windows.save_selected_point(point);
    }

    /// Releases Git's waiting editor with `status` and restores the invoking windows.
    fn release_magit_editor(&mut self, status: i32) {
        let mut state = self.state.borrow_mut();
        let Some((file, channel, saved_windows, repository)) = state.magit_editor.as_ref().filter(|session| session.outcome.is_none())
            .and_then(|session| session.file.clone().map(|file| (file, session.channel.clone(), session.saved_windows.clone(), session.repository.clone())))
        else { return; };
        if status == 0 {
            let buffer_name = if file.file_name().is_some_and(|name| name == "git-rebase-todo") { "git-rebase-todo" } else { "COMMIT_EDITMSG" };
            let message = state.buffers.get(buffer_name).map(|buffer| buffer.contents()).unwrap_or_default();
            if let Err(error) = fs::write(&file, message) { drop(state); self.command_error(error.to_string()); return; }
        }
        let todo = file.file_name().is_some_and(|name| name == "git-rebase-todo");
        let session = state.magit_editor.as_mut().expect("waiting editor session");
        if todo {
            session.file = None;
            if status != 0 { session.outcome = Some(status); }
        } else { session.outcome = Some(status); }
        // Consume this editor announcement before waking the waiting script;
        // an interactive rebase can immediately announce COMMIT_EDITMSG next.
        let _ = fs::write(channel.join("ready"), "");
        let _ = fs::write(channel.join("done"), status.to_string());
        state.windows.restore(saved_windows);
        let selected = state.windows.selected_buffer().to_owned();
        let _ = state.buffers.switch_to(&selected);
        if todo { state.buffers.remove_noncurrent("git-rebase-todo"); } else { state.buffers.remove_noncurrent("COMMIT_EDITMSG"); }
        state.buffers.remove_noncurrent(&format!("magit-diff: {}", repository.file_name().unwrap_or_default().to_string_lossy()));
    }

    fn cancel_magit_commit(&mut self) {
        self.release_magit_editor(1);
        self.state.borrow_mut().echo_message = "Commit canceled".into();
    }

    fn finish_magit_commit(&mut self) { self.release_magit_editor(0); }

    /// Opens a full-frame status buffer immediately, then fills it as independent Git reads finish.
    fn start_magit_status(&mut self) {
        for (keys, command) in [("n", "magit-section-forward"), ("p", "magit-section-backward"), ("TAB", "magit-section-toggle"), ("RET", "magit-visit-thing"), ("g", "magit-refresh"), ("q", "magit-quit-session"), ("s", "magit-stage"), ("u", "magit-unstage"), ("k", "magit-discard"), ("c", "magit-commit"), ("P", "magit-push"), ("F", "magit-pull"), ("f", "magit-fetch"), ("l", "magit-log"), ("d", "magit-diff"), ("b", "magit-branch"), ("z", "magit-stash"), ("r", "magit-rebase"), ("V", "magit-revert"), ("i", "magit-ignore")] {
            self.bind_in_mode("magit-status-mode", keys, command).expect("static Magit section binding is valid");
        }
        let repository = self.current_directory();
        let name = format!("magit: {}", repository.file_name().unwrap_or_default().to_string_lossy());
        let request_id;
        {
            let mut state = self.state.borrow_mut();
            request_id = state.next_magit_request_id;
            state.next_magit_request_id += 1;
            let reset_point = std::mem::take(&mut state.reset_magit_status_point);
            let refreshing = state.magit_status.as_ref().is_some_and(|session| session.repository == repository && session.buffer_name == name);
            if refreshing {
                let point = state.buffers.current().point_char_index();
                let contents = state.buffers.current().contents().to_owned();
                let session = state.magit_status.as_mut().expect("active Magit status session");
                session.point_before_refresh = session.document.as_ref().and_then(|document| document.capture_position(point, &contents));
                session.request_id = request_id;
                session.pending = MAGIT_STATUS_READS.len();
                session.data = crate::magit::StatusData::default();
                session.reset_point = reset_point;
            } else {
                let current_point = state.buffers.current().point_char_index();
                state.windows.save_selected_point(current_point);
                let saved_windows = state.windows.clone();
                let buffer = state.buffers.get_or_create(&name);
                buffer.set_mode_name("magit-status-mode");
                buffer.set_default_directory(Some(repository.clone()));
                buffer.set_read_only(false);
                let size = buffer.size();
                let _ = buffer.delete_range(0, size);
                buffer.insert_str("Loading status...\n");
                buffer.set_read_only(true);
                state.buffers.switch_to(&name);
                state.windows.set_selected_buffer(&name, 0);
                state.windows.delete_other_windows();
                state.magit_status = Some(MagitStatusSession {
                    repository: repository.clone(), buffer_name: name, saved_windows,
                    request_id, pending: MAGIT_STATUS_READS.len(), data: crate::magit::StatusData::default(), document: None, faces: Vec::new(), point_before_refresh: None, reset_point,
                });
            }
        }
        for (key, arguments) in MAGIT_STATUS_READS {
            let arguments = arguments.iter().map(|argument| (*argument).to_owned()).collect();
            let mut command = GitCommand::new(&repository, arguments, crate::git::GitCommandKind::Read)
                .with_request_id(request_id).with_tag(format!("magit-status:{key}"));
            if let Some(environment) = self.state.borrow().process_environment.clone() { command = command.with_environment(environment); }
            if let Err(error) = self.run_git(command) {
                self.state.borrow_mut().echo_message = error;
            }
        }
    }

    /// Starts `magit-log-current` after the log transient closes.  The process is a read,
    /// so it runs concurrently with the UI and installs its document only on completion.
    fn start_magit_log(&mut self, arguments: Vec<String>) {
        for (keys, command) in [("n", "magit-section-forward"), ("p", "magit-section-backward"), ("RET", "magit-visit-thing"), ("q", "magit-quit-session"), ("V", "magit-revert")] {
            self.bind_in_mode("magit-log-mode", keys, command).expect("static Magit log binding is valid");
        }
        let repository = self.state.borrow().magit_status.as_ref().map(|session| session.repository.clone()).unwrap_or_else(|| self.current_directory());
        let name = format!("magit-log: {}", repository.file_name().unwrap_or_default().to_string_lossy());
        let request_id = {
            let mut state = self.state.borrow_mut();
            let request_id = state.next_magit_request_id;
            state.next_magit_request_id += 1;
            let point = state.buffers.current().point_char_index();
            let refreshing = state.magit_log.as_ref().is_some_and(|session| session.repository == repository && session.buffer_name == name);
            if refreshing {
                let selected_commit = state.magit_log.as_ref().and_then(|session| session.point_before_refresh.clone().or_else(|| session.document.as_ref()
                    .and_then(|document| document.section_at(point))
                    .filter(|section| section.section_type == "commit")
                    .map(|section| section.value.clone())));
                let session = state.magit_log.as_mut().expect("active Magit log session");
                session.request_id = request_id;
                session.document = None;
                session.point_before_refresh = selected_commit;
                session.faces.clear();
            } else {
                state.windows.save_selected_point(point);
                let saved_windows = state.windows.clone();
                let buffer = state.buffers.get_or_create(&name);
                buffer.set_mode_name("magit-log-mode");
                buffer.set_default_directory(Some(repository.clone()));
                buffer.set_read_only(false);
                let size = buffer.size();
                let _ = buffer.delete_range(0, size);
                buffer.insert_str("Loading log...\n");
                buffer.set_read_only(true);
                state.buffers.switch_to(&name);
                state.windows.set_selected_buffer(&name, 0);
                state.windows.delete_other_windows();
                state.magit_log = Some(MagitLogSession { repository: repository.clone(), buffer_name: name, saved_windows, request_id, document: None, point_before_refresh: None, faces: Vec::new() });
            }
            request_id
        };
        let mut command = vec!["log".into(), "--format=%h%x0c%D%x0c%aN%x0c%at%x0c%s".into()];
        command.extend(arguments.into_iter().map(|argument| if argument == "--decorate" { "--decorate=full".into() } else { argument }));
        command.extend(["--use-mailmap".into(), "--no-prefix".into(), "HEAD".into(), "--".into()]);
        let environment = self.state.borrow().process_environment.clone();
        let mut git = GitCommand::new(&repository, command, crate::git::GitCommandKind::Read)
            .with_request_id(request_id).with_tag("magit-log");
        if let Some(environment) = environment { git = git.with_environment(environment); }
        if let Err(error) = self.run_git(git) { self.state.borrow_mut().echo_message = error; }
    }

    /// Opens the `magit-diff-dwim` worktree diff below status.  Git runs through the
    /// asynchronous read layer; `RevisionData` supplies the shared stat and patch renderer.
    fn start_magit_diff(&mut self, arguments: Vec<String>) {
        for (keys, command) in [("n", "magit-section-forward"), ("p", "magit-section-backward"), ("RET", "magit-visit-thing"), ("q", "magit-quit-session")] {
            self.bind_in_mode("magit-diff-mode", keys, command).expect("static Magit diff binding is valid");
        }
        let repository = self.state.borrow().magit_status.as_ref().map(|session| session.repository.clone()).unwrap_or_else(|| self.current_directory());
        let name = format!("magit-diff: {}", repository.file_name().unwrap_or_default().to_string_lossy());
        let request_id = {
            let mut state = self.state.borrow_mut();
            let request_id = state.next_magit_request_id; state.next_magit_request_id += 1;
            let (width, height) = state.frame_size;
            let point = state.buffers.current().point_char_index();
            state.windows.save_selected_point(point);
            let saved_windows = state.windows.clone();
            let _ = state.windows.split_selected(Axis::Horizontal, width, height);
            state.windows.other_window();
            let buffer = state.buffers.get_or_create(&name);
            buffer.set_mode_name("magit-diff-mode"); buffer.set_default_directory(Some(repository.clone())); buffer.set_read_only(false);
            let size = buffer.size(); let _ = buffer.delete_range(0, size); buffer.insert_str("Loading diff...\n"); buffer.set_read_only(true);
            state.buffers.switch_to(&name); state.windows.set_selected_buffer(&name, 0);
            state.magit_diff = Some(MagitDiffSession { repository: repository.clone(), buffer_name: name, saved_windows, request_id, document: None, faces: Vec::new() });
            request_id
        };
        let mut command = vec!["-c".into(), "core.quotepath=false".into(), "diff".into()];
        command.extend(arguments);
        command.push("--unified=3".into());
        let mut git = GitCommand::new(&repository, command, crate::git::GitCommandKind::Read).with_request_id(request_id).with_tag("magit-diff");
        if let Some(environment) = self.state.borrow().process_environment.clone() { git = git.with_environment(environment); }
        if let Err(error) = self.run_git(git) { self.state.borrow_mut().echo_message = error; }
    }

    /// Opens the shared per-repository revision buffer and gathers every component through
    /// independent read processes, just as Magit's section inserters do.
    fn start_magit_revision(&mut self, repository: PathBuf, revision: String) {
        self.bind_in_mode("magit-revision-mode", "q", "magit-quit-session")
            .expect("static Magit revision binding is valid");
        let name = format!("magit-revision: {}", repository.file_name().unwrap_or_default().to_string_lossy());
        let request_id = {
            let mut state = self.state.borrow_mut();
            let request_id = state.next_magit_request_id;
            state.next_magit_request_id += 1;
            let (width, height) = state.frame_size;
            let point = state.buffers.current().point_char_index();
            state.windows.save_selected_point(point);
            let saved_windows = state.windows.clone();
            let _ = state.windows.split_selected(Axis::Horizontal, width, height);
            state.windows.other_window();
            let buffer = state.buffers.get_or_create(&name);
            buffer.set_mode_name("magit-revision-mode");
            buffer.set_default_directory(Some(repository.clone()));
            buffer.set_read_only(false);
            let size = buffer.size();
            let _ = buffer.delete_range(0, size);
            buffer.insert_str("Loading revision...\n");
            buffer.set_read_only(true);
            state.buffers.switch_to(&name);
            state.windows.set_selected_buffer(&name, 0);
            state.magit_revision = Some(MagitRevisionSession { repository: repository.clone(), buffer_name: name, saved_windows, request_id, pending: 3, data: crate::magit::RevisionData { stat_width: width, ..Default::default() }, document: None, faces: Vec::new() });
            request_id
        };
        for (part, arguments) in [
            ("headers", vec!["show".into(), "-s".into(), "--format=%H%x1f%aN <%aE>%x1f%ad%x1f%cN <%cE>%x1f%cd%x1f%B".into(), revision.clone()]),
            ("contained", vec!["branch".into(), "--contains".into(), revision.clone()]),
            // Magit's diffstat is constrained to the revision window width; make Git
            // compute that layout rather than padding names in the renderer.
            ("diff", vec!["-c".into(), "core.quotepath=false".into(), "show".into(), "-p".into(), "--format=".into(), "--stat".into(), "--numstat".into(), format!("--stat-width={}", self.state.borrow().frame_size.0), "--no-prefix".into(), revision.clone()]),
        ] {
            let mut command = GitCommand::new(&repository, arguments, crate::git::GitCommandKind::Read).with_request_id(request_id).with_tag(format!("magit-revision:{part}"));
            if let Some(environment) = self.state.borrow().process_environment.clone() { command = command.with_environment(environment); }
            if let Err(error) = self.run_git(command) { self.state.borrow_mut().echo_message = error; }
        }
    }

    fn magit_move_section(&mut self, forward: bool) {
        let result = {
            let state = self.state.borrow();
            let point = state.buffers.current().point_char_index();
            state.magit_status.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name).and_then(|session| session.document.as_ref())
                .or_else(|| state.magit_log.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name).and_then(|session| session.document.as_ref()))
                .or_else(|| state.magit_diff.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name).and_then(|session| session.document.as_ref()))
                .ok_or("No section").and_then(|document| if forward { document.forward(point) } else { document.backward(point) })
        };
        match result {
            Ok(point) => {
                let mut state = self.state.borrow_mut();
                let _ = state.buffers.current_mut().set_point(point);
                state.windows.save_selected_point(point);
            }
            Err(error) => self.command_error(error.into()),
        }
    }

    fn magit_toggle_section(&mut self) {
        let update = {
            let mut state = self.state.borrow_mut();
            let point = state.buffers.current().point_char_index();
            let session = state.magit_status.as_mut();
            session.and_then(|session| session.document.as_mut().and_then(|document| {
                let (contents, point) = document.toggle_and_render(point)?;
                session.faces = document.faces();
                Some((contents, point))
            }))
        };
        let Some((contents, point)) = update else { self.command_error("No section".into()); return; };
        let mut state = self.state.borrow_mut();
        let buffer = state.buffers.current_mut();
        buffer.set_read_only(false);
        let size = buffer.size();
        let _ = buffer.delete_range(0, size);
        buffer.insert_str(&contents);
        buffer.set_read_only(true);
        let _ = buffer.set_point(point);
        state.windows.save_selected_point(point);
    }

    fn magit_visit_thing(&mut self) {
        let commit = {
            let state = self.state.borrow();
            let point = state.buffers.current().point_char_index();
            state.magit_log.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name)
                .and_then(|session| session.document.as_ref().and_then(|document| document.section_at(point))
                    .filter(|section| section.section_type == "commit").map(|section| (session.repository.clone(), section.value.clone())))
        };
        if let Some((repository, revision)) = commit { self.start_magit_revision(repository, revision); return; }
        let target = (|| {
            let state = self.state.borrow();
            let point = state.buffers.current().point_char_index();
            let session = state.magit_status.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name)
                .map(|session| (&session.repository, session.document.as_ref()))
                .or_else(|| state.magit_diff.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name)
                    .map(|session| (&session.repository, session.document.as_ref())))
                .ok_or("No Magit section")?;
            let document = session.1.ok_or("No section")?;
            let file = document.file_at(point).ok_or("No file at point")?;
            Ok::<_, &str>((session.0.clone(), file.value.clone(), magit_hunk_line(state.buffers.current().contents(), point)))
        })();
        let (repository, file, line) = match target { Ok(target) => target, Err(error) => { self.command_error(error.into()); return; } };
        let path = repository.join(file);
        let mut state = self.state.borrow_mut();
        match state.buffers.find_file(&path) {
            Ok(buffer) => {
                let point = line.map(|line| line_offset(buffer.contents(), line)).unwrap_or_else(|| buffer.size());
                let _ = buffer.set_point(point);
                let name = buffer.name().to_owned();
                state.windows.set_selected_buffer(name, point);
            }
            Err(error) => state.last_command_error = Some(error.to_string()),
        }
    }

    fn magit_change_at_point(&self) -> Result<(PathBuf, String, String, Option<String>), String> {
        let state = self.state.borrow();
        let point = state.buffers.current().point_char_index();
        let session = state.magit_status.as_ref().ok_or("No Magit status")?;
        let document = session.document.as_ref().ok_or("No section")?;
        let (change, file, patch) = document.change_at(point).ok_or("No file at point")?;
        Ok((session.repository.clone(), change.to_owned(), file.value.clone(), patch.map(str::to_owned)))
    }

    fn run_magit_mutation(&mut self, repository: PathBuf, arguments: Vec<String>, stdin: Option<String>) {
        let mut command = GitCommand::new(repository, arguments, crate::git::GitCommandKind::Mutation).with_tag("magit-mutation");
        if let Some(stdin) = stdin { command = command.with_stdin(stdin); }
        if let Err(error) = self.run_git(command) { self.state.borrow_mut().echo_message = error; }
    }

    /// Reads the candidates Magit supplies to a completing prompt before opening Ivy.
    fn start_magit_completion(&mut self, repository: PathBuf, kind: MagitCompletionKind, arguments: Vec<String>) {
        let request_id = {
            let mut state = self.state.borrow_mut();
            let request_id = state.next_magit_request_id;
            state.next_magit_request_id += 1;
            state.magit_completion = Some(MagitCompletionSession { request_id, repository: repository.clone(), kind });
            request_id
        };
        let mut command = GitCommand::new(repository, arguments, crate::git::GitCommandKind::Read)
            .with_request_id(request_id).with_tag("magit-completion");
        if let Some(environment) = self.state.borrow().process_environment.clone() { command = command.with_environment(environment); }
        if let Err(error) = self.run_git(command) { self.state.borrow_mut().echo_message = error; }
    }

    /// Prompts for Magit's other branch-or-commit candidates, excluding HEAD.
    fn start_magit_checkout(&mut self, arguments: Vec<String>) {
        let Some((repository, default)) = self.state.borrow().magit_status.as_ref().map(|session| {
            (session.repository.clone(), session.data.previous_branch())
        }) else { self.command_error("No Magit status".into()); return; };
        let Some(default) = default.or_else(|| previous_branch_from_reflog(&repository)) else { self.command_error("No branch to checkout".into()); return; };
        self.start_magit_completion(repository, MagitCompletionKind::Checkout { arguments, default }, vec!["for-each-ref".into(), "--format=%(refname:short)".into(), "refs/heads".into(), "refs/remotes".into(), "refs/tags".into()]);
    }

    /// Implements `magit-branch-and-checkout`: asynchronously read Magit's starting
    /// points, then request the (plain) new branch name.
    fn start_magit_branch_and_checkout(&mut self, arguments: Vec<String>) {
        let Some((repository, default)) = self.state.borrow().magit_status.as_ref().map(|session| {
            (session.repository.clone(), session.data.branch_and_upstream().0)
        }) else { self.command_error("No Magit status".into()); return; };
        self.start_magit_completion(repository, MagitCompletionKind::StartingPoint { arguments, default }, vec!["for-each-ref".into(), "--format=%(refname:short)".into(), "refs/heads".into(), "refs/remotes".into(), "refs/tags".into()]);
    }

    /// Prompts for the new branch and begins Magit's spin-off/spin-out workflow.
    fn start_magit_branch_spin(&mut self, checkout: bool) {
        let Some((repository, current, upstream)) = self.state.borrow().magit_status.as_ref().map(|session| {
            let (current, upstream) = session.data.branch_and_upstream();
            // `magit-get-current-branch` is nil on detached HEAD; that takes
            // the final cond-let branches and must not be passed as a revision.
            let current = if !current.starts_with("HEAD") { current } else { String::new() };
            (session.repository.clone(), current, (!upstream.is_empty()).then_some(upstream))
        }) else { self.command_error("No Magit status".into()); return; };
        let prompt = if checkout { "Spin off branch: " } else { "Spin out branch: " };
        self.start_minibuffer(prompt.into(), MinibufferKind::String, MinibufferCallback::Rust(Box::new(move |editor, answer| {
            // C-g is a quit, not an empty branch name.  RET on an empty prompt
            // still supplies Some("") and retains Magit's ordinary validation.
            let Some(branch) = answer else { return; };
            let operation_id = editor.next_magit_operation_id();
            let session = MagitSpinSession { repository: repository.clone(), current, branch: branch.clone(), checkout, notice: None, upstream, base: None, phase: MagitSpinPhase::CheckExisting, operation_id };
            let mut command = GitCommand::new(repository.clone(), vec!["show-ref".into(), "--verify".into(), "--quiet".into(), format!("refs/heads/{branch}")], crate::git::GitCommandKind::Mutation).with_tag("magit-spin");
            if let Some(environment) = editor.state.borrow().process_environment.clone() { command = command.with_environment(environment); }
            if let Err(error) = editor.begin_git_workflow(command, operation_id) { editor.state.borrow_mut().echo_message = error; return; }
            editor.state.borrow_mut().magit_spin = Some(session);
        })));
    }

    /// Runs one serialized phase of Magit's branch spin workflow.
    fn run_magit_spin_command(&mut self, repository: PathBuf, arguments: Vec<String>, tag: &'static str, operation_id: u64) {
        let mut command = GitCommand::new(repository, arguments, crate::git::GitCommandKind::Mutation).with_tag(tag).with_operation_id(operation_id);
        if let Some(environment) = self.state.borrow().process_environment.clone() { command = command.with_environment(environment); }
        if let Err(error) = self.run_git(command) { self.state.borrow_mut().echo_message = error; }
    }

    /// Adds a Magit ignore rule with the completion candidates Magit derives from
    /// untracked paths.  Like `magit--gitignore`, file I/O preserves an existing final
    /// newline and then refreshes status; only a top-level .gitignore is staged.
    fn start_magit_ignore(&mut self, target: &str) {
        let Some(repository) = self.state.borrow().magit_status.as_ref().map(|session| session.repository.clone()) else { self.command_error("No Magit status".into()); return; };
        // Magit queries untracked files when the command runs, rather than using the
        // status buffer's render cache.  A just-started `g` resets that cache before
        // its reads finish, so it cannot supply Ivy's candidates here.
        let operation_id = self.next_magit_operation_id();
        let session = MagitIgnoreSession { repository: repository.clone(), target: target.into(), rule: None, operation_id };
        let mut command = GitCommand::new(&repository, vec!["status".into(), "--porcelain=v1".into(), "-z".into()], crate::git::GitCommandKind::Read)
            .with_tag("magit-ignore-patterns").with_operation_id(operation_id);
        if let Some(environment) = self.state.borrow().process_environment.clone() { command = command.with_environment(environment); }
        if let Err(error) = self.run_git(command) { self.command_error(error); return; }
        self.state.borrow_mut().magit_ignore = Some(session);
    }

    /// Writes an ignore rule after its target has been resolved by Git.
    fn write_magit_ignore(&mut self, repository: PathBuf, file: PathBuf, rule: String, stage: bool, operation_id: u64) {
        // `write-region' follows an existing symlink.  Resolve it before choosing
        // the replacement path so atomic replacement does not replace the link.
        let file = match fs::symlink_metadata(&file) {
            Ok(metadata) if metadata.file_type().is_symlink() => match fs::canonicalize(&file) {
                Ok(target) => target,
                Err(error) => { self.finish_magit_workflow(&repository, operation_id); self.command_error(format!("Write {}: {error}", file.display())); return; }
            },
            _ => file,
        };
        let existing_permissions = fs::metadata(&file).ok().map(|metadata| metadata.permissions());
        let mut contents = match fs::read_to_string(&file) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => { self.finish_magit_workflow(&repository, operation_id); self.command_error(format!("Write {}: {error}", file.display())); return; }
        };
        if !contents.is_empty() && !contents.ends_with('\n') { contents.push('\n'); }
        contents.push_str(&rule);
        contents.push('\n');
        let Some(parent) = file.parent() else { self.finish_magit_workflow(&repository, operation_id); self.command_error(format!("Write {}: no parent directory", file.display())); return; };
        if let Err(error) = fs::create_dir_all(parent) { self.finish_magit_workflow(&repository, operation_id); self.command_error(format!("Write {}: {error}", file.display())); return; }
        static NEXT_IGNORE_TEMP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let serial = NEXT_IGNORE_TEMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temporary = parent.join(format!(".{}.omashu-emacs-{}-{serial}", file.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
        let mut temporary_file = match fs::OpenOptions::new().write(true).create_new(true).open(&temporary) {
            Ok(file) => file,
            Err(error) => { self.finish_magit_workflow(&repository, operation_id); self.command_error(format!("Write {}: {error}", file.display())); return; }
        };
        let write_result = (|| -> io::Result<()> {
            use io::Write;
            if let Some(permissions) = existing_permissions { temporary_file.set_permissions(permissions)?; }
            temporary_file.write_all(contents.as_bytes())?;
            temporary_file.sync_all()?;
            fs::rename(&temporary, &file)?;
            fs::File::open(parent)?.sync_all()
        })();
        if let Err(error) = write_result {
            // This file descriptor was obtained by our create_new call, so this
            // cleanup can never remove a colliding path owned by another process.
            let _ = fs::remove_file(&temporary);
            self.finish_magit_workflow(&repository, operation_id);
            self.command_error(format!("Write {}: {error}", file.display()));
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            state.echo_message = format!("Wrote {}", file.display());
            state.reset_magit_status_point = true;
        }
        if stage {
            let mut command = GitCommand::new(&repository, vec!["add".into(), ".gitignore".into()], crate::git::GitCommandKind::Mutation).with_tag("magit-ignore-add").with_operation_id(operation_id);
            if let Some(environment) = self.state.borrow().process_environment.clone() { command = command.with_environment(environment); }
            if let Err(error) = self.run_git(command) { self.finish_magit_workflow(&repository, operation_id); self.command_error(error); }
        } else {
            self.finish_magit_workflow(&repository, operation_id);
            self.start_magit_status();
        }
    }

    /// Stashes index and worktree changes.  The transient's untracked switches are
    /// forwarded to Git, while an empty answer retains Magit's branch/HEAD default.
    fn start_magit_stash(&mut self, arguments: Vec<String>) {
        let Some((repository, default)) = self.state.borrow().magit_status.as_ref().map(|session| {
            (session.repository.clone(), session.data.stash_message_default())
        }) else { self.command_error("No Magit status".into()); return; };
        self.start_minibuffer("Stash message (default: On…:…): ".into(), MinibufferKind::String, MinibufferCallback::Rust(Box::new(move |editor, answer| {
            // RET on empty retains Magit's default message, whereas C-g is a
            // distinct None outcome that must not start the stash workflow.
            let Some(answer) = answer else { return; };
            let message = if answer.is_empty() { default } else { answer };
            let push_with_untracked = arguments.iter().any(|argument| argument == "--include-untracked" || argument == "--all");
            let mut command = if push_with_untracked { vec!["stash".into(), "push".into()] } else { vec!["stash".into(), "create".into()] };
            command.extend(arguments);
            if push_with_untracked { command.extend(["--message".into(), message.clone()]); }
            editor.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
            let operation_id = editor.next_magit_operation_id();
            let session = MagitStashSession { repository: repository.clone(), message, object: None, push_with_untracked, operation_id };
            let mut git = GitCommand::new(repository.clone(), command, crate::git::GitCommandKind::Mutation).with_tag(if push_with_untracked { "magit-stash-push" } else { "magit-stash-create" });
            if let Some(environment) = editor.state.borrow().process_environment.clone() { git = git.with_environment(environment); }
            if let Err(error) = editor.begin_git_workflow(git, operation_id) { editor.state.borrow_mut().echo_message = error; return; }
            editor.state.borrow_mut().magit_stash = Some(session);
        })));
    }

    /// Queues one phase of Magit's stash-store workflow through the serialized Git layer.
    fn run_magit_stash_command(&mut self, repository: PathBuf, arguments: Vec<String>, tag: &'static str, operation_id: u64) {
        let mut command = GitCommand::new(repository, arguments, crate::git::GitCommandKind::Mutation).with_tag(tag).with_operation_id(operation_id);
        if let Some(environment) = self.state.borrow().process_environment.clone() { command = command.with_environment(environment); }
        if let Err(error) = self.run_git(command) { self.state.borrow_mut().echo_message = error; }
    }

    /// Converts Git's temporary `stash push` reflog entry into Magit's entry: the
    /// same stash object, stored at `refs/stash` with the user message as `%gs`.
    fn receive_magit_stash_completion(&mut self, completion: &crate::git::GitCompletion) {
        let tag = completion.tag.as_deref().expect("stash completion tag");
        let Some(operation_id) = completion.operation_id else { return; };
        let owns_session = self.state.borrow().magit_stash.as_ref().is_some_and(|session| session.operation_id == operation_id && completion.repository.as_ref() == Some(&session.repository));
        if !owns_session { return; }
        if completion.status != 0 {
            let mut state = self.state.borrow_mut();
            if tag == "magit-stash-store" {
                state.magit_stash_recovery = state.magit_stash.as_ref().and_then(|session| session.object.as_ref())
                    .map(|object| format!("; stash commit {object} not stored; recover with git stash store {object}"));
            }
            let repository = state.magit_stash.as_ref().map(|session| session.repository.clone());
            state.magit_stash = None;
            drop(state);
            if let Some(repository) = repository { self.finish_magit_workflow(&repository, operation_id); }
            return;
        }
        match tag {
            "magit-stash-create" => {
                let object = completion.stdout.trim();
                if object.is_empty() {
                    let repository = self.state.borrow().magit_stash.as_ref().map(|session| session.repository.clone());
                    self.state.borrow_mut().magit_stash = None;
                    self.state.borrow_mut().echo_message = "No changes to save".into();
                    if let Some(repository) = repository { self.finish_magit_workflow(&repository, operation_id); }
                    return;
                }
                let (repository, message) = {
                    let mut state = self.state.borrow_mut();
                    let Some(session) = state.magit_stash.as_mut() else { return; };
                    session.object = Some(object.into());
                    (session.repository.clone(), session.message.clone())
                };
                self.run_magit_stash_command(repository, vec!["stash".into(), "store".into(), "-m".into(), message, object.into()], "magit-stash-store", operation_id);
            }
            "magit-stash-push" => {
                let repository = match self.state.borrow().magit_stash.as_ref() { Some(session) => session.repository.clone(), None => return };
                self.run_magit_stash_command(repository, vec!["rev-parse".into(), "stash@{0}".into()], "magit-stash-rev-parse", operation_id);
            }
            "magit-stash-rev-parse" => {
                let object = completion.stdout.trim();
                if object.is_empty() { let repository = self.state.borrow().magit_stash.as_ref().map(|session| session.repository.clone()); self.state.borrow_mut().magit_stash = None; if let Some(repository) = repository { self.finish_magit_workflow(&repository, operation_id); } return; }
                let (repository, message, pushed) = {
                    let mut state = self.state.borrow_mut();
                    let Some(session) = state.magit_stash.as_mut() else { return; };
                    session.object = Some(object.into());
                    (session.repository.clone(), session.message.clone(), session.push_with_untracked)
                };
                if pushed {
                    self.run_magit_stash_command(repository, vec!["stash".into(), "drop".into(), "-q".into()], "magit-stash-drop", operation_id);
                } else {
                    self.run_magit_stash_command(repository, vec!["stash".into(), "store".into(), "-m".into(), message, object.into()], "magit-stash-store", operation_id);
                }
            }
            "magit-stash-drop" => {
                let (repository, message, object) = {
                    let state = self.state.borrow();
                    let Some(session) = state.magit_stash.as_ref() else { return; };
                    let Some(object) = session.object.clone() else { return; };
                    (session.repository.clone(), session.message.clone(), object)
                };
                self.run_magit_stash_command(repository, vec!["stash".into(), "store".into(), "-m".into(), message, object], "magit-stash-store", operation_id);
            }
            "magit-stash-store" => {
                if self.state.borrow().magit_stash.as_ref().is_some_and(|session| session.push_with_untracked) {
                    let repository = self.state.borrow().magit_stash.as_ref().map(|session| session.repository.clone());
                    self.state.borrow_mut().magit_stash = None;
                    self.state.borrow_mut().echo_message = "Git finished".into();
                    if let Some(repository) = repository { self.finish_magit_workflow(&repository, operation_id); }
                    self.state.borrow_mut().reset_magit_status_point = true;
                    self.start_magit_status();
                } else {
                    let repository = self.state.borrow().magit_stash.as_ref().map(|session| session.repository.clone()).expect("stash session");
                    self.run_magit_stash_command(repository, vec!["reset".into(), "--hard".into(), "-q".into()], "magit-stash-reset", operation_id);
                }
            }
            "magit-stash-reset" => {
                let repository = self.state.borrow().magit_stash.as_ref().map(|session| session.repository.clone());
                self.state.borrow_mut().magit_stash = None;
                if let Some(repository) = repository { self.finish_magit_workflow(&repository, operation_id); }
                let mut state = self.state.borrow_mut();
                state.echo_message = "Git finished".into();
                state.reset_magit_status_point = true;
                drop(state);
                self.start_magit_status();
            }
            _ => unreachable!("stash completion tag"),
        }
    }

    /// Applies the stash selected from Magit's asynchronously read stash list.
    fn start_magit_stash_pop(&mut self) {
        let Some(repository) = self.state.borrow().magit_status.as_ref().map(|session| session.repository.clone()) else {
            self.command_error("No Magit status".into());
            return;
        };
        self.start_magit_completion(repository, MagitCompletionKind::StashPop, vec!["stash".into(), "list".into(), "--format=%gd %gs".into()]);
    }

    /// Starts remote Git work as a serialized mutation.  The status gather has already
    /// obtained branch/upstream metadata, so dispatch never waits for Git.
    fn start_magit_remote(&mut self, prefix: char, suffix: &str, arguments: Vec<String>) {
        let Some((repository, branch, upstream, push_remote)) = self.state.borrow().magit_remote_context.as_ref().filter(|context| context.pending == 0).map(|context| {
            let upstream = match (context.values.get("remote"), context.values.get("merge")) {
                (Some(remote), Some(merge)) if !remote.is_empty() && !merge.is_empty() => format!("{remote}/{}", merge.strip_prefix("refs/heads/").unwrap_or(merge)),
                _ => String::new(),
            };
            (context.repository.clone(), context.branch.clone(), upstream, context.values.get("push-remote").filter(|value| !value.is_empty()).or_else(|| context.values.get("push-default").filter(|value| !value.is_empty())).cloned())
        }) else { self.command_error("No remote context".into()); return; };
        let target = if suffix == "p" {
            let Some(remote) = push_remote else { self.command_error(format!("No push-remote is configured for {branch}")); return; };
            (remote, branch.clone())
        } else if let Some((remote, merge)) = upstream.split_once('/').map(|(remote, merge)| (remote.to_owned(), merge.to_owned())) { (remote, merge) }
        else { self.command_error(format!("Cannot {} {branch}: no upstream is configured", if prefix == 'P' { "push" } else { "pull" })); return; };
        let (remote, merge) = target;
        let mut command = match (prefix, suffix) {
            ('P', "u" | "p") => vec!["push".into(), "-v".into()],
            ('F', "u" | "p") => vec!["pull".into()],
            ('f', "a") => vec!["fetch".into(), "--all".into()],
            ('f', "u" | "p") => vec!["fetch".into()],
            _ => return,
        };
        command.extend(arguments);
        match prefix {
            'P' => { command.push(remote.clone()); command.push(format!("{branch}:refs/heads/{merge}")); }
            'F' => { command.push(remote.clone()); command.push(if suffix == "p" { merge.clone() } else { format!("refs/heads/{merge}") }); }
            'f' if suffix != "a" => command.push(remote.clone()),
            _ => {}
        }
        self.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
        if let Err(error) = self.run_git(GitCommand::new(repository, command, crate::git::GitCommandKind::Mutation).with_tag("magit-remote")) {
            self.state.borrow_mut().echo_message = error;
        }
    }

    /// Opens Magit's commit selector before `magit-rebase-interactive-1` starts
    /// `git rebase -i <selected>^`.  The log is read asynchronously, like other
    /// Magit displays, rather than probing Git on the UI thread.
    fn start_magit_interactive_select(&mut self, arguments: Vec<String>) {
        let repository = self.state.borrow().magit_status.as_ref().map(|session| session.repository.clone()).unwrap_or_else(|| self.current_directory());
        let buffer_name = format!("magit-log-select: {}", repository.file_name().unwrap_or_default().to_string_lossy());
        self.state.borrow_mut().magit_interactive_select = Some(MagitInteractiveSelect { repository: repository.clone(), buffer_name, arguments, faces: Vec::new() });
        if let Err(error) = self.run_git(GitCommand::new(repository, vec!["log".into(), "--format=%h%x00%D%x00%s".into()], crate::git::GitCommandKind::Read).with_tag("magit-interactive-select")) {
            self.state.borrow_mut().magit_interactive_select = None;
            self.command_error(error);
        }
    }

    /// Rebase actions use the remote context that also drives P/F/f, so no Git
    /// metadata query runs on the UI thread.
    fn start_magit_rebase(&mut self, suffix: &str, arguments: Vec<String>) {
        let Some((repository, branch, upstream, push_remote)) = self.state.borrow().magit_remote_context.as_ref().filter(|context| context.pending == 0).map(|context| {
            let upstream = match (context.values.get("remote"), context.values.get("merge")) {
                (Some(remote), Some(merge)) if !remote.is_empty() && !merge.is_empty() => format!("{remote}/{}", merge.strip_prefix("refs/heads/").unwrap_or(merge)),
                _ => String::new(),
            };
            (context.repository.clone(), context.branch.clone(), upstream, context.values.get("push-remote").filter(|value| !value.is_empty()).or_else(|| context.values.get("push-default").filter(|value| !value.is_empty())).cloned())
        }) else { self.command_error("No remote context".into()); return; };
        let target = if suffix == "u" { upstream } else {
            let Some(remote) = push_remote else { self.command_error(format!("No push-remote is configured for {branch}")); return; };
            format!("{remote}/{branch}")
        };
        if target.is_empty() { self.command_error(format!("Cannot rebase {branch}: no upstream is configured")); return; }
        self.start_magit_rebase_command(repository, arguments, target);
    }

    fn finish_magit_interactive_select(&mut self) {
        let Some(select) = self.state.borrow_mut().magit_interactive_select.take() else { return; };
        let hash = self.state.borrow().buffers.get(&select.buffer_name).and_then(|buffer| {
            let point = buffer.point_char_index();
            let start = buffer.line_beginning_at(point).ok()?;
            buffer.contents().chars().skip(start).collect::<String>().lines().next().map(|line| line.split_whitespace().next().unwrap_or_default().to_owned())
        }).unwrap_or_default();
        if hash.is_empty() { return; }
        let mut command = vec!["rebase".into()];
        command.extend(select.arguments);
        if !command.iter().any(|argument| argument == "--interactive" || argument == "-i") { command.push("--interactive".into()); }
        command.push(format!("{hash}^"));
        self.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
        self.start_magit_waiting_editor(select.repository, command, "magit-rebase-interactive");
    }

    fn cancel_magit_interactive_select(&mut self) {
        let select = self.state.borrow_mut().magit_interactive_select.take();
        if let Some(select) = select {
            let mut state = self.state.borrow_mut();
            let status_name = state.magit_status.as_ref().map(|status| status.buffer_name.clone());
            if let Some(status_name) = status_name {
                state.windows.set_selected_buffer(&status_name, 0);
                let _ = state.buffers.switch_to(&status_name);
            }
            state.buffers.remove_noncurrent(&select.buffer_name);
        }
    }

    fn start_magit_rebase_elsewhere(&mut self, arguments: Vec<String>) {
        let Some(repository) = self.state.borrow().magit_remote_context.as_ref().filter(|context| context.pending == 0).map(|context| context.repository.clone()) else { self.command_error("No remote context".into()); return; };
        self.start_magit_completion(repository, MagitCompletionKind::RebaseTarget { arguments }, vec!["for-each-ref".into(), "--format=%(refname)".into(), "refs/heads".into(), "refs/remotes".into(), "refs/tags".into()]);
    }

    /// Starts the non-interactive sequencer through the serialized mutation queue.
    /// Rebase must never inherit a shell's editor settings (L30).
    fn start_magit_rebase_command(&mut self, repository: PathBuf, arguments: Vec<String>, target: String) {
        let interactive = arguments.iter().any(|argument| argument == "--interactive" || argument == "-i");
        let mut command = vec!["rebase".into()]; command.extend(arguments); command.push(target);
        self.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
        if interactive {
            self.start_magit_waiting_editor(repository, command, "magit-rebase-interactive");
            return;
        }
        let mut environment: Vec<(std::ffi::OsString, std::ffi::OsString)> = self.process_environment_for(&repository).into_iter()
            .filter(|(name, _)| name != "GIT_EDITOR" && name != "GIT_SEQUENCE_EDITOR").collect();
        environment.push(("GIT_EDITOR".into(), "true".into()));
        environment.push(("GIT_SEQUENCE_EDITOR".into(), "true".into()));
        if let Err(error) = self.run_git(GitCommand::new(repository, command, crate::git::GitCommandKind::Mutation).with_environment(environment).with_tag("magit-rebase")) {
            self.state.borrow_mut().echo_message = error;
        }
    }

    /// Runs one stopped-rebase action through the mutation queue with an explicit editor.
    fn start_magit_rebase_sequencer(&mut self, action: &str) {
        let Some(repository) = self.state.borrow().magit_status.as_ref().map(|session| session.repository.clone()) else { self.command_error("No Magit status".into()); return; };
        if action == "a" {
            self.start_minibuffer("Abort this rebase?".into(), MinibufferKind::YesOrNo, MinibufferCallback::Rust(Box::new(move |editor, answer| {
                if answer.as_deref() == Some("y") { editor.run_magit_rebase_sequencer(repository, "--abort"); }
            })));
        } else {
            self.run_magit_rebase_sequencer(repository, if action == "s" { "--skip" } else { "--continue" });
        }
    }

    fn run_magit_rebase_sequencer(&mut self, repository: PathBuf, action: &str) {
        let command = vec!["rebase".into(), action.into()];
        self.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
        if action == "--continue" { self.start_magit_waiting_editor(repository, command, "magit-rebase"); }
        else {
            let mut environment: Vec<(std::ffi::OsString, std::ffi::OsString)> = self.process_environment_for(&repository).into_iter().filter(|(name, _)| name != "GIT_EDITOR").collect();
            environment.push(("GIT_EDITOR".into(), "true".into()));
            if let Err(error) = self.run_git(GitCommand::new(repository, command, crate::git::GitCommandKind::Mutation).with_environment(environment).with_tag("magit-rebase")) { self.command_error(error); }
        }
    }

    /// Runs one stopped-revert action while reserving the repository mutation slot.
    fn start_magit_revert_sequencer(&mut self, action: &str) {
        let Some(repository) = self.state.borrow().magit_status.as_ref().map(|session| session.repository.clone()) else { self.command_error("No Magit status".into()); return; };
        let action = match action { "V" => "--continue", "s" => "--skip", "a" => "--abort", _ => return };
        let command = vec!["revert".into(), action.into()];
        self.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
        if action == "--continue" {
            self.start_magit_waiting_editor(repository, command, "magit-revert");
            return;
        }
        let operation_id = self.next_magit_operation_id();
        let mut environment: Vec<(std::ffi::OsString, std::ffi::OsString)> = self.process_environment_for(&repository).into_iter()
            .filter(|(name, _)| name != "GIT_EDITOR" && name != "GIT_SEQUENCE_EDITOR").collect();
        environment.push(("GIT_EDITOR".into(), "true".into()));
        environment.push(("GIT_SEQUENCE_EDITOR".into(), "true".into()));
        let command = GitCommand::new(repository, command, crate::git::GitCommandKind::Mutation)
            .with_environment(environment).with_tag("magit-revert");
        if let Err(error) = self.begin_git_workflow(command, operation_id) { self.command_error(error); }
    }

    /// Uses the commit at point to obtain Magit's branch-or-commit completion candidates.
    fn start_magit_revert_commit(&mut self, arguments: Vec<String>, no_commit: bool) {
        let target = {
            let state = self.state.borrow();
            let point = state.buffers.current().point_char_index();
            state.magit_log.as_ref().filter(|session| state.buffers.current().name() == session.buffer_name)
                .and_then(|session| session.document.as_ref().and_then(|document| document.section_at(point))
                    .filter(|section| section.section_type == "commit")
                    .map(|section| (session.repository.clone(), section.value.clone())))
                .or_else(|| state.magit_status.as_ref().map(|session| (session.repository.clone(), session.data.branch_and_upstream().0)))
        };
        let Some((repository, commit)) = target else { self.command_error("No commit at point".into()); return; };
        self.start_magit_completion(repository, MagitCompletionKind::RevertCommit { arguments, default: commit.clone(), no_commit }, vec!["for-each-ref".into(), "--format=%(refname:short)".into(), "--contains".into(), commit, "refs/heads".into()]);
    }

    fn magit_stage(&mut self) {
        let (repository, change, file, patch) = match self.magit_change_at_point() { Ok(change) => change, Err(error) => { self.command_error(error); return; } };
        if change != "unstaged" && change != "untracked" { self.command_error("Already staged".into()); return; }
        match patch {
            Some(patch) => self.run_magit_mutation(repository, vec!["apply".into(), "--cached".into()], Some(patch)),
            None => self.run_magit_mutation(repository, vec!["add".into(), "--".into(), file], None),
        }
    }

    fn magit_unstage(&mut self) {
        let (repository, change, file, patch) = match self.magit_change_at_point() { Ok(change) => change, Err(error) => { self.command_error(error); return; } };
        if change != "staged" { self.command_error("Already unstaged".into()); return; }
        match patch {
            Some(patch) => self.run_magit_mutation(repository, vec!["apply".into(), "--cached".into(), "--reverse".into()], Some(patch)),
            None => self.run_magit_mutation(repository, vec!["reset".into(), "-q".into(), "--".into(), file], None),
        }
    }

    fn magit_discard(&mut self) {
        let (repository, change, file, patch) = match self.magit_change_at_point() { Ok(change) => change, Err(error) => { self.command_error(error); return; } };
        let prompt = match change.as_str() {
            "unstaged" => format!("Discard unstaged changes in \"{file}\"?"),
            // magit-discard-files--delete uses `trash` when
            // `magit-delete-by-moving-to-trash` has its default value.
            "untracked" => format!("Trash \"{file}\"?"),
            _ => { self.command_error("Cannot discard this change".into()); return; }
        };
        self.start_minibuffer(prompt, MinibufferKind::YesOrNo, MinibufferCallback::Rust(Box::new(move |editor, answer| {
            if answer.as_deref() != Some("y") { return; }
            match (change.as_str(), patch) {
                // A local rename is normally immediate, so keep this synchronous rather than
                // adding a non-Git worker solely for the uncommon cross-device copy fallback.
                ("untracked", _) => match crate::trash::move_to_trash(repository.join(&file)) {
                    Ok(()) => editor.start_magit_status(),
                    Err(error) => editor.command_error(format!("Could not trash {file}: {error}")),
                },
                (_, Some(patch)) => editor.run_magit_mutation(repository, vec!["apply".into(), "--reverse".into()], Some(patch)),
                _ => editor.run_magit_mutation(repository, vec!["checkout".into(), "--".into(), file], None),
            }
        })));
    }

    /// Implements the user's `fiachetti/magit-quit-session`: restore the layout
    /// captured by the buffer being quit, killing only status buffers.  Log and
    /// revision buffers are left in the buffer list (Magit's "bury" behavior).
    fn magit_quit_session(&mut self) {
        let mut state = self.state.borrow_mut();
        let current = state.buffers.current().name().to_owned();
        let (saved_windows, kill_status) = if state.magit_status.as_ref().is_some_and(|session| session.buffer_name == current) {
            let session = state.magit_status.take().expect("checked active status session");
            (session.saved_windows, Some(session.buffer_name))
        } else if let Some(session) = state.magit_revision.as_ref().filter(|session| session.buffer_name == current) {
            (session.saved_windows.clone(), None)
        } else if let Some(session) = state.magit_log.as_ref().filter(|session| session.buffer_name == current) {
            (session.saved_windows.clone(), None)
        } else if let Some(session) = state.magit_diff.as_ref().filter(|session| session.buffer_name == current) {
            (session.saved_windows.clone(), None)
        } else {
            state.last_command_error = Some("No Magit session".into());
            return;
        };
        state.windows.restore(saved_windows);
        let selected = state.windows.selected_buffer().to_owned();
        if state.buffers.switch_to(&selected) {
            let point = state.windows.selected_point();
            let _ = state.buffers.current_mut().set_point(point);
        }
        if let Some(status_name) = kill_status { state.buffers.remove_noncurrent(&status_name); }
    }

    fn receive_magit_completion(&mut self, completion: &crate::git::GitCompletion) {
        // A waiting editor belongs to its Git completion tag.  Rebase continuation
        // uses the same lifecycle as commit, while a plain rebase conflict has none.
        let waiting_editor = {
            let mut state = self.state.borrow_mut();
            let belongs_to_completion = state.magit_editor.as_ref()
                .is_some_and(|session| completion.tag.as_deref() == Some(session.tag.as_str()) && completion.operation_id == Some(session.operation_id) && completion.repository.as_ref() == Some(&session.repository));
            belongs_to_completion.then(|| state.magit_editor.take().expect("waiting editor session"))
        };
        let cancelled_interactive = waiting_editor.as_ref().is_some_and(|session| session.tag == "magit-rebase-interactive" && session.outcome == Some(1));
        if let Some(session) = &waiting_editor { let _ = fs::remove_dir_all(&session.channel); self.finish_magit_workflow(&session.repository, session.operation_id); }
        if completion.tag.as_deref() == Some("magit-ignore-patterns") {
            let session = {
                let mut state = self.state.borrow_mut();
                let matches = state.magit_ignore.as_ref().is_some_and(|session|
                    completion.operation_id == Some(session.operation_id) && completion.repository.as_ref() == Some(&session.repository));
                matches.then(|| state.magit_ignore.take()).flatten()
            };
            if let Some(session) = session {
                if completion.status != 0 { return; }
                let mut patterns = std::collections::BTreeSet::new();
                for path in completion.stdout.split('\0').filter_map(|entry| entry.strip_prefix("?? ")) {
                    if let Some(extension) = Path::new(path).extension().and_then(|extension| extension.to_str()).filter(|extension| !extension.is_empty()) {
                        patterns.insert(format!("*.{extension}"));
                    }
                    patterns.insert(format!("/{path}"));
                }
                let candidates = patterns.into_iter().collect::<Vec<_>>();
                let repository = session.repository;
                let target = session.target;
                let operation_id = session.operation_id;
                self.start_minibuffer("File or pattern to ignore: ".into(), MinibufferKind::Completion(crate::completion::Completion::with_initial_selection(candidates, 0)), MinibufferCallback::Rust(Box::new(move |editor, answer| {
                    let Some(rule) = answer else { return; };
                    if target == "t" {
                        // The write and subsequent add are one workflow, so no mutation can observe
                        // the file half-updated.
                        if let Err(error) = editor.begin_git_workflow(GitCommand::new(repository.clone(), vec!["rev-parse".into(), "--git-dir".into()], crate::git::GitCommandKind::Read).with_tag("magit-ignore-ready"), operation_id) { editor.state.borrow_mut().echo_message = error; return; }
                        editor.write_magit_ignore(repository.clone(), repository.join(".gitignore"), rule, true, operation_id);
                        return;
                    }
                    // `--git-path` follows Git's GIT_COMMON_DIR indirection, unlike
                    // joining `.git`, which is a file in a linked worktree.
                    let pending = MagitIgnoreSession { repository: repository.clone(), target, rule: Some(rule), operation_id };
                    let mut command = GitCommand::new(&repository, vec!["rev-parse".into(), "--git-path".into(), "info/exclude".into()], crate::git::GitCommandKind::Read).with_tag("magit-ignore-path");
                    if let Some(environment) = editor.state.borrow().process_environment.clone() { command = command.with_environment(environment); }
                    if let Err(error) = editor.begin_git_workflow(command, operation_id) { editor.command_error(error); return; }
                    editor.state.borrow_mut().magit_ignore = Some(pending);
                })));
            }
            return;
        }
        if completion.tag.as_deref() == Some("magit-ignore-path") {
            let session = {
                let mut state = self.state.borrow_mut();
                let matches = state.magit_ignore.as_ref().is_some_and(|session|
                    completion.operation_id == Some(session.operation_id) && completion.repository.as_ref() == Some(&session.repository));
                matches.then(|| state.magit_ignore.take()).flatten()
            };
            if let Some(session) = session {
                if completion.status == 0 {
                    let path = PathBuf::from(completion.stdout.trim());
                    let file = if path.is_absolute() { path } else { session.repository.join(path) };
                    self.write_magit_ignore(session.repository, file, session.rule.expect("ignore path has accepted rule"), false, session.operation_id);
                } else {
                    self.finish_magit_workflow(&session.repository, session.operation_id);
                }
            }
            return;
        }
        if completion.tag.as_deref() == Some("magit-interactive-select") {
            let Some(select) = self.state.borrow().magit_interactive_select.as_ref().map(|select| (select.buffer_name.clone(), select.repository.clone())) else { return; };
            let mut text = String::new();
            let mut faces: Vec<(usize, usize, String)> = Vec::new();
            for line in completion.stdout.lines() {
                let mut fields = line.split('\0');
                let hash = fields.next().unwrap_or_default();
                let refs = fields.next().unwrap_or_default();
                let subject = fields.next().unwrap_or_default();
                let current = refs.starts_with("HEAD -> ");
                let refs = refs.strip_prefix("HEAD -> ").unwrap_or(refs).strip_prefix("refs/heads/").unwrap_or(refs.strip_prefix("HEAD -> ").unwrap_or(refs));
                let start = text.chars().count();
                text.push_str(hash); faces.push((start, start + hash.chars().count(), "magit-hash".into()));
                text.push_str(" * ");
                if !refs.is_empty() { let start = text.chars().count(); text.push_str(refs); faces.push((start, start + refs.chars().count(), if current { "magit-branch-current" } else { "magit-branch-local" }.into())); text.push(' '); }
                text.push_str(subject); text.push('\n');
            }
            let mut state = self.state.borrow_mut();
            if let Some(session) = state.magit_interactive_select.as_mut() { session.faces = faces; }
            let buffer = state.buffers.get_or_create(&select.0); buffer.set_mode_name("magit-log-select-mode"); buffer.set_default_directory(Some(select.1)); buffer.set_read_only(false); let size = buffer.size(); let _ = buffer.delete_range(0, size); buffer.insert_str(&text); let _ = buffer.set_point(0);
            state.windows.set_selected_buffer(&select.0, 0); let _ = state.buffers.switch_to(&select.0);
            state.echo_message = "Type C-c C-c on a commit to rebase it and all commits above it, or C-c C-k to abort".into();
            drop(state);
            self.bind_in_mode("magit-log-select-mode", "C-c C-c", "magit-interactive-rebase-finish").expect("static selector binding valid");
            self.bind_in_mode("magit-log-select-mode", "q", "magit-interactive-rebase-cancel").expect("static selector binding valid");
            self.bind_in_mode("magit-log-select-mode", "C-c C-k", "magit-interactive-rebase-cancel").expect("static selector binding valid");
            return;
        }
        if completion.tag.as_deref() == Some("magit-ignore-add") {
            if let (Some(repository), Some(operation_id)) = (completion.repository.as_ref(), completion.operation_id) { self.finish_magit_workflow(repository, operation_id); }
            if completion.status == 0 { self.start_magit_status(); }
            return;
        }
        if completion.tag.as_deref() == Some("magit-mutation") {
            if completion.status == 0 { self.start_magit_status(); }
            return;
        }
        if matches!(completion.tag.as_deref(), Some("magit-stash-create") | Some("magit-stash-push") | Some("magit-stash-rev-parse") | Some("magit-stash-drop") | Some("magit-stash-store") | Some("magit-stash-reset")) {
            self.receive_magit_stash_completion(completion);
            return;
        }
        if completion.tag.as_deref() == Some("magit-spin") {
            self.receive_magit_spin_completion(completion);
            return;
        }
        if matches!(completion.tag.as_deref(), Some("magit-remote") | Some("magit-checkout") | Some("magit-branch-and-checkout") | Some("magit-stash-pop") | Some("magit-rebase") | Some("magit-rebase-interactive") | Some("magit-revert")) {
            if completion.tag.as_deref() == Some("magit-revert")
                && let (Some(repository), Some(operation_id)) = (completion.repository.as_deref(), completion.operation_id)
            {
                self.finish_magit_workflow(repository, operation_id);
            }
            if completion.status == 0 || cancelled_interactive {
                let mut state = self.state.borrow_mut();
                state.echo_message = "Git finished".into();
                if completion.tag.as_deref() == Some("magit-stash-pop") { state.reset_magit_status_point = true; }
            }
            if matches!(completion.tag.as_deref(), Some("magit-rebase") | Some("magit-rebase-interactive")) {
                let error = (completion.status != 0 && !cancelled_interactive).then(|| completion.echo_message().replace("Git error: ", "GitError! ").replace(" [Type $ to see #<buffer magit-process: ", "  [Type $ for details]#<buffer magit-process: "));
                {
                    let mut state = self.state.borrow_mut();
                    if let Some(name) = state.magit_status.as_ref().map(|session| session.buffer_name.clone()) {
                        state.windows.set_selected_buffer(&name, 0);
                        let _ = state.buffers.switch_to(&name);
                    }
                }
                self.start_magit_status();
                if let Some(error) = error
                    && let Some(session) = self.state.borrow_mut().magit_status.as_mut()
                {
                    session.data.insert("rebase-error", error.split("#<buffer").next().unwrap_or_default().to_owned());
                }
            } else if completion.status == 0 {
                if completion.tag.as_deref() == Some("magit-revert") && self.state.borrow().magit_log.is_some() { self.start_magit_log(vec!["-n256".into(), "--graph".into(), "--decorate".into()]); }
                else { self.start_magit_status(); }
            }
            return;
        }
        if completion.tag.as_deref() == Some("magit-commit") {
            let session = waiting_editor;
            // git exited before its editor was released (an error such as nothing to commit):
            // the message buffer, if it opened, goes away with the editor.
            if session.as_ref().is_some_and(|session| session.outcome.is_none() && session.file.is_some()) {
                let mut state = self.state.borrow_mut();
                state.windows.restore(session.as_ref().expect("commit session").saved_windows.clone());
                let selected = state.windows.selected_buffer().to_owned();
                let _ = state.buffers.switch_to(&selected);
                state.buffers.remove_noncurrent("COMMIT_EDITMSG");
            }
            if self.state.borrow().magit_status.is_some() { self.start_magit_status(); }
            return;
        }
        if completion.tag.as_deref() == Some("magit-commit-diff") {
            let rendered = {
                let state = self.state.borrow();
                state.magit_editor.as_ref().filter(|session| session.outcome.is_none() && completion.status == 0 && completion.repository.as_ref() == Some(&session.repository))
                    .map(|session| (format!("magit-diff: {}", session.repository.file_name().unwrap_or_default().to_string_lossy()), crate::magit::RevisionData { diff: completion.stdout.clone(), ..Default::default() }.document().0))
            };
            if let Some((name, mut document)) = rendered {
                let contents = document.render();
                let mut state = self.state.borrow_mut();
                if let Some(buffer) = state.buffers.get_mut(&name) {
                    buffer.set_read_only(false); let size = buffer.size(); let _ = buffer.delete_range(0, size); buffer.insert_str(&contents); buffer.set_read_only(true);
                }
            }
            return;
        }
        if completion.tag.as_deref() == Some("magit-diff") {
            let rendered = {
                let mut state = self.state.borrow_mut();
                let Some(session) = state.magit_diff.as_mut() else { return; };
                if completion.status != 0 || completion.request_id != Some(session.request_id) || completion.repository.as_ref() != Some(&session.repository) { return; }
                let (mut document, faces) = crate::magit::RevisionData { diff: completion.stdout.clone(), ..Default::default() }.document();
                let contents = document.render();
                session.document = Some(document); session.faces = faces;
                (session.buffer_name.clone(), contents)
            };
            let mut state = self.state.borrow_mut();
            let buffer = state.buffers.get_mut(&rendered.0).expect("diff buffer exists");
            buffer.set_read_only(false); let size = buffer.size(); let _ = buffer.delete_range(0, size); buffer.insert_str(&rendered.1); buffer.set_read_only(true);
            let _ = buffer.set_point(0); state.windows.save_selected_point(0);
            return;
        }
        if completion.tag.as_deref() == Some("magit-log") {
            let rendered = {
                let mut state = self.state.borrow_mut();
                let Some(session) = state.magit_log.as_mut() else { return; };
                if completion.status != 0 || completion.request_id != Some(session.request_id) || completion.repository.as_ref() != Some(&session.repository) { return; }
                let (document, faces) = crate::magit::LogData { output: completion.stdout.clone() }.document();
                let contents = document.sections.first().map(|section| section.start).is_some().then(|| {
                    let mut document = document;
                    let contents = document.render();
                    (document, contents, faces)
                });
                contents.map(|(document, contents, faces)| {
                    let point = session.point_before_refresh.take().and_then(|commit| {
                        document.sections.iter().find(|section| section.section_type == "commit" && section.value == commit).map(|section| section.start)
                    }).unwrap_or(0);
                    session.document = Some(document);
                    session.faces = faces;
                    (session.buffer_name.clone(), contents, point)
                })
            };
            if let Some((name, contents, point)) = rendered {
                let mut state = self.state.borrow_mut();
                let buffer = state.buffers.get_mut(&name).expect("log buffer exists");
                buffer.set_read_only(false);
                let size = buffer.size();
                let _ = buffer.delete_range(0, size);
                buffer.insert_str(&contents);
                buffer.set_read_only(true);
                let _ = buffer.set_point(point);
                state.windows.save_selected_point(point);
            }
            return;
        }
        if let Some(part) = completion.tag.as_deref().and_then(|tag| tag.strip_prefix("magit-revision:")) {
            let rendered = {
                let mut state = self.state.borrow_mut();
                let Some(session) = state.magit_revision.as_mut() else { return; };
                if completion.status != 0 || completion.request_id != Some(session.request_id) || completion.repository.as_ref() != Some(&session.repository) { return; }
                match part {
                    "headers" => session.data.headers = completion.stdout.clone(),
                    "contained" => session.data.contained = completion.stdout.clone(),
                    "diff" => session.data.diff = completion.stdout.clone(),
                    _ => return,
                }
                session.pending = session.pending.saturating_sub(1);
                (session.pending == 0).then(|| {
                    let (mut document, faces) = session.data.document();
                    let contents = document.render();
                    session.document = Some(document);
                    session.faces = faces;
                    (session.buffer_name.clone(), contents)
                })
            };
            if let Some((name, contents)) = rendered {
                let mut state = self.state.borrow_mut();
                let buffer = state.buffers.get_mut(&name).expect("revision buffer exists");
                buffer.set_read_only(false);
                let size = buffer.size();
                let _ = buffer.delete_range(0, size);
                buffer.insert_str(&contents);
                buffer.set_read_only(true);
                let _ = buffer.set_point(0);
                state.windows.save_selected_point(0);
            }
            return;
        }
        if completion.tag.as_deref() == Some("magit-completion") {
            self.finish_magit_completion(completion);
            return;
        }
        if let Some(key) = completion.tag.as_deref().and_then(|tag| tag.strip_prefix("magit-remote-context:")) {
            let ready = {
                let mut state = self.state.borrow_mut();
                let Some(context) = state.magit_remote_context.as_mut() else { return; };
                if completion.request_id != Some(context.request_id) || completion.repository.as_ref() != Some(&context.repository) { return; }
                context.values.insert(key.into(), completion.stdout.trim().into());
                context.pending = context.pending.saturating_sub(1);
                (context.pending == 0).then(|| context.clone())
            };
            if let Some(context) = ready {
                let queued_keys = context.queued_keys.clone();
                let upstream = match (context.values.get("remote"), context.values.get("merge")) {
                    (Some(remote), Some(merge)) if !remote.is_empty() && !merge.is_empty() => format!("{remote}/{}", merge.strip_prefix("refs/heads/").unwrap_or(merge)),
                    _ => String::new(),
                };
                let push_remote = context.values.get("push-remote").filter(|value| !value.is_empty()).or_else(|| context.values.get("push-default").filter(|value| !value.is_empty())).map(String::as_str).unwrap_or("");
                let menu = if context.key == 'b' {
                    Some(crate::transient::branch_menu(&context.branch, &context.values))
                } else if context.key == 'r' {
                    Some(crate::transient::rebase_menu(&context.branch, &upstream, push_remote))
                } else {
                    crate::transient::remote_menu(context.key, &context.branch, &upstream, context.values.get("rebase").map(String::as_str).unwrap_or(""), push_remote)
                };
                if let Some(menu) = menu {
                    self.open_magit_transient(menu);
                    for key in queued_keys { self.handle_transient_key(&key); }
                }
            }
            return;
        }
        let Some(key) = completion.tag.as_deref().and_then(|tag| tag.strip_prefix("magit-status:")) else { return; };
        let Some(request_id) = completion.request_id else { return; };
        let repository_matches = self.state.borrow().magit_status.as_ref().is_some_and(|session| completion.repository.as_ref() == Some(&session.repository));
        if repository_matches { self.finish_magit_status_result(request_id, key, completion.stdout.clone()); }
    }

    /// Advances `magit--branch-spinoff` after each serialized Git phase.
    fn receive_magit_spin_completion(&mut self, completion: &crate::git::GitCompletion) {
        let Some(operation_id) = completion.operation_id else { return; };
        let Some(session) = self.state.borrow_mut().magit_spin.take().filter(|session| session.operation_id == operation_id && completion.repository.as_ref() == Some(&session.repository)) else { return; };
        match session.phase {
            MagitSpinPhase::CheckExisting if completion.status == 0 => {
                self.finish_magit_workflow(&session.repository, operation_id);
                self.state.borrow_mut().echo_message = format!("Cannot spin off {}.  It already exists", session.branch);
            }
            MagitSpinPhase::CheckExisting => {
                let mut session = session;
                if !session.checkout {
                    session.phase = MagitSpinPhase::CheckModified;
                    let repository = session.repository.clone();
                    self.state.borrow_mut().magit_spin = Some(session);
                    // Magit's `magit-anything-modified-p` considers staged and unstaged
                    // tracked changes, but ignores untracked files.
                    self.run_magit_spin_command(repository, vec!["status".into(), "--porcelain".into(), "--untracked-files=no".into()], "magit-spin", operation_id);
                } else { self.start_magit_spin_merge_base(session); }
            }
            MagitSpinPhase::CheckModified if completion.status == 0 => {
                let mut session = session;
                if !completion.stdout.is_empty() {
                    session.checkout = true;
                    session.notice = Some("Staying on HEAD due to uncommitted changes".into());
                }
                self.start_magit_spin_merge_base(session);
            }
            MagitSpinPhase::CheckModified => {
                self.finish_magit_workflow(&session.repository, operation_id);
            }
            MagitSpinPhase::MergeBase if completion.status == 0 => {
                let mut session = session;
                session.base = (!completion.stdout.trim().is_empty()).then(|| completion.stdout.trim().to_owned());
                self.start_magit_spin_create(session);
            }
            MagitSpinPhase::MergeBase => {
                self.finish_magit_workflow(&session.repository, operation_id);
            }
            MagitSpinPhase::Create if completion.status == 0 => self.start_magit_spin_move(session),
            MagitSpinPhase::MoveSource if completion.status == 0 => {
                self.finish_magit_workflow(&session.repository, operation_id);
                let mut state = self.state.borrow_mut();
                state.echo_message = "Git finished".into();
                state.magit_spin_notice = session.notice;
                drop(state);
                self.start_magit_status();
            }
            _ => { self.finish_magit_workflow(&session.repository, operation_id); }
        }
    }

    fn start_magit_spin_merge_base(&mut self, mut session: MagitSpinSession) {
        if session.upstream.is_some() {
            session.phase = MagitSpinPhase::MergeBase;
            let upstream = session.upstream.clone().expect("upstream checked");
            let command = vec!["merge-base".into(), session.current.clone(), upstream];
            let repository = session.repository.clone();
            let operation_id = session.operation_id;
            self.state.borrow_mut().magit_spin = Some(session);
            self.run_magit_spin_command(repository, command, "magit-spin", operation_id);
        } else { self.start_magit_spin_create(session); }
    }

    fn start_magit_spin_create(&mut self, mut session: MagitSpinSession) {
        session.phase = MagitSpinPhase::Create;
        let mut command = if session.checkout { vec!["checkout".into(), "-b".into()] } else { vec!["branch".into()] };
        command.push(session.branch.clone());
        if !session.current.is_empty() { command.push(session.current.clone()); }
        let repository = session.repository.clone();
        let operation_id = session.operation_id;
        self.state.borrow_mut().magit_spin = Some(session);
        self.run_magit_spin_command(repository, command, "magit-spin", operation_id);
    }

    fn start_magit_spin_move(&mut self, mut session: MagitSpinSession) {
        let Some(base) = session.base.clone().filter(|base| base != &session.current) else {
            self.finish_magit_workflow(&session.repository, session.operation_id);
            let mut state = self.state.borrow_mut();
            state.echo_message = "Git finished".into();
            state.magit_spin_notice = session.notice;
            drop(state);
            self.start_magit_status();
            return;
        };
        session.phase = MagitSpinPhase::MoveSource;
        let command = if session.checkout {
            vec!["update-ref".into(), "-m".into(), format!("reset: moving to {base}"), format!("refs/heads/{}", session.current), base]
        } else { vec!["reset".into(), "--hard".into(), base] };
        let repository = session.repository.clone();
        let operation_id = session.operation_id;
        self.state.borrow_mut().magit_spin = Some(session);
        self.run_magit_spin_command(repository, command, "magit-spin", operation_id);
    }

    /// Opens the requested Ivy minibuffer only once its Git candidate read has completed.
    fn finish_magit_completion(&mut self, completion: &crate::git::GitCompletion) {
        if completion.status != 0 { return; }
        let session = {
            let mut state = self.state.borrow_mut();
            let matches = state.magit_completion.as_ref().is_some_and(|session|
                completion.request_id == Some(session.request_id)
                    && completion.repository.as_ref() == Some(&session.repository));
            matches.then(|| state.magit_completion.take()).flatten()
        };
        let Some(session) = session else { return; };
        let mut candidates = completion.stdout.lines().filter(|line| !line.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        match session.kind {
            MagitCompletionKind::Checkout { arguments, default } => {
                let current = self.state.borrow().magit_status.as_ref()
                    .map(|status| status.data.branch_and_upstream().0).unwrap_or_default();
                candidates.retain(|candidate| candidate != &current && !candidate.ends_with("/HEAD"));
                let selected = candidates.iter().position(|candidate| candidate == &default).unwrap_or(0);
                self.start_minibuffer("Checkout: ".into(), MinibufferKind::Completion(crate::completion::Completion::with_initial_selection(candidates, selected)), MinibufferCallback::Rust(Box::new(move |editor, answer| {
                    // Completion RET has already resolved an empty input to the
                    // selected default.  C-g is None and must abort instead.
                    let Some(branch) = answer else { return; };
                    let mut command = vec!["checkout".into()];
                    command.extend(arguments);
                    command.push(branch);
                    editor.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
                    let mut git = GitCommand::new(session.repository, command, crate::git::GitCommandKind::Mutation).with_tag("magit-checkout");
                    if let Some(environment) = editor.state.borrow().process_environment.clone() { git = git.with_environment(environment); }
                    if let Err(error) = editor.run_git(git) { editor.state.borrow_mut().echo_message = error; }
                })));
            }
            MagitCompletionKind::StartingPoint { arguments, default } => {
                candidates.push("HEAD".into());
                let selected = candidates.iter().position(|candidate| candidate == &default).unwrap_or(0);
                self.start_minibuffer("Create and checkout branch starting at: ".into(), MinibufferKind::Completion(crate::completion::Completion::with_initial_selection(candidates, selected)), MinibufferCallback::Rust(Box::new(move |editor, start| {
                    // RET resolves to the selected start point; only C-g is None.
                    let Some(start) = start else { return; };
                    let repository = session.repository.clone();
                    editor.start_minibuffer("Name for new branch: ".into(), MinibufferKind::String, MinibufferCallback::Rust(Box::new(move |editor, name| {
                        // An empty RET remains an empty branch name for Git to
                        // reject; C-g aborts the whole two-step command.
                        let Some(name) = name else { return; };
                        let mut command = vec!["checkout".into()];
                        command.extend(arguments);
                        command.extend(["-b".into(), name, start]);
                        editor.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
                        let mut git = GitCommand::new(repository, command, crate::git::GitCommandKind::Mutation).with_tag("magit-branch-and-checkout");
                        if let Some(environment) = editor.state.borrow().process_environment.clone() { git = git.with_environment(environment); }
                        if let Err(error) = editor.run_git(git) { editor.state.borrow_mut().echo_message = error; }
                    })));
                })));
            }
            MagitCompletionKind::RevertCommit { arguments, default, no_commit } => {
                candidates.push("HEAD".into());
                let selected = candidates.iter().position(|candidate| candidate == &default).unwrap_or(0);
                let prompt = if no_commit { "Revert changes: " } else { "Revert commit: " };
                self.start_minibuffer(prompt.into(), MinibufferKind::Completion(crate::completion::Completion::with_initial_selection(candidates, selected)), MinibufferCallback::Rust(Box::new(move |editor, answer| {
                    // Completion RET selects Magit's default; C-g must not
                    // silently substitute it and start a revert.
                    let Some(commit) = answer else { return; };
                    let mut command = vec!["revert".into()];
                    if no_commit { command.push("--no-commit".into()); }
                    command.extend(arguments);
                    command.push(commit);
                    editor.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
                    // The refreshed log keeps point on the commit that is about to be reverted,
                    // which becomes the second entry after the new revert commit.
                    if let Some(log) = editor.state.borrow_mut().magit_log.as_mut() {
                        log.point_before_refresh = log.document.as_ref().and_then(|document| document.sections.iter()
                            .find(|section| section.section_type == "commit").map(|section| section.value.clone()));
                    }
                    editor.start_magit_waiting_editor(session.repository, command, "magit-revert");
                })));
            }
            MagitCompletionKind::RebaseTarget { arguments } => {
                candidates = candidates.into_iter().map(|candidate| candidate.strip_prefix("refs/heads/").or_else(|| candidate.strip_prefix("refs/remotes/")).or_else(|| candidate.strip_prefix("refs/tags/")).unwrap_or(&candidate).to_owned()).collect();
                let current = self.state.borrow().magit_status.as_ref()
                    .map(|status| status.data.branch_and_upstream().0).unwrap_or_default();
                candidates.retain(|candidate| candidate != &current && !candidate.ends_with("/HEAD"));
                self.start_minibuffer("Rebase onto: ".into(), MinibufferKind::Completion(crate::completion::Completion::with_initial_selection(candidates, 0)), MinibufferCallback::Rust(Box::new(move |editor, answer| {
                    let Some(target) = answer else { return; };
                    editor.start_magit_rebase_command(session.repository, arguments, target);
                })));
            }
            MagitCompletionKind::StashPop => {
                let selected = 0;
                self.start_minibuffer("Pop stash: ".into(), MinibufferKind::Completion(crate::completion::Completion::with_initial_selection(candidates, selected)), MinibufferCallback::Rust(Box::new(move |editor, answer| {
                    let Some(reference) = answer.and_then(|answer| answer.split_whitespace().next().map(str::to_owned)) else { return; };
                    let command = vec!["stash".into(), "pop".into(), "--index".into(), reference];
                    editor.state.borrow_mut().echo_message = format!("Running git {}", command.join(" "));
                    let mut git = GitCommand::new(session.repository, command, crate::git::GitCommandKind::Mutation).with_tag("magit-stash-pop");
                    if let Some(environment) = editor.state.borrow().process_environment.clone() { git = git.with_environment(environment); }
                    if let Err(error) = editor.run_git(git) { editor.state.borrow_mut().echo_message = error; }
                })));
            }
        }
    }

    fn finish_magit_status_result(&mut self, request_id: u64, key: &str, output: String) {
        let rendered = {
            let mut state = self.state.borrow_mut();
            let Some(session) = state.magit_status.as_mut() else { return; };
            if request_id != session.request_id { return; }
            session.data.insert(key, output);
            session.pending = session.pending.saturating_sub(1);
            (session.pending == 0).then(|| {
                let mut document = session.data.document();
                if let Some(previous) = session.document.as_ref() { document.inherit_visibility(previous); }
                let contents = document.render();
                let point = if session.reset_point { 0 } else {
                    session.point_before_refresh.take().and_then(|saved| document.goto_successor(&saved, &contents))
                        .or_else(|| document.sections.first().map(|section| section.start)).unwrap_or(0)
                };
                session.faces = document.faces();
                session.document = Some(document);
                (session.buffer_name.clone(), contents, point)
            })
        };
        if let Some((name, contents, point)) = rendered {
            let mut state = self.state.borrow_mut();
            if let Some(buffer) = state.buffers.get_mut(&name) {
                buffer.set_read_only(false);
                let size = buffer.size();
                let _ = buffer.delete_range(0, size);
                buffer.insert_str(&contents);
                buffer.set_read_only(true);
                let _ = buffer.set_point(point);
                state.windows.save_selected_point(point);
            }
        }
    }

    fn start_dired(&mut self) {
        let default_directory = self.current_directory();
        self.start_minibuffer(
            format!("Dired (directory): {}", default_directory.display()),
            MinibufferKind::String,
            MinibufferCallback::Dired { default_directory },
        );
    }

    /// Opens dired on `directory` (like `emacs <directory>`; used by the binary for a directory argument).
    pub fn dired(&mut self, directory: impl AsRef<Path>) {
        self.open_dired(directory.as_ref().to_path_buf());
    }

    fn open_dired(&mut self, directory: PathBuf) {
        for (keys, command) in [
            ("(", "dired-toggle-details"), (".", "dired-omit-mode"), ("/", "dired-narrow"),
            ("n", "dired-next-line"), ("p", "dired-previous-line"),
            ("C-n", "dired-next-line"), ("C-p", "dired-previous-line"), ("RET", "dired-find-file"), ("^", "dired-up-directory"),
            ("a", "dired-find-alternate-file"), ("g", "revert-buffer"),
            ("m", "dired-mark"), ("u", "dired-unmark"), ("U", "dired-unmark-all-marks"),
            ("d", "dired-flag-file-deletion"), ("x", "dired-do-flagged-delete"),
            ("D", "dired-do-delete"), ("+", "dired-create-directory"),
            ("R", "dired-do-rename"), ("C", "dired-do-copy"),
        ] { self.bind_in_mode("dired-mode", keys, command).expect("static Dired key binding is valid"); }
        self.remap_in_mode("dired-mode", "beginning-of-buffer", "fiachetti/dired-top");
        self.remap_in_mode("dired-mode", "end-of-buffer", "fiachetti/dired-bottom");
        let omit = self.state.borrow().dired_omit;
        match crate::dired::read_directory(directory, omit) {
            Ok(listing) => self.show_dired_listing(listing),
            Err(error) => self.command_error(error),
        }
    }

    fn toggle_dired_details(&mut self) {
        let listing = {
            let mut state = self.state.borrow_mut();
            let name = state.buffers.current().name().to_owned();
            state.dired_listings.get_mut(&name).map(|listing| { listing.toggle_details(); listing.clone() })
        };
        if let Some(listing) = listing { self.show_dired_listing(listing); }
    }

    fn toggle_dired_omit(&mut self) {
        let (name, selected, line, listing) = {
            let mut state = self.state.borrow_mut();
            let name = state.buffers.current().name().to_owned();
            let line = state.buffers.current().point().0;
            let selected = state.dired_listings.get(&name).and_then(|listing| listing.entry_on_line(line).map(|entry| entry.name.clone()));
            let listing = state.dired_listings.get_mut(&name).map(|listing| { listing.toggle_omit(); listing.clone() });
            (name, selected, line, listing)
        };
        if let Some(listing) = listing {
            self.show_dired_listing(listing);
            let selected_visible = selected.as_ref().is_some_and(|selected| {
                let state = self.state.borrow();
                state.dired_listings.get(&name).is_some_and(|listing| {
                    (1..state.buffers.current().line_count()).any(|line| listing.entry_on_line(line).is_some_and(|entry| &entry.name == selected))
                })
            });
            if selected_visible { self.move_dired_to_entry(selected.as_deref().expect("checked above")); }
            else {
                // Re-materializing can hide the selected row. Keep its line when possible,
                // otherwise use the closest final visible row; borrow State only once here.
                let mut state = self.state.borrow_mut();
                let last = state.buffers.current().line_count().saturating_sub(1);
                if last > 0 {
                    let point_line = state.buffers.current().point().0;
                    state.buffers.current_mut().forward_line(line.min(last) as isize - point_line as isize);
                }
                drop(state);
                self.dired_move_to_filename();
            }
        }
    }

    fn start_dired_narrow(&mut self) {
        let name = self.state.borrow().buffers.current().name().to_owned();
        if !self.state.borrow().dired_listings.contains_key(&name) { return; }
        self.start_minibuffer("Filter: ".into(), MinibufferKind::String, MinibufferCallback::DiredNarrow { buffer_name: name });
    }

    fn refresh_dired_narrow_input(&mut self) {
        let (name, filter) = {
            let state = self.state.borrow();
            let Some((minibuffer, MinibufferCallback::DiredNarrow { buffer_name })) = state.minibuffer.as_ref() else { return; };
            (buffer_name.clone(), minibuffer.input().to_owned())
        };
        self.set_dired_narrow_filter(&name, Some(filter));
    }

    fn set_dired_narrow_filter(&mut self, name: &str, filter: Option<String>) {
        let (selected, listing) = {
            let mut state = self.state.borrow_mut();
            let selected = (state.buffers.current().name() == name).then(|| state.buffers.current().point().0)
                .and_then(|line| state.dired_listings.get(name).and_then(|listing| listing.entry_on_line(line).map(|entry| entry.name.clone())));
            let listing = state.dired_listings.get_mut(name).map(|listing| {
                listing.set_narrow_filter(filter.clone());
                listing.clone()
            });
            (selected, listing)
        };
        if let Some(listing) = listing {
            let target = if filter.is_some() { listing.last_visible_entry_name() } else { selected };
            self.show_dired_listing(listing);
            if let Some(target) = target { self.move_dired_to_entry(&target); }
        }
    }

    fn dired_move_to_filename(&mut self) {
        let (name, line) = { let state = self.state.borrow(); (state.buffers.current().name().to_owned(), state.buffers.current().point().0) };
        let column = self.state.borrow().dired_listings.get(&name).and_then(|listing| listing.filename_column(line));
        if let Some(column) = column { self.state.borrow_mut().buffers.current_mut().move_to_column(column); }
    }

    fn dired_move_line(&mut self, count: isize) {
        self.state.borrow_mut().buffers.current_mut().forward_line(count);
        self.dired_move_to_filename();
    }

    /// Implements `beginning-of-buffer` / `end-of-buffer` without a prefix
    /// argument.  The command pushes the old position only when the region is
    /// inactive, then leaves a visible `Mark set` echo like `push-mark`.
    fn move_to_buffer_end(&mut self, beginning: bool) {
        let mut state = self.state.borrow_mut();
        let marked = {
            let buffer = state.buffers.current_mut();
            let marked = !buffer.region_active();
            if marked { buffer.push_mark(); }
            let point = if beginning { 0 } else { buffer.size() };
            let _ = buffer.set_point(point);
            marked
        };
        if marked { state.echo_message = "Mark set".into(); }
        else { state.echo_message = state.previous_echo_message.clone(); }
    }

    fn dired_top(&mut self) {
        let _ = self.state.borrow_mut().buffers.current_mut().set_point(0);
        self.dired_move_line(2);
        self.restore_previous_echo();
    }

    fn dired_bottom(&mut self) {
        let end = self.state.borrow().buffers.current().size();
        let _ = self.state.borrow_mut().buffers.current_mut().set_point(end);
        self.dired_move_line(-1);
        self.restore_previous_echo();
    }

    fn restore_previous_echo(&mut self) {
        let mut state = self.state.borrow_mut();
        state.echo_message = state.previous_echo_message.clone();
    }

    fn dired_entry_at_point(&self) -> Option<(crate::dired::Listing, crate::dired::Entry)> {
        let state = self.state.borrow();
        let name = state.buffers.current().name();
        let line = state.buffers.current().point().0;
        state.dired_listings.get(name).and_then(|listing| listing.entry_on_line(line).cloned().map(|entry| (listing.clone(), entry)))
    }

    fn dired_find_file_other_window(&mut self) {
        if self.split_window(Axis::Horizontal).is_ok() {
            self.other_window();
            self.dired_find_file(false);
        }
    }

    fn dired_find_file(&mut self, alternate: bool) {
        let Some((listing, entry)) = self.dired_entry_at_point() else { return; };
        let path = listing.directory.join(&entry.name);
        if path.is_dir() {
            let previous = self.state.borrow().buffers.current().name().to_owned();
            self.open_dired(normalize_directory(&path));
            if alternate {
                let mut state = self.state.borrow_mut();
                state.dired_listings.remove(&previous);
                state.buffers.remove_noncurrent(&previous);
            }
        } else if let Err(error) = self.find_file(path) { self.command_error(error.to_string()); }
    }

    fn dired_up_directory(&mut self) {
        let Some((listing, _)) = self.dired_entry_at_point() else { return; };
        let Some(parent) = listing.directory.parent().map(Path::to_path_buf) else { return; };
        let came_from = listing.directory.file_name().map(|name| name.to_string_lossy().into_owned());
        self.open_dired(parent);
        if let Some(name) = came_from { self.move_dired_to_entry(&name); }
    }

    fn move_dired_to_entry(&mut self, entry_name: &str) {
        let (buffer_name, line) = {
            let state = self.state.borrow();
            let buffer_name = state.buffers.current().name().to_owned();
            let line = state.dired_listings.get(&buffer_name).and_then(|listing| (1..state.buffers.current().line_count()).find(|line| listing.entry_on_line(*line).is_some_and(|entry| entry.name == entry_name)));
            (buffer_name, line)
        };
        if let Some(line) = line {
            let column = self.state.borrow().dired_listings.get(&buffer_name).and_then(|listing| listing.filename_column(line));
            if let Some(column) = column {
                let mut state = self.state.borrow_mut();
                let buffer = state.buffers.current_mut();
                buffer.forward_line(line as isize - buffer.point().0 as isize);
                buffer.move_to_column(column);
                // The selected window keeps its own point (windows-m4); keep it in sync, or the
                // window restores its stale point over this move (dired-m7 L10).
                let point = buffer.point_char_index();
                state.windows.save_selected_point(point);
            }
        }
    }

    fn dired_mark(&mut self, mark: char) {
        let (name, line) = { let state = self.state.borrow(); (state.buffers.current().name().to_owned(), state.buffers.current().point().0) };
        let changed = {
            let mut state = self.state.borrow_mut();
            state.dired_listings.get_mut(&name).and_then(|listing| listing.entry_on_line_mut(line)).map(|entry| entry.mark = mark).is_some()
        };
        if changed { self.refresh_dired_listing(&name, true); self.dired_move_line(1); }
    }

    fn dired_unmark(&mut self) {
        let (name, line) = { let state = self.state.borrow(); (state.buffers.current().name().to_owned(), state.buffers.current().point().0) };
        let changed = {
            let mut state = self.state.borrow_mut();
            state.dired_listings.get_mut(&name).and_then(|listing| listing.entry_on_line_mut(line)).map(|entry| entry.mark = ' ').is_some()
        };
        if changed { self.refresh_dired_listing(&name, true); self.dired_move_line(1); }
    }

    fn dired_unmark_all(&mut self) {
        let name = self.state.borrow().buffers.current().name().to_owned();
        let count = self.state.borrow_mut().dired_listings.get_mut(&name).map(crate::dired::Listing::clear_marks).unwrap_or(0);
        self.refresh_dired_listing(&name, true);
        let end = self.state.borrow().buffers.current().size();
        let _ = self.state.borrow_mut().buffers.current_mut().set_point(end);
        self.state.borrow_mut().echo_message = format!("{count} marks removed");
    }

    fn dired_paths_for_mark(&self, mark: char, include_point: bool) -> Vec<PathBuf> {
        let state = self.state.borrow();
        let name = state.buffers.current().name();
        let Some(listing) = state.dired_listings.get(name) else { return Vec::new(); };
        let marked = listing.visible_marked_entries(mark);
        let entries = if marked.is_empty() && include_point {
            listing.entry_on_line(state.buffers.current().point().0).cloned().into_iter().collect()
        } else { marked };
        entries.into_iter().filter(|entry| entry.name != "." && entry.name != "..").map(|entry| listing.directory.join(entry.name)).collect()
    }

    fn dired_delete_flagged(&mut self) {
        let paths = self.dired_paths_for_mark('D', false);
        if paths.is_empty() { return; }
        let names = paths.iter().filter_map(|path| path.file_name()).map(|name| name.to_string_lossy()).collect::<Vec<_>>().join(" ");
        self.start_minibuffer(format!("Delete {names}"), MinibufferKind::YesOrNo, MinibufferCallback::Rust(Box::new(move |editor, answer| {
            if answer.as_deref() == Some("y") { editor.delete_dired_paths(paths); }
        })));
    }

    fn dired_delete_at_point(&mut self) {
        let paths = self.dired_paths_for_mark('*', true);
        if paths.is_empty() { return; }
        let names = paths.iter().filter_map(|path| path.file_name()).map(|name| name.to_string_lossy()).collect::<Vec<_>>().join(" ");
        self.start_minibuffer(format!("Delete {names}"), MinibufferKind::YesOrNo, MinibufferCallback::Rust(Box::new(move |editor, answer| {
            if answer.as_deref() == Some("y") { editor.delete_dired_paths(paths); }
        })));
    }

    fn delete_dired_paths(&mut self, paths: Vec<PathBuf>) {
        // Refusal is atomic: validate every target before deleting any target. A real I/O error
        // after validation can still race, so report precisely what completed in that case.
        for path in &paths {
            let metadata = match fs::symlink_metadata(path) { Ok(metadata) => metadata, Err(error) => { self.command_error(error.to_string()); return; } };
            if metadata.is_dir() && !metadata.file_type().is_symlink() {
                match fs::read_dir(path).map(|mut entries| entries.next().is_none()) {
                    Ok(true) => {}
                    Ok(false) => { self.command_error(format!("Refusing to delete non-empty directory {} without recursive-deletion confirmation", path.display())); return; }
                    Err(error) => { self.command_error(error.to_string()); return; }
                }
            }
        }
        self.state.borrow_mut().echo_message = "Deleting...".into();
        let mut deleted = Vec::new();
        for path in &paths {
            let metadata = match fs::symlink_metadata(path) { Ok(metadata) => metadata, Err(error) => { self.command_error(format!("Deleted {} before failure: {error}", deleted.iter().map(|path: &PathBuf| path.display().to_string()).collect::<Vec<_>>().join(", "))); return; } };
            let result = if metadata.file_type().is_symlink() || metadata.is_file() { fs::remove_file(path) }
                else if metadata.is_dir() { fs::remove_dir(path) }
                else { Err(io::Error::other("unsupported file type")) };
            if let Err(error) = result { self.command_error(format!("Deleted {} before failure: {error}", deleted.iter().map(|path: &PathBuf| path.display().to_string()).collect::<Vec<_>>().join(", "))); return; }
            deleted.push(path.clone());
        }
        // Dired removes deleted lines in place; point keeps its line number, which now holds the
        // line that replaced the first deleted one (dired-m7 L10). Using the next *entry* is wrong:
        // entries include files hidden by omit mode, which have no line.
        let (listing, first_deleted_line) = {
            let mut state = self.state.borrow_mut();
            let name = state.buffers.current().name().to_owned();
            let line_count = state.buffers.current().line_count();
            let listing = state.dired_listings.get_mut(&name).expect("current dired listing");
            let first_deleted_line = (1..line_count).find(|line| listing.entry_on_line(*line).is_some_and(|entry| {
                paths.iter().any(|path| path.file_name().and_then(|file| file.to_str()) == Some(entry.name.as_str()))
            }));
            listing.entries.retain(|entry| !paths.iter().any(|path| path.file_name().and_then(|file| file.to_str()).is_some_and(|file| file == entry.name)));
            (listing.clone(), first_deleted_line)
        };
        self.show_dired_listing(listing);
        if let Some(line) = first_deleted_line {
            let target = {
                let state = self.state.borrow();
                let name = state.buffers.current().name().to_owned();
                let last = state.buffers.current().line_count().saturating_sub(1);
                state.dired_listings.get(&name).and_then(|listing| {
                    (line..=last).chain((1..line).rev()).find_map(|candidate| listing.entry_on_line(candidate).map(|entry| entry.name.clone()))
                })
            };
            if let Some(entry) = target { self.move_dired_to_entry(&entry); }
        }
        self.state.borrow_mut().echo_message = "Deleting...done".into();
    }

    fn dired_create_directory(&mut self) {
        let directory = self.dired_directory();
        let anchor = self.dired_entry_at_point().map(|(_, entry)| entry.name);
        let history = file_history_candidates(&self.state.borrow().file_name_history, &directory);
        let completion = crate::completion::Completion::with_style_and_display_sort(dired_file_candidates(&directory), crate::completion::CompletionStyle::File, crate::completion::DisplaySort::HistoryLengthAlpha(history));
        self.start_minibuffer("Create directory: ".into(), MinibufferKind::Completion(completion), MinibufferCallback::Rust(Box::new(move |editor, answer| {
            let Some(answer) = answer.filter(|answer| !answer.is_empty()) else { return; };
            let path = dired_destination(&directory, &answer);
            match fs::create_dir(&path) {
                Ok(()) => { editor.dired_insert_created_entry(&path, anchor.as_deref()); editor.move_dired_to_entry(&answer); },
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => editor.command_error(format!("Cannot create directory {}: file exists", path.display())),
                Err(error) => editor.command_error(format!("Cannot create directory {}: {error}", path.display())),
            }
        })));
    }

    fn dired_rename(&mut self) { self.dired_copy_or_rename(true); }
    fn dired_copy(&mut self) { self.dired_copy_or_rename(false); }

    fn dired_copy_or_rename(&mut self, rename: bool) {
        let paths = self.dired_paths_for_mark('*', true);
        if paths.is_empty() { return; }
        let directory = self.dired_directory();
        let verb = if rename { "Rename" } else { "Copy" };
        let prompt = if paths.len() == 1 {
            format!("{verb} {} to: ", paths[0].file_name().map(|name| name.to_string_lossy()).unwrap_or_default())
        } else { format!("{verb} * [{} files] to: ", paths.len()) };
        let history = file_history_candidates(&self.state.borrow().file_name_history, &directory);
        let completion = crate::completion::Completion::with_style_and_display_sort(dired_file_candidates(&directory), crate::completion::CompletionStyle::File, crate::completion::DisplaySort::HistoryLengthAlpha(history));
        self.start_minibuffer(prompt, MinibufferKind::Completion(completion), MinibufferCallback::Rust(Box::new(move |editor, answer| {
            let Some(answer) = answer.filter(|answer| !answer.is_empty()) else { return; };
            let destination = dired_destination(&directory, &answer);
            if paths.len() > 1 && !destination.is_dir() {
                editor.command_error(format!("Target {} is not a directory", destination.display()));
                return;
            }
            // Existing directories receive basename(s), as in Dired. symlink_metadata makes a
            // dangling destination link an overwrite candidate rather than a safe new pathname.
            let targets = paths.iter().map(|source| if destination.is_dir() { destination.join(source.file_name().unwrap_or_default()) } else { destination.clone() }).collect::<Vec<_>>();
            let existing = targets.iter().find(|target| fs::symlink_metadata(target).is_ok()).cloned();
            let transfer = move |editor: &mut Editor| {
                for (source, target) in paths.iter().zip(&targets) { editor.dired_transfer(source, target, rename); }
            };
            if let Some(existing) = existing {
                editor.start_minibuffer(format!("Overwrite ‘{}’?", existing.display()), MinibufferKind::DiredQuery, MinibufferCallback::Rust(Box::new(move |editor, overwrite| {
                    if overwrite.as_deref() == Some("y") { transfer(editor); }
                    else if overwrite.as_deref() == Some("n") { editor.command_error(format!("Move: destination ‘{}’ already exists", existing.display())); }
                })));
            } else { transfer(editor); }
        })));
    }

    fn dired_transfer(&mut self, source: &Path, destination: &Path, rename: bool) {
        let result = if rename { fs::rename(source, destination) } else { fs::copy(source, destination).map(|_| ()) };
        if let Err(error) = result { self.command_error(error.to_string()); return; }
        let Some(source_name) = source.file_name().and_then(|name| name.to_str()) else { return; };
        let Some(destination_name) = destination.file_name().and_then(|name| name.to_str()) else { return; };
        // Emacs updates the affected lines rather than re-running ls: rename replaces the
        // old row and copy inserts a `C` row immediately before its source row.
        self.dired_replace_or_insert_entry(source_name, destination_name, rename);
        self.move_dired_to_entry(destination_name);
        self.state.borrow_mut().echo_message = if rename { "Move: 1 file done" } else { "Copy: 1 file done" }.into();
    }

    fn dired_directory(&self) -> PathBuf {
        let state = self.state.borrow();
        state.dired_listings.get(state.buffers.current().name()).map(|listing| listing.directory.clone()).unwrap_or_default()
    }

    fn dired_insert_created_entry(&mut self, path: &Path, before: Option<&str>) {
        let directory = self.dired_directory();
        let omit = self.state.borrow().dired_listings.get(self.state.borrow().buffers.current().name()).is_some_and(crate::dired::Listing::omit_enabled);
        let Ok(fresh) = crate::dired::read_directory(directory, omit) else { return; };
        let Some(entry) = fresh.entries.into_iter().find(|entry| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name == entry.name)) else { return; };
        let listing = {
            let mut state = self.state.borrow_mut();
            let current = state.buffers.current().name().to_owned();
            let listing = state.dired_listings.get_mut(&current).expect("current dired listing");
            let index = before.and_then(|before| listing.entries.iter().position(|item| item.name == before)).unwrap_or(listing.entries.len());
            listing.entries.insert(index, entry);
            listing.clone()
        };
        self.show_dired_listing(listing);
    }

    fn dired_replace_or_insert_entry(&mut self, source: &str, destination: &str, rename: bool) {
        let directory = self.dired_directory();
        let omit = self.state.borrow().dired_listings.get(self.state.borrow().buffers.current().name()).is_some_and(crate::dired::Listing::omit_enabled);
        let Ok(fresh) = crate::dired::read_directory(directory, omit) else { return; };
        let Some(mut entry) = fresh.entries.into_iter().find(|entry| entry.name == destination) else { return; };
        if !rename { entry.mark = 'C'; }
        let listing = {
            let mut state = self.state.borrow_mut();
            let current = state.buffers.current().name().to_owned();
            let listing = state.dired_listings.get_mut(&current).expect("current dired listing");
            let index = listing.entries.iter().position(|item| item.name == source).unwrap_or(listing.entries.len());
            if rename { listing.entries[index] = entry; } else { listing.entries.insert(index, entry); }
            listing.clone()
        };
        self.show_dired_listing(listing);
    }

    fn refresh_dired_listing(&mut self, name: &str, select: bool) {
        let (directory, details, point_entry, marks) = {
            let state = self.state.borrow();
            let Some(listing) = state.dired_listings.get(name) else { return; };
            let point_entry = (state.buffers.current().name() == name).then(|| state.buffers.current().point().0)
                .and_then(|line| listing.entry_on_line(line).map(|entry| entry.name.clone()));
            (listing.directory.clone(), listing.details_shown(), point_entry, listing.entries.iter().map(|entry| (entry.name.clone(), entry.mark)).collect::<HashMap<_, _>>())
        };
        let omit = self.state.borrow().dired_listings.get(name).is_some_and(crate::dired::Listing::omit_enabled);
        let Ok(mut listing) = crate::dired::read_directory(directory, omit) else { return; };
        listing.set_details_shown(details);
        for entry in &mut listing.entries { if let Some(mark) = marks.get(&entry.name) { entry.mark = *mark; } }
        if select { self.show_dired_listing(listing); } else {
            let buffer = match listing.to_buffer() { Ok(buffer) => buffer, Err(_) => return };
            let mut state = self.state.borrow_mut();
            if let Some(slot) = state.buffers.get_mut(name) { *slot = buffer; slot.set_name(name.to_owned()); }
            state.dired_listings.insert(name.to_owned(), listing);
        }
        if let Some(entry) = point_entry { self.move_dired_to_entry(&entry); }
        let mut state = self.state.borrow_mut();
        if state.buffers.current().name() == name {
            let point = state.buffers.current().point_char_index();
            state.windows.save_selected_point(point);
        }
    }

    fn show_dired_listing(&mut self, listing: crate::dired::Listing) {
        let preferred_name = listing.buffer_name();
        let mut buffer = match listing.to_buffer() {
            Ok(buffer) => buffer,
            Err(error) => { self.command_error(error); return; }
        };
        let mut state = self.state.borrow_mut();
        // Directory identity, not a display name collision, determines Dired reuse.
        let existing = state.dired_listings.iter().find_map(|(name, existing)|
            (existing.directory == listing.directory).then(|| name.clone()));
        let selected_name = if let Some(name) = existing {
            buffer.set_name(name.clone());
            if let Some(slot) = state.buffers.get_mut(&name) { *slot = buffer; }
            name
        } else {
            let slot = state.buffers.create_unique(&preferred_name);
            let name = slot.name().to_owned();
            buffer.set_name(name.clone());
            *slot = buffer;
            name
        };
        let restored = crate::save_place::restore_dired(&state.saved_places, &listing.directory);
        state.dired_listings.insert(selected_name.clone(), listing);
        state.buffers.switch_to(&selected_name);
        let point = state.buffers.current().point_char_index();
        state.windows.set_selected_buffer(selected_name.clone(), point);
        drop(state);
        if let Some(filename) = restored
            && let Some(name) = filename.file_name().and_then(|name| name.to_str())
        {
            self.move_dired_to_entry(name);
        }
    }

    fn start_project_find_file(&mut self) {
        let directory = self.current_directory();
        let Some(root) = crate::project::root_from_directory(&directory) else {
            self.state.borrow_mut().echo_message = "No project found".into();
            return;
        };
        let environment = self.process_environment_for(&root);
        match crate::project::files_with_environment(&root, Some(&environment)) {
            Ok(candidates) => {
                let home = std::env::var("HOME").ok();
                let shown = abbreviate_home(root.to_string_lossy().trim_end_matches('/'), home.as_deref());
                let completion = crate::completion::Completion::with_display_sort(candidates, crate::completion::DisplaySort::HistoryLengthAlpha(Vec::new()));
                self.start_minibuffer(format!("Find file in {}/: ", shown.trim_end_matches('/')), MinibufferKind::Completion(completion), MinibufferCallback::ProjectFindFile { root });
            }
            Err(error) => self.command_error(error),
        }
    }

    fn start_consult_ripgrep_project(&mut self, preview_initial: bool) {
        let directory = self.current_directory();
        let Some(root) = crate::project::root_from_directory(&directory) else {
            self.command_error("No project found".into());
            return;
        };
        let name = root.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned();
        self.start_consult_ripgrep(root, format!("Ripgrep (Project {name}): "), preview_initial);
    }

    fn start_consult_ripgrep_dir(&mut self, preview_initial: bool) {
        let directory = self.current_directory();
        let parent = directory.parent().and_then(Path::file_name).and_then(|name| name.to_str()).unwrap_or_default().to_owned();
        let name = directory.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned();
        self.start_consult_ripgrep(directory, format!("Ripgrep (…/{parent}/{name}): "), preview_initial);
    }

    fn start_consult_ripgrep(&mut self, directory: PathBuf, prompt: String, preview_initial: bool) {
        self.cancel_ripgrep();
        let (original, original_point) = { let state = self.state.borrow(); (state.buffers.current().name().to_owned(), state.buffers.current().point_char_index()) };
        self.start_minibuffer(prompt, MinibufferKind::Completion(crate::completion::Completion::new(Vec::new())), MinibufferCallback::Ripgrep { directory, original, original_point, preview_initial });
        if let Some((minibuffer, _)) = self.state.borrow_mut().minibuffer.as_mut() { minibuffer.set_input("#".into()); }
        self.refresh_ripgrep_input();
    }

    fn refresh_ripgrep_input(&mut self) {
        let (directory, input) = {
            let state = self.state.borrow();
            let Some((minibuffer, MinibufferCallback::Ripgrep { directory, .. })) = state.minibuffer.as_ref() else { return; };
            (directory.clone(), minibuffer.input().to_owned())
        };
        self.processes.kill_all();
        let generation = { let mut state = self.state.borrow_mut(); let generation = state.next_ripgrep_generation; state.next_ripgrep_generation += 1; generation };
        self.state.borrow_mut().ripgrep = Some(RipgrepSearch { directory, generation, process_id: None, input: input.clone(), due: Instant::now() + Duration::from_millis(200), started: false, candidates: Vec::new() });
        if let Some((minibuffer, MinibufferCallback::Ripgrep { .. })) = self.state.borrow_mut().minibuffer.as_mut() {
            let (_, _, filter) = crate::ripgrep::split_input(&input).unwrap_or_default();
            minibuffer.set_completion_candidates(Vec::new(), &filter);
        }
    }

    fn start_due_ripgrep(&mut self, now: Instant) -> bool {
        let to_start = {
            let mut state = self.state.borrow_mut();
            let Some(search) = state.ripgrep.as_mut() else { return false; };
            if search.started || now < search.due { return false; }
            search.started = true;
            crate::ripgrep::split_input(&search.input).and_then(|(pattern, options, _)| (pattern.chars().count() >= 3).then_some((search.generation, search.directory.clone(), pattern, options)))
        };
        let Some((generation, directory, pattern, options)) = to_start else { return true; };
        match crate::ripgrep::command(&pattern, &options, &directory).and_then(|mut command| {
            // Do not wait for an async direnv export; future searches use its cache.
            command.env_clear().envs(self.process_environment_for(&directory));
            self.processes.spawn(&mut command, generation)
        }) {
            Ok(id) => { if let Some(search) = self.state.borrow_mut().ripgrep.as_mut() && search.generation == generation { search.process_id = Some(id); } }
            Err(error) => self.command_error(error),
        }
        true
    }

    fn preview_ripgrep_current_file(&mut self) {
        let selection = {
            let state = self.state.borrow();
            let Some(search) = state.ripgrep.as_ref() else { return; };
            let Some(candidate) = state.minibuffer.as_ref().and_then(|(minibuffer, callback)| matches!(callback, MinibufferCallback::Ripgrep { .. }).then(|| minibuffer.selected_completion())).flatten() else { return; };
            let Some((path, line)) = crate::ripgrep::selection(&candidate) else { return; };
            let pattern = crate::ripgrep::split_input(&search.input).map(|(pattern, _, _)| pattern).unwrap_or_default();
            (search.directory.join(path), line, pattern)
        };
        if self.find_file(&selection.0).is_ok() {
            let mut state = self.state.borrow_mut();
            let buffer = state.buffers.current_mut();
            let _ = buffer.set_point(0);
            buffer.forward_line(selection.1.saturating_sub(1) as isize);
            if let Some(offset) = buffer.line_text(selection.1.saturating_sub(1)).and_then(|text| text.find(&selection.2).map(|offset| text[..offset].chars().count())) {
                let start = buffer.point_char_index();
                let _ = buffer.set_point(start + offset);
            }
        }
    }

    fn cancel_ripgrep(&mut self) {
        self.processes.kill_all();
        self.state.borrow_mut().ripgrep = None;
    }

    fn finish_ripgrep(&mut self, directory: PathBuf, answer: &str, pattern: &str) {
        let Some((path, line)) = crate::ripgrep::selection(answer) else { return; };
        if self.find_file(directory.join(path)).is_ok() {
            let mut state = self.state.borrow_mut();
            let buffer = state.buffers.current_mut();
            let _ = buffer.set_point(0);
            buffer.forward_line(line.saturating_sub(1) as isize);
            if let Some(offset) = buffer.line_text(line.saturating_sub(1)).and_then(|text| text.find(pattern).map(|offset| text[..offset].chars().count())) {
                let start = buffer.point_char_index();
                let _ = buffer.set_point(start + offset);
            }
        }
    }

    fn start_consult_buffer(&mut self, other_window: bool) {
        let (original, mut names, recent_files, data_directory, windows) = {
            let state = self.state.borrow();
            (state.buffers.current().name().to_owned(), state.buffers.names(), state.recent_files.clone(), state.data_directory.clone(), state.windows.clone())
        };
        // Consult lists other live buffers first, with the current buffer last.
        names.retain(|name| name != &original);
        names.push(original.clone());
        let mut sources = names.into_iter().map(ConsultBufferSource::Buffer).collect::<Vec<_>>();
        sources.extend(recent_files.into_iter().map(ConsultBufferSource::RecentFile));
        if let Some(directory) = data_directory {
            sources.extend(read_bookmarks(&directory.join("bookmarks")).into_iter().map(|(name, path, position)| ConsultBufferSource::Bookmark { name, path, position }));
        }
        let labels = sources.iter().map(ConsultBufferSource::label).collect::<Vec<_>>();
        let annotations = sources.iter().filter_map(|source| match source {
            ConsultBufferSource::Buffer(name) => self.state.borrow().buffers.get(name).map(|buffer| (name.clone(), crate::marginalia::buffer(buffer))),
            _ => None,
        }).collect::<Vec<_>>();
        // consult-buffer-other-window creates its target window before previewing.
        if other_window && self.split_window(Axis::Vertical).is_ok() { self.other_window(); }
        let mut completion = crate::completion::Completion::with_initial_selection(labels, 0);
        completion.set_annotations(annotations);
        self.start_minibuffer("Switch to: ".into(), MinibufferKind::Completion(completion), MinibufferCallback::ConsultBuffer { original, windows, sources });
    }

    fn activate_consult_buffer_source(&mut self, source: &ConsultBufferSource) {
        match source {
            ConsultBufferSource::Buffer(name) => { let _ = self.switch_to_buffer(name); }
            ConsultBufferSource::RecentFile(path) => { let _ = self.find_file(path); }
            ConsultBufferSource::Bookmark { path, position, .. } => {
                if self.find_file(path).is_ok() { let _ = self.goto_char(*position); }
            }
        }
    }

    fn start_consult_find(&mut self) {
        let directory = self.current_directory();
        let Some(root) = crate::project::root_from_directory(&directory) else { self.command_error("No project found".into()); return; };
        let name = root.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        let environment = self.process_environment_for(&root);
        let candidates = crate::project::consult_files_with_environment(&root, Some(&environment)).unwrap_or_default();
        self.start_minibuffer(format!("Find (Project {name}): "), MinibufferKind::Completion(crate::completion::Completion::new(candidates.clone())), MinibufferCallback::ConsultFind { root: root.clone(), candidates: candidates.clone() });
        if let Some((minibuffer, _)) = self.state.borrow_mut().minibuffer.as_mut() { minibuffer.set_input("#".into()); minibuffer.set_completion_candidates(candidates, ""); }
    }

    fn refresh_consult_find(&mut self, _root: PathBuf, candidates: Vec<String>, filter: &str) {
        if let Some((minibuffer, MinibufferCallback::ConsultFind { .. })) = self.state.borrow_mut().minibuffer.as_mut()
        { minibuffer.set_completion_candidates(candidates, filter); }
    }

    fn start_consult_imenu(&mut self) {
        let (entries, positions, original_point) = {
            let buffer = self.buffer();
            // The maintained tree is walked once per invocation; this avoids both
            // rescanning text and rebuilding a parser for every minibuffer move.
            let (entries, positions): (Vec<_>, Vec<_>) = buffer.syntax_imenu_entries().into_iter().unzip();
            (entries, positions, buffer.point_char_index())
        };
        self.start_minibuffer("Go to item: ".into(), MinibufferKind::Completion(crate::completion::Completion::with_initial_selection(entries.clone(), 0)), MinibufferCallback::ConsultImenu { original_point, entries, positions });
    }

    fn start_consult_line(&mut self) {
        let (candidates, line_starts, original_point) = {
            let buffer = self.buffer();
            let original_point = buffer.point_char_index();
            let mut line_count = buffer.line_count();
            // Ropey exposes a final empty logical line after a trailing newline;
            // consult-line records only the text lines in that case.
            if line_count > 1 && buffer.line_text(line_count - 1).as_deref() == Some("") { line_count -= 1; }
            let start_line = buffer.point().0.min(line_count.saturating_sub(1));
            let mut lines = Vec::with_capacity(line_count);
            let mut offset = 0;
            for line in 0..line_count {
                let text = buffer.line_text(line).expect("line count bounds line text");
                lines.push((text.clone(), offset));
                offset += text.chars().count() + usize::from(line + 1 < line_count);
            }
            let mut ordered = Vec::with_capacity(line_count);
            ordered.extend_from_slice(&lines[start_line..]);
            ordered.extend_from_slice(&lines[..start_line]);
            let (candidates, line_starts): (Vec<_>, Vec<_>) = ordered.into_iter().unzip();
            (candidates, line_starts, original_point)
        };
        self.start_minibuffer("Go to line: ".into(), MinibufferKind::Completion(crate::completion::Completion::with_initial_selection(candidates, 0)), MinibufferCallback::ConsultLine { original_point, line_starts });
    }

    /// Rebuilds file candidates from the path the user is currently editing.
    /// Vertico changes the completion table after a trailing slash; the Ivy layout
    /// retains its prompt, but exposes the same entries for path-aware deletion.
    fn refresh_file_prompt_candidates(&mut self) {
        let input_and_directory = self.state.borrow().minibuffer.as_ref().and_then(|(minibuffer, callback)| match callback {
            MinibufferCallback::FindFile { directory } | MinibufferCallback::FindFileOtherWindow { directory } => Some((minibuffer.input().to_owned(), directory.clone())),
            _ => None,
        });
        let Some((input, directory)) = input_and_directory else { return; };
        // `~/` completes from HOME; a second slash resets to the filesystem root,
        // just as `expand-file-name` does for Vertico's directory completion.
        let edited_path = input.strip_prefix("~/").map_or_else(
            || directory.join(&input),
            |suffix| std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| directory.clone()).join(suffix),
        );
        let entered_directory = input.ends_with('/').then(|| normalize_directory(&edited_path)).filter(|path| path.is_dir());
        let candidate_directory = entered_directory.as_ref().unwrap_or(&directory);
        let mut candidates = file_candidates(candidate_directory);
        if entered_directory.is_some() && candidates.is_empty() { candidates = vec!["./".into(), "../".into()]; }
        let filter = if !input.is_empty() && entered_directory.is_none() { input.as_str() } else { "" };
        if let Some((minibuffer, _)) = self.state.borrow_mut().minibuffer.as_mut() {
            minibuffer.set_completion_candidates(candidates, filter);
        }
    }

    fn start_find_file(&mut self, directory: PathBuf) { self.start_find_file_with_callback(directory, false, false); }

    fn start_find_file_other_window(&mut self, directory: PathBuf) { self.start_find_file_with_callback(directory, true, false); }

    fn start_find_file_with_callback(&mut self, directory: PathBuf, other_window: bool, include_navigation: bool) {
        let mut candidates = if include_navigation { vec!["./".to_owned(), "../".to_owned()] } else { Vec::new() };
        candidates.extend(file_candidates(&directory));
        let home = std::env::var("HOME").ok();
        let shown = abbreviate_home(directory.to_string_lossy().trim_end_matches('/'), home.as_deref());
        let prompt = format!("Find file: {}/", shown.trim_end_matches('/'));
        let annotations = candidates.iter().filter_map(|candidate| {
            let path = directory.join(candidate.trim_end_matches('/'));
            fs::metadata(&path).ok().map(|metadata| (candidate.clone(), crate::marginalia::file(&path, &metadata)))
        }).collect();
        let history = file_history_candidates(&self.state.borrow().file_name_history, &directory);
        let callback = if other_window { MinibufferCallback::FindFileOtherWindow { directory } } else { MinibufferCallback::FindFile { directory } };
        let mut completion = crate::completion::Completion::with_style_and_display_sort(candidates, crate::completion::CompletionStyle::File, crate::completion::DisplaySort::HistoryLengthAlpha(history));
        completion.set_annotations(annotations);
        self.start_minibuffer(prompt, MinibufferKind::Completion(completion), callback);
    }

    fn finish_find_file(&mut self, directory: PathBuf, answer: &str, include_navigation: bool) {
        let path = directory.join(answer);
        if answer == "./" {
            // ivy finishes with the directory itself, which find-file opens in dired (dired-m7 L22).
            self.open_dired(normalize_directory(&directory));
        } else if answer.ends_with('/') {
            // Completion uses directory suffixes to continue the existing minibuffer flow.
            self.start_find_file_with_callback(normalize_directory(&path), false, include_navigation);
        } else if path.is_dir() {
            // C-x C-f visits an explicitly entered directory in Dired.
            self.open_dired(normalize_directory(&path));
        } else if let Err(error) = self.find_file(path) {
            self.state.borrow_mut().echo_message = error.to_string();
        }
    }

    fn start_switch_buffer_other_window(&mut self) {
        let names = self.state.borrow().buffers.names();
        self.start_minibuffer("Switch to buffer: ".into(), MinibufferKind::Completion(crate::completion::Completion::new(names)), MinibufferCallback::SwitchBufferOtherWindow);
    }

    fn start_switch_buffer(&mut self) {
        let state = self.state.borrow();
        let names = state.buffers.names();
        let default = state.buffers.other_buffer().map(Buffer::name).unwrap_or("").to_owned();
        drop(state);
        let completion = crate::completion::Completion::with_initial_selection(names, 1);
        self.start_minibuffer(format!("Switch to buffer (default {default}): "), MinibufferKind::Completion(completion), MinibufferCallback::SwitchBuffer);
    }

    fn open_undo_visualizer(&mut self) {
        let mut state = self.state.borrow_mut();
        if state.undo_visualizer.is_some() { return; }
        let source = state.buffers.current().name().to_owned();
        let opening_node = state.buffers.current().undo_tree_current_node();
        let point = state.buffers.current().point_char_index();
        state.windows.save_selected_point(point);
        let saved_windows = state.windows.clone();
        let (columns, lines) = state.frame_size;
        if let Err(error) = state.windows.split_selected(Axis::Horizontal, columns, lines) {
            state.echo_message = error;
            return;
        }
        state.windows.other_window();
        let visualizer = state.buffers.get_or_create("*undo-tree*");
        visualizer.set_mode_name("undo-tree-visualizer-mode");
        visualizer.set_read_only(false);
        let size = visualizer.size();
        let _ = visualizer.delete_range(0, size);
        visualizer.set_read_only(true);
        state.buffers.switch_to("*undo-tree*");
        state.windows.set_selected_buffer("*undo-tree*", 0);
        state.undo_visualizer = Some(UndoVisualizerSession { source, opening_node, saved_windows });
        drop(state);
        self.refresh_undo_visualizer();
    }

    fn navigate_undo_visualizer(&mut self, action: impl FnOnce(&mut Buffer) -> Result<(), String>) {
        let result = {
            let mut state = self.state.borrow_mut();
            let Some(source) = state.undo_visualizer.as_ref().map(|session| session.source.clone()) else { return; };
            action(state.buffers.get_mut(&source).expect("visualizer source buffer exists"))
        };
        if let Err(error) = result { self.command_error(error); }
        self.refresh_undo_visualizer();
    }

    fn refresh_undo_visualizer(&mut self) {
        let mut state = self.state.borrow_mut();
        let Some(source) = state.undo_visualizer.as_ref().map(|session| session.source.clone()) else { return; };
        let diagram = {
            let buffer = state.buffers.get(&source).expect("visualizer source buffer exists");
            crate::undo_visualizer::draw(buffer.undo_tree_nodes(), state.frame_size.0)
        };
        let current = state.buffers.get(&source).expect("visualizer source buffer exists").undo_tree_current_node();
        let buffer = state.buffers.get_mut("*undo-tree*").expect("visualizer buffer exists");
        buffer.set_read_only(false);
        let size = buffer.size();
        let _ = buffer.delete_range(0, size);
        buffer.insert_str(&diagram.text);
        let _ = buffer.set_point(diagram.points[current]);
        buffer.set_read_only(true);
        state.windows.save_selected_point(diagram.points[current]);
    }

    fn close_undo_visualizer(&mut self, abort: bool) {
        let mut state = self.state.borrow_mut();
        let Some(session) = state.undo_visualizer.take() else { return; };
        if abort
            && let Err(error) = state.buffers.get_mut(&session.source).expect("visualizer source buffer exists").undo_tree_restore(session.opening_node) {
            state.echo_message = error;
        }
        state.windows.restore(session.saved_windows);
        state.buffers.switch_to(&session.source);
        state.buffers.remove_noncurrent("*undo-tree*");
    }

    fn split_window(&mut self, axis: Axis) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        let point = state.buffers.current().point_char_index();
        state.windows.save_selected_point(point);
        let (columns, lines) = state.frame_size;
        state.windows.split_selected(axis, columns, lines)?;
        // A new split starts its selected pane at the buffer origin; otherwise
        // an insertion-built buffer whose point is at EOF makes first-row
        // mouse hits address an offscreen final line.
        let selected = state.windows.snapshots(columns, lines).into_iter().find(|window| window.selected).expect("selected window exists");
        state.windows.set_top_line(selected.id, 0);
        drop(state);
        self.record_window_layout();
        Ok(())
    }
    fn other_window(&mut self) {
        let mut state = self.state.borrow_mut();
        let point = state.buffers.current().point_char_index();
        state.windows.save_selected_point(point);
        state.windows.other_window();
        let name = state.windows.selected_buffer().to_owned();
        let point = state.windows.selected_point();
        state.buffers.switch_to(&name);
        let _ = state.buffers.current_mut().set_point(point);
        drop(state);
        self.record_window_layout();
    }
    fn windmove(&mut self, direction: crate::windows::Direction) {
        let mut state = self.state.borrow_mut();
        let point = state.buffers.current().point_char_index();
        // Point's line and column come from the rope; never copy the buffer (editing-m3 L6).
        let (point_line, point_column) = state.buffers.current().point();
        let (frame_columns, frame_lines) = state.frame_size;
        let selected_edges = state.windows.snapshots(frame_columns, frame_lines).into_iter().find(|window| window.selected).expect("selected window exists").edges;
        let point_coordinate = match direction {
            crate::windows::Direction::Left | crate::windows::Direction::Right => selected_edges[1] + point_line,
            crate::windows::Direction::Up | crate::windows::Direction::Down => selected_edges[0] + point_column,
        };
        state.windows.save_selected_point(point);
        if let Err(error) = state.windows.move_in_direction(direction, frame_columns, frame_lines, point_coordinate) {
            drop(state);
            self.command_error(error);
            return;
        }
        let name = state.windows.selected_buffer().to_owned();
        let point = state.windows.selected_point();
        state.buffers.switch_to(&name);
        let _ = state.buffers.current_mut().set_point(point);
        drop(state);
        self.record_window_layout();
    }
    fn record_window_layout(&mut self) {
        let mut state = self.state.borrow_mut();
        if !state.winner_enabled { return; }
        let next = state.windows.clone();
        let index = state.winner_index;
        state.winner_history.truncate(index + 1);
        state.winner_history.push(next);
        state.winner_index += 1;
    }
    fn restore_winner_layout(&mut self, windows: Windows) {
        let mut state = self.state.borrow_mut();
        state.windows = windows;
        let name = state.windows.selected_buffer().to_owned();
        let point = state.windows.selected_point();
        state.buffers.switch_to(&name);
        let _ = state.buffers.current_mut().set_point(point);
    }
    fn winner_undo(&mut self) {
        let configuration = {
            let mut state = self.state.borrow_mut();
            if !state.winner_enabled || state.winner_index == 0 {
                state.echo_message = "No further window configuration undo information".into();
                return;
            }
            state.winner_index -= 1;
            state.echo_message = format!("Winner undo ({} / {})", state.winner_index, state.winner_history.len());
            state.winner_history[state.winner_index].clone()
        };
        self.restore_winner_layout(configuration);
    }
    fn winner_redo(&mut self) {
        let configuration = {
            let mut state = self.state.borrow_mut();
            if !state.winner_enabled || state.winner_index + 1 >= state.winner_history.len() {
                state.echo_message = "No further window configuration redo information".into();
                return;
            }
            state.winner_index += 1;
            state.echo_message = "Winner undid undo".into();
            state.winner_history[state.winner_index].clone()
        };
        self.restore_winner_layout(configuration);
    }
    fn delete_window(&mut self) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        let current_point = state.buffers.current().point_char_index();
        state.windows.save_selected_point(current_point);
        state.windows.delete_selected()?;
        let name = state.windows.selected_buffer().to_owned();
        let point = state.windows.selected_point();
        state.buffers.switch_to(&name);
        state.buffers.current_mut().set_point(point)?;
        drop(state);
        self.record_window_layout();
        Ok(())
    }
    fn command_error(&mut self, error: String) {
        // Editor::UserError is a user-facing failure (Emacs `error`): echo its message without the class.
        let error = error.strip_prefix("Editor::UserError: ").map(str::to_owned).unwrap_or(error);
        let mut state = self.state.borrow_mut(); state.echo_message = error.clone(); state.last_command_error = Some(error);
    }
}

/// Resolves a Dired operation destination relative to its listing directory unless
/// the user supplied an absolute path. This lexical join does not follow a symlink.
fn dired_destination(directory: &Path, typed: &str) -> PathBuf {
    let path = Path::new(typed);
    if path.is_absolute() { path.to_path_buf() } else { directory.join(path) }
}

/// File-name completion candidates used by Dired file operations.
fn dired_file_candidates(directory: &Path) -> Vec<String> {
    let mut candidates = vec!["./".to_owned(), "../".to_owned()];
    let Ok(entries) = fs::read_dir(directory) else { return candidates; };
    let mut directories = Vec::new();
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() { directories.push(format!("{name}/")); } else { files.push(name); }
    }
    directories.sort();
    files.sort();
    candidates.extend(directories);
    candidates.extend(files);
    candidates
}

/// Vertico compares file history with the completion base removed, retaining only
/// the next path component (vertico-sort.el's `vertico-sort--history`).
fn file_history_candidates(history: &[PathBuf], directory: &Path) -> Vec<String> {
    history.iter().filter_map(|path| {
        let component = path.strip_prefix(directory).ok()?.components().next()?;
        let name = component.as_os_str().to_string_lossy().into_owned();
        let candidate = directory.join(&name);
        Some(if candidate.is_dir() { format!("{name}/") } else { name })
    }).collect()
}

fn record_history<T: PartialEq>(history: &mut Vec<T>, value: T) {
    // `read-from-minibuffer` skips only the current history head. With
    // history-delete-duplicates nil, add-to-history otherwise pushes a fresh
    // leading occurrence even when the value already appears later.
    if history.first() != Some(&value) { history.insert(0, value); }
}

fn report_clipboard_failure(state: &mut State, error: String) {
    if !state.clipboard_failure_reported {
        state.echo_message = format!("Clipboard error: {error}");
        state.clipboard_failure_reported = true;
    }
}

const CLIPBOARD_TIMEOUT: Duration = Duration::from_millis(500);

fn clipboard_get(state: &mut State) -> Result<String, String> {
    let clipboard = state.clipboard.take().ok_or_else(|| "clipboard unavailable after timeout".to_owned())?;
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || { let mut clipboard = clipboard; let result = clipboard.get_text(); let _ = sender.send((clipboard, result)); });
    match receiver.recv_timeout(CLIPBOARD_TIMEOUT) {
        Ok((clipboard, result)) => { state.clipboard = Some(clipboard); result }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err("clipboard operation timed out".into()),
        Err(error) => Err(format!("clipboard worker failed: {error}")),
    }
}

fn clipboard_set(state: &mut State, text: String) -> Result<(), String> {
    let clipboard = state.clipboard.take().ok_or_else(|| "clipboard unavailable after timeout".to_owned())?;
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || { let mut clipboard = clipboard; let result = clipboard.set_text(&text); let _ = sender.send((clipboard, result)); });
    match receiver.recv_timeout(CLIPBOARD_TIMEOUT) {
        Ok((clipboard, result)) => { state.clipboard = Some(clipboard); result }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err("clipboard operation timed out".into()),
        Err(error) => Err(format!("clipboard worker failed: {error}")),
    }
}

fn clipboard_get_primary(state: &mut State) -> Result<String, String> {
    let clipboard = state.clipboard.take().ok_or_else(|| "clipboard unavailable after timeout".to_owned())?;
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || { let mut clipboard = clipboard; let result = clipboard.get_primary_text(); let _ = sender.send((clipboard, result)); });
    match receiver.recv_timeout(CLIPBOARD_TIMEOUT) {
        Ok((clipboard, result)) => { state.clipboard = Some(clipboard); result }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err("clipboard operation timed out".into()),
        Err(error) => Err(format!("clipboard worker failed: {error}")),
    }
}

fn clipboard_set_primary(state: &mut State, text: String) -> Result<(), String> {
    let clipboard = state.clipboard.take().ok_or_else(|| "clipboard unavailable after timeout".to_owned())?;
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || { let mut clipboard = clipboard; let result = clipboard.set_primary_text(&text); let _ = sender.send((clipboard, result)); });
    match receiver.recv_timeout(CLIPBOARD_TIMEOUT) {
        Ok((clipboard, result)) => { state.clipboard = Some(clipboard); result }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err("clipboard operation timed out".into()),
        Err(error) => Err(format!("clipboard worker failed: {error}")),
    }
}

fn sync_kill_to_clipboard(state: &mut State) {
    let Some(text) = state.kill_ring.latest().map(str::to_owned) else { return; };
    match clipboard_set(state, text.clone()) {
        Ok(()) => state.last_clipboard_text = Some(text),
        Err(error) => report_clipboard_failure(state, error),
    }
}

fn sync_clipboard_to_kill_ring(state: &mut State) {
    match clipboard_get(state) {
        Ok(text) if state.last_clipboard_text.as_deref() != Some(text.as_str()) => {
            state.kill_ring.kill_new(text.clone());
            state.last_clipboard_text = Some(text);
        }
        Ok(_) => {}
        Err(error) => report_clipboard_failure(state, error),
    }
}

/// Reads the branch named in the most recent `checkout: moving from … to …`
/// entry written by Git itself.  This is metadata only; mutations still run via
/// `GitManager` and never wait on the UI thread.
fn previous_branch_from_reflog(repository: &Path) -> Option<String> {
    let git_dir = fs::read_to_string(repository.join(".git"))
        .ok()
        .and_then(|gitfile| gitfile.strip_prefix("gitdir: ").map(|path| repository.join(path.trim()).to_path_buf()))
        .unwrap_or_else(|| repository.join(".git"));
    fs::read_to_string(git_dir.join("logs/HEAD")).ok()?.lines().rev().find_map(|line| {
        let movement = line.split('\t').nth(1)?.strip_prefix("checkout: moving from ")?;
        movement.split_once(" to ").map(|(from, _)| from.to_owned())
    })
}

/// Finds the new-file line corresponding to point in a displayed unified diff hunk.
/// Removed lines do not advance the new-file location, matching Magit's right-side visit.
fn magit_hunk_line(contents: String, point: usize) -> Option<usize> {
    let mut offset = 0;
    let mut hunk = None;
    for line in contents.split_inclusive('\n') {
        let end = offset + line.chars().count();
        if line.starts_with("@@") {
            let range = line.split_whitespace().find(|part| part.starts_with('+'))?;
            let start = range.trim_start_matches('+').split(',').next()?.parse().ok()?;
            hunk = Some(start);
        }
        if point <= end { return hunk; }
        if let Some(line_number) = hunk.as_mut()
            && !line.starts_with('-') && !line.starts_with("@@") && !line.starts_with("\\")
        {
            *line_number += 1;
        }
        offset = end;
    }
    None
}

fn line_offset(contents: String, line: usize) -> usize {
    contents.lines().take(line.saturating_sub(1)).map(|line| line.chars().count() + 1).sum()
}

/// Resolves `.` and `..` lexically (without following symlinks), like Emacs's
/// `expand-file-name`; `..` at the root stays at the root.
fn file_candidates(directory: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(directory) else { return Vec::new(); };
    let mut directories = Vec::new();
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() { directories.push(format!("{name}/")); } else { files.push(name); }
    }
    // Vertico's default sort places shorter path components first, then compares
    // names alphabetically (the root recording has bin/ before boot/ and lib64/).
    let vertico_order = |left: &String, right: &String| left.chars().count().cmp(&right.chars().count()).then_with(|| left.cmp(right));
    directories.sort_by(vertico_order);
    files.sort_by(vertico_order);
    directories.into_iter().chain(files).collect()
}

pub fn normalize_directory(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() || normalized.as_os_str().is_empty() {
                    normalized.push("/");
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() { PathBuf::from("/") } else { normalized }
}

/// Emacs `abbreviate-file-name` for the home directory: `/home/me/x` -> `~/x`.
/// Only whole path components match (`/home/meow` is not under `/home/me`).
pub fn abbreviate_home(path: &str, home: Option<&str>) -> String {
    let Some(home) = home.map(|home| home.trim_end_matches('/')).filter(|home| !home.is_empty()) else {
        return path.to_owned();
    };
    match path.strip_prefix(home) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

fn file_mode(path: &Path) -> Result<u32, String> {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).map(|metadata| metadata.permissions().mode() & 0o777).map_err(|error| error.to_string())
}

fn apply_symbolic_mode(spec: &str, mode: u32) -> Result<u32, String> {
    if (spec.len() == 3 || spec.len() == 4) && let Ok(octal) = u32::from_str_radix(spec, 8) { return Ok(octal); }
    if spec.is_empty() || spec.chars().all(|character| character.is_ascii_digit()) { return Err(format!("Parse error in modes near ‘{spec}’")); }
    let mut result = mode;
    for clause in spec.split(',') {
        let operation = clause.find(['+', '-', '=']).ok_or_else(|| format!("Parse error in modes near ‘{clause}’"))?;
        let (who, rest) = clause.split_at(operation); let operator = rest.chars().next().unwrap(); let permissions = &rest[1..];
        if !permissions.chars().all(|character| matches!(character, 'r' | 'w' | 'x' | 'X' | 's' | 't')) { return Err(format!("Parse error in modes near ‘{clause}’")); }
        let classes: Vec<char> = if who.is_empty() { vec!['u', 'g', 'o'] } else { who.chars().collect() };
        if !classes.iter().all(|class| matches!(class, 'u' | 'g' | 'o' | 'a')) { return Err(format!("Parse error in modes near ‘{clause}’")); }
        let class_mask = |class| match class { 'u' => 0o700, 'g' => 0o070, 'o' => 0o007, 'a' => 0o777, _ => 0 };
        let mask = classes.iter().fold(0, |mask, class| mask | class_mask(*class));
        let mut bits = 0;
        for class in &classes { for shift in match class { 'u' => vec![6], 'g' => vec![3], 'o' => vec![0], 'a' => vec![6, 3, 0], _ => vec![] } {
            for permission in permissions.chars() { bits |= match permission {
                'r' => 4 << shift, 'w' => 2 << shift, 'x' => 1 << shift,
                'X' if mode & 0o111 != 0 => 1 << shift,
                's' if shift == 6 => 0o4000, 's' if shift == 3 => 0o2000,
                't' => 0o1000, _ => 0,
            }; }
        }}
        result = match operator { '+' => result | bits, '-' => result & !bits, '=' => (result & !mask) | bits, _ => unreachable!() };
    }
    Ok(result)
}

/// Atomically moves a file only when `new` did not exist at the instant of the move.
/// Linux's renameat2 provides the needed kernel check; hard-link plus unlink retains
/// no-replace semantics on filesystems which do not implement it.
fn no_replace_rename(old: &Path, new: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let old_name = CString::new(old.as_os_str().as_bytes()).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in file path"))?;
    let new_name = CString::new(new.as_os_str().as_bytes()).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in file path"))?;
    // SAFETY: both C strings are NUL-terminated and live through this syscall.
    if unsafe { libc::renameat2(libc::AT_FDCWD, old_name.as_ptr(), libc::AT_FDCWD, new_name.as_ptr(), libc::RENAME_NOREPLACE) } == 0 { return Ok(()); }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::EXDEV) => copy_then_link_no_replace(old, new),
        Some(libc::ENOSYS | libc::EINVAL) => no_replace_rename_from_link(old, new, fs::hard_link(old, new)),
        _ => Err(error),
    }
}

/// Completes the portable hard-link path.  Keeping its result as an argument lets the
/// EXDEV case be tested without mounting another filesystem.
fn no_replace_rename_from_link(old: &Path, new: &Path, link: io::Result<()>) -> io::Result<()> {
    match link {
        Ok(()) => {
            if let Err(error) = fs::remove_file(old) { let _ = fs::remove_file(new); return Err(error); }
            Ok(())
        }
        Err(error) if error.raw_os_error() == Some(libc::EXDEV) => copy_then_link_no_replace(old, new),
        Err(error) => Err(error),
    }
}

/// Copies within the destination filesystem, then publishes it with a hard link so the
/// final name is still an atomic no-replace operation.
fn copy_then_link_no_replace(old: &Path, new: &Path) -> io::Result<()> {
    use std::{fs::OpenOptions, sync::atomic::{AtomicUsize, Ordering}};
    static TEMPORARY: AtomicUsize = AtomicUsize::new(0);
    let directory = new.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "destination has no parent directory"))?;
    let temporary = directory.join(format!(".omashu-emacs-rename-{}-{}.tmp", std::process::id(), TEMPORARY.fetch_add(1, Ordering::Relaxed)));
    let result = (|| -> io::Result<()> {
        let mut input = fs::File::open(old)?;
        let permissions = input.metadata()?.permissions();
        let mut output = OpenOptions::new().write(true).create_new(true).open(&temporary)?;
        io::copy(&mut input, &mut output)?;
        output.set_permissions(permissions)?;
        output.sync_all()?;
        fs::hard_link(&temporary, new)?;
        fs::remove_file(&temporary)?;
        if let Err(error) = fs::remove_file(old) { let _ = fs::remove_file(new); return Err(error); }
        fs::File::open(directory)?.sync_all()
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result
}


fn host_action(state: &Rc<RefCell<State>>, name: &str, args: &[String]) -> Result<Option<String>, String> {
    match (name, args) {
        ("buffer_point", []) => Ok(Some(state.borrow().buffers.current().point_char_index().to_string())),
        ("buffer_goto", [position]) => {
            let position = parse_host_number(position, "position")?;
            state.borrow_mut().buffers.current_mut().set_point(position)?;
            Ok(None)
        }
        ("buffer_mark", []) => Ok(Some(state.borrow().buffers.current().mark_char_index().map_or_else(String::new, |mark| mark.to_string()))),
        ("buffer_region_active", []) => Ok(Some(state.borrow().buffers.current().region_active().to_string())),
        ("buffer_set_mark", [position]) => {
            let position = parse_host_number(position, "position")?;
            state.borrow_mut().buffers.current_mut().set_mark_at(position)?;
            Ok(None)
        }
        ("buffer_deactivate_mark", []) => {
            state.borrow_mut().buffers.current_mut().deactivate_mark();
            Ok(None)
        }
        ("buffer_line_beginning", [position]) => {
            let position = parse_host_number(position, "position")?;
            Ok(Some(state.borrow().buffers.current().line_beginning_at(position)?.to_string()))
        }
        ("buffer_line_end", [position]) => {
            let position = parse_host_number(position, "position")?;
            Ok(Some(state.borrow().buffers.current().line_end_at(position)?.to_string()))
        }
        ("buffer_current_column", []) => Ok(Some(state.borrow().buffers.current().current_column().to_string())),
        ("buffer_move_to_column", [column]) => {
            let column = parse_host_number(column, "column")?;
            state.borrow_mut().buffers.current_mut().move_to_column(column);
            Ok(None)
        }
        ("buffer_forward_line", [count]) => {
            let count = count.parse::<isize>().map_err(|_| format!("invalid line count {count:?}"))?;
            state.borrow_mut().buffers.current_mut().forward_line(count);
            Ok(None)
        }
        ("buffer_size", []) => Ok(Some(state.borrow().buffers.current().size().to_string())),
        ("buffer_substring", [start, end]) => {
            let start = parse_host_number(start, "start")?;
            let end = parse_host_number(end, "end")?;
            Ok(Some(state.borrow().buffers.current().substring(start, end)?))
        }
        ("buffer_insert", [text]) => {
            state.borrow_mut().buffers.current_mut().insert_str(text);
            Ok(None)
        }
        ("buffer_delete_region", [start, end]) => {
            let start = parse_host_number(start, "start")?;
            let end = parse_host_number(end, "end")?;
            state.borrow_mut().buffers.current_mut().delete_range(start, end)?;
            Ok(None)
        }
        ("buffer_id", []) => Ok(Some(state.borrow().buffers.current().id().to_string())),
        ("org_modern_mode", []) => {
            let mut state = state.borrow_mut();
            let buffer = state.buffers.current_mut();
            buffer.set_org_modern(!buffer.org_modern());
            Ok(Some(buffer.org_modern().to_string()))
        },
        ("buffer_local_get", [name]) => Ok(state.borrow().buffers.current().local_variable(name).map(str::to_owned)),
        ("buffer_local_set", [name, value]) => {
            state.borrow_mut().buffers.current_mut().set_local_variable(name.clone(), value.clone());
            Ok(None)
        }
        ("buffer_file_path", []) => Ok(Some(state.borrow().buffers.current().file_path().map(|path| path.display().to_string()).unwrap_or_default())),
        ("buffer_default_directory", []) => Ok(Some(state.borrow().buffers.current().default_directory().map(|path| path.display().to_string()).unwrap_or_default())),
        ("file_exists", []) => Ok(Some(state.borrow().buffers.current().file_path().is_some_and(Path::exists).to_string())),
        ("file_mode", []) => {
            let path = state.borrow().buffers.current().file_path().ok_or("buffer has no associated file")?.to_path_buf();
            let mode = file_mode(&path)?;
            let mut symbolic = String::from("-");
            for shift in [6, 3, 0] { for (bit, character) in [(4, 'r'), (2, 'w'), (1, 'x')] { symbolic.push(if mode & (bit << shift) != 0 { character } else { '-' }); } }
            Ok(Some(symbolic))
        },
        ("file_delete_current", [path]) => {
            let path = PathBuf::from(path);
            if !state.borrow().buffers.visits_exact_file(&path) { return Err(format!("File buffer is no longer visiting {}", path.display())); }
            if !path.exists() { return Ok(Some("false".into())); }
            fs::remove_file(&path).map_err(|error| error.to_string())?;
            let mut state = state.borrow_mut(); let was_current = state.buffers.remove_file_buffer(&path).expect("validated above");
            if was_current { let name = state.buffers.current().name().to_owned(); let point = state.buffers.current().point_char_index(); state.windows.set_selected_buffer(name, point); }
            Ok(Some("true".into()))
        }
        ("file_destination_path", [old, destination]) | ("file_destination_exists", [old, destination]) => {
            let old = PathBuf::from(old); let path = PathBuf::from(destination); let path = if path.is_absolute() { path } else { old.parent().unwrap_or(Path::new("/")).join(path) };
            if name == "file_destination_path" { Ok(Some(path.display().to_string())) } else { Ok(Some(path.exists().to_string())) }
        }
        ("file_rename_current", [old, destination, overwrite]) => {
            let old = PathBuf::from(old); if !state.borrow().buffers.visits_exact_file(&old) { return Err(format!("File buffer is no longer visiting {}", old.display())); }
            let path = PathBuf::from(destination); let new = if path.is_absolute() { path } else { old.parent().unwrap_or(Path::new("/")).join(path) };
            if new.parent().is_none_or(|parent| !parent.is_dir()) { return Err(format!("No such directory: {}", new.parent().unwrap_or(Path::new("")).display())); }
            let overwrite = overwrite == "true";
            let tracked = Command::new("git").arg("-C").arg(old.parent().unwrap_or(Path::new("/"))).args(["ls-files", "--error-unmatch", "--"]).arg(old.file_name().unwrap_or_default()).output().map(|output| output.status.success()).unwrap_or(false);
            if tracked {
                let mut command = Command::new("git"); command.arg("-C").arg(old.parent().unwrap_or(Path::new("/"))).arg("mv");
                if overwrite { command.arg("-f"); }
                let status = command.arg(&old).arg(&new).status().map_err(|error| error.to_string())?; if !status.success() { return Err(format!("git mv {} {} failed", old.display(), new.display())); }
            } else if overwrite { fs::rename(&old, &new).map_err(|error| error.to_string())?; }
            else { no_replace_rename(&old, &new).map_err(|error| error.to_string())?; }
            let mut state = state.borrow_mut();
            let (old_name, new_name) = {
                let buffer = state.buffers.file_buffer_mut(&old).expect("validated before rename");
                let old_name = buffer.name().to_owned();
                buffer.set_visited_file_name(new.clone());
                (old_name, buffer.name().to_owned())
            };
            state.windows.rename_buffer(&old_name, &new_name);
            Ok(Some(new.display().to_string()))
        }
        ("file_chmod_current", [path, spec]) => {
            use std::os::unix::fs::PermissionsExt;
            let path = PathBuf::from(path); if !state.borrow().buffers.visits_exact_file(&path) { return Err(format!("File buffer is no longer visiting {}", path.display())); }
            let mode = apply_symbolic_mode(spec, file_mode(&path)?)?;
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).map_err(|error| error.to_string())?;
            Ok(Some(format!("{:04o}", mode)))
        }
        ("kill_new", [text]) => {
            let mut state = state.borrow_mut();
            state.kill_ring.kill_new(text.clone());
            sync_kill_to_clipboard(&mut state);
            Ok(None)
        }
        ("insert", [text]) => {
            let mut state = state.borrow_mut();
            state.buffers.current_mut().insert_str(text);
            state.buffers.current_mut().deactivate_mark();
            state.last_command_was_kill = false;
            Ok(None)
        }
        ("bind", [keys, command]) => {
            let sequence = KeySequence::from_str(keys)?;
            let mut state = state.borrow_mut();
            state.keymap.bind(sequence, command);
            state.dispatcher = Dispatcher::new(state.keymap.clone());
            Ok(None)
        }
        ("bind_in_mode", [mode, keys, command]) => {
            let sequence = KeySequence::from_str(keys)?;
            state.borrow_mut().mode_keymaps.entry(mode.clone()).or_default().bind(sequence, command);
            Ok(None)
        }
        ("lsp_start", command) if !command.is_empty() => {
            state.borrow_mut().lsp_start_requests.push(command.to_vec());
            Ok(None)
        }
        ("rspec_screencasts_root", [path]) => {
            state.borrow_mut().rspec_screencasts_root = Some(PathBuf::from(path));
            Ok(None)
        }
        ("snippets_config_dir", [path]) => { state.borrow_mut().snippets_config_dir = Some(PathBuf::from(path)); Ok(None) }
        ("snippets_fallback_dir", [path]) => { state.borrow_mut().snippets_fallback_dir = Some(PathBuf::from(path)); Ok(None) }
        ("lsp_format", []) => {
            let id = state.borrow().buffers.current().id();
            state.borrow_mut().lsp_format_requests.push(id);
            Ok(None)
        }
        ("message", [message]) => {
            state.borrow_mut().echo_message.clone_from(message);
            Ok(None)
        }
        ("prefix_argument", []) => Ok(state.borrow().prefix_argument.map(|argument| argument.to_string())),
        ("counter_format", [format]) => {
            state.borrow_mut().counter_format = Some(format.clone());
            Ok(None)
        }
        ("sudo_command", command) if !command.is_empty() => {
            state.borrow_mut().sudo_command = command.to_vec();
            Ok(None)
        }
        ("sudo_open", [path, password]) => {
            let target = canonical_server_path(path);
            let command = state.borrow().sudo_command.clone();
            let output = sudo_run(&command, password, &["cat".into(), target.display().to_string()], &[])?;
            let contents = String::from_utf8(output).map_err(|_| "sudo helper returned non-UTF-8 text".to_owned())?;
            let mut state = state.borrow_mut();
            let buffer = Buffer::open_sudo(target, contents);
            let name = buffer.name().to_owned();
            let point = buffer.point_char_index();
            state.buffers.replace_current(buffer);
            state.windows.set_selected_buffer(name, point);
            Ok(None)
        }
        ("command", [command]) => {
            let mut state = state.borrow_mut();
            if !state.ruby_commands.contains(command) { state.ruby_commands.push(command.clone()); }
            Ok(None)
        }
        ("advice", [command]) => { state.borrow_mut().advised_commands.insert(command.clone()); Ok(None) }
        ("unadvice", [command]) => { state.borrow_mut().advised_commands.remove(command); Ok(None) }
        ("global_minor_mode", [name]) => Ok(Some(state.borrow().global_minor_modes.get(name).copied().unwrap_or(false).to_string())),
        ("global_minor_mode", [name, enabled]) => {
            state.borrow_mut().global_minor_modes.insert(name.clone(), enabled == "true");
            Ok(None)
        }
        ("run_command", [command]) => {
            let state_ref = state.borrow();
            let known = crate::keys::command_names().iter().any(|name| name == command)
                || early_dispatch_command(command)
                || state_ref.ruby_commands.iter().any(|name| name == command);
            drop(state_ref);
            if known {
                state.borrow_mut().ruby_request = Some(RubyRequest::RunCommand(command.clone()));
                Ok(Some("true".into()))
            } else {
                Ok(Some("false".into()))
            }
        }
        ("key_sequence", [prompt]) => {
            state.borrow_mut().ruby_request = Some(RubyRequest::KeySequence(prompt.clone()));
            Ok(None)
        }
        ("read_file_name", [prompt]) => {
            let old = state.borrow().buffers.current().file_path().ok_or("buffer has no associated file")?.to_path_buf();
            let directory = old.parent().unwrap_or(Path::new("/")).to_path_buf();
            let mut candidates = Vec::new();
            if let Ok(entries) = fs::read_dir(&directory) { for entry in entries.flatten() { let name = entry.file_name().to_string_lossy().into_owned(); candidates.push(if entry.path().is_dir() { format!("{name}/") } else { name }); } }
            candidates.sort();
            let mut state = state.borrow_mut();
            let history = file_history_candidates(&state.file_name_history, &directory);
            let mut minibuffer = Minibuffer::new(prompt, MinibufferKind::Completion(crate::completion::Completion::with_style_and_display_sort(candidates, crate::completion::CompletionStyle::File, crate::completion::DisplaySort::HistoryLengthAlpha(history))));
            minibuffer.set_input(old.file_name().unwrap_or_default().to_string_lossy().into_owned());
            state.minibuffer = Some((minibuffer, MinibufferCallback::Ruby));
            Ok(None)
        }
        ("data_read", [name]) => {
            validate_data_name(name)?;
            let path = state.borrow().data_directory.as_ref().map(|directory| directory.join(name));
            match path.map(fs::read_to_string).transpose() {
                Ok(Some(contents)) => Ok(Some(contents)),
                Ok(None) => Ok(None),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error.to_string()),
            }
        }
        ("data_write", [name, contents]) => {
            validate_data_name(name)?;
            let Some(directory) = state.borrow().data_directory.clone() else { return Ok(Some("false".into())); };
            write_data_atomically(&directory, name, contents).map_err(|error| error.to_string())?;
            Ok(Some("true".into()))
        }
        ("visit_file_at", [path, position]) => {
            let position = parse_host_number(position, "position")?;
            let mut state = state.borrow_mut();
            find_file_in_state(&mut state, Path::new(path)).map_err(|error| error.to_string())?;
            let point = position.min(state.buffers.current().size());
            state.buffers.current_mut().set_point(point)?;
            let name = state.buffers.current().name().to_owned();
            state.windows.set_selected_buffer(name, point);
            Ok(None)
        }
        ("read", [kind, prompt, candidates @ ..]) => {
            let kind = match kind.as_str() {
                "string" => MinibufferKind::String,
                "password" => MinibufferKind::Password,
                "completion" => MinibufferKind::Completion(crate::completion::Completion::new(candidates.to_vec())), 
                "yes-or-no" => MinibufferKind::YesOrNo,
                _ => return Err(format!("invalid minibuffer kind {kind}")),
            };
            let mut state = state.borrow_mut();
            if state.minibuffer.is_some() {
                state.echo_message = "Command attempted to use minibuffer while in minibuffer".into();
                return Err("Command attempted to use minibuffer while in minibuffer".into());
            }
            state.minibuffer = Some((Minibuffer::new(prompt, kind), MinibufferCallback::Ruby));
            Ok(None)
        }
        _ => Err(format!("invalid Editor host call {name}")),
    }
}

fn find_file_in_state(state: &mut State, path: &Path) -> io::Result<()> {
    let was_visited = state.buffers.visits_file(path);
    state.buffers.find_file(path)?;
    if !was_visited && state.global_minor_modes.get("save-place-mode").copied().unwrap_or(true) { restore_current_place(state); }
    if state.global_minor_modes.get("recentf-mode").copied().unwrap_or(true) && let Some(directory) = &state.data_directory {
        let path = state.buffers.current().file_path().expect("find_file selects a file buffer").to_path_buf();
        crate::recentf::record(&mut state.recent_files, &path);
        crate::recentf::write(&directory.join("recentf"), &state.recent_files);
    }
    let name = state.buffers.current().name().to_owned();
    let point = state.buffers.current().point_char_index();
    state.windows.set_selected_buffer(name, point);
    Ok(())
}

fn read_bookmarks(file: &Path) -> Vec<(String, PathBuf, usize)> {
    let Ok(contents) = fs::read_to_string(file) else { return Vec::new(); };
    contents.lines().filter_map(|line| {
        let mut fields = line.splitn(3, '\t');
        let (Some(name), Some(path), Some(position)) = (fields.next(), fields.next(), fields.next()) else { return None; };
        let position = position.parse().ok()?;
        Some((bookmark_unescape(name), PathBuf::from(bookmark_unescape(path)), position))
    }).collect()
}

fn bookmark_unescape(value: &str) -> String {
    value.replace("%0D", "\r").replace("%0A", "\n").replace("%09", "\t").replace("%25", "%")
}

fn validate_data_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return Err(format!("Editor::UserError: data file name must be a fixed leaf name: {name:?}"));
    }
    Ok(())
}

fn write_data_atomically(directory: &Path, name: &str, contents: &str) -> io::Result<()> {
    use std::{io::Write, sync::atomic::{AtomicUsize, Ordering}};
    static TEMPORARY: AtomicUsize = AtomicUsize::new(0);
    fs::create_dir_all(directory)?;
    let temporary = directory.join(format!(".{name}.omashu-emacs-{}-{}.tmp", std::process::id(), TEMPORARY.fetch_add(1, Ordering::Relaxed)));
    let result = (|| -> io::Result<()> {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, directory.join(name))?;
        fs::File::open(directory)?.sync_all()
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result
}

fn parse_host_number(value: &str, name: &str) -> Result<usize, String> {
    value.parse().map_err(|_| format!("invalid {name} {value:?}"))
}

/// ob-mermaid's temporary input file for one Babel run; deleted when the run ends.
fn mermaid_input_path(generation: u64) -> PathBuf { std::env::temp_dir().join(format!("omashu-emacs-mermaid-{}-{generation}.mmd", std::process::id())) }

#[cfg(test)]
mod no_replace_rename_tests {
    use super::no_replace_rename_from_link;
    use std::{fs, io};

    #[test]
    fn cross_device_link_failure_copies_without_replacing_destination() {
        let directory = tempfile::tempdir().unwrap(); let old = directory.path().join("old"); let new = directory.path().join("new");
        fs::write(&old, b"source bytes").unwrap();
        let exdev = io::Error::from_raw_os_error(libc::EXDEV);
        no_replace_rename_from_link(&old, &new, Err(exdev)).unwrap();
        assert_eq!(fs::read(&new).unwrap(), b"source bytes"); assert!(!old.exists());

        fs::write(&old, b"second source").unwrap(); fs::write(&new, b"destination survives").unwrap();
        let exdev = io::Error::from_raw_os_error(libc::EXDEV);
        assert!(no_replace_rename_from_link(&old, &new, Err(exdev)).is_err());
        assert_eq!(fs::read(&new).unwrap(), b"destination survives"); assert_eq!(fs::read(&old).unwrap(), b"second source");
    }
}