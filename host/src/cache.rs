//! Results that later builds can use again. They live in one folder per user,
//! never in a package: a package someone downloads must not be able to supply
//! what gets linked. The folder can be deleted at any time.

use std::env;
#[cfg(unix)]
use std::ffi::OsString;
use std::fs::{self, File};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::path::Component;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

/// SHA-256, because untrusted source decides what is hashed. With a weaker hash,
/// a plugin could be written to take the place of another module's entry.
pub type Digest = [u8; 32];

pub struct Cache {
    dir: PathBuf,
    /// Bytes to keep. Above it, the entries unused for longest are removed.
    limit: u64,
    stored: AtomicBool,
}

impl Cache {
    /// The cache for one kind of result, or `None` when it can't be used.
    pub fn open(kind: &str, limit: u64) -> Option<Self> {
        let root = safe_root()?;
        Self::at(root.join(kind), limit)
    }

    pub(crate) fn at(dir: PathBuf, limit: u64) -> Option<Self> {
        create(&dir)?;
        Some(Cache {
            dir,
            limit,
            stored: AtomicBool::new(false),
        })
    }

    /// The bytes stored under `key`. A damaged entry counts as missing.
    pub fn load(&self, key: &Digest) -> Option<Vec<u8>> {
        let path = self.path(key);
        // The checksum finds damage and has no secret, so anyone could make a right one.
        #[cfg(unix)]
        {
            let about = fs::symlink_metadata(&path).ok()?;
            (about.is_file() && only_ours(&about)).then_some(())?;
        }
        // Writable, so that the entry can be marked as used.
        let mut options = File::options();
        let mut file = options.read(true).write(true).open(path).ok()?;
        let mut checksum = Digest::default();
        file.read_exact(&mut checksum).ok()?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        if sha256(&[key, &bytes]) != checksum {
            return None;
        }
        // Without it the entry is only removed sooner.
        let _ = file.set_modified(SystemTime::now());
        Some(bytes)
    }

    /// Failing to store costs the next build time and nothing else.
    pub fn store(&self, key: &Digest, bytes: &[u8]) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let unfinished = self
            .dir
            .join(format!("unfinished-{}-{number}", std::process::id()));
        let write = || {
            let mut options = File::options();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let mut file = options.open(&unfinished)?;
            file.write_all(&sha256(&[key, bytes]))?;
            file.write_all(bytes)?;
            drop(file);
            // Other builds see all of an entry or none of it.
            fs::rename(&unfinished, self.path(key))
        };
        if write().is_err() {
            let _ = fs::remove_file(&unfinished);
        }
        self.stored.store(true, Ordering::Relaxed);
    }

    /// Removes the entries unused for longest, if this build added any and the
    /// limit is passed.
    pub fn trim(&self) {
        if !self.stored.load(Ordering::Relaxed) {
            return;
        }
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<_> = entries
            .flatten()
            .filter_map(|entry| {
                let metadata = entry.metadata().ok()?;
                Some((metadata.modified().ok()?, metadata.len(), entry.path()))
            })
            .collect();
        crate::gather::sort_by(&mut files, &Ord::cmp);
        let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
        for (_, size, path) in files {
            if total <= self.limit {
                return;
            }
            // Another build may have removed it already.
            let _ = fs::remove_file(path);
            total -= size;
        }
    }

    fn path(&self, key: &Digest) -> PathBuf {
        let name: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
        self.dir.join(name)
    }
}

/// Makes a folder that only we can use. `None` if there is one that others can change.
fn create(folder: &Path) -> Option<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder).ok()?;
    #[cfg(unix)]
    {
        let about = fs::symlink_metadata(folder).ok()?;
        (about.is_dir() && only_ours(&about)).then_some(())?;
    }
    Some(())
}

/// The folder for everything that Sugu keeps, if nobody else can change what is in it or
/// put another one in its place. What lies there gets linked and run.
fn safe_root() -> Option<PathBuf> {
    let root = root()?;
    #[cfg(unix)]
    let root = follow(&root)?;
    create(&root)?;
    Some(root)
}

/// A new folder for the unfinished parts of one build. They get linked too, so they lie
/// where no script writes. Without a safe place, nobody can guess the name.
pub(crate) fn workspace() -> io::Result<PathBuf> {
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    let builds = safe_root().map(|root| root.join("builds"));
    let builds = builds.filter(|builds| create(builds).is_some());
    // A build that was stopped leaves its folder behind.
    for entry in builds.iter().filter_map(|builds| fs::read_dir(builds).ok()) {
        for entry in entry.flatten() {
            let changed = entry.metadata().and_then(|about| about.modified());
            let age = changed.ok().and_then(|changed| changed.elapsed().ok());
            if age.is_some_and(|age| age > DAY) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    // A cache that can only be read still leaves the temporary folder.
    let inside = builds.and_then(|builds| unique(&builds).ok());
    inside.map_or_else(|| unique(&env::temp_dir()), Ok)
}

const WORKSPACE: &str = "sugu-";

/// Whether a build outside the cache might use a folder of this name.
#[cfg(unix)]
pub(crate) fn is_workspace(name: &str) -> bool {
    // Some disks don't tell capital letters apart.
    let Some((start, number)) = name.split_at_checked(WORKSPACE.len()) else {
        return false;
    };
    let hexadecimal = number.len() == 32 && number.bytes().all(|b| b.is_ascii_hexdigit());
    hexadecimal && start.eq_ignore_ascii_case(WORKSPACE)
}

fn unique(parent: &Path) -> io::Result<PathBuf> {
    loop {
        // The system gives every thread a secret of its own for its hash maps.
        let [a, b] = [0, 1].map(|_| RandomState::new().hash_one(std::process::id()));
        let folder = parent.join(format!("{WORKSPACE}{a:016x}{b:016x}"));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

#[cfg(unix)]
fn user() -> u32 {
    unsafe extern "C" {
        safe fn geteuid() -> u32;
    }
    geteuid()
}

/// Whether nobody else can change this.
#[cfg(unix)]
fn only_ours(about: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    about.uid() == user() && about.mode() & 0o022 == 0
}

/// Whether nobody else can replace what lies in this folder. Its path has no links.
#[cfg(unix)]
fn out_of_reach(folder: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let mut above: Vec<_> = folder.ancestors().collect();
    // From the top, because nobody else gets below a folder that is closed to them. Another
    // disk further down may also be reachable from elsewhere.
    above.reverse();
    let mut closed = None;
    for path in above {
        let Ok(about) = path.symlink_metadata() else {
            return false;
        };
        let (mode, owner) = (about.mode(), about.uid());
        if closed == Some(about.dev()) {
            continue;
        }
        closed = (owner == user() && mode & 0o011 == 0).then_some(about.dev());
        if closed.is_some() {
            continue;
        }
        // In a sticky folder such as `/tmp`, only the owner of something replaces it.
        let shared = mode & 0o022 != 0 && mode & 0o1000 == 0;
        if shared || (owner != 0 && owner != user()) {
            return false;
        }
    }
    true
}

/// Where a path leads, part by part. `None` if somebody else decides about one of them. What
/// doesn't exist yet stays as it is.
#[cfg(unix)]
fn follow(path: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let mut rest: Vec<OsString> = Vec::new();
    let add = |rest: &mut Vec<OsString>, path: &Path| {
        let parts = path.components().rev();
        rest.extend(parts.filter_map(|part| match part {
            Component::Normal(_) | Component::ParentDir => Some(part.as_os_str().to_owned()),
            _ => None,
        }));
    };
    add(&mut rest, path);
    let mut real = PathBuf::from("/");
    let mut links = 0;
    while let Some(part) = rest.pop() {
        if part == ".." {
            real.pop();
            continue;
        }
        if !out_of_reach(&real) {
            return None;
        }
        let next = real.join(&part);
        match next.symlink_metadata() {
            Ok(about) if about.is_symlink() => {
                links += 1;
                // As many as Linux follows.
                if links > 40 || (about.uid() != 0 && about.uid() != user()) {
                    return None;
                }
                let target = fs::read_link(&next).ok()?;
                if target.is_absolute() {
                    real = PathBuf::from("/");
                }
                add(&mut rest, &target);
            }
            Ok(about) if about.is_dir() => real = next,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if rest.iter().any(|part| part == "..") {
                    return None;
                }
                real = next;
                real.extend(rest.into_iter().rev());
                return Some(real);
            }
            _ => return None,
        }
    }
    Some(real)
}

/// The numbers of the folders that hold results, by which the system knows them under any
/// name. Nothing that a script writes may land in one.
#[cfg(unix)]
pub(crate) fn folders() -> Vec<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    // Another start may have other variables, and then uses the default.
    let default = env::home_dir().map(below_home);
    let roots = root().into_iter().chain(default);
    let paths = roots.flat_map(|root| {
        let kinds = fs::read_dir(&root).into_iter().flatten().flatten();
        let kinds: Vec<_> = kinds.map(|kind| kind.path()).collect();
        std::iter::once(root).chain(kinds)
    });
    let about = paths.filter_map(|path| path.metadata().ok());
    let folders = about.filter(|about| about.is_dir());
    folders.map(|about| (about.dev(), about.ino())).collect()
}

/// `$XDG_CACHE_HOME/sugu`, or the platform's own place for caches.
fn root() -> Option<PathBuf> {
    let absolute = |path: PathBuf| path.is_absolute().then_some(path);
    if let Some(caches) = env::var_os("XDG_CACHE_HOME").and_then(|path| absolute(path.into())) {
        return Some(caches.join("sugu"));
    }
    let home = env::var_os("HOME").and_then(|path| absolute(path.into()))?;
    Some(below_home(home))
}

fn below_home(home: PathBuf) -> PathBuf {
    let caches = if cfg!(target_os = "macos") {
        "Library/Caches"
    } else {
        ".cache"
    };
    home.join(caches).join("sugu")
}

/// Hashes the parts one after another (FIPS 180-4).
pub fn sha256(parts: &[&[u8]]) -> Digest {
    let mut state = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut block = [0; 64];
    let mut filled = 0;
    let mut length: u64 = 0;
    let mut feed = |mut bytes: &[u8]| {
        while !bytes.is_empty() {
            let taken = bytes.len().min(block.len() - filled);
            block[filled..filled + taken].copy_from_slice(&bytes[..taken]);
            filled += taken;
            bytes = &bytes[taken..];
            if filled == block.len() {
                compress(&mut state, &block);
                filled = 0;
            }
        }
        filled
    };
    let mut used = 0;
    for part in parts {
        used = feed(part);
        length += part.len() as u64;
    }
    // A one bit, zeros up to 8 bytes before the end of a block, the bit count.
    let mut padding = [0; 72];
    padding[0] = 0x80;
    let zeros_end = (55 + 64 - used) % 64 + 1;
    padding[zeros_end..zeros_end + 8].copy_from_slice(&(length * 8).to_be_bytes());
    feed(&padding[..zeros_end + 8]);

    let mut digest = Digest::default();
    for (out, word) in digest.chunks_exact_mut(4).zip(state) {
        out.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    #[rustfmt::skip]
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut w = [0u32; 64];
    for (word, bytes) in w.iter_mut().zip(block.chunks_exact(4)) {
        *word = u32::from_be_bytes(bytes.try_into().expect("chunks of 4"));
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choice = (e & f) ^ (!e & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(choice)
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        (h, g, f, e) = (g, f, e, d.wrapping_add(t1));
        (d, c, b, a) = (c, b, a, t1.wrapping_add(s0).wrapping_add(majority));
    }
    for (value, added) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *value = value.wrapping_add(added);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn hex(digest: Digest) -> String {
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn sha256_matches_the_published_examples() {
        // NIST's examples, and lengths around the padding's edges by `sha256sum`.
        let cases = [
            (
                String::new(),
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                "abc".into(),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                "a".repeat(55),
                "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318",
            ),
            (
                "a".repeat(56),
                "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a",
            ),
            (
                "a".repeat(64),
                "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb",
            ),
            (
                "a".repeat(1_000_000),
                "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
            ),
        ];
        for (text, expected) in cases {
            let (start, end) = text.as_bytes().split_at(text.len() / 3);
            assert_eq!(hex(sha256(&[start, end])), expected, "{}", text.len());
        }
    }

    #[test]
    fn a_full_cache_drops_what_was_unused_for_longest() {
        let dir = env::temp_dir().join(format!("sugu-cache-test-{}", std::process::id()));
        let entry = [7; 68]; // 100 bytes with its checksum
        let cache = Cache::at(dir.clone(), 250).unwrap();
        let hour = Duration::from_secs(3600);
        for (key, hours_ago) in [([1; 32], 3), ([2; 32], 2), ([3; 32], 1)] {
            cache.store(&key, &entry);
            let file = File::options().write(true).open(cache.path(&key)).unwrap();
            file.set_modified(SystemTime::now() - hour * hours_ago)
                .unwrap();
        }
        // Using the oldest makes it the newest.
        assert_eq!(cache.load(&[1; 32]).unwrap(), entry);
        cache.trim();
        let left = [1, 2, 3].map(|key| cache.load(&[key; 32]).is_some());
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, [true, false, true]);
    }
}
