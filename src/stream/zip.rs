//! "Download all" as one ZIP, built while streaming (system-design §5.3).
//!
//! Files are fetched from the CDN **one after another** and their bytes go
//! straight into the response: nothing is buffered, nothing touches the disk.
//! Photos and videos are already compressed, so nothing is compressed again:
//! no CPU cost, the ZIP is just the files plus small headers.
//!
//! Written front to back, the ZIP looks like this:
//!
//! ```text
//! [local header 01.jpg][bytes of 01.jpg, framed][data descriptor: crc, sizes]
//! [local header 02.jpg][bytes of 02.jpg, framed][data descriptor: crc, sizes]
//! …
//! [central directory: one record per file, with its offset][end record]
//! ```
//!
//! The CRC and size of a file are only known after its last byte, so they go
//! in a "data descriptor" *after* the data (flag bit 3) — that is what makes
//! streaming possible. The central directory at the end repeats everything.
//!
//! **Why "deflate" when nothing is compressed?** Readers that go through a
//! ZIP front to back (Java's `ZipInputStream`, common in Android apps) cannot
//! find the end of a *stored* entry whose size is only given afterwards —
//! they refuse it ("only DEFLATED entries can have EXT descriptor", found in
//! M7). So entries use method 8 (deflate) made only
//! of deflate's own *uncompressed* blocks: each ≤ 65 535-byte piece of the
//! file is copied as is, behind a 5-byte frame, and a final empty block marks
//! the end. Cost: 5 bytes per 64 KB, no CPU.
//!
//! Format: PKWARE APPNOTE 6.3 (4.3, 4.4) and RFC 1951 §3.2.4 (stored blocks).
//! Sizes stay below 4 GiB, so no ZIP64 is needed (`MAX_ZIP_MB` is capped).

use std::sync::Arc;

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use bytes::Bytes;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;

use super::direct::{cdn_request, status_error, upstream_error};
use super::{Streamer, abort, add_download_headers};
use crate::error::{AppError, ErrorCode};
use crate::filename;
use crate::token::{ZipEntry, unix_now};

/// The ZIP format without ZIP64 counts offsets in 32 bits.
const ZIP32_MAX_BYTES: u64 = u32::MAX as u64 - 64 * 1024 * 1024;

const LOCAL_HEADER_SIG: u32 = 0x0403_4b50;
const DATA_DESCRIPTOR_SIG: u32 = 0x0807_4b50;
const CENTRAL_HEADER_SIG: u32 = 0x0201_4b50;
const END_OF_CENTRAL_SIG: u32 = 0x0605_4b50;
/// Version 2.0 of the format: deflate + data descriptors.
const VERSION_NEEDED: u16 = 20;
/// "Made by" Unix (3), version 2.0: lets us set Unix file permissions.
const VERSION_MADE_BY: u16 = (3 << 8) | 20;
/// Bit 3: sizes/CRC come after the data. Bit 11: names are UTF-8.
const FLAGS: u16 = (1 << 3) | (1 << 11);
const METHOD_DEFLATE: u16 = 8;
/// Largest uncompressed deflate block (its length field is 16 bits).
const MAX_BLOCK: usize = 65_535;
/// Final, empty, uncompressed deflate block: BFINAL=1, LEN=0, NLEN=!0.
const FINAL_BLOCK: [u8; 5] = [0x01, 0x00, 0x00, 0xFF, 0xFF];
/// Regular file, `rw-r--r--`.
const UNIX_FILE_MODE: u32 = 0o100_644 << 16;

/// Writes the ZIP bookkeeping (headers, framing, central directory) as
/// entries go by. File bytes go through unchanged, only framed.
pub(crate) struct ZipLayout {
    /// Bytes written so far = where the next entry starts.
    offset: u64,
    central: Vec<u8>,
    entries: u16,
    time: u16,
    date: u16,
    current: Option<OpenEntry>,
}

struct OpenEntry {
    name: String,
    start: u64,
    crc: crc32fast::Hasher,
    /// Bytes of the file itself.
    size: u64,
    /// Bytes written for it (file + deflate framing).
    compressed: u64,
}

impl ZipLayout {
    pub(crate) fn new(unix_time: u64) -> Self {
        let (time, date) = dos_date_time(unix_time);
        Self {
            offset: 0,
            central: Vec::new(),
            entries: 0,
            time,
            date,
            current: None,
        }
    }

    /// Bytes to send before the file's data.
    pub(crate) fn start_entry(&mut self, name: &str) -> Vec<u8> {
        assert!(self.current.is_none(), "previous entry not finished");
        let mut header = Vec::with_capacity(30 + name.len());
        put_u32(&mut header, LOCAL_HEADER_SIG);
        put_u16(&mut header, VERSION_NEEDED);
        put_u16(&mut header, FLAGS);
        put_u16(&mut header, METHOD_DEFLATE);
        put_u16(&mut header, self.time);
        put_u16(&mut header, self.date);
        put_u32(&mut header, 0); // crc: in the data descriptor
        put_u32(&mut header, 0); // compressed size: idem
        put_u32(&mut header, 0); // size: idem
        put_u16(&mut header, name.len() as u16);
        put_u16(&mut header, 0); // no extra field
        header.extend_from_slice(name.as_bytes());

        self.current = Some(OpenEntry {
            name: name.to_string(),
            start: self.offset,
            crc: crc32fast::Hasher::new(),
            size: 0,
            compressed: 0,
        });
        self.offset += header.len() as u64;
        header
    }

    /// A piece of the current file → the bytes to send for it: the same
    /// bytes, cut into deflate "uncompressed blocks" (5-byte frame each).
    pub(crate) fn data(&mut self, chunk: &[u8]) -> Vec<u8> {
        let entry = self.current.as_mut().expect("an entry is open");
        entry.crc.update(chunk); // the CRC is of the file itself, not the framing
        entry.size += chunk.len() as u64;

        let blocks = chunk.len().div_ceil(MAX_BLOCK);
        let mut out = Vec::with_capacity(chunk.len() + 5 * blocks);
        for piece in chunk.chunks(MAX_BLOCK) {
            let len = piece.len() as u16;
            out.push(0x00); // BFINAL = 0, BTYPE = 00 (uncompressed)
            put_u16(&mut out, len);
            put_u16(&mut out, !len); // the same length, bits flipped (a check)
            out.extend_from_slice(piece);
        }
        entry.compressed += out.len() as u64;
        self.offset += out.len() as u64;
        out
    }

    /// Bytes to send after the file's data: the final deflate block, then
    /// the data descriptor.
    pub(crate) fn finish_entry(&mut self) -> Vec<u8> {
        let entry = self.current.take().expect("an entry is open");
        let crc = entry.crc.finalize();
        // Both < 4 GiB, guaranteed by the size limit.
        let size = entry.size as u32;
        let compressed = (entry.compressed + FINAL_BLOCK.len() as u64) as u32;

        let mut tail = Vec::with_capacity(5 + 16);
        tail.extend_from_slice(&FINAL_BLOCK);
        put_u32(&mut tail, DATA_DESCRIPTOR_SIG);
        put_u32(&mut tail, crc);
        put_u32(&mut tail, compressed);
        put_u32(&mut tail, size);
        self.offset += tail.len() as u64;

        // The central directory repeats it all, plus where the entry starts.
        let c = &mut self.central;
        put_u32(c, CENTRAL_HEADER_SIG);
        put_u16(c, VERSION_MADE_BY);
        put_u16(c, VERSION_NEEDED);
        put_u16(c, FLAGS);
        put_u16(c, METHOD_DEFLATE);
        put_u16(c, self.time);
        put_u16(c, self.date);
        put_u32(c, crc);
        put_u32(c, compressed);
        put_u32(c, size);
        put_u16(c, entry.name.len() as u16);
        put_u16(c, 0); // extra field length
        put_u16(c, 0); // comment length
        put_u16(c, 0); // disk number
        put_u16(c, 0); // internal attributes
        put_u32(c, UNIX_FILE_MODE);
        put_u32(c, entry.start as u32);
        c.extend_from_slice(entry.name.as_bytes());
        self.entries += 1;
        tail
    }

    /// Bytes that end the archive.
    pub(crate) fn finish(self) -> Vec<u8> {
        let mut end = self.central;
        let central_size = end.len() as u32;
        put_u32(&mut end, END_OF_CENTRAL_SIG);
        put_u16(&mut end, 0); // this disk
        put_u16(&mut end, 0); // disk where the central directory starts
        put_u16(&mut end, self.entries); // entries on this disk
        put_u16(&mut end, self.entries); // entries in total
        put_u32(&mut end, central_size);
        put_u32(&mut end, self.offset as u32); // where the central directory starts
        put_u16(&mut end, 0); // comment length
        end
    }

    /// Total bytes produced so far (headers + data).
    pub(crate) fn written(&self) -> u64 {
        self.offset
    }
}

/// ZIP numbers are little-endian: least significant byte first.
fn put_u16(out: &mut Vec<u8>, n: u16) {
    out.extend_from_slice(&n.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes());
}

/// Unix seconds → MS-DOS time and date (the only kind of date a basic ZIP
/// has: 2-second steps, years 1980–2107, no time zone — we use UTC).
fn dos_date_time(unix: u64) -> (u16, u16) {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    let (year, month, day) = civil_from_days(days);
    let year = year.clamp(1980, 2107);
    let time = ((secs / 3600) << 11) | (((secs % 3600) / 60) << 5) | ((secs % 60) / 2);
    let date = (((year - 1980) as u64) << 9) | ((month as u64) << 5) | day as u64;
    (time as u16, date as u16)
}

/// Days since 1970-01-01 → (year, month, day). Howard Hinnant's algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

// ---------------------------------------------------------------------------
// Streaming
// ---------------------------------------------------------------------------

/// Stream all `entries` as one ZIP named `filename`.
pub async fn send(
    streamer: &Arc<Streamer>,
    entries: &[ZipEntry],
    filename: &str,
) -> Result<Response, AppError> {
    if entries.is_empty() || entries.len() > u16::MAX as usize {
        return Err(AppError::with_detail(
            ErrorCode::InvalidToken,
            format!("{} ZIP entries", entries.len()),
        ));
    }
    let max_bytes = streamer.max_zip_bytes.min(ZIP32_MAX_BYTES);

    // Open the first file *before* answering, so a refusing CDN still gets
    // a proper error code. Later failures can only cut the connection.
    let mut queue: Vec<ZipEntry> = entries.iter().rev().cloned().collect();
    let first = queue.pop().expect("not empty");
    let first = open_entry(streamer, &first, 0, max_bytes).await?;

    let state = ZipStream {
        streamer: streamer.clone(),
        layout: ZipLayout::new(unix_now()),
        queue,
        current: Some(first),
        pending_header: true,
        max_bytes,
        finished: false,
    };
    let mut response = Response::new(Body::from_stream(futures_util::stream::unfold(
        state, next_piece,
    )));
    *response.status_mut() = StatusCode::OK;
    response
        .headers_mut()
        .insert(header::ACCEPT_RANGES, HeaderValue::from_static("none"));
    add_download_headers(&mut response, filename);
    Ok(response)
}

/// One file being downloaded from the CDN into the ZIP.
struct OpenFile {
    name: String,
    chunks: BoxStream<'static, Result<Bytes, std::io::Error>>,
}

/// GET one file. Its name is cleaned again (defence in depth against
/// `../` in a ZIP — "zip slip"), and its announced size is checked.
async fn open_entry(
    streamer: &Streamer,
    entry: &ZipEntry,
    written: u64,
    max_bytes: u64,
) -> Result<OpenFile, AppError> {
    streamer.check(&entry.remote.url)?;
    let upstream = cdn_request(streamer, &entry.remote)
        .send()
        .await
        .map_err(upstream_error)?;
    let status = upstream.status();
    if status != StatusCode::OK {
        return Err(status_error(status));
    }
    if let Some(length) = upstream.content_length()
        && written + length > max_bytes
    {
        return Err(AppError::with_detail(
            ErrorCode::TooLarge,
            format!("ZIP would exceed {max_bytes} bytes"),
        ));
    }
    tracing::info!(
        host = entry.remote.url.host_str().unwrap_or("?"),
        "zip entry"
    );
    let chunks = upstream
        .bytes_stream()
        .map(|chunk| chunk.map_err(|e| abort(&e.without_url().to_string())))
        .boxed();
    Ok(OpenFile {
        name: safe_entry_name(&entry.name),
        chunks,
    })
}

fn safe_entry_name(name: &str) -> String {
    let cleaned = filename::clean(name);
    if cleaned.is_empty() {
        "file".to_string()
    } else {
        cleaned
    }
}

/// Everything the ZIP body needs. When the phone goes away the body is
/// dropped, and with it the open CDN download: nothing more is fetched.
struct ZipStream {
    /// Owned (`Arc`): the body outlives the handler (see M6, `'static`).
    streamer: Arc<Streamer>,
    layout: ZipLayout,
    /// Files still to fetch, last one first (so `pop` gives the next).
    queue: Vec<ZipEntry>,
    current: Option<OpenFile>,
    /// The first file is opened before answering; its header is still to send.
    pending_header: bool,
    max_bytes: u64,
    finished: bool,
}

type Piece = Result<Bytes, std::io::Error>;

async fn next_piece(mut s: ZipStream) -> Option<(Piece, ZipStream)> {
    if s.finished {
        return None;
    }
    let Some(file) = s.current.as_mut() else {
        // No file open: start the next one, or end the archive.
        match s.queue.pop() {
            Some(entry) => {
                let opened = open_entry(&s.streamer, &entry, s.layout.written(), s.max_bytes).await;
                return match opened {
                    Ok(file) => {
                        let header = s.layout.start_entry(&file.name);
                        s.current = Some(file);
                        Some((Ok(Bytes::from(header)), s))
                    }
                    Err(e) => fail(s, &format!("ZIP entry failed: {:?}", e.detail)),
                };
            }
            None => {
                s.finished = true;
                let layout = std::mem::replace(&mut s.layout, ZipLayout::new(0));
                return Some((Ok(Bytes::from(layout.finish())), s));
            }
        }
    };

    if s.pending_header {
        s.pending_header = false;
        let header = s.layout.start_entry(&file.name);
        return Some((Ok(Bytes::from(header)), s));
    }

    match file.chunks.next().await {
        Some(Ok(chunk)) => {
            let framed = s.layout.data(&chunk);
            if s.layout.written() > s.max_bytes {
                return fail(s, "ZIP larger than the limit");
            }
            Some((Ok(Bytes::from(framed)), s))
        }
        Some(Err(e)) => fail(s, &format!("CDN broke during a ZIP entry: {e}")),
        None => {
            s.current = None;
            let descriptor = s.layout.finish_entry();
            Some((Ok(Bytes::from(descriptor)), s))
        }
    }
}

/// End the body with an error: the phone sees a failed download rather than
/// a ZIP that opens fine but silently misses files.
fn fail(mut s: ZipStream, reason: &str) -> Option<(Piece, ZipStream)> {
    tracing::warn!(reason, "ZIP aborted");
    s.finished = true;
    s.current = None;
    Some((Err(abort(reason)), s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};

    /// Build a whole archive in memory with the same steps the stream uses.
    fn build(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut layout = ZipLayout::new(1_795_419_309); // 2026-11-23 07:35:09 UTC
        let mut out = Vec::new();
        for (name, data) in files {
            out.extend(layout.start_entry(name));
            for chunk in data.chunks(70_000) {
                out.extend(layout.data(chunk));
            }
            out.extend(layout.finish_entry());
        }
        out.extend(layout.finish());
        out
    }

    #[test]
    fn archive_is_readable_by_the_zip_crate() {
        // (the zip crate reads deflate with the `deflate-flate2-zlib-rs` feature)
        let files: [(&str, &[u8]); 3] = [
            ("01.jpg", b"first photo bytes"),
            ("02.jpg", b""),
            ("audio.mp3", &[0xFF; 200_000]), // several 64 KB blocks per chunk
        ];
        let bytes = build(&files);
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(archive.len(), 3);
        for (i, (name, data)) in files.iter().enumerate() {
            let mut file = archive.by_index(i).unwrap();
            assert_eq!(file.name().unwrap(), *name);
            let mut content = Vec::new();
            file.read_to_end(&mut content).unwrap(); // also checks the CRC
            assert_eq!(content, *data);
            assert_eq!(file.unix_mode(), Some(0o100_644));
        }
    }

    #[test]
    fn utf8_names_survive() {
        let bytes = build(&[("Ảnh 🌸.jpg", b"x")]);
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(archive.by_index(0).unwrap().name().unwrap(), "Ảnh 🌸.jpg");
    }

    #[test]
    fn dos_dates() {
        // 1_795_419_309 = 2026-11-23 07:35:09 UTC → 07:35:08 (2-second steps)
        let (time, date) = dos_date_time(1_795_419_309);
        assert_eq!(time, (7 << 11) | (35 << 5) | 4);
        assert_eq!(date, ((2026 - 1980) << 9) | (11 << 5) | 23);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29)); // leap day
        // Before 1980 is clamped (ZIP cannot express it).
        assert_eq!(dos_date_time(0).1 >> 9, 0);
    }

    #[test]
    fn hostile_entry_names_are_cleaned() {
        assert_eq!(safe_entry_name("../../etc/passwd"), "etc passwd");
        assert_eq!(safe_entry_name("/abs.jpg"), "abs.jpg");
        assert_eq!(safe_entry_name(".."), "file");
    }
}
