// Shared by many test binaries; each uses only some helpers.
#![allow(dead_code)]
use std::{collections::BTreeMap, ffi::OsString, fs, path::{Path, PathBuf}, process::Command};

pub struct GitRepo {
    _temporary: tempfile::TempDir,
    root: PathBuf,
    environment: Vec<(OsString, OsString)>,
}

/// A temporary repository reconstructed solely from a Magit fixture's recorded
/// builder transcript.  It intentionally does not encode any case names or
/// repository contents; the recording supplies every Git invocation and write.
pub struct MagitReplayRepo {
    _temporary: tempfile::TempDir,
    repository: PathBuf,
    /// The recorded Git environment (fixed author, dates, isolated config) plus PATH.
    environment: Vec<(OsString, OsString)>,
}

impl MagitReplayRepo {
    pub fn from_setup_commands(commands: &[serde_json::Value]) -> Result<Self, String> {
        let temporary = tempfile::tempdir().map_err(|error| format!("temporary Magit repository: {error}"))?;
        let root = temporary.path().to_path_buf();
        fs::create_dir(root.join("home")).map_err(|error| format!("create recorded home: {error}"))?;
        let repository_name = commands.iter().find_map(|command| {
            (command.get("kind").and_then(serde_json::Value::as_str) == Some("git"))
                .then(|| command.get("directory").and_then(serde_json::Value::as_str)).flatten()
                .filter(|directory| *directory != ".")
        }).ok_or("setup has no repository Git command")?;
        let repository = checked_relative(&root, repository_name)?;
        let mut recorded_environment = Vec::new();
        for command in commands {
            match command.get("kind").and_then(serde_json::Value::as_str) {
                Some("write") => {
                    let path = command.get("path").and_then(serde_json::Value::as_str).ok_or("write has no path")?;
                    let contents = command.get("contents").and_then(serde_json::Value::as_str).ok_or("write has no contents")?;
                    let directory = command.get("directory").and_then(serde_json::Value::as_str)
                        .map(|directory| checked_relative(&root, directory)).transpose()?.unwrap_or_else(|| repository.clone());
                    let path = checked_relative(&directory, path)?;
                    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|error| format!("create write parent: {error}"))?; }
                    fs::write(path, contents).map_err(|error| format!("write recorded file: {error}"))?;
                }
                Some("git") => {
                    let directory = command.get("directory").and_then(serde_json::Value::as_str).ok_or("git has no directory")?;
                    let directory = checked_relative(&root, directory)?;
                    fs::create_dir_all(&directory).map_err(|error| format!("create Git directory: {error}"))?;
                    let args = command.get("args").and_then(serde_json::Value::as_array).ok_or("git has no args")?
                        .iter().map(|value| value.as_str().ok_or("non-string Git argument").map(|value| replace_root(value, &root))).collect::<Result<Vec<_>, _>>()?;
                    let environment = command.get("env").and_then(serde_json::Value::as_object).ok_or("git has no env")?;
                    let mut process = Command::new("git");
                    process.args(&args).current_dir(directory).env_clear();
                    // Git itself has already been resolved by Command; the transcript is the
                    // complete child environment, as it was in the recorder.
                    recorded_environment.clear();
                    for (key, value) in environment {
                        let value = replace_root(value.as_str().ok_or("non-string Git environment value")?, &root);
                        process.env(key, &value);
                        recorded_environment.push((OsString::from(key), OsString::from(value)));
                    }
                    let output = process.output().map_err(|error| format!("start recorded git {args:?}: {error}"))?;
                    if !output.status.success() { return Err(format!("recorded git {args:?} failed: {}", String::from_utf8_lossy(&output.stderr))); }
                }
                Some(kind) => return Err(format!("unsupported setup command kind {kind}")),
                None => return Err("setup command has no kind".into()),
            }
        }
        recorded_environment.extend(std::env::var_os("PATH").map(|path| (OsString::from("PATH"), path)));
        Ok(Self { _temporary: temporary, repository, environment: recorded_environment })
    }

    pub fn root(&self) -> &Path { &self.repository }
    pub fn environment(&self) -> Vec<(OsString, OsString)> { self.environment.clone() }

    pub fn git_output(&self, arguments: &[&str]) -> String {
        let output = Command::new("git").args(arguments).current_dir(&self.repository).output().expect("run replay Git command");
        assert!(output.status.success(), "git {arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).trim_end().to_owned()
    }
}

fn checked_relative(root: &Path, value: &str) -> Result<PathBuf, String> {
    let relative = Path::new(value);
    if relative.is_absolute() || relative.components().any(|component| matches!(component, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_))) {
        return Err(format!("recorded path is not relative: {value:?}"));
    }
    Ok(root.join(relative))
}

fn replace_root(value: &str, root: &Path) -> String {
    value.replace("<MAGIT-REPOS>", &root.to_string_lossy())
}

impl GitRepo {
    pub fn new() -> Self {
        let temporary = tempfile::tempdir().expect("temporary git repository");
        let root = temporary.path().join("repository");
        let home = temporary.path().join("home");
        fs::create_dir_all(&root).expect("repository directory");
        fs::create_dir(&home).expect("home directory");
        let environment = BTreeMap::from([
            (OsString::from("GIT_CONFIG_GLOBAL"), OsString::from("/dev/null")),
            (OsString::from("GIT_CONFIG_NOSYSTEM"), OsString::from("1")),
            (OsString::from("HOME"), home.into_os_string()),
            (OsString::from("PATH"), std::env::var_os("PATH").expect("test PATH")),
            (OsString::from("GIT_AUTHOR_NAME"), OsString::from("Test Author")),
            (OsString::from("GIT_AUTHOR_EMAIL"), OsString::from("test@example.invalid")),
            (OsString::from("GIT_COMMITTER_NAME"), OsString::from("Test Author")),
            (OsString::from("GIT_COMMITTER_EMAIL"), OsString::from("test@example.invalid")),
            (OsString::from("GIT_AUTHOR_DATE"), OsString::from("2001-02-03T04:05:06Z")),
            (OsString::from("GIT_COMMITTER_DATE"), OsString::from("2001-02-03T04:05:06Z")),
        ]).into_iter().collect();
        let repository = Self { _temporary: temporary, root, environment };
        repository.git(&["init", "-q", "--initial-branch=main"]);
        repository
    }

    pub fn root(&self) -> &Path { &self.root }
    pub fn environment(&self) -> Vec<(OsString, OsString)> { self.environment.clone() }
    pub fn git(&self, arguments: &[&str]) {
        let status = Command::new("git").args(arguments).current_dir(&self.root).env_clear().envs(self.environment.iter().cloned()).status().expect("run fixture git");
        assert!(status.success(), "git {arguments:?}");
    }

    pub fn git_output(&self, arguments: &[&str]) -> String {
        let output = Command::new("git").args(arguments).current_dir(&self.root).env_clear().envs(self.environment.iter().cloned()).output().expect("run fixture git");
        assert!(output.status.success(), "git {arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).expect("fixture Git output is UTF-8")
    }
}
