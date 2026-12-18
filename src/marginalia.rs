//! Marginalia-style completion annotations kept separate from matching candidates.

use std::{fs::Metadata, path::Path, time::{SystemTime, UNIX_EPOCH}};

use crate::buffer::Buffer;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceSpan {
    /// Character offsets within the annotation text, never bytes.
    pub start: usize,
    pub end: usize,
    pub face: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Annotation {
    pub text: String,
    /// Optional zero-based annotation start column. Rows shorter than it are padded.
    pub column: Option<usize>,
    pub spans: Vec<FaceSpan>,
}

pub fn command(name: &str) -> Option<Annotation> {
    let (binding, documentation) = match name {
        "forward-char" => (Some("C-f"), "Move point N characters forward (backward if N is negative)."),
        "delete-forward-char" => (Some("<deletechar>"), "Delete the following N characters (previous if N is negative)."),
        "backward-char" => (Some("C-b"), "Move point N characters backward (forward if N is negative)."),
        "find-file" => (Some("C-x C-f"), "Edit file FILENAME."),
        "consult-buffer" => (Some("C-x b"), "Switch to a buffer, recent file, or bookmark."),
        "consult-buffer-other-window" => (Some("C-x 4 b"), "Switch to a buffer in another window."),
        "consult-find" => (Some("C-c f"), "Find a file in the current project."),
        "consult-ripgrep" => (Some("C-c r"), "Search the current project with ripgrep."),
        _ => return None,
    };
    let text = match binding { Some(binding) => format!(" ({binding})   {documentation}"), None => format!("   {documentation}") };
    let mut spans = vec![FaceSpan { start: 0, end: 1, face: "nil".into() }];
    if let Some(binding) = binding {
        let end = binding.chars().count() + 3;
        spans.push(FaceSpan { start: 1, end, face: "marginalia-key".into() });
        spans.push(FaceSpan { start: end, end: end + 3, face: "nil".into() });
        spans.push(FaceSpan { start: end + 3, end: text.chars().count(), face: "marginalia-documentation".into() });
    }
    Some(Annotation { text: truncate(text, 78), column: None, spans: truncate_spans(spans, 78) })
}

pub fn file(path: &Path, metadata: &Metadata) -> Annotation {
    let modes = file_modes(metadata);
    let size = metadata.len();
    let date = metadata.modified().ok().map(date).unwrap_or_else(|| "1970 Jan 01".into());
    let text = format!("   {modes}   {size:>6}   {date}  ");
    let mut spans = vec![FaceSpan { start: 0, end: 3, face: "nil".into() }];
    let permission_faces = [
        (3, 4, "marginalia-file-priv-no"), (4, 5, "marginalia-file-priv-read"),
        (5, 6, "marginalia-file-priv-write"), (6, 7, "marginalia-file-priv-no"),
        (7, 8, "marginalia-file-priv-read"), (8, 10, "marginalia-file-priv-no"),
        (10, 11, "marginalia-file-priv-read"), (11, 13, "marginalia-file-priv-no"),
    ];
    spans.extend(permission_faces.into_iter().map(|(start, end, face)| FaceSpan { start, end, face: face.into() }));
    spans.push(FaceSpan { start: 13, end: 15, face: "nil".into() });
    spans.push(FaceSpan { start: 15, end: 22, face: "marginalia-size".into() });
    spans.push(FaceSpan { start: 22, end: 24, face: "nil".into() });
    spans.push(FaceSpan { start: 24, end: 36, face: "marginalia-date".into() });
    spans.push(FaceSpan { start: 36, end: 38, face: "nil".into() });
    let _ = path; // retained so callers must supply metadata for the displayed entry.
    Annotation { text, column: None, spans }
}

pub fn buffer(buffer: &Buffer) -> Annotation {
    let flags = if buffer.name() == "*Messages*" { "%*-" } else if buffer.is_modified() { "**-" } else { "---" };
    let size = buffer.size();
    let mode = if buffer.name() == "*Messages*" { "Messages".into() } else { mode_name(buffer.mode_name()) };
    let file = buffer.file_path().map(short_path).unwrap_or_default();
    let text = format!("   {flags}  {size:<8} {mode:<22}{file:<30}");
    let mode_start = 17;
    let file_start = 39;
    Annotation { text, column: Some(buffer.name().chars().count() + 1), spans: vec![
        FaceSpan { start: 0, end: 3, face: "nil".into() },
        FaceSpan { start: 3, end: 6, face: "marginalia-modified".into() },
        FaceSpan { start: 6, end: 8, face: "nil".into() },
        FaceSpan { start: 8, end: 8 + size.to_string().chars().count(), face: "marginalia-size".into() },
        FaceSpan { start: 8 + size.to_string().chars().count(), end: mode_start, face: "nil".into() },
        FaceSpan { start: mode_start, end: mode_start + mode.chars().count(), face: "marginalia-mode".into() },
        FaceSpan { start: mode_start + mode.chars().count(), end: file_start, face: "nil".into() },
        FaceSpan { start: file_start, end: file_start + 30, face: "marginalia-file-name".into() },
    ] }
}

fn truncate(text: String, width: usize) -> String {
    let characters = text.chars().collect::<Vec<_>>();
    if characters.len() <= width { return text; }
    characters[..width.saturating_sub(1)].iter().collect::<String>() + "…"
}
fn truncate_spans(spans: Vec<FaceSpan>, width: usize) -> Vec<FaceSpan> { spans.into_iter().filter_map(|mut span| { span.start = span.start.min(width); span.end = span.end.min(width); (span.start < span.end).then_some(span) }).collect() }
fn mode_name(mode: &str) -> String { match mode { "fundamental-mode" => "Fundamental".into(), "lisp-interaction-mode" => "Lisp Interaction".into(), "ruby-mode" => "Ruby".into(), other => other.trim_end_matches("-mode").replace('-', " ") } }
fn short_path(path: &Path) -> String { let path = path.display().to_string(); let count = path.chars().count(); if count <= 30 { path } else { format!("…{}", path.chars().skip(count - 29).collect::<String>()) } }
fn file_modes(metadata: &Metadata) -> String {
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let mode = metadata.permissions().mode(); let bits = [(0o400, 'r'), (0o200, 'w'), (0o100, 'x'), (0o040, 'r'), (0o020, 'w'), (0o010, 'x'), (0o004, 'r'), (0o002, 'w'), (0o001, 'x')]; format!("-{}", bits.into_iter().map(|(bit, letter)| if mode & bit != 0 { letter } else { '-' }).collect::<String>()) }
    #[cfg(not(unix))] { "----------".into() }
}
fn date(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04} {} {day:02}", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][month as usize - 1])
}
fn civil_from_days(days: i64) -> (i64, u32, u32) { let z = days + 719_468; let era = if z >= 0 { z } else { z - 146_096 } / 146_097; let doe = z - era * 146_097; let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; let year = yoe + era * 400; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; (year + (mp >= 10) as i64, (mp + if mp < 10 { 3 } else { -9 }) as u32, (doy - (153 * mp + 2) / 5 + 1) as u32) }
