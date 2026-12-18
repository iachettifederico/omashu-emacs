//! A GC-safe mruby embedding. Ruby values never leave the C shim; Rust only
//! keeps the VM pointer and refers to commands by their string names.

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_int, c_void},
    marker::PhantomData,
    ptr::{self, NonNull},
    rc::Rc,
};

type HostCallback = dyn FnMut(&str, &[String]) -> Result<Option<String>, String>;

#[repr(C)]
struct RubyVm {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn ruby_open(context: *mut c_void, callback: HostTrampoline) -> *mut RubyVm;
    fn ruby_close(vm: *mut RubyVm);
    fn ruby_eval(
        vm: *mut RubyVm,
        code: *const c_char,
        length: usize,
        filename: *const c_char,
        result: *mut *mut c_char,
    ) -> c_int;
    fn ruby_call_editor(vm: *mut RubyVm, name: *const c_char, result: *mut *mut c_char) -> c_int;
    fn ruby_call_editor_bridge(vm: *mut RubyVm, name: *const c_char, result: *mut *mut c_char) -> c_int;
    fn ruby_resume_editor(vm: *mut RubyVm, answer: *const c_char, result: *mut *mut c_char) -> c_int;
    fn ruby_full_gc(vm: *mut RubyVm);
    fn ruby_string_free(value: *mut c_char);
    fn malloc(size: usize) -> *mut c_void;
}

type HostTrampoline = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *const *const c_char,
    usize,
    *mut *mut c_char,
    *mut *const c_char,
) -> c_int;

struct Host {
    callback: Box<HostCallback>,
}

thread_local! {
    // C copies this before it raises, so it remains valid until this callback returns.
    static LAST_HOST_ERROR: RefCell<Option<CString>> = const { RefCell::new(None) };
}

/// An mruby VM with its host callback. It is deliberately !Send and !Sync.
pub struct Ruby {
    vm: NonNull<RubyVm>,
    host: Box<Host>,
    _not_send: PhantomData<Rc<()>>,
}

impl Ruby {
    pub fn new(host: Box<HostCallback>) -> Result<Self, String> {
        let mut host = Box::new(Host { callback: host });
        let vm = unsafe { ruby_open((&mut *host) as *mut Host as *mut c_void, host_callback) };
        let vm = NonNull::new(vm).ok_or_else(|| "failed to open mruby VM".to_owned())?;
        let mut ruby = Self { vm, host, _not_send: PhantomData };
        ruby.eval(include_str!("prelude.rb"), "<omashu-emacs prelude>")?;
        Ok(ruby)
    }

    /// Loads the editor-owned Ruby commands after the host state exists and before init.rb.
    pub fn load_editing_runtime(&mut self) -> Result<(), String> {
        self.eval(include_str!("runtime/editing.rb"), "<omashu-emacs runtime/editing.rb>")?;
        self.eval(include_str!("runtime/ruby_paths.rb"), "<omashu-emacs runtime/ruby_paths.rb>")?;
        self.eval(include_str!("runtime/formatting.rb"), "<omashu-emacs runtime/formatting.rb>")?;
        self.eval(include_str!("runtime/lsp.rb"), "<omashu-emacs runtime/lsp.rb>")?;
        self.eval(include_str!("runtime/dead_characters.rb"), "<omashu-emacs runtime/dead_characters.rb>")?;
        self.eval(include_str!("runtime/define_key.rb"), "<omashu-emacs runtime/define_key.rb>")?;
        self.eval(include_str!("runtime/bookmarks.rb"), "<omashu-emacs runtime/bookmarks.rb>")?;
        self.eval(include_str!("runtime/sudo_edit.rb"), "<omashu-emacs runtime/sudo_edit.rb>")?;
        self.eval(include_str!("runtime/org_templates.rb"), "<omashu-emacs runtime/org_templates.rb>")?;
        self.eval(include_str!("runtime/org_shots.rb"), "<omashu-emacs runtime/org_shots.rb>")?;
        self.eval(include_str!("runtime/org_modern.rb"), "<omashu-emacs runtime/org_modern.rb>")?;
        self.eval(include_str!("runtime/global_minor_modes.rb"), "<omashu-emacs runtime/global_minor_modes.rb>")?;
        self.eval(include_str!("runtime/engine_entries.rb"), "<omashu-emacs runtime/engine_entries.rb>").map(|_| ())
    }

    pub fn eval(&mut self, code: &str, filename: &str) -> Result<String, String> {
        let filename = c_string(filename)?;
        let mut result = ptr::null_mut();
        let ok = unsafe {
            ruby_eval(
                self.vm.as_ptr(),
                code.as_ptr().cast(),
                code.len(),
                filename.as_ptr(),
                &mut result,
            )
        };
        self.take_result(ok, result)
    }

    pub fn run_command(&mut self, name: &str) -> Result<(), String> {
        let name = c_string(name)?;
        let mut result = ptr::null_mut();
        let ok = unsafe { ruby_call_editor(self.vm.as_ptr(), name.as_ptr(), &mut result) };
        self.take_result(ok, result).map(|_| ())
    }

    pub fn run_command_bridge(&mut self, name: &str) -> Result<(), String> {
        let name = c_string(name)?;
        let mut result = ptr::null_mut();
        let ok = unsafe { ruby_call_editor_bridge(self.vm.as_ptr(), name.as_ptr(), &mut result) };
        self.take_result(ok, result).map(|_| ())
    }

    pub fn resume(&mut self, answer: Option<&str>) -> Result<(), String> {
        let answer = answer.map(c_string).transpose()?;
        let mut result = ptr::null_mut();
        let ok = unsafe {
            ruby_resume_editor(self.vm.as_ptr(), answer.as_ref().map_or(ptr::null(), |value| value.as_ptr()), &mut result)
        };
        self.take_result(ok, result).map(|_| ())
    }

    pub fn full_gc(&mut self) {
        unsafe { ruby_full_gc(self.vm.as_ptr()) }
    }

    fn take_result(&self, ok: c_int, result: *mut c_char) -> Result<String, String> {
        // Keep the callback allocation alive for the VM's entire lifetime.
        let _ = &self.host;
        if result.is_null() {
            return Err("mruby returned no result".to_owned());
        }
        let text = unsafe { CStr::from_ptr(result).to_string_lossy().into_owned() };
        unsafe { ruby_string_free(result) };
        if ok != 0 { Ok(text) } else { Err(text) }
    }
}

impl Drop for Ruby {
    fn drop(&mut self) {
        unsafe { ruby_close(self.vm.as_ptr()) }
    }
}

unsafe extern "C" fn host_callback(
    context: *mut c_void,
    name: *const c_char,
    args: *const *const c_char,
    argc: usize,
    result: *mut *mut c_char,
    error: *mut *const c_char,
) -> c_int {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let host = unsafe { &mut *(context as *mut Host) };
        let name = unsafe { CStr::from_ptr(name).to_string_lossy() };
        let args = unsafe { std::slice::from_raw_parts(args, argc) }
            .iter()
            .map(|arg| unsafe { CStr::from_ptr(*arg).to_string_lossy().into_owned() })
            .collect::<Vec<_>>();
        (host.callback)(&name, &args)
    }));

    match outcome {
        Ok(Ok(Some(value))) => match CString::new(value) {
            Ok(value) => {
                let bytes = value.as_bytes_with_nul();
                let copy = unsafe { malloc(bytes.len()) }.cast::<c_char>();
                if copy.is_null() {
                    set_host_error(error, "out of memory returning host value");
                    0
                } else {
                    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr().cast(), copy, bytes.len()) };
                    unsafe { *result = copy };
                    1
                }
            }
            Err(_) => {
                set_host_error(error, "host callback returned a string containing NUL");
                0
            }
        },
        Ok(Ok(None)) => 1,
        Ok(Err(message)) => {
            set_host_error(error, &message);
            0
        }
        Err(_) => {
            set_host_error(error, "host callback panicked");
            0
        }
    }
}

fn set_host_error(output: *mut *const c_char, message: &str) {
    LAST_HOST_ERROR.with(|slot| {
        let message = CString::new(message).unwrap_or_else(|_| CString::new("host callback failed").unwrap());
        *slot.borrow_mut() = Some(message);
        unsafe { *output = slot.borrow().as_ref().unwrap().as_ptr() };
    });
}

fn c_string(value: &str) -> Result<CString, String> {
    CString::new(value).map_err(|_| "string contains an interior NUL byte".to_owned())
}
