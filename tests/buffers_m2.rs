use std::fs;

use omashu_emacs::{buffer::Buffer, buffers::BufferList};
use tempfile::tempdir;

#[test]
fn buffer_list_tracks_recency_and_other_buffer() {
    let directory = tempdir().unwrap();
    let first = directory.path().join("first.txt");
    let second = directory.path().join("second.txt");
    let mut buffers = BufferList::new(Buffer::new());

    buffers.find_file(&first).unwrap();
    buffers.find_file(&second).unwrap();
    assert_eq!(buffers.names(), vec!["second.txt", "first.txt", "*scratch*", "*Messages*"]);
    assert_eq!(buffers.other_buffer().map(Buffer::name), Some("first.txt"));

    assert!(buffers.switch_to("first.txt"));
    assert_eq!(buffers.names(), vec!["first.txt", "second.txt", "*scratch*", "*Messages*"]);
    assert_eq!(buffers.other_buffer().map(Buffer::name), Some("second.txt"));
}

#[test]
fn file_buffers_are_uniquified_and_reused() {
    let directory = tempdir().unwrap();
    let one = directory.path().join("one");
    let two = directory.path().join("two");
    fs::create_dir_all(&one).unwrap();
    fs::create_dir_all(&two).unwrap();
    let first = one.join("same.txt");
    let second = two.join("same.txt");
    let mut buffers = BufferList::new(Buffer::new());

    buffers.find_file(&first).unwrap();
    buffers.find_file(&second).unwrap();
    assert_eq!(buffers.names(), vec!["same.txt<2>", "same.txt", "*scratch*", "*Messages*"]);

    buffers.find_file(&first).unwrap();
    assert_eq!(buffers.names(), vec!["same.txt", "same.txt<2>", "*scratch*", "*Messages*"]);
}

#[test]
fn missing_file_is_bound_and_scratch_is_always_present() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("new.txt");
    let mut buffers = BufferList::new(Buffer::new());

    buffers.find_file(&path).unwrap().insert_str("created");
    buffers.current_mut().save().unwrap();

    assert_eq!(fs::read_to_string(path).unwrap(), "created");
    assert!(buffers.names().contains(&"*scratch*".to_string()));
}
