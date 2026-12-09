//! Application configuration, read from environment variables.
//!
//! Every setting has a sensible default (see `Default` below), so the server can
//! start with no `.env` at all. `.env.example` documents every variable.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use crate::token::TokenKey;

/// All runtime settings. Created once at startup and shared (read-only) by all requests.
#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: SocketAddr,
    /// Where the site is reached from outside, e.g. `https://pastego.site`:
    /// canonical links, sitemap and share images are built from it. Always an
    /// absolute `http(s)` URL with no path and no trailing `/` (checked by
    /// [`parse_base_url`]).
    pub public_base_url: String,
    pub contact_email: String,
    /// Who runs the site, as named on the legal pages.
    pub operator_name: String,

    // External tools
    pub ytdlp_path: PathBuf,
    pub gallerydl_path: PathBuf,
    pub ffmpeg_path: PathBuf,
    pub extract_max_concurrency: usize,
    pub extract_timeout: Duration,
    pub ffmpeg_max_concurrency: usize,
    /// Optional residential proxy, used only for the extraction step.
    pub extract_proxy_url: Option<String>,
    /// Cookies (Netscape format) of a spare YouTube account, for when YouTube
    /// asks the server to "sign in to confirm you're not a bot". YouTube only.
    pub youtube_cookies_file: Option<PathBuf>,
    /// yt-dlp's YouTube `player_client` list, e.g. `visionos` (no JavaScript
    /// challenge to solve: 14 s instead of 40 s on Render's free CPU).
    /// `None` = yt-dlp's default clients.
    pub youtube_player_client: Option<String>,

    // Limits
    pub max_filesize_mb: u64,
    pub max_duration_secs: u64,
    pub max_zip_mb: u64,
    pub rate_limit_resolve_per_min: u32,
    /// How many resolve requests may come at once before the per-minute rate applies.
    pub rate_limit_resolve_burst: u32,
    /// Time limit for a whole `/api/resolve` (short link + extraction).
    pub resolve_timeout: Duration,
    pub max_streams_per_ip: usize,
    /// Only requests coming from these IPs may set `X-Forwarded-For`.
    pub trusted_proxies: Vec<IpAddr>,
    /// Write clients' real IPs in the logs instead of a hash. Debugging only
    /// (`scripts/phone-tunnel.sh`); never on the public server: the privacy
    /// page promises hashed IPs.
    pub log_client_ip: bool,
    /// The takedown list (`platform:id` per line). `None` = no list.
    pub takedown_file: Option<PathBuf>,

    // Download tokens (secret!)
    /// Key for new tokens. `None` = a random key at startup (dev only).
    pub token_key: Option<TokenKey>,
    /// The key before the last change; still accepted when opening tokens.
    pub token_key_previous: Option<TokenKey>,
    /// Private mode (`crate::access`): only browsers unlocked with this key
    /// get any answer. `None` = open to everyone (development).
    pub access_key: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 8080)),
            public_base_url: "http://localhost:8080".to_string(),
            contact_email: "contact@pastego.site".to_string(),
            operator_name: "PasteGo".to_string(),
            ytdlp_path: PathBuf::from("yt-dlp"),
            gallerydl_path: PathBuf::from("gallery-dl"),
            ffmpeg_path: PathBuf::from("ffmpeg"),
            extract_max_concurrency: 4,
            extract_timeout: Duration::from_secs(20),
            ffmpeg_max_concurrency: 4,
            extract_proxy_url: None,
            youtube_cookies_file: None,
            youtube_player_client: None,
            max_filesize_mb: 500,
            max_duration_secs: 3600,
            max_zip_mb: 1000,
            rate_limit_resolve_per_min: 10,
            rate_limit_resolve_burst: 5,
            resolve_timeout: Duration::from_secs(30),
            max_streams_per_ip: 3,
            trusted_proxies: vec![
                IpAddr::from([127, 0, 0, 1]),
                IpAddr::from(std::net::Ipv6Addr::LOCALHOST),
            ],
            log_client_ip: false,
            takedown_file: None,
            token_key: None,
            token_key_previous: None,
            access_key: None,
        }
    }
}

/// A setting was present but could not be understood.
#[derive(Debug, thiserror::Error)]
#[error("invalid value for {key}: {value:?} ({reason})")]
pub struct ConfigError {
    key: &'static str,
    value: String,
    reason: String,
}

impl Config {
    /// Read the configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Read the configuration using any `lookup` function (`key -> Option<value>`).
    ///
    /// Taking a function instead of reading `std::env` directly lets tests pass a
    /// fake environment without touching the real one.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let d = Self::default();
        Ok(Self {
            bind_addr: parse_or(&lookup, "BIND_ADDR", d.bind_addr)?,
            public_base_url: match lookup("PUBLIC_BASE_URL") {
                None => d.public_base_url,
                Some(raw) => parse_base_url(&raw)?,
            },
            contact_email: non_empty(lookup("CONTACT_EMAIL")).unwrap_or(d.contact_email),
            operator_name: non_empty(lookup("OPERATOR_NAME")).unwrap_or(d.operator_name),
            ytdlp_path: parse_or(&lookup, "YTDLP_PATH", d.ytdlp_path)?,
            gallerydl_path: parse_or(&lookup, "GALLERYDL_PATH", d.gallerydl_path)?,
            ffmpeg_path: parse_or(&lookup, "FFMPEG_PATH", d.ffmpeg_path)?,
            extract_max_concurrency: parse_or(
                &lookup,
                "EXTRACT_MAX_CONCURRENCY",
                d.extract_max_concurrency,
            )?,
            extract_timeout: Duration::from_secs(parse_or(
                &lookup,
                "EXTRACT_TIMEOUT_SECS",
                d.extract_timeout.as_secs(),
            )?),
            ffmpeg_max_concurrency: parse_or(
                &lookup,
                "FFMPEG_MAX_CONCURRENCY",
                d.ffmpeg_max_concurrency,
            )?,
            extract_proxy_url: lookup("EXTRACT_PROXY_URL").filter(|v| !v.is_empty()),
            youtube_cookies_file: non_empty(lookup("YOUTUBE_COOKIES_FILE")).map(PathBuf::from),
            youtube_player_client: parse_player_client(lookup("YOUTUBE_PLAYER_CLIENT"))?,
            max_filesize_mb: parse_or(&lookup, "MAX_FILESIZE_MB", d.max_filesize_mb)?,
            max_duration_secs: parse_or(&lookup, "MAX_DURATION_SECS", d.max_duration_secs)?,
            max_zip_mb: parse_or(&lookup, "MAX_ZIP_MB", d.max_zip_mb)?,
            rate_limit_resolve_per_min: not_zero(
                "RATE_LIMIT_RESOLVE_PER_MIN",
                parse_or(
                    &lookup,
                    "RATE_LIMIT_RESOLVE_PER_MIN",
                    d.rate_limit_resolve_per_min,
                )?,
            )?,
            rate_limit_resolve_burst: not_zero(
                "RATE_LIMIT_RESOLVE_BURST",
                parse_or(
                    &lookup,
                    "RATE_LIMIT_RESOLVE_BURST",
                    d.rate_limit_resolve_burst,
                )?,
            )?,
            resolve_timeout: Duration::from_secs(parse_or(
                &lookup,
                "RESOLVE_TIMEOUT_SECS",
                d.resolve_timeout.as_secs(),
            )?),
            max_streams_per_ip: not_zero(
                "MAX_STREAMS_PER_IP",
                parse_or(&lookup, "MAX_STREAMS_PER_IP", d.max_streams_per_ip)?,
            )?,
            trusted_proxies: match lookup("TRUSTED_PROXIES") {
                None => d.trusted_proxies,
                Some(raw) => parse_list(&raw, "TRUSTED_PROXIES")?,
            },
            log_client_ip: non_empty(lookup("LOG_CLIENT_IP"))
                .is_some_and(|v| matches!(v.trim(), "1" | "true" | "yes")),
            takedown_file: non_empty(lookup("TAKEDOWN_FILE")).map(PathBuf::from),
            token_key: parse_secret(&lookup, "TOKEN_KEY")?,
            token_key_previous: parse_secret(&lookup, "TOKEN_KEY_PREVIOUS")?,
            access_key: parse_access_key(lookup("ACCESS_KEY"))?,
        })
    }
}

impl Config {
    /// Still pointing at this machine (`localhost`, `127.0.0.1`, `[::1]`)?
    /// Fine in development; on a real server it means `PUBLIC_BASE_URL` was
    /// forgotten and every canonical link would point nowhere.
    pub fn base_url_is_local(&self) -> bool {
        url::Url::parse(&self.public_base_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .is_some_and(|host| matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]"))
    }
}

/// Check and normalise `PUBLIC_BASE_URL`: an absolute `http`/`https` URL with
/// a host and nothing after it. Returned without the trailing `/`, so
/// `format!("{base}{path}")` gives `https://pastego.site/ban-quyen`.
///
/// Refused: `pastego.site` (no scheme: it would become a relative link),
/// `https://pastego.site/vi` (a path: every link would be wrong), a query,
/// a fragment, or a user name.
pub fn parse_base_url(raw: &str) -> Result<String, ConfigError> {
    let error = |reason: &str| ConfigError {
        key: "PUBLIC_BASE_URL",
        value: raw.to_string(),
        reason: reason.to_string(),
    };
    let url = url::Url::parse(raw.trim()).map_err(|e| error(&e.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(error("must start with https:// (or http:// locally)"));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(error("has no host"));
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err(error(
            "must be the site root only, e.g. https://pastego.site",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(error("must not contain a user name or password"));
    }
    // `Url` always writes the root path as a trailing `/`.
    Ok(url.as_str().trim_end_matches('/').to_string())
}

/// `Some("")` (a line `KEY=` in `.env`) counts as not set.
fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.trim().is_empty())
}

/// Look up `key`; if missing use `default`, otherwise parse it into type `T`.
fn parse_or<T>(
    lookup: &impl Fn(&str) -> Option<String>,
    key: &'static str,
    default: T,
) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: std::fmt::Display,
{
    match lookup(key) {
        None => Ok(default),
        Some(raw) => raw.trim().parse::<T>().map_err(|e| ConfigError {
            key,
            value: raw,
            reason: e.to_string(),
        }),
    }
}

/// Limits of 0 make no sense (and would block everyone): refuse them.
fn not_zero<T>(key: &'static str, value: T) -> Result<T, ConfigError>
where
    T: PartialEq + Default + std::fmt::Display,
{
    if value == T::default() {
        return Err(ConfigError {
            key,
            value: value.to_string(),
            reason: "must be at least 1".to_string(),
        });
    }
    Ok(value)
}

/// Like [`parse_or`] for secret keys: an empty value means "not set", and the
/// error message never contains the value itself (it would end up in logs).
fn parse_secret(
    lookup: &impl Fn(&str) -> Option<String>,
    key: &'static str,
) -> Result<Option<TokenKey>, ConfigError> {
    match lookup(key).filter(|raw| !raw.trim().is_empty()) {
        None => Ok(None),
        Some(raw) => raw
            .parse()
            .map(Some)
            .map_err(|e: crate::token::KeyError| ConfigError {
                key,
                value: "<hidden>".to_string(),
                reason: e.to_string(),
            }),
    }
}

/// `ACCESS_KEY`: empty = not set. Otherwise at least
/// [`MIN_KEY_LEN`](crate::access::MIN_KEY_LEN) characters, only letters,
/// digits, `-` and `_`, so it goes into `/unlock?key=…` as it is (`openssl
/// rand -hex 32` makes one). The error never shows the value.
/// `YOUTUBE_PLAYER_CLIENT`: client names for yt-dlp, comma-separated
/// (`visionos`, `tv,web_safari`…). Only the characters such names use, so the
/// value cannot smuggle more extractor arguments in (`;` or `:`).
fn parse_player_client(raw: Option<String>) -> Result<Option<String>, ConfigError> {
    let Some(raw) = non_empty(raw) else {
        return Ok(None);
    };
    let value = raw.trim();
    if value
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b',' | b'-'))
    {
        return Ok(Some(value.to_owned()));
    }
    Err(ConfigError {
        key: "YOUTUBE_PLAYER_CLIENT",
        value: value.to_owned(),
        reason: "only client names: a-z, 0-9, '_', '-', separated by ','".to_string(),
    })
}

fn parse_access_key(raw: Option<String>) -> Result<Option<String>, ConfigError> {
    let Some(raw) = non_empty(raw) else {
        return Ok(None);
    };
    let key = raw.trim();
    let reason = if key.len() < crate::access::MIN_KEY_LEN {
        format!("must be at least {} characters", crate::access::MIN_KEY_LEN)
    } else if !key
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        "only letters, digits, '-' and '_' (use: openssl rand -hex 32)".to_string()
    } else {
        return Ok(Some(key.to_owned()));
    };
    Err(ConfigError {
        key: "ACCESS_KEY",
        value: "<hidden>".to_string(),
        reason,
    })
}

/// Parse a comma-separated list, e.g. `"127.0.0.1, 10.0.0.2"`.
fn parse_list<T>(raw: &str, key: &'static str) -> Result<Vec<T>, ConfigError>
where
    T: FromStr,
    T::Err: std::fmt::Display,
{
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse::<T>().map_err(|e| ConfigError {
                key,
                value: s.to_string(),
                reason: e.to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Build a fake environment from `(key, value)` pairs.
    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn empty_environment_gives_defaults() {
        let cfg = Config::from_lookup(env(&[])).unwrap();
        assert_eq!(cfg.bind_addr, Config::default().bind_addr);
        assert_eq!(cfg.max_streams_per_ip, 3);
        assert!(cfg.extract_proxy_url.is_none());
        assert!(cfg.youtube_cookies_file.is_none());
    }

    #[test]
    fn youtube_player_client_is_checked() {
        let cfg = Config::from_lookup(env(&[("YOUTUBE_PLAYER_CLIENT", " visionos ")])).unwrap();
        assert_eq!(cfg.youtube_player_client.as_deref(), Some("visionos"));
        let cfg = Config::from_lookup(env(&[("YOUTUBE_PLAYER_CLIENT", "tv,web_safari")])).unwrap();
        assert_eq!(cfg.youtube_player_client.as_deref(), Some("tv,web_safari"));
        assert!(
            Config::from_lookup(env(&[("YOUTUBE_PLAYER_CLIENT", "")]))
                .unwrap()
                .youtube_player_client
                .is_none()
        );
        for bad in ["visionos;player_skip=js", "a:b", "tv web", "TV"] {
            assert!(
                Config::from_lookup(env(&[("YOUTUBE_PLAYER_CLIENT", bad)])).is_err(),
                "{bad:?} must be refused"
            );
        }
    }

    #[test]
    fn youtube_cookies_file_is_read() {
        let cfg = Config::from_lookup(env(&[(
            "YOUTUBE_COOKIES_FILE",
            "/etc/secrets/youtube-cookies.txt",
        )]))
        .unwrap();
        assert_eq!(
            cfg.youtube_cookies_file.as_deref(),
            Some(std::path::Path::new("/etc/secrets/youtube-cookies.txt"))
        );
        let empty = Config::from_lookup(env(&[("YOUTUBE_COOKIES_FILE", " ")])).unwrap();
        assert!(empty.youtube_cookies_file.is_none());
    }

    #[test]
    fn values_are_parsed() {
        let cfg = Config::from_lookup(env(&[
            ("BIND_ADDR", "0.0.0.0:9000"),
            ("EXTRACT_TIMEOUT_SECS", "5"),
            ("TRUSTED_PROXIES", "10.0.0.1, 10.0.0.2"),
            ("EXTRACT_PROXY_URL", ""),
        ]))
        .unwrap();
        assert_eq!(cfg.bind_addr.port(), 9000);
        assert_eq!(cfg.extract_timeout, Duration::from_secs(5));
        assert_eq!(cfg.trusted_proxies.len(), 2);
        assert!(
            cfg.extract_proxy_url.is_none(),
            "empty string means 'not set'"
        );
    }

    #[test]
    fn zero_limits_are_refused() {
        for key in [
            "RATE_LIMIT_RESOLVE_PER_MIN",
            "RATE_LIMIT_RESOLVE_BURST",
            "MAX_STREAMS_PER_IP",
        ] {
            let err = Config::from_lookup(env(&[(key, "0")])).unwrap_err();
            assert!(err.to_string().contains(key), "{err}");
        }
    }

    #[test]
    fn token_keys() {
        // 32 bytes of 0x07, base64.
        let good = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";
        let cfg =
            Config::from_lookup(env(&[("TOKEN_KEY", good), ("TOKEN_KEY_PREVIOUS", "")])).unwrap();
        assert!(cfg.token_key.is_some());
        assert!(cfg.token_key_previous.is_none(), "empty means not set");
        assert!(
            !format!("{cfg:?}").contains(good),
            "Debug must hide the key"
        );
    }

    #[test]
    fn bad_token_key_error_does_not_leak_it() {
        let secret = "c2VjcmV0LWJ1dC10b28tc2hvcnQ="; // valid base64, 21 bytes
        let err = Config::from_lookup(env(&[("TOKEN_KEY", secret)])).unwrap_err();
        let message = err.to_string();
        assert!(message.contains("TOKEN_KEY"));
        assert!(message.contains("32 bytes"));
        assert!(!message.contains(secret), "{message}");
    }

    #[test]
    fn base_url_is_checked_and_normalised() {
        for (raw, expected) in [
            ("https://pastego.site", "https://pastego.site"),
            ("https://pastego.site/", "https://pastego.site"),
            ("  https://PasteGo.Site/ ", "https://pastego.site"),
            ("https://pastego.site:443", "https://pastego.site"),
            ("http://127.0.0.1:8092", "http://127.0.0.1:8092"),
        ] {
            assert_eq!(parse_base_url(raw).unwrap(), expected, "{raw}");
        }
        for raw in [
            "pastego.site",
            "https://pastego.site/vi",
            "https://pastego.site/?x=1",
            "https://pastego.site/#top",
            "ftp://pastego.site",
            "https://user@pastego.site",
            "",
        ] {
            let err = parse_base_url(raw).unwrap_err();
            assert!(err.to_string().contains("PUBLIC_BASE_URL"), "{raw}: {err}");
        }
        let cfg =
            Config::from_lookup(env(&[("PUBLIC_BASE_URL", "https://pastego.site/")])).unwrap();
        assert_eq!(cfg.public_base_url, "https://pastego.site");
        assert!(!cfg.base_url_is_local());
        assert!(Config::default().base_url_is_local());
    }

    #[test]
    fn contact_and_operator_defaults() {
        let cfg =
            Config::from_lookup(env(&[("CONTACT_EMAIL", ""), ("OPERATOR_NAME", " ")])).unwrap();
        assert_eq!(cfg.contact_email, "contact@pastego.site");
        assert_eq!(cfg.operator_name, "PasteGo");
        let cfg = Config::from_lookup(env(&[("OPERATOR_NAME", "Nguyễn Văn A")])).unwrap();
        assert_eq!(cfg.operator_name, "Nguyễn Văn A");
    }

    #[test]
    fn bad_value_is_reported_with_its_key() {
        let err = Config::from_lookup(env(&[("MAX_STREAMS_PER_IP", "three")])).unwrap_err();
        assert!(err.to_string().contains("MAX_STREAMS_PER_IP"));
    }
}
