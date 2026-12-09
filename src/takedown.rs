//! The takedown list: posts PasteGo no longer analyses, after a valid
//! copyright request (the promise of the `/ban-quyen` page).
//!
//! A plain text file (`TAKEDOWN_FILE`), one post per line:
//!
//! ```text
//! # 2026-12-01 request from …  (comments start with #)
//! tiktok:7301234567890123456
//! instagram:DAbC123xyz
//! ```
//!
//! The id is the one the extractor returns (`/api/resolve` answers it as
//! `"id"`), not something read off the link by hand: an Instagram link and
//! its post can be written several ways. `scripts/takedown-key.sh <link>`
//! prints the exact line to add.
//!
//! The file is read at startup, then checked every [`RELOAD_EVERY`]: a
//! changed file is read again and replaces the list as a whole. If it cannot
//! be read (deleted, half-written), the previous list stays. To empty the
//! list, empty the file.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use crate::platform::Platform;

/// How often the file is looked at (only its size and date: cheap).
pub const RELOAD_EVERY: Duration = Duration::from_secs(60);

/// `(platform, id)` pairs.
type Entries = HashSet<(Platform, String)>;

/// What tells us the file changed: modification time + size.
type Stamp = (SystemTime, u64);

/// The list, shared by every request.
pub struct Takedowns {
    file: Option<PathBuf>,
    state: RwLock<State>,
}

#[derive(Default)]
struct State {
    entries: Arc<Entries>,
    stamp: Option<Stamp>,
    /// Already warned that the file cannot be read (warn once, not every minute).
    unreadable: bool,
}

impl Takedowns {
    /// No list at all (`TAKEDOWN_FILE` not set).
    pub fn none() -> Self {
        Self {
            file: None,
            state: RwLock::default(),
        }
    }

    /// The list in `file`, read now. A missing file is an empty list (with a
    /// warning): the server still starts.
    pub fn from_file(file: impl Into<PathBuf>) -> Self {
        let list = Self {
            file: Some(file.into()),
            state: RwLock::default(),
        };
        list.reload_if_changed();
        list
    }

    /// Is this post on the list?
    pub fn contains(&self, platform: Platform, id: &str) -> bool {
        let state = self.state.read().expect("lock never poisoned");
        // Building the key needs an owned `String`; the list is tiny and the
        // check runs once per analysis, so the allocation does not matter.
        state.entries.contains(&(platform, id.to_owned()))
    }

    /// Number of posts on the list.
    pub fn len(&self) -> usize {
        self.state
            .read()
            .expect("lock never poisoned")
            .entries
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Read the file again if its date or size changed. Returns `true` when
    /// a new list was taken.
    pub fn reload_if_changed(&self) -> bool {
        let Some(file) = &self.file else {
            return false;
        };
        let stamp = match stamp_of(file) {
            Ok(stamp) => stamp,
            Err(e) => return self.unreadable(file, &e),
        };
        if self.state.read().expect("lock never poisoned").stamp == Some(stamp) {
            return false;
        }
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(e) => return self.unreadable(file, &e),
        };
        let (entries, bad_lines) = parse(&text);
        for line in &bad_lines {
            tracing::warn!(file = %file.display(), line, "takedown file: line ignored (expected platform:id)");
        }
        tracing::info!(entries = entries.len(), "takedown list loaded");
        let mut state = self.state.write().expect("lock never poisoned");
        state.entries = Arc::new(entries);
        state.stamp = Some(stamp);
        state.unreadable = false;
        true
    }

    /// Keep the current list; warn the first time.
    fn unreadable(&self, file: &Path, error: &std::io::Error) -> bool {
        let mut state = self.state.write().expect("lock never poisoned");
        if !state.unreadable {
            tracing::warn!(
                file = %file.display(),
                %error,
                kept = state.entries.len(),
                "takedown file unreadable; keeping the current list"
            );
            state.unreadable = true;
        }
        false
    }

    /// Check the file every [`RELOAD_EVERY`] in the background.
    pub fn spawn_reload(self: &Arc<Self>) {
        if self.file.is_none() {
            return;
        }
        let list = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(RELOAD_EVERY);
            ticks.tick().await; // the first tick is immediate: already read
            loop {
                ticks.tick().await;
                // File I/O is blocking; the file is tiny, but keep it off the
                // async threads anyway.
                let list = Arc::clone(&list);
                let _ = tokio::task::spawn_blocking(move || list.reload_if_changed()).await;
            }
        });
    }
}

fn stamp_of(file: &Path) -> std::io::Result<Stamp> {
    let meta = std::fs::metadata(file)?;
    Ok((meta.modified()?, meta.len()))
}

/// The entries of a list file, and the numbers (from 1) of lines that are
/// neither empty, a `#` comment, nor `platform:id`.
pub fn parse(text: &str) -> (Entries, Vec<usize>) {
    let mut entries = Entries::new();
    let mut bad = Vec::new();
    for (n, line) in text.lines().enumerate() {
        // A comment may also follow an entry: `tiktok:123  # request 12`.
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        match parse_entry(line) {
            Some(entry) => {
                entries.insert(entry);
            }
            None => bad.push(n + 1),
        }
    }
    (entries, bad)
}

fn parse_entry(line: &str) -> Option<(Platform, String)> {
    let (platform, id) = line.split_once(':')?;
    let platform = match platform.trim().to_ascii_lowercase().as_str() {
        "tiktok" => Platform::TikTok,
        "instagram" => Platform::Instagram,
        "facebook" => Platform::Facebook,
        "youtube" => Platform::YouTube,
        "x" | "twitter" => Platform::X,
        _ => return None,
    };
    let id = id.trim();
    let ok = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    ok.then(|| (platform, id.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entries_comments_and_reports_bad_lines() {
        let (entries, bad) = parse(
            "# list\n\
             \n\
             tiktok:7301234567890123456\n\
             Instagram : DAbC123xyz   # request 2\n\
             facebook:1234567890\n\
             youtube:iUhKSn4tEgk\n\
             x:2130244242207645826\n\
             vimeo:123\n\
             tiktok:\n\
             just text\n\
             tiktok:has space\n",
        );
        assert_eq!(entries.len(), 5);
        assert!(entries.contains(&(Platform::TikTok, "7301234567890123456".into())));
        assert!(entries.contains(&(Platform::Instagram, "DAbC123xyz".into())));
        assert!(entries.contains(&(Platform::Facebook, "1234567890".into())));
        assert!(entries.contains(&(Platform::YouTube, "iUhKSn4tEgk".into())));
        assert!(entries.contains(&(Platform::X, "2130244242207645826".into())));
        assert_eq!(bad, vec![8, 9, 10, 11]);
    }

    #[test]
    fn ids_are_case_sensitive() {
        // Instagram shortcodes differ by case.
        let (entries, _) = parse("instagram:DAbC\n");
        assert!(!entries.contains(&(Platform::Instagram, "dabc".into())));
    }

    #[test]
    fn no_file_means_an_empty_list() {
        let list = Takedowns::none();
        assert!(list.is_empty());
        assert!(!list.contains(Platform::TikTok, "1"));
        assert!(!list.reload_if_changed());
    }
}
