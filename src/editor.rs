//! Window-independent editor core: buffer, keys, echo area, and mruby.

use std::{
    cell::{Ref, RefCell},
    fs,
    io,
    path::{Path, PathBuf},
    rc::Rc,
    str::FromStr,
};

use crate::{
    buffer::Buffer,
    buffers::BufferList,
    keys::{default_global_keymap, run_builtin, self_insert, DispatchOutcome, Dispatcher, Key, KeySequence, Keymap},
    minibuffer::{InputResult, Minibuffer, MinibufferKind, MinibufferView},
    ruby::Ruby,
};

struct State {
    buffers: BufferList,
    keymap: Keymap,
    dispatcher: Dispatcher,
    echo_message: String,
    /// A modified-buffer quit warning was shown; the next C-x C-c quits.
    quit_pending: bool,
    should_quit: bool,
    minibuffer: Option<(Minibuffer, MinibufferCallback)>,
}

enum MinibufferCallback {
    Rust(Box<dyn FnOnce(Option<String>)>),
    Ruby,
}

const QUIT_COMMAND: &str = "save-buffers-kill-terminal";
const MODIFIED_QUIT_WARNING: &str =
    "Buffer modified; C-x C-s to save, or C-x C-c again to quit without saving";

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
            buffers: BufferList::new(buffer),
            dispatcher: Dispatcher::new(keymap.clone()),
            keymap,
            echo_message: String::new(),
            quit_pending: false,
            should_quit: false,
            minibuffer: None,
        }));
        let host_state = Rc::clone(&state);
        let ruby = Ruby::new(Box::new(move |name, args| host_action(&host_state, name, args)))?;
        Ok(Self { state, ruby })
    }

    /// Feeds a front-end-independent key event to the editor.
    pub fn handle_key(&mut self, key: Key) {
        if self.state.borrow().minibuffer.is_some() {
            self.handle_minibuffer_key(key);
            return;
        }
        let outcome = {
            let mut state = self.state.borrow_mut();
            state.echo_message.clear();
            state.dispatcher.feed(key)
        };
        // Any completed command other than quit cancels a pending quit confirmation;
        // a prefix key (Pending) does not, so `C-x C-c` can be typed twice.
        if !matches!(&outcome, DispatchOutcome::Pending(_))
            && !matches!(&outcome, DispatchOutcome::Run(name) if name == QUIT_COMMAND)
        {
            self.state.borrow_mut().quit_pending = false;
        }
        match outcome {
            DispatchOutcome::Run(name) => self.run_command(&name),
            DispatchOutcome::SelfInsert(character) => {
                let mut state = self.state.borrow_mut();
                self_insert(character, state.buffers.current_mut());
            }
            DispatchOutcome::Pending(message) | DispatchOutcome::Undefined(message) => {
                self.state.borrow_mut().echo_message = message;
            }
        }
    }

    /// True once the user asked to quit; the front end should close.
    pub fn should_quit(&self) -> bool {
        self.state.borrow().should_quit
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
        Ref::map(self.state.borrow(), |state| state.buffers.current())
    }

    /// Returns open buffer names in most-recently-selected order.
    pub fn buffer_names(&self) -> Vec<String> {
        self.state.borrow().buffers.names()
    }

    /// Selects an open buffer by name.
    pub fn switch_to_buffer(&mut self, name: &str) -> bool {
        self.state.borrow_mut().buffers.switch_to(name)
    }

    /// Opens `path`, or selects its existing buffer when it is already open.
    pub fn find_file(&mut self, path: impl AsRef<Path>) -> io::Result<()> {
        self.state.borrow_mut().buffers.find_file(path).map(|_| ())
    }

    /// Returns the current echo-area message.
    pub fn echo_message(&self) -> String {
        self.state.borrow().echo_message.clone()
    }

    /// Returns a rendering snapshot of the active minibuffer, if any.
    pub fn minibuffer(&self) -> Option<MinibufferView> {
        self.state.borrow().minibuffer.as_ref().map(|(minibuffer, _)| minibuffer.view())
    }

    /// Starts an asynchronous minibuffer request. Its callback runs after the
    /// minibuffer has closed, with `None` when the user types C-g.
    pub fn read<F>(&mut self, prompt: impl Into<String>, kind: MinibufferKind, on_done: F)
    where F: FnOnce(Option<String>) + 'static {
        self.start_minibuffer(prompt.into(), kind, MinibufferCallback::Rust(Box::new(on_done)));
    }

    /// Forces an mruby collection; exposed for embedding and GC-safety tests.
    pub fn full_gc(&mut self) { self.ruby.full_gc(); }

    fn start_minibuffer(&mut self, prompt: String, kind: MinibufferKind, callback: MinibufferCallback) {
        let mut state = self.state.borrow_mut();
        if state.minibuffer.is_some() {
            state.echo_message = "Command attempted to use minibuffer while in minibuffer".into();
            return;
        }
        state.minibuffer = Some((Minibuffer::new(prompt, kind), callback));
    }

    fn handle_minibuffer_key(&mut self, key: Key) {
        let result = {
            let mut state = self.state.borrow_mut();
            let (minibuffer, _) = state.minibuffer.as_mut().expect("active minibuffer checked");
            minibuffer.handle_key(key)
        };
        match result {
            InputResult::Continue => {}
            InputResult::Message(message) => self.state.borrow_mut().echo_message = message,
            InputResult::Finish(answer) => {
                let callback = self.state.borrow_mut().minibuffer.take().expect("active minibuffer checked").1;
                if answer.is_none() { self.state.borrow_mut().echo_message = "Quit".into(); }
                match callback {
                    MinibufferCallback::Rust(callback) => callback(answer),
                    MinibufferCallback::Ruby => {
                        if let Err(error) = self.ruby.resume(answer.as_deref())
                            && answer.is_some()
                        {
                            self.state.borrow_mut().echo_message = error;
                        }
                    }
                }
            }
        }
    }

    fn run_command(&mut self, name: &str) {
        if name == QUIT_COMMAND {
            let mut state = self.state.borrow_mut();
            if !state.buffers.has_modified_file_buffer() || state.quit_pending {
                state.should_quit = true;
            } else {
                state.quit_pending = true;
                state.echo_message = MODIFIED_QUIT_WARNING.to_string();
            }
            return;
        }
        let builtin = {
            let mut state = self.state.borrow_mut();
            run_builtin(name, state.buffers.current_mut())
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
            state.borrow_mut().buffers.current_mut().insert_str(text);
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
        ("read", [kind, prompt, candidates @ ..]) => {
            let kind = match kind.as_str() {
                "string" => MinibufferKind::String,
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
