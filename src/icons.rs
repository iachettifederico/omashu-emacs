//! Display-only Nerd Font icons for Dired names.
//!
//! Values were recorded with nerd-icons 20260117.1631 and nerd-icons-dired
//! 20251106.1840.  The latter configures `nerd-icons-icon-for-dir` for
//! directories and `nerd-icons-icon-for-file` for file names.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiredIcon { Directory, Regular, Symlink, Executable }

/// The icon selected by nerd-icons for the fixture types.  A symlink has no
/// special branch in nerd-icons-dired and is therefore looked up as its name.
pub fn icon_for(kind: DiredIcon, name: &str) -> Option<char> {
    Some(match kind {
        DiredIcon::Directory => '\u{e6ad}', // nerd-icons-icon-for-dir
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
