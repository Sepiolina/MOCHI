//! Export a version as ZIP or tar: what the file holds, what is selected,
//! what is refused, and that the temporary folder never stays.

use std::collections::BTreeMap;

use mochi_core::job::{CancellationToken, NullProgress};
use mochi_core::manifest::Attributes;
use mochi_core::publish::{ArchiveWriter, ReadOptions, Transaction};
use mochi_core::storage::os::OsStorage;
use mochi_testkit::archive::{encrypted_options, path as apath, test_options, Job};
use mochi_testkit::SeqIds;

use super::*;
use crate::ipc::{CompressionPreset, OpenOutcome, PathKey, Secret};

const PASS: &str = "correct horse";

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn keys(names: &[&str]) -> Vec<PathKey> {
    names.iter().map(|n| hex(n)).collect()
}

/// One commit: `top.txt`, `docs/{a.txt, deep/b.txt}`, `other/a.txt`, `empty/`.
fn build(dir: &Path, name: &str, options: mochi_core::publish::WriterOptions) -> PathBuf {
    let path = dir.join(name);
    let mut w = ArchiveWriter::create(
        OsStorage::create_new(&path).unwrap(),
        Box::new(SeqIds::new(4)),
        options,
    )
    .unwrap();
    let job = Job::new();
    let mut tx = Transaction::new();
    let a = Attributes::default();
    tx.put_dir(apath("docs"), a);
    tx.put_file(apath("docs/a.txt"), b"alpha".to_vec(), a);
    tx.put_dir(apath("docs/deep"), a);
    tx.put_file(apath("docs/deep/b.txt"), b"bravo".to_vec(), a);
    tx.put_dir(apath("empty"), a);
    tx.put_dir(apath("other"), a);
    tx.put_file(apath("other/a.txt"), b"other alpha".to_vec(), a);
    tx.put_file(apath("top.txt"), b"top".to_vec(), a);
    w.commit(tx, &job.ctx()).unwrap();
    w.close().unwrap();
    path
}

struct Fx {
    tmp: tempfile::TempDir,
    cache: PathBuf,
    archives: Archives,
    handle: ArchiveHandle,
    chosen: VersionExport,
}

fn fx_with(archives: Archives, handle: ArchiveHandle, tmp: tempfile::TempDir) -> Fx {
    let cache = tmp.path().join("cache");
    std::fs::create_dir(&cache).unwrap();
    Fx {
        tmp,
        cache,
        archives,
        handle,
        chosen: VersionExport::default(),
    }
}

fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let path = build(tmp.path(), "fixture.mochi", test_options());
    let archives = Archives::default();
    let handle = archives.open(&path, ReadOptions::default()).unwrap().handle;
    fx_with(archives, handle, tmp)
}

fn request(handle: ArchiveHandle, names: &[&str], format: ArchiveFormat) -> JobRequest {
    JobRequest::ExportVersion {
        handle,
        seq: 0,
        keys: keys(names),
        format,
        level: CompressionPreset::Balanced,
    }
}

impl Fx {
    fn out(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    fn export_with(
        &self,
        names: &[&str],
        format: ArchiveFormat,
        cancel: &CancellationToken,
    ) -> Result<JobDone> {
        let ctx = JobContext {
            progress: &NullProgress,
            cancel,
        };
        run_in(
            &self.archives,
            &self.cache,
            Some(&self.chosen),
            &request(self.handle, names, format),
            &ctx,
        )
    }

    fn export(&self, names: &[&str], format: ArchiveFormat) -> Result<JobDone> {
        self.export_with(names, format, &CancellationToken::new())
    }

    /// Export folders still under the cache (none after any job).
    fn folders_left(&self) -> usize {
        std::fs::read_dir(self.cache.join(FOLDER)).map_or(0, |d| d.count())
    }
}

/// The entries of a plain ustar file: name to `Some(bytes)` for a file,
/// `None` for a folder (its name without the trailing `/`).
fn read_tar(bytes: &[u8]) -> BTreeMap<String, Option<Vec<u8>>> {
    fn field(h: &[u8], at: usize, len: usize) -> String {
        let raw = &h[at..at + len];
        let end = raw.iter().position(|&b| b == 0).unwrap_or(len);
        String::from_utf8(raw[..end].to_vec()).unwrap()
    }
    let mut out = BTreeMap::new();
    let mut at = 0;
    while at + 512 <= bytes.len() {
        let h = &bytes[at..at + 512];
        if h.iter().all(|&b| b == 0) {
            break;
        }
        let prefix = field(h, 345, 155);
        let short = field(h, 0, 100);
        let name = if prefix.is_empty() {
            short
        } else {
            format!("{prefix}/{short}")
        };
        let size = u64::from_str_radix(field(h, 124, 12).trim(), 8).unwrap();
        let size = usize::try_from(size).unwrap();
        at += 512;
        match h[156] {
            b'5' => {
                out.insert(name.trim_end_matches('/').to_owned(), None);
            }
            b'0' | 0 => {
                out.insert(name, Some(bytes[at..at + size].to_vec()));
            }
            other => panic!("unexpected tar entry type {other}"),
        }
        at += size.div_ceil(512) * 512;
    }
    out
}

fn file(s: &str) -> Option<Vec<u8>> {
    Some(s.as_bytes().to_vec())
}

#[test]
fn the_whole_version_becomes_a_tar_with_every_file_and_folder() {
    let f = fx();
    let out = f.out("fixture.tar");
    f.chosen.set(f.handle, out.clone());
    let done = f.export(&[], ArchiveFormat::Tar).unwrap();
    let report = done.export.unwrap();
    assert_eq!(report.files, 4);
    assert_eq!(report.directories, 4);
    assert!(report.skipped.is_empty());
    assert_eq!(report.name.text, "fixture.tar");
    let entries = read_tar(&std::fs::read(&out).unwrap());
    let want: BTreeMap<String, Option<Vec<u8>>> = [
        ("docs", None),
        ("docs/a.txt", file("alpha")),
        ("docs/deep", None),
        ("docs/deep/b.txt", file("bravo")),
        ("empty", None),
        ("other", None),
        ("other/a.txt", file("other alpha")),
        ("top.txt", file("top")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    assert_eq!(entries, want);
    assert_eq!(f.folders_left(), 0, "the temporary folder is deleted");
    // The choice is used once: the next export asks again.
    assert_eq!(f.chosen.get(f.handle), None);
}

#[test]
fn selected_entries_go_to_the_top_level_as_a_drag_out_does() {
    let f = fx();
    let out = f.out("picked.tar");
    f.chosen.set(f.handle, out.clone());
    f.export(
        &["docs/deep", "other/a.txt", "docs/a.txt"],
        ArchiveFormat::Tar,
    )
    .unwrap();
    let entries = read_tar(&std::fs::read(&out).unwrap());
    let names: Vec<&str> = entries.keys().map(String::as_str).collect();
    // Two entries named a.txt: the second is numbered, as in a drag out.
    assert_eq!(names, ["a (2).txt", "a.txt", "deep", "deep/b.txt"]);
    assert_eq!(entries["a.txt"], file("alpha"));
    assert_eq!(entries["a (2).txt"], file("other alpha"));
    assert_eq!(f.folders_left(), 0);
}

#[test]
fn a_zip_is_written_under_the_chosen_name() {
    let f = fx();
    let out = f.out("fixture.zip");
    f.chosen.set(f.handle, out.clone());
    let done = f.export(&["top.txt"], ArchiveFormat::Zip).unwrap();
    assert_eq!(done.export.unwrap().files, 1);
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert_eq!(f.folders_left(), 0);
}

#[test]
fn an_encrypted_archive_unlocked_in_its_session_exports_its_plaintext() {
    let tmp = tempfile::tempdir().unwrap();
    let path = build(tmp.path(), "enc.mochi", encrypted_options(&[PASS]));
    let archives = Archives::default();
    let pending = match archives.open_or_pend(&path).unwrap() {
        OpenOutcome::NeedsPassphrase { pending, .. } => pending,
        other => panic!("{other:?}"),
    };
    let handle = archives.unlock(pending, &Secret::new(PASS)).unwrap().handle;
    let f = fx_with(archives, handle, tmp);
    let out = f.out("enc.tar");
    f.chosen.set(f.handle, out.clone());
    f.export(&["docs/deep/b.txt"], ArchiveFormat::Tar).unwrap();
    let entries = read_tar(&std::fs::read(&out).unwrap());
    assert_eq!(entries["b.txt"], file("bravo"));
    assert_eq!(f.folders_left(), 0);
}

// ---- refusals ----

#[test]
fn without_a_chosen_file_the_job_does_not_start() {
    let f = fx();
    let e = validate(
        &f.archives,
        Some(&f.chosen),
        &request(f.handle, &[], ArchiveFormat::Zip),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidArgument);
    // A choice for another archive is not this archive's.
    f.chosen.set(f.handle.wrapping_add(1), f.out("x.zip"));
    assert!(f.export(&[], ArchiveFormat::Zip).is_err());
    assert_eq!(f.folders_left(), 0);
}

#[test]
fn mochi_and_a_level_the_format_lacks_are_refused() {
    let f = fx();
    f.chosen.set(f.handle, f.out("x.zip"));
    let mut r = request(f.handle, &[], ArchiveFormat::Mochi);
    assert!(validate(&f.archives, Some(&f.chosen), &r).is_err());
    if let JobRequest::ExportVersion { format, level, .. } = &mut r {
        *format = ArchiveFormat::Zip;
        *level = CompressionPreset::Extreme;
    }
    assert!(validate(&f.archives, Some(&f.chosen), &r).is_err());
}

#[test]
fn an_existing_file_is_never_replaced_and_nothing_is_extracted() {
    let f = fx();
    let out = f.out("taken.zip");
    std::fs::write(&out, b"mine").unwrap();
    f.chosen.set(f.handle, out.clone());
    let e = f.export(&[], ArchiveFormat::Zip).unwrap_err();
    assert_eq!(e.code, ErrorCode::DestinationExists);
    assert_eq!(std::fs::read(&out).unwrap(), b"mine");
    assert_eq!(f.folders_left(), 0);
}

#[test]
fn a_key_the_version_lacks_writes_nothing() {
    let f = fx();
    let out = f.out("missing.zip");
    f.chosen.set(f.handle, out.clone());
    assert!(f.export(&["nope.txt"], ArchiveFormat::Zip).is_err());
    assert!(!out.exists());
    assert_eq!(f.folders_left(), 0);
}

#[test]
fn a_cancelled_export_leaves_no_file_and_no_folder() {
    let f = fx();
    let out = f.out("cancelled.zip");
    f.chosen.set(f.handle, out.clone());
    let cancel = CancellationToken::new();
    cancel.cancel();
    let e = f.export_with(&[], ArchiveFormat::Zip, &cancel).unwrap_err();
    assert_eq!(e.code, ErrorCode::Cancelled);
    assert!(!out.exists());
    assert_eq!(f.folders_left(), 0);
    // Not written, so the choice stays for another try.
    assert_eq!(f.chosen.get(f.handle), Some(out));
}

#[test]
fn the_suggested_name_is_the_archive_with_the_format_extension() {
    let p = Path::new("/home/u/trip.mochi");
    assert_eq!(
        suggested(p, ArchiveFormat::Zip),
        Path::new("/home/u/trip.zip")
    );
    assert_eq!(
        suggested(p, ArchiveFormat::TarGz),
        Path::new("/home/u/trip.tar.gz")
    );
}
