use super::parts::copy_without_byte_order_mark;
use super::*;
use std::io::Write;

struct FullDisk {
    room: usize,
}

impl Write for FullDisk {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.room == 0 {
            return Err(std::io::Error::from(std::io::ErrorKind::StorageFull));
        }
        let taken = bytes.len().min(self.room);
        self.room -= taken;
        Ok(taken)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn assert_names_the_temp_folder(message: &str) {
    assert!(message.starts_with("Failed while writing"), "{message}");
    assert!(message.contains("temporary directory"), "{message}");
    assert!(
        message.contains(&std::env::temp_dir().display().to_string()),
        "{message}"
    );
    assert!(message.contains("TMPDIR"), "{message}");
}

fn spool(input: &[u8], room: usize) -> Result<(), IqlebError> {
    copy_without_byte_order_mark(
        &mut std::io::Cursor::new(input.to_vec()),
        &mut FullDisk { room },
    )
}

#[test]
fn a_full_temp_folder_while_spooling_the_text_table_names_the_folder() {
    let message = spool(&[b'a'; 4096], 100).unwrap_err().to_string();
    assert_names_the_temp_folder(&message);
}

#[test]
fn a_full_temp_folder_before_the_first_bytes_are_written_names_the_folder() {
    for room in [0, 2] {
        let message = spool(b"<sst/>", room).unwrap_err().to_string();
        assert_names_the_temp_folder(&message);
    }
}

#[test]
fn a_byte_order_mark_is_dropped_before_anything_is_written() {
    spool(b"\xEF\xBB\xBF", 0).unwrap();
    spool(b"\xEF\xBB\xBFabcde", 5).unwrap();
}
