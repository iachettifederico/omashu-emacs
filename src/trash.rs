//! freedesktop.org trash support for local files.

use std::{
    env,
    ffi::OsStr,
    fs,
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Moves an existing file or directory into the user's freedesktop.org trash.
///
/// The operation is synchronous because the normal same-filesystem path is a local rename.
/// On `EXDEV`, it copies the source and removes it only after the copy succeeds.
pub fn move_to_trash(path: impl AsRef<Path>) -> io::Result<()> {
    let path = absolute_path(path.as_ref())?;
    let name = path.file_name().filter(|name| !name.is_empty()).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "trash target must have a file name")
    })?;
    let trash = trash_directory()?;
    fs::create_dir_all(&trash)?;
    set_private_directory_permissions(&trash)?;
    let files = trash.join("files");
    let info = trash.join("info");
    fs::create_dir_all(&files)?;
    fs::create_dir_all(&info)?;

    let entry_name = unique_name(name, &files, &info);
    let destination = files.join(&entry_name);
    let info_path = info.join(format!("{}.trashinfo", entry_name.to_string_lossy()));
    fs::write(&info_path, trash_info(&path)?)?;

    if let Err(error) = fs::rename(&path, &destination) {
        if is_cross_device(&error) {
            if let Err(copy_error) = copy_then_remove(&path, &destination) {
                let _ = fs::remove_file(&info_path);
                return Err(copy_error);
            }
        } else {
            let _ = fs::remove_file(&info_path);
            return Err(error);
        }
    }
    Ok(())
}

fn trash_directory() -> io::Result<PathBuf> {
    let data_home = env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| {
        env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
    }).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "XDG_DATA_HOME and HOME are unset"))?;
    Ok(data_home.join("Trash"))
}

fn absolute_path(path: &Path) -> io::Result<PathBuf> {
    if path.is_absolute() { Ok(path.to_path_buf()) } else { env::current_dir().map(|directory| directory.join(path)) }
}

fn unique_name(name: &OsStr, files: &Path, info: &Path) -> std::ffi::OsString {
    let name = name.to_string_lossy();
    let mut index = 1;
    loop {
        let candidate = if index == 1 { name.to_string() } else { format!("{name}.{index}") };
        if !files.join(&candidate).exists() && !info.join(format!("{candidate}.trashinfo")).exists() {
            return candidate.into();
        }
        index += 1;
    }
}

fn trash_info(path: &Path) -> io::Result<String> {
    Ok(format!("[Trash Info]\nPath={}\nDeletionDate={}\n", percent_encode_path(path), local_deletion_date()?))
}

fn percent_encode_path(path: &Path) -> String {
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut encoded = String::with_capacity(bytes.len());
    for &byte in bytes {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            encoded.push(hex(byte >> 4));
            encoded.push(hex(byte & 0x0f));
        }
    }
    encoded
}

fn hex(value: u8) -> char { match value { 0..=9 => (b'0' + value) as char, _ => (b'A' + value - 10) as char } }

#[cfg(unix)]
fn set_private_directory_permissions(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn set_private_directory_permissions(_: &Path) -> io::Result<()> { Ok(()) }

#[cfg(unix)]
fn is_cross_device(error: &io::Error) -> bool { error.raw_os_error() == Some(18) }

#[cfg(not(unix))]
fn is_cross_device(_: &io::Error) -> bool { false }

fn copy_then_remove(source: &Path, destination: &Path) -> io::Result<()> {
    if source.is_dir() {
        copy_directory(source, destination)?;
        fs::remove_dir_all(source)
    } else {
        fs::copy(source, destination)?;
        fs::remove_file(source)
    }
}

fn copy_directory(source: &Path, destination: &Path) -> io::Result<()> {
    fs::create_dir(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let child_destination = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() { copy_directory(&entry.path(), &child_destination)?; }
        else { fs::copy(entry.path(), child_destination)?; }
    }
    Ok(())
}

#[cfg(unix)]
fn local_deletion_date() -> io::Result<String> {
    #[repr(C)]
    struct Tm {
        tm_sec: i32, tm_min: i32, tm_hour: i32, tm_mday: i32, tm_mon: i32, tm_year: i32,
        tm_wday: i32, tm_yday: i32, tm_isdst: i32, tm_gmtoff: isize, tm_zone: *const std::ffi::c_char,
    }
    unsafe extern "C" { fn localtime_r(time: *const i64, result: *mut Tm) -> *mut Tm; }
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_err(io::Error::other)?.as_secs() as i64;
    let mut local = std::mem::MaybeUninit::<Tm>::uninit();
    // SAFETY: `seconds` and the writable `Tm` outlive this libc call; localtime_r initializes the result.
    if unsafe { localtime_r(&seconds, local.as_mut_ptr()) }.is_null() { return Err(io::Error::last_os_error()); }
    // SAFETY: a non-null localtime_r result initialized `local`.
    let local = unsafe { local.assume_init() };
    Ok(format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", local.tm_year + 1900, local.tm_mon + 1, local.tm_mday, local.tm_hour, local.tm_min, local.tm_sec))
}

#[cfg(not(unix))]
fn local_deletion_date() -> io::Result<String> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "local trash timestamps require Unix"))
}
