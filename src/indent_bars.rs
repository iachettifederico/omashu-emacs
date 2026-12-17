//! Private render metadata for S14 indentation guides.
//!
//! The editor transports these through `FaceRun`, preserving the public window-input
//! constructors used by pure layout callers.

pub(crate) const METADATA_PREFIX: &str = "__indent_bars:";

pub(crate) fn metadata(levels: &[usize], current: Option<usize>) -> String {
    let levels = levels.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
    format!("{METADATA_PREFIX}{levels}:{}", current.map_or_else(String::new, |level| level.to_string()))
}

pub(crate) fn parse_metadata(face: &str) -> Option<(Vec<usize>, Option<usize>)> {
    let (levels, current) = face.strip_prefix(METADATA_PREFIX)?.rsplit_once(':')?;
    let levels = if levels.is_empty() { Vec::new() } else { levels.split(',').map(str::parse).collect::<Result<Vec<_>, _>>().ok()? };
    let current = (!current.is_empty()).then(|| current.parse()).transpose().ok()?;
    Some((levels, current))
}
