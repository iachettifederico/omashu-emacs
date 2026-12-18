//! Recorded RSpec command construction and source/spec path mapping (M15 S4).

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action { Verify, VerifyAll, VerifySingle, Rerun, LastFailed }

/// Nearest project directory, identified by a Gemfile (RSpec's recorded root).
pub fn project_root(directory: &Path) -> PathBuf {
    directory.ancestors().find(|candidate| candidate.join("Gemfile").is_file() || candidate.join(".rspec").is_file()).unwrap_or(directory).to_path_buf()
}

pub fn screencasts_root(default: Option<&Path>) -> PathBuf {
    default.map(Path::to_path_buf).unwrap_or_else(|| std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("code/screencasts"))
}

pub fn is_screencasts(directory: &Path, root: &Path) -> bool { directory.starts_with(root) }

/// argv and working directory for the command recorded from rspec-mode.
pub fn command(action: Action, file: &Path, line: usize, directory: &Path, screencasts: &Path, last_failure: Option<&str>) -> (PathBuf, Vec<String>) {
    let root = project_root(directory);
    if is_screencasts(directory, screencasts) {
        return (root.clone(), vec![root.join("script/live-typing-rspec").display().to_string(), "--format".into(), "documentation".into(), file.display().to_string()]);
    }
    let mut argv = if root.join("Gemfile").is_file() { vec!["bundle".into(), "exec".into(), "rspec".into()] } else { vec!["rspec".into()] };
    match action {
        Action::LastFailed => {
            argv.extend(["--options".into(), root.join(".rspec").display().to_string()]);
            argv.push(last_failure.unwrap_or("--only-failures").into());
        }
        Action::Verify | Action::VerifyAll | Action::VerifySingle | Action::Rerun => {
            argv.extend(["--options".into(), root.join(".rspec").display().to_string()]);
            argv.push(match action {
                Action::VerifyAll | Action::Rerun => root.join("spec").display().to_string(),
                Action::VerifySingle => format!("{}:{line}", file.display()),
                _ => file.display().to_string(),
            });
        }
    }
    (root, argv)
}

/// The recorded rspec-mode toggle mappings.  A missing target is deliberately not created.
pub fn toggle(path: &Path, root: &Path) -> Option<PathBuf> {
    let relative = path.strip_prefix(root).ok()?;
    let text = relative.to_string_lossy();
    if let Some(source) = text.strip_prefix("spec/").and_then(|name| name.strip_suffix("_spec.rb")) {
        let target = if root.join("lib").join(format!("{source}.rb")).exists() { root.join("lib").join(format!("{source}.rb")) } else { root.join("app").join(format!("{source}.rb")) };
        return target.exists().then_some(target);
    }
    let source = text.strip_suffix(".rb")?;
    let target = if let Some(name) = source.strip_prefix("app/") { root.join("spec").join(format!("{name}_spec.rb")) } else if let Some(name) = source.strip_prefix("lib/") { root.join("spec").join(format!("{name}_spec.rb")) } else { root.join("spec").join(format!("{source}_spec.rb")) };
    target.exists().then_some(target)
}

/// RSpec's stack links are relative to the compilation directory.
pub fn error_at(line: &str) -> Option<(PathBuf, usize)> {
    let marker = if let Some(rest) = line.strip_prefix("     # ") { rest } else { line.strip_prefix("rspec ")? };
    let marker = marker.strip_prefix("./").unwrap_or(marker);
    let (path, rest) = marker.split_once(':')?;
    let digits = rest.chars().take_while(|character| character.is_ascii_digit()).collect::<String>();
    if digits.is_empty() { None } else { digits.parse().ok().map(|line| (PathBuf::from(path), line)) }
}
