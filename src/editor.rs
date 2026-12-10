//! Window-independent editor core: buffer, keys, echo area, and mruby.

use std::{
    cell::{Ref, RefCell},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    str::FromStr,
};

use crate::{
    buffer::Buffer,
    keys::{default_global_keymap, run_builtin, self_insert, DispatchOutcome, Dispatcher, Key, KeySequence, Keymap},
    ruby::Ruby,
};

struct State {
    buffer: Buffer,
    keymap: Keymap,
    dispatcher: Dispatcher,
    echo_message: String,
}

/// The front-end-independent editor state and its Ruby configuration VM.
pub struct Editor {
    state: Rc<RefCell<State>>,
    ruby: Ruby,
}

impl Editor {
    /// Creates an editor around `buffer` with the standard global key bindings.
    pub fn new(buffer: Buffer) -> Result<Self, String> {
        let keymap = default_global_keymap();
        let state = Rc::new(RefCell::new(State {
            buffer,
            dispatcher: Dispatcher::new(keymap.clone()),
            keymap,
            echo_message: String::new(),
        }));
        let host_state = Rc::clone(&state);
        let ruby = Ruby::new(Box::new(move |name, args| host_action(&host_state, name, args)))?;
        Ok(Self { state, ruby })
    }

    /// Feeds a front-end-independent key event to the editor.
    pub fn handle_key(&mut self, key: Key) {
        let outcome = {
            let mut state = self.state.borrow_mut();
            state.echo_message.clear();
            state.dispatcher.feed(key)
        };
        match outcome {
            DispatchOutcome::Run(name) => self.run_command(&name),
            DispatchOutcome::SelfInsert(character) => {
                let mut state = self.state.borrow_mut();
                self_insert(character, &mut state.buffer);
            }
            DispatchOutcome::Pending(message) | DispatchOutcome::Undefined(message) => {
                self.state.borrow_mut().echo_message = message;
            }
        }
    }

    /// Evaluates Ruby source, showing any error in the echo area.
    pub fn eval(&mut self, code: &str, filename: &str) {
        if let Err(error) = self.ruby.eval(code, filename) {
            self.state.borrow_mut().echo_message = error;
        }
    }

    /// Loads an explicitly requested init file, reporting read and Ruby errors in the echo area.
    pub fn load_init(&mut self, path: impl AsRef<Path>) {
        let path = path.as_ref();
        match fs::read_to_string(path) {
            Ok(source) => self.eval(&source, &path.display().to_string()),
            Err(error) => self.state.borrow_mut().echo_message = format!("could not load {}: {error}", path.display()),
        }
    }

    /// Loads a default init file, silently ignoring a missing file.
    pub fn load_default_init(&mut self, path: impl AsRef<Path>) {
        let path = path.as_ref();
        match fs::read_to_string(path) {
            Ok(source) => self.eval(&source, &path.display().to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => self.state.borrow_mut().echo_message = format!("could not load {}: {error}", path.display()),
        }
    }

    /// Returns the default XDG configuration location for `init.rb`.
    pub fn default_init_path() -> Option<PathBuf> {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .map(|directory| directory.join("my-emacs/init.rb"))
    }

    /// Borrows the current buffer for drawing or inspection.
    pub fn buffer(&self) -> Ref<'_, Buffer> {
        Ref::map(self.state.borrow(), |state| &state.buffer)
    }

    /// Returns the current echo-area message.
    pub fn echo_message(&self) -> String {
        self.state.borrow().echo_message.clone()
    }

    fn run_command(&mut self, name: &str) {
        let builtin = {
            let mut state = self.state.borrow_mut();
            run_builtin(name, &mut state.buffer)
        };
        match builtin {
            Some(Ok(Some(message))) => self.state.borrow_mut().echo_message = message,
            Some(Ok(None)) => {}
            Some(Err(error)) => self.state.borrow_mut().echo_message = error,
            None => {
                if let Err(error) = self.ruby.run_command(name) {
                    self.state.borrow_mut().echo_message = error;
                }
            }
        }
    }
}

fn host_action(state: &Rc<RefCell<State>>, name: &str, args: &[String]) -> Result<Option<String>, String> {
    match (name, args) {
        ("insert", [text]) => {
            state.borrow_mut().buffer.insert_str(text);
            Ok(None)
        }
        ("bind", [keys, command]) => {
            let sequence = KeySequence::from_str(keys)?;
            let mut state = state.borrow_mut();
            state.keymap.bind(sequence, command);
            state.dispatcher = Dispatcher::new(state.keymap.clone());
            Ok(None)
        }
        ("message", [message]) => {
            state.borrow_mut().echo_message.clone_from(message);
            Ok(None)
        }
        _ => Err(format!("invalid Editor host call {name}")),
    }
}
