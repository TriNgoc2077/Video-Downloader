//! Download tokens (system-design §8).
//!
//! A token is a **sealed envelope** that the server hands to the browser and
//! later receives back in `/dl/{token}` or `/zip/{token}`. It holds everything
//! needed to serve the download (CDN URLs, headers, file name), so the server
//! needs no database or cache to answer — but the browser can neither read nor
//! change what is inside.
//!
//! ```text
//! Job ─► JSON {v, exp, job} ─► deflate ─► XChaCha20-Poly1305 ─► base64url
//!
//! bytes = [format = 1] [nonce: 24 bytes] [ciphertext + 16-byte tag]
//!          └─ also "associated data": authenticated, not encrypted
//! ```
//!
//! - **deflate before encrypting**: a 29-photo ZIP token is ~15 KB without it,
//!   ~3 KB with it (measured in M4).
//! - **Two keys**: new tokens use `TOKEN_KEY`; `TOKEN_KEY_PREVIOUS` is still
//!   accepted, so the key can be changed without breaking links in use.

use std::fmt;
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use chacha20poly1305::aead::{Aead, Generate, Payload};
use chacha20poly1305::{Key, KeyInit, XChaCha20Poly1305, XNonce};
use miniz_oxide::deflate::compress_to_vec;
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::error::{AppError, ErrorCode};
use crate::model::{MediaKind, Remote, Source};

/// How long a download link stays valid. CDN URLs live ≥ 35 h (Phase 0).
pub const TOKEN_TTL: Duration = Duration::from_secs(60 * 60);

/// Longer tokens are rejected before any decoding work. The largest real
/// token measured in M4 (a 29-photo ZIP) is ~3 KB.
pub const MAX_TOKEN_LEN: usize = 16 * 1024;

/// Limit for the decompressed JSON.
const MAX_PLAINTEXT: usize = 1024 * 1024;

/// First byte of every token: lets the layout change later without guessing.
const FORMAT_V1: u8 = 1;
/// Version of the JSON inside (`v`).
const PAYLOAD_VERSION: u8 = 1;
const NONCE_LEN: usize = 24;

/// What a token asks the server to do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
// `File` is a few hundred bytes bigger than `Zip`; a `Job` only lives for the
// moment a token is made or opened, so boxing it would buy nothing.
#[allow(clippy::large_enum_variant)]
pub enum Job {
    /// `/dl/{token}`: one file (or one ffmpeg-joined video).
    File {
        source: Source,
        filename: String,
        kind: MediaKind,
    },
    /// `/zip/{token}`: every item of a post in one ZIP. Entries are plain
    /// files (`Remote`, not `Source`): no ffmpeg joining inside a ZIP (M7).
    Zip {
        filename: String,
        entries: Vec<ZipEntry>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZipEntry {
    /// Name inside the ZIP, e.g. `01.jpg`.
    pub name: String,
    pub remote: Remote,
}

/// What gets sealed. Borrows the job: no copy needed to serialize it.
#[derive(Serialize)]
struct Sealed<'a> {
    v: u8,
    /// Expiry, Unix seconds.
    exp: u64,
    job: &'a Job,
}

/// What comes out when opening.
#[derive(Deserialize)]
struct Opened {
    v: u8,
    exp: u64,
    job: Job,
}

/// A 32-byte secret key. Written in `.env` as base64 (`openssl rand -base64 32`).
#[derive(Clone)]
pub struct TokenKey(Key);

impl TokenKey {
    /// A fresh random key (used when `TOKEN_KEY` is not set — dev only).
    pub fn random() -> Self {
        Self(Key::generate())
    }

    /// 32 random bytes from the operating system (other per-run secrets,
    /// e.g. the key that hashes IPs in logs).
    pub fn random_bytes() -> [u8; 32] {
        Key::generate().into()
    }
}

/// Never print the key itself, not even in debug output.
impl fmt::Debug for TokenKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TokenKey(***)")
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    #[error("not valid base64")]
    NotBase64,
    #[error("must decode to 32 bytes, got {0}")]
    WrongLength(usize),
}

impl FromStr for TokenKey {
    type Err = KeyError;

    /// Accepts standard base64 (`openssl rand -base64 32`) or base64url.
    fn from_str(text: &str) -> Result<Self, KeyError> {
        let text = text.trim();
        let bytes = STANDARD
            .decode(text)
            .or_else(|_| URL_SAFE_NO_PAD.decode(text))
            .map_err(|_| KeyError::NotBase64)?;
        let key =
            Key::try_from(bytes.as_slice()).map_err(|_| KeyError::WrongLength(bytes.len()))?;
        Ok(Self(key))
    }
}

/// Issues and opens tokens. Create once at startup and share.
pub struct Tokens {
    current: XChaCha20Poly1305,
    previous: Option<XChaCha20Poly1305>,
}

impl Tokens {
    pub fn new(current: &TokenKey, previous: Option<&TokenKey>) -> Self {
        Self {
            current: XChaCha20Poly1305::new(&current.0),
            previous: previous.map(|key| XChaCha20Poly1305::new(&key.0)),
        }
    }

    /// Keys from the configuration; a random key (with a warning) if `TOKEN_KEY` is missing.
    pub fn from_config(config: &Config) -> Self {
        let current = config.token_key.clone().unwrap_or_else(|| {
            tracing::warn!(
                "TOKEN_KEY is not set: using a random key. Download links will stop \
                 working when the server restarts. Set TOKEN_KEY in production."
            );
            TokenKey::random()
        });
        Self::new(&current, config.token_key_previous.as_ref())
    }

    /// Seal `job` into a token valid for [`TOKEN_TTL`].
    pub fn issue(&self, job: &Job) -> String {
        self.issue_at(job, unix_now())
    }

    /// [`issue`](Self::issue) with an explicit "now" (Unix seconds), for tests.
    pub fn issue_at(&self, job: &Job, now: u64) -> String {
        let sealed = Sealed {
            v: PAYLOAD_VERSION,
            exp: now + TOKEN_TTL.as_secs(),
            job,
        };
        let json = serde_json::to_vec(&sealed).expect("our types always serialize");
        self.seal(&json)
    }

    /// Compress, encrypt and encode any JSON bytes (split out so tests can
    /// seal payloads that `issue_at` would never produce).
    fn seal(&self, json: &[u8]) -> String {
        let compressed = compress_to_vec(json, 9);

        // A new random nonce for every token. 24 bytes is large enough that
        // two random nonces never collide in practice.
        let nonce = XNonce::generate();
        let ciphertext = self
            .current
            .encrypt(
                &nonce,
                Payload {
                    msg: &compressed,
                    aad: &[FORMAT_V1],
                },
            )
            .expect("encryption only fails for messages of many gigabytes");

        let mut bytes = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
        bytes.push(FORMAT_V1);
        bytes.extend_from_slice(&nonce);
        bytes.extend_from_slice(&ciphertext);
        URL_SAFE_NO_PAD.encode(bytes)
    }

    /// Open a token from a URL. Any change to it → `INVALID_TOKEN`;
    /// too old, or made by a different build → `TOKEN_EXPIRED`.
    pub fn open(&self, token: &str) -> Result<Job, AppError> {
        self.open_at(token, unix_now())
    }

    /// [`open`](Self::open) with an explicit "now" (Unix seconds), for tests.
    pub fn open_at(&self, token: &str, now: u64) -> Result<Job, AppError> {
        // Cheap checks first, expensive ones last.
        if token.len() > MAX_TOKEN_LEN {
            return Err(invalid(format!("{} bytes", token.len())));
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(token)
            .map_err(|e| invalid(format!("base64: {e}")))?;
        let Some((&format, rest)) = bytes.split_first() else {
            return Err(invalid("empty"));
        };
        if format != FORMAT_V1 {
            return Err(invalid(format!("unknown format {format}")));
        }
        if rest.len() < NONCE_LEN {
            return Err(invalid("too short"));
        }
        let (nonce, ciphertext) = rest.split_at(NONCE_LEN);
        let nonce = XNonce::try_from(nonce).map_err(|_| invalid("bad nonce"))?;

        // Decryption also checks the 16-byte tag: a single changed bit
        // anywhere (format byte included) makes it fail.
        let payload = || Payload {
            msg: ciphertext,
            aad: &[FORMAT_V1],
        };
        let compressed = self
            .current
            .decrypt(&nonce, payload())
            .or_else(|e| match &self.previous {
                Some(previous) => previous.decrypt(&nonce, payload()),
                None => Err(e),
            })
            .map_err(|_| invalid("authentication failed (tampered, or unknown key)"))?;

        // From here on the token is known to be genuine (made with our key).
        // If it still cannot be read, it was issued by an older/newer build
        // whose `Job` looked different (e.g. right after a deploy). Answer
        // "expired" (410) so the page quietly re-resolves the link.
        let json = decompress_to_vec_with_limit(&compressed, MAX_PLAINTEXT)
            .map_err(|e| other_build(format!("inflate: {e:?}")))?;
        let opened: Opened =
            serde_json::from_slice(&json).map_err(|e| other_build(format!("json: {e}")))?;
        if opened.v != PAYLOAD_VERSION {
            return Err(other_build(format!("payload version {}", opened.v)));
        }
        // Checked last, so only *genuine* old tokens get "expired" (410), which
        // makes the page re-resolve the link. A forged one stays 400.
        if now > opened.exp {
            return Err(AppError::with_detail(
                ErrorCode::TokenExpired,
                format!("expired {}s ago", now - opened.exp),
            ));
        }
        Ok(opened.job)
    }
}

/// Seconds since 1970. A clock set before 1970 counts as 0 instead of crashing.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// A genuine token we can no longer read (see `open_at`).
fn other_build(detail: String) -> AppError {
    AppError::with_detail(
        ErrorCode::TokenExpired,
        format!("issued by another build: {detail}"),
    )
}

/// The detail is only logged, never shown to the user (M1).
fn invalid(detail: impl Into<String>) -> AppError {
    AppError::with_detail(ErrorCode::InvalidToken, detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    const NOW: u64 = 1_800_000_000;

    fn key(byte: u8) -> TokenKey {
        TokenKey::from_str(&STANDARD.encode([byte; 32])).unwrap()
    }

    fn sample_job() -> Job {
        Job::File {
            source: Source::Direct(Remote {
                url: Url::parse("https://v16-webapp-prime.tiktok.com/video/abc.mp4").unwrap(),
                headers: vec![
                    ("Referer".into(), "https://www.tiktok.com/".into()),
                    ("Cookie".into(), "tt_chain_token=xyz".into()),
                ],
            }),
            filename: "Ảnh mẫu 🌸 - 540p.mp4".into(),
            kind: MediaKind::Video,
        }
    }

    #[test]
    fn round_trip() {
        let tokens = Tokens::new(&key(1), None);
        let token = tokens.issue_at(&sample_job(), NOW);
        assert_eq!(tokens.open_at(&token, NOW).unwrap(), sample_job());
        // Only URL-safe characters: usable as a path segment as is.
        assert!(
            token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
    }

    #[test]
    fn same_job_gives_a_different_token_each_time() {
        let tokens = Tokens::new(&key(1), None);
        assert_ne!(
            tokens.issue_at(&sample_job(), NOW),
            tokens.issue_at(&sample_job(), NOW)
        );
    }

    #[test]
    fn changing_any_byte_is_detected() {
        let tokens = Tokens::new(&key(1), None);
        let bytes = URL_SAFE_NO_PAD
            .decode(tokens.issue_at(&sample_job(), NOW))
            .unwrap();
        // Format byte, every nonce byte, every ciphertext byte, every tag byte.
        for i in 0..bytes.len() {
            let mut tampered = bytes.clone();
            tampered[i] ^= 0x01;
            let err = tokens
                .open_at(&URL_SAFE_NO_PAD.encode(&tampered), NOW)
                .unwrap_err();
            assert_eq!(err.code, ErrorCode::InvalidToken, "byte {i}");
        }
    }

    #[test]
    fn garbage_is_invalid_not_a_crash() {
        let tokens = Tokens::new(&key(1), None);
        let too_long = "A".repeat(MAX_TOKEN_LEN + 1);
        for garbage in ["", "abc", "!!!!", "AQ", too_long.as_str()] {
            let err = tokens.open_at(garbage, NOW).unwrap_err();
            assert_eq!(err.code, ErrorCode::InvalidToken, "{garbage:.20}");
        }
        // Cut short: valid base64 but missing the end.
        let token = tokens.issue_at(&sample_job(), NOW);
        let err = tokens.open_at(&token[..token.len() - 10], NOW).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidToken);
    }

    #[test]
    fn expiry() {
        let tokens = Tokens::new(&key(1), None);
        let token = tokens.issue_at(&sample_job(), NOW);
        let ttl = TOKEN_TTL.as_secs();
        assert!(
            tokens.open_at(&token, NOW + ttl).is_ok(),
            "valid until the last second"
        );
        let err = tokens.open_at(&token, NOW + ttl + 1).unwrap_err();
        assert_eq!(err.code, ErrorCode::TokenExpired);
    }

    #[test]
    fn tampered_and_expired_is_invalid_not_expired() {
        let tokens = Tokens::new(&key(1), None);
        let mut bytes = URL_SAFE_NO_PAD
            .decode(tokens.issue_at(&sample_job(), NOW))
            .unwrap();
        *bytes.last_mut().unwrap() ^= 0x01;
        let err = tokens
            .open_at(&URL_SAFE_NO_PAD.encode(&bytes), NOW + 10 * 3600)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidToken);
    }

    #[test]
    fn genuine_but_unreadable_token_counts_as_expired() {
        let tokens = Tokens::new(&key(1), None);
        let future_version = tokens.seal(br#"{"v":99,"exp":1900000000,"job":{"teleport":{}}}"#);
        let old_shape = tokens.seal(br#"{"v":1,"exp":1900000000,"job":{"file":{"url":"x"}}}"#);
        for token in [future_version, old_shape] {
            let err = tokens.open_at(&token, NOW).unwrap_err();
            assert_eq!(err.code, ErrorCode::TokenExpired, "{:?}", err.detail);
        }
    }

    #[test]
    fn other_key_cannot_open() {
        let token = Tokens::new(&key(1), None).issue_at(&sample_job(), NOW);
        let err = Tokens::new(&key(2), None).open_at(&token, NOW).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidToken);
    }

    #[test]
    fn key_rotation_keeps_old_links_working() {
        let old_token = Tokens::new(&key(1), None).issue_at(&sample_job(), NOW);
        // New key 2, old key 1 kept as "previous".
        let rotated = Tokens::new(&key(2), Some(&key(1)));
        assert_eq!(rotated.open_at(&old_token, NOW).unwrap(), sample_job());
        // New tokens use the new key only.
        let new_token = rotated.issue_at(&sample_job(), NOW);
        let err = Tokens::new(&key(1), None)
            .open_at(&new_token, NOW)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidToken);
    }

    #[test]
    fn zip_job_round_trip() {
        let tokens = Tokens::new(&key(1), None);
        let job = Job::Zip {
            filename: "post.zip".into(),
            entries: (1..=29)
                .map(|i| ZipEntry {
                    name: format!("{i:02}.jpg"),
                    remote: Remote {
                        url: Url::parse(&format!("https://p16.tiktokcdn.com/img/{i}.jpeg"))
                            .unwrap(),
                        headers: vec![],
                    },
                })
                .collect(),
        };
        let token = tokens.issue_at(&job, NOW);
        assert_eq!(tokens.open_at(&token, NOW).unwrap(), job);
    }

    #[test]
    fn key_parsing() {
        assert!(TokenKey::from_str(&STANDARD.encode([7u8; 32])).is_ok());
        assert!(TokenKey::from_str(&URL_SAFE_NO_PAD.encode([7u8; 32])).is_ok());
        assert_eq!(
            TokenKey::from_str(&STANDARD.encode([7u8; 16])).unwrap_err(),
            KeyError::WrongLength(16)
        );
        assert_eq!(
            TokenKey::from_str("not base64 !!").unwrap_err(),
            KeyError::NotBase64
        );
        assert_eq!(format!("{:?}", key(9)), "TokenKey(***)");
    }
}
