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
//! as Node does. `miniz_oxide` does not notice a copy from before the start
//! of the data, so an [`Inflater`] looks for one itself.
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
            // The end of a flush, an empty block. Without it the call gave
            // only a block that was full, and left the flush out.
            _ => input.is_empty() && room_left && out.ends_with(&[0, 0, 0xff, 0xff]),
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
        z: Inflater,
        /// The zlib header's first bytes, checked as they come.
        header: Vec<u8>,
        done: bool,
    },
    Raw {
        z: Inflater,
        done: bool,
    },
    Brotli {
        state: Box<BrotliState<StandardAlloc, StandardAlloc, StandardAlloc>>,
        /// Whether the first byte was read.
        begun: bool,
        done: bool,
    },
}

// SAFETY: as for `Encoder`.
unsafe impl Send for Decoder {}

/// Where gzip reading is.
enum Member {
    /// The header so far (not begun between members).
    Header(Header),
    Body(Box<Inflater>, Crc),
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
            member: Member::Header(Header::new()),
            any: false,
        },
        DEFLATE => Format::Deflate {
            z: Inflater::new(true),
            header: Vec::new(),
            done: false,
        },
        DEFLATE_RAW => Format::Raw {
            z: Inflater::new(false),
            done: false,
        },
        _ => Format::Brotli {
            state: Box::new(BrotliState::new(
                StandardAlloc::default(),
                StandardAlloc::default(),
                StandardAlloc::default(),
            )),
            begun: false,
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
                *done = z.write(chunk, sink)?.1;
                Ok(())
            }
            Format::Raw { z, done } => {
                if !*done {
                    *done = z.write(chunk, sink)?.1;
                }
                Ok(())
            }
            Format::Brotli { state, begun, done } => {
                // The "large window" format, which `BrotliState` reads too:
                // RFC 7932 does not have this window size.
                if !*begun && chunk.first().is_some_and(|b| b & 0x7f == 0x11) {
                    return Err(invalid("invalid brotli data"));
                }
                *begun |= !chunk.is_empty();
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
                Member::Header(header) => *any && !header.has_begun(),
                Member::Done => true,
                _ => false,
            },
            Format::Deflate { done, .. } | Format::Raw { done, .. } => *done,
            Format::Brotli { done, .. } => *done,
        }
    }
}

/// How far back a copy in deflate reaches at most, and so how much of what
/// came out `miniz_oxide` keeps: its window, zeros at first.
const WINDOW: usize = 32 * 1024;

/// How much input an [`Inflater`] keeps before it opens it a second time.
/// What a compressor writes for a whole window fits; a stream that gives
/// nothing for long, as one of empty blocks, does not.
const KEPT: usize = 2 * WINDOW;

/// A deflate stream being opened, which refuses a copy from before its
/// start, as zlib does.
///
/// `miniz_oxide` gives the zeros of its window for such a copy, and says
/// nothing. So data with no zero in the first [`WINDOW`] bytes that come out
/// has none, and later bytes are too far from the start. When there is a
/// zero, the start of the stream is opened a second time, behind a window of
/// ones: such a copy then gives a one, and data that is right gives the same
/// as before. Measured on an M3 Pro, that takes 8 microseconds more for a few
/// bytes and 25 more at most, once for each stream; text, which has no zeros,
/// takes as long as without it.
struct Inflater {
    z: Decompress,
    /// `None` once a whole window has come out, or the stream has ended.
    start: Option<Start>,
}

/// The start of a stream, until no copy can reach before it.
struct Start {
    /// The bytes of the zlib header still to come, no part of the deflate
    /// data.
    header: usize,
    /// How many bytes have come out.
    given: usize,
    /// The deflate data so far, until `second` has it.
    input: Vec<u8>,
    /// The stream opened a second time.
    second: Option<Box<Decompress>>,
}

impl Inflater {
    fn new(zlib: bool) -> Inflater {
        Inflater {
            z: Decompress::new(zlib),
            start: Some(Start {
                header: if zlib { 2 } else { 0 },
                given: 0,
                input: Vec::new(),
                second: None,
            }),
        }
    }

    /// Opens `input` into `sink`: gives how much of it was read, which is
    /// all of it unless the stream ended, and whether it did.
    fn write(&mut self, input: &[u8], sink: &mut Sink) -> Result<(usize, bool), Problem> {
        let before = sink.data.len();
        let (used, ended) = inflate(&mut self.z, input, |part| {
            sink.push(part)?;
            Ok(true)
        })?;
        if let Some(start) = &mut self.start {
            start.check(&input[..used], &sink.data[before..])?;
            if ended || start.given == WINDOW {
                self.start = None;
            }
        }
        Ok((used, ended))
    }
}

impl Start {
    /// Looks for a copy from before the start in `input`, which gave `out`.
    fn check(&mut self, input: &[u8], out: &[u8]) -> Result<(), Problem> {
        let header = self.header.min(input.len());
        self.header -= header;
        let input = &input[header..];
        let mut out = &out[..out.len().min(WINDOW - self.given)];
        let mut skip = 0;
        self.given += out.len();
        let last = self.given == WINDOW;
        let second = match &mut self.second {
            Some(second) => second,
            None => {
                let clean = memchr::memchr(0, out).is_none();
                if clean && last {
                    return Ok(());
                }
                if clean && self.input.len() + input.len() <= KEPT {
                    self.input.extend_from_slice(input);
                    return Ok(());
                }
                // What came out before had no zero.
                skip = self.given - out.len();
                self.second.insert(behind_ones()?)
            }
        };
        for input in [&std::mem::take(&mut self.input)[..], input] {
            inflate(second, input, |part| {
                let known = skip.min(part.len());
                skip -= known;
                let part = &part[known..];
                let (now, later) = out.split_at(part.len().min(out.len()));
                out = later;
                if !part.starts_with(now) {
                    return Err(invalid("invalid distance too far back"));
                }
                Ok(!last || !out.is_empty())
            })?;
        }
        Ok(())
    }
}

/// A raw stream that has given a window of ones already.
fn behind_ones() -> Result<Box<Decompress>, Problem> {
    // One stored block that is not the last: its length, and that inverted.
    let mut block = vec![1; 5 + WINDOW];
    let size = WINDOW as u16;
    block[0] = 0;
    block[1..3].copy_from_slice(&size.to_le_bytes());
    block[3..5].copy_from_slice(&(!size).to_le_bytes());
    let mut z = Box::new(Decompress::new(false));
    inflate(&mut z, &block, |_| Ok(true))?;
    Ok(z)
}

/// Inflates `input` and hands on what comes out, until all is read, the
/// deflate stream ends, or `give` gives `false`. Gives how much was read,
/// and whether the stream ended.
fn inflate(
    z: &mut Decompress,
    input: &[u8],
    mut give: impl FnMut(&[u8]) -> Result<bool, Problem>,
) -> Result<(usize, bool), Problem> {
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
        let more = give(&buffer[..wrote])?;
        if status == Status::StreamEnd {
            return Ok((used, true));
        }
        // Only a call that neither reads nor writes has nothing left to do: one
        // may write what the call before had no room for, and read nothing.
        if !more || read == 0 && wrote == 0 {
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
            Member::Header(header) => {
                if !header.has_begun() && *any && input[0] == 0 {
                    *member = Member::Done;
                    return Ok(());
                }
                let used = header.read(input)?;
                input = &input[used..];
                if header.part == Part::Whole {
                    *member = Member::Body(Box::new(Inflater::new(false)), Crc::new());
                }
            }
            Member::Body(z, crc) => {
                let start = sink.data.len();
                let (read, ended) = z.write(input, sink)?;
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
                    *member = Member::Header(Header::new());
                }
            }
        }
    }
    Ok(())
}

/// A gzip header as it comes, whose name and comment may be of any length
/// (RFC 1952).
struct Header {
    part: Part,
    /// The bytes so far of a part that has a few.
    few: Vec<u8>,
    flags: u8,
    crc: Crc,
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Part {
    /// The ten bytes that each header has.
    First,
    ExtraSize,
    /// How many bytes of it are still to come.
    Extra(usize),
    Name,
    Comment,
    /// The checksum of the header itself.
    Check,
    Whole,
}

impl Header {
    fn new() -> Header {
        Header {
            part: Part::First,
            few: Vec::new(),
            flags: 0,
            crc: Crc::new(),
        }
    }

    fn has_begun(&self) -> bool {
        self.part != Part::First || !self.few.is_empty()
    }

    /// Reads what `input` has of the header: gives how many bytes that is.
    fn read(&mut self, input: &[u8]) -> Result<usize, Problem> {
        let mut used = 0;
        while used < input.len() && self.part != Part::Whole {
            let rest = &input[used..];
            let (part, mut ends) = (self.part, false);
            let size = match part {
                Part::First => {
                    self.few.push(rest[0]);
                    match *self.few {
                        [b] if b != 0x1f => return Err(invalid("incorrect header check")),
                        [_, b] if b != 0x8b => return Err(invalid("incorrect header check")),
                        [_, _, b] if b != 8 => return Err(invalid("unknown compression method")),
                        [_, _, _, b] if b & 0xe0 != 0 => {
                            return Err(invalid("unknown header flags set"))
                        }
                        [_, _, _, flags] => self.flags = flags,
                        _ => ends = self.few.len() == 10,
                    }
                    1
                }
                Part::ExtraSize | Part::Check => {
                    self.few.push(rest[0]);
                    ends = self.few.len() == 2;
                    1
                }
                Part::Extra(left) => {
                    let size = left.min(rest.len());
                    self.part = Part::Extra(left - size);
                    ends = size == left;
                    size
                }
                Part::Name | Part::Comment => {
                    let zero = memchr::memchr(0, rest);
                    ends = zero.is_some();
                    zero.map_or(rest.len(), |zero| zero + 1)
                }
                Part::Whole => 0,
            };
            if part != Part::Check {
                self.crc.update(&rest[..size]);
            }
            used += size;
            if ends {
                let few = std::mem::take(&mut self.few);
                self.part = self.after(part, &few)?;
            }
        }
        Ok(used)
    }

    /// The part that comes after `part`, of which `few` are the bytes.
    fn after(&self, part: Part, few: &[u8]) -> Result<Part, Problem> {
        let number = || usize::from(u16::from_le_bytes([few[0], few[1]]));
        match part {
            Part::ExtraSize if number() > 0 => return Ok(Part::Extra(number())),
            Part::Check if number() != (self.crc.sum() & 0xffff) as usize => {
                return Err(invalid("header crc mismatch"))
            }
            _ => {}
        }
        let parts = [
            (4, Part::ExtraSize),
            (8, Part::Name),
            (16, Part::Comment),
            (2, Part::Check),
        ];
        // `Extra` comes after `ExtraSize` and before `Name`.
        let next = (parts.into_iter()).find(|(flag, next)| self.flags & flag != 0 && *next > part);
        Ok(next.map_or(Part::Whole, |(_, next)| next))
    }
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
            // Also said with a full buffer and more to give.
            BrotliResult::NeedsMoreInput if out_at == 0 => return Ok(false),
            BrotliResult::NeedsMoreInput | BrotliResult::NeedsMoreOutput => {}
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
    fn a_gzip_header_may_be_long_and_have_a_checksum() {
        // Attack round 47: the end of a name was looked for from its start
        // with each byte, so one of a megabyte took minutes.
        let body = &all(GZIP, 6, b"hello")[10..];
        let header = |flags: u8, rest: &[u8]| {
            let mut header = vec![0x1f, 0x8b, 8, flags, 0, 0, 0, 0, 0, 3];
            header.extend_from_slice(rest);
            header
        };
        let checked = |mut header: Vec<u8>, off: u16| {
            let mut crc = Crc::new();
            crc.update(&header);
            header.extend_from_slice(&(crc.sum() as u16 ^ off).to_le_bytes());
            header
        };
        let long = [vec![b'a'; 20_000_000], vec![0]].concat();
        let right = [
            header(8, &long),
            header(16, b"a comment\0"),
            header(4, &[3, 0, b'a', 0, b'b']),
            header(4, &[0, 0]),
            checked(header(2, b""), 0),
            checked(header(4 + 8 + 16 + 2, b"\x02\0\0\0name\0\0"), 0),
        ];
        let started = std::time::Instant::now();
        for header in &right {
            let whole = [header, body].concat();
            assert_eq!(back(GZIP, &whole, -1).unwrap(), b"hello");
            if whole.len() < 100 {
                let d = decompress_new(GZIP, -1);
                let bytes = whole.iter().map(|byte| decompress_write(&d, &[*byte], 0));
                let out: Vec<u8> = bytes.flat_map(|out| Vec::from(out.unwrap())).collect();
                assert_eq!(out, b"hello");
                assert!(decompress_write(&d, b"", 1).is_ok());
                // And where it stops early.
                for end in 0..header.len() {
                    let cut = back(GZIP, &whole[..end], -1);
                    assert_eq!(cut, Err(Problem::UnexpectedEnd), "{end}");
                }
            }
        }
        assert!(started.elapsed().as_secs() < 20);
        let wrong = [checked(header(2 + 8, b"name\0"), 1), body.to_vec()].concat();
        assert_eq!(back(GZIP, &wrong, -1), Err(invalid("header crc mismatch")));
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
    fn a_flush_leaves_nothing_behind_at_any_length() {
        // Where a buffer of the compressor was full as the input ended, the
        // flush gave what waited in it, and not the rest.
        let mut x = 1u32;
        let mut noise = |bits: u32| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            match bits {
                8 => x as u8,
                _ => b"0123456789abcdef"[x as usize % 16],
            }
        };
        let bytes: Vec<u8> = (0..60_000).map(|_| noise(8)).collect();
        let hex: Vec<u8> = (0..73_400).map(|_| noise(4)).collect();
        for (data, level, from) in [(&bytes, 1, 58_600), (&hex, 6, 72_900)] {
            for length in (from..data.len()).step_by(37) {
                let c = compress_new(DEFLATE_RAW, level);
                let mut out: Vec<u8> = Vec::new();
                for part in [&data[..100], &data[100..length]] {
                    let part: Vec<u8> = compress_write(&c, part, MODE_FLUSH).unwrap().into();
                    out.extend(part);
                }
                let d = decompress_new(DEFLATE_RAW, -1);
                let back: Vec<u8> = decompress_write(&d, &out, 0).unwrap().into();
                assert!(back == data[..length], "level {level}, {length} bytes");
            }
        }
    }

    /// `data` opened in pieces of `size` bytes.
    fn in_pieces(format: i64, data: &[u8], size: usize) -> Result<Vec<u8>, Problem> {
        let d = decompress_new(format, -1);
        let mut out = Vec::new();
        for piece in data.chunks(size) {
            out.extend(Vec::from(decompress_write(&d, piece, 0)?));
        }
        out.extend(Vec::from(decompress_write(&d, b"", 1)?));
        Ok(out)
    }

    /// Bytes that do not compress, the same each time.
    fn noise(n: usize) -> Vec<u8> {
        let mut state = 1u32;
        (0..n)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect()
    }

    #[test]
    fn pieces_of_any_size_give_the_same_bytes() {
        // A piece that opens to more than the 32 KB of a call lost what
        // followed, for raw deflate without an error.
        let text = b"hello world, this is text. ".repeat(4000);
        let long = [noise(50_000), text.clone(), noise(90_000)].concat();
        for format in [GZIP, DEFLATE, DEFLATE_RAW, BROTLI] {
            let packed = all(format, 6, &text);
            for size in 1..=packed.len() {
                let back = in_pieces(format, &packed, size);
                assert!(back.as_ref() == Ok(&text), "{format} in pieces of {size}");
            }
            let cut = &packed[..packed.len() - 1];
            for size in [1, 93, 94, cut.len()] {
                assert_eq!(in_pieces(format, cut, size), Err(Problem::UnexpectedEnd));
            }
            let packed = all(format, 1, &long);
            for size in (1..200).map(|i| i * 997) {
                let back = in_pieces(format, &packed, size);
                assert!(back.as_ref() == Ok(&long), "{format} in pieces of {size}");
            }
            // What follows the end goes with it, in the same piece or not.
            if format != GZIP {
                let more = [packed.clone(), text.clone()].concat();
                for size in [1000, packed.len(), more.len()] {
                    let back = in_pieces(format, &more, size);
                    assert!(back.as_ref() == Ok(&long), "{format} and more");
                }
            }
        }
    }

    #[test]
    fn a_flushed_part_opens_whole() {
        // Each part opens to all that was written, though it holds more than
        // one call gives.
        let text = b"hello world, this is text. ".repeat(4000);
        for format in [GZIP, DEFLATE, DEFLATE_RAW, BROTLI] {
            let c = compress_new(format, 6);
            let d = decompress_new(format, -1);
            for part in [&text[..10_000], &text[10_000..80_000], &text[80_000..]] {
                let packed = compress_write(&c, part, MODE_FLUSH).unwrap();
                let back = decompress_write(&d, &Vec::from(packed), 0).unwrap();
                assert!(Vec::from(back) == part, "{format}");
            }
        }
    }

    /// `raw`, which opens to `out`, in the frame of `format`.
    fn framed(format: i64, raw: &[u8], out: &[u8]) -> Vec<u8> {
        match format {
            GZIP => {
                let mut crc = Crc::new();
                crc.update(out);
                let (sum, size) = (crc.sum().to_le_bytes(), crc.amount().to_le_bytes());
                [&gzip_header(6), raw, &sum, &size].concat()
            }
            DEFLATE => {
                let (mut a, mut b) = (1u32, 0u32);
                for &byte in out {
                    a = (a + u32::from(byte)) % 65_521;
                    b = (b + a) % 65_521;
                }
                [&[0x78, 0x9c], raw, &(b << 16 | a).to_be_bytes()].concat()
            }
            _ => raw.to_vec(),
        }
    }

    #[test]
    fn a_copy_from_before_the_start_is_invalid() {
        // Fixed blocks: a copy of 31 bytes from 1 back at once, and one after
        // some text from too far back. zlib gives this error for them.
        let far = Err(invalid("invalid distance too far back"));
        let first = [0x23, 0x00, 0x00];
        let later = [
            0x5b, 0x4c, 0x4a, 0x4e, 0x49, 0x4d, 0x4b, 0x4f, 0xa4, 0x25, 0x05, 0x00,
        ];
        for raw in [&first[..], &later[..]] {
            // As `miniz_oxide` opens it: the checksums hold for that.
            let mut out = Vec::new();
            inflate(&mut Decompress::new(false), raw, |part| {
                out.extend_from_slice(part);
                Ok(true)
            })
            .unwrap();
            assert!(out.contains(&0));
            for format in [GZIP, DEFLATE, DEFLATE_RAW] {
                let data = framed(format, raw, &out);
                assert_eq!(back(format, &data, -1), far, "{format}");
                assert_eq!(in_pieces(format, &data, 1), far, "{format}");
                // Every member of a gzip starts afresh.
                if format == GZIP {
                    let second = [all(GZIP, 6, b"some text"), data].concat();
                    assert_eq!(back(GZIP, &second, -1), far);
                }
            }
        }
    }

    #[test]
    fn data_with_zeros_opens_in_any_pieces() {
        // Zeros at the start, later, and late in the first window, where the
        // stream is opened a second time from that place on.
        let late = [b"text ".repeat(6000), vec![0; 50_000], noise(1000)].concat();
        let mixed: Vec<u8> = (0..100_000u32).map(|i| (i % 251 * (i / 7)) as u8).collect();
        for data in [
            vec![0; 100_000],
            late,
            mixed,
            vec![0],
            b"a\0a\0a\0a\0".to_vec(),
        ] {
            for format in [GZIP, DEFLATE, DEFLATE_RAW] {
                for level in [0, 1, 9] {
                    let packed = all(format, level, &data);
                    for size in [1, 2, 3, 100, 1000, 40_000, packed.len()] {
                        if size == 1 && packed.len() > 20_000 {
                            continue;
                        }
                        let back = in_pieces(format, &packed, size);
                        assert!(back.as_ref() == Ok(&data), "{format} {level} {size}");
                    }
                }
            }
        }
        // Empty stored blocks, more than is kept, then a zero.
        let mut raw = [0, 0, 0, 0xff, 0xff].repeat(KEPT);
        raw.extend_from_slice(&all(DEFLATE_RAW, 6, b"a\0a"));
        assert_eq!(back(DEFLATE_RAW, &raw, -1).unwrap(), b"a\0a");
        assert_eq!(in_pieces(DEFLATE_RAW, &raw, 7001).unwrap(), b"a\0a");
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
    fn brotli_with_a_large_window_is_refused() {
        // Google's format with windows past 16 MB, which starts with a size
        // that RFC 7932 does not have. Node refuses it too.
        let hello = [8, 0, 2, b'h', b'e', b'l', b'l', b'o', 3];
        let large = [&[0x11, 0x0a][..], &hello].concat();
        assert_eq!(
            back(BROTLI, &large, -1),
            Err(invalid("invalid brotli data"))
        );
        let d = decompressor(BROTLI, -1);
        assert!(decompress_write(&d, b"", 0).is_ok());
        assert!(decompress_write(&d, &large[..1], 0).is_err());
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
        let mut head = Crc::new();
        head.update(&data);
        data.extend_from_slice(&(head.sum() as u16).to_le_bytes());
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
