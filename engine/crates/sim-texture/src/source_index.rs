//! Reusable directory listings, scoped to one manager's ordered roots and binary profile.
//! Requests still run the original case-preserving exact probes before indexed CI probes.
//! Directory misses refresh per search, unless the listing is settled; CPU negatives use
//! validated SourceObservations.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The coarsest time stamps, those of FAT, count in steps of two seconds.
const COARSEST_STAMP: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub struct SourceIndex {
    directories: HashMap<PathBuf, DirectorySnapshot>,
    observation: SourceObservation,
}

/// A CPU negative decision is reusable only while all consulted paths are unchanged.
#[derive(Debug, Default, Clone)]
pub struct SourceObservation {
    stamps: HashMap<PathBuf, Option<DirectoryStamp>>,
    untracked_source: bool,
}

impl SourceObservation {
    pub fn is_current(&self) -> bool {
        if self.untracked_source || self.stamps.is_empty() {
            return false;
        }
        self.stamps
            .iter()
            .all(|(path, stamp)| read_source_stamp(path) == *stamp)
    }
}

#[derive(Debug)]
struct DirectorySnapshot {
    stamp: DirectoryStamp,
    complete: bool,
    /// The directory was last changed so long before it was read that a later change must show
    /// in its stamp.
    settled: bool,
    // Preserve first read_dir match (including directories), just like paths.rs.
    entries: HashMap<String, PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DirectoryStamp {
    modified: Option<std::time::SystemTime>,
    length: u64,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64, i64, i64),
}

impl SourceIndex {
    pub fn clear(&mut self) {
        self.directories.clear();
        self.begin_resolution();
    }

    pub fn begin_resolution(&mut self) {
        self.observation = SourceObservation::default();
    }

    pub fn observation(&self) -> SourceObservation {
        self.observation.clone()
    }

    pub fn observe_source(&mut self, base: &Path, relative: &str) {
        let mut current = base.to_path_buf();
        self.observe_entry(&current);
        if let Some(parent) = Path::new(relative).parent() {
            for component in parent.components() {
                current.push(component);
                self.observe_entry(&current);
            }
        }
    }

    pub fn observe_entry(&mut self, path: &Path) {
        self.observation
            .stamps
            .entry(path.to_path_buf())
            .or_insert_with(|| read_source_stamp(path));
    }

    pub fn disallow_negative_cache(&mut self) {
        self.observation.untracked_source = true;
    }

    pub fn search(&mut self) -> DirectorySearch<'_> {
        DirectorySearch {
            index: self,
            refreshed: HashSet::new(),
        }
    }
}

pub struct DirectorySearch<'a> {
    index: &'a mut SourceIndex,
    refreshed: HashSet<PathBuf>,
}

impl DirectorySearch<'_> {
    pub fn read_match(&mut self, dir: &Path, name: &str) -> Option<PathBuf> {
        self.index.observe_entry(dir);
        let stamp = read_source_stamp(dir)?;
        let stale = self
            .index
            .directories
            .get(dir)
            .is_none_or(|snapshot| !snapshot.complete || snapshot.stamp != stamp);
        if stale {
            self.refresh_directory(dir)?;
        }
        let key = name.to_lowercase();
        let found = self.lookup(dir, &key);
        // Equal timestamps do not rule out a change right after the listing was read. A
        // missing name refreshes such a listing once per resolution.
        let absent = found.as_ref().is_none_or(|path| !path.exists());
        if absent && !self.is_settled(dir) && !self.refreshed.contains(dir) {
            self.refresh_directory(dir)?;
        }
        self.lookup(dir, &key)
    }

    fn is_settled(&self, dir: &Path) -> bool {
        self.index
            .directories
            .get(dir)
            .is_some_and(|snapshot| snapshot.settled)
    }

    fn lookup(&self, dir: &Path, key: &str) -> Option<PathBuf> {
        self.index.directories.get(dir)?.entries.get(key).cloned()
    }

    fn refresh_directory(&mut self, dir: &Path) -> Option<()> {
        self.index.directories.remove(dir);
        self.refreshed.insert(dir.to_path_buf());
        let read_at = SystemTime::now();
        let stamp = read_source_stamp(dir)?;
        let settled = unchanged_for(&stamp, read_at).is_some_and(|age| age > COARSEST_STAMP);
        let Some((entries, complete)) = read_directory_entries(dir) else {
            self.index.disallow_negative_cache();
            return None;
        };
        if !complete {
            self.index.disallow_negative_cache();
        }
        if read_source_stamp(dir)? != stamp {
            return None;
        }
        self.index.directories.insert(
            dir.to_path_buf(),
            DirectorySnapshot {
                stamp,
                complete,
                settled,
                entries,
            },
        );
        Some(())
    }
}

/// How long before `read_at` the directory was last changed.
fn unchanged_for(stamp: &DirectoryStamp, read_at: SystemTime) -> Option<Duration> {
    read_at.duration_since(stamp.modified?).ok()
}

fn read_directory_entries(dir: &Path) -> Option<(HashMap<String, PathBuf>, bool)> {
    let mut entries = HashMap::new();
    let mut complete = true;
    for entry in std::fs::read_dir(dir).ok()? {
        let Ok(entry) = entry else {
            complete = false;
            continue;
        };
        let key = entry.file_name().to_string_lossy().to_lowercase();
        entries.entry(key).or_insert_with(|| entry.path());
    }
    Some((entries, complete))
}

fn read_source_stamp(path: &Path) -> Option<DirectoryStamp> {
    let metadata = std::fs::metadata(path).ok()?;
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Some(DirectoryStamp {
        modified: metadata.modified().ok(),
        length: metadata.len(),
        #[cfg(unix)]
        identity: (
            metadata.dev(),
            metadata.ino(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        ),
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A folder with one file, last changed the given time ago.
    fn folder(name: &str, unchanged_for: Duration) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("source-index-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Icon.blp"), []).unwrap();
        let changed = SystemTime::now() - unchanged_for;
        std::fs::File::open(&dir)
            .and_then(|opened| opened.set_modified(changed))
            .unwrap();
        dir
    }

    /// Puts a name into the listing that is not in the folder: it is gone once the folder was
    /// read again.
    fn mark(index: &mut SourceIndex, dir: &Path) {
        let snapshot = index.directories.get_mut(dir).unwrap();
        snapshot.entries.insert("mark".into(), dir.join("mark"));
    }

    fn is_marked(index: &SourceIndex, dir: &Path) -> bool {
        index.directories[dir].entries.contains_key("mark")
    }

    #[test]
    fn a_settled_folder_is_read_once_for_many_missing_names() {
        let dir = folder("settled", Duration::from_secs(60));
        let mut index = SourceIndex::default();
        assert_eq!(index.search().read_match(&dir, "missing.blp"), None);
        mark(&mut index, &dir);
        assert_eq!(index.search().read_match(&dir, "other.blp"), None);
        assert!(is_marked(&index, &dir));
        assert_eq!(
            index.search().read_match(&dir, "ICON.BLP"),
            Some(dir.join("Icon.blp"))
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_added_to_a_settled_folder_is_found() {
        let dir = folder("added", Duration::from_secs(60));
        let mut index = SourceIndex::default();
        assert_eq!(index.search().read_match(&dir, "new.blp"), None);
        std::fs::write(dir.join("New.blp"), []).unwrap();
        assert_eq!(
            index.search().read_match(&dir, "new.blp"),
            Some(dir.join("New.blp"))
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_changed_a_moment_ago_is_read_again_for_a_missing_name() {
        let dir = folder("fresh", Duration::ZERO);
        let mut index = SourceIndex::default();
        assert_eq!(index.search().read_match(&dir, "missing.blp"), None);
        mark(&mut index, &dir);
        assert_eq!(index.search().read_match(&dir, "missing.blp"), None);
        assert!(!is_marked(&index, &dir));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
