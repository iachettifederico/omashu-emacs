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

    /// Returns an entry by newest-first position, for yank-pop cycling.
    pub fn get(&self, index: usize) -> Option<&str> { self.entries.get(index).map(String::as_str) }

    /// Number of entries currently available for yanking.
    pub fn len(&self) -> usize { self.entries.len() }

    /// True when the ring contains no entries.
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }

    /// A newest-first snapshot for completion candidates.
    pub fn entries(&self) -> Vec<String> { self.entries.clone() }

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
