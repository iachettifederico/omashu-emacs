//! A small data-driven transient menu engine.
//!
//! A transient is an ephemeral, non-selected popup buffer.  It owns its infix
//! state while displayed and maps a key either to an infix toggle or a suffix.

#[derive(Clone, Debug)]
pub struct Infix {
    pub key: char,
    pub argument: &'static str,
    pub description: &'static str,
}

#[derive(Clone, Debug)]
pub struct Suffix {
    pub key: char,
    pub description: &'static str,
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub name: &'static str,
    pub infixes: &'static [Infix],
    pub suffixes: &'static [Suffix],
    pub height: usize,
}

#[derive(Clone, Debug)]
pub struct Active {
    pub menu: Menu,
    arguments: Vec<&'static str>,
}

const COMMIT_INFIXES: &[Infix] = &[
    Infix {
        key: 'a',
        argument: "--all",
        description: "Stage all modified and deleted files",
    },
    Infix {
        key: 'e',
        argument: "--allow-empty",
        description: "Allow empty commit",
    },
    Infix {
        key: 'v',
        argument: "--verbose",
        description: "Show diff of changes to be committed",
    },
    Infix {
        key: 'n',
        argument: "--no-verify",
        description: "Disable hooks",
    },
];
const NO_INFIXES: &[Infix] = &[];
const COMMIT_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'c',
        description: "Commit",
    },
    Suffix {
        key: 'a',
        description: "Amend",
    },
];
const PUSH_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'p',
        description: "pushremote",
    },
    Suffix {
        key: 'u',
        description: "upstream",
    },
    Suffix {
        key: 'e',
        description: "elsewhere",
    },
];
const PULL_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'p',
        description: "pushremote",
    },
    Suffix {
        key: 'u',
        description: "upstream",
    },
    Suffix {
        key: 'e',
        description: "elsewhere",
    },
];
const FETCH_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'p',
        description: "pushremote",
    },
    Suffix {
        key: 'u',
        description: "upstream",
    },
    Suffix {
        key: 'a',
        description: "all remotes",
    },
];
const LOG_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'l',
        description: "current branch",
    },
    Suffix {
        key: 'o',
        description: "other",
    },
];
const DIFF_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'd',
        description: "working tree",
    },
    Suffix {
        key: 'r',
        description: "range",
    },
];
const BRANCH_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'b',
        description: "Checkout",
    },
    Suffix {
        key: 'c',
        description: "Create",
    },
];
const STASH_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'z',
        description: "both",
    },
    Suffix {
        key: 'p',
        description: "Pop",
    },
];
const REBASE_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'r',
        description: "elsewhere",
    },
    Suffix {
        key: 'i',
        description: "interactive",
    },
];
const REVERT_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'v',
        description: "revert",
    },
    Suffix {
        key: 'r',
        description: "revert and reword",
    },
];
const IGNORE_SUFFIXES: &[Suffix] = &[
    Suffix {
        key: 'i',
        description: "file",
    },
    Suffix {
        key: 'I',
        description: "pattern",
    },
];

pub fn menu(key: char) -> Option<Menu> {
    let (name, infixes, suffixes, height) = match key {
        'c' => ("Commit", COMMIT_INFIXES, COMMIT_SUFFIXES, 16),
        'P' => ("Push", NO_INFIXES, PUSH_SUFFIXES, 19),
        'F' => ("Pull", NO_INFIXES, PULL_SUFFIXES, 15),
        'f' => ("Fetch", NO_INFIXES, FETCH_SUFFIXES, 18),
        'l' => ("Log", NO_INFIXES, LOG_SUFFIXES, 19),
        'd' => ("Diff", NO_INFIXES, DIFF_SUFFIXES, 19),
        'b' => ("Branch", NO_INFIXES, BRANCH_SUFFIXES, 19),
        'z' => ("Stash", NO_INFIXES, STASH_SUFFIXES, 9),
        'r' => ("Rebase", NO_INFIXES, REBASE_SUFFIXES, 19),
        'V' => ("Revert", NO_INFIXES, REVERT_SUFFIXES, 9),
        'i' => ("Ignore", NO_INFIXES, IGNORE_SUFFIXES, 9),
        _ => return None,
    };
    Some(Menu {
        name,
        infixes,
        suffixes,
        height,
    })
}

impl Active {
    pub fn new(menu: Menu) -> Self {
        Self {
            menu,
            arguments: Vec::new(),
        }
    }

    pub fn toggle(&mut self, key: char) -> bool {
        let Some(infix) = self.menu.infixes.iter().find(|infix| infix.key == key) else {
            return false;
        };
        if let Some(index) = self
            .arguments
            .iter()
            .position(|argument| *argument == infix.argument)
        {
            self.arguments.remove(index);
        } else {
            self.arguments.push(infix.argument);
        }
        true
    }

    pub fn arguments(&self) -> &[&'static str] {
        &self.arguments
    }

    /// Plain text deliberately mirrors transient's compact key/description display.
    pub fn render(&self) -> String {
        let mut text = format!("{}\n\n", self.menu.name);
        if !self.menu.infixes.is_empty() {
            text.push_str("Arguments\n");
            for infix in self.menu.infixes {
                let state = if self.arguments.contains(&infix.argument) {
                    "*"
                } else {
                    " "
                };
                text.push_str(&format!("{state}{}  {}\n", infix.key, infix.description));
            }
            text.push('\n');
        }
        for suffix in self.menu.suffixes {
            text.push_str(&format!("{}  {}\n", suffix.key, suffix.description));
        }
        text
    }
}
