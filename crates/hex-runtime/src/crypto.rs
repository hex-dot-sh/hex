//! `Crypto` (stdlib §6, T121, D85, D95): hashes, HMAC, PBKDF2, AES-256-GCM,
//! Ed25519 and secure random, all through `ring`. The stdlib checks the
//! arguments first (lengths, ranges), so these functions take them as
//! valid.
//!
//! Random bytes come from the system, unless the running code is inside
//! `Crypto.withSeed`: its scope then carries a [`Seeded`] generator, which
//! the tasks it starts share, and which gives the same bytes for the same
//! seed.

use std::cell::Cell;
use std::sync::{Arc, Mutex};

use ring::rand::SecureRandom;
use ring::{aead, digest, hmac, pbkdf2, signature};

use crate::bytes::bytes;
use crate::codec::filled;
use crate::object::Header;

const OK: i64 = 0;
const FAILED: i64 = 1;

/// The length of an AES-GCM nonce, put in front of the sealed data.
const NONCE: usize = 12;

thread_local! {
    /// How the last `open` went, read right after it.
    static LAST: Cell<i64> = const { Cell::new(OK) };
}

/// How the last `hex_crypto_open` went: 0 when it opened, 1 when the key,
/// the additional data or the sealed bytes were wrong.
#[no_mangle]
pub extern "C" fn hex_crypto_status() -> i64 {
    LAST.with(Cell::get)
}

/// The generator of `Crypto.withSeed`: SHA-256 of the seed and a counter,
/// block after block.
pub struct Seeded(Mutex<SeededState>);

struct SeededState {
    seed: i64,
    counter: u64,
    block: [u8; 32],
    used: usize,
}

impl Seeded {
    fn new(seed: i64) -> Seeded {
        Seeded(Mutex::new(SeededState {
            seed,
            counter: 0,
            block: [0; 32],
            used: 32,
        }))
    }

    fn fill(&self, out: &mut [u8]) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for byte in out {
            if state.used == state.block.len() {
                let mut input = [0u8; 16];
                input[..8].copy_from_slice(&state.seed.to_le_bytes());
                input[8..].copy_from_slice(&state.counter.to_le_bytes());
                state
                    .block
                    .copy_from_slice(digest::digest(&digest::SHA256, &input).as_ref());
                state.counter += 1;
                state.used = 0;
            }
            *byte = state.block[state.used];
            state.used += 1;
        }
    }
}

/// Fills `out` with random bytes: seeded inside `Crypto.withSeed`, from
/// the system otherwise.
fn fill(out: &mut [u8]) {
    if let Some(seeded) = crate::scope::context::<Seeded>() {
        seeded.fill(out);
    } else if ring::rand::SystemRandom::new().fill(out).is_err() {
        // The system has no random source; nothing secure can go on.
        crate::panic::panic_message("the system random source failed", None);
    }
}

fn random_u64() -> u64 {
    let mut word = [0u8; 8];
    fill(&mut word);
    u64::from_le_bytes(word)
}

unsafe fn content<'a>(object: *const Header) -> &'a [u8] {
    unsafe { bytes(object) }
}

/// `n` bytes, not fewer than none, that `write` fills where they are: a
/// `bytes` made first (B6), so a length too big to allocate is `out of
/// memory` (D214), where a Rust `Vec` of it aborted the process.
unsafe fn made(n: i64, write: impl FnOnce(&mut [u8])) -> *mut Header {
    let len = n.max(0) as u64;
    unsafe {
        let object = crate::bytes::owning(len, len);
        if len > 0 {
            write(std::slice::from_raw_parts_mut(
                crate::bytes::data(object),
                len as usize,
            ));
        }
        object
    }
}

unsafe fn give(content: &[u8]) -> *mut Header {
    unsafe { filled(content) }
}

/// The SHA-256 (`algorithm` 0) or SHA-512 (1) digest of `data`.
///
/// # Safety
///
/// `data` must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_digest(data: *const Header, algorithm: i64) -> *mut Header {
    let algorithm = if algorithm == 1 {
        &digest::SHA512
    } else {
        &digest::SHA256
    };
    unsafe { give(digest::digest(algorithm, content(data)).as_ref()) }
}

/// The HMAC of `data` under `key`, with SHA-256 (`algorithm` 0) or SHA-512
/// (1).
///
/// # Safety
///
/// Both must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_hmac(
    key: *const Header,
    data: *const Header,
    algorithm: i64,
) -> *mut Header {
    let algorithm = if algorithm == 1 {
        hmac::HMAC_SHA512
    } else {
        hmac::HMAC_SHA256
    };
    let key = hmac::Key::new(algorithm, unsafe { content(key) });
    unsafe { give(hmac::sign(&key, content(data)).as_ref()) }
}

/// `length` bytes of PBKDF2-HMAC-SHA256; `iterations` is from 1 to
/// `u32::MAX` and `length` is not negative.
///
/// # Safety
///
/// Both must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_pbkdf2(
    password: *const Header,
    salt: *const Header,
    iterations: i64,
    length: i64,
) -> *mut Header {
    let iterations = std::num::NonZeroU32::new(iterations.clamp(1, u32::MAX.into()) as u32)
        .unwrap_or(std::num::NonZeroU32::MIN);
    unsafe {
        made(length, |out| {
            pbkdf2::derive(
                pbkdf2::PBKDF2_HMAC_SHA256,
                iterations,
                content(salt),
                content(password),
                out,
            )
        })
    }
}

/// `n` random bytes; `n` is not negative.
#[no_mangle]
pub extern "C" fn hex_crypto_random_bytes(n: i64) -> *mut Header {
    unsafe { made(n, fill) }
}

/// A random integer from `min` up to `max`, not included, each as likely;
/// `min` is below `max`.
#[no_mangle]
pub extern "C" fn hex_crypto_random_int(min: i64, max: i64) -> i64 {
    let range = (i128::from(max) - i128::from(min)) as u128;
    if range == 0 || range > u128::from(u64::MAX) {
        // Every `int` is in range: any word will do.
        return random_u64() as i64;
    }
    let range = range as u64;
    // The words of the last, partial run of `range` are drawn again, so
    // that each value is as likely.
    let limit = u64::MAX - (u64::MAX % range + 1) % range;
    loop {
        let word = random_u64();
        if word <= limit {
            return (i128::from(min) + i128::from(word % range)) as i64;
        }
    }
}

/// A random version 4 UUID, in lowercase, as `crypto.randomUUID()`.
#[no_mangle]
pub extern "C" fn hex_crypto_uuid() -> *mut Header {
    let mut b = [0u8; 16];
    fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let mut text = String::with_capacity(36);
    for (i, byte) in b.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    crate::string::string_of(text.as_bytes())
}

/// Whether `a` and `b` hold the same bytes, in a time that depends only on
/// their lengths; different lengths are not equal.
///
/// # Safety
///
/// Both must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_equal(a: *const Header, b: *const Header) -> bool {
    let (a, b) = unsafe { (content(a), content(b)) };
    if a.len() != b.len() {
        return false;
    }
    let difference = a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y));
    std::hint::black_box(difference) == 0
}

fn aes_key(key: &[u8]) -> aead::LessSafeKey {
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, key)
        .unwrap_or_else(|_| crate::panic::panic_message("an AES-256 key must be 32 bytes", None));
    aead::LessSafeKey::new(key)
}

/// `data` sealed with AES-256-GCM under `key` (32 bytes): a random nonce,
/// then the ciphertext, then the tag.
///
/// # Safety
///
/// All three must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_seal(
    key: *const Header,
    data: *const Header,
    additional: *const Header,
) -> *mut Header {
    let key = aes_key(unsafe { content(key) });
    let mut nonce = [0u8; NONCE];
    fill(&mut nonce);
    let mut out = Vec::with_capacity(NONCE + unsafe { content(data) }.len() + 16);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(unsafe { content(data) });
    let mut sealed = out.split_off(NONCE);
    let aad = aead::Aad::from(unsafe { content(additional) });
    if key
        .seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(nonce), aad, &mut sealed)
        .is_err()
    {
        crate::panic::panic_message("the data is too long for AES-GCM", None);
    }
    out.extend_from_slice(&sealed);
    unsafe { give(&out) }
}

/// What `hex_crypto_seal` sealed, when `key` and `additional` are the same
/// and `sealed` is unchanged; empty bytes with status 1 otherwise.
///
/// # Safety
///
/// All three must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_open(
    key: *const Header,
    sealed: *const Header,
    additional: *const Header,
) -> *mut Header {
    let key = aes_key(unsafe { content(key) });
    let sealed = unsafe { content(sealed) };
    let opened = (sealed.len() >= NONCE + 16)
        .then(|| {
            let (nonce, rest) = sealed.split_at(NONCE);
            let nonce = aead::Nonce::try_assume_unique_for_key(nonce).ok()?;
            let aad = aead::Aad::from(unsafe { content(additional) });
            let mut buffer = rest.to_vec();
            let plain = key.open_in_place(nonce, aad, &mut buffer).ok()?;
            Some(plain.to_vec())
        })
        .flatten();
    LAST.with(|l| l.set(if opened.is_some() { OK } else { FAILED }));
    unsafe { give(&opened.unwrap_or_default()) }
}

fn ed25519(seed: &[u8]) -> signature::Ed25519KeyPair {
    signature::Ed25519KeyPair::from_seed_unchecked(seed).unwrap_or_else(|_| {
        crate::panic::panic_message("an Ed25519 private key must be 32 bytes", None)
    })
}

/// The Ed25519 public key of the private key `seed` (32 bytes).
///
/// # Safety
///
/// `seed` must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_ed25519_public(seed: *const Header) -> *mut Header {
    use signature::KeyPair;
    let pair = ed25519(unsafe { content(seed) });
    unsafe { give(pair.public_key().as_ref()) }
}

/// The Ed25519 signature of `data` under the private key `seed`.
///
/// # Safety
///
/// Both must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_sign(seed: *const Header, data: *const Header) -> *mut Header {
    let pair = ed25519(unsafe { content(seed) });
    unsafe { give(pair.sign(content(data)).as_ref()) }
}

/// Whether `sig` is the Ed25519 signature of `data` under `public`.
///
/// # Safety
///
/// All three must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_verify(
    public: *const Header,
    data: *const Header,
    sig: *const Header,
) -> bool {
    let public = signature::UnparsedPublicKey::new(&signature::ED25519, unsafe { content(public) });
    unsafe { public.verify(content(data), content(sig)).is_ok() }
}

/// A seeded generator, as a Hex object.
#[repr(C)]
struct SeededObject {
    header: Header,
    seeded: *const Seeded,
}

unsafe extern "C" fn drop_seeded(object: *mut Header, mode: u64) {
    if mode == crate::object::RELEASE {
        // SAFETY: the reference `hex_crypto_seeded` gave the object.
        unsafe { drop(Arc::from_raw((*object.cast::<SeededObject>()).seeded)) };
    }
}

/// The generator `Crypto.withSeed(seed, f)` runs `f` with.
#[no_mangle]
pub extern "C" fn hex_crypto_seeded(seed: i64) -> *mut Header {
    let seeded = Arc::new(Seeded::new(seed));
    // SAFETY: the size of a `SeededObject`, whose drop function is
    // `drop_seeded`.
    unsafe {
        let object = crate::object::alloc_heap(
            std::mem::size_of::<SeededObject>() as u64,
            Some(drop_seeded),
        );
        (&raw mut (*object.cast::<SeededObject>()).seeded).write(Arc::into_raw(seeded));
        object
    }
}

/// Runs `closure`, through `call`, with `seeded` as the random source of
/// the running code and the tasks it starts; gives what the closure
/// gives, or `Stopped` when it unwound, after which the stdlib unwinds on.
///
/// # Safety
///
/// `seeded` must be a live seeded object, and `closure` a live closure
/// that `call` runs with no arguments and that gives an object.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_seeded_run(
    seeded: *mut Header,
    closure: *mut Header,
    call: u64,
) -> *mut Header {
    // SAFETY: the compiler gives the address of a function of `Entry`'s
    // convention.
    let call: crate::unwind::Entry =
        unsafe { std::mem::transmute::<u64, crate::unwind::Entry>(call) };
    let generator = unsafe {
        let raw = (*seeded.cast::<SeededObject>()).seeded;
        Arc::increment_strong_count(raw);
        Arc::from_raw(raw)
    };
    let scope = crate::scope::Cancel::with_context(generator);
    // SAFETY: the call takes over a reference to the closure.
    let result = scope.run(|| unsafe {
        crate::object::hex_inc(closure);
        crate::unwind::enter(call, closure as usize, 0)
    });
    match result {
        Some(object) => object as *mut Header,
        None => crate::scope::failed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, live_objects, test_lock};

    fn hex(object: *mut Header) -> String {
        let text = unsafe { content(object) }
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        unsafe { hex_dec(object) };
        text
    }

    fn of(content: &[u8]) -> *mut Header {
        unsafe { give(content) }
    }

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn digests_and_macs_match_the_standard_vectors() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let abc = of(b"abc");
            assert_eq!(
                hex(hex_crypto_digest(abc, 0)),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            );
            assert!(hex(hex_crypto_digest(abc, 1)).starts_with("ddaf35a193617aba"));
            hex_dec(abc);
            // RFC 4231, test case 2.
            let key = of(b"Jefe");
            let data = of(b"what do ya want for nothing?");
            assert_eq!(
                hex(hex_crypto_hmac(key, data, 0)),
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
            );
            hex_dec(key);
            hex_dec(data);
            // RFC 7914, section 11.
            let password = of(b"passwd");
            let salt = of(b"salt");
            assert_eq!(
                hex(hex_crypto_pbkdf2(password, salt, 1, 16)),
                "55ac046e56e3089fec1691c22544b605"
            );
            hex_dec(password);
            hex_dec(salt);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn seals_opens_and_refuses_changes() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let key = of(&[7; 32]);
            let data = of(b"secret");
            let aad = of(b"id=1");
            let sealed = hex_crypto_seal(key, data, aad);
            assert_eq!(content(sealed).len(), NONCE + 6 + 16);
            let opened = hex_crypto_open(key, sealed, aad);
            assert_eq!(hex_crypto_status(), OK);
            assert_eq!(content(opened), b"secret");
            hex_dec(opened);
            let mut changed = content(sealed).to_vec();
            changed[NONCE] ^= 1;
            let changed = of(&changed);
            hex_dec(hex_crypto_open(key, changed, aad));
            assert_eq!(hex_crypto_status(), FAILED);
            let other = of(b"id=2");
            hex_dec(hex_crypto_open(key, sealed, other));
            assert_eq!(hex_crypto_status(), FAILED);
            let short = of(b"short");
            hex_dec(hex_crypto_open(key, short, aad));
            assert_eq!(hex_crypto_status(), FAILED);
            for object in [key, data, aad, sealed, changed, other, short] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn signs_like_rfc_8032() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            // RFC 8032, section 7.1, test 1.
            let seed = of(&unhex(
                "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
            ));
            let public = hex_crypto_ed25519_public(seed);
            assert_eq!(
                hex(hex_crypto_ed25519_public(seed)),
                "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
            );
            let empty = of(b"");
            let sig = hex_crypto_sign(seed, empty);
            assert!(hex_crypto_verify(public, empty, sig));
            assert_eq!(
                hex(sig),
                "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
                 5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
            );
            let other = of(b"x");
            let sig = hex_crypto_sign(seed, other);
            assert!(!hex_crypto_verify(public, empty, sig));
            for object in [seed, public, empty, other, sig] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn random_bytes_and_keys_are_made_where_they_are_filled() {
        // B6: the `bytes` is made first and filled where it is, so a
        // length too big is out of memory rather than a Rust `Vec` that
        // aborts. A length below 1 is none.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            for n in [i64::MIN, -1, 0] {
                let none = hex_crypto_random_bytes(n);
                assert!(content(none).is_empty());
                hex_dec(none);
            }
            let some = hex_crypto_random_bytes(100);
            assert_eq!(content(some).len(), 100);
            hex_dec(some);
            let password = of(b"passwd");
            let salt = of(b"salt");
            let none = hex_crypto_pbkdf2(password, salt, 1, 0);
            assert!(content(none).is_empty());
            // RFC 7914, section 11, longer than the digest.
            assert_eq!(
                hex(hex_crypto_pbkdf2(password, salt, 1, 64)),
                "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc\
                 49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783"
            );
            for object in [none, password, salt] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn random_ints_stay_in_range() {
        // It makes objects, which the tests that count them must not see.
        let _lock = test_lock();
        for _ in 0..1000 {
            let n = hex_crypto_random_int(-3, 4);
            assert!((-3..4).contains(&n));
        }
        let _ = hex_crypto_random_int(i64::MIN, i64::MAX);
        let a = of(b"same");
        let b = of(b"same");
        let c = of(b"samf");
        let d = of(b"sam");
        unsafe {
            assert!(hex_crypto_equal(a, b));
            assert!(!hex_crypto_equal(a, c));
            assert!(!hex_crypto_equal(a, d));
            for object in [a, b, c, d] {
                hex_dec(object);
            }
        }
    }

    #[test]
    fn a_seed_repeats_its_bytes() {
        let one = Seeded::new(42);
        let two = Seeded::new(42);
        let (mut a, mut b) = ([0u8; 50], [0u8; 50]);
        one.fill(&mut a[..7]);
        one.fill(&mut a[7..]);
        two.fill(&mut b);
        assert_eq!(a, b);
        let mut c = [0u8; 50];
        Seeded::new(43).fill(&mut c);
        assert_ne!(a, c);
    }
}
