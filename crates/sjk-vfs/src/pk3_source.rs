//! Opened PK3s: each archive's directory is read once for the whole process while
//! anything still mounts it, and its files are read without a lock.
//!
//! A join, a map change and the menu's return each mount the whole installation again,
//! and a few folders are probed several times over within one mount. Reading 568 PK3s'
//! directories (164,000 files) took Sol's PC most of a second each time, and the menu
//! world's copy stayed in memory beside the match's. An archive opened again while its
//! file is unchanged (its length and modification time) is now the one already open.
//!
//! Reads used to lock the archive while they inflated a file, so the workers that load
//! a map's textures, nearly all from the same few retail archives, waited for each other,
//! and a read on the render thread waited for all of them. The directory is shared and
//! the file read by position, so every read now works on its own.

use super::*;
use std::io::{Seek, SeekFrom};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::SystemTime;

/// What a file must keep for its directory, read earlier, to stand for it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stamp {
    length: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    fn of(metadata: &fs::Metadata) -> Self {
        Self {
            length: metadata.len(),
            modified: metadata.modified().ok(),
        }
    }
}

type OpenArchives = HashMap<PathBuf, (Stamp, Weak<Pk3Source>)>;

/// The archives something mounts now, by the absolute path they were opened with.
static OPEN: Mutex<Option<OpenArchives>> = Mutex::new(None);

fn open_archives() -> MutexGuard<'static, Option<OpenArchives>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How much of a directory is read at a time while an archive is opened.
const READ_AHEAD: usize = 64 * 1024;

/// An archive's file read from a position of its own: its clones share the handle and
/// nothing else, so they read at the same time.
struct ArchiveFile {
    file: Arc<File>,
    length: u64,
    position: u64,
    /// While the archive is opened, the bytes read ahead and where they start: the
    /// directory is parsed in reads of a few bytes, each a system call without this.
    /// A clone has none and reads what it is asked for.
    ahead: Option<(u64, Vec<u8>)>,
}

impl Clone for ArchiveFile {
    fn clone(&self) -> Self {
        Self {
            file: Arc::clone(&self.file),
            length: self.length,
            position: self.position,
            ahead: None,
        }
    }
}

#[cfg(windows)]
fn read_at(file: &File, bytes: &mut [u8], position: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, bytes, position)
}

#[cfg(unix)]
fn read_at(file: &File, bytes: &mut [u8], position: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, bytes, position)
}

impl Read for ArchiveFile {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let read = match &mut self.ahead {
            Some((start, bytes)) if output.len() < READ_AHEAD => {
                let held = |start: u64, bytes: &[u8]| {
                    self.position >= start && self.position < start + bytes.len() as u64
                };
                if !held(*start, bytes) {
                    bytes.resize(READ_AHEAD, 0);
                    *start = self.position;
                    let filled = read_at(&self.file, bytes, self.position)?;
                    bytes.truncate(filled);
                }
                let from = (self.position - *start) as usize;
                let count = output.len().min(bytes.len().saturating_sub(from));
                output[..count].copy_from_slice(&bytes[from..from + count]);
                count
            }
            _ => read_at(&self.file, output, self.position)?,
        };
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for ArchiveFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => self.length.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        };
        self.position = target.ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "seek before the file's start")
        })?;
        Ok(self.position)
    }
}

/// One PK3's directory and file.
pub(super) struct Pk3Source {
    pub(super) name: Arc<str>,
    archive_path: PathBuf,
    entries: HashMap<VirtualPath, usize>,
    /// Never read from: every read clones it, which shares the directory.
    archive: zip::ZipArchive<ArchiveFile>,
    /// The mounts of an archive opened once are one source to the caches.
    pub(super) cache_identity: u64,
    /// The checksum servers list it by, once asked for.
    checksum: OnceLock<Option<i32>>,
    /// Its key in [`OPEN`], when it is there.
    opened_as: Option<PathBuf>,
}

impl Pk3Source {
    /// The archive at `path`, the one already open if its file has not changed since.
    pub(super) fn shared(path: &Path) -> Result<Arc<Self>, VfsError> {
        let stamp = path
            .is_absolute()
            .then(|| fs::metadata(path).ok().map(|found| Stamp::of(&found)))
            .flatten();
        let Some(stamp) = stamp else {
            // A relative path names another file once the working directory changes, and
            // a file that cannot be told from its successor is not kept either.
            return Self::open(path, |_| true).map(Arc::new);
        };
        if let Some((opened, source)) = open_archives().as_ref().and_then(|open| open.get(path))
            && *opened == stamp
            && let Some(source) = source.upgrade()
        {
            return Ok(source);
        }
        let mut source = Self::open(path, |_| true)?;
        source.opened_as = Some(path.to_owned());
        let source = Arc::new(source);
        open_archives()
            .get_or_insert_default()
            .insert(path.to_owned(), (stamp, Arc::downgrade(&source)));
        Ok(source)
    }

    pub(super) fn open(
        archive_path: &Path,
        mut keep: impl FnMut(&VirtualPath) -> bool,
    ) -> Result<Self, VfsError> {
        let archive_path = archive_path.canonicalize().map_err(|source| VfsError::Io {
            operation: "canonicalize PK3",
            path: archive_path.to_owned(),
            source,
        })?;
        let io_error = |source| VfsError::Io {
            operation: "open PK3",
            path: archive_path.clone(),
            source,
        };
        let file = File::open(&archive_path).map_err(io_error)?;
        let length = file.metadata().map_err(io_error)?.len();
        let archive = zip::ZipArchive::new(ArchiveFile {
            file: Arc::new(file),
            length,
            position: 0,
            ahead: Some((0, Vec::new())),
        })
        .map_err(|source| VfsError::Zip {
            path: archive_path.clone(),
            source,
        })?
        // Without the bytes read ahead.
        .clone();
        let mut entries = HashMap::with_capacity(archive.len());

        // Like OpenJK codemp FS_LoadZipFile, mount from the central directory.
        // Opening each local header here makes an unused broken map prevent
        // startup. Payload/header validation belongs in read(). file_names()
        // and by_index() use the same central-directory index order.
        for (index, name) in archive.file_names().enumerate() {
            if name.ends_with(['/', '\\']) {
                continue;
            }

            let virtual_path =
                VirtualPath::new(name).map_err(|source| VfsError::InvalidArchivePath {
                    archive: archive_path.clone(),
                    entry: name.to_owned(),
                    source,
                })?;
            if !keep(&virtual_path) {
                continue;
            }
            // A later entry wins, matching the VFS mount precedence rule.
            entries.insert(virtual_path, index);
        }

        let name: Arc<str> = archive_path.to_string_lossy().into_owned().into();
        Ok(Self {
            name,
            archive_path,
            entries,
            archive,
            cache_identity: cache_identity::next(),
            checksum: OnceLock::new(),
            opened_as: None,
        })
        .inspect(|_| {
            LIVE_PK3_ARCHIVES.fetch_add(1, Ordering::Relaxed);
        })
    }
}

impl Drop for Pk3Source {
    fn drop(&mut self) {
        LIVE_PK3_ARCHIVES.fetch_sub(1, Ordering::Relaxed);
        if let Some(path) = &self.opened_as
            && let Some(open) = open_archives().as_mut()
            // A changed file opened since has taken the entry.
            && open.get(path).is_some_and(|(_, source)| source.strong_count() == 0)
        {
            open.remove(path);
        }
    }
}

impl AssetSourceBackend for Pk3Source {
    fn cacheable(&self) -> bool {
        true
    }
    fn read(&self, path: &VirtualPath, max_bytes: u64) -> Result<Option<Vec<u8>>, VfsError> {
        let Some(index) = self.entries.get(path).copied() else {
            return Ok(None);
        };
        let mut archive = self.archive.clone();
        let mut entry = archive.by_index(index).map_err(|source| VfsError::Zip {
            path: self.archive_path.clone(),
            source,
        })?;
        ensure_size(path, entry.size(), max_bytes)?;

        let mut bytes = Vec::with_capacity(entry.size().min(usize::MAX as u64) as usize);
        entry
            .by_ref()
            .take(size_limit(path, max_bytes).saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|source| VfsError::Io {
                operation: "decompress PK3 asset",
                path: self.archive_path.clone(),
                source,
            })?;
        ensure_size(path, bytes.len() as u64, max_bytes)?;
        Ok(Some(bytes))
    }

    fn contains(&self, path: &VirtualPath) -> bool {
        self.entries.contains_key(path)
    }

    fn size(&self, path: &VirtualPath) -> Option<u64> {
        let index = self.entries.get(path).copied()?;
        // The raw entry: its header gives the size, nothing is inflated.
        Some(self.archive.clone().by_index_raw(index).ok()?.size())
    }

    fn entry_count(&self) -> usize {
        self.entries.len()
    }

    fn pk3_checksum(&self) -> Option<(i32, &Path)> {
        let checksum = self.checksum.get_or_init(|| {
            let entry_crcs = pk3_fingerprint::catalog(self.archive.clone()).ok()?;
            Some(Pk3Fingerprint { entry_crcs }.checksum())
        });
        Some(((*checksum)?, &self.archive_path))
    }

    fn append_paths(&self, output: &mut BTreeSet<VirtualPath>) {
        output.extend(self.entries.keys().cloned());
    }

    fn original_name(&self, path: &VirtualPath) -> Option<String> {
        let index = self.entries.get(path).copied()?;
        self.archive
            .name_for_index(index)
            .map(|name| name.replace('\\', "/"))
    }

    fn append_in_order(&self, output: &mut Vec<VirtualPath>) {
        let mut entries: Vec<_> = self.entries.iter().collect();
        entries.sort_unstable_by_key(|(_, index)| **index);
        output.extend(entries.into_iter().map(|(path, _)| path.clone()));
    }
}

/// PK3s kept open, so that mounting them finds them so ([`open_pk3s`]).
pub struct OpenPk3s {
    _sources: Vec<Arc<Pk3Source>>,
}

/// Open `archives` on several threads and keep them open while the result lives: an
/// installation of hundreds of PK3s then mounts one after another in no time. An archive
/// that does not open is left for its mount to say why.
pub fn open_pk3s(archives: &[PathBuf]) -> OpenPk3s {
    let sources = on_threads(archives, |archive| Pk3Source::shared(archive).ok());
    OpenPk3s {
        _sources: sources.into_iter().flatten().collect(),
    }
}

impl VirtualFileSystem {
    /// The checksum a server lists each mounted PK3 by ([`Pk3Fingerprint::checksum`]) and
    /// its path, lowest priority first. Read from the archives once while they stay open.
    pub fn pk3_checksums(&self) -> Vec<(i32, PathBuf)> {
        on_threads(&self.mounts, |mount| {
            let (checksum, path) = mount.source.pk3_checksum()?;
            Some((checksum, path.to_owned()))
        })
        .into_iter()
        .flatten()
        .collect()
    }
}

/// Threads archives are read on, at most.
const THREADS: usize = 8;

/// `work` done on each of `items` by several threads, the results in the items' order.
fn on_threads<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(THREADS)
        .min(items.len().div_ceil(4));
    let next = AtomicUsize::new(0);
    let share = || {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(index) else {
                return done;
            };
            done.push((index, work(item)));
        }
    };
    let mut done = std::thread::scope(|scope| {
        let helpers: Vec<_> = (1..threads)
            .filter_map(|_| {
                let name = std::thread::Builder::new().name("sjk-pk3".into());
                name.spawn_scoped(scope, share).ok()
            })
            .collect();
        let mut done = share();
        for helper in helpers {
            match helper.join() {
                Ok(share) => done.extend(share),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        done
    });
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A PK3 of `files` at a path of its own in the temporary folder.
    fn pk3(label: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("sjk-vfs-{label}-{}.pk3", std::process::id()));
        write(&path, files);
        path
    }

    fn write(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        let deflated = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in files {
            zip.start_file(*name, deflated).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn mounted(path: &Path) -> VirtualFileSystem {
        let mut vfs = VirtualFileSystem::new();
        vfs.mount_pk3(path).unwrap();
        vfs
    }

    #[test]
    fn an_unchanged_archive_is_opened_once_while_mounted() {
        let path = pk3("once", &[("a.txt", b"one")]);
        let (first, second) = (mounted(&path), mounted(&path));
        assert_eq!(first.mount_identities(), second.mount_identities());
        let identity = first.mount_identities();
        drop((first, second));
        // Nothing mounted it any more: opened again, another source.
        let third = mounted(&path);
        assert_ne!(third.mount_identities(), identity);
        drop(third);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_replaced_archive_is_read_again_and_its_old_mount_keeps_the_old_file() {
        let path = pk3("replaced", &[("a.txt", b"one")]);
        let old = mounted(&path);
        // As an update does it: the new file takes the old one's name.
        let moved = path.with_extension("old");
        fs::rename(&path, &moved).unwrap();
        write(&path, &[("a.txt", b"another"), ("b.txt", b"two")]);
        let new = mounted(&path);
        assert_ne!(old.mount_identities(), new.mount_identities());
        let read = |vfs: &VirtualFileSystem| vfs.read("a.txt").unwrap().unwrap().bytes;
        assert_eq!(read(&old), b"one");
        assert_eq!(read(&new), b"another");
        // The old mount going leaves the new one shared.
        drop(old);
        assert_eq!(mounted(&path).mount_identities(), new.mount_identities());
        drop(new);
        fs::remove_file(&path).unwrap();
        fs::remove_file(&moved).unwrap();
    }

    #[test]
    fn archives_opened_ahead_mount_as_usual_and_one_that_fails_says_so() {
        let good = pk3("ahead", &[("a.txt", b"one")]);
        let bad = good.with_extension("bad.pk3");
        fs::write(&bad, b"not a zip").unwrap();
        let open = open_pk3s(&[good.clone(), bad.clone()]);
        let mut vfs = mounted(&good);
        assert!(vfs.mount_pk3(&bad).is_err());
        assert_eq!(vfs.read("a.txt").unwrap().unwrap().bytes, b"one");
        drop((open, vfs));
        fs::remove_file(&good).unwrap();
        fs::remove_file(&bad).unwrap();
    }

    #[test]
    fn mounted_archives_have_the_checksums_servers_list() {
        let first = pk3("sum-a", &[("a.txt", b"one"), ("empty.txt", b"")]);
        let second = pk3("sum-b", &[("b.txt", b"two")]);
        let mut vfs = mounted(&first);
        vfs.mount_memory("built in", [("c.txt", b"three".to_vec())])
            .unwrap();
        vfs.mount_pk3(&second).unwrap();
        let expected: Vec<_> = [&first, &second]
            .map(|path| {
                let checksum = Pk3Fingerprint::open(path).unwrap().checksum();
                (checksum, path.canonicalize().unwrap())
            })
            .into();
        assert_eq!(vfs.pk3_checksums(), expected);
        drop(vfs);
        fs::remove_file(&first).unwrap();
        fs::remove_file(&second).unwrap();
    }

    #[test]
    fn many_threads_read_one_archive_at_once() {
        let noise = |seed: u32, length: usize| -> Vec<u8> {
            let mut state = seed.wrapping_mul(2_654_435_761) | 1;
            (0..length)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 17;
                    state ^= state << 5;
                    (state >> 24) as u8
                })
                .collect()
        };
        let files: Vec<(String, Vec<u8>)> = (0..24)
            .map(|index| {
                (
                    format!("textures/{index}.tga"),
                    noise(index, 70_000 + index as usize * 911),
                )
            })
            .collect();
        let borrowed: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect();
        let path = pk3("threads", &borrowed);
        let vfs = mounted(&path);
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let (vfs, files) = (&vfs, &files);
                scope.spawn(move || {
                    for step in 0..files.len() * 4 {
                        let (name, bytes) = &files[(step * 7 + thread) % files.len()];
                        assert_eq!(&vfs.read(name).unwrap().unwrap().bytes, bytes, "{name}");
                    }
                });
            }
        });
        drop(vfs);
        fs::remove_file(&path).unwrap();
    }
}
