//! The stdlib declarations without a body (T46): each becomes a few
//! instructions or a call to the runtime.
//!
//! Most of the stdlib is written in Hex in `lib/core` and `lib/hex` and compiled with the
//! program like any module: only the functions used, one instance per list
//! of types. What Hex cannot write itself is declared there without a body
//! (D33) and lowered here, on arguments already computed, so the same code
//! serves a call and a function value (`xs->Array.forEach(Console.log)`).
//! `Array.push` changes a place (D9), so it is lowered from its argument
//! expressions instead (see `Builder::push_element`). A few declarations
//! are constants (`Math.pi`).

use hex_syntax::ast::{BinaryOp, Expr, ExprKind};
use hex_syntax::Span;
use hex_types::types::Param;
use hex_types::{DefId, TyCon, Type};

use super::arrays::U64;
use super::Builder;
use crate::ir::{ArithOp, CmpOp, Const, Conv, Function, Stmt, Ty, Value, VarId};

/// The declarations the runtime implements: module, name, and the runtime
/// function, which borrows its arguments and returns a new object.
const RUNTIME: &[(&str, &str, &str)] = &[
    // `Sqlite.Native` (T226): `sqlite.rs` of the runtime, written with
    // `hex-ffi`, so a call asks afterwards whether it panicked.
    ("Sqlite", "openAt", "hex_export_hex_runtime_sqliteOpen"),
    ("Sqlite", "execute", "hex_export_hex_runtime_sqliteExecute"),
    (
        "Sqlite",
        "executeMultiple",
        "hex_export_hex_runtime_sqliteExecuteMultiple",
    ),
    ("Sqlite", "begin", "hex_export_hex_runtime_sqliteBegin"),
    (
        "Sqlite",
        "beginMigration",
        "hex_export_hex_runtime_sqliteBeginMigration",
    ),
    ("Sqlite", "finish", "hex_export_hex_runtime_sqliteFinish"),
    (
        "Sqlite",
        "txExecute",
        "hex_export_hex_runtime_sqliteTxExecute",
    ),
    (
        "Sqlite",
        "txExecuteMultiple",
        "hex_export_hex_runtime_sqliteTxExecuteMultiple",
    ),
    ("Sqlite", "close", "hex_export_hex_runtime_sqliteClose"),
    // `Regex` (T157): `regex.rs` of the runtime, also with `hex-ffi`.
    ("Regex", "compileRaw", "hex_export_hex_runtime_regexCompile"),
    ("Regex", "keptRaw", "hex_export_hex_runtime_regexKept"),
    ("Regex", "namesRaw", "hex_export_hex_runtime_regexNames"),
    ("Regex", "testRaw", "hex_export_hex_runtime_regexTest"),
    ("Regex", "execRaw", "hex_export_hex_runtime_regexExec"),
    ("Regex", "execAllRaw", "hex_export_hex_runtime_regexExecAll"),
    ("Regex", "replaceRaw", "hex_export_hex_runtime_regexReplace"),
    ("Regex", "splitRaw", "hex_export_hex_runtime_regexSplit"),
    // `Toml` (T158): `toml.rs` of the runtime, also with `hex-ffi`.
    ("Toml", "parseRaw", "hex_export_hex_runtime_tomlParse"),
    (
        "Toml",
        "stringifyRaw",
        "hex_export_hex_runtime_tomlStringify",
    ),
    ("Toml", "datetimeRaw", "hex_export_hex_runtime_tomlDatetime"),
    // `Markdown` (DOC3): `markdown.rs` of the runtime, also with `hex-ffi`.
    (
        "Markdown",
        "parseRaw",
        "hex_export_hex_runtime_markdownParse",
    ),
    ("Markdown", "slugRaw", "hex_export_hex_runtime_markdownSlug"),
    // `Compress` (T159): `compress.rs` of the runtime, also with `hex-ffi`.
    (
        "Compress",
        "compressNew",
        "hex_export_hex_runtime_compressNew",
    ),
    (
        "Compress",
        "compressWrite",
        "hex_export_hex_runtime_compressWrite",
    ),
    (
        "Compress",
        "decompressNew",
        "hex_export_hex_runtime_decompressNew",
    ),
    (
        "Compress",
        "decompressWrite",
        "hex_export_hex_runtime_decompressWrite",
    ),
    // `Fs.openFile` and `File` (T160): `file.rs` of the runtime, also
    // with `hex-ffi`.
    ("Fs", "fileOpen", "hex_export_hex_runtime_fileOpen"),
    ("Fs", "fileRead", "hex_export_hex_runtime_fileRead"),
    ("Fs", "fileWrite", "hex_export_hex_runtime_fileWrite"),
    (
        "Fs",
        "fileWriteText",
        "hex_export_hex_runtime_fileWriteText",
    ),
    ("Fs", "fileSeek", "hex_export_hex_runtime_fileSeek"),
    ("Fs", "fileSync", "hex_export_hex_runtime_fileSync"),
    ("Fs", "fileStat", "hex_export_hex_runtime_fileStat"),
    // `Fs.readBytes` and `Fs.writeBytes` (T204a): `fs.rs`, with `hex-ffi`.
    ("Fs", "readBytesRaw", "hex_export_hex_runtime_fsReadBytes"),
    ("Fs", "writeBytesRaw", "hex_export_hex_runtime_fsWriteBytes"),
    // `Fs` folders (T204): `dir.rs`, with `hex-ffi`.
    ("Fs", "mkdirRaw", "hex_export_hex_runtime_fsMkdir"),
    ("Fs", "readDirRaw", "hex_export_hex_runtime_fsReadDir"),
    ("Fs", "statRaw", "hex_export_hex_runtime_fsStat"),
    ("Fs", "realPathRaw", "hex_export_hex_runtime_fsRealPath"),
    ("Fs", "removeRaw", "hex_export_hex_runtime_fsRemove"),
    ("Fs", "copyRaw", "hex_export_hex_runtime_fsCopy"),
    // `Process` (T161): `process.rs`, with `hex-ffi`.
    ("Process", "spawnRaw", "hex_export_hex_runtime_processSpawn"),
    ("Process", "pidRaw", "hex_export_hex_runtime_processPid"),
    ("Process", "killRaw", "hex_export_hex_runtime_processKill"),
    ("Process", "writeRaw", "hex_export_hex_runtime_processWrite"),
    ("Process", "endRaw", "hex_export_hex_runtime_processEnd"),
    ("Process", "readRaw", "hex_export_hex_runtime_processRead"),
    ("Process", "runRaw", "hex_export_hex_runtime_processRun"),
    ("Process", "waitRaw", "hex_export_hex_runtime_processWait"),
    (
        "Process",
        "mockNew",
        "hex_export_hex_runtime_processMockNew",
    ),
    (
        "Process",
        "mockAdd",
        "hex_export_hex_runtime_processMockAdd",
    ),
    (
        "Process",
        "mockCalls",
        "hex_export_hex_runtime_processMockCalls",
    ),
    // `Time.withFixed`, `Env.withVars` and `Log.collect` (T162): `clock.rs`,
    // `env.rs` and `log.rs`, with `hex-ffi`.
    ("Time", "fixedNew", "hex_export_hex_runtime_timeFixedNew"),
    ("Time", "advanceRaw", "hex_time_advance"),
    ("Env", "varsNew", "hex_export_hex_runtime_envVarsNew"),
    // `Env.all` (T418).
    ("Env", "allRaw", "hex_export_hex_runtime_envAll"),
    (
        "Log",
        "collectorNew",
        "hex_export_hex_runtime_logCollectorNew",
    ),
    ("Log", "collected", "hex_export_hex_runtime_logCollected"),
    ("Log", "collecting", "hex_log_collecting"),
    ("Log", "keep", "hex_export_hex_runtime_logKeep"),
    ("Array", "join", "hex_array_join"),
    ("Float", "ieeeEqual", "hex_float_ieee_equal"),
    ("Float", "isDecimal", "hex_float_is_decimal"),
    ("Float", "fromDecimal", "hex_float_from_decimal"),
    ("Float", "fixed", "hex_float_to_fixed"),
    ("Float", "precision", "hex_float_to_precision"),
    ("Float", "exponential", "hex_float_to_exponential"),
    ("Float", "truncated", "hex_float_trunc_int"),
    ("Float", "sum", "hex_float_sum"),
    ("F32", "ieeeEqual", "hex_f32_ieee_equal"),
    ("F32", "isDecimal", "hex_f32_is_decimal"),
    ("F32", "fromDecimal", "hex_f32_from_decimal"),
    ("F32", "toFloat", "hex_f32_to_f64"),
    ("F32", "fromFloat", "hex_f64_to_f32"),
    ("Math", "floor", "hex_math_floor"),
    ("Math", "ceil", "hex_math_ceil"),
    ("Math", "round", "hex_math_round"),
    ("Math", "trunc", "hex_math_trunc"),
    ("Math", "abs", "hex_math_abs"),
    ("Math", "sign", "hex_math_sign"),
    ("Math", "sqrt", "hex_math_sqrt"),
    ("Math", "cbrt", "hex_math_cbrt"),
    ("Math", "pow", "hex_math_pow"),
    ("Math", "exp", "hex_math_exp"),
    ("Math", "log", "hex_math_log"),
    ("Math", "log2", "hex_math_log2"),
    ("Math", "log10", "hex_math_log10"),
    ("Math", "sin", "hex_math_sin"),
    ("Math", "cos", "hex_math_cos"),
    ("Math", "tan", "hex_math_tan"),
    ("Math", "asin", "hex_math_asin"),
    ("Math", "acos", "hex_math_acos"),
    ("Math", "atan", "hex_math_atan"),
    ("Math", "atan2", "hex_math_atan2"),
    ("Math", "hypot", "hex_math_hypot"),
    ("Char", "toUpperCase", "hex_char_upper"),
    ("Char", "toLowerCase", "hex_char_lower"),
    ("Char", "isLetter", "hex_char_is_letter"),
    ("Char", "isNumeric", "hex_char_is_numeric"),
    ("Char", "isAlphanumeric", "hex_char_is_alphanumeric"),
    ("Char", "isWhitespace", "hex_char_is_whitespace"),
    ("Char", "isUpperCase", "hex_char_is_upper"),
    ("Char", "isLowerCase", "hex_char_is_lower"),
    ("Char", "isControl", "hex_char_is_control"),
    ("String", "length", "hex_string_length"),
    ("String", "trim", "hex_string_trim"),
    ("String", "split", "hex_string_split"),
    ("String", "startsWith", "hex_string_starts_with"),
    ("String", "endsWith", "hex_string_ends_with"),
    ("String", "chars", "hex_string_chars"),
    ("String", "trimStart", "hex_string_trim_start"),
    ("String", "trimEnd", "hex_string_trim_end"),
    ("String", "found", "hex_string_index_of"),
    ("String", "foundLast", "hex_string_last_index_of"),
    ("String", "replace", "hex_string_replace"),
    ("String", "replaceAll", "hex_string_replace_all"),
    ("String", "toUpperCase", "hex_string_upper"),
    ("String", "toLowerCase", "hex_string_lower"),
    ("String", "repeated", "hex_string_repeat"),
    ("String", "padded", "hex_string_pad"),
    ("Bytes", "byteAt", "hex_bytes_at"),
    ("Bytes", "view", "hex_bytes_slice"),
    ("Bytes", "found", "hex_bytes_index_of"),
    ("Bytes", "zeros", "hex_bytes_alloc"),
    ("Bytes", "utf8Bytes", "hex_bytes_from_string"),
    ("Bytes", "encoded", "hex_bytes_encode"),
    ("Bytes", "decodeProblem", "hex_bytes_decode_problem"),
    ("Bytes", "decoded", "hex_bytes_decode"),
    ("Bytes", "readRaw", "hex_bytes_read"),
    ("Bytes", "readBits", "hex_bytes_read_u64"),
    ("Bytes", "base64Text", "hex_bytes_to_base64"),
    ("Bytes", "base64Problem", "hex_bytes_base64_problem"),
    ("Bytes", "base64Bytes", "hex_bytes_from_base64"),
    ("Bytes", "toHex", "hex_bytes_to_hex"),
    ("Bytes", "hexProblem", "hex_bytes_hex_problem"),
    ("Bytes", "hexBytes", "hex_bytes_from_hex"),
    ("Bytes", "utf8", "hex_bytes_utf8_ok"),
    ("Bytes", "text", "hex_bytes_as_string"),
    ("Bytes", "utf8Message", "hex_bytes_utf8_message"),
    ("Bytes", "fromArray", "hex_bytes_from_array"),
    ("Bytes", "toArray", "hex_bytes_to_array"),
    ("Bytes", "withCapacity", "hex_bytes_with_capacity"),
    ("Net", "status", "hex_net_status"),
    ("Net", "problem", "hex_net_problem"),
    ("Net", "listenRaw", "hex_net_listen"),
    ("Net", "serverHost", "hex_net_server_host"),
    ("Net", "serverPort", "hex_net_server_port"),
    ("Net", "acceptRaw", "hex_net_accept"),
    ("Net", "connectRaw", "hex_net_connect"),
    ("Net", "readRaw", "hex_net_read"),
    ("Net", "writeRaw", "hex_net_write"),
    ("Net", "endRaw", "hex_net_end"),
    ("Net", "socketHost", "hex_net_socket_host"),
    ("Net", "socketPort", "hex_net_socket_port"),
    ("Net", "setTimeoutRaw", "hex_net_set_timeout"),
    ("Net", "setNoDelayRaw", "hex_net_set_no_delay"),
    ("Net", "setKeepAliveRaw", "hex_net_set_keep_alive"),
    ("Dns", "status", "hex_net_status"),
    ("Dns", "problem", "hex_net_problem"),
    ("Dns", "lookupRaw", "hex_dns_lookup"),
    ("Dgram", "status", "hex_net_status"),
    ("Dgram", "problem", "hex_net_problem"),
    ("Dgram", "createRaw", "hex_dgram_create"),
    ("Dgram", "bindRaw", "hex_dgram_bind"),
    ("Dgram", "sendRaw", "hex_dgram_send"),
    ("Dgram", "receiveRaw", "hex_dgram_receive"),
    ("Dgram", "senderHost", "hex_dgram_sender_host"),
    ("Dgram", "senderFamily", "hex_dgram_sender_family"),
    ("Dgram", "senderPort", "hex_dgram_sender_port"),
    ("Dgram", "boundHost", "hex_dgram_host"),
    ("Dgram", "boundPort", "hex_dgram_port"),
    ("Fs", "read", "hex_fs_read"),
    ("Fs", "write", "hex_fs_write"),
    ("Fs", "status", "hex_fs_status"),
    ("Fs", "problem", "hex_fs_problem"),
    ("Time", "monotonic", "hex_time_mono"),
    ("Time", "wallClock", "hex_time_wall"),
    ("Date", "wallClock", "hex_time_wall"),
    ("Date", "utcOffset", "hex_date_offset"),
    ("Date", "localToUtc", "hex_date_local_to_utc"),
    // Named zones (T165): `date.rs` of the runtime, with `hex-ffi`.
    ("Date", "zoneLoad", "hex_export_hex_runtime_zoneLoad"),
    ("Date", "zoneNameOf", "hex_export_hex_runtime_zoneName"),
    ("Date", "zoneOffset", "hex_export_hex_runtime_zoneOffset"),
    ("Time", "wallText", "hex_time_text"),
    ("Duration", "nanoText", "hex_duration_text"),
    ("Log", "stamp", "hex_log_stamp"),
    ("Log", "quote", "hex_log_quote"),
    ("Log", "write", "hex_log_write"),
    ("Env", "has", "hex_env_has"),
    ("Env", "read", "hex_env_get"),
    ("Env", "cwd", "hex_env_cwd"),
    ("Http", "rawMethod", "hex_http_method"),
    ("Http", "rawPath", "hex_http_path"),
    ("Http", "rawQuery", "hex_http_query"),
    ("Http", "rawBody", "hex_http_body"),
    ("Http", "setStatus", "hex_http_set_status"),
    ("Http", "addHeader", "hex_http_add_header"),
    ("Http", "setBody", "hex_http_set_body"),
    ("Http", "decode", "hex_http_decode"),
    ("Http", "problem", "hex_http_problem"),
    ("Http", "lossy", "hex_http_lossy"),
    ("Http", "rawBodyBytes", "hex_http_body_bytes"),
    ("Http", "rawHeaders", "hex_http_request_headers"),
    ("Http", "formOpen", "hex_http_form_open"),
    ("Http", "formNext", "hex_http_form_next"),
    ("Http", "formText", "hex_http_form_text"),
    ("Http", "formIsFile", "hex_http_form_is_file"),
    ("Http", "formPiece", "hex_http_form_piece"),
    ("Http", "formFailure", "hex_http_form_failure"),
    ("Http", "bodyLoad", "hex_http_body_load"),
    ("Http", "keepsTemp", "hex_http_keeps_temp"),
    ("Http", "refusal", "hex_http_refusal"),
    ("Form", "lossy", "hex_http_lossy"),
    ("Http", "streamable", "hex_http_streamable"),
    ("Http", "framed", "hex_http_framed"),
    ("Http", "streamWrite", "hex_http_stream_write"),
    ("Http", "streamEnd", "hex_http_stream_end"),
    ("Http", "upgradable", "hex_http_upgradable"),
    ("Http", "wsAcceptKey", "hex_ws_accept_key"),
    ("Http", "wsAccept", "hex_ws_accept"),
    ("Http", "wsRead", "hex_ws_read"),
    ("Http", "wsStatus", "hex_ws_status"),
    ("Http", "wsSendText", "hex_ws_send_text"),
    ("Http", "wsSendBytes", "hex_ws_send_bytes"),
    ("Http", "wsClose", "hex_ws_close"),
    ("Http", "wsFinish", "hex_ws_finish"),
    ("Http", "fetchRaw", "hex_http_fetch"),
    ("Http", "deadlineRaw", "hex_http_deadline"),
    ("Http", "fetchStatus", "hex_net_status"),
    ("Http", "bodyLimit", "hex_http_body_limit"),
    ("Http", "fetchProblem", "hex_net_problem"),
    ("Http", "answerStatus", "hex_http_answer_status"),
    ("Http", "answerReason", "hex_http_answer_reason"),
    ("Http", "answerHeaders", "hex_http_answer_headers"),
    ("Http", "answerBody", "hex_http_answer_body"),
    ("Http", "mockNew", "hex_http_mock_new"),
    ("Http", "mockAdd", "hex_http_mock_add"),
    ("Http", "mockCount", "hex_http_mock_count"),
    ("Http", "mockText", "hex_http_mock_sent"),
    ("Http", "mockList", "hex_http_mock_sent"),
    ("Http", "mockBody", "hex_http_mock_body"),
    ("Crypto", "digest", "hex_crypto_digest"),
    ("Crypto", "hmac", "hex_crypto_hmac"),
    ("Crypto", "pbkdf2", "hex_crypto_pbkdf2"),
    ("Crypto", "randomRaw", "hex_crypto_random_bytes"),
    ("Crypto", "randomIntRaw", "hex_crypto_random_int"),
    ("Crypto", "uuid", "hex_crypto_uuid"),
    ("Crypto", "equal", "hex_crypto_equal"),
    ("Crypto", "status", "hex_crypto_status"),
    ("Crypto", "sealRaw", "hex_crypto_seal"),
    ("Crypto", "openRaw", "hex_crypto_open"),
    ("Crypto", "ed25519Public", "hex_crypto_ed25519_public"),
    ("Crypto", "signRaw", "hex_crypto_sign"),
    ("Crypto", "verifyRaw", "hex_crypto_verify"),
    ("Crypto", "p256Generate", "hex_crypto_p256_generate"),
    ("Crypto", "p256Public", "hex_crypto_p256_public"),
    ("Crypto", "p256Sign", "hex_crypto_p256_sign"),
    ("Crypto", "p256Verify", "hex_crypto_p256_verify"),
    ("Crypto", "rsaVerify", "hex_crypto_rsa_verify"),
    ("Crypto", "seededNew", "hex_crypto_seeded"),
    ("Tls", "status", "hex_net_status"),
    ("Tls", "problem", "hex_net_problem"),
    ("Tls", "connectRaw", "hex_tls_connect"),
    ("Tls", "secured", "hex_tls_upgrade"),
    ("Tls", "readRaw", "hex_tls_read"),
    ("Tls", "writeRaw", "hex_tls_write"),
    ("Tls", "endRaw", "hex_tls_end"),
    ("Tls", "netOf", "hex_tls_net_socket"),
    ("Tls", "alpnRaw", "hex_tls_alpn"),
    ("Tls", "certificateRaw", "hex_tls_peer_certificate"),
    ("Tls", "certificateField", "hex_tls_certificate_field"),
    ("Tls", "certificateName", "hex_tls_certificate_name"),
    ("Tls", "contextRaw", "hex_tls_context"),
    ("Tls", "accepted", "hex_tls_accept"),
    ("Tls", "chosen", "hex_tls_chosen"),
    ("Fs", "memoryNew", "hex_fs_memory_new"),
    ("Arena", "enter", "hex_arena_enter"),
    ("Json", "printNode", "hex_json_print"),
    ("Json", "fromChars", "hex_chars_string"),
    ("Json", "parseFast", "hex_json_parse"),
    ("Json", "placeIn", "hex_json_place"),
    ("Json", "pieceOf", "hex_json_piece"),
    ("Json", "floatOfBits", "hex_json_float"),
    ("Json", "openText", "hex_json_append_open"),
    ("Json", "openIn", "hex_json_append_begin"),
    ("Json", "keyed", "hex_json_append_key"),
    ("Json", "valued", "hex_json_append_value"),
    ("Json", "closed", "hex_json_append_close"),
    ("Arena", "leave", "hex_arena_leave"),
    ("Fs", "memoryPaths", "hex_fs_memory_paths"),
    ("Fs", "memoryTexts", "hex_fs_memory_texts"),
    ("Http", "rawNew", "hex_http_raw_new"),
    ("Test", "unequal", "hex_test_unequal"),
    ("Test", "failed", "hex_test_error"),
    ("Test", "returned", "hex_test_returned"),
    ("Test", "goldenRaw", "hex_test_golden"),
    ("Test", "serialRaw", "hex_test_serial"),
    ("Test", "verifyMode", "hex_test_verify_mode"),
    ("Test", "document", "hex_test_document"),
    ("Test", "logAlways", "hex_test_log_always"),
    ("Test", "subtestFailure", "hex_test_subtest_failure"),
    ("Bench", "next", "hex_bench_next"),
    ("Flag", "program", "hex_flag_program"),
    ("Flag", "asked", "hex_flag_asked"),
    ("Flag", "pending", "hex_flag_pending"),
];

/// How a `Shared` cell or a channel keeps a value (see
/// `hex_runtime::shared`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum SharedKind {
    Object,
    Float,
    /// Integers, `bool`, `char` and `unit`, as an `i64`.
    Word,
    /// `f32` and the 128-bit integers, which fill no word alone: an object
    /// with the value as its only field.
    Packed,
}

const I64: Ty = Ty::Int {
    bits: 64,
    signed: true,
};

/// The declarations that are values, not functions; those of `F32` are
/// rounded to `f32`.
const CONSTANTS: &[(&str, &str, f64)] = &[
    ("Math", "pi", std::f64::consts::PI),
    ("Math", "e", std::f64::consts::E),
    ("Float", "nan", f64::NAN),
    ("Float", "infinity", f64::INFINITY),
    ("Float", "epsilon", f64::EPSILON),
    ("F32", "nan", f64::NAN),
    ("F32", "infinity", f64::INFINITY),
    ("F32", "epsilon", f32::EPSILON as f64),
];

impl Builder<'_, '_> {
    /// The bodiless declarations of the integer modules (T149, D92), the
    /// same for every width: bit operations, shifts, conversions with
    /// their bits kept, and parsing and formatting in a radix through the
    /// runtime, which carries every width as the bits of an `i128`.
    pub(super) fn integer_intrinsic(
        &mut self,
        int: &hex_types::stdlib::IntegerType,
        name: &str,
        args: &[VarId],
        span: Span,
    ) -> Option<VarId> {
        let wide = Ty::Int {
            bits: 128,
            signed: true,
        };
        let int64 = Ty::Int {
            bits: 64,
            signed: true,
        };
        let own = Ty::Int {
            bits: int.bits as u8,
            signed: int.signed,
        };
        let at = self.cx.loc(span);
        Some(match (name, args) {
            ("parsesAs", [text, radix]) => {
                let bits = self.let_(int64, Value::Const(Const::Int(i128::from(int.bits))));
                let signed = self.let_(Ty::Bool, Value::Const(Const::Bool(int.signed)));
                let args = vec![*text, *radix, bits, signed];
                self.let_(Ty::Bool, Value::Runtime("hex_int_parses", args))
            }
            ("parsedAs", [text, radix]) => {
                let bits = self.let_(int64, Value::Const(Const::Int(i128::from(int.bits))));
                let signed = self.let_(Ty::Bool, Value::Const(Const::Bool(int.signed)));
                let args = vec![*text, *radix, bits, signed];
                let value = self.let_(wide, Value::Runtime("hex_int_parsed", args));
                self.let_(own, Value::IntToInt(value))
            }
            ("formatted", [n, radix]) => {
                let value = self.let_(wide, Value::IntToInt(*n));
                let signed = self.let_(Ty::Bool, Value::Const(Const::Bool(int.signed)));
                let args = vec![value, *radix, signed];
                self.let_(Ty::Obj, Value::Runtime("hex_int_format", args))
            }
            ("bitAnd", [a, b]) => self.let_(own, Value::Arith(ArithOp::BitAnd, *a, *b, at)),
            ("bitOr", [a, b]) => self.let_(own, Value::Arith(ArithOp::BitOr, *a, *b, at)),
            ("bitXor", [a, b]) => self.let_(own, Value::Arith(ArithOp::BitXor, *a, *b, at)),
            ("bitNot", [a]) => {
                let ones = self.let_(own, Value::Const(Const::Int(-1)));
                self.let_(own, Value::Arith(ArithOp::BitXor, *a, ones, at))
            }
            ("shiftedLeft" | "shiftedRight", [n, places]) => {
                // The places, checked to be within the width, in the
                // type of the number, as LLVM's shifts want.
                let places = self.let_(own, Value::IntToInt(*places));
                let op = if name == "shiftedLeft" {
                    ArithOp::ShiftLeft
                } else {
                    ArithOp::ShiftRight
                };
                self.let_(own, Value::Arith(op, *n, places, at))
            }
            ("wrapFromInt", [n]) => self.let_(own, Value::IntToInt(*n)),
            ("wrapToInt", [n]) => self.let_(int64, Value::IntToInt(*n)),
            _ => return None,
        })
    }

    /// `parse` of an integer type (T254): the `option` of the number that
    /// `text` writes in `radix`, after one call of the runtime. A type of
    /// up to 64 bits gets the value or a number below all of them from
    /// `hex_int_parse`; the wider ones ask whether the text is a number,
    /// then for the number, which reads it twice.
    fn integer_parse(
        &mut self,
        int: &hex_types::stdlib::IntegerType,
        text: VarId,
        radix: VarId,
        ret: &Type,
        span: Span,
    ) -> VarId {
        let wide = Ty::Int {
            bits: 128,
            signed: true,
        };
        let int64 = Ty::Int {
            bits: 64,
            signed: true,
        };
        let own = Ty::Int {
            bits: int.bits as u8,
            signed: int.signed,
        };
        let bits = self.let_(int64, Value::Const(Const::Int(i128::from(int.bits))));
        let signed = self.let_(Ty::Bool, Value::Const(Const::Bool(int.signed)));
        let args = vec![text, radix, bits, signed];
        let result = self.var(Ty::Obj);
        if int.bits <= 64 {
            let code = self.let_(wide, Value::Runtime("hex_int_parse", args));
            let none = self.let_(wide, Value::Const(Const::Int(i128::MIN)));
            let failed = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, code, none));
            let (then, _) = self.nested(|s| {
                let none = s.none_of(ret, span);
                s.push(Stmt::Assign(result, none));
            });
            let (else_, _) = self.nested(|s| {
                let value = s.let_(own, Value::IntToInt(code));
                let some = s.some_of(ret, value, span);
                s.push(Stmt::Assign(result, some));
            });
            self.push(Stmt::If {
                cond: failed,
                then,
                else_,
            });
        } else {
            let reads = self.let_(Ty::Bool, Value::Runtime("hex_int_parses", args.clone()));
            let failed = self.let_(Ty::Bool, Value::Not(reads));
            let (then, _) = self.nested(|s| {
                let none = s.none_of(ret, span);
                s.push(Stmt::Assign(result, none));
            });
            let (else_, _) = self.nested(|s| {
                let code = s.let_(wide, Value::Runtime("hex_int_parsed", args));
                let value = s.let_(own, Value::IntToInt(code));
                let some = s.some_of(ret, value, span);
                s.push(Stmt::Assign(result, some));
            });
            self.push(Stmt::If {
                cond: failed,
                then,
                else_,
            });
        }
        result
    }

    /// The call of the bodiless stdlib declaration `module.name` with
    /// `args` of types `types`, giving a `ret`; `None` when it has no
    /// lowering yet.
    pub(super) fn intrinsic(
        &mut self,
        (module, name): (&str, &str),
        args: &[VarId],
        types: &[Type],
        ret: &Type,
        span: Span,
    ) -> Option<VarId> {
        let stored = self.cx.ty(ret, span);
        if let Some(int) = hex_types::stdlib::INTEGER_TYPES
            .iter()
            .find(|int| int.module == module)
        {
            if let ("parseOf", [text, radix]) = (name, args) {
                return Some(self.integer_parse(int, *text, *radix, ret, span));
            }
            if let Some(value) = self.integer_intrinsic(int, name, args, span) {
                return Some(value);
            }
        }
        Some(match ((module, name), args) {
            // The reflection layer (T172): what a derive computed for a
            // type, and its values read and written by field as text.
            (("Http", "routeTable"), _) => self.computed_value("routeTable", ret, span),
            (("Query", "tableOf"), _) => self.computed_value("tableOf", ret, span),
            // `@deriving(Http.Contract)` (T425): the handlers of a contract
            // called by route.
            (("Http", "contractClient"), _) => self.client_intrinsic(args, ret, span),
            (("Http", "contractTable" | "contractEntry" | "contractField"), _) => {
                self.doc_intrinsic(name, args, types, ret, span)
            }
            (("Http", "contractCall" | "contractServe" | "contractReads"), _) => {
                self.contract_intrinsic(name, args, types, ret, span)
            }
            // `Query` (T180): the SQL of a query in the dialect of the
            // database, and its rows read by position.
            (("Query", "sqlOf"), [_, _, _]) => self.query_sql(&types[0], args, span),
            (("Query", "rowsOf"), [rs]) => self.query_rows(*rs, ret, span),
            (("Http", "fromTexts"), [table, k, texts]) => {
                let built = match self.cx.unfold(ret) {
                    Type::Con(TyCon::Option, args) => args[0].clone(),
                    other => other,
                };
                let form = hex_types::reflect::TextForm::Build;
                self.text_form_call(form, &built, &[*table, *k, *texts], span)
            }
            (("Http", "toTexts"), [table, value]) => {
                let form = hex_types::reflect::TextForm::Texts;
                self.text_form_call(form, &types[1], &[*table, *value], span)
            }
            (("Http", "constructorOf"), [table, value]) => {
                let form = hex_types::reflect::TextForm::Constructor;
                self.text_form_call(form, &types[1], &[*table, *value], span)
            }
            // `compare(a, b)` from Ord (D12).
            (("", "compare"), [a, b]) => self.ordering(*a, *b, &types[0], span),
            // `hash(value)` from Hash (D40, T58), also as `Hash.hash`
            // (T101); `Ord.compare` is `compare`.
            (("", "hash"), [value]) => self.hash_value(*value, &types[0], span),
            // The structural operations of the built-in traits, called
            // through them for a type without an `impl` (D70, T101).
            (("", "equal"), [a, b]) => self.equal(*a, *b, &types[0], span),
            (("", "show"), [value]) => self.show(*value, &types[0], span)?,
            (("", "add" | "subtract" | "multiply" | "divide" | "remainder"), [a, b]) => {
                let op = match name {
                    "add" => ArithOp::Add,
                    "subtract" => ArithOp::Sub,
                    "multiply" => ArithOp::Mul,
                    "divide" => ArithOp::Div,
                    _ => ArithOp::Rem,
                };
                self.only_numbers(stored, &[*a, *b], &types[0], span);
                let at = self.cx.loc(span);
                self.let_(stored, Value::Arith(op, *a, *b, at))
            }
            (("", "negate"), [value]) => {
                self.only_numbers(stored, &[*value], &types[0], span);
                let at = self.cx.loc(span);
                self.let_(stored, Value::Neg(*value, at))
            }
            // `Flag.read`, the body of `Flag.parse` (D39, T59).
            (("Flag", "read"), [args, defaults]) => {
                self.flag_read(*args, *defaults, &types[1], span)
            }
            // The keys of a record's fields, for the errors of `Env.load`:
            // of the `'a` of a `result<'a, _>`.
            (("Env", "keysOf"), [_]) => {
                let read = match self.cx.unfold(&types[0]) {
                    Type::Con(TyCon::Result, args) => args[0].clone(),
                    other => other,
                };
                self.field_keys(&read, span)
            }
            // Conversions are single instructions (§2).
            (("Int", "toFloat"), [n]) => self.let_(stored, Value::IntToFloat(*n)),
            // A `char` is its code point; `Json.charOf` is only given valid
            // ones (T60).
            (("Json", "codeOf" | "charOf" | "unsignedOf"), [value]) => {
                self.let_(stored, Value::IntToInt(*value))
            }
            // A value whose type is a plain one is written and read without
            // a node (`lib/core/Json.hex`): which kind of node it would be,
            // and -1 for the other types, whose two others never run.
            (("Json", "plainKind"), [_]) => {
                let kind = match &types[0] {
                    Type::Con(_, args) => args.first().and_then(plain_kind),
                    _ => None,
                };
                self.let_(stored, Value::Const(Const::Int(kind.unwrap_or(-1))))
            }
            (("Json", "putPlain"), [text, value]) => {
                let symbol = match plain_kind(&types[1]) {
                    Some(1) => "hex_json_append_bool",
                    Some(2) => "hex_json_append_int",
                    Some(3) => "hex_json_append_float",
                    Some(4) => "hex_json_append_string",
                    _ => return Some(self.let_(stored, Value::Const(empty_of(stored)))),
                };
                self.let_(stored, Value::Runtime(symbol, vec![*text, *value]))
            }
            (("Json", "plainAt"), [tape, text, at]) => {
                let kind = plain_kind(ret);
                match kind {
                    Some(4) => self.let_(
                        stored,
                        Value::Runtime("hex_json_piece", vec![*tape, *text, *at]),
                    ),
                    Some(1..=3) => {
                        let int = Ty::Int {
                            bits: 64,
                            signed: true,
                        };
                        let here = self.cx.loc(span);
                        let one = self.let_(int, Value::Const(Const::Int(1)));
                        let at = self.let_(int, Value::Arith(ArithOp::WrappingAdd, *at, one, here));
                        let word = self.let_(int, Value::Element(*tape, at));
                        match kind {
                            Some(2) => word,
                            Some(3) => {
                                self.let_(stored, Value::Runtime("hex_json_float", vec![word]))
                            }
                            _ => {
                                let zero = self.let_(int, Value::Const(Const::Int(0)));
                                self.let_(stored, Value::Compare(CmpOp::Ne, word, zero))
                            }
                        }
                    }
                    _ => self.let_(stored, Value::Const(empty_of(stored))),
                }
            }
            // `Char.fromCodePoint` checks the number first.
            (("Char", "codePoint" | "unchecked"), [value]) => {
                self.let_(stored, Value::IntToInt(*value))
            }
            // Any value with Show, as text (D12).
            (("Console", "log" | "error"), [value]) => {
                let symbol = if name == "log" {
                    "hex_console_log_string"
                } else {
                    "hex_console_error_string"
                };
                let text = self.show(*value, &types[0], span)?;
                self.let_(stored, Value::Runtime(symbol, vec![text]))
            }
            // The empty value `Map` writes over a removed key or value
            // (D316, T263): a `None` for what is stored as an object,
            // which counting skips, and zero otherwise. `Map.hex` never
            // reads it back.
            // A record an array stores flat is one of zeros.
            (("Map", "blank"), []) => match self.cx.element(ret, span).flat {
                Some(flat) => self.zeros(&flat),
                None => self.let_(stored, Value::Const(empty_of(stored))),
            },
            (("Array", "length"), [array]) => self.let_(stored, Value::Length(*array)),
            // The element, panicking when `index` is outside (D343). Lowered
            // here, at the call, so a bounds check that cannot fail is
            // removed like `xs[i]` used to be (T203).
            (("Array", "unsafeGet"), [array, index]) => {
                self.check_bounds(*array, *index, span);
                let kept = self.cx.element(ret, span);
                self.element(*array, *index, &kept)
            }
            (("Bytes", "length"), [bytes]) => self.let_(stored, Value::Length(*bytes)),
            // Any error as an `Error.t` (D16), for `Error.context`.
            (("Error", "from"), [error]) => self.as_error_value(*error, &types[0], span),
            // The bytes from `start` to `end`, read as JS does (D92).
            // A bound that cuts a character is the `None` of
            // `option<string>` (D344): the runtime value already is that
            // `option`, since `Some` of a string is the string (D132).
            (("String", "slice"), [text, start, end]) => self.let_(
                stored,
                Value::Runtime("hex_string_slice", vec![*text, *start, *end]),
            ),
            // The same bytes. Panics here, at the call, when a bound cuts
            // a character (D13, D344).
            (("String", "unsafeSlice"), [text, start, end]) => {
                // One call (T254): a slice that cuts a character comes
                // back as the `None` of an `option<string>`, which no
                // string is, and the message comes from a second call.
                let args = vec![*text, *start, *end];
                let slice = self.let_(Ty::Obj, Value::Runtime("hex_string_slice", args.clone()));
                let tag = self.let_(
                    Ty::Int {
                        bits: 32,
                        signed: true,
                    },
                    Value::Bare(slice, hex_runtime::object::BARE_NONE),
                );
                let zero = self.let_(
                    Ty::Int {
                        bits: 32,
                        signed: true,
                    },
                    Value::Const(Const::Int(0)),
                );
                let refused = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, zero));
                let at = self.cx.loc(span);
                let (refused_body, _) = self.nested(|s| {
                    let message = Value::Runtime("hex_string_slice_message", args.clone());
                    let message = s.let_(Ty::Obj, message);
                    s.leave(Stmt::Panic(message, at));
                });
                self.push(Stmt::If {
                    cond: refused,
                    then: refused_body,
                    else_: Vec::new(),
                });
                slice
            }
            // `Task.scope` and its tasks (T68): the runtime calls the closure
            // through a function of the C convention.
            (("Task", "runScope"), [closure]) => {
                let call = self.cx.closure_caller(true);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_task_scope", vec![*closure, call]),
                )
            }
            (("Task", name @ ("spawnRaw" | "startRaw")), [scope, closure]) => {
                let symbol = match name {
                    "spawnRaw" => "hex_task_spawn",
                    _ => "hex_task_start",
                };
                let call = self.cx.closure_caller(false);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(stored, Value::Runtime(symbol, vec![*scope, *closure, call]))
            }
            (("Task", "awaitRaw"), [scope, index]) => self.let_(
                Ty::Obj,
                Value::Runtime("hex_task_await", vec![*scope, *index]),
            ),
            (("Task", "runTimed"), [closure, ms]) => {
                let call = self.cx.closure_caller(false);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_task_timeout", vec![*closure, call, *ms]),
                )
            }
            (("Task", name @ ("runCaught" | "runSteady")), [closure]) => {
                let symbol = match name {
                    "runCaught" => "hex_task_isolate",
                    _ => "hex_task_steady",
                };
                let call = self.cx.closure_caller(false);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(Ty::Obj, Value::Runtime(symbol, vec![*closure, call]))
            }
            (("Task", "sleepRaw"), [ms]) => {
                self.let_(Ty::Bool, Value::Runtime("hex_task_sleep", vec![*ms]))
            }
            (("Task", "panicked"), []) => {
                self.let_(Ty::Bool, Value::Runtime("hex_task_panicked", Vec::new()))
            }
            (("Task", "panicMessage"), []) => self.let_(
                Ty::Obj,
                Value::Runtime("hex_task_panic_message", Vec::new()),
            ),
            (("Task", "panicText"), []) => {
                self.let_(Ty::Obj, Value::Runtime("hex_task_panic_text", Vec::new()))
            }
            (("Task", "panicAgain"), [message, text]) => {
                let args = vec![*message, *text];
                self.let_(Ty::Unit, Value::Runtime("hex_task_panic_again", args))
            }
            // `Shared` (T70): the cell keeps an object, or the bits of
            // anything else as one word.
            (("Shared", "make"), [value]) => {
                let ty = self.cx.ty(&types[0], span);
                let (symbol, word) = match self.shared_kind(ty) {
                    SharedKind::Object => ("hex_shared_make_object", *value),
                    SharedKind::Packed => ("hex_shared_make_object", self.packed(*value)),
                    SharedKind::Float => ("hex_shared_make_float", *value),
                    SharedKind::Word => ("hex_shared_make_word", self.as_word(*value, ty)),
                };
                self.let_(Ty::Obj, Value::Runtime(symbol, vec![word]))
            }
            (("Shared", "get"), [cell]) => match self.shared_kind(stored) {
                SharedKind::Object => self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_shared_get_object", vec![*cell]),
                ),
                SharedKind::Packed => {
                    let object = self.let_(
                        Ty::Obj,
                        Value::Runtime("hex_shared_get_object", vec![*cell]),
                    );
                    self.let_(stored, Value::Field(object, 0))
                }
                SharedKind::Float => {
                    self.let_(Ty::F64, Value::Runtime("hex_shared_get_float", vec![*cell]))
                }
                SharedKind::Word if stored == Ty::Unit => {
                    self.let_(Ty::Unit, Value::Const(Const::Unit))
                }
                SharedKind::Word => {
                    let word = self.let_(I64, Value::Runtime("hex_shared_get_word", vec![*cell]));
                    if stored == I64 {
                        word
                    } else {
                        self.let_(stored, Value::IntToInt(word))
                    }
                }
            },
            (("Shared", "lock"), [cell]) => {
                self.let_(Ty::Obj, Value::Runtime("hex_shared_lock", vec![*cell]))
            }
            (("Shared", "put"), [guard, value]) => {
                let ty = self.cx.ty(&types[1], span);
                let (symbol, word) = match self.shared_kind(ty) {
                    SharedKind::Object => ("hex_shared_put_object", *value),
                    SharedKind::Packed => ("hex_shared_put_object", self.packed(*value)),
                    SharedKind::Float => ("hex_shared_put_float", *value),
                    SharedKind::Word => ("hex_shared_put_word", self.as_word(*value, ty)),
                };
                self.let_(Ty::Unit, Value::Runtime(symbol, vec![*guard, word]))
            }
            // `Fs.withMemory` (T77): the runtime runs the closure with the
            // memory as its files.
            (("Fs", "memoryRun"), [memory, closure]) => {
                let call = self.cx.closure_caller(false);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_fs_memory_run", vec![*memory, *closure, call]),
                )
            }
            // `Process.withMock` (T161): the same, with mock programs.
            (("Process", "mockRun"), [mock, closure]) => {
                let call = self.cx.closure_caller(false);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_process_mock_run", vec![*mock, *closure, call]),
                )
            }
            // `Time.withFixed`, `Env.withVars` and `Log.collect` (T162): the
            // same, with a frozen clock, fixed variables or a collector.
            (
                ("Time", "fixedRun") | ("Env", "varsRun") | ("Log", "collectRun"),
                [with, closure],
            ) => {
                let symbol = match module {
                    "Time" => "hex_time_fixed_run",
                    "Env" => "hex_env_vars_run",
                    _ => "hex_log_collect_run",
                };
                let call = self.cx.closure_caller(false);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(Ty::Obj, Value::Runtime(symbol, vec![*with, *closure, call]))
            }
            // `Sql.rows` (T132): `Sql.rowsWith` with the row type's reader.
            (("Sql", "rows"), [rs]) => self.sql_rows(*rs, ret, span)?,
            // `Http.withMock` (T125): the same, with a mock answering.
            (("Http", "mockRun"), [mock, closure]) => {
                let call = self.cx.closure_caller(false);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_http_mock_run", vec![*mock, *closure, call]),
                )
            }
            // A WebSocket's session (T214): the runtime runs the closure
            // once the request is done and its arena freed.
            (("Http", "wsLater"), [raw, closure]) => {
                let call = self.cx.closure_caller(false);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Unit,
                    Value::Runtime("hex_http_later", vec![*raw, *closure, call]),
                )
            }
            // `Crypto.withSeed` (T121): the same, with a seeded generator.
            (("Crypto", "seededRun"), [seeded, closure]) => {
                let call = self.cx.closure_caller(false);
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_crypto_seeded_run", vec![*seeded, *closure, call]),
                )
            }
            // `Test` (T76): the checks get the place of their call.
            (("Test", "equal"), [got, want]) => {
                let at = self.call_place(span);
                let check = Type::Fun(
                    vec![
                        Param::positional(types[0].clone()),
                        Param::positional(types[0].clone()),
                        Param::positional(Type::con(TyCon::String)),
                    ],
                    Box::new(Type::unit()),
                );
                let func = self.cx.stdlib_instance("Test", "check", &check, span)?;
                self.let_(Ty::Unit, Value::Call(func, vec![*got, *want, at]))
            }
            (("Test", "error" | "fatal"), [message]) => {
                let at = self.call_place(span);
                let fatal = Const::Bool(name == "fatal");
                let fatal = self.let_(Ty::Bool, Value::Const(fatal));
                let fail = Type::Fun(
                    vec![
                        Param::positional(Type::con(TyCon::String)),
                        Param::positional(Type::con(TyCon::String)),
                        Param::positional(Type::bool()),
                    ],
                    Box::new(Type::unit()),
                );
                let func = self.cx.stdlib_instance("Test", "failAt", &fail, span)?;
                self.let_(Ty::Unit, Value::Call(func, vec![*message, at, fatal]))
            }
            (("Test", "golden"), [name, output]) => {
                let at = self.call_place(span);
                let check = Type::Fun(
                    vec![
                        Param::positional(Type::con(TyCon::String)),
                        Param::positional(Type::con(TyCon::String)),
                        Param::positional(Type::con(TyCon::String)),
                    ],
                    Box::new(Type::unit()),
                );
                let func = self.cx.stdlib_instance("Test", "goldenAt", &check, span)?;
                self.let_(Ty::Unit, Value::Call(func, vec![*name, *output, at]))
            }
            // `PageTest` (T421, D333 (i)): what can fail gets the place of
            // its call, as `Test.equal` does. The bodiless `PageTest.x` is
            // `PageTest.xAt`, with the place after the arguments.
            (("PageTest", _), _) => {
                let at = self.call_place(span);
                let mut params: Vec<Param> = types.iter().cloned().map(Param::positional).collect();
                params.push(Param::positional(Type::con(TyCon::String)));
                let with_place = Type::Fun(params, Box::new(ret.clone()));
                let func =
                    self.cx
                        .stdlib_instance("PageTest", &format!("{name}At"), &with_place, span)?;
                let mut args = args.to_vec();
                args.push(at);
                self.let_(stored, Value::Call(func, args))
            }
            // As a part of a larger value shows, so that a string is seen
            // to be one, by its own `Show` or `<hidden>` if its type is so.
            (("Test", "shown"), [value]) => match self.cx.unfold(&types[0]) {
                Type::Con(TyCon::String | TyCon::Char, _) => {
                    let buf = self.let_(Ty::Obj, Value::Runtime("hex_buf_new", Vec::new()));
                    self.show_into(*value, &types[0], buf, span);
                    self.let_(Ty::Obj, Value::Runtime("hex_buf_finish", vec![buf]))
                }
                _ => self.show(*value, &types[0], span)?,
            },
            (("Test", "runRaw"), [name, closure]) => {
                let call = self.cx.unit_caller();
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Bool,
                    Value::Runtime("hex_test_run", vec![*name, *closure, call]),
                )
            }
            (("Fuzz", "addRaw"), [name, schema, dir, arity, closure]) => {
                let call = self.cx.object_caller();
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Unit,
                    Value::Runtime(
                        "hex_test_add_fuzz",
                        vec![*name, *schema, *dir, *arity, *closure, call],
                    ),
                )
            }
            (("Test", "add"), [name, closure]) => {
                let call = self.cx.unit_caller();
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    Ty::Unit,
                    Value::Runtime("hex_test_add", vec![*name, *closure, call]),
                )
            }
            // `Http.serve` (T74): the runtime calls the closure with each
            // raw request, through a function of the C convention.
            (("Http", "serveRaw"), [port, closure]) => {
                let call = self.cx.object_caller();
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    I64,
                    Value::Runtime("hex_http_serve", vec![*port, *closure, call]),
                )
            }
            // `Http.serveLocal`, for `hex verify --play`: the same, on
            // 127.0.0.1, with the line written once it listens.
            (("Http", "serveLocalRaw"), [port, announce, closure]) => {
                let call = self.cx.object_caller();
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    I64,
                    Value::Runtime(
                        "hex_http_serve_local",
                        vec![*port, *announce, *closure, call],
                    ),
                )
            }
            // `Http.serve(~tls)` (T123): the same, over TLS.
            (("Http", "serveTlsRaw"), [port, context, closure]) => {
                let call = self.cx.object_caller();
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    I64,
                    Value::Runtime("hex_http_serve_tls", vec![*port, *context, *closure, call]),
                )
            }
            // `Net.serve` (T119): the runtime calls the closure with each
            // connection, on a task of its own.
            (("Net", "serveRaw"), [server, closure]) => {
                let call = self.cx.object_caller();
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    I64,
                    Value::Runtime("hex_net_serve", vec![*server, *closure, call]),
                )
            }
            // `Tls.serve` (T122): the same, after each handshake.
            (("Tls", "serveRaw"), [server, context, closure]) => {
                let call = self.cx.object_caller();
                let call = self.let_(U64, Value::FuncAddr(call));
                self.let_(
                    I64,
                    Value::Runtime("hex_tls_serve", vec![*server, *context, *closure, call]),
                )
            }
            // How long ago a `Time.t` was, by its monotonic clock, its first
            // field (T72).
            (("Time", "since"), [start]) => {
                let then = self.field(*start, Some(0), I64);
                let now = self.let_(I64, Value::Runtime("hex_time_mono", Vec::new()));
                let at = self.cx.loc(span);
                self.let_(I64, Value::Arith(ArithOp::Sub, now, then, at))
            }
            // `Channel` (T71): its queue keeps values as a `Shared` cell does.
            (("Channel", "make"), [room]) => {
                let Type::Con(_, args) = ret else {
                    return None;
                };
                let ty = self.cx.ty(args.first()?, span);
                let objects = matches!(
                    self.shared_kind(ty),
                    SharedKind::Object | SharedKind::Packed
                );
                let objects = self.let_(Ty::Bool, Value::Const(Const::Bool(objects)));
                self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_channel_open", vec![*room, objects]),
                )
            }
            (("Channel", "receiverOf"), [sender]) => self.let_(
                Ty::Obj,
                Value::Runtime("hex_channel_receiver", vec![*sender]),
            ),
            (("Channel", "put"), [sender, value]) => {
                let ty = self.cx.ty(&types[1], span);
                let (symbol, word) = match self.shared_kind(ty) {
                    SharedKind::Object => ("hex_channel_send_object", *value),
                    SharedKind::Packed => ("hex_channel_send_object", self.packed(*value)),
                    SharedKind::Float => ("hex_channel_send_float", *value),
                    SharedKind::Word => ("hex_channel_send_word", self.as_word(*value, ty)),
                };
                self.let_(Ty::Bool, Value::Runtime(symbol, vec![*sender, word]))
            }
            // `trySend` (T193, D99): the same, never waiting.
            (("Channel", "offer"), [sender, value]) => {
                let ty = self.cx.ty(&types[1], span);
                let (symbol, word) = match self.shared_kind(ty) {
                    SharedKind::Object => ("hex_channel_try_send_object", *value),
                    SharedKind::Packed => ("hex_channel_try_send_object", self.packed(*value)),
                    SharedKind::Float => ("hex_channel_try_send_float", *value),
                    SharedKind::Word => ("hex_channel_try_send_word", self.as_word(*value, ty)),
                };
                self.let_(I64, Value::Runtime(symbol, vec![*sender, word]))
            }
            (("Channel", name @ ("take" | "borrowed")), [receiver]) => {
                let waits = name == "take";
                match self.shared_kind(stored) {
                    SharedKind::Object => {
                        let symbol = if waits {
                            "hex_channel_take_object"
                        } else {
                            "hex_channel_borrow_object"
                        };
                        self.let_(Ty::Obj, Value::Runtime(symbol, vec![*receiver]))
                    }
                    SharedKind::Packed => self.take_packed(*receiver, stored, waits),
                    SharedKind::Float => {
                        let symbol = if waits {
                            "hex_channel_take_float"
                        } else {
                            "hex_channel_borrow_float"
                        };
                        self.let_(Ty::F64, Value::Runtime(symbol, vec![*receiver]))
                    }
                    SharedKind::Word => {
                        let symbol = if waits {
                            "hex_channel_take_word"
                        } else {
                            "hex_channel_borrow_word"
                        };
                        let word = self.let_(I64, Value::Runtime(symbol, vec![*receiver]));
                        match stored {
                            I64 => word,
                            Ty::Unit => self.let_(Ty::Unit, Value::Const(Const::Unit)),
                            _ => self.let_(stored, Value::IntToInt(word)),
                        }
                    }
                }
            }
            // A value lent, and taken back (`Sql.Pool`).
            (("Channel", "lendTo"), [sender, value]) => {
                let ty = self.cx.ty(&types[1], span);
                let args = vec![*sender, *value];
                match self.shared_kind(ty) {
                    SharedKind::Object => {
                        self.let_(ty, Value::Runtime("hex_channel_lend_object", args))
                    }
                    SharedKind::Float => {
                        self.let_(ty, Value::Runtime("hex_channel_lend_float", args))
                    }
                    SharedKind::Word => {
                        let word = self.as_word(*value, ty);
                        let args = vec![*sender, word];
                        self.let_(I64, Value::Runtime("hex_channel_lend_word", args));
                        *value
                    }
                    // Another object each time it is packed: counted only.
                    SharedKind::Packed => {
                        let args = vec![*sender, self.packed(*value)];
                        self.let_(Ty::Obj, Value::Runtime("hex_channel_lend_object", args));
                        *value
                    }
                }
            }
            (("Channel", "back"), [sender, keep, value]) => {
                let ty = self.cx.ty(&types[2], span);
                let (symbol, word) = match self.shared_kind(ty) {
                    SharedKind::Object => ("hex_channel_give_object", *value),
                    SharedKind::Packed => ("hex_channel_give_object", self.packed(*value)),
                    SharedKind::Float => ("hex_channel_give_float", *value),
                    SharedKind::Word => ("hex_channel_give_word", self.as_word(*value, ty)),
                };
                self.let_(Ty::Bool, Value::Runtime(symbol, vec![*sender, *keep, word]))
            }
            (("Channel", "status"), []) => {
                self.let_(I64, Value::Runtime("hex_channel_status", Vec::new()))
            }
            // Whether the lock a guard was made for is the task's own (R21).
            (("Shared", "reentered"), [guard]) => self.let_(
                Ty::Bool,
                Value::Runtime("hex_shared_reentered", vec![*guard]),
            ),
            // Whether the guard of `Shared.lock` holds the lock: not when the
            // task was cancelled or holds it already.
            (("Shared", "holds"), [guard]) => {
                self.let_(Ty::Bool, Value::Runtime("hex_shared_holds", vec![*guard]))
            }
            // The closure of `Shared.modify`, which the compiler made give
            // back its parameter (D56): the same object.
            (("Shared", "givesBack"), [closure]) => *closure,
            (
                (
                    "Fs" | "Net" | "Dns" | "Dgram" | "Tls" | "Http" | "Process" | "Sqlite",
                    "cancelled",
                ),
                [],
            ) => self.let_(Ty::Bool, Value::Runtime("hex_task_cancelled", Vec::new())),
            // The panic the runtime recorded for the scope (T68), or the
            // task's cancellation (T69).
            (
                ("Task", "rethrow")
                | ("Fs" | "Crypto" | "Http" | "Process" | "Time" | "Env" | "Log", "unwind"),
                [],
            )
            | (
                (
                    "Fs" | "Shared" | "Channel" | "Test" | "Net" | "Dns" | "Dgram" | "Tls" | "Http"
                    | "Process" | "Sqlite",
                    "stop",
                ),
                [],
            ) => {
                let left = self.leave(Stmt::Unwind);
                self.vars[left.0 as usize] = stored;
                left
            }
            // An empty array with room for `n` elements, for the stdlib.
            (("Array", "withCapacity") | ("Json", "roomFor"), [n]) => {
                let element = self.cx.element_type(ret)?;
                let kept = self.cx.element(&element, span);
                let (size, objects) = self.element_layout(&kept);
                self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_array_with_capacity", vec![*n, size, objects]),
                )
            }
            // A copy of part of an array, or of two, in one step (T248).
            (("Array", "copyRange"), [_, _, _]) | (("Array", "joined"), [_, _]) => {
                let element = self.cx.element_type(ret)?;
                let kept = self.cx.element(&element, span);
                let (size, objects) = self.element_layout(&kept);
                let symbol = if name == "joined" {
                    "hex_array_concat"
                } else {
                    "hex_array_copy_range"
                };
                let mut args = args.to_vec();
                args.extend([size, objects]);
                self.let_(Ty::Obj, Value::Runtime(symbol, args))
            }
            _ => {
                let (_, _, symbol) = RUNTIME
                    .iter()
                    .find(|(m, n, _)| (*m, *n) == (module, name))?;
                let value = self.let_(stored, Value::Runtime(symbol, args.to_vec()));
                if symbol.starts_with("hex_export_") {
                    // Written with `hex-ffi` (`Sqlite`, T226): a Rust panic
                    // was caught at the boundary and recorded, as in a
                    // `[native]` crate. Unwind this task (T110).
                    let failed = self.let_(Ty::Bool, Value::Runtime("hex_native_failed", vec![]));
                    let (then, _) = self.nested(|s| {
                        s.leave(Stmt::Unwind);
                    });
                    self.push(Stmt::If {
                        cond: failed,
                        then,
                        else_: Vec::new(),
                    });
                }
                value
            }
        })
    }

    /// `panic` used as a value, as in `r->Result.mapError(panic)`: a
    /// closure that panics with the message it gets. The panic is where
    /// `panic` is named, so each use has its own code.
    pub(super) fn panic_value(&mut self, expr: &Expr) -> VarId {
        let at = self.cx.loc(expr.span);
        self.code_value(expr, "panic.value", |inner, params, _| {
            inner.leave(Stmt::Panic(params[0], at));
        })
    }

    /// A function of a native crate used as a value, as in
    /// `titles->Array.map(Native.slugify)`.
    pub(super) fn native_value(&mut self, expr: &Expr, symbol: &'static str) -> VarId {
        self.code_value(expr, symbol, |inner, params, ret| {
            let result = inner.native_call(symbol, params.to_vec(), ret);
            inner.leave(Stmt::Return(result));
        })
    }

    /// The closure, with nothing in it, of a function named at `expr` that
    /// has no code of its own: `body` writes it, from the parameters and
    /// the type of the result.
    fn code_value(
        &mut self,
        expr: &Expr,
        name: &str,
        body: impl FnOnce(&mut Builder, &[VarId], Ty),
    ) -> VarId {
        let Type::Fun(params, ret) = self.cx.unfold(&self.type_at(expr.span)) else {
            return self.unit();
        };
        let types = self.cx.param_tys(&params, expr.span);
        // What `panic` gives nothing else may have decided.
        let ret = match *ret {
            Type::Var(_) => Ty::Unit,
            ret => self.cx.ty(&ret, expr.span),
        };
        let mut inner = Builder::new(self.cx, name.to_string(), self.subst.clone());
        inner.file = self.file;
        let mut params = vec![inner.var(Ty::Obj)];
        params.extend(types.iter().map(|ty| inner.var(*ty)));
        body(&mut inner, &params[1..], ret);
        let (vars, body, boxes) = inner.into_parts_and_boxes();
        let code = self.cx.add(Function {
            name: name.to_string(),
            export: None,
            conv: Conv::Hex,
            params,
            ret,
            vars,
            body,
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes,
        });
        let address = self.let_(U64, Value::FuncAddr(code));
        self.construct_fields(0, vec![address])
    }

    /// The bodiless stdlib declaration `id` used as a value at `expr`: a
    /// constant, or a closure whose code lowers it on its parameters.
    pub(super) fn intrinsic_value(&mut self, expr: &Expr, id: DefId) -> VarId {
        let def = self.cx.res.def(id);
        let module = self.cx.res.file_modules[def.file as usize].clone();
        let name = def.name.clone();
        let shown = if module.is_empty() {
            format!("`{name}`")
        } else {
            format!("`{module}.{name}`")
        };
        if let Some((_, _, value)) = CONSTANTS
            .iter()
            .find(|(m, n, _)| (*m, *n) == (module.as_str(), name.as_str()))
        {
            let ty = if module == "F32" { Ty::F32 } else { Ty::F64 };
            return self.let_(ty, Value::Const(Const::Float(*value)));
        }
        let used = self.type_at(expr.span);
        let Type::Fun(params, ret) = self.cx.unfold(&used) else {
            self.cx.unsupported(&shown, "T47–T50", expr.span);
            return self.unit();
        };
        if self.cx.res.inout.contains_key(&id) {
            // It changes its caller's variable, which a value cannot do.
            self.cx.unsupported(
                &format!("{shown} as a value"),
                "a later milestone",
                expr.span,
            );
            return self.unit();
        }
        // An operator of a built-in trait: as a call here would take it
        // ([`Builder::as_written`]), so other code has a closure of its own.
        let written = match self.cx.unfold(&self.cx.expr_type(expr.span)) {
            Type::Fun(params, _) => params.into_iter().next().map(|p| p.ty),
            _ => None,
        };
        let seen = (written.as_ref()).map(|ty| self.as_written(ty, |s, ty| s.seen(ty)));
        // And by its place, which a panic in it names.
        let key = format!("intrinsic {} {used:?} {seen:?} {:?}", id.0, expr.span);
        let code = match self.cx.wrappers.get(&key) {
            Some(code) => *code,
            None => {
                let mut types: Vec<Type> = params.into_iter().map(|p| p.ty).collect();
                let stored: Vec<Ty> = types.iter().map(|t| self.cx.ty(t, expr.span)).collect();
                let ret_stored = self.cx.ty(&ret, expr.span);
                let label = format!("{}.value", shown.trim_matches('`'));
                let code = self.cx.add(Function {
                    name: label.clone(),
                    export: None,
                    conv: Conv::Hex,
                    params: Vec::new(),
                    ret: ret_stored,
                    vars: Vec::new(),
                    body: Vec::new(),
                    entry_cleanup: Vec::new(),
                    parts: Vec::new(),
                    borrowed: Vec::new(),
                    boxes: Vec::new(),
                });
                self.cx.wrappers.insert(key, code);
                let mut inner = Builder::new(self.cx, label, self.subst.clone());
                inner.file = self.file;
                let mut params = vec![inner.var(Ty::Obj)];
                params.extend(stored.iter().map(|t| inner.var(*t)));
                let written = written.unwrap_or(Type::Error);
                let lowered = inner.as_written(&written, |s, ty| {
                    if let Some(first) = types.first_mut() {
                        *first = ty.clone();
                    }
                    s.intrinsic((&module, &name), &params[1..], &types, &ret, expr.span)
                });
                match lowered {
                    Some(result) => {
                        inner.leave(Stmt::Return(result));
                    }
                    None => {
                        inner.cx.unsupported(&shown, "T47–T50", expr.span);
                        inner.leave(Stmt::Unreachable);
                    }
                }
                let (vars, body) = inner.into_parts();
                let target = &mut self.cx.program.functions[code.0 as usize];
                target.params = params;
                target.vars = vars;
                target.body = body;
                code
            }
        };
        let address = self.let_(U64, Value::FuncAddr(code));
        self.construct_fields(0, vec![address])
    }
}

impl super::Lowerer<'_> {
    /// The function of the C convention through which the runtime calls a
    /// closure that returns an object: `() => outcome<'a>` for a task, or
    /// `Task.scope => outcome<'a>` with `scope` (T68). It takes over the
    /// closure.
    /// A function of the C convention that calls the `() => unit` closure
    /// it gets (T76).
    pub(super) fn unit_caller(&mut self) -> crate::ir::FuncId {
        let key = "unit caller".to_string();
        if let Some(code) = self.wrappers.get(&key) {
            return *code;
        }
        let (closure, result) = (VarId(0), VarId(1));
        let code = self.add(Function {
            name: key.clone(),
            export: None,
            conv: Conv::C,
            params: vec![closure],
            ret: Ty::Unit,
            vars: vec![Ty::Obj, Ty::Unit],
            body: vec![
                Stmt::Let(result, Value::CallClosure(closure, Vec::new())),
                Stmt::Return(result),
            ],
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.wrappers.insert(key, code);
        code
    }

    /// A function of the C convention that calls the closure it gets with
    /// the object it gets, for a closure `'a => unit` the runtime runs
    /// (T74).
    pub(super) fn object_caller(&mut self) -> crate::ir::FuncId {
        let key = "object caller".to_string();
        if let Some(code) = self.wrappers.get(&key) {
            return *code;
        }
        let (closure, arg, result) = (VarId(0), VarId(1), VarId(2));
        let code = self.add(Function {
            name: key.clone(),
            export: None,
            conv: Conv::C,
            params: vec![closure, arg],
            ret: Ty::Unit,
            vars: vec![Ty::Obj, Ty::Obj, Ty::Unit],
            body: vec![
                Stmt::Let(result, Value::CallClosure(closure, vec![arg])),
                Stmt::Return(result),
            ],
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.wrappers.insert(key, code);
        code
    }

    pub(super) fn closure_caller(&mut self, scope: bool) -> crate::ir::FuncId {
        let key = format!("closure caller {scope}");
        if let Some(code) = self.wrappers.get(&key) {
            return *code;
        }
        let closure = VarId(0);
        let mut vars = vec![Ty::Obj];
        let mut args = Vec::new();
        if scope {
            vars.push(U64);
            args.push(VarId(1));
        }
        let result = VarId(vars.len() as u32);
        vars.push(Ty::Obj);
        let mut params = vec![closure];
        params.extend(&args);
        let code = self.add(Function {
            name: if scope { "scope caller" } else { "task caller" }.to_string(),
            export: None,
            conv: Conv::C,
            params,
            ret: Ty::Obj,
            vars,
            body: vec![
                Stmt::Let(result, Value::CallClosure(closure, args)),
                Stmt::Return(result),
            ],
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.wrappers.insert(key, code);
        code
    }
}

impl Builder<'_, '_> {
    /// The place of `span` as a string, `src/x.test.hex:3:5`, as a panic
    /// shows it (T76).
    /// A line of an example in a doc comment, which is an expression
    /// (stdlib §7, D114): one that is a `bool` must be `true`, or the
    /// example fails at this line, which is shown. `a == b` shows both
    /// values, as `Test.equal` does. A line of another type only runs.
    pub(super) fn doc_line(&mut self, line: &Expr) {
        let span = line.span;
        let string = Type::con(TyCon::String);
        let shown = self.cx.file_of(span).slice(span);
        let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
        let text = |b: &mut Self| {
            let id = b.cx.string(&shown);
            b.let_(Ty::Obj, Value::Const(Const::Str(id)))
        };
        if let ExprKind::Binary {
            op: BinaryOp::Eq,
            lhs,
            rhs,
            ..
        } = &line.kind
        {
            let ty = self.type_at(lhs.span);
            let (got, want) = (self.expr(lhs), self.expr(rhs));
            let check = Type::Fun(
                vec![
                    Param::positional(ty.clone()),
                    Param::positional(ty),
                    Param::positional(string.clone()),
                    Param::positional(string),
                ],
                Box::new(Type::unit()),
            );
            if let Some(func) = self
                .cx
                .stdlib_instance("Test", "exampleEqual", &check, span)
            {
                let (shown, at) = (text(self), self.call_place(span));
                self.let_(Ty::Unit, Value::Call(func, vec![got, want, shown, at]));
            }
            return;
        }
        let ty = self.type_at(span);
        let value = self.expr(line);
        if !matches!(self.cx.unfold(&ty), Type::Con(TyCon::Bool, _)) {
            return;
        }
        let check = Type::Fun(
            vec![
                Param::positional(Type::bool()),
                Param::positional(string.clone()),
                Param::positional(string),
            ],
            Box::new(Type::unit()),
        );
        if let Some(func) = self.cx.stdlib_instance("Test", "exampleTrue", &check, span) {
            let (shown, at) = (text(self), self.call_place(span));
            self.let_(Ty::Unit, Value::Call(func, vec![value, shown, at]));
        }
    }

    pub(super) fn call_place(&mut self, span: Span) -> VarId {
        let text = self.cx.place_text(span);
        let id = self.cx.string(&text);
        self.let_(Ty::Obj, Value::Const(Const::Str(id)))
    }

    /// How a `Shared` cell keeps values stored as `ty`.
    fn shared_kind(&self, ty: Ty) -> SharedKind {
        match ty {
            Ty::Obj => SharedKind::Object,
            Ty::F64 => SharedKind::Float,
            Ty::F32 | Ty::Int { bits: 128, .. } => SharedKind::Packed,
            _ => SharedKind::Word,
        }
    }

    /// `value` in an object of its own ([`SharedKind::Packed`]).
    fn packed(&mut self, value: VarId) -> VarId {
        self.construct_fields(0, vec![value])
    }

    /// The next value of a channel of packed ones, stored as `stored`. When
    /// there is none the runtime gives an object with no field to read, and
    /// this gives zero, which `Channel.receive` does not look at.
    fn take_packed(&mut self, receiver: VarId, stored: Ty, waits: bool) -> VarId {
        let symbol = if waits {
            "hex_channel_take_object"
        } else {
            "hex_channel_borrow_object"
        };
        let object = self.let_(Ty::Obj, Value::Runtime(symbol, vec![receiver]));
        let status = self.let_(I64, Value::Runtime("hex_channel_status", Vec::new()));
        let got = self.let_(I64, Value::Const(Const::Int(0)));
        let cond = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, status, got));
        let value = self.let_(stored, Value::Const(empty_of(stored)));
        let (then, _) = self.nested(|b| {
            let field = b.let_(stored, Value::Field(object, 0));
            b.push(Stmt::Assign(value, field));
        });
        self.push(Stmt::If {
            cond,
            then,
            else_: Vec::new(),
        });
        value
    }

    /// `value`, stored as `ty`, as the `i64` a cell of words keeps.
    fn as_word(&mut self, value: VarId, ty: Ty) -> VarId {
        match ty {
            I64 => value,
            Ty::Unit => self.let_(I64, Value::Const(Const::Int(0))),
            _ => self.let_(I64, Value::IntToInt(value)),
        }
    }
}

/// The kind of `node` in `lib/core/Json.hex` that a `bool`, an `int`, a
/// `float` or a `string` is, by its constructor's number.
fn plain_kind(ty: &Type) -> Option<i128> {
    Some(match ty {
        Type::Con(TyCon::Bool, _) => 1,
        Type::Con(TyCon::Int, _) => 2,
        Type::Con(TyCon::Float, _) => 3,
        Type::Con(TyCon::String, _) => 4,
        _ => return None,
    })
}

/// The empty value of what is stored as `stored`: a `None` for an object,
/// which counting skips, and zero otherwise (D316, T263).
pub(super) fn empty_of(stored: Ty) -> Const {
    match stored {
        Ty::Obj => Const::Int(hex_runtime::object::BARE_NONE.into()),
        Ty::Int { .. } => Const::Int(0),
        Ty::F32 | Ty::F64 => Const::Float(0.0),
        Ty::Bool => Const::Bool(false),
        Ty::Char => Const::Char('\0'),
        Ty::Unit => Const::Unit,
    }
}
