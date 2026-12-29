//! `Compress` for `hex/compress` (stdlib §6, T159, D107, D160): gzip,
//! deflate (zlib), raw deflate and brotli, as Node's `zlib`.
//!
//! Every format is a stream: a [`Compressor`] takes chunks and gives the
//! compressed bytes that are ready, with a sync flush on request (what a
//! streamed answer needs to reach the browser) and the end; a
//! [`Decompressor`] takes compressed chunks and gives what they hold.
//! `Compress.gzip` and the others of `lib/hex/Compress.hex` are a stream
//! with one chunk.
//!
//! Deflate is `flate2`'s low-level stream over `miniz_oxide`. Gzip's frame
//! is written and read here, so that it follows zlib's as Node uses it:
//! the header carries no name or time and zlib's OS byte, and reading goes
//! on to the next member after one ends, unless the next byte is a zero,
//! which ends the data. Deflate and brotli ignore what follows their end,
//! as Node does.
//!
//! The functions are written with `hex-ffi`: `compress_new` is the symbol
//! `hex_export_hex_runtime_compressNew`. A program that does not name
//! `Compress` calls none of them, and the linker leaves the crates out.
//! The crates build a stream's state, more than 100 KB, on the stack before
//! they box it, so each call runs on the worker's ([`with_room`]).

use std::io::Write;
use std::sync::Mutex;

use brotli::enc::StandardAlloc;
use brotli::{BrotliDecompressStream, BrotliResult, BrotliState, CompressorWriter};
use flate2::{Compress, Compression, Crc, Decompress, FlushCompress, FlushDecompress, Status};
use hex_ffi::{export, opaque, variant, Bytes};

use crate::blocking::with_room;

/// The formats, as `lib/hex/Compress.hex` numbers them.
const GZIP: i64 = 0;
const DEFLATE: i64 = 1;
const DEFLATE_RAW: i64 = 2;
const BROTLI: i64 = 3;

/// What `compress_write` does after taking the chunk.
#[cfg(test)]
const MODE_WRITE: i64 = 0;
const MODE_FLUSH: i64 = 1;
const MODE_END: i64 = 2;

/// Brotli's window, as Node's default (`BROTLI_DEFAULT_WINDOW`).
const BROTLI_WINDOW: u32 = 22;

/// Why decompressing failed (`Compress.compressError`, and `Ended` for a
/// stream used after its end, which `Compress.hex` turns into a panic).
#[variant]
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// Not data of this format, or damaged: zlib's `Z_DATA_ERROR`.
    InvalidData(String),
    /// The data stops before its end: zlib's `Z_BUF_ERROR`.
    UnexpectedEnd,
    /// More than this many bytes would come out (`~maxOutputLength`).
    TooLarge(i64),
    /// Written to after its end.
    Ended,
}

fn invalid(message: &str) -> Problem {
    Problem::InvalidData(message.to_string())
}

/// A compressing stream; `None` once ended.
#[opaque]
pub struct Compressor {
    state: Mutex<Option<Encoder>>,
}

enum Encoder {
    Flate {
        z: Compress,
        /// Gzip's checksum and length, and the header not yet given out.
        gzip: Option<(Crc, Vec<u8>)>,
    },
    Brotli(Box<CompressorWriter<Vec<u8>>>),
}

// SAFETY: the brotli state is plain owned memory; the mutex keeps one
// task at a time on it.
unsafe impl Send for Encoder {}

/// A new compressing stream of `format` at `level` (0 to 9 for the
/// deflate formats, 0 to 11 for brotli; `Compress.hex` checks it).
#[export]
pub fn compress_new(format: i64, level: i64) -> Compressor {
    with_room(|| compressor(format, level))
}

fn compressor(format: i64, level: i64) -> Compressor {
    let level = level.clamp(0, 11) as u32;
    let encoder = match format {
        BROTLI => Encoder::Brotli(Box::new(CompressorWriter::new(
            Vec::new(),
            4096,
            level,
            BROTLI_WINDOW,
        ))),
        _ => Encoder::Flate {
            z: Compress::new(Compression::new(level.min(9)), format == DEFLATE),
            gzip: (format == GZIP).then(|| (Crc::new(), gzip_header(level))),
        },
    };
    Compressor {
        state: Mutex::new(Some(encoder)),
    }
}

/// zlib's gzip header for `level`, as `deflateInit2` writes it: no name,
/// no time, and the OS byte of the system.
fn gzip_header(level: u32) -> Vec<u8> {
    let extra = match level {
        9 => 2,
        0 | 1 => 4,
        _ => 0,
    };
    let os = if cfg!(target_os = "macos") { 19 } else { 3 };
    vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, extra, os]
}

/// Compresses `chunk`, then flushes or ends by `mode`; gives the bytes that
/// are ready, or `None` for a stream already ended.
#[export]
pub fn compress_write(compressor: &Compressor, chunk: &[u8], mode: i64) -> Option<Bytes> {
    with_room(|| compress(compressor, chunk, mode))
}

fn compress(compressor: &Compressor, chunk: &[u8], mode: i64) -> Option<Bytes> {
    let mut state = compressor.state.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    match state.as_mut()? {
        Encoder::Flate { z, gzip } => {
            if let Some((crc, header)) = gzip {
                out.append(header);
                crc.update(chunk);
            }
            let flush = match mode {
                MODE_FLUSH => FlushCompress::Sync,
                MODE_END => FlushCompress::Finish,
                _ => FlushCompress::None,
            };
            deflate(z, chunk, flush, &mut out);
            if mode == MODE_END {
                if let Some((crc, _)) = gzip {
                    out.extend_from_slice(&crc.sum().to_le_bytes());
                    out.extend_from_slice(&crc.amount().to_le_bytes());
                }
            }
        }
        Encoder::Brotli(writer) => {
            // Writing to a `Vec` does not fail.
            let _ = writer.write_all(chunk);
            if mode == MODE_FLUSH {
                let _ = writer.flush();
            }
            out = std::mem::take(writer.get_mut());
        }
    }
    if mode == MODE_END {
        if let Some(Encoder::Brotli(writer)) = state.take() {
            out.extend_from_slice(&writer.into_inner());
        }
    }
    Some(Bytes::from(out))
}

/// Deflates all of `input` into `out`, with `flush` at the end.
fn deflate(z: &mut Compress, mut input: &[u8], flush: FlushCompress, out: &mut Vec<u8>) {
    loop {
        if out.capacity() - out.len() < 4096 {
            out.reserve(32 * 1024);
        }
        let (read, wrote) = (z.total_in(), z.total_out());
        let spare = out.capacity() - out.len();
        // Fails only when called wrongly.
        let status = z
            .compress_vec(input, out, flush)
            .unwrap_or(Status::StreamEnd);
        let read = (z.total_in() - read) as usize;
        let wrote = (z.total_out() - wrote) as usize;
        input = &input[read..];
        let room_left = wrote < spare;
        let done = match flush {
            FlushCompress::Finish => status == Status::StreamEnd,
            FlushCompress::None => input.is_empty(),
            _ => input.is_empty() && room_left,
        };
        if done || read == 0 && wrote == 0 && room_left {
            return;
        }
    }
}

/// A decompressing stream.
#[opaque]
pub struct Decompressor {
    state: Mutex<Decoder>,
}

struct Decoder {
    format: Format,
    /// The most bytes that may come out, and how many have.
    limit: Option<u64>,
    produced: u64,
    /// The first failure, given again to every later write.
    failed: Option<Problem>,
    ended: bool,
}

enum Format {
    Gzip {
        member: Member,
        /// Whether a whole member has been read.
        any: bool,
    },
    Deflate {
        z: Decompress,
        /// The zlib header's first bytes, checked as they come.
        header: Vec<u8>,
        done: bool,
    },
    Raw {
        z: Decompress,
        done: bool,
    },
    Brotli {
        state: Box<BrotliState<StandardAlloc, StandardAlloc, StandardAlloc>>,
        done: bool,
    },
}

// SAFETY: as for `Encoder`.
unsafe impl Send for Decoder {}

/// Where gzip reading is.
enum Member {
    /// The header's bytes so far (empty between members).
    Header(Vec<u8>),
    Body(Box<Decompress>, Crc),
    /// The trailer's bytes so far, and the member's checksum and length.
    Trailer(Vec<u8>, u32, u32),
    /// A zero followed a member: the rest is ignored.
    Done,
}

/// A new decompressing stream of `format`, giving out at most `limit`
/// bytes in all (none when negative).
#[export]
pub fn decompress_new(format: i64, limit: i64) -> Decompressor {
    with_room(|| decompressor(format, limit))
}

fn decompressor(format: i64, limit: i64) -> Decompressor {
    let format = match format {
        GZIP => Format::Gzip {
            member: Member::Header(Vec::new()),
            any: false,
        },
        DEFLATE => Format::Deflate {
            z: Decompress::new(true),
            header: Vec::new(),
            done: false,
        },
        DEFLATE_RAW => Format::Raw {
            z: Decompress::new(false),
            done: false,
        },
        _ => Format::Brotli {
            state: Box::new(BrotliState::new(
                StandardAlloc::default(),
                StandardAlloc::default(),
                StandardAlloc::default(),
            )),
            done: false,
        },
    };
    Decompressor {
        state: Mutex::new(Decoder {
            format,
            limit: u64::try_from(limit).ok(),
            produced: 0,
            failed: None,
            ended: false,
        }),
    }
}

/// Decompresses `chunk`, and with `end` ends the stream; gives what came
/// out.
#[export]
pub fn decompress_write(
    decompressor: &Decompressor,
    chunk: &[u8],
    end: i64,
) -> Result<Bytes, Problem> {
    with_room(|| decompress(decompressor, chunk, end))
}

fn decompress(decompressor: &Decompressor, chunk: &[u8], end: i64) -> Result<Bytes, Problem> {
    let mut decoder = decompressor.state.lock().unwrap_or_else(|e| e.into_inner());
    if decoder.ended {
        return Err(Problem::Ended);
    }
    decoder.ended = end != 0;
    if let Some(problem) = &decoder.failed {
        return Err(problem.clone());
    }
    let mut sink = Sink {
        data: Vec::new(),
        total: decoder.produced,
        limit: decoder.limit,
    };
    let mut result = decoder.format.write(chunk, &mut sink);
    if result.is_ok() && end != 0 && !decoder.format.finished() {
        result = Err(Problem::UnexpectedEnd);
    }
    decoder.produced = sink.total;
    match result {
        Ok(()) => Ok(Bytes::from(sink.data)),
        Err(problem) => {
            decoder.failed = Some(problem.clone());
            Err(problem)
        }
    }
}

/// Where decompressed bytes go, within the limit.
struct Sink {
    data: Vec<u8>,
    total: u64,
    limit: Option<u64>,
}

impl Sink {
    fn push(&mut self, bytes: &[u8]) -> Result<(), Problem> {
        self.total += bytes.len() as u64;
        if let Some(limit) = self.limit.filter(|&l| self.total > l) {
            return Err(Problem::TooLarge(limit as i64));
        }
        self.data.extend_from_slice(bytes);
        Ok(())
    }
}

impl Format {
    fn write(&mut self, chunk: &[u8], sink: &mut Sink) -> Result<(), Problem> {
        match self {
            Format::Gzip { member, any } => gunzip(member, any, chunk, sink),
            Format::Deflate { z, header, done } => {
                if *done {
                    return Ok(());
                }
                // zlib's own check of the first two bytes, for its message.
                if header.len() < 2 {
                    let take = (2 - header.len()).min(chunk.len());
                    header.extend_from_slice(&chunk[..take]);
                    if let [cmf, flg] = header[..] {
                        if cmf & 0x0f != 8 || (u16::from(cmf) << 8 | u16::from(flg)) % 31 != 0 {
                            return Err(invalid("incorrect header check"));
                        }
                        if flg & 0x20 != 0 {
                            return Err(invalid("missing dictionary"));
                        }
                    }
                }
                *done = inflate(z, chunk, sink)?.1;
                Ok(())
            }
            Format::Raw { z, done } => {
                if !*done {
                    *done = inflate(z, chunk, sink)?.1;
                }
                Ok(())
            }
            Format::Brotli { state, done } => {
                if !*done {
                    *done = unbrotli(state, chunk, sink)?;
                }
                Ok(())
            }
        }
    }

    /// Whether the data has ended where it may.
    fn finished(&self) -> bool {
        match self {
            Format::Gzip { member, any } => match member {
                Member::Header(bytes) => *any && bytes.is_empty(),
                Member::Done => true,
                _ => false,
            },
            Format::Deflate { done, .. } | Format::Raw { done, .. } => *done,
            Format::Brotli { done, .. } => *done,
        }
    }
}

/// Inflates `input` into `sink`: gives how much of it was read, and
/// whether the deflate stream ended.
fn inflate(z: &mut Decompress, input: &[u8], sink: &mut Sink) -> Result<(usize, bool), Problem> {
    let mut buffer = vec![0u8; 32 * 1024];
    let mut used = 0;
    loop {
        let (read, wrote) = (z.total_in(), z.total_out());
        let status = z
            .decompress(&input[used..], &mut buffer, FlushDecompress::None)
            .map_err(|e| {
                if e.needs_dictionary().is_some() {
                    invalid("missing dictionary")
                } else {
                    invalid("invalid deflate data")
                }
            })?;
        let read = (z.total_in() - read) as usize;
        let wrote = (z.total_out() - wrote) as usize;
        used += read;
        sink.push(&buffer[..wrote])?;
        if status == Status::StreamEnd {
            return Ok((used, true));
        }
        let full = wrote == buffer.len();
        if !full && (used == input.len() || read == 0) {
            return Ok((used, false));
        }
    }
}

/// Reads gzip members from `input`.
fn gunzip(
    member: &mut Member,
    any: &mut bool,
    mut input: &[u8],
    sink: &mut Sink,
) -> Result<(), Problem> {
    while !input.is_empty() {
        match member {
            Member::Done => return Ok(()),
            Member::Header(bytes) => {
                if bytes.is_empty() && *any && input[0] == 0 {
                    *member = Member::Done;
                    return Ok(());
                }
                // The header is short: take it a byte at a time.
                bytes.push(input[0]);
                input = &input[1..];
                if let Some(()) = gzip_header_end(bytes)? {
                    *member = Member::Body(Box::new(Decompress::new(false)), Crc::new());
                }
            }
            Member::Body(z, crc) => {
                let start = sink.data.len();
                let (read, ended) = inflate(z, input, sink)?;
                crc.update(&sink.data[start..]);
                input = &input[read..];
                if ended {
                    *member = Member::Trailer(Vec::new(), crc.sum(), crc.amount());
                }
            }
            Member::Trailer(bytes, want_sum, want_size) => {
                let take = (8 - bytes.len()).min(input.len());
                bytes.extend_from_slice(&input[..take]);
                input = &input[take..];
                if bytes.len() == 8 {
                    let sum = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                    let size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
                    if sum != *want_sum {
                        return Err(invalid("incorrect data check"));
                    }
                    if size != *want_size {
                        return Err(invalid("incorrect length check"));
                    }
                    *any = true;
                    *member = Member::Header(Vec::new());
                }
            }
        }
    }
    Ok(())
}

/// Whether `header` is a whole gzip header (`Some`), not yet (`None`), or
/// none at all.
fn gzip_header_end(header: &[u8]) -> Result<Option<()>, Problem> {
    let n = header.len();
    if n >= 1 && header[0] != 0x1f || n >= 2 && header[1] != 0x8b {
        return Err(invalid("incorrect header check"));
    }
    if n >= 3 && header[2] != 8 {
        return Err(invalid("unknown compression method"));
    }
    if n >= 4 && header[3] & 0xe0 != 0 {
        return Err(invalid("unknown header flags set"));
    }
    if n < 10 {
        return Ok(None);
    }
    let flags = header[3];
    let mut at = 10;
    if flags & 4 != 0 {
        let Some(len) = header.get(at..at + 2) else {
            return Ok(None);
        };
        at += 2 + usize::from(u16::from_le_bytes([len[0], len[1]]));
        if n < at {
            return Ok(None);
        }
    }
    for bit in [8, 16] {
        if flags & bit != 0 {
            match header[at.min(n)..].iter().position(|&b| b == 0) {
                Some(zero) => at += zero + 1,
                None => return Ok(None),
            }
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    Ok((n >= at).then_some(()))
}

/// Decompresses brotli `input` into `sink`; gives whether the stream
/// ended.
fn unbrotli(
    state: &mut BrotliState<StandardAlloc, StandardAlloc, StandardAlloc>,
    input: &[u8],
    sink: &mut Sink,
) -> Result<bool, Problem> {
    let mut buffer = vec![0u8; 32 * 1024];
    let mut available_in = input.len();
    let mut at = 0;
    let mut total = 0;
    loop {
        let mut available_out = buffer.len();
        let mut out_at = 0;
        let result = BrotliDecompressStream(
            &mut available_in,
            &mut at,
            input,
            &mut available_out,
            &mut out_at,
            &mut buffer,
            &mut total,
            state,
        );
        sink.push(&buffer[..out_at])?;
        match result {
            BrotliResult::ResultSuccess => return Ok(true),
            BrotliResult::NeedsMoreInput => return Ok(false),
            BrotliResult::NeedsMoreOutput => {}
            BrotliResult::ResultFailure => return Err(invalid("invalid brotli data")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(format: i64, level: i64, data: &[u8]) -> Vec<u8> {
        let c = compress_new(format, level);
        let out = compress_write(&c, data, MODE_END).unwrap();
        assert!(compress_write(&c, b"", MODE_WRITE).is_none());
        out.into()
    }

    fn back(format: i64, data: &[u8], limit: i64) -> Result<Vec<u8>, Problem> {
        let d = decompress_new(format, limit);
        let out = decompress_write(&d, data, 1)?;
        Ok(out.into())
    }

    fn sample() -> Vec<u8> {
        (0..200_000u32)
            .flat_map(|i| format!("line {} {}\n", i % 97, i % 13).into_bytes())
            .collect()
    }

    #[test]
    fn every_format_reads_back() {
        let data = sample();
        for format in [GZIP, DEFLATE, DEFLATE_RAW, BROTLI] {
            for level in [0, 1, 6, 9] {
                let packed = all(format, level, &data);
                assert_eq!(back(format, &packed, -1).unwrap(), data, "{format} {level}");
                if level > 0 {
                    assert!(packed.len() < data.len() / 2, "{format} {level}");
                }
            }
            assert_eq!(back(format, &all(format, 6, b""), -1).unwrap(), b"");
        }
    }

    #[test]
    fn chunks_and_flushes_read_back_a_byte_at_a_time() {
        for format in [GZIP, DEFLATE, DEFLATE_RAW, BROTLI] {
            let c = compress_new(format, 5);
            let mut packed = Vec::new();
            let d = decompress_new(format, -1);
            let mut seen = Vec::new();
            for part in ["<html>", "<body>hello", "</body></html>"] {
                let out: Vec<u8> = compress_write(&c, part.as_bytes(), MODE_FLUSH)
                    .unwrap()
                    .into();
                // After a flush, everything written so far reads back.
                for byte in &out {
                    let got: Vec<u8> = decompress_write(&d, &[*byte], 0).unwrap().into();
                    seen.extend(got);
                }
                assert!(String::from_utf8_lossy(&seen).ends_with(part), "{format}");
                packed.extend(out);
            }
            let tail: Vec<u8> = compress_write(&c, b"", MODE_END).unwrap().into();
            let got: Vec<u8> = decompress_write(&d, &tail, 1).unwrap().into();
            seen.extend(got);
            assert_eq!(seen, b"<html><body>hello</body></html>", "{format}");
        }
    }

    #[test]
    fn bad_data_short_data_and_limits() {
        let data = sample();
        for format in [GZIP, DEFLATE, DEFLATE_RAW, BROTLI] {
            let packed = all(format, 6, &data);
            assert_eq!(back(format, b"", -1), Err(Problem::UnexpectedEnd));
            let short = &packed[..packed.len() - 3];
            assert_eq!(back(format, short, -1), Err(Problem::UnexpectedEnd));
            assert_eq!(back(format, &packed, 1000), Err(Problem::TooLarge(1000)));
            let exact = data.len() as i64;
            assert_eq!(back(format, &packed, exact).unwrap(), data);
            let d = decompress_new(format, -1);
            assert!(decompress_write(&d, &packed, 1).is_ok());
            assert_eq!(decompress_write(&d, b"", 1), Err(Problem::Ended));
        }
        let junk = b"not compressed at all";
        for format in [GZIP, DEFLATE, BROTLI] {
            assert!(matches!(
                back(format, junk, -1),
                Err(Problem::InvalidData(_))
            ));
        }
        assert_eq!(back(GZIP, junk, -1), Err(invalid("incorrect header check")));
    }

    #[test]
    fn what_follows_the_end_is_read_as_node_reads_it() {
        let one = |f| all(f, 6, b"hello ");
        let twice = |f| [one(f), one(f)].concat();
        // Gzip reads every member; a zero after one ends the data.
        assert_eq!(back(GZIP, &twice(GZIP), -1).unwrap(), b"hello hello ");
        let padded = [one(GZIP), vec![0, 0, 0, 0], b"xyz".to_vec()].concat();
        assert_eq!(back(GZIP, &padded, -1).unwrap(), b"hello ");
        let garbage = [one(GZIP), b"xyz".to_vec()].concat();
        assert_eq!(
            back(GZIP, &garbage, -1),
            Err(invalid("incorrect header check"))
        );
        // The others stop at their end.
        for format in [DEFLATE, DEFLATE_RAW, BROTLI] {
            assert_eq!(back(format, &twice(format), -1).unwrap(), b"hello ");
            let garbage = [one(format), b"xyz".to_vec()].concat();
            assert_eq!(back(format, &garbage, -1).unwrap(), b"hello ");
        }
        // A damaged checksum.
        let mut bad = one(GZIP);
        let n = bad.len();
        bad[n - 6] ^= 1;
        assert_eq!(back(GZIP, &bad, -1), Err(invalid("incorrect data check")));
    }

    #[test]
    fn gzip_headers_with_every_field_are_read() {
        // FEXTRA, FNAME, FCOMMENT and FHCRC, as other tools write them.
        let body = all(DEFLATE_RAW, 6, b"named");
        let mut crc = Crc::new();
        crc.update(b"named");
        let mut data = vec![0x1f, 0x8b, 8, 4 | 8 | 16 | 2, 0, 0, 0, 0, 0, 3];
        data.extend_from_slice(&[3, 0, b'a', b'b', b'c']);
        data.extend_from_slice(b"file.txt\0a comment\0");
        data.extend_from_slice(&[0xaa, 0xbb]);
        data.extend_from_slice(&body);
        data.extend_from_slice(&crc.sum().to_le_bytes());
        data.extend_from_slice(&crc.amount().to_le_bytes());
        for split in [1, 7, 12, 20, data.len()] {
            let d = decompress_new(GZIP, -1);
            let mut got: Vec<u8> = decompress_write(&d, &data[..split], 0).unwrap().into();
            got.extend(Vec::from(decompress_write(&d, &data[split..], 1).unwrap()));
            assert_eq!(got, b"named", "{split}");
        }
    }

    #[test]
    fn gzip_header_is_zlibs() {
        let packed = all(GZIP, 6, b"x");
        let os = if cfg!(target_os = "macos") { 19 } else { 3 };
        assert_eq!(packed[..10], [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, os]);
        assert_eq!(all(GZIP, 9, b"x")[8], 2);
        assert_eq!(all(GZIP, 1, b"x")[8], 4);
        assert_eq!(all(DEFLATE, 6, b"x")[..2], [0x78, 0x9c]);
    }
}
