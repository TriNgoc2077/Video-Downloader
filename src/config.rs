//! Application configuration, read from environment variables.
//!
//! Every setting has a sensible default (see `Default` below), so the server can
//! start with no `.env` at all. `.env.example` documents every variable.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

/// All runtime settings. Created once at startup and shared (read-only) by all requests.
#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: SocketAddr,
    pub public_base_url: String,
    pub contact_email: String,

    // External tools
    pub ytdlp_path: PathBuf,
    pub gallerydl_path: PathBuf,
    pub ffmpeg_path: PathBuf,
    pub extract_max_concurrency: usize,
    pub extract_timeout: Duration,
    pub ffmpeg_max_concurrency: usize,
    /// Optional residential proxy, used only for the extraction step.
    pub extract_proxy_url: Option<String>,

    // Limits
    pub max_filesize_mb: u64,
    pub max_duration_secs: u64,
    pub max_zip_mb: u64,
    pub rate_limit_resolve_per_min: u32,
    pub max_streams_per_ip: usize,
    /// Only requests coming from these IPs may set `X-Forwarded-For`.
    pub trusted_proxies: Vec<IpAddr>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 8080)),
            public_base_url: "http://localhost:8080".to_string(),
            contact_email: "tringoc.4w@gmail.com".to_string(),
            ytdlp_path: PathBuf::from("yt-dlp"),
            gallerydl_path: PathBuf::from("gallery-dl"),
            ffmpeg_path: PathBuf::from("ffmpeg"),
            extract_max_concurrency: 4,
            extract_timeout: Duration::from_secs(20),
            ffmpeg_max_concurrency: 4,
            extract_proxy_url: None,
            max_filesize_mb: 500,
            max_duration_secs: 3600,
            max_zip_mb: 1000,
            rate_limit_resolve_per_min: 10,
            max_streams_per_ip: 3,
            trusted_proxies: vec![IpAddr::from([127, 0, 0, 1])],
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
            public_base_url: lookup("PUBLIC_BASE_URL").unwrap_or(d.public_base_url),
            contact_email: lookup("CONTACT_EMAIL").unwrap_or(d.contact_email),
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
            max_filesize_mb: parse_or(&lookup, "MAX_FILESIZE_MB", d.max_filesize_mb)?,
            max_duration_secs: parse_or(&lookup, "MAX_DURATION_SECS", d.max_duration_secs)?,
            max_zip_mb: parse_or(&lookup, "MAX_ZIP_MB", d.max_zip_mb)?,
            rate_limit_resolve_per_min: parse_or(
                &lookup,
                "RATE_LIMIT_RESOLVE_PER_MIN",
                d.rate_limit_resolve_per_min,
            )?,
            max_streams_per_ip: parse_or(&lookup, "MAX_STREAMS_PER_IP", d.max_streams_per_ip)?,
            trusted_proxies: match lookup("TRUSTED_PROXIES") {
                None => d.trusted_proxies,
                Some(raw) => parse_list(&raw, "TRUSTED_PROXIES")?,
            },
        })
    }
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
    fn bad_value_is_reported_with_its_key() {
        let err = Config::from_lookup(env(&[("MAX_STREAMS_PER_IP", "three")])).unwrap_err();
        assert!(err.to_string().contains("MAX_STREAMS_PER_IP"));
    }
}
