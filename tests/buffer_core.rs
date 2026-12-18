use std::fs;

use omashu_emacs::buffer::Buffer;
use tempfile::tempdir;

#[test]
fn opens_missing_file_as_empty_buffer_bound_for_save() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("new.txt");

    let mut buffer = Buffer::open(&path).unwrap();
    assert_eq!(buffer.line_count(), 1);
    assert_eq!(buffer.line_text(0).as_deref(), Some(""));
    assert!(!buffer.is_modified());

    buffer.insert_str("hello");
    assert_eq!(buffer.save().unwrap(), format!("Wrote {}", path.display()));
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello");
    assert!(!buffer.is_modified());
}

#[test]
fn editing_handles_boundaries_and_multibyte_characters() {
    let mut buffer = Buffer::new();
    buffer.delete_backward();
    buffer.delete_forward();
    assert_eq!(buffer.point(), (0, 0));

    buffer.insert_str("é🙂");
    assert_eq!(buffer.point(), (0, 2));
    buffer.delete_backward();
    assert_eq!(buffer.line_text(0).as_deref(), Some("é"));
    assert_eq!(buffer.point(), (0, 1));
    buffer.delete_forward();
    assert_eq!(buffer.line_text(0).as_deref(), Some("é"));

    buffer.newline();
    buffer.insert_str("x");
    assert_eq!(buffer.line_count(), 2);
    assert_eq!(buffer.point(), (1, 1));
    buffer.delete_backward();
    buffer.delete_backward();
    assert_eq!(buffer.line_count(), 1);
    assert_eq!(buffer.line_text(0).as_deref(), Some("é"));
}

#[test]
fn horizontal_movement_and_line_commands_are_clamped() {
    let mut buffer = Buffer::new();
    buffer.insert_str("abc\nde");

    buffer.beginning_of_line();
    assert_eq!(buffer.point(), (1, 0));
    buffer.backward_char();
    assert_eq!(buffer.point(), (0, 3));
    buffer.end_of_line();
    assert_eq!(buffer.point(), (0, 3));
    buffer.forward_char();
    assert_eq!(buffer.point(), (1, 0));
    buffer.end_of_line();
    assert_eq!(buffer.point(), (1, 2));
    buffer.forward_char();
    assert_eq!(buffer.point(), (1, 2));
}

#[test]
fn vertical_movement_retains_goal_column_and_resets_after_non_vertical_command() {
    let mut buffer = Buffer::new();
    buffer.insert_str("abcdef\nx\nabcdef");
    buffer.beginning_of_line();
    for _ in 0..5 {
        buffer.forward_char();
    }
    assert_eq!(buffer.point(), (2, 5));

    buffer.previous_line();
    assert_eq!(buffer.point(), (1, 1));
    buffer.previous_line();
    assert_eq!(buffer.point(), (0, 5));
    buffer.next_line();
    assert_eq!(buffer.point(), (1, 1));
    buffer.next_line();
    assert_eq!(buffer.point(), (2, 5));

    buffer.beginning_of_line();
    buffer.previous_line();
    assert_eq!(buffer.point(), (1, 0));
    buffer.next_line();
    assert_eq!(buffer.point(), (2, 0));
    buffer.next_line();
    assert_eq!(buffer.point(), (2, 6));
    buffer.previous_line();
    buffer.previous_line();
    assert_eq!(buffer.point(), (0, 0));
}

#[test]
fn save_preserves_permissions_and_failed_save_does_not_change_original() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("existing.txt");
    fs::write(&path, "old").unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

        let mut buffer = Buffer::open(&path).unwrap();
        buffer.end_of_line();
        buffer.insert_str(" new");
        buffer.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "old new");
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);
    }

    let mut no_path = Buffer::new();
    no_path.insert_str("unsaved");
    assert!(no_path.save().is_err());

    let unchanged = directory.path().join("unchanged.txt");
    fs::write(&unchanged, "original").unwrap();
    let mut buffer = Buffer::open(&unchanged).unwrap();
    buffer.end_of_line();
    buffer.insert_str(" changed");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let original_permissions = fs::metadata(directory.path()).unwrap().permissions();
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let result = buffer.save();
        fs::set_permissions(directory.path(), original_permissions).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&unchanged).unwrap(), "original");
    }
}
