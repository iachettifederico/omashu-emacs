//! Internal Emacs-style kill ring. System clipboard integration is deliberately deferred.

/// Text killed or copied by editing commands, newest entry first.
#[derive(Debug, Default)]
pub struct KillRing {
    entries: Vec<String>,
}

impl KillRing {
    pub fn new() -> Self { Self::default() }

    /// Returns the most recently killed or copied text.
    pub fn latest(&self) -> Option<&str> { self.entries.first().map(String::as_str) }

    /// Starts a new kill-ring entry.
    pub fn kill_new(&mut self, text: impl Into<String>) {
        self.entries.insert(0, text.into());
    }

    /// Appends `text` to the newest entry, creating one when necessary.
    pub fn kill_append(&mut self, text: &str) {
        if let Some(latest) = self.entries.first_mut() { latest.push_str(text); }
        else { self.kill_new(text); }
    }
}
