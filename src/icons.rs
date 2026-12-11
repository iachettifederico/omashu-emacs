//! Display-only Nerd Font icons for Dired names.
//!
//! Values were recorded with nerd-icons 20260117.1631 and nerd-icons-dired
//! 20251106.1840. The latter passes the full directory path to
//! `nerd-icons-icon-for-dir`. Its `nerd-icons-dir-icon-alist` has name rules
//! (including `code`, `desktop`, `documents`, `download`, and `\\.config`);
//! its decision first recognizes a directory's `.git` and symlink kinds.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiredIcon {
    Directory,
    DirectorySymlink,
    GitRepository,
    Code,
    Desktop,
    Documents,
    Downloads,
    Config,
    Regular,
    Symlink,
    Executable,
}

/// Selects nerd-icons' directory kind once when the listing is read.  The
/// source package's directory decision gives repository kind priority over a
/// matching basename (a git repository named Downloads uses the git icon).
pub fn icon_for_directory(path: &Path) -> DiredIcon {
    if std::fs::symlink_metadata(path).map(|metadata| metadata.file_type().is_symlink()).unwrap_or(false) {
        return DiredIcon::DirectorySymlink;
    }
    if path.join(".git").exists() { return DiredIcon::GitRepository; }
    match path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_ascii_lowercase().as_str() {
        "code" | "workspace" => DiredIcon::Code,
        "desktop" => DiredIcon::Desktop,
        "documents" => DiredIcon::Documents,
        name if name.contains("download") => DiredIcon::Downloads,
        ".config" => DiredIcon::Config,
        _ => DiredIcon::Directory,
    }
}

/// The icon selected by nerd-icons for the fixture types.
pub fn icon_for(kind: DiredIcon, name: &str) -> Option<char> {
    Some(match kind {
        DiredIcon::Directory => '\u{e6ad}', // nerd-icons-icon-for-dir fallback
        DiredIcon::DirectorySymlink => '\u{e0ed}', // nerd-icons-icon-for-dir symlink
        DiredIcon::GitRepository => '\u{f0401}', // `.git` directory
        DiredIcon::Code => '\u{f44f}',
        DiredIcon::Desktop => '\u{f4a9}',
        DiredIcon::Documents => '\u{f19f6}',
        DiredIcon::Downloads => '\u{f024d}',
        DiredIcon::Config => '\u{e5fc}',
        DiredIcon::Symlink => '\u{f016}', // nerd-icons-icon-for-file "link"
        DiredIcon::Regular | DiredIcon::Executable => match name.rsplit_once('.').map(|(_, ext)| ext) {
            Some("txt") => '\u{f15c}', // nerd-icons-icon-for-file
            Some("rb") => '\u{eb48}',
            Some("rs") => '\u{e7a8}',
            Some("sh") => '\u{e795}',
            _ => '\u{f016}',
        },
    })
}

/// Decides the display-only prefix without consulting renderer state.  The unavailable-font
/// path deliberately reserves no cells, so it cannot emit a tofu glyph or move point columns.
pub fn icon_prefix(kind: DiredIcon, name: &str, font_available: bool) -> String {
    if !font_available { return String::new(); }
    icon_for(kind, name).map(|icon| format!("{icon} ")).unwrap_or_default()
}
