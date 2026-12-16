//! Ruby scratch-buffer evaluation ranges (M12 S7).

use crate::buffer::Buffer;

#[derive(Clone, Copy)]
pub(crate) enum Evaluation {
    LineOrRegion,
    Buffer,
    TopLevel,
}

/// Selects the source that a scratch evaluation command submits to the live VM.
pub(crate) fn source(buffer: &Buffer, evaluation: Evaluation) -> Result<(usize, String), String> {
    let (start, end) = match evaluation {
        Evaluation::LineOrRegion => buffer.active_mark_char_index()
            .map(|mark| (mark.min(buffer.point_char_index()), mark.max(buffer.point_char_index())))
            .unwrap_or_else(|| {
                let point = buffer.point_char_index();
                (buffer.line_beginning_at(point).expect("current point is valid"), buffer.line_end_at(point).expect("current point is valid"))
            }),
        Evaluation::Buffer => (0, buffer.size()),
        Evaluation::TopLevel => buffer.top_level_syntax_range()
            .ok_or_else(|| "No top-level Ruby form at point".to_owned())?,
    };
    Ok((end, buffer.substring(start, end)?))
}
