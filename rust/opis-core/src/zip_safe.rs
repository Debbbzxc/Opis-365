use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use zip::ZipArchive;

pub(crate) const MAX_ZIP_TEXT_BYTES: u64 = 32 * 1024 * 1024;
pub(crate) const MAX_ZIP_MEDIA_BYTES: u64 = 20 * 1024 * 1024;

/// Reads a ZIP entry as UTF-8 text while enforcing a streaming decompression byte cap.
pub(crate) fn read_zip_string_limited(
    archive: &mut ZipArchive<BufReader<File>>,
    name: &str,
    max_bytes: u64,
) -> Option<String> {
    let entry = archive.by_name(name).ok()?;
    if entry.size() > max_bytes {
        return None;
    }
    let mut s = String::new();
    entry.take(max_bytes + 1).read_to_string(&mut s).ok()?;
    if s.len() as u64 > max_bytes {
        return None;
    }
    Some(s)
}

/// Streams a ZIP entry to `dest` up to `max_bytes`, deleting any partial file if exceeded or on I/O error.
pub(crate) fn write_zip_entry_limited(
    archive: &mut ZipArchive<BufReader<File>>,
    zip_path: &str,
    dest: &Path,
    max_bytes: u64,
) -> bool {
    let entry = match archive.by_name(zip_path) {
        Ok(e) => e,
        Err(_) => return false,
    };
    if entry.size() > max_bytes {
        return false;
    }
    let mut out = match File::create(dest) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut limited = entry.take(max_bytes + 1);
    let copied = std::io::copy(&mut limited, &mut out);
    drop(out);
    match copied {
        Ok(n) if n <= max_bytes => true,
        _ => {
            let _ = std::fs::remove_file(dest);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    fn make_temp_zip(entry_name: &str, payload: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "opis_zip_test_{}_{}",
            std::process::id(),
            entry_name.replace('/', "_")
        ));
        let _ = std::fs::create_dir_all(&dir);
        let zip_path = dir.join("test.zip");
        let file = File::create(&zip_path).unwrap();
        let mut writer = ZipWriter::new(file);
        writer
            .start_file(
                entry_name,
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
            )
            .unwrap();
        writer.write_all(payload).unwrap();
        writer.finish().unwrap();
        zip_path
    }

    #[test]
    fn read_zip_string_limited_rejects_oversized_entry() {
        let zip_path = make_temp_zip("big.xml", &vec![b'a'; 128]);
        let f = File::open(&zip_path).unwrap();
        let mut archive = ZipArchive::new(BufReader::new(f)).unwrap();

        assert!(read_zip_string_limited(&mut archive, "big.xml", 64).is_none());
        assert_eq!(
            read_zip_string_limited(&mut archive, "big.xml", 128).as_deref(),
            Some("a".repeat(128).as_str())
        );

        let _ = std::fs::remove_dir_all(zip_path.parent().unwrap());
    }

    #[test]
    fn write_zip_entry_limited_deletes_partial_file_when_exceeded() {
        let zip_path = make_temp_zip("media.bin", &vec![0x42; 256]);
        let dir = zip_path.parent().unwrap();
        let dest = dir.join("out.bin");

        let f = File::open(&zip_path).unwrap();
        let mut archive = ZipArchive::new(BufReader::new(f)).unwrap();

        assert!(!write_zip_entry_limited(&mut archive, "media.bin", &dest, 100));
        assert!(!dest.exists(), "partial file must be removed when limit is exceeded");

        assert!(write_zip_entry_limited(&mut archive, "media.bin", &dest, 256));
        assert!(dest.exists());

        let _ = std::fs::remove_dir_all(dir);
    }
}
