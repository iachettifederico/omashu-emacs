//! Desktop front end and rendering (T5).
//!
//! The layout helpers are deliberately independent of winit and wgpu.  A later
//! terminal front end can reuse them while providing its own `Frontend`.

use std::{borrow::Cow, path::PathBuf, sync::{mpsc, Arc}};

use glyphon::{
    Attrs, Buffer as TextBuffer, Cache, Color, Family, FontSystem, Metrics, Resolution, Shaping,
    Style, SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Weight,
};
use wgpu::{
    BufferDescriptor, BufferUsages, ColorTargetState, ColorWrites, CompositeAlphaMode, DeviceDescriptor, Extent3d, Instance, InstanceDescriptor, LoadOp, MapMode, MultisampleState,
    Operations, Origin3d, PollType, PresentMode, RenderPassColorAttachment, RenderPassDescriptor,
    RequestAdapterOptions, SurfaceColorSpace, SurfaceConfiguration, TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect, TextureFormat, TextureUsages,
    TextureViewDescriptor, COPY_BYTES_PER_ROW_ALIGNMENT,
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, KeyEvent, MouseScrollDelta, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key as WinitKey, ModifiersState, NamedKey, SmolStr},
    window::{Window, WindowId},
};

use serde_json::json;

use crate::{
    buffer::Buffer,
    editor::Editor,
    keys::{Key, KeyBase, Modifiers},
    mouse::{MouseButton, MouseEvent, MouseEventKind, MousePosition, WheelDirection, WheelEvent},
    minibuffer::{compose_candidate_line, MinibufferView},
    theme::{capture_face, Face, Rgb, Theme},
};

fn glyph_color(color: Rgb) -> Color { Color::rgb(color.0, color.1, color.2) }

/// Converts an sRGB byte channel to its linear-light value for an sRGB surface.
fn srgb_to_linear(channel: u8) -> f64 {
    let srgb = channel as f64 / 255.0;
    if srgb <= 0.04045 { srgb / 12.92 } else { ((srgb + 0.055) / 1.055).powf(2.4) }
}

fn gpu_color(color: Rgb, surface_is_srgb: bool) -> [f32; 4] {
    let channel = |channel| if surface_is_srgb { srgb_to_linear(channel) as f32 } else { channel as f32 / 255.0 };
    [channel(color.0), channel(color.1), channel(color.2), 1.0]
}

fn clear_color(color: Rgb, surface_is_srgb: bool) -> wgpu::Color {
    let channel = |channel| if surface_is_srgb { srgb_to_linear(channel) } else { channel as f64 / 255.0 };
    wgpu::Color { r: channel(color.0), g: channel(color.1), b: channel(color.2), a: 1.0 }
}

#[cfg(test)]
mod color_tests {
    use super::srgb_to_linear;

    #[test]
    fn srgb_byte_converts_to_linear_and_round_trips() {
        let linear = srgb_to_linear(0x96);
        assert!((linear - 0.304_987_314_1).abs() < 1e-10);
        let srgb = if linear <= 0.003_130_8 { linear * 12.92 } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 };
        assert_eq!((srgb * 255.0).round() as u8, 0x96);
    }
}

fn face_attrs(face: &Face) -> Attrs<'static> {
    let mut attrs = text_attrs().color(glyph_color(face.foreground));
    if face.bold { attrs = attrs.weight(Weight::BOLD); }
    if face.italic { attrs = attrs.style(Style::Italic); }
    attrs
}
const FONT_SIZE: f32 = 20.0; // 15pt at 96 DPI.
const LINE_HEIGHT: f32 = 24.0;
const PADDING: f32 = 12.0;
/// User-confirmed C-wheel multiplier (mouse-m10 L4).
pub const TEXT_SCALE_STEP: f32 = 1.2;

/// One coherent set of logical frame measurements. Padding deliberately remains a fixed
/// window margin: scaling text must not make the content origin drift from the frame edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderMetrics { pub factor: f32, pub font_size: f32, pub line_height: f32, pub cell_width: f32, pub padding: f32 }

/// Smallest font size C-wheel text scaling may reach (mouse-m10 L9: tiny fonts crashed the renderer).
pub const MIN_FONT_SIZE: f32 = 8.0;
/// Largest font size C-wheel text scaling may reach (mouse-m10 L10: it could grow too much; the minimum
/// window size grows with the font, so an unbounded font could demand a window larger than the screen).
pub const MAX_FONT_SIZE: f32 = 72.0;
/// The frame keeps room for at least this many columns and lines (text, mode line, minibuffer).
const MIN_FRAME_COLUMNS: f32 = 20.0;
const MIN_FRAME_LINES: f32 = 6.0;

/// The smallest window (logical pixels) for these metrics, so drawing never gets empty or
/// negative areas when the user shrinks the window (mouse-m10 L9).
pub fn minimum_window_size(metrics: RenderMetrics) -> (f32, f32) {
    (2.0 * metrics.padding + MIN_FRAME_COLUMNS * metrics.cell_width, 2.0 * metrics.padding + MIN_FRAME_LINES * metrics.line_height)
}

/// The highest C-wheel text-scale amount whose effective font is still at most MAX_FONT_SIZE.
pub fn max_text_scale_amount(default_font_size: f32) -> i32 {
    let mut amount = 0;
    while default_font_size * TEXT_SCALE_STEP.powi(amount + 1) <= MAX_FONT_SIZE { amount += 1; }
    amount
}

/// The lowest C-wheel text-scale amount whose effective font is still at least MIN_FONT_SIZE.
pub fn min_text_scale_amount(default_font_size: f32) -> i32 {
    let mut amount = 0;
    while default_font_size * TEXT_SCALE_STEP.powi(amount - 1) >= MIN_FONT_SIZE { amount -= 1; }
    amount
}

impl RenderMetrics {
    /// Font-derived metrics for a scale factor without measuring the cell width (cell_width 0).
    pub fn scaled(factor: f32) -> Self { Self { factor, font_size: FONT_SIZE * factor, line_height: LINE_HEIGHT * factor, cell_width: 0.0, padding: PADDING } }
    pub fn new(font_system: &mut FontSystem, factor: f32) -> Self { Self::with_font_size(font_system, FONT_SIZE, factor) }
    /// Metrics for the point-sized default face after independent C-wheel scaling.
    pub fn with_font_size(font_system: &mut FontSystem, default_font_size: f32, factor: f32) -> Self {
        let font_size = default_font_size * factor;
        let mut metrics = Self { factor, font_size, line_height: font_size * LINE_HEIGHT / FONT_SIZE, cell_width: 0.0, padding: PADDING };
        metrics.cell_width = measure_cell_width_with_metrics(font_system, metrics);
        metrics
    }
    fn glyphon(self) -> Metrics { Metrics::new(self.font_size, self.line_height) }
    /// Per-icon font size which preserves milestone 7's one-cell icon advance.
    pub fn nerd_icon_font_size(self, font_system: &mut FontSystem, icon: char) -> Option<f32> {
        let advance = nerd_icon_advance_with_metrics(font_system, icon, self)?;
        Some(self.font_size * self.cell_width / advance)
    }
}

/// Converts logical window pixels to the one-based cell coordinates consumed by mouse hit testing.
pub fn pixel_to_cell(x: f64, y: f64, cell_width: f32) -> MousePosition { pixel_to_cell_scaled(x, y, cell_width, 1.0) }

/// Pixel hit testing under the frame-wide C-wheel scale.
pub fn pixel_to_cell_scaled(x: f64, y: f64, cell_width: f32, scale: f32) -> MousePosition {
    pixel_to_cell_with_metrics(x, y, RenderMetrics { factor: scale, font_size: FONT_SIZE * scale, line_height: LINE_HEIGHT * scale, cell_width: cell_width * scale, padding: PADDING })
}

/// Pixel hit testing from the same measurements used for text and rectangles.
pub fn pixel_to_cell_with_metrics(x: f64, y: f64, metrics: RenderMetrics) -> MousePosition {
    let column = ((x - metrics.padding as f64) / metrics.cell_width as f64).floor().max(0.0) as usize + 1;
    // Drawing rows are zero-based and the window body begins at row one below the
    // hidden menu bar.  Terminal mouse rows are one-based, so the rendered first
    // body row (`edges[1]`) must remain row one after this conversion.
    let row = ((y - metrics.padding as f64) / metrics.line_height as f64).floor().max(1.0) as usize;
    MousePosition::cell(column, row)
}

/// Converts winit's physical cursor coordinates to the logical pixels used by metrics.
/// Kept pure so HiDPI input and redraw use the same scale-factor boundary.
pub fn physical_to_logical_pixels(x: f64, y: f64, scale_factor: f64) -> (f64, f64) {
    (x / scale_factor, y / scale_factor)
}

/// Number of usable grid cells in a fixed logical-pixel frame.
pub fn frame_cell_counts(width: f32, height: f32, metrics: RenderMetrics) -> (usize, usize) {
    (((width - metrics.padding * 2.0) / metrics.cell_width).floor().max(1.0) as usize, ((height - metrics.padding * 2.0) / metrics.line_height).floor().max(1.0) as usize)
}

/// The scale-dependent cell advance used by frame layout and hit testing.
pub fn scaled_cell_width(cell_width: f32, scale: f32) -> f32 { cell_width * scale }

#[repr(C)]
#[derive(Clone, Copy)]
struct RectVertex { position: [f32; 2], color: [f32; 4] }

struct RectRenderer {
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    capacity: usize,
    count: u32,
}

impl RectRenderer {
    fn new(device: &wgpu::Device, format: TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("region rectangle shader"), source: wgpu::ShaderSource::Wgsl("struct VertexOut { @builtin(position) position: vec4<f32>, @location(0) color: vec4<f32>, } @vertex fn vs(@location(0) position: vec2<f32>, @location(1) color: vec4<f32>) -> VertexOut { var out: VertexOut; out.position = vec4<f32>(position, 0.0, 1.0); out.color = color; return out; } @fragment fn fs(in: VertexOut) -> @location(0) vec4<f32> { return in.color; }".into()) });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("region rectangle layout"), bind_group_layouts: &[], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("region rectangles"), layout: Some(&layout), vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<RectVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &[wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 }, wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: std::mem::size_of::<[f32; 2]>() as u64, shader_location: 1 }] })] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })] }), primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
        });
        let capacity = 4096;
        Self { pipeline, vertices: Self::vertex_buffer(device, capacity), capacity, count: 0 }
    }

    fn vertex_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&BufferDescriptor { label: Some("region rectangle vertices"), size: (capacity * std::mem::size_of::<RectVertex>()) as u64, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false })
    }

    /// A dense frame (many faced spans, guides and regions) can need more than the
    /// initial capacity; grow the buffer instead of refusing to draw.
    fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vertices: &[RectVertex]) {
        if vertices.len() > self.capacity {
            self.capacity = vertices.len().next_power_of_two();
            self.vertices = Self::vertex_buffer(device, self.capacity);
        }
        self.count = vertices.len() as u32;
        let bytes = unsafe { std::slice::from_raw_parts(vertices.as_ptr().cast::<u8>(), std::mem::size_of_val(vertices)) };
        queue.write_buffer(&self.vertices, 0, bytes);
    }

    fn render<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if self.count == 0 { return; }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..self.count, 0..1);
    }
}

/// The small boundary shared by GUI and future front ends.
pub trait Frontend {
    /// Displays `buffer` until the front end is closed.
    fn run(self, buffer: Buffer, title: String) -> Result<(), String>;
}

/// A winit/wgpu desktop front end.
pub struct DesktopFrontend;

impl Frontend for DesktopFrontend {
    fn run(self, buffer: Buffer, title: String) -> Result<(), String> {
        run_window(Editor::new(buffer)?, title)
    }
}

/// Starts the desktop front end.
#[derive(Clone, Copy)]
enum ProcessWake { Output }

pub fn run_window(editor: Editor, title: String) -> Result<(), String> {
    run_window_with_server(editor, title, None)
}

/// Starts the desktop front end with the application-owned server, when enabled by main.rs.
pub fn run_window_with_server(editor: Editor, title: String, server: Option<crate::server::Server>) -> Result<(), String> {
    run_window_with_server_size(editor, title, server, None)
}

/// Starts the desktop front end at a fixed logical size for an opt-in desktop test.
pub fn run_window_with_server_size(editor: Editor, title: String, server: Option<crate::server::Server>, window_size: Option<(u32, u32)>) -> Result<(), String> {
    let event_loop = EventLoop::<ProcessWake>::with_user_event().build().map_err(|error| format!("could not create event loop: {error}"))?;
    let mut app = EditorApplication::new(editor, title, event_loop.create_proxy(), server, window_size);
    event_loop
        .run_app(&mut app)
        .map_err(|error| format!("window event loop failed: {error}"))?;
    app.failure.map_or(Ok(()), Err)
}

/// Calculates the first visible line, scrolling only once point leaves the viewport.
///
/// A jump at least one viewport beyond either edge is centred to retain context.
pub fn visible_top_line(
    viewport_lines: usize,
    line_count: usize,
    current_top: usize,
    point_line: usize,
) -> usize {
    if viewport_lines == 0 || line_count <= viewport_lines {
        return 0;
    }

    let last_top = line_count - viewport_lines;
    let top = current_top.min(last_top);
    let point = point_line.min(line_count - 1);
    let bottom = top + viewport_lines;
    if point >= top && point < bottom {
        return top;
    }

    let far_below = point >= bottom.saturating_add(viewport_lines);
    let far_above = top >= point.saturating_add(viewport_lines);
    if far_below || far_above {
        point.saturating_sub(viewport_lines / 2).min(last_top)
    } else if point < top {
        point
    } else {
        (point + 1 - viewport_lines).min(last_top)
    }
}

/// Builds the full screen text: the buffer's visible lines, padded with blank rows to
/// exactly `buffer_rows`, then the bottom area (echo line or minibuffer). Padding keeps
/// the minibuffer at the bottom of the window even when the buffer is short, so text,
/// cursor and candidate highlight all use the same row numbers.
pub fn compose_screen_lines(mut buffer_lines: Vec<String>, buffer_rows: usize, bottom: &[String]) -> Vec<String> {
    buffer_lines.truncate(buffer_rows);
    buffer_lines.resize(buffer_rows, String::new());
    buffer_lines.extend(bottom.iter().cloned());
    buffer_lines
}

/// Font attributes used for all editor text.
pub fn text_attrs() -> Attrs<'static> {
    Attrs::new().family(Family::Name("Inconsolata")).weight(Weight::MEDIUM)
}

/// Width in logical pixels of one character cell of the editor font, measured by
/// shaping a run of digits (never guessed from the font size: Inconsolata's advance
/// is 0.5 em, and a 0.6 em guess made the cursor outrun typed text).
/// Measured advance of an icon in FiraCode Nerd Font Mono at the editor font size.
/// `None` means the requested family is absent, so callers must render no prefix.
pub fn nerd_icon_advance(font_system: &mut FontSystem, icon: char) -> Option<f32> {
    let metrics = RenderMetrics::new(font_system, 1.0);
    nerd_icon_advance_with_metrics(font_system, icon, metrics)
}

fn nerd_icon_advance_with_metrics(font_system: &mut FontSystem, icon: char, metrics: RenderMetrics) -> Option<f32> {
    let present = font_system.db().faces().any(|face| face.families.iter().any(|(family, _)| family == "FiraCode Nerd Font Mono"));
    if !present { return None; }
    let mut buffer = TextBuffer::new(font_system, metrics.glyphon());
    buffer.set_size(None, None);
    let icon_text = icon.to_string();
    buffer.set_text(&icon_text, &text_attrs().family(Family::Name("FiraCode Nerd Font Mono")), Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    buffer.layout_runs().next().map(|run| run.line_w).filter(|advance| *advance > 0.0)
}

/// Per-span size that makes the Nerd icon occupy exactly one editor cell.
pub fn nerd_icon_font_size(font_system: &mut FontSystem, icon: char) -> Option<f32> { RenderMetrics::new(font_system, 1.0).nerd_icon_font_size(font_system, icon) }

pub fn nerd_icon_font_available(font_system: &mut FontSystem, icon: char) -> bool {
    nerd_icon_advance(font_system, icon).is_some()
}

/// X coordinate after a scaled icon and space followed by `line`, used to pin the
/// fixed cell grid independently of the desktop renderer.
pub fn glyph_x_with_icon_prefix(font_system: &mut FontSystem, icon: char, line: &str, icon_size: f32, column: usize) -> f32 {
    let metrics = RenderMetrics::new(font_system, 1.0);
    glyph_x_with_icon_prefix_with_metrics(font_system, icon, line, icon_size, column, metrics)
}

pub fn glyph_x_with_icon_prefix_with_metrics(font_system: &mut FontSystem, icon: char, line: &str, icon_size: f32, column: usize, metrics: RenderMetrics) -> f32 {
    let mut buffer = TextBuffer::new(font_system, metrics.glyphon());
    buffer.set_size(None, None);
    let icon_text = icon.to_string();
    let prefix = " ";
    buffer.set_rich_text([(icon_text.as_str(), text_attrs().family(Family::Name("FiraCode Nerd Font Mono")).metrics(Metrics::new(icon_size, metrics.line_height))), (prefix, text_attrs()), (line, text_attrs())], &text_attrs(), Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    let byte = icon_text.len() + prefix.len() + line.char_indices().nth(column).map_or(line.len(), |(index, _)| index);
    buffer.layout_runs().next().and_then(|run| run.glyphs.iter().find(|glyph| glyph.start == byte).map(|glyph| glyph.x)).unwrap_or(0.0)
}

/// Number columns Emacs reserves for the largest absolute line number visible in a
/// window.  `line-number-display-width` reports this value; its two padding columns
/// are represented separately by [`line_number_gutter_columns`].
pub fn line_number_display_width(largest_visible_line: usize) -> usize {
    // With `display-line-numbers-width` nil, Emacs measures the next displayed
    // number: 9 and 10 use 2, 99 and 100 use 3, and 1000 uses 4.
    largest_visible_line.saturating_add(1).max(10).ilog10() as usize + 1
}

/// Total left-margin width used by absolute display-line-numbers: one leading
/// padding cell, the right-aligned number, and one separating text from the body.
pub fn line_number_gutter_columns(largest_visible_line: usize) -> usize {
    line_number_display_width(largest_visible_line) + 2
}

pub fn measure_cell_width(font_system: &mut FontSystem) -> f32 { measure_cell_width_with_metrics(font_system, RenderMetrics { factor: 1.0, font_size: FONT_SIZE, line_height: LINE_HEIGHT, cell_width: 0.0, padding: PADDING }) }

fn measure_cell_width_with_metrics(font_system: &mut FontSystem, metrics: RenderMetrics) -> f32 {
    const SAMPLE: &str = "0123456789";
    let mut buffer = TextBuffer::new(font_system, metrics.glyphon());
    buffer.set_size(None, None);
    buffer.set_text(SAMPLE, &text_attrs(), Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    buffer
        .layout_runs()
        .next()
        .map(|run| run.line_w / SAMPLE.chars().count() as f32)
        .filter(|width| *width > 0.0)
        .unwrap_or(metrics.font_size * 0.5)
}

/// Logical x position of the glyph at char `column` when `line` is shaped with the editor font.
/// A contiguous line segment with its resolved theme face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledRun {
    pub text: String,
    pub face: String,
}

/// Resolves Tree-sitter capture spans into clipped, contiguous character runs.
/// The innermost span wins; equal-size overlaps use the later input span, matching
/// the query-overlap rule.  Columns are Unicode scalar columns, never UTF-8 bytes.
/// Resolves precomputed Magit/transient faces.  Face lists are ordered by Emacs
/// display precedence; when a list was not explicitly recorded, the first face wins.
pub fn magit_line_spans(line: &str, faces: &[(usize, usize, String)], columns: std::ops::Range<usize>) -> Vec<StyledRun> {
    let characters = line.chars().collect::<Vec<_>>();
    let range = columns.start.min(characters.len())..columns.end.min(characters.len());
    let mut result = Vec::<StyledRun>::new();
    for column in range {
        let face = faces.iter().find(|(start, end, _)| *start <= column && column < *end).map_or("default", |(_, _, face)| face.as_str());
        if result.last().is_some_and(|run| run.face == face) { result.last_mut().expect("checked above").text.push(characters[column]); }
        else { result.push(StyledRun { text: characters[column].to_string(), face: face.to_owned() }); }
    }
    result
}

pub fn build_line_spans(line: &str, highlights: &[(usize, usize, String)], columns: std::ops::Range<usize>) -> Vec<StyledRun> {
    let characters = line.chars().collect::<Vec<_>>();
    let range = columns.start.min(characters.len())..columns.end.min(characters.len());
    if range.start >= range.end { return Vec::new(); }
    let mut result = Vec::<StyledRun>::new();
    for column in range {
        let winner = highlights.iter().enumerate()
            .filter(|(_, (start, end, _))| *start <= column && column < *end)
            .min_by_key(|(order, (start, end, _))| (end.saturating_sub(*start), usize::MAX - *order));
        let face = winner.map_or("default", |(_, (_, _, capture))| capture_face(capture));
        if result.last().is_some_and(|run| run.face == face) {
            result.last_mut().expect("checked above").text.push(characters[column]);
        } else {
            result.push(StyledRun { text: characters[column].to_string(), face: face.to_owned() });
        }
    }
    result
}

/// Logical x position with one styled run; bold and italic must retain the cell grid.
pub fn glyph_x_with_face(font_system: &mut FontSystem, line: &str, column: usize, face: &Face) -> f32 {
    let mut buffer = TextBuffer::new(font_system, Metrics::new(FONT_SIZE, LINE_HEIGHT));
    buffer.set_size(None, None);
    buffer.set_rich_text(std::iter::once((line, face_attrs(face))), &text_attrs(), Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    let byte = line.char_indices().nth(column).map_or(line.len(), |(index, _)| index);
    buffer.layout_runs().next().and_then(|run| run.glyphs.iter().find(|glyph| glyph.start == byte).map(|glyph| glyph.x)).unwrap_or(0.0)
}

/// Display-only Dired text and its absolute frame-cell locations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiredDisplayLayout {
    pub text: String,
    pub icon_column: Option<usize>,
    pub name_column: Option<usize>,
}

/// Lays out a Dired icon immediately before the materialized filename. `window_left`
/// converts line-relative cells to frame cells so split windows use the same grid.
pub fn dired_display_layout(line: &str, decoration: Option<&crate::dired::LineDecoration>, font_available: bool, window_left: usize) -> DiredDisplayLayout {
    let Some(decoration) = decoration else { return DiredDisplayLayout { text: line.to_owned(), icon_column: None, name_column: None }; };
    let name = line.chars().skip(decoration.name.start).take(decoration.name.end - decoration.name.start).collect::<String>();
    let prefix = crate::icons::icon_prefix(decoration.icon, &name, font_available);
    let name_column = window_left + decoration.name.start + if prefix.is_empty() { 0 } else { 2 };
    if prefix.is_empty() { return DiredDisplayLayout { text: line.to_owned(), icon_column: None, name_column: Some(name_column) }; }
    let start = line.char_indices().nth(decoration.name.start).map_or(line.len(), |(byte, _)| byte);
    DiredDisplayLayout { text: format!("{}{}{}", &line[..start], prefix, &line[start..]), icon_column: Some(window_left + decoration.name.start), name_column: Some(name_column) }
}

/// Returns a display-only Dired row. The buffer's source text and point stay unchanged;
/// the icon plus space occupies two drawn cells immediately before the filename.
pub fn dired_display_line(line: &str, decoration: Option<&crate::dired::LineDecoration>, font_available: bool) -> String {
    dired_display_layout(line, decoration, font_available, 0).text
}

pub fn glyph_x(font_system: &mut FontSystem, line: &str, column: usize) -> f32 {
    let mut buffer = TextBuffer::new(font_system, Metrics::new(FONT_SIZE, LINE_HEIGHT));
    buffer.set_size(None, None);
    buffer.set_text(line, &text_attrs(), Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    let byte = line.char_indices().nth(column).map_or(line.len(), |(index, _)| index);
    buffer
        .layout_runs()
        .next()
        .and_then(|run| run.glyphs.iter().find(|glyph| glyph.start == byte).map(|glyph| glyph.x))
        .unwrap_or(0.0)
}

/// One visible row segment of an active region, in character-cell columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionSegment {
    pub row: usize,
    pub start_col: usize,
    pub end_col: usize,
}

/// One body row's source range.  This is the durable visible-row ↔ source map:
/// every display feature resolves a wrapped row through it rather than assuming
/// that viewport offset and logical-line offset are interchangeable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleRow {
    pub source_line: usize,
    pub source_start: usize,
    pub source_end: usize,
}

fn display_column(source_start: usize, source: usize, columns: Option<&[usize]>) -> usize {
    columns.map_or_else(|| source.saturating_sub(source_start), |columns| columns.partition_point(|column| *column < source).min(columns.len().saturating_sub(1)))
}

fn row_source_map(face_runs: &[FaceRun], row: usize) -> Option<Vec<usize>> {
    if !face_runs.first().is_some_and(|run| run.face == "__invisible_row_maps") { return None; }
    let prefix = format!("__invisible_row_map:{row}:");
    face_runs[1..].iter().find_map(|run| run.face.strip_prefix(&prefix)).map(|map| map.split(',').filter_map(|column| column.parse().ok()).collect())
}

/// One fake cursor from multiple-cursors, assigned to the window displaying its buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeCursorRenderInput {
    pub window_id: usize,
    pub point: (usize, usize),
    pub region: Option<((usize, usize), (usize, usize))>,
}

/// Lays out an ordered region into visible row segments without depending on a GUI.
/// `visible_line_lengths` supplies character-cell lengths for rows starting at `top_line`.
pub fn region_segments(
    start: (usize, usize), end: (usize, usize), top_line: usize, visible_line_lengths: &[usize],
) -> Vec<RegionSegment> {
    if start >= end { return Vec::new(); }
    visible_line_lengths.iter().enumerate().filter_map(|(row, &line_length)| {
        let line = top_line + row;
        if line < start.0 || line > end.0 { return None; }
        let start_col = if line == start.0 { start.1.min(line_length) } else { 0 };
        let end_col = if line == end.0 { end.1.min(line_length) } else { line_length };
        (start_col < end_col).then_some(RegionSegment { row, start_col, end_col })
    }).collect()
}

/// Returns the cursor's zero-based `(row, column)` cell in the viewport.
/// Columns intentionally use Unicode scalar values until display-width support lands.
pub fn cursor_cell(top_line: usize, point_line: usize, point_column: usize, _line_count: usize) -> (usize, usize) {
    (point_line.saturating_sub(top_line), point_column)
}

/// One row in the bottom (echo/minibuffer) area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BottomRow {
    pub text: String,
    pub selected: bool,
}

/// Front-end-independent layout of the echo area or active minibuffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BottomAreaLayout {
    pub buffer_rows: usize,
    pub rows: Vec<BottomRow>,
    /// Cursor cell for an active minibuffer, relative to the whole window.
    pub cursor: Option<(usize, usize)>,
}

/// Front-end-independent input for one leaf of the window tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceRun {
    /// Viewport-relative source row.
    pub line: usize,
    /// Character-cell columns within that row, after horizontal scrolling.
    pub start: usize,
    pub end: usize,
    pub face: String,
}

pub struct WindowRenderInput {
    pub id: usize,
    pub edges: [usize; 4],
    pub buffer_name: String,
    /// First source line in `lines`; scrolling is resolved by the editor.
    pub first_line: usize,
    /// Total source lines, retained for layout consumers without copying them.
    pub line_count: usize,
    /// Only the source lines visible in this window's body.
    pub lines: Vec<String>,
    /// Dired-only, viewport-aligned metadata; never materialized in buffer text.
    pub dired_decorations: Vec<Option<crate::dired::LineDecoration>>,
    /// Magit/transient face spans, viewport-aligned after horizontal scrolling.
    /// File buffers retain the separate Tree-sitter highlighting route.
    pub face_runs: Vec<FaceRun>,
    pub point: (usize, usize),
    /// Active region coordinates, supplied only for the selected window.
    pub region: Option<((usize, usize), (usize, usize))>,
    pub selected: bool,
    pub modified: bool,
}

/// Rectangle cursor appearance for a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorStyle { Filled, Hollow }

/// Pure rows and geometry for one rendered window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineNumberLayout {
    /// Includes Emacs's leading and trailing padding cells.
    pub text: String,
    pub face: &'static str,
}

/// A one-physical-pixel indentation guide positioned at a text-cell left edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndentBarLayout {
    pub row: usize,
    pub column: usize,
    pub current: bool,
}

/// Pure rows and geometry for one rendered window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowRenderLayout {
    pub id: usize,
    pub edges: [usize; 4],
    /// Buffer body text only; it never includes the display-only number gutter.
    pub rows: Vec<String>,
    /// Display-only line numbers for body rows; the mode-line has no entry.
    pub line_numbers: Vec<Option<LineNumberLayout>>,
    /// Total number-gutter cells at the left of body rows.
    pub gutter_columns: usize,
    /// Viewport-aligned Dired metadata retained for the final rich-text pass.
    pub dired_decorations: Vec<Option<crate::dired::LineDecoration>>,
    /// Viewport-aligned Magit/transient face spans retained for the final rich-text pass.
    pub face_runs: Vec<FaceRun>,
    /// Source location of each body row; continuation rows retain their logical line.
    pub visible_rows: Vec<VisibleRow>,
    pub mode_line_row: usize,
    pub text_columns: usize,
    pub top_line: usize,
    pub cursor: Option<(usize, usize, CursorStyle)>,
    /// Region rectangles in frame cell coordinates, clipped to this window body.
    pub region: Vec<RegionSegment>,
    pub selected: bool,
}

/// Whole-frame pure layout. Divider tuples are `(column, top_row, bottom_row)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameWindowLayout {
    pub columns: usize,
    pub window_rows: usize,
    pub bottom_start_row: usize,
    pub bottom_rows: Vec<BottomRow>,
    pub windows: Vec<WindowRenderLayout>,
    pub dividers: Vec<(usize, usize, usize)>,
}

/// Formats the minimal mode line exactly as `" <buffer name>  <** if modified, -- otherwise>  L<line number>"`.
/// Logical-pixel rectangle `(left, top, right, bottom)` covering screen rows
/// `rows.start..rows.end` and columns `columns.start..columns.end`. Every cell-based
/// rectangle (cursor, candidate highlight, mode line) uses it, so a rectangle can never
/// spill into a neighbouring row (milestone 2, L15).
pub fn cell_rect(rows: std::ops::Range<usize>, columns: std::ops::Range<usize>, cell_width: f32) -> (f32, f32, f32, f32) {
    cell_rect_with_metrics(rows, columns, RenderMetrics { factor: 1.0, font_size: FONT_SIZE, line_height: LINE_HEIGHT, cell_width, padding: PADDING })
}

/// Rectangle geometry from the frame's current scaled metrics.
pub fn cell_rect_with_metrics(rows: std::ops::Range<usize>, columns: std::ops::Range<usize>, metrics: RenderMetrics) -> (f32, f32, f32, f32) {
    (
        metrics.padding + columns.start as f32 * metrics.cell_width,
        metrics.padding + rows.start as f32 * metrics.line_height,
        metrics.padding + columns.end as f32 * metrics.cell_width,
        metrics.padding + rows.end as f32 * metrics.line_height,
    )
}

pub fn mode_line_text(buffer_name: &str, modified: bool, line_number: usize) -> String {
    format!(" {buffer_name}  {}  L{line_number}", if modified { "**" } else { "--" })
}

/// Lays out window body rows, one mode line per window, dividers, and the bottom area.
/// Long text is clipped to its window's usable columns and never wraps into a neighbour.
pub fn layout_frame_windows(columns: usize, frame_rows: usize, bottom: &BottomAreaLayout, inputs: Vec<WindowRenderInput>) -> FrameWindowLayout {
    let bottom_start_row = frame_rows.saturating_sub(bottom.rows.len());
    let dividers = inputs.iter().filter_map(|window| {
        inputs.iter().any(|other| other.edges[0] == window.edges[2] && other.edges[1] < window.edges[3] && window.edges[1] < other.edges[3])
            .then_some((window.edges[2].saturating_sub(1), window.edges[1], window.edges[3]))
    }).collect::<Vec<_>>();
    let windows = inputs.into_iter().map(|input| {
        let [left, top, right, bottom_edge] = input.edges;
        let divider = dividers.iter().any(|&(column, divider_top, divider_bottom)| column + 1 == right && divider_top < bottom_edge && top < divider_bottom);
        let window_columns = (right.saturating_sub(left)).saturating_sub(usize::from(divider)).min(columns.saturating_sub(left));
        let body_rows = bottom_edge.saturating_sub(top).saturating_sub(1);
        let top_line = input.first_line;
        // Emacs recalculates this from the largest number currently displayed in this
        // window (rather than from the buffer's total line count).
        let last_visible_line = top_line.saturating_add(body_rows).min(input.line_count).max(1);
        let gutter_columns = line_number_gutter_columns(last_visible_line);
        // Keep the reported width truthful: a divider-only window has no text cells.
        // WrapLayout itself clamps its width, but such a window emits no text rows.
        let text_columns = window_columns.saturating_sub(gutter_columns);
        let wrap_columns = text_columns.max(1);
        // `lines` intentionally remain logical buffer lines at the editor/render boundary.
        // Expand only the viewport candidates here: wrapping must never make typing cost
        // proportional to the buffer size.
        let wrap_state = input.face_runs.iter().find(|run| run.face == "__word_wrap_start");
        let wrap_start = wrap_state.map_or(0, |run| run.start);
        let hscroll = wrap_state.map_or(0, |run| run.end);
        // Editor inputs retain their old, already-scrolled `lines` API.  The matching
        // raw viewport source is private metadata so layout can preserve continuation
        // rows and map all render features back to buffer character coordinates.
        let has_source_metadata = input.face_runs.iter().any(|run| run.face.starts_with("__word_wrap_source:"));
        // Keep the ordinary-buffer layout on its pre-projection path.  In
        // particular, maps are materialized only when hidden source exists.
        let has_invisible = input.face_runs.iter().any(|run| run.face.starts_with("__invisible_"));
        let source_lines = (0..input.lines.len()).map(|line| {
            if !has_source_metadata { return (Cow::Borrowed(input.lines[line].as_str()), 0, false, None); }
            let text = input.face_runs.iter().find(|run| run.line == line && run.face.starts_with("__word_wrap_source:"))
                .map(|run| Cow::Owned(run.face.trim_start_matches("__word_wrap_source:").to_owned()))
                .unwrap_or_else(|| Cow::Borrowed(input.lines[line].as_str()));
            let offset = input.face_runs.iter().find(|run| run.line == line && run.face == "__word_wrap_source_offset").map_or(0, |run| run.start);
            let continues_overlong = input.face_runs.iter().find(|run| run.line == line && run.face == "__word_wrap_source_offset").is_some_and(|run| run.end != 0);
            let map = has_invisible.then(|| input.face_runs.iter().find(|run| run.line == line && run.face.starts_with("__invisible_source_map:")).map(|run| run.face.trim_start_matches("__invisible_source_map:").split(',').filter_map(|column| column.parse().ok()).collect::<Vec<_>>())).flatten();
            (text, offset, continues_overlong, map)
        }).collect::<Vec<_>>();
        let mut visible_rows = Vec::<VisibleRow>::new();
        let mut row_source_columns = has_invisible.then(Vec::<Vec<usize>>::new);
        if text_columns > 0 {
            for (offset, (line, source_offset, continues_overlong, source_map)) in source_lines.iter().enumerate() {
                if has_invisible && input.face_runs.iter().any(|run| run.line == offset && run.face == "__invisible_line") { continue; }
                let logical_line = top_line + offset;
                // Render only the body rows.  In particular, never construct a
                // WrapLayout for an entire minified logical line just to draw a
                // small viewport.
                for (wrapped_row, row) in crate::wrap::IncrementalRows::at_row_source(line, wrap_columns, 0, *continues_overlong).enumerate() {
                    if offset == 0 && *source_offset == 0 && wrapped_row < wrap_start { continue; }
                    // hscroll is a display-cell offset, not a UTF-8 or character
                    // index.  The incremental row retains scalar boundaries.
                    let start = crate::wrap::row_source_at(line, row, hscroll).clamp(row.start, row.end);
                    let source_columns = source_map.as_ref().map(|map| map[start..=row.end].to_vec());
                    // The first displayed boundary still owns hidden prefixes, so a
                    // legal point at line start paints at display column zero.
                    let source_start = if start == 0 { *source_offset } else { source_columns.as_ref().map_or(source_offset + start, |map| map[0]) };
                    let source_end = source_columns.as_ref().map_or(source_offset + row.end, |map| *map.last().expect("map has end"));
                    visible_rows.push(VisibleRow { source_line: logical_line, source_start, source_end });
                    if let (Some(columns), Some(rows)) = (source_columns, row_source_columns.as_mut()) { rows.push(columns); }
                    if visible_rows.len() >= body_rows { break; }
                }
                if visible_rows.len() >= body_rows { break; }
            }
        }
        let indent_bars = visible_rows.iter().enumerate().flat_map(|(offset, source)| {
            let metadata = input.face_runs.iter().filter(|run| run.line == source.source_line - top_line)
                .find_map(|run| crate::indent_bars::parse_metadata(&run.face));
            metadata.into_iter().flat_map(move |(levels, current)| levels.into_iter().filter_map(move |level| {
                // Horizontal scrolling is in display cells.  A guide left of the
                // source viewport is clipped rather than painted in the number gutter.
                let column = level.checked_sub(hscroll)?;
                (column < text_columns).then_some(IndentBarLayout { row: top + offset, column: left + gutter_columns + column, current: current == Some(level) })
            }))
        }).collect::<Vec<_>>();
        let direnv_lighter = input.face_runs.iter().find_map(|run| run.face.strip_prefix("__direnv_lighter:"));
        let lsp_lighter = input.face_runs.iter().find_map(|run| run.face.strip_prefix("__lsp_lighter:"));
        let mut rows = visible_rows.iter().enumerate().map(|(row, source)| {
            let (line, source_offset, _, source_map) = &source_lines[source.source_line - top_line];
            let start = source_map.as_ref().map_or(source.source_start - source_offset, |map| map.partition_point(|column| *column < source.source_start));
            line.chars().skip(start).take(row_source_columns.as_ref().and_then(|maps| maps.get(row)).map_or(source.source_end - source.source_start, |map| map.len().saturating_sub(1))).collect::<String>()
        }).collect::<Vec<_>>();
        let region = input.selected.then_some(input.region).flatten().map(|(start, end)| {
            visible_rows.iter().enumerate().filter_map(|(row, source)| {
                if source.source_line < start.0 || source.source_line > end.0 { return None; }
                let first = if source.source_line == start.0 { start.1.max(source.source_start) } else { source.source_start };
                let last = if source.source_line == end.0 { end.1.min(source.source_end) } else { source.source_end };
                let (line, source_offset, _, _) = &source_lines[source.source_line - top_line];
                let (start, end) = if let Some(map) = row_source_columns.as_ref().and_then(|maps| maps.get(row)) {
                    (crate::wrap::display_width(&rows[row], 0, display_column(source.source_start, first, Some(map))), crate::wrap::display_width(&rows[row], 0, display_column(source.source_start, last, Some(map))))
                } else {
                    (crate::wrap::display_width(line, source.source_start - source_offset, first - source_offset), crate::wrap::display_width(line, source.source_start - source_offset, last - source_offset))
                };
                (first < last).then_some(RegionSegment { row: top + row, start_col: left + gutter_columns + start, end_col: left + gutter_columns + end })
            }).collect()
        }).unwrap_or_default();
        let number_width = line_number_display_width(last_visible_line);
        let line_numbers = (0..body_rows).map(|offset| {
            let source = visible_rows.get(offset)?;
            // Horizontal scrolling changes the visible source boundary, not
            // whether this is the first screen row of a logical line.
            ((offset == 0 && source_lines[source.source_line - top_line].1 == 0)
                || (offset > 0 && visible_rows[offset - 1].source_line != source.source_line)).then(|| LineNumberLayout {
                text: format!(" {:>number_width$} ", source.source_line + 1),
                face: if source.source_line == input.point.0 { "line-number-current-line" } else { "line-number" },
            })
        }).collect::<Vec<_>>();
        rows.resize(body_rows, String::new());
        let mode_line_row = top + body_rows;
        // The mode line spans the entire window, including the left margin.
        rows.push(format!("{}{}{}", mode_line_text(&input.buffer_name, input.modified, input.point.0 + 1), direnv_lighter.unwrap_or_default(), lsp_lighter.unwrap_or_default()).chars().take(window_columns).collect());
        let cursor = if text_columns == 0 {
            (input.point.0 == top_line).then_some((top, gutter_columns, if input.selected { CursorStyle::Filled } else { CursorStyle::Hollow }))
        } else {
            visible_rows.iter().enumerate().find_map(|(offset, source)| {
                let continuation_follows = visible_rows.get(offset + 1).is_some_and(|next| next.source_line == source.source_line);
                let (line, source_offset, _, _) = &source_lines[source.source_line - top_line];
                let column = row_source_columns.as_ref().and_then(|maps| maps.get(offset)).map_or_else(|| crate::wrap::display_width(line, source.source_start - source_offset, input.point.1.saturating_sub(*source_offset)), |map| crate::wrap::display_width(&rows[offset], 0, display_column(source.source_start, input.point.1, Some(map))));
                (source.source_line == input.point.0 && source.source_start <= input.point.1 && (input.point.1 < source.source_end || (input.point.1 == source.source_end && !continuation_follows)))
                    .then_some((top + offset, gutter_columns + column.min(text_columns.saturating_sub(1)), if input.selected { CursorStyle::Filled } else { CursorStyle::Hollow }))
            })
        };
        let mut face_runs = input.face_runs.into_iter().filter(|run| run.face != "__word_wrap_start" && !run.face.starts_with("__word_wrap_source:") && run.face != "__word_wrap_source_offset" && !run.face.starts_with("__invisible_source_map:") && run.face != "__invisible_line" && !run.face.is_empty() && !run.face.starts_with("__direnv_lighter:") && !run.face.starts_with("__lsp_lighter:") && !run.face.starts_with(crate::indent_bars::METADATA_PREFIX)).collect::<Vec<_>>();
        if let Some(row_source_columns) = row_source_columns {
            face_runs.insert(0, FaceRun { line: usize::MAX, start: 0, end: 0, face: "__invisible_row_maps".into() });
            face_runs.extend(row_source_columns.into_iter().enumerate().map(|(row, map)| FaceRun { line: usize::MAX, start: 0, end: 0, face: format!("__invisible_row_map:{row}:{}", map.iter().map(usize::to_string).collect::<Vec<_>>().join(",")) }));
        }
        face_runs.extend(indent_bars.into_iter().map(|bar| FaceRun { line: usize::MAX, start: 0, end: 0, face: format!("__indent_bar_layout:{}:{}:{}", bar.row, bar.column, usize::from(bar.current)) }));
        WindowRenderLayout { id: input.id, edges: input.edges, rows, line_numbers, gutter_columns, dired_decorations: input.dired_decorations, face_runs, visible_rows, mode_line_row, text_columns, top_line, cursor, region, selected: input.selected }
    }).collect();
    FrameWindowLayout { columns, window_rows: bottom_start_row, bottom_start_row, bottom_rows: bottom.rows.clone(), windows, dividers }
}

/// One cell-aligned background rectangle emitted by the pure frame layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundRectangle {
    pub row: usize,
    pub start_col: usize,
    pub end_col: usize,
    pub face: &'static str,
}

/// Converts a frame layout into every background rectangle, in paint order.
/// Region rectangles are emitted first so cursors remain visible above a selection.
/// Extracts private indentation-guide layout metadata from a rendered window.
pub fn indent_bar_layouts(window: &WindowRenderLayout) -> Vec<IndentBarLayout> {
    window.face_runs.iter().filter_map(|run| {
        let mut fields = run.face.strip_prefix("__indent_bar_layout:")?.split(':');
        Some(IndentBarLayout { row: fields.next()?.parse().ok()?, column: fields.next()?.parse().ok()?, current: fields.next()? == "1" })
    }).collect()
}

pub fn background_rectangles(frame: &FrameWindowLayout) -> Vec<BackgroundRectangle> {
    background_rectangles_with_fake_cursors(frame, &[])
}

/// Converts a frame layout and its visible fake cursors into background rectangles.
/// Fake regions share the normal `region` face; their cursor cells use the recorded
/// `mc/cursor-face` and are painted last with real cursors.
pub fn background_rectangles_with_fake_cursors(frame: &FrameWindowLayout, fake_cursors: &[FakeCursorRenderInput]) -> Vec<BackgroundRectangle> {
    // global-hl-line is visible only in the selected window (the Emacs default
    // global-hl-line-sticky-flag is nil) and must be below region/text paint.  The
    // line-number margin has its own current-line face, so hl-line starts at text.
    let mut rectangles = frame.windows.iter().flat_map(|window| {
        let point_line = window.selected.then_some(window.cursor).flatten()
            .and_then(|(row, _, _)| row.checked_sub(window.edges[1]))
            .and_then(|offset| window.visible_rows.get(offset))
            .map(|source| source.source_line);
        point_line.map_or_else(Vec::new, |line| window.visible_rows.iter().enumerate().filter(|(_, source)| source.source_line == line).map(|(offset, _)| BackgroundRectangle {
            row: window.edges[1] + offset, start_col: window.edges[0] + window.gutter_columns, end_col: window.edges[0] + window.gutter_columns + window.text_columns, face: "hl-line",
        }).collect())
    }).collect::<Vec<_>>();
    rectangles.extend(frame.windows.iter().flat_map(|window| window.region.iter().map(|segment| BackgroundRectangle {
        row: segment.row, start_col: segment.start_col, end_col: segment.end_col, face: "region",
    })));
    for fake in fake_cursors {
        let Some(window) = frame.windows.iter().find(|window| window.id == fake.window_id) else { continue; };
        if let Some((start, end)) = fake.region {
            rectangles.extend(window.visible_rows.iter().enumerate().filter_map(|(offset, source)| {
                if source.source_line < start.0 || source.source_line > end.0 { return None; }
                let first = if source.source_line == start.0 { start.1.max(source.source_start) } else { source.source_start };
                let last = if source.source_line == end.0 { end.1.min(source.source_end) } else { source.source_end };
                (first < last).then_some(BackgroundRectangle {
                    row: window.edges[1] + offset,
                    start_col: window.edges[0] + window.gutter_columns + row_source_map(&window.face_runs, offset).as_deref().map_or_else(|| crate::wrap::display_width(&window.rows[offset], 0, first - source.source_start), |map| crate::wrap::display_width(&window.rows[offset], 0, display_column(source.source_start, first, Some(map)))),
                    end_col: window.edges[0] + window.gutter_columns + row_source_map(&window.face_runs, offset).as_deref().map_or_else(|| crate::wrap::display_width(&window.rows[offset], 0, last - source.source_start), |map| crate::wrap::display_width(&window.rows[offset], 0, display_column(source.source_start, last, Some(map)))),
                    face: "region",
                })
            }));
        }
    }
    for window in &frame.windows {
        rectangles.push(BackgroundRectangle { row: window.mode_line_row, start_col: window.edges[0], end_col: window.edges[2], face: if window.selected { "mode-line" } else { "mode-line-inactive" } });
    }
    for window in &frame.windows {
        if let Some((row, column, style)) = window.cursor {
            rectangles.push(BackgroundRectangle { row, start_col: window.edges[0] + column, end_col: window.edges[0] + column + 1, face: if style == CursorStyle::Filled { "cursor" } else { "cursor-hollow" } });
        }
    }
    for fake in fake_cursors {
        let Some(window) = frame.windows.iter().find(|window| window.id == fake.window_id) else { continue; };
        let Some((offset, source)) = window.visible_rows.iter().enumerate().find(|(offset, source)| {
            let continuation_follows = window.visible_rows.get(*offset + 1).is_some_and(|next| next.source_line == source.source_line);
            source.source_line == fake.point.0 && source.source_start <= fake.point.1 && (fake.point.1 < source.source_end || (fake.point.1 == source.source_end && !continuation_follows))
        }) else { continue; };
        let column = row_source_map(&window.face_runs, offset).as_deref().map_or_else(|| crate::wrap::display_width(&window.rows[offset], 0, fake.point.1.saturating_sub(source.source_start)), |map| crate::wrap::display_width(&window.rows[offset], 0, display_column(source.source_start, fake.point.1, Some(map)))).min(window.text_columns.saturating_sub(1));
        rectangles.push(BackgroundRectangle { row: window.edges[1] + offset, start_col: window.edges[0] + window.gutter_columns + column, end_col: window.edges[0] + window.gutter_columns + column + 1, face: "mc/cursor-face" });
    }
    for (column, top, bottom) in &frame.dividers {
        rectangles.extend((*top..*bottom).map(|row| BackgroundRectangle { row, start_col: *column, end_col: *column + 1, face: "vertical-border" }));
    }
    rectangles.extend(frame.bottom_rows.iter().enumerate().filter(|(_, row)| row.selected).map(|(offset, _)| BackgroundRectangle { row: frame.bottom_start_row + offset, start_col: 0, end_col: frame.columns, face: "ivy-current-match" }));
    rectangles
}

/// Lay out the bottom area while retaining at least one row for the buffer.
/// Number of screen rows the echo message occupies.  This models Emacs's
/// `resize-mini-windows` grow-only default with `max-mini-window-height` at its
/// default quarter-frame limit; clearing the message returns the mini-window to
/// its one-line baseline.
pub fn echo_area_height(columns: usize, frame_rows: usize, echo: &str) -> usize {
    if echo.is_empty() { return 1; }
    let columns = columns.max(1);
    let screen_lines = echo.split('\n').map(|line| line.chars().count().max(1).div_ceil(columns)).sum::<usize>().max(1);
    screen_lines.min((frame_rows / 4).max(1))
}

/// Lays out a width-aware echo area for the desktop renderer.  The existing
/// width-independent helper remains the API for terminal-oriented pure-layout tests.
pub fn bottom_area_layout_with_width(columns: usize, window_rows: usize, echo: &str, minibuffer: Option<&MinibufferView>) -> BottomAreaLayout {
    bottom_area_layout_with_popup(columns, window_rows, echo, minibuffer, &[])
}

/// Lays out the delayed which-key popup immediately above the ordinary echo area.
pub fn bottom_area_layout_with_popup(columns: usize, window_rows: usize, echo: &str, minibuffer: Option<&MinibufferView>, popup: &[String]) -> BottomAreaLayout {
    if minibuffer.is_some() { return bottom_area_layout(window_rows, echo, minibuffer); }
    let height = echo_area_height(columns, window_rows, echo);
    let columns = columns.max(1);
    let characters = echo.chars().collect::<Vec<_>>();
    let mut rows = if characters.is_empty() {
        vec![BottomRow { text: String::new(), selected: false }]
    } else {
        characters.chunks(columns).take(height).map(|chunk| BottomRow { text: chunk.iter().collect(), selected: false }).collect()
    };
    let maximum_popup = window_rows.saturating_sub(rows.len()).saturating_sub(1);
    let mut popup_rows = popup.iter().take(maximum_popup).map(|text| BottomRow { text: text.clone(), selected: false }).collect::<Vec<_>>();
    popup_rows.append(&mut rows);
    let buffer_rows = window_rows.saturating_sub(popup_rows.len()).max(1);
    BottomAreaLayout { buffer_rows, rows: popup_rows, cursor: None }
}

pub fn bottom_area_layout(window_rows: usize, echo: &str, minibuffer: Option<&MinibufferView>) -> BottomAreaLayout {
    let maximum_bottom_rows = window_rows.saturating_sub(1);
    let mut rows = Vec::new();
    let cursor;

    if let Some(minibuffer) = minibuffer {
        let message = (!echo.is_empty()).then(|| format!(" [{echo}]"));
        rows.push(BottomRow {
            text: format!("{}{}", minibuffer.display_prompt, message.unwrap_or_default()),
            selected: false,
        });
        // The engine normally sends at most ivy-height (10) lines; if it sends more,
        // show the 10 that keep the selected candidate visible.
        let selected = minibuffer.candidates.iter().position(|candidate| candidate.selected).unwrap_or(0);
        let first = (selected + 1).saturating_sub(10);
        rows.extend(minibuffer.candidates.iter().skip(first).take(10).map(|candidate| BottomRow {
            text: compose_candidate_line(candidate),
            selected: candidate.selected,
        }));
        rows.truncate(maximum_bottom_rows);
        let buffer_rows = window_rows.saturating_sub(rows.len()).max(1);
        cursor = Some((buffer_rows, minibuffer.input_start_column + minibuffer.point_column));
        return BottomAreaLayout { buffer_rows, rows, cursor };
    }

    rows.push(BottomRow { text: echo.to_owned(), selected: false });
    rows.truncate(maximum_bottom_rows);
    BottomAreaLayout {
        buffer_rows: window_rows.saturating_sub(rows.len()).max(1),
        rows,
        cursor: None,
    }
}

struct EditorApplication {
    editor: Editor,
    modifiers: ModifiersState,
    title: String,
    state: Option<WindowState>,
    failure: Option<String>,
    cursor_position: (f64, f64),
    mouse_down: Option<MouseButton>,
    started: std::time::Instant,
    server: Option<crate::server::Server>,
    idle_waiters: Vec<mpsc::Sender<crate::server::Reply>>,
    input_frame: u64,
    presented_frames: u64,
    last_presented_size: Option<(u32, u32)>,
    window_size: Option<(u32, u32)>,
}

impl EditorApplication {
    fn new(mut editor: Editor, title: String, process_proxy: EventLoopProxy<ProcessWake>, server: Option<crate::server::Server>, window_size: Option<(u32, u32)>) -> Self {
        let wake_proxy = process_proxy.clone();
        editor.set_process_wake(Arc::new(move || { let _ = wake_proxy.send_event(ProcessWake::Output); }));
        Self { editor, modifiers: ModifiersState::default(), title, state: None, failure: None, cursor_position: (0.0, 0.0), mouse_down: None, started: std::time::Instant::now(), server, idle_waiters: Vec::new(), input_frame: 0, presented_frames: 0, last_presented_size: None, window_size }
    }

    fn drain_server(&mut self) -> bool {
        let changed = self.server.as_mut().is_some_and(|server| server.drain(&mut self.editor));
        let requests = self.server.as_mut().map_or_else(Vec::new, crate::server::Server::take_test_requests);
        for request in requests {
            match request {
                crate::server::TestRequest::Keys { keys, reply } => {
                    let result: Result<(), String> = keys.iter().try_for_each(|notation| test_key(notation).map(|key| self.editor.handle_key(key)));
                    let _ = reply.send(result.map(|_| crate::server::Reply::ok("")).unwrap_or_else(crate::server::Reply::error));
                    self.input_frame = self.presented_frames + 1;
                    if let Some(state) = &self.state { state.window.request_redraw(); }
                }
                crate::server::TestRequest::WaitIdle { reply } => { self.idle_waiters.push(reply); if let Some(state) = &self.state { state.window.request_redraw(); } }
                crate::server::TestRequest::State { reply } => { let response = self.state.as_ref().map(|state| crate::server::Reply::ok(state.state_json())).unwrap_or_else(|| crate::server::Reply::error("window is not ready")); let _ = reply.send(response); }
                crate::server::TestRequest::Screenshot { path, reply } => match &mut self.state { Some(state) => { state.request_screenshot(path, reply); state.window.request_redraw(); }, None => { let _ = reply.send(crate::server::Reply::error("window is not ready")); } },
            }
        }
        changed
    }

    fn reply_if_idle(&mut self) {
        let size_is_current = self.state.as_ref().is_some_and(|state| self.last_presented_size == Some((state.config.width, state.config.height)));
        if size_is_current && self.presented_frames >= self.input_frame && self.editor.next_deadline().is_none_or(|deadline| deadline > std::time::Instant::now()) {
            for reply in self.idle_waiters.drain(..) { let _ = reply.send(crate::server::Reply::ok("")); }
        }
    }

    fn handle_keyboard_input(&mut self, event_loop: &ActiveEventLoop, input: KeyEvent) {
        if let Some(key) = winit_key(&input, self.modifiers) {
            self.editor.handle_key(key);
            self.input_frame = self.presented_frames + 1;
            self.drain_server();
            if self.editor.should_quit() {
                event_loop.exit();
                return;
            }
            if let Some(state) = &self.state {
                state.window.request_redraw();
            }
        }
    }

    fn handle_mouse(&mut self, button: MouseButton, kind: MouseEventKind) {
        let Some(state) = &self.state else { return; };
        let position = pixel_to_cell_with_metrics(self.cursor_position.0, self.cursor_position.1, state.metrics);
        let modifiers = Modifiers { ctrl: self.modifiers.control_key(), meta: self.modifiers.alt_key(), shift: self.modifiers.shift_key(), super_key: self.modifiers.super_key(), hyper: false };
        self.editor.handle_mouse(MouseEvent::with_button(button, kind, position, modifiers, self.started.elapsed()));
        state.window.request_redraw();
    }

    fn handle_wheel(&mut self, delta: MouseScrollDelta) {
        let Some(state) = &self.state else { return; };
        let vertical = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(position) => position.y as f32 / state.metrics.line_height };
        let notches = vertical.abs().round().max(1.0) as usize;
        let direction = if vertical >= 0.0 { WheelDirection::Up } else { WheelDirection::Down };
        let position = pixel_to_cell_with_metrics(self.cursor_position.0, self.cursor_position.1, state.metrics);
        let modifiers = Modifiers { ctrl: self.modifiers.control_key(), meta: self.modifiers.alt_key(), shift: self.modifiers.shift_key(), super_key: self.modifiers.super_key(), hyper: false };
        for _ in 0..notches { self.editor.handle_wheel(WheelEvent::new(direction, position, modifiers, self.started.elapsed())); }
        state.window.request_redraw();
    }
}

impl ApplicationHandler<ProcessWake> for EditorApplication {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() || self.failure.is_some() {
            return;
        }
        let (width, height) = self.window_size.unwrap_or((900, 650));
        let attributes = Window::default_attributes()
            .with_inner_size(LogicalSize::new(width as f64, height as f64))
            // A monospace cell is about 0.6 em; the exact minimum is set again once metrics are measured.
            .with_min_inner_size({ let (width, height) = minimum_window_size(RenderMetrics { cell_width: FONT_SIZE * 0.6, ..RenderMetrics::scaled(1.0) }); LogicalSize::new(width, height) })
            .with_title(&self.title);
        // Wayland app_id / X11 class, so compositors such as Hyprland can identify the window.
        #[cfg(target_os = "linux")]
        let attributes = {
            let attributes = winit::platform::wayland::WindowAttributesExtWayland::with_name(
                attributes, APP_ID, APP_ID,
            );
            winit::platform::x11::WindowAttributesExtX11::with_name(attributes, APP_ID, APP_ID)
        };
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.failure = Some(format!("could not create window: {error}"));
                event_loop.exit();
                return;
            }
        };
        match pollster::block_on(WindowState::new(window, event_loop)) {
            Ok(state) => {
                state.window.request_redraw();
                self.state = Some(state);
            }
            Err(error) => {
                self.failure = Some(error);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: ProcessWake) {
        self.editor.poll_processes();
        self.drain_server();
        if let Some(state) = &self.state { state.window.request_redraw(); }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.drain_server();
        let deadline = self.editor.next_deadline();
        let server_poll = self.server.is_some().then(|| std::time::Instant::now() + std::time::Duration::from_millis(10));
        match deadline.into_iter().chain(server_poll).min() {
            Some(deadline) => event_loop.set_control_flow(ControlFlow::WaitUntil(deadline)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) { self.editor.tick(std::time::Instant::now()); }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::CursorMoved { position, .. } => {
                let scale_factor = self.state.as_ref().map_or(1.0, |state| state.window.scale_factor());
                self.cursor_position = physical_to_logical_pixels(position.x, position.y, scale_factor);
                if let Some(button) = self.mouse_down { self.handle_mouse(button, MouseEventKind::Drag); }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button { winit::event::MouseButton::Left => Some(MouseButton::Left), winit::event::MouseButton::Middle => Some(MouseButton::Middle), winit::event::MouseButton::Right => Some(MouseButton::Right), _ => None };
                if let Some(button) = button {
                    match state {
                        ElementState::Pressed => { self.mouse_down = Some(button); self.handle_mouse(button, MouseEventKind::Down); }
                        ElementState::Released => { self.handle_mouse(button, MouseEventKind::Up); self.mouse_down = None; }
                    }
                }
            },
            WindowEvent::MouseWheel { delta, .. } => self.handle_wheel(delta),
            WindowEvent::KeyboardInput { event, .. } => self.handle_keyboard_input(event_loop, event),
            WindowEvent::Resized(size) => {
                if let Some(state) = &mut self.state {
                    state.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                self.editor.poll_processes();
                self.drain_server();
                let echo = self.editor.echo_message();
                let minibuffer = self.editor.minibuffer();
                let which_key = self.editor.which_key_rows();
                let corfu = self.editor.corfu_popup();
                let hover = self.editor.hover_popup();
                if let Some(state) = &mut self.state
                    && let Err(error) = state.redraw(&mut self.editor, &echo, minibuffer.as_ref(), &which_key, corfu.as_ref(), hover.as_ref())
                {
                    self.failure = Some(error);
                    event_loop.exit();
                } else {
                    self.presented_frames += 1;
                    self.last_presented_size = self.state.as_ref().map(|state| (state.config.width, state.config.height));
                    self.reply_if_idle();
                }
            }
            _ => {}
        }
    }
}

/// Wayland app_id and X11 class of the editor window.
pub const APP_ID: &str = "omashu-emacs";

/// Converts a pressed winit event into the editor's platform-independent key.
fn winit_key(input: &KeyEvent, modifiers: ModifiersState) -> Option<Key> {
    if input.state != ElementState::Pressed {
        return None;
    }
    convert_key(&input.logical_key, input.text.as_deref(), modifiers)
}

/// Converts a winit logical key, its text and the modifier state into an editor key.
/// Returns `None` for keys the editor does not handle (for example Caps Lock).
pub fn convert_key(logical_key: &WinitKey, text: Option<&str>, modifiers: ModifiersState) -> Option<Key> {
    let mut modifiers = Modifiers {
        ctrl: modifiers.control_key(),
        meta: modifiers.alt_key(),
        shift: modifiers.shift_key(),
        super_key: modifiers.super_key(),
        hyper: false,
    };
    let base = match logical_key {
        WinitKey::Named(named) => named_key(*named)?,
        WinitKey::Character(character) => {
            // Wayland may put the Ctrl+C control character (U+0003) in `text`.
            // It is text-input data, not the logical key that keymap lookup needs;
            // retain the logical `c` so multi-key bindings such as C-c g work.
            let text = text.filter(|text| text.chars().count() == 1 && !text.chars().next().is_some_and(char::is_control));
            let character = text.unwrap_or(character).chars().collect::<Vec<_>>();
            if character.len() != 1 {
                return None;
            }
            // Logical text already includes Shift (for example, `A` or `!`).
            modifiers.shift = false;
            KeyBase::Char(character[0])
        }
        WinitKey::Dead(dead) => {
            // winit reports the first half of a hardware compose sequence as
            // `Dead`, then normally reports the continuation as a character.
            // Some platforms instead attach the already-composed text here;
            // pass that text through rather than leaving a keymap prefix that
            // could combine with it a second time.
            let committed = text.filter(|text| text.chars().count() == 1 && !text.chars().next().is_some_and(char::is_control));
            if let Some(character) = committed.and_then(|text| text.chars().next()).filter(|character| Some(*character) != *dead) {
                modifiers.shift = false;
                KeyBase::Char(character)
            } else {
                match dead {
                    Some('´' | '\'') => KeyBase::Char('\u{f000}'),
                    Some('`') => KeyBase::Char('\u{f001}'),
                    Some('¨') => KeyBase::Char('\u{f002}'),
                    Some('~') => KeyBase::Char('\u{f003}'),
                    _ => return None,
                }
            }
        }
        _ => return None,
    };
    // TODO(features.org: "Menu key as Hyper"): winit does not expose Hyper.
    Some(Key::new(modifiers, base))
}

/// Converts test transport notation into the same `convert_key` path used by
/// `WindowEvent::KeyboardInput`; the test server never dispatches parsed keys directly.
fn test_key(notation: &str) -> Result<Key, String> {
    // JSON transports literal text one scalar at a time; whitespace is valid text
    // even though it is intentionally invalid in symbolic key notation.
    let parsed: Key = if notation.chars().count() == 1 && notation.chars().next().is_some_and(char::is_whitespace) {
        Key::new(Modifiers::default(), KeyBase::Char(notation.chars().next().expect("checked scalar")))
    } else { notation.parse()? };
    // Hyper is produced by the physical Menu chord (Ctrl+Alt+Super), then
    // `Editor::handle_key` applies `translate_hyper`, exactly as real winit input does.
    let modifiers = (if parsed.modifiers.ctrl || parsed.modifiers.hyper { ModifiersState::CONTROL } else { ModifiersState::empty() })
        | (if parsed.modifiers.meta || parsed.modifiers.hyper { ModifiersState::ALT } else { ModifiersState::empty() })
        | (if parsed.modifiers.shift { ModifiersState::SHIFT } else { ModifiersState::empty() })
        | (if parsed.modifiers.super_key || parsed.modifiers.hyper { ModifiersState::SUPER } else { ModifiersState::empty() });
    let (logical, text) = match parsed.base {
        KeyBase::Char('\u{f000}') => (WinitKey::Dead(Some('´')), None),
        KeyBase::Char('\u{f001}') => (WinitKey::Dead(Some('`')), None),
        KeyBase::Char('\u{f002}') => (WinitKey::Dead(Some('¨')), None),
        KeyBase::Char('\u{f003}') => (WinitKey::Dead(Some('~')), None),
        KeyBase::Char(character) => (WinitKey::Character(SmolStr::new(character.to_string())), Some(character.to_string())),
        KeyBase::Backspace => (WinitKey::Named(NamedKey::Backspace), None), KeyBase::Delete => (WinitKey::Named(NamedKey::Delete), None),
        KeyBase::Tab => (WinitKey::Named(NamedKey::Tab), None), KeyBase::Escape => (WinitKey::Named(NamedKey::Escape), None),
        KeyBase::Left => (WinitKey::Named(NamedKey::ArrowLeft), None), KeyBase::Right => (WinitKey::Named(NamedKey::ArrowRight), None),
        KeyBase::Up => (WinitKey::Named(NamedKey::ArrowUp), None), KeyBase::Down => (WinitKey::Named(NamedKey::ArrowDown), None),
        KeyBase::Home => (WinitKey::Named(NamedKey::Home), None), KeyBase::End => (WinitKey::Named(NamedKey::End), None),
        KeyBase::PageUp => (WinitKey::Named(NamedKey::PageUp), None), KeyBase::PageDown => (WinitKey::Named(NamedKey::PageDown), None),
        KeyBase::F(number) => (WinitKey::Named(match number { 1 => NamedKey::F1, 2 => NamedKey::F2, 3 => NamedKey::F3, 4 => NamedKey::F4, 5 => NamedKey::F5, 6 => NamedKey::F6, 7 => NamedKey::F7, 8 => NamedKey::F8, 9 => NamedKey::F9, 10 => NamedKey::F10, 11 => NamedKey::F11, 12 => NamedKey::F12, _ => return Err(format!("unsupported function key {notation:?}")) }), None),
        KeyBase::Return | KeyBase::GuiReturn => (WinitKey::Named(NamedKey::Enter), None),
        KeyBase::Mouse(_) => return Err(format!("unsupported test key notation {notation:?}")),
    };
    convert_key(&logical, text.as_deref(), modifiers).ok_or_else(|| format!("unsupported test key notation {notation:?}"))
}

fn named_key(key: NamedKey) -> Option<KeyBase> {
    Some(match key {
        NamedKey::Space => KeyBase::Char(' '),
        NamedKey::Enter => KeyBase::GuiReturn,
        NamedKey::Backspace => KeyBase::Backspace,
        NamedKey::Delete => KeyBase::Delete,
        NamedKey::Tab => KeyBase::Tab,
        NamedKey::Escape => KeyBase::Escape,
        NamedKey::ArrowLeft => KeyBase::Left,
        NamedKey::ArrowRight => KeyBase::Right,
        NamedKey::ArrowUp => KeyBase::Up,
        NamedKey::ArrowDown => KeyBase::Down,
        NamedKey::Home => KeyBase::Home,
        NamedKey::End => KeyBase::End,
        NamedKey::PageUp => KeyBase::PageUp,
        NamedKey::PageDown => KeyBase::PageDown,
        NamedKey::F1 => KeyBase::F(1), NamedKey::F2 => KeyBase::F(2),
        NamedKey::F3 => KeyBase::F(3), NamedKey::F4 => KeyBase::F(4),
        NamedKey::F5 => KeyBase::F(5), NamedKey::F6 => KeyBase::F(6),
        NamedKey::F7 => KeyBase::F(7), NamedKey::F8 => KeyBase::F(8),
        NamedKey::F9 => KeyBase::F(9), NamedKey::F10 => KeyBase::F(10),
        NamedKey::F11 => KeyBase::F(11), NamedKey::F12 => KeyBase::F(12),
        _ => return None,
    })
}

struct WindowState {
    instance: Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: SurfaceConfiguration,
    font_system: FontSystem,
    swash_cache: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    text_renderer: TextRenderer,
    text: TextBuffer,
    /// The sole logical measurement source for text, layout, hit testing and rectangles.
    metrics: RenderMetrics,
    /// `None` means no icon/space is drawn, avoiding tofu glyphs.
    nerd_icon_font_size: Option<f32>,
    region_renderer: RectRenderer,
    theme: Theme,
    last_state: String,
    screenshot: Option<(PathBuf, mpsc::Sender<crate::server::Reply>)>,
    // Drop this after the surface; wgpu requires that ordering on some platforms.
    window: Arc<Window>,
}

impl WindowState {
    async fn new(window: Arc<Window>, event_loop: &ActiveEventLoop) -> Result<Self, String> {
        let size = window.inner_size();
        let instance = Instance::new(InstanceDescriptor::new_with_display_handle(Box::new(event_loop.owned_display_handle())));
        let surface = instance.create_surface(window.clone()).map_err(|error| format!("could not create GPU surface: {error}"))?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })
            .await
            .map_err(|error| format!("no GPU adapter available: {error}"))?;
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor::default())
            .await
            .map_err(|error| format!("could not create GPU device: {error}"))?;
        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities.formats.iter().copied().find(TextureFormat::is_srgb)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or_else(|| "GPU surface has no supported texture format".to_owned())?;
        // COPY_SRC lets the test harness read back the presented frame (S13); only when the surface allows it.
        let usage = TextureUsages::RENDER_ATTACHMENT | (capabilities.usages & TextureUsages::COPY_SRC);
        let config = SurfaceConfiguration {
            usage,
            format,
            width: size.width.max(1), height: size.height.max(1),
            present_mode: capabilities.present_modes.into_iter().find(|mode| *mode == PresentMode::Fifo).unwrap_or(PresentMode::Fifo),
            alpha_mode: capabilities.alpha_modes.first().copied().unwrap_or(CompositeAlphaMode::Opaque),
            view_formats: vec![], desired_maximum_frame_latency: 2, color_space: SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &config);
        let mut font_system = FontSystem::new();
        let metrics = RenderMetrics::new(&mut font_system, 1.0);
        let mut text = TextBuffer::new(&mut font_system, metrics.glyphon());
        text.set_size(Some(config.width as f32), Some(config.height as f32));
        let cache = Cache::new(&device);
        let viewport = Viewport::new(&device, &cache);
        let mut atlas = TextAtlas::new(&device, &queue, &cache, format);
        let text_renderer = TextRenderer::new(&mut atlas, &device, MultisampleState::default(), None);
        let nerd_icon_font_size = metrics.nerd_icon_font_size(&mut font_system, '\u{f15c}');
        let region_renderer = RectRenderer::new(&device, format);
        Ok(Self { instance, device, queue, surface, config, font_system, swash_cache: SwashCache::new(), viewport, atlas, text_renderer, text, metrics, nerd_icon_font_size, region_renderer, theme: Theme::load(), last_state: String::new(), screenshot: None, window })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 { return; }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.window.request_redraw();
    }

    fn request_screenshot(&mut self, path: PathBuf, reply: mpsc::Sender<crate::server::Reply>) { self.screenshot = Some((path, reply)); }

    fn state_json(&self) -> &str { &self.last_state }

    fn redraw(&mut self, editor: &mut Editor, echo: &str, minibuffer: Option<&MinibufferView>, which_key: &[String], corfu: Option<&crate::corfu::Popup>, hover: Option<&crate::hover::Popup>) -> Result<(), String> {
        let mut stats = frame_stats::begin();
        // wgpu surface dimensions are physical pixels; glyph layout remains in logical pixels.
        let scale = self.window.scale_factor() as f32;
        let logical_width = self.config.width as f32 / scale;
        let logical_height = self.config.height as f32 / scale;
        let text_scale = editor.text_scale_factor();
        let default_font_size = editor.default_font_size_pixels();
        // Recreate the Glyphon buffer only when a frame-wide font setting changes;
        // ordinary frames retain its allocation and atlas-facing state.
        if self.metrics.factor != text_scale || self.metrics.font_size != editor.render_font_size_pixels() {
            self.metrics = RenderMetrics::with_font_size(&mut self.font_system, default_font_size, text_scale);
            self.text = TextBuffer::new(&mut self.font_system, self.metrics.glyphon());
            self.nerd_icon_font_size = self.metrics.nerd_icon_font_size(&mut self.font_system, '\u{f15c}');
            let (width, height) = minimum_window_size(self.metrics);
            self.window.set_min_inner_size(Some(LogicalSize::new(width, height)));
        }
        let (columns, frame_rows) = frame_cell_counts(logical_width, logical_height, self.metrics);
        let (bottom, frame_layout) = frame_stats::measure(&mut stats, frame_stats::Phase::LayoutInputs, || {
            let bottom = bottom_area_layout_with_popup(columns, frame_rows, echo, minibuffer, which_key);
            // Splits, balance and windmove must use the total real frame size; echo-area
            // height is applied when the editor derives ordinary window snapshots.
            editor.set_frame_size(columns, frame_rows);
            let frame_layout = layout_frame_windows(columns, frame_rows, &bottom, editor.render_window_inputs(columns, bottom.buffer_rows));
            editor.save_window_top_lines(&frame_layout.windows);
            (bottom, frame_layout)
        });

        let cursor = frame_layout.windows.iter().find(|window| window.selected).and_then(|window| window.cursor).map(|(row, column, _)| {
            let (left, top, _, _) = cell_rect_with_metrics(row..row + 1, column..column + 1, self.metrics);
            ((left * scale) as u32 + 1, (top * scale) as u32 + 1)
        }).unwrap_or((0, 0));
        let snapshots = editor.window_snapshots();
        let buffer = editor.buffer();
        self.last_state = json!({
            "buffer": buffer.name(), "contents": buffer.contents(), "point": buffer.point_char_index(), "mark": buffer.mark_char_index(),
            "windows": snapshots.into_iter().map(|window| json!({"buffer": window.buffer, "point": window.point.saturating_sub(1), "geometry": window.edges})).collect::<Vec<_>>(),
            "echo_message": echo, "minibuffer_prompt": minibuffer.map(|view| view.display_prompt.clone()),
            "minibuffer_candidates": minibuffer.map(|view| view.candidates.iter().map(|candidate| candidate.text.clone()).collect::<Vec<_>>()).unwrap_or_default(),
            "window_width": self.config.width, "window_height": self.config.height,
            "cell_width": self.metrics.cell_width * scale, "cell_height": self.metrics.line_height * scale,
            "cursor": {"x": cursor.0, "y": cursor.1}
        }).to_string();
        drop(buffer);
        let fake_cursors = editor.render_fake_cursors(&frame_layout.windows);
        let mut screen = vec![vec![' '; columns]; frame_rows];
        let mut screen_faces = vec![vec!["default".to_owned(); columns]; frame_rows];
        let mut screen_backgrounds = vec![vec![None::<String>; columns]; frame_rows];
        let mut screen_underlines = vec![vec![None::<String>; columns]; frame_rows];
        let mut screen_icons = vec![vec![false; columns]; frame_rows];
        let visible_highlights = frame_stats::measure(&mut stats, frame_stats::Phase::Highlights, || editor.visible_highlights(&frame_layout.windows));
        let minibuffer_annotations = minibuffer.map(|view| view.candidates.iter().map(|candidate| {
            candidate.annotation.as_ref().map(|annotation| (
                annotation.column.unwrap_or_else(|| candidate.text.chars().count()),
                annotation.spans.clone(),
            ))
        }).collect::<Vec<_>>()).unwrap_or_default();
        let rich_text_started = frame_stats::mark(&stats);
        for window in &frame_layout.windows {
            let highlights = visible_highlights.iter().find(|(id, _)| *id == window.id).map(|(_, highlights)| highlights.as_slice()).unwrap_or(&[]);
            for (offset, text) in window.rows.iter().enumerate() {
                let row = window.edges[1] + offset;
                if row >= frame_rows { continue; }
                let body_row = offset + 1 < window.rows.len();
                let text_left = window.edges[0] + if body_row { window.gutter_columns } else { 0 };
                if body_row && let Some(number) = window.line_numbers.get(offset).and_then(Option::as_ref) {
                    for (column, character) in number.text.chars().enumerate() {
                        if window.edges[0] + column < columns {
                            screen[row][window.edges[0] + column] = character;
                            screen_faces[row][window.edges[0] + column] = number.face.into();
                        }
                    }
                }
                let source = body_row.then(|| window.visible_rows.get(offset)).flatten();
                // Dired's icon belongs to the logical line's first screen row only.
                let decoration = source.filter(|source| source.source_start == 0)
                    .and_then(|source| window.dired_decorations.get(source.source_line.saturating_sub(window.top_line)))
                    .and_then(Option::as_ref);
                let display = dired_display_layout(text, decoration, self.nerd_icon_font_size.is_some(), text_left);
                for (column, character) in display.text.chars().enumerate() {
                    if text_left + column < columns { screen[row][text_left + column] = character; }
                }
                if let Some(icon_column) = display.icon_column
                    && icon_column < columns
                { screen_icons[row][icon_column] = true; }
                // The last row is the mode line, not buffer text.  Every other row
                // requests only this window's visible source line and clips to its columns.
                // Rows below the end of the buffer have no source line: they stay empty.
                if body_row && let Some(source) = source {
                    let line_highlights = highlights.iter().filter_map(|(line, start, end, capture)| (*line == source.source_line).then(|| {
                        (display_column(source.source_start, (*start).max(source.source_start), row_source_map(&window.face_runs, offset).as_deref()), display_column(source.source_start, (*end).min(source.source_end), row_source_map(&window.face_runs, offset).as_deref()), capture.clone())
                    }).filter(|(start, end, _)| start < end)).collect::<Vec<_>>();
                    // Explicit presentation spans (Magit, RSpec, and yasnippet's
                    // active field) take precedence over syntax captures.
                    let mut face_spans = window.face_runs.iter().filter_map(|run| (run.line == source.source_line.saturating_sub(window.top_line)).then(|| {
                        (display_column(source.source_start, run.start.max(source.source_start), row_source_map(&window.face_runs, offset).as_deref()), display_column(source.source_start, run.end.min(source.source_end), row_source_map(&window.face_runs, offset).as_deref()), run.face.clone())
                    }).filter(|(start, end, _)| start < end)).collect::<Vec<_>>();
                    let rows_columns = 0..text.chars().count();
                    let runs = if face_spans.is_empty() {
                        build_line_spans(text, &line_highlights, rows_columns)
                    } else {
                        // Retain syntax outside explicit spans; the latter stay first
                        // and therefore win for their active-field cells.
                        let mut start = 0;
                        face_spans.extend(build_line_spans(text, &line_highlights, rows_columns.clone()).into_iter().map(|run| {
                            let end = start + run.text.chars().count();
                            let span = (start, end, run.face);
                            start = end;
                            span
                        }));
                        magit_line_spans(text, &face_spans, rows_columns)
                    };
                    let mut column = 0;
                    for run in runs {
                        for _ in run.text.chars() {
                            if text_left + column < columns {
                                let cell = text_left + column;
                                screen_faces[row][cell] = run.face.clone();
                                if self.theme.face(&run.face).background.is_some() { screen_backgrounds[row][cell] = Some(run.face.clone()); }
                                if self.theme.face(&run.face).underline { screen_underlines[row][cell] = Some(run.face.clone()); }
                            }
                            column += 1;
                        }
                    }
                    if let Some(decoration) = decoration {
                        for (range, face) in crate::dired::face_ranges(decoration) {
                            // The icon and its following space are display-only cells before the name.
                            let shift = usize::from(self.nerd_icon_font_size.is_some() && range.start >= decoration.name.start) * 2;
                            for column in range.start + shift..range.end + shift {
                                if text_left + column < columns { screen_faces[row][text_left + column] = face.into(); }
                            }
                        }
                    }
                }
            }
        }
        // Eldoc-box's child frame is rendered above text.  Its content is wrapped
        // and clipped to the recorded 800×600 pixel maximum and parent window.
        if let Some(popup) = hover
            && let Some(window) = frame_layout.windows.iter().find(|window| window.selected)
            && let Some((cursor_row, cursor_column, _)) = window.cursor
        {
            let max_columns = (crate::hover::MAX_WIDTH_PX / self.metrics.cell_width).floor() as usize;
            let max_rows = (crate::hover::MAX_HEIGHT_PX / self.metrics.line_height).floor() as usize;
            let available = window.edges[2].saturating_sub(cursor_column).saturating_sub(1).min(max_columns).max(1);
            let mut rows = Vec::new();
            for line in popup.text.lines() { let mut line = line.chars(); loop { let row = line.by_ref().take(available).collect::<String>(); if row.is_empty() { break; } rows.push(row); } if rows.len() >= max_rows.saturating_sub(2) { break; } }
            if rows.is_empty() { rows.push(String::new()); }
            let width = rows.iter().map(|row| row.chars().count()).max().unwrap_or(0).saturating_add(2).min(available.saturating_add(2));
            let height = rows.len().saturating_add(2).min(max_rows);
            let last = window.mode_line_row.min(frame_layout.bottom_start_row);
            let top = if cursor_row.saturating_add(1 + height) <= last { cursor_row + 1 } else { cursor_row.saturating_sub(height) };
            for row_offset in 0..height { for column_offset in 0..width {
                let row = top + row_offset; let column = cursor_column + column_offset;
                if row >= last || column >= columns { continue; }
                let edge = row_offset == 0 || row_offset + 1 == height || column_offset == 0 || column_offset + 1 == width;
                let character = if edge { if (row_offset == 0 || row_offset + 1 == height) && (column_offset == 0 || column_offset + 1 == width) { '+' } else if row_offset == 0 || row_offset + 1 == height { '-' } else { '|' } } else { rows.get(row_offset - 1).and_then(|line| line.chars().nth(column_offset - 1)).unwrap_or(' ') };
                screen[row][column] = character; screen_faces[row][column] = if edge { "eldoc-box-border" } else { "eldoc-box-body" }.into(); screen_backgrounds[row][column] = Some(if edge { "eldoc-box-border" } else { "eldoc-box-body" }.into());
            }}
        }
        // Corfu is an in-buffer popup: its fixed-width rows begin below point,
        // are clipped to the selected window body, and never affect layout.
        if let Some(popup) = corfu
            && let Some(window) = frame_layout.windows.iter().find(|window| window.selected)
            && let Some((cursor_row, cursor_column, _)) = window.cursor
        {
            let width = popup.width.min(window.edges[2].saturating_sub(cursor_column)).min(columns.saturating_sub(cursor_column));
            let last_row = window.mode_line_row.min(frame_layout.bottom_start_row);
            for (offset, candidate) in popup.candidates.iter().enumerate() {
                let row = cursor_row + 1 + offset;
                if row >= last_row { break; }
                let selected = offset == popup.selection;
                for column in 0..width {
                    let cell = cursor_column + column;
                    screen[row][cell] = candidate.chars().nth(column).unwrap_or(' ');
                    screen_faces[row][cell] = if selected { "ivy-current-match" } else { "default" }.into();
                    screen_backgrounds[row][cell] = Some(if selected { "ivy-current-match" } else { "highlight" }.into());
                }
            }
        }
        for (offset, row) in frame_layout.bottom_rows.iter().enumerate() {
            let target = frame_layout.bottom_start_row + offset;
            if target < frame_rows {
                for (column, character) in row.text.chars().enumerate().take(columns) { screen[target][column] = character; }
                if minibuffer.is_some() && offset == 0 {
                    for face in screen_faces[target].iter_mut().take(row.text.chars().count().min(columns)) { *face = "minibuffer-prompt".into(); }
                } else if minibuffer.is_some() && offset > 0
                    && let Some(Some((column, spans))) = minibuffer_annotations.get(offset - 1) {
                    for span in spans {
                        for face in screen_faces[target].iter_mut().skip(column + span.start).take(span.end.saturating_sub(span.start)).take(columns.saturating_sub(column + span.start)) {
                            *face = crate::theme::marginalia_face(&span.face).into();
                        }
                    }
                }
                if row.selected {
                    // Text on the selection bar uses the bar's face so it keeps its contrast.
                    for face in screen_faces[target].iter_mut().take(columns) { *face = "ivy-current-match".into(); }
                }
            }
        }
        let mut rich_text = Vec::<(String, Attrs<'static>)>::new();
        for (row, faces) in screen_faces.iter().enumerate() {
            for ((character, face), icon) in screen[row].iter().zip(faces).zip(&screen_icons[row]) {
                let mut attrs = face_attrs(self.theme.face(face));
                if *icon { attrs = attrs.family(Family::Name("FiraCode Nerd Font Mono")).metrics(Metrics::new(self.nerd_icon_font_size.expect("icon cell was marked only with a font size"), self.metrics.line_height)); }
                if rich_text.last().is_some_and(|(_, previous)| *previous == attrs) {
                    rich_text.last_mut().expect("checked above").0.push(*character);
                } else {
                    rich_text.push((character.to_string(), attrs));
                }
            }
            if row + 1 < frame_rows { rich_text.push(("\n".into(), face_attrs(self.theme.face("default")))); }
        }
        frame_stats::record(&mut stats, frame_stats::Phase::RichText, rich_text_started, rich_text.len());
        frame_stats::measure(&mut stats, frame_stats::Phase::Shaping, || {
            self.text.set_size(Some(logical_width - PADDING * 2.0), Some(logical_height));
            self.text.set_rich_text(rich_text.iter().map(|(text, attrs)| (text.as_str(), attrs.clone())), &text_attrs(), Shaping::Advanced, None);
            self.text.shape_until_scroll(&mut self.font_system, false);
        });

        let x = |value: f32| value / logical_width * 2.0 - 1.0;
        let y = |value: f32| 1.0 - value / logical_height * 2.0;
        let surface_is_srgb = self.config.format.is_srgb();
        let mut vertices = Vec::new();
        // Every fill shares the same text-area bounds as glyph rendering.  In
        // particular this clips full-row hl-line, regions, Magit faces, completion
        // rows, and Corfu cells before they become GPU geometry.
        let mut rectangle = |left: f32, top: f32, right: f32, bottom: f32, color: [f32; 4]| {
            let left = left.max(PADDING);
            let top = top.max(PADDING);
            let right = right.min(logical_width - PADDING);
            let bottom = bottom.min(logical_height - PADDING);
            if left >= right || top >= bottom { return; }
            vertices.extend([RectVertex { position: [x(left), y(top)], color }, RectVertex { position: [x(right), y(top)], color }, RectVertex { position: [x(right), y(bottom)], color }, RectVertex { position: [x(left), y(top)], color }, RectVertex { position: [x(right), y(bottom)], color }, RectVertex { position: [x(left), y(bottom)], color }]);
        };
        for (row, backgrounds) in screen_backgrounds.iter().enumerate() {
            for (column, face) in backgrounds.iter().enumerate() {
                if let Some(face) = face {
                    let (left, top, right, bottom) = cell_rect_with_metrics(row..row + 1, column..column + 1, self.metrics);
                    rectangle(left, top, right, bottom, gpu_color(self.theme.face(face).background.expect("recorded face background"), surface_is_srgb));
                }
            }
        }
        for background in background_rectangles_with_fake_cursors(&frame_layout, &fake_cursors) {
            let (left, top, right, bottom) = cell_rect_with_metrics(background.row..background.row + 1, background.start_col..background.end_col, self.metrics);
            match background.face {
                "cursor-hollow" => {
                    let stroke = 2.0 * self.metrics.factor;
                    let color = gpu_color(self.theme.face("cursor").background.unwrap_or(self.theme.face("cursor").foreground), surface_is_srgb);
                    rectangle(left, top, right, top + stroke, color);
                    rectangle(left, bottom - stroke, right, bottom, color);
                    rectangle(left, top, left + stroke, bottom, color);
                    rectangle(right - stroke, top, right, bottom, color);
                }
                "ivy-current-match" => rectangle(left, top, right, bottom, gpu_color(self.theme.candidate_selection().0, surface_is_srgb)),
                face => rectangle(left, top, right, bottom, gpu_color(self.theme.face(face).background.unwrap_or(self.theme.face(face).foreground), surface_is_srgb)),
            }
        }
        // Guides use the same pre-blended sRGB-to-linear solid-fill route as every
        // other rectangle.  One physical pixel stays one pixel on HiDPI displays.
        for guide in frame_layout.windows.iter().flat_map(indent_bar_layouts) {
            let (left, top, _right, bottom) = cell_rect_with_metrics(guide.row..guide.row + 1, guide.column..guide.column + 1, self.metrics);
            rectangle(left, top, left + 1.0 / scale, bottom, gpu_color(self.theme.indent_bar_color(guide.current), surface_is_srgb));
        }
        if let Some((row, column)) = bottom.cursor { let (left, top, right, bottom) = cell_rect_with_metrics(row..row + 1, column..column + 1, self.metrics); rectangle(left, top, right, bottom, gpu_color(self.theme.face("cursor").background.unwrap_or(self.theme.face("cursor").foreground), surface_is_srgb)); }
        for (row, underlines) in screen_underlines.iter().enumerate() {
            for (column, face) in underlines.iter().enumerate() {
                if let Some(face) = face {
                    let (left, _top, right, bottom) = cell_rect_with_metrics(row..row + 1, column..column + 1, self.metrics);
                    let stroke = self.metrics.factor.max(1.0);
                    rectangle(left, bottom - stroke, right, bottom, gpu_color(self.theme.face(face).foreground, surface_is_srgb));
                }
            }
        }
        drop(rectangle);
        self.region_renderer.update(&self.device, &self.queue, &vertices);
        self.viewport.update(&self.queue, Resolution { width: self.config.width, height: self.config.height });
        // Grid cells may end at a fractional physical pixel.  Clip both shaped glyphs
        // and cell rectangles to the usable text area so antialiasing and fills cannot
        // leak into the fixed frame padding.
        let padding = (PADDING * scale).ceil() as u32;
        let clip_right = self.config.width.saturating_sub(padding);
        let clip_bottom = self.config.height.saturating_sub(padding);
        // Glyphon applies `TextArea::scale` to `TextBounds`, so its bounds stay in
        // logical coordinates while the wgpu scissor above is physical.
        let bounds = TextBounds { left: PADDING as i32, top: PADDING as i32, right: (logical_width - PADDING).floor() as i32, bottom: (logical_height - PADDING).floor() as i32 };
        frame_stats::measure(&mut stats, frame_stats::Phase::Prepare, || self.text_renderer.prepare(&self.device, &self.queue, &mut self.font_system, &mut self.atlas, &self.viewport,
            [TextArea { buffer: &self.text, left: PADDING * scale, top: PADDING * scale, scale, bounds, default_color: glyph_color(self.theme.face("default").foreground), custom_glyphs: &[] }],
            &mut self.swash_cache)).map_err(|error| format!("could not prepare text rendering: {error}"))?;
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(_) => { frame_stats::discard(&mut stats, "suboptimal"); frame_stats::finish(stats); self.surface.configure(&self.device, &self.config); self.window.request_redraw(); return Ok(()); }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => { frame_stats::finish(stats); self.window.request_redraw(); return Ok(()); }
            wgpu::CurrentSurfaceTexture::Outdated => { frame_stats::discard(&mut stats, "outdated"); frame_stats::finish(stats); self.surface.configure(&self.device, &self.config); self.window.request_redraw(); return Ok(()); }
            wgpu::CurrentSurfaceTexture::Lost => { self.surface = self.instance.create_surface(self.window.clone()).map_err(|error| format!("could not recreate GPU surface: {error}"))?; self.surface.configure(&self.device, &self.config); self.window.request_redraw(); return Ok(()); }
            wgpu::CurrentSurfaceTexture::Validation => return Err("GPU surface validation failed".to_owned()),
        };
        let view = frame.texture.create_view(&TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("omashu-emacs render") });
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor { label: Some("omashu-emacs text"), color_attachments: &[Some(RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(clear_color(self.theme.face("default").background.expect("default has background"), surface_is_srgb)), store: wgpu::StoreOp::Store } })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
            pass.set_scissor_rect(padding, padding, clip_right.saturating_sub(padding), clip_bottom.saturating_sub(padding));
            self.region_renderer.render(&mut pass);
            self.text_renderer.render(&self.atlas, &self.viewport, &mut pass).map_err(|error| format!("could not render text: {error}"))?;
        }
        let screenshot = self.screenshot.take();
        // The reply carries this exact redraw's state, so test geometry cannot be
        // paired with an earlier frame when Hyprland configures a new surface size.
        let screenshot_state = self.last_state.clone();
        let readback = screenshot.as_ref().map(|_| {
            let bytes_per_pixel = 4;
            let unpadded = self.config.width * bytes_per_pixel;
            let padded = unpadded.div_ceil(COPY_BYTES_PER_ROW_ALIGNMENT) * COPY_BYTES_PER_ROW_ALIGNMENT;
            let buffer = self.device.create_buffer(&BufferDescriptor { label: Some("test screenshot readback"), size: (padded * self.config.height) as u64, usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ, mapped_at_creation: false });
            encoder.copy_texture_to_buffer(TexelCopyTextureInfo { texture: &frame.texture, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All }, TexelCopyBufferInfo { buffer: &buffer, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(self.config.height) } }, Extent3d { width: self.config.width, height: self.config.height, depth_or_array_layers: 1 });
            (buffer, unpadded, padded)
        });
        let submit_started = frame_stats::mark(&stats);
        self.queue.submit(Some(encoder.finish()));
        if let (Some((path, reply)), Some((buffer, unpadded, padded))) = (screenshot, readback) {
            let slice = buffer.slice(..); let (done, received) = mpsc::channel();
            slice.map_async(MapMode::Read, move |result| { let _ = done.send(result); });
            let result = match self.device.poll(PollType::Wait { submission_index: None, timeout: None }) {
                Ok(_) => received.recv().map_err(|error| format!("screenshot map failed before callback: {error}")).and_then(|result| result.map_err(|error| format!("screenshot map failed: {error}"))),
                Err(error) => Err(format!("screenshot GPU poll failed: {error}")),
            };
            let result = result.and_then(|_| {
                let mapped = slice.get_mapped_range().map_err(|error| format!("screenshot map failed: {error}"))?; let mut pixels = Vec::with_capacity((unpadded * self.config.height) as usize);
                for row in mapped.chunks(padded as usize).take(self.config.height as usize) { pixels.extend_from_slice(&row[..unpadded as usize]); }
                drop(mapped); buffer.unmap();
                if matches!(self.config.format, TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb) { for pixel in pixels.as_chunks_mut::<4>().0 { pixel.swap(0, 2); } }
                let file = std::fs::File::create(&path).map_err(|error| format!("could not create screenshot {}: {error}", path.display()))?;
                let mut encoder = png::Encoder::new(file, self.config.width, self.config.height); encoder.set_color(png::ColorType::Rgba); encoder.set_depth(png::BitDepth::Eight);
                let mut writer = encoder.write_header().map_err(|error| format!("could not write screenshot header: {error}"))?;
                writer.write_image_data(&pixels).map_err(|error| format!("could not write screenshot {}: {error}", path.display()))?;
                writer.finish().map_err(|error| format!("could not finish screenshot {}: {error}", path.display()))?;
                Ok(())
            });
            let _ = reply.send(match result { Ok(()) => crate::server::Reply::ok(screenshot_state), Err(error) => crate::server::Reply::error(error) });
        }
        self.queue.present(frame);
        frame_stats::record(&mut stats, frame_stats::Phase::SubmitPresent, submit_started, 0);
        self.atlas.trim();
        frame_stats::finish(stats);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{convert_key, row_source_map, test_key, FaceRun};

    #[test]
    fn plain_rows_have_no_source_map() {
        assert_eq!(row_source_map(&[FaceRun { line: 0, start: 0, end: 1, face: "default".into() }], 0), None);
    }
    use crate::keys::{Key, KeyBase, Modifiers};
    use winit::keyboard::{Key as WinitKey, ModifiersState, SmolStr};

    #[test]
    fn test_transport_maps_ret_through_winit_translation() {
        assert_eq!(test_key("RET").unwrap(), Key::named(KeyBase::GuiReturn));
        assert_eq!(test_key("<return>").unwrap(), Key::named(KeyBase::GuiReturn));
        assert_eq!(test_key(" ").unwrap(), Key::named(KeyBase::Char(' ')));
    }

    #[test]
    fn dead_key_translation_maps_known_accents_and_prefers_committed_text() {
        let modifiers = ModifiersState::default();
        for (dead, expected) in [('´', '\u{f000}'), ('\'', '\u{f000}'), ('`', '\u{f001}'), ('¨', '\u{f002}'), ('~', '\u{f003}')] {
            assert_eq!(convert_key(&WinitKey::Dead(Some(dead)), None, modifiers), Some(Key::named(KeyBase::Char(expected))), "{dead:?}");
        }
        assert_eq!(convert_key(&WinitKey::Dead(Some('´')), Some("é"), modifiers), Some(Key::named(KeyBase::Char('é'))), "platform text wins over a dead-key prefix");
        assert_eq!(test_key("<dead-acute>").unwrap(), Key::named(KeyBase::Char('\u{f000}')));
    }

    #[test]
    fn test_transport_and_winit_menu_chord_produce_the_same_hyper_input() {
        let menu = ModifiersState::CONTROL | ModifiersState::ALT | ModifiersState::SUPER;
        let winit = convert_key(&WinitKey::Character(SmolStr::new("o")), Some("o"), menu).unwrap();
        assert_eq!(test_key("H-o").unwrap(), winit);
        assert_eq!(crate::keys::translate_hyper(winit), Key::new(Modifiers { hyper: true, ..Modifiers::default() }, KeyBase::Char('o')));
    }
}

/// Opt-in frame statistics (`OMASHU_EMACS_FRAME_STATS=1`). The disabled path performs no
/// timing, allocation, locking, or output; it only takes a cached boolean branch.
mod frame_stats {
    use std::{sync::{Mutex, OnceLock}, time::{Duration, Instant}};

    #[derive(Clone, Copy)]
    pub(super) enum Phase { LayoutInputs, Highlights, RichText, Shaping, Prepare, SubmitPresent }
    const PHASES: usize = 6;

    #[derive(Clone, Copy, Default)]
    struct PhaseStats { total: Duration, maximum: Duration }
    struct Stats { since: Instant, redraws: u32, phases: [PhaseStats; PHASES], spans: usize, discarded: Vec<&'static str> }
    pub(super) struct Frame { phases: [PhaseStats; PHASES], spans: usize, discarded: Vec<&'static str> }
    static STATS: Mutex<Option<Stats>> = Mutex::new(None);
    static ENABLED: OnceLock<bool> = OnceLock::new();

    fn enabled() -> bool { *ENABLED.get_or_init(|| std::env::var_os("OMASHU_EMACS_FRAME_STATS").as_deref() == Some(std::ffi::OsStr::new("1"))) }
    fn index(phase: Phase) -> usize { match phase { Phase::LayoutInputs => 0, Phase::Highlights => 1, Phase::RichText => 2, Phase::Shaping => 3, Phase::Prepare => 4, Phase::SubmitPresent => 5 } }

    pub(super) fn begin() -> Option<Frame> { enabled().then(|| Frame { phases: [PhaseStats::default(); PHASES], spans: 0, discarded: Vec::new() }) }
    pub(super) fn mark(frame: &Option<Frame>) -> Option<Instant> { frame.as_ref().map(|_| Instant::now()) }
    pub(super) fn record(frame: &mut Option<Frame>, phase: Phase, started: Option<Instant>, spans: usize) {
        let (Some(frame), Some(started)) = (frame.as_mut(), started) else { return; };
        let elapsed = started.elapsed();
        let phase = &mut frame.phases[index(phase)];
        phase.total += elapsed;
        phase.maximum = phase.maximum.max(elapsed);
        frame.spans += spans;
    }
    pub(super) fn measure<T>(frame: &mut Option<Frame>, phase: Phase, work: impl FnOnce() -> T) -> T {
        let started = mark(frame);
        let value = work();
        record(frame, phase, started, 0);
        value
    }
    pub(super) fn discard(frame: &mut Option<Frame>, reason: &'static str) { if let Some(frame) = frame { frame.discarded.push(reason); } }

    pub(super) fn finish(frame: Option<Frame>) {
        let Some(frame) = frame else { return; };
        let mut guard = STATS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let stats = guard.get_or_insert_with(|| Stats { since: Instant::now(), redraws: 0, phases: [PhaseStats::default(); PHASES], spans: 0, discarded: Vec::new() });
        stats.redraws += 1;
        stats.spans += frame.spans;
        stats.discarded.extend(frame.discarded);
        for (total, frame) in stats.phases.iter_mut().zip(frame.phases) {
            total.total += frame.total;
            total.maximum = total.maximum.max(frame.maximum);
        }
        if stats.since.elapsed() >= Duration::from_secs(1) {
            let micros = |phase: PhaseStats| (phase.total.as_secs_f64() * 1_000_000.0 / stats.redraws.max(1) as f64, phase.maximum.as_secs_f64() * 1_000_000.0);
            let [layout, highlights, rich, shaping, prepare, submit] = stats.phases.map(micros);
            eprintln!("frame-stats: {} redraws/s; layout inputs avg/max {:.1}/{:.1}us; highlights avg/max {:.1}/{:.1}us; rich text ({} spans) avg/max {:.1}/{:.1}us; shaping (set_rich_text + shape) avg/max {:.1}/{:.1}us; text_renderer.prepare avg/max {:.1}/{:.1}us; GPU submit/present avg/max {:.1}/{:.1}us; discarded: {:?}", stats.redraws, layout.0, layout.1, highlights.0, highlights.1, stats.spans, rich.0, rich.1, shaping.0, shaping.1, prepare.0, prepare.1, submit.0, submit.1, stats.discarded);
            *stats = Stats { since: Instant::now(), redraws: 0, phases: [PhaseStats::default(); PHASES], spans: 0, discarded: Vec::new() };
        }
    }
}
