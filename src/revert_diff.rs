//! Position mapping used when a visited file replaces a buffer.
//!
//! This mirrors Emacs 31 `fileio.c`: `insert-file-contents` with REPLACE
//! finds a non-overlapping common prefix/suffix, then
//! `restore_window_points` proportionally restores point through the replaced
//! middle.  Ordinary markers retain deletion semantics and collapse to the
//! middle's start.  All offsets here are Rust character offsets; Emacs's C
//! byte scans are rounded to character boundaries before those functions use
//! their character positions.

/// Map point as `restore_window_points` does in `fileio.c`.
pub(crate) fn replacement_point(old: &str, new: &str, point: usize) -> usize {
    let (prefix, old_middle, new_middle) = replacement_parts(old, new);
    if old_middle == 0 {
        return if point <= prefix { point } else { point + new_middle };
    }

    // `same_at_start`/`same_at_end` are one-based Emacs positions.  The C
    // condition is `oldpos > start && oldpos <= end`; use the same boundaries
    // before converting its truncated double result back to our zero-based
    // character offset.
    let oldpos = point + 1;
    let start = prefix + 1;
    let end = start + old_middle;
    if oldpos <= start { point }
    else if oldpos <= end { start + (new_middle as f64 / old_middle as f64 * (oldpos - start) as f64) as usize - 1 }
    else { point + new_middle - old_middle }
}

/// Map an ordinary marker through the same replacement.  Markers in the
/// deleted middle have already collapsed to `same_at_start` by deletion.
pub(crate) fn replacement_mark(old: &str, new: &str, mark: usize) -> usize {
    let (prefix, old_middle, new_middle) = replacement_parts(old, new);
    if old_middle == 0 {
        return if mark <= prefix { mark } else { mark + new_middle };
    }
    let oldpos = mark + 1;
    let start = prefix + 1;
    let end = start + old_middle;
    if oldpos <= start { mark }
    else if oldpos <= end { prefix }
    else { mark + new_middle - old_middle }
}

/// Character counts for the non-overlapping prefix and suffix that
/// `insert-file-contents` preserves.  Iterating chars ensures a multibyte
/// character is never split, matching fileio.c's boundary rounding.
fn replacement_parts(old: &str, new: &str) -> (usize, usize, usize) {
    let old = old.chars().collect::<Vec<_>>();
    let new = new.chars().collect::<Vec<_>>();
    let mut prefix = 0;
    while prefix < old.len().min(new.len()) && old[prefix] == new[prefix] { prefix += 1; }
    let mut suffix = 0;
    while suffix < old.len().min(new.len()) - prefix
        && old[old.len() - suffix - 1] == new[new.len() - suffix - 1]
    {
        suffix += 1;
    }
    (prefix, old.len() - prefix - suffix, new.len() - prefix - suffix)
}

#[cfg(test)]
mod tests {
    use super::replacement_point;

    #[test]
    fn multibyte_middle_uses_character_not_byte_offsets() {
        // Recorded `multibyte-before-point`: replacing é with e must not
        // treat é's two UTF-8 bytes as two character positions.
        assert_eq!(replacement_point("é ñ one\ntarget\n", "e ñ one\ntarget\n", 10), 10);
    }
}
