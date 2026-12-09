use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use image::{ImageFormat, ImageReader};

use crate::fs_core::FileEntry;
use crate::ops::{inspect_archive, ArchiveSummary};
use crate::{FilesConfig, FilesError};

pub const KITTY_CHUNK_SIZE: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewContent {
    Directory(Vec<FileEntry>),
    Text {
        lines: Vec<String>,
        truncated: bool,
        total_bytes: u64,
    },
    Archive(ArchiveSummary),
    Image {
        width: u32,
        height: u32,
        format: String,
        kitty_sequence: Option<String>,
        fallback_lines: Vec<String>,
    },
    Binary {
        size: u64,
        summary: String,
    },
    Empty,
    Error(String),
}

pub fn detect_kitty_graphics_support<F>(get_env: F) -> bool
where
    F: Fn(&str) -> Option<String>,
{
    if let Some(id) = get_env("KITTY_WINDOW_ID") {
        if !id.trim().is_empty() {
            return true;
        }
    }

    if let Some(term) = get_env("TERM") {
        let lower = term.to_ascii_lowercase();
        if lower.contains("kitty") || lower.contains("rio") || lower.contains("ghostty") {
            return true;
        }
    }

    if let Some(term_program) = get_env("TERM_PROGRAM") {
        let lower = term_program.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "rio" | "kitty" | "wezterm" | "ghostty") {
            return true;
        }
    }

    false
}

pub fn encode_kitty_graphics_png(
    png_bytes: &[u8],
    cols: u16,
    rows: u16,
) -> Result<String, FilesError> {
    if png_bytes.is_empty() {
        return Err(FilesError::Validation(
            "cannot encode empty PNG payload for Kitty Graphics Protocol".to_string(),
        ));
    }
    if cols == 0 || rows == 0 {
        return Err(FilesError::Validation(format!(
            "Kitty Graphics dimensions must be non-zero (got {cols}x{rows})"
        )));
    }

    let encoded = BASE64_STANDARD.encode(png_bytes);
    let bytes = encoded.as_bytes();
    let total_chunks = bytes.len().div_ceil(KITTY_CHUNK_SIZE);
    let mut output = String::with_capacity(encoded.len() + total_chunks * 48);

    for (idx, chunk) in bytes.chunks(KITTY_CHUNK_SIZE).enumerate() {
        let more = usize::from(idx + 1 < total_chunks);
        let chunk_str = std::str::from_utf8(chunk).map_err(|err| {
            FilesError::Validation(format!("base64 chunk UTF-8 conversion failed: {err}"))
        })?;
        if idx == 0 {
            output.push_str(&format!(
                "\x1b_Ga=T,f=100,t=d,c={cols},r={rows},q=2,m={more};{chunk_str}\x1b\\"
            ));
        } else {
            output.push_str(&format!("\x1b_Gm={more};{chunk_str}\x1b\\"));
        }
    }

    Ok(output)
}

pub fn clear_kitty_graphics_sequence() -> &'static str {
    "\x1b_Ga=d,d=A,q=2\x1b\\"
}

fn is_archive_path(path: &Path) -> bool {
    let lower = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    lower.ends_with(".tar")
        || lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".zip")
}

fn is_image_path(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp")
}

fn format_name(fmt: ImageFormat) -> String {
    match fmt {
        ImageFormat::Png => "PNG".to_string(),
        ImageFormat::Jpeg => "JPEG".to_string(),
        ImageFormat::Gif => "GIF".to_string(),
        ImageFormat::WebP => "WEBP".to_string(),
        other => format!("{other:?}").to_ascii_uppercase(),
    }
}

fn system_time_to_epoch_secs(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(dur) => i64::try_from(dur.as_secs()).unwrap_or(i64::MAX),
        Err(err) => {
            let secs = err.duration().as_secs();
            i64::try_from(secs).map(|s| -s).unwrap_or(i64::MIN)
        }
    }
}

#[cfg(unix)]
fn permissions_mode(meta: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode()
}

#[cfg(not(unix))]
fn permissions_mode(_meta: &fs::Metadata) -> u32 {
    0
}

fn build_directory_preview(path: &Path, config: &FilesConfig) -> PreviewContent {
    let read_dir = match fs::read_dir(path) {
        Ok(rd) => rd,
        Err(err) => return PreviewContent::Error(format!("cannot read directory: {err}")),
    };

    let mut entries = Vec::new();
    for item in read_dir {
        let Ok(dir_entry) = item else {
            continue;
        };
        let name = dir_entry.file_name().to_string_lossy().into_owned();
        let is_hidden = name.starts_with('.');
        if !config.show_hidden && is_hidden {
            continue;
        }
        let entry_path = dir_entry.path();
        let Ok(sym_meta) = fs::symlink_metadata(&entry_path) else {
            continue;
        };
        let is_symlink = sym_meta.file_type().is_symlink();
        let (is_dir, symlink_target) = if is_symlink {
            let target = fs::read_link(&entry_path).ok();
            let target_is_dir = fs::metadata(&entry_path)
                .map(|m| m.is_dir())
                .unwrap_or(false);
            (target_is_dir, target)
        } else {
            (sym_meta.is_dir(), None)
        };
        let extension = if is_dir {
            None
        } else {
            Path::new(&name)
                .extension()
                .map(|e| e.to_string_lossy().into_owned())
        };
        entries.push(FileEntry {
            name,
            path: entry_path,
            is_dir,
            is_symlink,
            symlink_target,
            size: sym_meta.len(),
            modified_epoch_secs: sym_meta
                .modified()
                .map(system_time_to_epoch_secs)
                .unwrap_or(0),
            is_hidden,
            extension,
            permissions_mode: permissions_mode(&sym_meta),
        });
    }

    entries.sort_by(|a, b| {
        if config.dirs_first {
            let dir_ord = b.is_dir.cmp(&a.is_dir);
            if dir_ord != std::cmp::Ordering::Equal {
                return dir_ord;
            }
        }
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });

    if entries.len() > config.preview_max_lines {
        entries.truncate(config.preview_max_lines);
    }

    PreviewContent::Directory(entries)
}

fn build_image_preview(
    path: &Path,
    size: u64,
    config: &FilesConfig,
    preview_cols: u16,
    preview_rows: u16,
    kitty_enabled: bool,
) -> PreviewContent {
    let reader = match ImageReader::open(path) {
        Ok(r) => match r.with_guessed_format() {
            Ok(r) => r,
            Err(err) => return PreviewContent::Error(format!("image format error: {err}")),
        },
        Err(err) => return PreviewContent::Error(format!("cannot open image: {err}")),
    };

    let fmt = reader
        .format()
        .map(format_name)
        .unwrap_or_else(|| "IMAGE".to_string());
    let decoded = match reader.decode() {
        Ok(img) => img,
        Err(err) => return PreviewContent::Error(format!("image decode failed: {err}")),
    };

    let width = decoded.width();
    let height = decoded.height();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());

    let render_kitty =
        kitty_enabled && config.kitty_graphics && preview_cols > 0 && preview_rows > 0;
    let kitty_sequence = if render_kitty {
        let max_px_w = u32::from(preview_cols).saturating_mul(10).max(1);
        let max_px_h = u32::from(preview_rows).saturating_mul(20).max(1);
        let scaled = decoded.thumbnail(max_px_w, max_px_h);
        let mut png_bytes = Vec::new();
        match scaled.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png) {
            Ok(()) => encode_kitty_graphics_png(&png_bytes, preview_cols, preview_rows).ok(),
            Err(_) => None,
        }
    } else {
        None
    };

    let fallback_lines = vec![
        format!("Image: {file_name}"),
        format!("Format: {fmt}"),
        format!("Dimensions: {width}x{height} px"),
        format!("Size: {size} bytes"),
        if kitty_sequence.is_some() {
            "Preview: Kitty Graphics Protocol active".to_string()
        } else {
            "Preview: Kitty Graphics disabled (text fallback)".to_string()
        },
    ];

    PreviewContent::Image {
        width,
        height,
        format: fmt,
        kitty_sequence,
        fallback_lines,
    }
}

fn sanitize_terminal_line(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some('_' | 'P' | '^' | 'X') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
            continue;
        }

        if ch == '\t' {
            out.push_str("    ");
        } else if !ch.is_control() {
            out.push(ch);
        }
    }

    out
}

fn detect_binary_magic(bytes: &[u8]) -> String {
    if bytes.starts_with(b"\x7fELF") {
        "ELF executable/object".to_string()
    } else if bytes.starts_with(b"%PDF-") {
        "PDF document".to_string()
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "PNG image data".to_string()
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "JPEG image data".to_string()
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "GIF image data".to_string()
    } else if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        "ZIP archive data".to_string()
    } else if bytes.starts_with(&[0x1f, 0x8b]) {
        "GZIP compressed data".to_string()
    } else if bytes.starts_with(b"SQLite format 3\0") {
        "SQLite 3 database".to_string()
    } else if bytes.starts_with(b"\0asm") {
        "WebAssembly binary".to_string()
    } else {
        "Binary data".to_string()
    }
}

fn decode_utf8_prefix(bytes: &[u8], truncated: bool) -> Option<&str> {
    match std::str::from_utf8(bytes) {
        Ok(s) => Some(s),
        Err(err) => {
            if truncated && err.error_len().is_none() {
                std::str::from_utf8(&bytes[..err.valid_up_to()]).ok()
            } else {
                None
            }
        }
    }
}

fn special_file_summary(meta: &fs::Metadata) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        let ft = meta.file_type();
        if ft.is_fifo() {
            return "Special file (FIFO)".to_string();
        }
        if ft.is_socket() {
            return "Special file (socket)".to_string();
        }
        if ft.is_block_device() || ft.is_char_device() {
            return "Special file (device)".to_string();
        }
    }
    #[cfg(not(unix))]
    let _ = meta;

    "Special file (non-regular)".to_string()
}

pub fn build_preview(
    path: &Path,
    config: &FilesConfig,
    preview_cols: u16,
    preview_rows: u16,
    kitty_enabled: bool,
) -> PreviewContent {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(err) => {
            return PreviewContent::Error(format!("cannot inspect {}: {err}", path.display()))
        }
    };

    if meta.is_dir() {
        return build_directory_preview(path, config);
    }

    if !meta.is_file() {
        return PreviewContent::Binary {
            size: meta.len(),
            summary: special_file_summary(&meta),
        };
    }

    if is_archive_path(path) {
        return match inspect_archive(path, config.preview_max_lines) {
            Ok(summary) => PreviewContent::Archive(summary),
            Err(err) => PreviewContent::Error(err.to_string()),
        };
    }

    if is_image_path(path) {
        return build_image_preview(
            path,
            meta.len(),
            config,
            preview_cols,
            preview_rows,
            kitty_enabled,
        );
    }

    let total_bytes = meta.len();
    if total_bytes == 0 {
        return PreviewContent::Empty;
    }

    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(err) => return PreviewContent::Error(format!("cannot open file: {err}")),
    };

    let limit = config.preview_max_bytes;
    let mut buf = Vec::with_capacity(limit.min(usize::try_from(total_bytes).unwrap_or(limit)));
    let mut limited = file.by_ref().take((limit as u64).saturating_add(1));
    if let Err(err) = limited.read_to_end(&mut buf) {
        return PreviewContent::Error(format!("cannot read file: {err}"));
    }

    let bytes_truncated = buf.len() > limit || total_bytes > limit as u64;
    if buf.len() > limit {
        buf.truncate(limit);
    }

    if buf.contains(&0) {
        return PreviewContent::Binary {
            size: total_bytes,
            summary: detect_binary_magic(&buf),
        };
    }

    let Some(text) = decode_utf8_prefix(&buf, bytes_truncated) else {
        return PreviewContent::Binary {
            size: total_bytes,
            summary: detect_binary_magic(&buf),
        };
    };

    let mut lines = Vec::new();
    let mut lines_truncated = false;
    for (idx, line) in text.lines().enumerate() {
        if idx >= config.preview_max_lines {
            lines_truncated = true;
            break;
        }
        lines.push(sanitize_terminal_line(line));
    }

    PreviewContent::Text {
        lines,
        truncated: bytes_truncated || lines_truncated,
        total_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::collections::HashMap;
    use tar::{Builder, Header};

    #[test]
    fn tycho_files_kitty_graphics_and_preview_classification() {
        // 1. Kitty Graphics environment detection
        let env_rio: HashMap<&str, &str> = HashMap::from([("TERM_PROGRAM", "rio")]);
        assert!(detect_kitty_graphics_support(|k| {
            env_rio.get(k).map(|v| (*v).to_string())
        }));

        let env_kitty_id: HashMap<&str, &str> = HashMap::from([("KITTY_WINDOW_ID", "1")]);
        assert!(detect_kitty_graphics_support(|k| {
            env_kitty_id.get(k).map(|v| (*v).to_string())
        }));

        let env_dumb: HashMap<&str, &str> = HashMap::from([("TERM", "dumb")]);
        assert!(!detect_kitty_graphics_support(|k| {
            env_dumb.get(k).map(|v| (*v).to_string())
        }));

        // 2. Chunked Kitty Graphics PNG encoding (> KITTY_CHUNK_SIZE base64 payload)
        let big_payload = vec![0x42u8; KITTY_CHUNK_SIZE * 2];
        let encoded = encode_kitty_graphics_png(&big_payload, 40, 20).expect("encode kitty");
        assert!(encoded.starts_with("\x1b_Ga=T,f=100,t=d,c=40,r=20,q=2,m=1;"));
        assert!(encoded.contains("\x1b\\\x1b_Gm=1;"));
        assert!(encoded.contains("\x1b_Gm=0;"));
        assert!(encoded.ends_with("\x1b\\"));
        assert_eq!(clear_kitty_graphics_sequence(), "\x1b_Ga=d,d=A,q=2\x1b\\");

        assert!(encode_kitty_graphics_png(&[], 10, 10).is_err());
        assert!(encode_kitty_graphics_png(&[1, 2, 3], 0, 10).is_err());
        assert!(encode_kitty_graphics_png(&[1, 2, 3], 10, 0).is_err());

        // 3. Synthetic files in tempdir: PNG, UTF-8 text with ANSI escapes, .tar archive, binary
        let tmp = tempfile::tempdir().expect("tempdir");
        let cfg = FilesConfig::default();

        // Synthetic PNG
        let png_path = tmp.path().join("sample.png");
        let img = ImageBuffer::from_fn(32, 16, |x, y| {
            Rgba([(x * 8) as u8, (y * 16) as u8, 128, 255])
        });
        img.save_with_format(&png_path, ImageFormat::Png)
            .expect("save png");

        let img_enabled = build_preview(&png_path, &cfg, 30, 15, true);
        match img_enabled {
            PreviewContent::Image {
                width,
                height,
                format,
                kitty_sequence,
                fallback_lines,
            } => {
                assert_eq!(width, 32);
                assert_eq!(height, 16);
                assert_eq!(format, "PNG");
                let seq = kitty_sequence.expect("kitty sequence expected when enabled");
                assert!(seq.starts_with("\x1b_Ga=T,f=100,t=d,c=30,r=15,q=2,m="));
                assert!(seq.ends_with("\x1b\\"));
                assert!(!fallback_lines.is_empty());
            }
            other => panic!("expected PreviewContent::Image, got {other:?}"),
        }

        let img_disabled = build_preview(&png_path, &cfg, 30, 15, false);
        match img_disabled {
            PreviewContent::Image {
                width,
                height,
                kitty_sequence,
                fallback_lines,
                ..
            } => {
                assert_eq!(width, 32);
                assert_eq!(height, 16);
                assert!(kitty_sequence.is_none());
                assert!(fallback_lines.iter().any(|l| l.contains("32x16")));
            }
            other => panic!("expected PreviewContent::Image, got {other:?}"),
        }

        // UTF-8 text with ANSI escape & control chars
        let txt_path = tmp.path().join("notes.txt");
        fs::write(
            &txt_path,
            "hello \x1b[31mred\x1b[0m\x07 world\nsecond\tline\x1b_Ga=d\x1b\\ok\n",
        )
        .expect("write text");
        let txt_preview = build_preview(&txt_path, &cfg, 40, 20, true);
        match txt_preview {
            PreviewContent::Text {
                lines,
                truncated,
                total_bytes,
            } => {
                assert!(!truncated);
                assert!(total_bytes > 0);
                assert_eq!(lines[0], "hello red world");
                assert_eq!(lines[1], "second    lineok");
                assert!(lines
                    .iter()
                    .all(|l| !l.contains('\x1b') && !l.contains('\x07')));
            }
            other => panic!("expected PreviewContent::Text, got {other:?}"),
        }

        // Synthetic .tar archive
        let tar_path = tmp.path().join("bundle.tar");
        {
            let tar_file = File::create(&tar_path).expect("create tar");
            let mut builder = Builder::new(tar_file);
            let data = b"archive-member";
            let mut header = Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "dir/hello.txt", &data[..])
                .expect("append tar entry");
            builder.finish().expect("finish tar");
        }
        let tar_preview = build_preview(&tar_path, &cfg, 40, 20, true);
        match tar_preview {
            PreviewContent::Archive(summary) => {
                assert_eq!(summary.format, "tar");
                assert_eq!(summary.total_entries, 1);
                assert_eq!(summary.entries[0].path, "dir/hello.txt");
            }
            other => panic!("expected PreviewContent::Archive, got {other:?}"),
        }

        // Binary file
        let bin_path = tmp.path().join("prog.bin");
        fs::write(&bin_path, b"\x7fELF\x02\x01\x01\x00\x00\x00").expect("write bin");
        let bin_preview = build_preview(&bin_path, &cfg, 40, 20, true);
        match bin_preview {
            PreviewContent::Binary { size, summary } => {
                assert_eq!(size, 10);
                assert!(summary.contains("ELF"));
            }
            other => panic!("expected PreviewContent::Binary, got {other:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn tycho_files_preview_rejects_fifo_special_file_without_blocking() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cfg = FilesConfig::default();

        for name in ["pipe.png", "pipe.tar", "pipe.txt"] {
            let fifo_path = tmp.path().join(name);
            let status = std::process::Command::new("/usr/bin/mkfifo")
                .arg(&fifo_path)
                .status()
                .expect("invoke /usr/bin/mkfifo");
            assert!(status.success(), "mkfifo failed for {name}");

            let preview = build_preview(&fifo_path, &cfg, 40, 20, true);
            match preview {
                PreviewContent::Binary { summary, .. } => {
                    assert!(
                        summary.contains("Special file"),
                        "expected Special file summary for {name}, got {summary:?}"
                    );
                }
                other => panic!("expected PreviewContent::Binary for {name}, got {other:?}"),
            }
        }
    }
}
