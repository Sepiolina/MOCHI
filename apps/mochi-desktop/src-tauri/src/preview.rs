//! Looking at one file inside an open archive without extracting it (owner
//! request 2026-12-23): a double click, Enter, or Preview in the list's menu.
//!
//! # What is shown
//!
//! Text (UTF-8, or UTF-16 with a byte order mark) and PNG, JPEG, GIF, BMP and
//! WebP images. The type is decided from the file's content, never from its
//! name. Anything else is answered as "no preview", and nothing is ever run
//! or handed to another program. A text file named as Markdown also comes back
//! rendered, as a tree of text and never as HTML ([`crate::markdown`]).
//!
//! # How it is read
//!
//! Into memory only: no temporary file is made, so an encrypted archive's
//! content is not written to disk by looking at it. A MOCHI file comes through
//! `mochi_core::read`, which checks every chunk and the whole file against
//! their hashes; a foreign one through the isolated helper process
//! ([`Foreign::read_entry`]). Bytes that failed their check are never shown.
//!
//! # Limits
//!
//! A file above [`MAX_BYTES`] is not read, whether that is the size the archive
//! declares or what a lying foreign archive really delivers. At most
//! [`MAX_TEXT`] bytes of text cross to the webview. An image is checked for its
//! dimensions here ([`MAX_PIXELS`]), before the webview decodes it, so a small
//! file cannot ask for gigabytes of pixels. SVG is text here, never an image.

use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, MutexGuard};

use base64::Engine;
use mochi_core::catalog::namespace::EntryKind;
use mochi_core::catalog::path::ArchivePath;
use mochi_core::job::{CancellationToken, JobContext, NullProgress};
use mochi_core::{ErrorCode, MochiError, Result};
use serde::Serialize;
use tauri::{State, WebviewWindow};
use ts_rs::TS;

use crate::browse::{parse_key, Archives};
use crate::foreign::Foreign;
use crate::ipc::{ArchiveHandle, IpcError, PathKey};
use crate::markdown::{is_markdown_name, render, Markdown};

/// Largest file a preview reads (32 MiB).
pub const MAX_BYTES: u64 = 32 * 1024 * 1024;

/// Most bytes of text sent to the window (256 KiB, as UTF-8).
pub const MAX_TEXT: usize = 256 * 1024;

/// Most pixels an image may have (50 million: 200 MB decoded).
pub const MAX_PIXELS: u64 = 50_000_000;

/// How much of a file decides whether it is text.
const SNIFF: usize = 8 * 1024;

/// What a preview shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub enum PreviewView {
    Text {
        text: String,
        /// Only the beginning is in `text`.
        truncated: bool,
        /// Some bytes are not valid in the text's encoding and show as U+FFFD.
        lossy: bool,
        /// The text rendered, for a file whose name says it is Markdown.
        markdown: Option<Markdown>,
    },
    Image {
        /// One of five fixed types, from the content.
        mime: String,
        width: u32,
        height: u32,
        /// The file's bytes, base64.
        data: String,
    },
    /// A kind of file MOCHI has no preview for.
    Unsupported,
    /// The file, or the image's dimensions, are above the preview's limits.
    TooLarge,
}

fn invalid(what: &str) -> MochiError {
    MochiError::new(ErrorCode::InvalidArgument, what)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

// ---------------------------------------------------------------------------
// Content
// ---------------------------------------------------------------------------

/// `data` as something to show, by its content alone.
pub fn view_of(data: &[u8]) -> PreviewView {
    if let Some((mime, width, height)) = image_header(data) {
        let pixels = u64::from(width) * u64::from(height);
        if pixels == 0 {
            return PreviewView::Unsupported;
        }
        if pixels > MAX_PIXELS {
            return PreviewView::TooLarge;
        }
        return PreviewView::Image {
            mime: mime.to_owned(),
            width,
            height,
            data: base64::engine::general_purpose::STANDARD.encode(data),
        };
    }
    text_of(data).unwrap_or(PreviewView::Unsupported)
}

fn text_of(data: &[u8]) -> Option<PreviewView> {
    if let Some(rest) = data.strip_prefix(&[0xFF, 0xFE]) {
        return Some(utf16(rest, u16::from_le_bytes));
    }
    if let Some(rest) = data.strip_prefix(&[0xFE, 0xFF]) {
        return Some(utf16(rest, u16::from_be_bytes));
    }
    let data = data.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(data);
    let head = &data[..data.len().min(SNIFF)];
    // Control characters no text file has; ESC and form feed do occur in logs.
    let odd = head
        .iter()
        .filter(|b| matches!(b, 0x01..=0x08 | 0x0E..=0x1A | 0x1C..=0x1F | 0x7F))
        .count();
    if head.contains(&0) || odd * 50 > head.len() {
        return None;
    }
    let shown = &data[..data.len().min(MAX_TEXT)];
    let truncated = shown.len() < data.len();
    let (text, lossy) = match std::str::from_utf8(shown) {
        Ok(s) => (s.to_owned(), false),
        // The cut fell inside a character: leave that character out.
        Err(e) if truncated && e.error_len().is_none() => (
            String::from_utf8_lossy(&shown[..e.valid_up_to()]).into_owned(),
            false,
        ),
        Err(_) => {
            let s = String::from_utf8_lossy(shown).into_owned();
            // Mostly unreadable is another encoding or not text at all.
            let bad = s.chars().filter(|c| *c == '\u{FFFD}').count();
            if bad * 10 > s.chars().count() {
                return None;
            }
            (s, true)
        }
    };
    Some(PreviewView::Text {
        text,
        truncated,
        lossy,
        markdown: None,
    })
}

fn utf16(data: &[u8], unit: fn([u8; 2]) -> u16) -> PreviewView {
    let mut text = String::new();
    let mut lossy = !data.len().is_multiple_of(2);
    let mut truncated = false;
    let units = data.chunks_exact(2).map(|c| unit([c[0], c[1]]));
    for c in char::decode_utf16(units) {
        if text.len() + 4 > MAX_TEXT {
            truncated = true;
            break;
        }
        text.push(c.unwrap_or_else(|_| {
            lossy = true;
            char::REPLACEMENT_CHARACTER
        }));
    }
    PreviewView::Text {
        text,
        truncated,
        lossy,
        markdown: None,
    }
}

/// [`view_of`] for the file at `path`: its name adds the rendered view to
/// Markdown text, and decides nothing else.
fn view_of_file(path: &ArchivePath, data: &[u8]) -> PreviewView {
    let mut view = view_of(data);
    if let PreviewView::Text { text, markdown, .. } = &mut view {
        if path.components().last().is_some_and(is_markdown_name) {
            *markdown = Some(render(text));
        }
    }
    view
}

fn be16(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(2)?)?;
    Some(u32::from(u16::from_be_bytes(b.try_into().ok()?)))
}

fn le16(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(2)?)?;
    Some(u32::from(u16::from_le_bytes(b.try_into().ok()?)))
}

fn le24(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(3)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], 0]))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(b.try_into().ok()?))
}

fn le32(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(b.try_into().ok()?))
}

/// The type and dimensions an image's own header gives; `None` for anything
/// that is not one of the five types, or whose header cannot be read.
fn image_header(d: &[u8]) -> Option<(&'static str, u32, u32)> {
    if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        return (d.get(12..16)? == b"IHDR")
            .then_some(())
            .and_then(|()| Some(("image/png", be32(d, 16)?, be32(d, 20)?)));
    }
    if d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a") {
        return Some(("image/gif", le16(d, 6)?, le16(d, 8)?));
    }
    if d.starts_with(&[0xFF, 0xD8, 0xFF]) {
        let (w, h) = jpeg_size(d)?;
        return Some(("image/jpeg", w, h));
    }
    if d.starts_with(b"RIFF") && d.get(8..12)? == b"WEBP" {
        let (w, h) = match d.get(12..16)? {
            b"VP8X" => (le24(d, 24)? + 1, le24(d, 27)? + 1),
            b"VP8L" => {
                let bits = le32(d, 21)?;
                ((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1)
            }
            b"VP8 " => (le16(d, 26)? & 0x3FFF, le16(d, 28)? & 0x3FFF),
            _ => return None,
        };
        return Some(("image/webp", w, h));
    }
    // "BM" alone is two letters of text: the header size must fit as well.
    if d.starts_with(b"BM") && matches!(le32(d, 14)?, 40 | 52 | 56 | 108 | 124) {
        let w = le32(d, 18)?.cast_signed().unsigned_abs();
        let h = le32(d, 22)?.cast_signed().unsigned_abs();
        return Some(("image/bmp", w, h));
    }
    None
}

/// The dimensions in a JPEG's frame header. Walks the segments before the
/// image data; every step moves forward, so it ends.
fn jpeg_size(d: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2usize;
    loop {
        if *d.get(at)? != 0xFF {
            return None;
        }
        let marker = *d.get(at + 1)?;
        match marker {
            // A fill byte.
            0xFF => at += 1,
            // Standalone markers.
            0x01 | 0xD0..=0xD8 => at += 2,
            // Start of frame: every coding but DHT, JPG and DAC.
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                return Some((be16(d, at + 7)?, be16(d, at + 5)?));
            }
            // Image data or the end before any frame header.
            0xD9 | 0xDA => return None,
            _ => {
                let len = usize::try_from(be16(d, at + 2)?).ok()?;
                if len < 2 {
                    return None;
                }
                at = at.checked_add(2)?.checked_add(len)?;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// Bytes kept in memory, never more than `max`.
struct Bounded {
    max: u64,
    data: Vec<u8>,
    over: bool,
}

impl Bounded {
    fn new(max: u64) -> Self {
        Bounded {
            max,
            data: Vec::new(),
            over: false,
        }
    }
}

impl Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if (self.data.len() + bytes.len()) as u64 > self.max {
            self.over = true;
            return Err(io::Error::other("larger than a preview reads"));
        }
        self.data.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Preview the file `key` of snapshot `seq` of an open MOCHI archive, if it is
/// at most `max_bytes` long.
///
/// Errors: `INVALID_ARGUMENT` (a bad key, no such entry, a folder), the
/// integrity codes of `mochi_core::read` for a damaged file, `CANCELLED`.
pub fn preview_mochi(
    archives: &Archives,
    handle: ArchiveHandle,
    seq: u32,
    key: &PathKey,
    max_bytes: u64,
    cancel: &CancellationToken,
) -> Result<PreviewView> {
    let path = parse_key(key)?;
    let (src, head, opts) = archives.open_for_read(handle, u64::from(seq))?;
    let entry = head
        .catalog
        .replay(None)?
        .get(&path)
        .copied()
        .ok_or_else(|| invalid("no such entry in this snapshot"))?;
    if entry.kind != EntryKind::File {
        return Err(invalid("only a file can be previewed"));
    }
    let (version, _) = head.catalog.file_version(&entry.version)?.ok_or_else(|| {
        MochiError::new(
            ErrorCode::CatalogInvalid,
            "the snapshot names a missing file version",
        )
    })?;
    if version.logical_len > max_bytes {
        return Ok(PreviewView::TooLarge);
    }
    let ctx = JobContext {
        progress: &NullProgress,
        cancel,
    };
    let mut out = Bounded::new(max_bytes);
    mochi_core::read::read_version(&src, &head.catalog, &entry.version, &mut out, &opts, &ctx)?;
    Ok(view_of_file(&path, &out.data))
}

/// [`preview_mochi`] for an open foreign archive (ZIP, 7z, RAR, tar).
pub fn preview_foreign(
    foreign: &Foreign,
    handle: ArchiveHandle,
    key: &PathKey,
    max_bytes: u64,
    cancel: &CancellationToken,
) -> Result<PreviewView> {
    let path = parse_key(key)?;
    if foreign.file_size(handle, &path)?.unwrap_or(0) > max_bytes {
        return Ok(PreviewView::TooLarge);
    }
    let mut out = Bounded::new(max_bytes);
    let read = foreign.read_entry(handle, &path, cancel, &mut |b| out.write_all(b));
    if out.over {
        return Ok(PreviewView::TooLarge);
    }
    read?;
    Ok(view_of_file(&path, &out.data))
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// The preview each window is reading now. A window has one preview at a time:
/// asking for another, closing the preview, or closing the window stops it.
#[derive(Default)]
pub struct Previews {
    running: Mutex<HashMap<String, CancellationToken>>,
}

impl Previews {
    fn begin(&self, window: &str) -> CancellationToken {
        let token = CancellationToken::new();
        if let Some(old) = lock(&self.running).insert(window.to_owned(), token.clone()) {
            old.cancel();
        }
        token
    }

    /// Stop what `window` is reading, if anything.
    pub fn cancel(&self, window: &str) {
        if let Some(token) = lock(&self.running).remove(window) {
            token.cancel();
        }
    }
}

async fn blocking(
    work: impl FnOnce() -> Result<PreviewView> + Send + 'static,
) -> std::result::Result<PreviewView, IpcError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| IpcError {
            code: ErrorCode::Cancelled.as_str().to_owned(),
            message: "the operation stopped before it finished".to_owned(),
        })?
        .map_err(IpcError::from)
}

/// Read one file of an open MOCHI archive for the preview window.
#[tauri::command]
pub async fn preview_entry(
    window: WebviewWindow,
    handle: ArchiveHandle,
    seq: u32,
    key: PathKey,
    archives: State<'_, Arc<Archives>>,
    previews: State<'_, Previews>,
) -> std::result::Result<PreviewView, IpcError> {
    let archives = Arc::clone(&archives);
    let cancel = previews.begin(window.label());
    blocking(move || preview_mochi(&archives, handle, seq, &key, MAX_BYTES, &cancel)).await
}

/// [`preview_entry`] for an open foreign archive (ZIP, 7z, RAR, tar).
#[tauri::command]
pub async fn preview_foreign_entry(
    window: WebviewWindow,
    handle: ArchiveHandle,
    key: PathKey,
    foreign: State<'_, Arc<Foreign>>,
    previews: State<'_, Previews>,
) -> std::result::Result<PreviewView, IpcError> {
    let foreign = Arc::clone(&foreign);
    let cancel = previews.begin(window.label());
    blocking(move || preview_foreign(&foreign, handle, &key, MAX_BYTES, &cancel)).await
}

/// The preview was closed: stop reading for it.
#[tauri::command]
pub fn cancel_preview(window: WebviewWindow, previews: State<'_, Previews>) {
    previews.cancel(window.label());
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use std::path::{Path, PathBuf};

    use mochi_core::manifest::Attributes;
    use mochi_core::publish::{ArchiveWriter, ReadOptions, Transaction, WriterOptions};
    use mochi_core::storage::os::OsStorage;
    use mochi_testkit::archive::{encrypted_options, path as apath, test_options, Job};
    use mochi_testkit::SeqIds;

    use super::*;
    use crate::ipc::{OpenOutcome, Secret};

    /// The limit these tests read with.
    const SMALL: u64 = 1000;

    fn key(s: &str) -> PathKey {
        s.bytes().map(|b| format!("{b:02x}")).collect()
    }

    fn text(s: &str) -> PreviewView {
        PreviewView::Text {
            text: s.to_owned(),
            truncated: false,
            lossy: false,
            markdown: None,
        }
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut d = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        d.extend(w.to_be_bytes());
        d.extend(h.to_be_bytes());
        d
    }

    fn dims(d: &[u8]) -> Option<(String, u32, u32)> {
        match view_of(d) {
            PreviewView::Image {
                mime,
                width,
                height,
                ..
            } => Some((mime, width, height)),
            _ => None,
        }
    }

    #[test]
    fn text_is_told_from_content_in_utf8_and_utf16() {
        assert_eq!(view_of(b""), text(""));
        assert_eq!(view_of("สวัสดี 你好\r\n".as_bytes()), text("สวัสดี 你好\r\n"));
        assert_eq!(view_of(b"\xEF\xBB\xBFhi"), text("hi"));
        assert_eq!(view_of(b"\xFF\xFEh\0i\0"), text("hi"));
        assert_eq!(view_of(b"\xFE\xFF\0h\0i"), text("hi"));
        // Markup is text like any other, never an image.
        let svg = "<svg onload=alert(1)><script>alert(1)</script></svg>";
        assert_eq!(view_of(svg.as_bytes()), text(svg));
        assert_eq!(view_of(b"MZ\x90\0\x03\0\0\0"), PreviewView::Unsupported);
        assert_eq!(view_of(b"%PDF-1.7\n\0\x01"), PreviewView::Unsupported);
        assert_eq!(view_of(&[0xE0; 100]), PreviewView::Unsupported);
    }

    #[test]
    fn a_stray_byte_is_marked_and_long_text_is_cut_at_a_character() {
        let mut d = b"mostly readable text here".to_vec();
        d.push(0xE9);
        assert!(matches!(
            view_of(&d),
            PreviewView::Text {
                lossy: true,
                truncated: false,
                ..
            }
        ));
        // Three-byte characters: the cut falls inside one.
        let long = "ก".repeat(MAX_TEXT / 3 + 10);
        match view_of(long.as_bytes()) {
            PreviewView::Text {
                text,
                truncated,
                lossy,
                ..
            } => {
                assert!(truncated && !lossy);
                assert!(text.len() <= MAX_TEXT && long.starts_with(&text));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn images_are_told_from_their_headers() {
        let p = |m: &str, w, h| Some((m.to_owned(), w, h));
        assert_eq!(dims(&png(640, 480)), p("image/png", 640, 480));
        assert_eq!(dims(b"GIF89a\x02\0\x03\0"), p("image/gif", 2, 3));
        // SOI, an APP0 segment, a fill byte, then SOF2.
        let jpeg = b"\xFF\xD8\xFF\xE0\0\x04ab\xFF\xFF\xC2\0\x0b\x08\0\x10\0\x20";
        assert_eq!(dims(jpeg), p("image/jpeg", 32, 16));
        let vp8x = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0\x09\0\0\x13\0\0";
        assert_eq!(dims(vp8x), p("image/webp", 10, 20));
        let mut bmp = b"BM".to_vec();
        bmp.extend([0; 12]);
        bmp.extend(40u32.to_le_bytes());
        bmp.extend(7i32.to_le_bytes());
        bmp.extend((-9i32).to_le_bytes());
        assert_eq!(dims(&bmp), p("image/bmp", 7, 9));
        assert_eq!(
            view_of(b"BMW is a car maker, not a bitmap"),
            text("BMW is a car maker, not a bitmap")
        );
    }

    #[test]
    fn hostile_image_headers_are_refused_without_panicking() {
        assert_eq!(view_of(&png(60_000, 60_000)), PreviewView::TooLarge);
        assert_eq!(view_of(&png(u32::MAX, u32::MAX)), PreviewView::TooLarge);
        assert_eq!(view_of(&png(0, 5)), PreviewView::Unsupported);
        // Every truncation of every header.
        let jpeg = b"\xFF\xD8\xFF\xE0\0\x04ab\xFF\xFF\xC2\0\x0b\x08\0\x10\0\x20".to_vec();
        let webp = b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f\0\0\0\0".to_vec();
        for whole in [png(1, 1), jpeg, webp, b"GIF87a\x01\0\x01\0".to_vec()] {
            for n in 0..whole.len() {
                let _ = view_of(&whole[..n]);
            }
        }
        // A segment of length 0 cannot loop, and one past the end stops.
        assert_eq!(dims(b"\xFF\xD8\xFF\xE0\0\0\0\0\0\0"), None);
        assert_eq!(dims(b"\xFF\xD8\xFF\xE0\xFF\xFF\0\0"), None);
    }

    fn build(dir: &Path, options: WriterOptions) -> PathBuf {
        let path = dir.join("a.mochi");
        let mut w = ArchiveWriter::create(
            OsStorage::create_new(&path).unwrap(),
            Box::new(SeqIds::new(4)),
            options,
        )
        .unwrap();
        let job = Job::new();
        let a = Attributes::default();
        let mut tx = Transaction::new();
        tx.put_dir(apath("docs"), a);
        tx.put_file(apath("docs/a.txt"), b"first version".to_vec(), a);
        tx.put_file(apath("pic.txt"), png(3, 2), a);
        tx.put_file(apath("docs/README.md"), b"# Hi".to_vec(), a);
        tx.put_file(apath("docs/pic.md"), png(3, 2), a);
        tx.put_file(apath("big.bin"), vec![b'x'; SMALL as usize + 1], a);
        w.commit(tx, &job.ctx()).unwrap();
        let mut tx = Transaction::new();
        tx.put_file(apath("docs/a.txt"), b"second version".to_vec(), a);
        w.commit(tx, &job.ctx()).unwrap();
        w.close().unwrap();
        path
    }

    #[test]
    fn a_mochi_file_is_previewed_as_it_was_in_the_version_on_screen() {
        let tmp = tempfile::tempdir().unwrap();
        let archives = Archives::default();
        let path = build(tmp.path(), test_options());
        let h = archives.open(&path, ReadOptions::default()).unwrap().handle;
        let cancel = CancellationToken::new();
        let look = |seq, k: &str| preview_mochi(&archives, h, seq, &key(k), SMALL, &cancel);
        assert_eq!(look(1, "docs/a.txt").unwrap(), text("second version"));
        assert_eq!(look(0, "docs/a.txt").unwrap(), text("first version"));
        // By content, whatever the name says.
        assert!(matches!(
            look(1, "pic.txt").unwrap(),
            PreviewView::Image {
                width: 3,
                height: 2,
                ..
            }
        ));
        assert!(matches!(
            look(1, "docs/pic.md").unwrap(),
            PreviewView::Image { .. }
        ));
        // Markdown comes back both ways; other text only as text (`text` above).
        assert_eq!(
            look(1, "docs/README.md").unwrap(),
            PreviewView::Text {
                text: "# Hi".to_owned(),
                truncated: false,
                lossy: false,
                markdown: Some(render("# Hi")),
            }
        );
        assert_eq!(look(1, "big.bin").unwrap(), PreviewView::TooLarge);
        for bad in ["docs", "missing"] {
            assert_eq!(look(1, bad).unwrap_err().code, ErrorCode::InvalidArgument);
        }
        // Looking left nothing beside the archive.
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
        cancel.cancel();
        assert_eq!(
            look(1, "docs/a.txt").unwrap_err().code,
            ErrorCode::Cancelled
        );
    }

    #[test]
    fn a_damaged_file_is_an_error_never_a_preview() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.mochi");
        let mut w = ArchiveWriter::create(
            OsStorage::create_new(&path).unwrap(),
            Box::new(SeqIds::new(4)),
            test_options(),
        )
        .unwrap();
        let job = Job::new();
        let mut tx = Transaction::new();
        let needle = b"Zq7#kP2!vX9@mL4$";
        tx.put_file(apath("a.txt"), needle.to_vec(), Attributes::default());
        w.commit(tx, &job.ctx()).unwrap();
        w.close().unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        let at = bytes
            .windows(needle.len())
            .position(|s| s == needle)
            .expect("short content is stored as literals");
        bytes[at] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        let archives = Archives::default();
        let h = archives.open(&path, ReadOptions::default()).unwrap().handle;
        let e = preview_mochi(
            &archives,
            h,
            0,
            &key("a.txt"),
            SMALL,
            &CancellationToken::new(),
        )
        .unwrap_err();
        assert!(
            matches!(
                e.code,
                ErrorCode::StoredIntegrityFailed | ErrorCode::ContentIntegrityFailed
            ),
            "{e:?}"
        );
    }

    #[test]
    fn an_unlocked_encrypted_archive_previews_from_memory() {
        let tmp = tempfile::tempdir().unwrap();
        let path = build(tmp.path(), encrypted_options(&["correct horse"]));
        let archives = Archives::default();
        let OpenOutcome::NeedsPassphrase { pending, .. } = archives.open_or_pend(&path).unwrap()
        else {
            panic!("expected a passphrase prompt");
        };
        let pass = Secret::new("correct horse");
        let h = archives.unlock(pending, &pass).unwrap().handle;
        let v = preview_mochi(
            &archives,
            h,
            1,
            &key("docs/a.txt"),
            SMALL,
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(v, text("second version"));
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_new_preview_or_closing_stops_the_window_s_old_one_only() {
        let p = Previews::default();
        let (a, other) = (p.begin("main"), p.begin("win-2"));
        let b = p.begin("main");
        assert!(a.is_cancelled() && !b.is_cancelled());
        p.cancel("main");
        assert!(b.is_cancelled() && !other.is_cancelled());
    }
}
