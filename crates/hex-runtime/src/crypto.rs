//! `Crypto` (stdlib §6, T121, D85, D95): hashes, HMAC, PBKDF2, AES-256-GCM,
//! Ed25519, ECDSA P-256, RSA verification (D370) and secure random, all
//! through `ring`. The stdlib checks the
//! arguments first (lengths, ranges), so these functions take them as
//! valid.
//!
//! Random bytes come from the system, unless the running code is inside
//! `Crypto.withSeed`: its scope then carries a [`Seeded`] generator, which
//! the tasks it starts share, and which gives the same bytes for the same
//! seed. P-256 keys and signatures are the exception: `ring` takes only its
//! own system generator for them.

use std::cell::Cell;
use std::sync::{Arc, Mutex};

use ring::rand::SecureRandom;
use ring::{aead, digest, hmac, pbkdf2, signature};

use crate::value::{
    abi, blob, blob_with, holding, or_failed, text, Any, Blob, Borrowed, Call, Func, Holding, Own,
    Text,
};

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
#[abi]
pub fn hex_crypto_status() -> i64 {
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

/// `n` bytes, not fewer than none, that `write` fills where they are (B6).
fn made(n: i64, write: impl FnOnce(&mut [u8])) -> Own<Blob> {
    blob_with(usize::try_from(n.max(0)).unwrap_or(usize::MAX), write)
}

/// The SHA-256 (`algorithm` 0) or SHA-512 (1) digest of `data`.
#[abi]
pub fn hex_crypto_digest(data: &[u8], algorithm: i64) -> Own<Blob> {
    let algorithm = if algorithm == 1 {
        &digest::SHA512
    } else {
        &digest::SHA256
    };
    blob(digest::digest(algorithm, data).as_ref())
}

/// The HMAC of `data` under `key`, with SHA-256 (`algorithm` 0) or SHA-512
/// (1).
#[abi]
pub fn hex_crypto_hmac(key: &[u8], data: &[u8], algorithm: i64) -> Own<Blob> {
    let algorithm = if algorithm == 1 {
        hmac::HMAC_SHA512
    } else {
        hmac::HMAC_SHA256
    };
    let key = hmac::Key::new(algorithm, key);
    blob(hmac::sign(&key, data).as_ref())
}

/// `length` bytes of PBKDF2-HMAC-SHA256; `iterations` is from 1 to
/// `u32::MAX` and `length` is not negative.
#[abi]
pub fn hex_crypto_pbkdf2(password: &[u8], salt: &[u8], iterations: i64, length: i64) -> Own<Blob> {
    let iterations = std::num::NonZeroU32::new(iterations.clamp(1, u32::MAX.into()) as u32)
        .unwrap_or(std::num::NonZeroU32::MIN);
    made(length, |out| {
        pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, iterations, salt, password, out)
    })
}

/// `n` random bytes; `n` is not negative.
#[abi]
pub fn hex_crypto_random_bytes(n: i64) -> Own<Blob> {
    made(n, fill)
}

/// A random integer from `min` up to `max`, not included, each as likely;
/// `min` is below `max`.
#[abi]
pub fn hex_crypto_random_int(min: i64, max: i64) -> i64 {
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
#[abi]
pub fn hex_crypto_uuid() -> Own<Text> {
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
    self::text(&text)
}

/// Whether `a` and `b` hold the same bytes, in a time that depends only on
/// their lengths; different lengths are not equal.
#[abi]
pub fn hex_crypto_equal(a: &[u8], b: &[u8]) -> bool {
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
#[abi]
pub fn hex_crypto_seal(key: &[u8], data: &[u8], additional: &[u8]) -> Own<Blob> {
    let key = aes_key(key);
    let mut nonce = [0u8; NONCE];
    fill(&mut nonce);
    let mut out = Vec::with_capacity(NONCE + data.len() + 16);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(data);
    let mut sealed = out.split_off(NONCE);
    let aad = aead::Aad::from(additional);
    if key
        .seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(nonce), aad, &mut sealed)
        .is_err()
    {
        crate::panic::panic_message("the data is too long for AES-GCM", None);
    }
    out.extend_from_slice(&sealed);
    blob(&out)
}

/// What `hex_crypto_seal` sealed, when `key` and `additional` are the same
/// and `sealed` is unchanged; empty bytes with status 1 otherwise.
#[abi]
pub fn hex_crypto_open(key: &[u8], sealed: &[u8], additional: &[u8]) -> Own<Blob> {
    let key = aes_key(key);
    let opened = (sealed.len() >= NONCE + 16)
        .then(|| {
            let (nonce, rest) = sealed.split_at(NONCE);
            let nonce = aead::Nonce::try_assume_unique_for_key(nonce).ok()?;
            let aad = aead::Aad::from(additional);
            let mut buffer = rest.to_vec();
            let plain = key.open_in_place(nonce, aad, &mut buffer).ok()?;
            Some(plain.to_vec())
        })
        .flatten();
    LAST.with(|l| l.set(if opened.is_some() { OK } else { FAILED }));
    blob(&opened.unwrap_or_default())
}

fn ed25519(seed: &[u8]) -> signature::Ed25519KeyPair {
    signature::Ed25519KeyPair::from_seed_unchecked(seed).unwrap_or_else(|_| {
        crate::panic::panic_message("an Ed25519 private key must be 32 bytes", None)
    })
}

/// The Ed25519 public key of the private key `seed` (32 bytes).
#[abi]
pub fn hex_crypto_ed25519_public(seed: &[u8]) -> Own<Blob> {
    use signature::KeyPair;
    let pair = ed25519(seed);
    blob(pair.public_key().as_ref())
}

/// The Ed25519 signature of `data` under the private key `seed`.
#[abi]
pub fn hex_crypto_sign(seed: &[u8], data: &[u8]) -> Own<Blob> {
    let pair = ed25519(seed);
    blob(pair.sign(data).as_ref())
}

/// Whether `sig` is the Ed25519 signature of `data` under `public`.
#[abi]
pub fn hex_crypto_verify(public: &[u8], data: &[u8], sig: &[u8]) -> bool {
    let public = signature::UnparsedPublicKey::new(&signature::ED25519, public);
    public.verify(data, sig).is_ok()
}

/// The P-256 key in `pkcs8`, or `None` when it holds none.
fn p256_pair(pkcs8: &[u8]) -> Option<signature::EcdsaKeyPair> {
    signature::EcdsaKeyPair::from_pkcs8(
        &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
        pkcs8,
        &ring::rand::SystemRandom::new(),
    )
    .ok()
}

/// A new P-256 private key, as PKCS#8.
#[abi]
pub fn hex_crypto_p256_generate() -> Own<Blob> {
    let made = signature::EcdsaKeyPair::generate_pkcs8(
        &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
        &ring::rand::SystemRandom::new(),
    );
    match made {
        Ok(key) => blob(key.as_ref()),
        Err(_) => crate::panic::panic_message("the system gave no random bytes", None),
    }
}

/// The public key of the P-256 private key `pkcs8`, as an uncompressed
/// point (65 bytes); empty bytes when it is not such a key.
#[abi]
pub fn hex_crypto_p256_public(pkcs8: &[u8]) -> Own<Blob> {
    use signature::KeyPair;
    match p256_pair(pkcs8) {
        Some(pair) => blob(pair.public_key().as_ref()),
        None => blob(&[]),
    }
}

/// The ECDSA P-256 SHA-256 signature of `data` under the private key
/// `pkcs8`: `r` and `s`, 32 bytes each.
#[abi]
pub fn hex_crypto_p256_sign(pkcs8: &[u8], data: &[u8]) -> Own<Blob> {
    let Some(pair) = p256_pair(pkcs8) else {
        crate::panic::panic_message("a P-256 private key must be PKCS#8", None)
    };
    match pair.sign(&ring::rand::SystemRandom::new(), data) {
        Ok(sig) => blob(sig.as_ref()),
        Err(_) => crate::panic::panic_message("the system gave no random bytes", None),
    }
}

/// Whether `sig` is the P-256 signature of `data` under the point
/// `public`: `r` and `s` when `form` is 0, DER when it is 1. A point that
/// is not on the curve verifies nothing.
#[abi]
pub fn hex_crypto_p256_verify(public: &[u8], data: &[u8], sig: &[u8], form: i64) -> bool {
    let algorithm = if form == 0 {
        &signature::ECDSA_P256_SHA256_FIXED
    } else {
        &signature::ECDSA_P256_SHA256_ASN1
    };
    let public = signature::UnparsedPublicKey::new(algorithm, public);
    public.verify(data, sig).is_ok()
}

/// Whether `sig` is the RSA PKCS#1 v1.5 SHA-256 signature of `data` under
/// the modulus `n` and exponent `e`, big-endian without leading zeros.
#[abi]
pub fn hex_crypto_rsa_verify(n: &[u8], e: &[u8], data: &[u8], sig: &[u8]) -> bool {
    let key = signature::RsaPublicKeyComponents { n, e };
    // `Crypto.Rsa` decides how short a key may be: 1024 bits only for
    // `legacyPublicKey`.
    let from_1024 = &signature::RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY;
    key.verify(from_1024, data, sig).is_ok()
}

/// The generator `Crypto.withSeed(seed, f)` runs `f` with.
#[abi]
pub fn hex_crypto_seeded(seed: i64) -> Own<Holding<Seeded>> {
    holding(Arc::new(Seeded::new(seed)))
}

/// Runs `closure`, through `call`, with `seeded` as the random source of
/// the running code and the tasks it starts; gives what the closure
/// gives, or `Stopped` when it unwound, after which the stdlib unwinds on.
#[abi]
pub fn hex_crypto_seeded_run(
    seeded: &Arc<Seeded>,
    closure: Borrowed<'_, Func>,
    call: Call,
) -> Own<Any> {
    let scope = crate::scope::Cancel::with_context(seeded.clone());
    or_failed(call.run_in(&scope, closure))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock};

    fn hex(object: Own<Blob>) -> String {
        let bytes = object.iter();
        bytes.map(|b| format!("{b:02x}")).collect()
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
        {
            let abc = b"abc";
            assert_eq!(
                hex(hex_crypto_digest(abc, 0)),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            );
            assert!(hex(hex_crypto_digest(abc, 1)).starts_with("ddaf35a193617aba"));
            // RFC 4231, test case 2.
            let key = b"Jefe";
            let data = b"what do ya want for nothing?";
            assert_eq!(
                hex(hex_crypto_hmac(key, data, 0)),
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
            );
            // RFC 7914, section 11.
            let password = b"passwd";
            let salt = b"salt";
            assert_eq!(
                hex(hex_crypto_pbkdf2(password, salt, 1, 16)),
                "55ac046e56e3089fec1691c22544b605"
            );
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn seals_opens_and_refuses_changes() {
        let _lock = test_lock();
        let live = live_objects();
        {
            let key = &[7; 32];
            let data = b"secret";
            let aad = b"id=1";
            let sealed = hex_crypto_seal(key, data, aad);
            assert_eq!(sealed.len(), NONCE + 6 + 16);
            let opened = hex_crypto_open(key, &sealed, aad);
            assert_eq!(hex_crypto_status(), OK);
            assert_eq!(*opened, *b"secret");
            let mut changed = sealed.to_vec();
            changed[NONCE] ^= 1;
            drop(hex_crypto_open(key, &changed, aad));
            assert_eq!(hex_crypto_status(), FAILED);
            let other = b"id=2";
            drop(hex_crypto_open(key, &sealed, other));
            assert_eq!(hex_crypto_status(), FAILED);
            let short = b"short";
            drop(hex_crypto_open(key, short, aad));
            assert_eq!(hex_crypto_status(), FAILED);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn signs_like_rfc_8032() {
        let _lock = test_lock();
        let live = live_objects();
        {
            // RFC 8032, section 7.1, test 1.
            let seed = &unhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
            let public = hex_crypto_ed25519_public(seed);
            assert_eq!(
                hex(hex_crypto_ed25519_public(seed)),
                "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
            );
            let empty = b"";
            let sig = hex_crypto_sign(seed, empty);
            assert!(hex_crypto_verify(&public, empty, &sig));
            assert_eq!(
                hex(sig),
                "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
                 5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
            );
            let other = b"x";
            let sig = hex_crypto_sign(seed, other);
            assert!(!hex_crypto_verify(&public, empty, &sig));
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn rsa_verifies_a_key_of_1024_bits() {
        // D470: DKIM (RFC 6376) still has them. OpenSSL signed "hello".
        let n = unhex(
            "cbc89b05fc778979923d4863544e20b7bd934361391c208a1e86a1cb84346d7a\
             0f15bbe1771aae8a3aad438f018d987174ef6c94eae7eb5f6bd1a58b7c43803b\
             9781e05ec664f5f80ca841230cfbb23dc9f9ec27d4d3a3572791c817122cece3\
             56ce881c37a51a0f8a73c64e1a1680f501c024f69c0e3d1f7f8ee62ba2c8333b",
        );
        let sig = unhex(
            "38f2e9944e312b6d44e270601b58700cf56f54c951010e59fdef438784ef216c\
             1f7da764ceb1b43bea09c7cc898f661f274da7bb193ecb1f2e3b460b9ceefd15\
             7542f9342f441f92abd5ddafbfe1371e87a7f65e76f9787fa879235b5035a81a\
             446e4a1fa83ade647613899aafcbdc646f56b3e3f06472301da59abec59120ec",
        );
        let e = [1, 0, 1];
        assert!(hex_crypto_rsa_verify(&n, &e, b"hello", &sig));
        assert!(!hex_crypto_rsa_verify(&n, &e, b"hallo", &sig));
    }

    #[test]
    fn p256_and_rsa_verify_what_openssl_signed() {
        // D370: keys and signatures of "hello" from Node's OpenSSL.
        let _lock = test_lock();
        let live = live_objects();
        {
            let hello = b"hello";
            let other = b"hallo";
            let secret = &unhex(
                "308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b02\
                 01010420f0e4f891383f20b7ce3244398ac7f51bbd59e16777ed86ebf38c6b6b\
                 c99f122ca1440342000420afcb8c8fa485634397b685c429dfa96af9ec52a17a\
                 d6ca0587100f6ad97aca43a3d58f42e9d88e57c1a4e4fceab0cb95882a906592\
                 2cbadf0e09ad5317c2fc",
            );
            let public = hex_crypto_p256_public(secret);
            assert_eq!(
                *public,
                unhex(
                    "0420afcb8c8fa485634397b685c429dfa96af9ec52a17ad6ca0587100f6ad97a\
                 ca43a3d58f42e9d88e57c1a4e4fceab0cb95882a9065922cbadf0e09ad5317c2\
                 fc",
                )
            );
            let der = &unhex(
                "30460221009b6500982f64fe3000ecda627a85bd5a2854241de4f437775f06c7\
                 c9295aa0e1022100a8b41558b53b238f4c3a1bdb911dd0a0f2ef14d7ae4a4232\
                 a4cc0e68b0985cfd",
            );
            assert!(hex_crypto_p256_verify(&public, hello, der, 1));
            assert!(!hex_crypto_p256_verify(&public, other, der, 1));
            assert!(!hex_crypto_p256_verify(&public, hello, der, 0));
            let mine = hex_crypto_p256_sign(secret, hello);
            assert_eq!(mine.len(), 64);
            assert!(hex_crypto_p256_verify(&public, hello, &mine, 0));
            assert!(!hex_crypto_p256_verify(&public, hello, &mine, 1));

            let made = hex_crypto_p256_generate();
            let made_public = hex_crypto_p256_public(&made);
            assert_eq!(made_public.len(), 65);
            assert!(!hex_crypto_p256_verify(&made_public, hello, &mine, 0));
            let broken = b"no key";
            let none = hex_crypto_p256_public(broken);
            assert!(none.is_empty());

            let n = &unhex(
                "9db581f5f3af6aa0a2a65eaeea41a2043948c84376e9d52eb1aa882552c60232\
                 2fc29f2172ff48d44bbfd2c1abc3b2091d49411915789ec3cb4819c77a1b7ecb\
                 cf3f1843ee1fe59236d725df40870a6ea008faa3e4a65459c2ae1fbeddbfa3d5\
                 025c8620301aa49a4cac205f61a0ff1a7ce85b697c6c00372eed00c095b802a3\
                 83061cb2d0ba009420974f7ddaa7fa2619e3396aeb1019b3539f4136e76dda61\
                 152da8459aa8d68cf6d6161ffce4b58479eea47768a65a7582cf80a34435f17d\
                 324dfa6927dc534c4b650a6765445de3484e625619bdab5ce8f30ccaf5a7479d\
                 ae9a6db2608056af018f56bfd3a6a741d9ab6f9c684de876db9411807aca9835",
            );
            let e = &[1, 0, 1];
            let sig = &unhex(
                "7f3ea50db1264496f565db005a678e62bf054133298c3c96edc05884c7082707\
                 6a11c9a13e6196b5e72c79acfa88067b1d63f4cb6577875d496e510569622ac2\
                 4602d2c3c0f5e8d1a189fc83a9b48f64d93918da2f5f7660c09ee3b0209ec7c6\
                 c21224f48fbf7f17d4105ce1be4983b375d21f95d40c57ca9ed012aeb8d449a9\
                 c69a7d29775bf9d19b7bc3ee87d7881b65bae13d1d266fff92ecbdb31cf86456\
                 12e844276fa494d284f0ed97420c97efca5c0b88c0b332f5b5a4d076f242f0a4\
                 e1b72907eab34d6ace19fea4c7aeaf6bed425d2659da29c8d776ca2e047a2f11\
                 11f17c50eceb0d6543e968d74eafc7726a4142b855d548b5b52b64429bb26ff0",
            );
            assert!(hex_crypto_rsa_verify(n, e, hello, sig));
            assert!(!hex_crypto_rsa_verify(n, e, other, sig));
            assert!(!hex_crypto_rsa_verify(n, e, hello, &mine));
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
        {
            for n in [i64::MIN, -1, 0] {
                let none = hex_crypto_random_bytes(n);
                assert!(none.is_empty());
            }
            let some = hex_crypto_random_bytes(100);
            assert_eq!(some.len(), 100);
            let password = b"passwd";
            let salt = b"salt";
            let none = hex_crypto_pbkdf2(password, salt, 1, 0);
            assert!(none.is_empty());
            // RFC 7914, section 11, longer than the digest.
            assert_eq!(
                hex(hex_crypto_pbkdf2(password, salt, 1, 64)),
                "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc\
                 49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783"
            );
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
        let a = b"same";
        let b = b"same";
        let c = b"samf";
        let d = b"sam";
        {
            assert!(hex_crypto_equal(a, b));
            assert!(!hex_crypto_equal(a, c));
            assert!(!hex_crypto_equal(a, d));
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
