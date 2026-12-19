// Shared by many test binaries; each uses only some helpers.
#![allow(dead_code)]
/// L38: the recorder cannot observe Magit's post-redisplay status hunk-body
/// faces.  Keep every recorded face exact while omitting only those derived runs.
pub fn without_l38_hunk_body_faces(
    runs: Vec<(usize, usize, String)>,
    status_text: &str,
) -> Vec<(usize, usize, String)> {
    let mut body_ranges = Vec::new();
    let mut offset = 0;
    let mut in_hunk = false;
    for line in status_text.split_inclusive('\n') {
        if line.starts_with("@@") {
            in_hunk = true;
        } else if in_hunk && matches!(line.chars().next(), Some('+' | '-' | ' ')) {
            body_ranges.push(offset..offset + line.chars().count());
        } else {
            in_hunk = false;
        }
        offset += line.chars().count();
    }
    runs.into_iter().filter(|(start, end, face)| {
        let hunk_body_face = matches!(face.as_str(),
            "magit-diff-added" | "magit-diff-removed" | "magit-diff-context"
            | "magit-diff-added-highlight" | "magit-diff-removed-highlight" | "magit-diff-context-highlight"
        );
        !hunk_body_face || !body_ranges.iter().any(|range| range.start <= *start && *end <= range.end)
    }).collect()
}
