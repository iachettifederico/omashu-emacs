use std::{collections::BTreeMap, ffi::OsString, fs, path::{Path, PathBuf}, process::Command};

pub struct GitRepo {
    _temporary: tempfile::TempDir,
    root: PathBuf,
    environment: Vec<(OsString, OsString)>,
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
}
