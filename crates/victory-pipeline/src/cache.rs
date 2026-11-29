use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};

use crate::Converter;

/// Identifies one conversion result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CacheKey(blake3::Hash);

impl CacheKey {
    pub fn new(converter: &dyn Converter, input: &[u8]) -> Self {
        let mut h = blake3::Hasher::new();
        h.update(converter.id().as_bytes());
        h.update(&[0]);
        h.update(&converter.version().to_le_bytes());
        h.update(input);
        CacheKey(h.finalize())
    }

    pub fn to_hex(&self) -> String {
        self.0.to_hex().to_string()
    }
}

/// Content-addressed store under the user's cache directory.
#[derive(Debug, Clone)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    /// Opens (creating) a cache at `root`. Refuses locations inside the repo.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        victory_core::ensure_outside_repo(&root)?;
        std::fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
        Ok(Cache { root })
    }

    pub fn path_for(&self, key: &CacheKey) -> PathBuf {
        let hex = key.to_hex();
        self.root.join(&hex[..2]).join(&hex[2..])
    }

    /// Where the failure for `key` is kept ([`Converter::failures_are_final`]):
    /// beside its output's place, so one key versions both.
    pub fn failure_path_for(&self, key: &CacheKey) -> PathBuf {
        let mut path = self.path_for(key).into_os_string();
        path.push(".failed");
        PathBuf::from(path)
    }

    /// Returns the cached output for `input`, converting it first if needed.
    ///
    /// For a converter whose failures are final, a failure is kept too and
    /// returned again, as the same error, without converting again.
    pub fn get_or_convert(&self, converter: &dyn Converter, input: &[u8]) -> Result<PathBuf> {
        let key = CacheKey::new(converter, input);
        let path = self.path_for(&key);
        if path.is_file() {
            tracing::trace!(converter = converter.id(), key = %key.to_hex(), "cache hit");
            return Ok(path);
        }
        let context = || format!("converter {} v{}", converter.id(), converter.version());
        let failures = converter.failures_are_final().then(|| self.failure_path_for(&key));
        // (A negative entry that does not read back is converted again.)
        if let Some(why) = failures.as_ref().and_then(|f| std::fs::read(f).ok()) {
            tracing::trace!(converter = converter.id(), key = %key.to_hex(), "cached failure");
            return Err(anyhow::Error::msg(String::from_utf8_lossy(&why).into_owned())).with_context(context);
        }
        let output = match converter.convert(input) {
            Ok(output) => output,
            Err(e) => {
                if let Some(failed) = &failures {
                    // Best effort: an unwritten failure only costs a conversion.
                    let why = format!("{e:#}");
                    if let Err(w) = publish(failed, why.as_bytes()) {
                        tracing::debug!(error = %w, "failure not cached");
                    }
                }
                return Err(e).with_context(context);
            }
        };
        publish(&path, &output)?;
        Ok(path)
    }
}

/// Writes `bytes` at `path` through a staging file, so that readers never see
/// part of them.
fn publish(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().expect("hashed path has a parent");
    std::fs::create_dir_all(dir)?;
    let (tmp, mut file) = tempfile_in(dir)?;
    let written = file.write_all(bytes);
    drop(file);
    let published = written.and_then(|()| std::fs::rename(&tmp, path));
    if published.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    published
}

fn tempfile_in(dir: &Path) -> io::Result<(PathBuf, File)> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    create_tempfile_in(dir, &COUNTER)
}

fn create_tempfile_in(dir: &Path, counter: &AtomicU64) -> io::Result<(PathBuf, File)> {
    // An interrupted writer can leave a file behind, and process IDs are
    // reused. Keep it intact and try a new name rather than failing a miss.
    for _ in 0..128 {
        let n = counter.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".tmp-{}-{n}", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not create a unique cache staging file after 128 attempts",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Upper {
        version: u32,
        runs: AtomicUsize,
    }

    impl Converter for Upper {
        fn id(&self) -> &'static str {
            "test.upper"
        }
        fn version(&self) -> u32 {
            self.version
        }
        fn convert(&self, input: &[u8]) -> Result<Vec<u8>> {
            self.runs.fetch_add(1, Ordering::Relaxed);
            Ok(input.to_ascii_uppercase())
        }
    }

    #[test]
    fn converts_once_then_hits() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache::open(tmp.path().join("cache")).unwrap();
        let conv = Upper {
            version: 1,
            runs: AtomicUsize::new(0),
        };
        let a = cache.get_or_convert(&conv, b"abc").unwrap();
        let b = cache.get_or_convert(&conv, b"abc").unwrap();
        assert_eq!(a, b);
        assert_eq!(std::fs::read(&a).unwrap(), b"ABC");
        assert_eq!(conv.runs.load(Ordering::Relaxed), 1);
    }

    /// Refuses inputs starting with `!`; `final_` says whether that is final.
    struct Picky {
        final_: bool,
        version: u32,
        runs: AtomicUsize,
    }

    impl Converter for Picky {
        fn id(&self) -> &'static str {
            "test.picky"
        }
        fn version(&self) -> u32 {
            self.version
        }
        fn convert(&self, input: &[u8]) -> Result<Vec<u8>> {
            self.runs.fetch_add(1, Ordering::Relaxed);
            if input.starts_with(b"!") {
                return Err(anyhow::anyhow!("the bang").context("refused"));
            }
            Ok(input.to_vec())
        }
        fn failures_are_final(&self) -> bool {
            self.final_
        }
    }

    fn picky(final_: bool, version: u32) -> Picky {
        Picky {
            final_,
            version,
            runs: AtomicUsize::new(0),
        }
    }

    #[test]
    fn final_failures_are_cached_and_returned_again() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache::open(tmp.path().join("cache")).unwrap();
        let conv = picky(true, 1);
        let first = format!("{:#}", cache.get_or_convert(&conv, b"!x").unwrap_err());
        let second = format!("{:#}", cache.get_or_convert(&conv, b"!x").unwrap_err());
        assert_eq!(first, "converter test.picky v1: refused: the bang");
        assert_eq!(first, second, "the same error comes back");
        assert_eq!(conv.runs.load(Ordering::Relaxed), 1, "the second came from the negative entry");
        let key = CacheKey::new(&conv, b"!x");
        assert!(cache.failure_path_for(&key).is_file());
        assert!(!cache.path_for(&key).exists());

        // Other inputs and other versions convert as before.
        assert!(cache.get_or_convert(&conv, b"ok").is_ok());
        assert_eq!(conv.runs.load(Ordering::Relaxed), 2);
        let v2 = picky(true, 2);
        assert!(cache.get_or_convert(&v2, b"!x").is_err());
        assert_eq!(v2.runs.load(Ordering::Relaxed), 1, "a new version converts again");

        // A negative entry that does not read back is converted again.
        std::fs::remove_file(cache.failure_path_for(&key)).unwrap();
        std::fs::create_dir(cache.failure_path_for(&key)).unwrap();
        assert!(cache.get_or_convert(&conv, b"!x").is_err());
        assert_eq!(conv.runs.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn other_failures_are_not_cached() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache::open(tmp.path().join("cache")).unwrap();
        let conv = picky(false, 1);
        assert!(cache.get_or_convert(&conv, b"!x").is_err());
        assert!(cache.get_or_convert(&conv, b"!x").is_err());
        assert_eq!(conv.runs.load(Ordering::Relaxed), 2);
        assert!(!cache.failure_path_for(&CacheKey::new(&conv, b"!x")).exists());
    }

    #[test]
    fn failed_publication_removes_the_staging_file() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache::open(tmp.path().join("cache")).unwrap();
        let conv = Upper {
            version: 1,
            runs: AtomicUsize::new(0),
        };
        let path = cache.path_for(&CacheKey::new(&conv, b"abc"));
        std::fs::create_dir_all(&path).unwrap();

        assert!(cache.get_or_convert(&conv, b"abc").is_err());
        assert!(path.is_dir());
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            1
        );
    }

    #[test]
    fn staging_retries_collisions_without_changing_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let counter = AtomicU64::new(0);
        for n in 0..2 {
            std::fs::write(
                dir.path().join(format!(".tmp-{}-{n}", std::process::id())),
                b"stale",
            )
            .unwrap();
        }

        let (path, mut file) = create_tempfile_in(dir.path(), &counter).unwrap();
        file.write_all(b"fresh").unwrap();
        drop(file);
        assert_eq!(
            path.file_name().unwrap(),
            format!(".tmp-{}-2", std::process::id()).as_str()
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"fresh");
        for n in 0..2 {
            assert_eq!(
                std::fs::read(dir.path().join(format!(".tmp-{}-{n}", std::process::id()))).unwrap(),
                b"stale"
            );
        }
        assert_eq!(counter.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn staging_collision_retries_are_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let counter = AtomicU64::new(0);
        for n in 0..128 {
            std::fs::write(
                dir.path().join(format!(".tmp-{}-{n}", std::process::id())),
                b"stale",
            )
            .unwrap();
        }

        let error = create_tempfile_in(dir.path(), &counter).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(counter.load(Ordering::Relaxed), 128);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 128);
    }

    #[test]
    fn staging_does_not_retry_other_io_errors() {
        let dir = tempfile::tempdir().unwrap();
        let counter = AtomicU64::new(0);
        let missing = dir.path().join("missing");

        let error = create_tempfile_in(&missing, &counter).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(counter.load(Ordering::Relaxed), 1);
        assert!(!missing.exists());
    }

    #[test]
    fn version_bump_invalidates() {
        let v1 = Upper {
            version: 1,
            runs: AtomicUsize::new(0),
        };
        let v2 = Upper {
            version: 2,
            runs: AtomicUsize::new(0),
        };
        assert_ne!(CacheKey::new(&v1, b"x"), CacheKey::new(&v2, b"x"));
    }

    #[test]
    fn refuses_cache_inside_repo() {
        let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("cache");
        assert!(Cache::open(inside).is_err());
    }
}
