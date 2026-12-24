//! Smart extract (owner request 2026-12-23): the shape of an archive's top level
//! decides whether an extraction gets a folder of its own, so that files are not
//! scattered and a folder is not made twice, one inside the other.
//!
//! * **"Extract Here"** puts an archive with one file or one folder at its top
//!   level next to the archive, as it always did. An archive with several would
//!   scatter them, so they go into a new folder named after the archive
//!   ([`Layout::scatters`]).
//! * **A new folder named after the archive** that would hold only a folder of the
//!   same name (`photos/photos/...`) takes that folder's place: `photos/...`
//!   ([`Layout::doubled_by`]). This is a view of the destination ([`Root`]), not a
//!   change to the archive's paths: the restore engine still sees every entry at
//!   its own path, writes each file, and applies the attributes. Reports name the
//!   archive's paths.
//!
//! Only entries that an extraction would write count: a link or a refused name in a
//! foreign archive does not. The archive is untrusted; its top-level name is only
//! compared, and never used as a path here.

use std::path::{Path, PathBuf};

use mochi_core::catalog::namespace::EntryKind;
use mochi_core::catalog::path::ArchivePath;
use mochi_core::manifest::Attributes;
use mochi_core::publish::OpenedHead;
use mochi_core::restore_foreign::{parse_name, ForeignEntry, ForeignKind};
use mochi_core::storage::os::{OsRestoreDir, OsStorage, SetAside};
use mochi_core::storage::{
    AttributeIssue, CaseBehavior, DirectoryDurability, Existing, NameIssue, RestoreDir,
    StorageError,
};
use mochi_core::Result;

/// What an archive has at its top level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// Nothing that an extraction would write.
    Empty,
    /// One file, or one folder with everything in it.
    One { name: Vec<u8>, dir: bool },
    /// Two or more files or folders.
    Several,
}

impl Layout {
    /// From every entry's path and whether it is a folder.
    fn of<P: AsRef<[u8]>>(entries: impl Iterator<Item = (P, bool)>) -> Layout {
        let mut only: Option<(Vec<u8>, bool)> = None;
        for (path, is_dir) in entries {
            let path = path.as_ref();
            let (top, dir) = match path.iter().position(|b| *b == b'/') {
                // Something is in it: a folder, listed by itself or not.
                Some(at) => (path.get(..at).unwrap_or(path), true),
                None => (path, is_dir),
            };
            match &mut only {
                None => only = Some((top.to_vec(), dir)),
                Some((name, was_dir)) if name == top => *was_dir |= dir,
                Some(_) => return Layout::Several,
            }
        }
        only.map_or(Layout::Empty, |(name, dir)| Layout::One { name, dir })
    }

    /// Of a `.mochi` snapshot.
    pub fn of_snapshot(head: &OpenedHead) -> Result<Layout> {
        let snapshot = head.catalog.replay(None)?;
        Ok(Self::of(snapshot.iter().map(|(p, e)| {
            (p.as_stored(), e.kind == EntryKind::Directory)
        })))
    }

    /// Of a ZIP, 7z, RAR or tar listing.
    pub fn of_foreign(entries: &[ForeignEntry]) -> Layout {
        let paths: Vec<(ArchivePath, bool)> = entries
            .iter()
            .filter_map(|e| {
                let dir = match e.kind {
                    ForeignKind::File => false,
                    ForeignKind::Directory => true,
                    // Never extracted.
                    ForeignKind::Symlink | ForeignKind::HardLink | ForeignKind::Other => {
                        return None
                    }
                };
                Some((parse_name(&e.name).ok().flatten()?, dir))
            })
            .collect();
        Self::of(paths.iter().map(|(p, dir)| (p.as_stored(), *dir)))
    }

    /// Whether extracting straight into a folder would leave several things in it.
    pub fn scatters(&self) -> bool {
        matches!(self, Layout::Several)
    }

    /// The archive's one top-level folder, when a new folder called `stem` would only
    /// repeat it. Letter case does not matter: `Photos/photos` is the same folder twice.
    pub fn doubled_by(&self, stem: &str) -> Option<&[u8]> {
        match self {
            Layout::One { name, dir: true } => std::str::from_utf8(name)
                .is_ok_and(|n| n.to_lowercase() == stem.to_lowercase())
                .then_some(name),
            _ => None,
        }
    }
}

/// The archive's one top-level folder, and the folder on disk that takes its place.
struct InPlace {
    archive_name: Vec<u8>,
    disk_name: Vec<u8>,
    disk_path: PathBuf,
}

/// A restore root: a folder as it is, or (see the module docs) a view in which the
/// archive's one top-level folder *is* the new folder made for the extraction. The view
/// is the new folder's parent with that one name replaced, so the engine creates nothing
/// else in the parent.
pub struct Root {
    dir: OsRestoreDir,
    in_place: Option<InPlace>,
}

impl Root {
    /// `folder` as it is.
    pub fn plain(folder: &Path) -> std::result::Result<Root, StorageError> {
        Ok(Root {
            dir: OsRestoreDir::open(folder)?,
            in_place: None,
        })
    }

    /// `folder`, taking the place of the archive's only top-level entry, the folder
    /// `archive_name`. When the engine may not work from `folder`'s parent (on Linux, one
    /// that other users can change), `folder` as it is: the archive's folder is then made
    /// inside it.
    pub fn in_place_of(
        folder: &Path,
        archive_name: &[u8],
    ) -> std::result::Result<Root, StorageError> {
        let parts = folder
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .zip(folder.file_name().and_then(|n| n.to_str()));
        if let Some((parent, name)) = parts {
            if let Ok(mut dir) = OsRestoreDir::open(parent) {
                if matches!(dir.open_existing_dir(name.as_bytes()), Ok(Some(_))) {
                    return Ok(Root {
                        dir,
                        in_place: Some(InPlace {
                            archive_name: archive_name.to_vec(),
                            disk_name: name.as_bytes().to_vec(),
                            disk_path: folder.to_path_buf(),
                        }),
                    });
                }
            }
        }
        Root::plain(folder)
    }

    /// See [`OsRestoreDir::with_set_aside`].
    pub fn with_set_aside(mut self, set_aside: std::sync::Arc<SetAside>) -> Root {
        self.dir = self.dir.with_set_aside(set_aside);
        self
    }

    /// The name on disk for an archive's name.
    fn on_disk<'a>(&'a self, name: &'a [u8]) -> &'a [u8] {
        match &self.in_place {
            Some(p) if p.archive_name == name => &p.disk_name,
            _ => name,
        }
    }

    /// Whether `name` is the folder made for this extraction, with nothing in it yet: to
    /// the engine it is not there, and "creating" it opens it.
    fn is_waiting(&self, name: &[u8]) -> bool {
        self.in_place.as_ref().is_some_and(|p| {
            p.archive_name == name
                && std::fs::read_dir(&p.disk_path).is_ok_and(|mut d| d.next().is_none())
        })
    }

    fn below(dir: OsRestoreDir) -> Root {
        Root {
            dir,
            in_place: None,
        }
    }
}

type Outcome<T> = std::result::Result<T, StorageError>;

impl RestoreDir for Root {
    type File = OsStorage;

    fn name_issue(&self, name: &[u8]) -> Option<NameIssue> {
        self.dir.name_issue(self.on_disk(name))
    }

    fn create_dir(&mut self, name: &[u8]) -> Outcome<Root> {
        let disk = self.on_disk(name).to_vec();
        if self.is_waiting(name) {
            if let Some(dir) = self.dir.open_existing_dir(&disk)? {
                return Ok(Root::below(dir));
            }
        }
        self.dir.create_dir(&disk).map(Root::below)
    }

    fn create_file(&mut self, name: &[u8]) -> Outcome<OsStorage> {
        let disk = self.on_disk(name).to_vec();
        self.dir.create_file(&disk)
    }

    fn publish_no_replace(&mut self, from: &[u8], to: &[u8]) -> Outcome<()> {
        let (from, to) = (self.on_disk(from).to_vec(), self.on_disk(to).to_vec());
        self.dir.publish_no_replace(&from, &to)
    }

    fn discard(&mut self, file: OsStorage, name: &[u8]) -> Outcome<()> {
        let disk = self.on_disk(name).to_vec();
        self.dir.discard(file, &disk)
    }

    fn sync_directory(&mut self) -> Outcome<DirectoryDurability> {
        self.dir.sync_directory()
    }

    fn case_behavior(&mut self) -> Outcome<CaseBehavior> {
        self.dir.case_behavior()
    }

    fn entry_exists(&mut self, name: &[u8]) -> Outcome<bool> {
        Ok(self.existing(name)? != Existing::None)
    }

    fn existing(&mut self, name: &[u8]) -> Outcome<Existing> {
        if self.is_waiting(name) {
            return Ok(Existing::None);
        }
        let disk = self.on_disk(name).to_vec();
        self.dir.existing(&disk)
    }

    fn open_existing_dir(&mut self, name: &[u8]) -> Outcome<Option<Root>> {
        let disk = self.on_disk(name).to_vec();
        Ok(self.dir.open_existing_dir(&disk)?.map(Root::below))
    }

    fn set_aside(&mut self, name: &[u8]) -> Outcome<()> {
        let disk = self.on_disk(name).to_vec();
        self.dir.set_aside(&disk)
    }

    fn apply_attributes(
        &mut self,
        name: &[u8],
        kind: EntryKind,
        attributes: &Attributes,
    ) -> Vec<AttributeIssue> {
        let disk = self.on_disk(name).to_vec();
        self.dir.apply_attributes(&disk, kind, attributes)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn layout(entries: &[(&str, bool)]) -> Layout {
        Layout::of(entries.iter().map(|(p, d)| (p.as_bytes(), *d)))
    }

    fn one(name: &str, dir: bool) -> Layout {
        Layout::One {
            name: name.as_bytes().to_vec(),
            dir,
        }
    }

    #[test]
    fn the_top_level_is_counted_not_the_entries() {
        assert_eq!(layout(&[]), Layout::Empty);
        assert_eq!(layout(&[("a.txt", false)]), one("a.txt", false));
        assert_eq!(layout(&[("docs", true)]), one("docs", true));
        // A folder that only its files' paths imply, and one listed after them.
        assert_eq!(
            layout(&[("docs/a", false), ("docs/b/c", false)]),
            one("docs", true)
        );
        assert_eq!(
            layout(&[("docs/a", false), ("docs", true)]),
            one("docs", true)
        );
        assert_eq!(
            layout(&[("docs/a", false), ("readme", false)]),
            Layout::Several
        );
        // A shared prefix is not a shared folder.
        assert_eq!(
            layout(&[("docs/a", false), ("docs2/a", false)]),
            Layout::Several
        );
        assert!(!one("docs", true).scatters() && !Layout::Empty.scatters());
        assert!(Layout::Several.scatters());
    }

    #[test]
    fn only_a_folder_of_the_same_name_is_doubled() {
        let docs = one("docs", true);
        assert_eq!(docs.doubled_by("docs"), Some(&b"docs"[..]));
        assert_eq!(docs.doubled_by("Docs"), Some(&b"docs"[..]));
        assert_eq!(docs.doubled_by("docs-1.0"), None);
        assert_eq!(one("docs", false).doubled_by("docs"), None, "a file");
        assert_eq!(Layout::Several.doubled_by("docs"), None);
        let odd = Layout::One {
            name: vec![0xff],
            dir: true,
        };
        assert_eq!(odd.doubled_by("\u{fffd}"), None, "never compared lossily");
    }

    #[test]
    fn what_a_foreign_archive_never_extracts_does_not_count() {
        let entry = |name: &str, kind| ForeignEntry {
            index: 0,
            name: name.as_bytes().to_vec(),
            kind,
            size: None,
            mtime_unix: None,
        };
        let entries = [
            entry("./", ForeignKind::Directory),
            entry("./docs/", ForeignKind::Directory),
            entry("./docs/a.txt", ForeignKind::File),
            entry("link", ForeignKind::Symlink),
            entry("../evil.txt", ForeignKind::File),
            entry("/etc/evil", ForeignKind::File),
        ];
        assert_eq!(Layout::of_foreign(&entries), one("docs", true));
    }

    #[test]
    fn the_new_folder_stands_in_for_the_archives_only_while_it_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("docs (2)");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(dir.path().join("docs")).unwrap();
        let mut root = Root::in_place_of(&folder, b"docs").unwrap();
        // The folder that has the archive's own name is not looked at.
        assert_eq!(root.existing(b"docs").unwrap(), Existing::None);
        drop(root.create_dir(b"docs").unwrap());
        std::fs::write(folder.join("mine.txt"), b"mine").unwrap();
        assert_eq!(root.existing(b"docs").unwrap(), Existing::Directory);
        assert!(matches!(
            root.create_dir(b"docs"),
            Err(StorageError::Exists { .. })
        ));
    }
}
