//! The persistent parse cache: extraction results on disk, keyed by blob and language.
//!
//! A blob id names its content, and extraction is a pure function of content and language
//! (see [`crate::extract::fingerprint`] for what "the same extraction" means), so an entry
//! never needs to be updated, only written once and read many times, by any repository that
//! contains the same blob.
//!
//! # Layout
//!
//! ```text
//! <root>/parse-<version>/<2 hex>/<38 hex>.<language>
//! ```
//!
//! `<version>` hashes the extraction fingerprint and this file's own source, so a build that
//! extracts differently, or encodes differently, never reads another build's entries; other
//! `parse-*` directories are removed when the cache is opened.
//!
//! # Robustness
//!
//! * Every file carries a magic number, the full version, its own key and an xxh3 checksum.
//!   Anything that does not decode exactly (truncated, corrupted, foreign, from another
//!   version) is a miss and is deleted. Decoding is bounds-checked and never panics.
//! * Files are written to a temporary name and renamed into place, so readers see a whole
//!   entry or none; concurrent runs write identical bytes for identical keys.
//! * Parses that hit the time limit are never stored: whether a parse times out depends on
//!   the machine and its load, not on the content.
//! * Nothing here can fail a run. I/O errors are counted and reported, and the blob is
//!   parsed as if there were no cache.
//!
//! # Privacy
//!
//! Entries contain function names and signatures, possibly from private repositories. The
//! directories are created readable by the owner only (`0700`, files `0600` on Unix).

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use xxhash_rust::xxh3::{xxh3_64, xxh3_128};

use super::cache::ParseKey;
use crate::extract::{
    BodyHash, BodySketch, Function, Language, LineSpan, ParseQuality, ParsedFile, SkipReason,
    fingerprint,
};

/// Start of every entry file.
const MAGIC: &[u8; 8] = b"GITOBIT\x01";
/// Prefix of version directories.
const VERSION_PREFIX: &str = "parse-";
/// Prefix of files being written.
const TEMPORARY_PREFIX: &str = ".tmp-";
/// Temporary files older than this were left behind by a crash and may be removed.
const STALE_TEMPORARY: Duration = Duration::from_secs(3600);
/// After exceeding the size limit, entries are removed until the cache is this fraction of it.
const EVICTION_TARGET: f64 = 0.8;
/// The smallest possible encoded function, used to reject absurd counts before allocating.
const MIN_ENCODED_FUNCTION: usize = 4 * 3 + 4 * 2 + 16 + 4 + 1;

/// Where and how big.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheSettings {
    /// The cache's root directory (see [`default_cache_dir`]).
    pub dir: PathBuf,
    /// Above this many bytes, the oldest entries are removed after a run.
    pub max_bytes: u64,
}

/// The default size limit: 1 GiB.
pub const DEFAULT_CACHE_BYTES: u64 = 1 << 30;

/// The operating system's cache directory for this program, if one can be found:
/// `$GIT_OBIT_CACHE_DIR` if set; otherwise `$XDG_CACHE_HOME/git-obit` or
/// `~/.cache/git-obit` on Linux and other Unixes, `~/Library/Caches/git-obit` on macOS,
/// `%LOCALAPPDATA%\git-obit\cache` on Windows.
#[must_use]
pub fn default_cache_dir() -> Option<PathBuf> {
    let non_empty = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(dir) = non_empty("GIT_OBIT_CACHE_DIR") {
        return Some(PathBuf::from(dir));
    }
    if cfg!(windows) {
        return non_empty("LOCALAPPDATA")
            .map(|dir| PathBuf::from(dir).join("git-obit").join("cache"));
    }
    let home = non_empty("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|home| home.join("Library/Caches/git-obit"));
    }
    non_empty("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| home.map(|home| home.join(".cache")))
        .map(|dir| dir.join("git-obit"))
}

/// Removes everything this program ever cached under `dir`; returns the bytes freed.
///
/// Only the cache's own entries are touched (`parse-*` directories), so pointing
/// `GIT_OBIT_CACHE_DIR` at a directory with other content by mistake does not destroy it;
/// `dir` itself is removed if that leaves it empty.
///
/// # Errors
///
/// The first I/O error other than "not found".
pub fn clear_cache(dir: &Path) -> io::Result<u64> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut freed = 0;
    for entry in entries {
        let entry = entry?;
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(VERSION_PREFIX)
        {
            freed += directory_size(&entry.path());
            fs::remove_dir_all(entry.path())?;
        }
    }
    // Only succeeds if nothing else lives there.
    let _ = fs::remove_dir(dir);
    Ok(freed)
}

/// Counters, shared by all worker threads.
#[derive(Debug, Default)]
pub(super) struct StoreCounters {
    pub(super) hits: AtomicUsize,
    pub(super) writes: AtomicUsize,
    pub(super) discarded: AtomicUsize,
    pub(super) errors: AtomicUsize,
    pub(super) evicted_bytes: AtomicU64,
}

/// An opened cache.
#[derive(Debug)]
pub(super) struct Store {
    dir: PathBuf,
    version: u128,
    pub(super) counters: StoreCounters,
    temporary: AtomicUsize,
}

impl Store {
    /// Opens (creating if needed) the cache for this build under `root`, and removes the
    /// caches of other builds.
    pub(super) fn open(root: &Path) -> io::Result<Self> {
        let version = version();
        let name = format!("{VERSION_PREFIX}{version:032x}");
        create_private_dir(root)?;
        let dir = root.join(&name);
        create_private_dir(&dir)?;
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let other = entry.file_name().to_string_lossy().into_owned();
                if other.starts_with(VERSION_PREFIX) && other != name {
                    // Another build's entries can never be read by this one.
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
        Ok(Self {
            dir,
            version,
            counters: StoreCounters::default(),
            temporary: AtomicUsize::new(0),
        })
    }

    fn path_of(&self, (blob, language): ParseKey) -> PathBuf {
        let hex = blob.to_hex();
        let (shard, rest) = hex.split_at(2.min(hex.len()));
        self.dir
            .join(shard)
            .join(format!("{rest}.{}", language.slug()))
    }

    /// The cached parse of `key`, or `None` (a miss, or an entry that did not survive
    /// decoding, which is then deleted).
    pub(super) fn load(&self, key: ParseKey) -> Option<ParsedFile> {
        let path = self.path_of(key);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    self.counters.errors.fetch_add(1, Ordering::Relaxed);
                }
                return None;
            }
        };
        if let Some(parsed) = decode(&bytes, self.version, key) {
            self.counters.hits.fetch_add(1, Ordering::Relaxed);
            Some(parsed)
        } else {
            self.counters.discarded.fetch_add(1, Ordering::Relaxed);
            let _ = fs::remove_file(&path);
            None
        }
    }

    /// Stores a parse, unless it must not be cached.
    pub(super) fn save(&self, key: ParseKey, parsed: &ParsedFile) {
        if !is_cacheable(parsed) {
            return;
        }
        let bytes = encode(parsed, self.version, key);
        let path = self.path_of(key);
        if self.write_atomically(&path, &bytes).is_ok() {
            self.counters.writes.fetch_add(1, Ordering::Relaxed);
        } else {
            self.counters.errors.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn write_atomically(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let directory = path.parent().unwrap_or(&self.dir);
        create_private_dir(directory)?;
        let temporary = directory.join(format!(
            "{TEMPORARY_PREFIX}{}-{}",
            std::process::id(),
            self.temporary.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| {
            let mut file = private_file(&temporary)?;
            file.write_all(bytes)?;
            drop(file);
            fs::rename(&temporary, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
            // Another run may have won the race (Windows refuses to rename over a file);
            // its entry is byte-for-byte the same.
            if path.exists() {
                return Ok(());
            }
        }
        result
    }

    /// Removes the oldest entries until the cache is below `max_bytes` (with some
    /// headroom), and temporary files that a crashed run left behind.
    pub(super) fn enforce_limit(&self, max_bytes: u64) {
        let mut entries: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        let now = SystemTime::now();
        let Ok(shards) = fs::read_dir(&self.dir) else {
            return;
        };
        for shard in shards.flatten() {
            let Ok(files) = fs::read_dir(shard.path()) else {
                continue;
            };
            for file in files.flatten() {
                let Ok(metadata) = file.metadata() else {
                    continue;
                };
                let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                if file
                    .file_name()
                    .to_string_lossy()
                    .starts_with(TEMPORARY_PREFIX)
                {
                    if now.duration_since(modified).unwrap_or_default() > STALE_TEMPORARY {
                        let _ = fs::remove_file(file.path());
                    }
                    continue;
                }
                entries.push((modified, metadata.len(), file.path()));
            }
        }
        let mut total: u64 = entries.iter().map(|(_, size, _)| size).sum();
        if total <= max_bytes {
            return;
        }
        let target = (max_bytes as f64 * EVICTION_TARGET) as u64;
        entries.sort();
        for (_, size, path) in entries {
            if total <= target {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
                self.counters
                    .evicted_bytes
                    .fetch_add(size, Ordering::Relaxed);
            }
        }
    }
}

/// Timeouts depend on the machine, not on the content.
fn is_cacheable(parsed: &ParsedFile) -> bool {
    parsed.quality != ParseQuality::Skipped(SkipReason::TimedOut)
}

/// The version of this build's cache: what extraction does and how this file encodes it.
fn version() -> u128 {
    let mut seed = fingerprint().to_le_bytes().to_vec();
    seed.extend_from_slice(include_str!("store.rs").as_bytes());
    xxh3_128(&seed)
}

fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(dir)
}

fn private_file(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}

fn directory_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => directory_size(&entry.path()),
            Ok(_) => entry.metadata().map_or(0, |metadata| metadata.len()),
            Err(_) => 0,
        })
        .sum()
}

// --- Encoding -------------------------------------------------------------------------------

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(u32::try_from(bytes.len()).unwrap_or(u32::MAX)).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn quality_code(quality: ParseQuality) -> u8 {
    match quality {
        ParseQuality::Clean => 0,
        ParseQuality::LocalErrors => 1,
        ParseQuality::SyntaxErrors => 2,
        ParseQuality::Skipped(SkipReason::Binary) => 3,
        ParseQuality::Skipped(SkipReason::TooLarge) => 4,
        ParseQuality::Skipped(SkipReason::TimedOut) => 5,
        ParseQuality::Skipped(SkipReason::Generated) => 6,
    }
}

fn quality_from_code(code: u8) -> Option<ParseQuality> {
    Some(match code {
        0 => ParseQuality::Clean,
        1 => ParseQuality::LocalErrors,
        2 => ParseQuality::SyntaxErrors,
        3 => ParseQuality::Skipped(SkipReason::Binary),
        4 => ParseQuality::Skipped(SkipReason::TooLarge),
        6 => ParseQuality::Skipped(SkipReason::Generated),
        // Timeouts are never stored; one on disk is not ours.
        _ => return None,
    })
}

fn encode(parsed: &ParsedFile, version: u128, (blob, language): ParseKey) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + parsed.functions.len() * 128);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&version.to_le_bytes());
    put_bytes(&mut out, blob.to_hex().as_bytes());
    put_bytes(&mut out, language.slug().as_bytes());
    put_bytes(&mut out, parsed.language.slug().as_bytes());
    out.push(quality_code(parsed.quality));
    out.extend_from_slice(
        &(u32::try_from(parsed.functions.len()).unwrap_or(u32::MAX)).to_le_bytes(),
    );
    for function in &parsed.functions {
        put_bytes(&mut out, function.name.as_bytes());
        put_bytes(&mut out, function.qualified_name.as_bytes());
        put_bytes(&mut out, function.signature.as_bytes());
        out.extend_from_slice(&function.lines.start.to_le_bytes());
        out.extend_from_slice(&function.lines.end.to_le_bytes());
        out.extend_from_slice(&function.body_hash.as_u128().to_le_bytes());
        out.extend_from_slice(&function.body_tokens.to_le_bytes());
        let sketch = function.body_sketch.as_slice();
        out.push(u8::try_from(sketch.len()).unwrap_or(u8::MAX));
        for value in sketch {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    let checksum = xxh3_64(&out);
    out.extend_from_slice(&checksum.to_le_bytes());
    out
}

/// A bounds-checked reader: every accessor returns `None` past the end.
struct Cursor<'a> {
    bytes: &'a [u8],
}

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        if count > self.bytes.len() {
            return None;
        }
        let (taken, rest) = self.bytes.split_at(count);
        self.bytes = rest;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.array::<1>()?[0])
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.array()?))
    }

    fn u128(&mut self) -> Option<u128> {
        Some(u128::from_le_bytes(self.array()?))
    }

    fn string(&mut self) -> Option<String> {
        let length = usize::try_from(self.u32()?).ok()?;
        String::from_utf8(self.take(length)?.to_vec()).ok()
    }
}

fn decode(bytes: &[u8], version: u128, (blob, language): ParseKey) -> Option<ParsedFile> {
    let (body, checksum) = bytes.split_at_checked(bytes.len().checked_sub(8)?)?;
    if xxh3_64(body).to_le_bytes() != checksum {
        return None;
    }
    let mut cursor = Cursor { bytes: body };
    if cursor.take(MAGIC.len())? != MAGIC || cursor.u128()? != version {
        return None;
    }
    if cursor.string()? != blob.to_hex() || cursor.string()? != language.slug() {
        return None; // A file under the wrong name: not ours to trust.
    }
    let parsed_language = Language::from_slug(&cursor.string()?)?;
    let quality = quality_from_code(cursor.u8()?)?;
    let count = usize::try_from(cursor.u32()?).ok()?;
    if count > cursor.bytes.len() / MIN_ENCODED_FUNCTION {
        return None;
    }
    let mut functions = Vec::with_capacity(count);
    for _ in 0..count {
        functions.push(Function {
            name: cursor.string()?,
            qualified_name: cursor.string()?,
            signature: cursor.string()?,
            lines: LineSpan {
                start: cursor.u32()?,
                end: cursor.u32()?,
            },
            body_hash: BodyHash::from_u128(cursor.u128()?),
            body_tokens: cursor.u32()?,
            body_sketch: {
                let length = usize::from(cursor.u8()?);
                let values = (0..length)
                    .map(|_| cursor.u32())
                    .collect::<Option<Vec<u32>>>()?;
                BodySketch::from_sorted(values)?
            },
        });
    }
    if !cursor.bytes.is_empty() {
        return None;
    }
    Some(ParsedFile {
        language: parsed_language,
        functions,
        quality,
    })
}

/// For tests elsewhere in the crate: the blob id as a cache key.
#[cfg(test)]
pub(super) fn key_for(hex: &str, language: Language) -> ParseKey {
    (crate::history::BlobId::from_hex(hex).unwrap(), language)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::extract;

    const BLOB: &str = "0123456789abcdef0123456789abcdef01234567";

    fn sample() -> ParsedFile {
        extract(
            Language::Rust,
            "impl Config {\n    fn parse(&self) -> u32 { let x = 1; x + 2 }\n}\nfn größe() {}\n"
                .as_bytes(),
        )
        .unwrap()
    }

    #[test]
    fn entries_round_trip() {
        let key = key_for(BLOB, Language::Rust);
        let parsed = sample();
        assert_eq!(decode(&encode(&parsed, 7, key), 7, key), Some(parsed));
    }

    #[test]
    fn every_truncation_and_every_flipped_byte_is_rejected_without_panicking() {
        let key = key_for(BLOB, Language::Rust);
        let bytes = encode(&sample(), 7, key);
        for end in 0..bytes.len() {
            assert_eq!(decode(&bytes[..end], 7, key), None, "truncated at {end}");
        }
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0x5a;
            assert_eq!(decode(&damaged, 7, key), None, "flipped byte {at}");
        }
    }

    #[test]
    fn entries_of_other_versions_keys_or_languages_are_rejected() {
        let key = key_for(BLOB, Language::Rust);
        let bytes = encode(&sample(), 7, key);
        assert_eq!(decode(&bytes, 8, key), None);
        assert_eq!(
            decode(&bytes, 7, key_for(&"f".repeat(40), Language::Rust)),
            None
        );
        assert_eq!(decode(&bytes, 7, key_for(BLOB, Language::Go)), None);
        assert_eq!(decode(b"", 7, key), None);
        assert_eq!(decode(&[0xff; 100], 7, key), None);
    }

    #[test]
    fn a_checksummed_but_absurd_count_is_rejected_before_allocating() {
        let key = key_for(BLOB, Language::Rust);
        let mut bytes = encode(
            &ParsedFile::skipped(Language::Rust, SkipReason::Binary),
            7,
            key,
        );
        bytes.truncate(bytes.len() - 8);
        let count_at = bytes.len() - 4;
        bytes[count_at..].copy_from_slice(&u32::MAX.to_le_bytes());
        let checksum = xxh3_64(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        assert_eq!(decode(&bytes, 7, key), None);
    }

    #[test]
    fn timeouts_are_never_stored() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let key = key_for(BLOB, Language::Rust);
        store.save(
            key,
            &ParsedFile::skipped(Language::Rust, SkipReason::TimedOut),
        );
        assert_eq!(store.load(key), None);
        store.save(key, &sample());
        assert_eq!(store.load(key), Some(sample()));
    }

    #[test]
    fn corrupt_files_are_misses_and_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let key = key_for(BLOB, Language::Rust);
        store.save(key, &sample());
        let path = store.path_of(key);
        fs::write(&path, b"garbage").unwrap();
        assert_eq!(store.load(key), None);
        assert!(!path.exists());
        assert_eq!(store.counters.discarded.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn other_versions_are_cleared_on_open_and_clear_cache_removes_everything() {
        let dir = tempfile::tempdir().unwrap();
        let stale = dir.path().join("parse-00000000000000000000000000000000");
        fs::create_dir_all(stale.join("ab")).unwrap();
        fs::write(stale.join("ab/cd.rust"), b"old").unwrap();
        fs::write(dir.path().join("unrelated.txt"), b"keep me").unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(!stale.exists());
        store.save(key_for(BLOB, Language::Rust), &sample());
        assert!(clear_cache(dir.path()).unwrap() > 0);
        assert!(dir.path().join("unrelated.txt").exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn the_cache_is_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        let store = Store::open(&root).unwrap();
        let key = key_for(BLOB, Language::Rust);
        store.save(key, &sample());
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&root), 0o700);
        assert_eq!(mode(&store.dir), 0o700);
        assert_eq!(mode(store.path_of(key).parent().unwrap()), 0o700);
        assert_eq!(mode(&store.path_of(key)), 0o600);
    }

    #[test]
    fn the_size_limit_evicts_the_oldest_entries() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        for n in 0..20_u32 {
            store.save(key_for(&format!("{n:040x}"), Language::Rust), &sample());
        }
        let size = |store: &Store| directory_size(&store.dir);
        let before = size(&store);
        store.enforce_limit(before / 2);
        assert!(
            size(&store) <= before / 2,
            "{} > {}",
            size(&store),
            before / 2
        );
        assert!(store.counters.evicted_bytes.load(Ordering::Relaxed) > 0);
    }

    #[test]
    fn the_default_directory_follows_the_environment_conventions() {
        // Only checks the shape; the environment of the test process is not ours to change.
        if let Some(dir) = default_cache_dir() {
            assert!(dir.is_absolute() || std::env::var_os("GIT_OBIT_CACHE_DIR").is_some());
        }
    }
}
