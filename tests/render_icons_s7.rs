use glyphon::FontSystem;
use omashu_emacs::{dired::{EntryKind, LineDecoration}, render::{dired_display_layout, dired_display_line, glyph_x, glyph_x_with_icon_prefix, measure_cell_width, nerd_icon_advance, nerd_icon_font_size}};

fn decoration() -> LineDecoration {
    LineDecoration { kind: EntryKind::Regular, icon: omashu_emacs::icons::DiredIcon::Regular, mark: ' ', mode: "-rw-r--r--".into(), details: None, name: 2..7 }
}

#[test]
fn dired_icon_layout_uses_materialized_name_columns_in_hidden_and_detailed_split_windows() {
    let hidden = LineDecoration { kind: EntryKind::Regular, icon: omashu_emacs::icons::DiredIcon::Regular, mark: ' ', mode: "-rw-r--r--".into(), details: None, name: 2..11 };
    let detailed = LineDecoration { kind: EntryKind::Regular, icon: omashu_emacs::icons::DiredIcon::Regular, mark: ' ', mode: "-rw-r--r--".into(), details: None, name: 33..42 };

    let hidden_layout = dired_display_layout("  alpha.txt", Some(&hidden), true, 0);
    assert_eq!(hidden_layout.icon_column, Some(2));
    assert_eq!(hidden_layout.name_column, Some(4));
    assert_eq!(hidden_layout.text, "  \u{f15c} alpha.txt");

    let detailed_line = "  -rw-r--r-- 1 user group 0 Jan  2 2026 alpha.txt";
    let detailed_layout = dired_display_layout(detailed_line, Some(&detailed), true, 0);
    assert_eq!(detailed_layout.icon_column, Some(33));
    assert_eq!(detailed_layout.name_column, Some(35));

    let split_layout = dired_display_layout("  alpha.txt", Some(&hidden), true, 40);
    assert_eq!(split_layout.icon_column, Some(42));
    assert_eq!(split_layout.name_column, Some(44));
}

#[test]
fn icon_prefix_is_display_only_and_fallback_reserves_no_cells() {
    let source = "  a.txt";
    assert_eq!(dired_display_line(source, Some(&decoration()), false), source);
    let mut fonts = FontSystem::new();
    let advance = nerd_icon_advance(&mut fonts, '\u{f15c}');
    let size = nerd_icon_font_size(&mut fonts, '\u{f15c}');
    let shown = dired_display_line(source, Some(&decoration()), size.is_some());
    assert_eq!(shown.chars().count(), source.chars().count() + if size.is_some() { 2 } else { 0 });

    let cell = measure_cell_width(&mut fonts);
    if let Some(size) = size {
        assert!(advance.unwrap() > 0.0, "installed Nerd icon has a measurable advance");
        for column in 0..source.chars().count() {
            let actual = glyph_x_with_icon_prefix(&mut fonts, '\u{f15c}', source, size, column);
            assert!((actual - (column + 2) as f32 * cell).abs() < 0.5, "icon prefix column {column}: {actual} != {}", (column + 2) as f32 * cell);
        }
    } else {
        for column in 0..source.chars().count() {
            let actual = glyph_x(&mut fonts, source, column);
            assert!((actual - column as f32 * cell).abs() < 0.5, "fallback column {column}: {actual} != {}", column as f32 * cell);
        }
    }
}
