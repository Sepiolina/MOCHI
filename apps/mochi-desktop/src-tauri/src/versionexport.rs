//! Export a version of a MOCHI archive as a plain ZIP, `.tar`, `.tar.gz` or
//! `.tar.zst` file (owner request 2026-12-10; plan O31 amended): "Send as
//! ZIP" for someone who has no MOCHI.
//!
//! # How it works
//!
//! 1. The window asks for the new file's name: [`choose`] shows the save
//!    dialog from Rust (`choose_version_export`), suggesting the archive's
//!    own name with the format's extension in the archive's folder, and keeps
//!    the answer for that archive in the window's state. The webview never
//!    names a path.
//! 2. The `ExportVersion` job extracts the chosen entries (or the whole
//!    version) of the snapshot on screen into a fresh, randomly named,
//!    owner-only folder under the app's cache directory
//!    (`<cache>/version-export/<random>/stage`) through the **same code the
//!    Extract job runs** (`extract::run`): every byte is written by the C6
//!    restore engine and verified before it is published. There is no second
//!    extractor. Selected entries are then moved to the top level, as a drag
//!    out does (`dragout::gather`).
//! 3. `mochi-export` writes those files as the chosen format, through a
//!    temporary file in the destination folder and a no-replace rename: it
//!    reads only local files and parses no archive (O31). An existing file is
//!    never replaced.
//! 4. The folder is deleted; one left behind (a crash) is swept at the next
//!    start-up and at exit.
//!
//! # Said plainly
//!
//! * Anything that cannot be extracted (a name this system cannot hold, a
//!   failed check) stops the export before the new file is written: a ZIP
//!   that silently lacks files would be worse than none. Links are skipped by
//!   `mochi-export` and listed, as for any export.
//! * The new file is **not encrypted** (O31 has no ZIP encryption), even when
//!   the archive is: the window says so before it starts.
//! * The extraction needs as much free space in the cache folder as the
//!   files take, for the length of the job.
//! * The report says what was written ("Wrote 12 files ..."), never a MOCHI
//!   status or a health dimension.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use mochi_core::catalog::path::ArchivePath;
use mochi_core::job::JobContext;
use mochi_core::storage::os::OsSourceTree;
use mochi_core::{ErrorCode, MochiError, Result};

use crate::browse::{parse_key, Archives};
use crate::dragout::{self, DragFolder};
use crate::extract::{self, Destination, MAX_KEYS};
use crate::ipc::ArchiveFormat;
use crate::ipc::{ArchiveHandle, ConflictChoice, ExtractReport, JobRequest, NameText};
use crate::write::JobDone;

/// The folder under the app's cache directory that holds export folders.
pub const FOLDER: &str = "version-export";

static CACHE: OnceLock<PathBuf> = OnceLock::new();

fn invalid(what: impl Into<String>) -> MochiError {
    MochiError::new(ErrorCode::InvalidArgument, what)
}

/// Remember where export folders go and delete those an earlier run left
/// (an hour old or more), off the setup path.
pub fn configure(cache: PathBuf) {
    let base = cache.join(FOLDER);
    let _ = CACHE.set(cache);
    std::thread::spawn(move || {
        dragout::sweep(&base, dragout::MAX_AGE, SystemTime::now());
    });
}

/// Delete the export folders an export could not (the app is exiting, and
/// its jobs were cancelled).
pub fn sweep_on_exit() {
    if let Some(cache) = CACHE.get() {
        dragout::sweep(&cache.join(FOLDER), Duration::ZERO, SystemTime::now());
    }
}

/// The new file a window's user chose, for one open archive.
#[derive(Debug, Default)]
pub struct VersionExport {
    chosen: Mutex<Option<(ArchiveHandle, PathBuf)>>,
}

impl VersionExport {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<(ArchiveHandle, PathBuf)>> {
        self.chosen.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Keep `path` as the file an export of `handle` writes.
    pub fn set(&self, handle: ArchiveHandle, path: PathBuf) {
        *self.lock() = Some((handle, path));
    }

    /// The file chosen for `handle`, if any.
    pub fn get(&self, handle: ArchiveHandle) -> Option<PathBuf> {
        self.lock()
            .as_ref()
            .filter(|(h, _)| *h == handle)
            .map(|(_, p)| p.clone())
    }

    /// Forget the choice once it was written (a second export asks again).
    fn clear(&self, handle: ArchiveHandle) {
        let mut chosen = self.lock();
        if chosen.as_ref().is_some_and(|(h, _)| *h == handle) {
            *chosen = None;
        }
    }
}

/// What `choose_version_export` returns: the chosen file, as text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct ExportTargetView {
    /// The new file's name.
    pub name: NameText,
    /// Its full path, as display text.
    pub location: NameText,
}

impl ExportTargetView {
    pub fn of(path: &Path) -> Self {
        let name = path.file_name().unwrap_or(path.as_os_str());
        ExportTargetView {
            name: NameText::of(name.to_string_lossy().as_bytes()),
            location: NameText::of(crate::help::for_shell(path).to_string_lossy().as_bytes()),
        }
    }
}

/// The name the save dialog suggests: the archive's own name with `format`'s
/// extension, in the archive's folder.
pub fn suggested(archive: &Path, format: ArchiveFormat) -> PathBuf {
    format.path_for(archive)
}

/// Refuse a request that cannot work, before the job starts.
pub fn validate(
    archives: &Archives,
    chosen: Option<&VersionExport>,
    request: &JobRequest,
) -> Result<()> {
    let JobRequest::ExportVersion {
        handle,
        keys,
        format,
        level,
        ..
    } = request
    else {
        return Err(invalid("not an export request"));
    };
    if format.export().is_none() {
        return Err(invalid(
            "a version is exported as ZIP, tar, tar.gz or tar.zst; to copy it as .mochi, \
             create a new archive",
        ));
    }
    if !format.offers(*level) {
        return Err(invalid(
            "ZIP and tar.gz offer the Fast, Balanced and Maximum levels only",
        ));
    }
    archives.path(*handle)?;
    if keys.len() > MAX_KEYS {
        return Err(invalid(format!(
            "an export names at most {MAX_KEYS} entries; export the whole version instead"
        )));
    }
    keys.iter().try_for_each(|k| parse_key(k).map(|_| ()))?;
    if chosen.and_then(|c| c.get(*handle)).is_none() {
        return Err(invalid("choose where to save the new file first"));
    }
    if CACHE.get().is_none() {
        return Err(MochiError::new(
            ErrorCode::IoError,
            "the app's cache folder is not known",
        ));
    }
    Ok(())
}

/// The export job.
pub fn run(
    archives: &Archives,
    chosen: Option<&VersionExport>,
    request: &JobRequest,
    ctx: &JobContext<'_>,
) -> Result<JobDone> {
    let cache = CACHE.get().ok_or_else(|| {
        MochiError::new(ErrorCode::IoError, "the app's cache folder is not known")
    })?;
    run_in(archives, cache, chosen, request, ctx)
}

fn run_in(
    archives: &Archives,
    cache: &Path,
    chosen: Option<&VersionExport>,
    request: &JobRequest,
    ctx: &JobContext<'_>,
) -> Result<JobDone> {
    let JobRequest::ExportVersion {
        handle,
        seq,
        keys,
        format,
        level,
    } = request
    else {
        return Err(invalid("not an export request"));
    };
    let export_format = format
        .export()
        .ok_or_else(|| invalid("not a ZIP or tar format"))?;
    let chosen = chosen.ok_or_else(|| invalid("choose where to save the new file first"))?;
    let destination = chosen
        .get(*handle)
        .ok_or_else(|| invalid("choose where to save the new file first"))?;
    // Checked again by mochi-export at the end; here so a name taken since
    // the dialog costs no extraction.
    if std::fs::symlink_metadata(&destination).is_ok() {
        return Err(MochiError::new(
            ErrorCode::DestinationExists,
            format!(
                "{} already exists; nothing was written and it was not replaced",
                destination
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
            ),
        ));
    }
    let tops = if keys.is_empty() {
        None
    } else {
        Some(dragout::top_level(keys)?)
    };

    let base = dragout::ensure_named_base(cache, FOLDER)?;
    let folder = DragFolder::create(&base)?;
    let stage = folder.stage();
    let extract_to = Destination::default();
    extract_to.set(stage.clone());
    let extract_request = JobRequest::ExtractArchive {
        handle: *handle,
        seq: *seq,
        keys: keys.clone(),
        // A name this system cannot hold stops the export before anything
        // is written, rather than leaving the file out.
        on_conflict: ConflictChoice::Stop,
    };
    let done = extract::run(archives, &extract_to, &extract_request, ctx)?;
    require_complete(done.extract.as_deref())?;
    ctx.cancel.check()?;

    let items = match &tops {
        Some(tops) => dragout::gather(&folder, tops)?,
        None => children(&stage)?,
    };
    if items.is_empty() {
        return Err(invalid("this version has no files or folders to export"));
    }
    let tree = OsSourceTree;
    let inputs = items
        .iter()
        .map(|p| tree.input(p))
        .collect::<Result<Vec<(ArchivePath, PathBuf)>>>()?;
    let report = mochi_export::export(
        &crate::write::Tree::default(),
        &inputs,
        &destination,
        &mochi_export::Options {
            format: export_format,
            level: level.export_level(),
        },
        ctx,
    )?;
    chosen.clear(*handle);
    // `folder` is deleted when it goes out of scope (or swept later).
    drop(folder);
    Ok(crate::write::export_done(*format, &destination, &report))
}

/// The top-level entries of the stage folder, in name order.
fn children(stage: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let entries = std::fs::read_dir(stage).map_err(|e| {
        MochiError::new(
            ErrorCode::IoError,
            format!("reading the export folder: {e}"),
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            MochiError::new(
                ErrorCode::IoError,
                format!("reading the export folder: {e}"),
            )
        })?;
        out.push(entry.path());
    }
    out.sort();
    Ok(out)
}

/// Refuse an export whose extraction left entries out, with the first
/// reason: the new file would silently lack them.
fn require_complete(report: Option<&ExtractReport>) -> Result<()> {
    let report = report
        .ok_or_else(|| MochiError::new(ErrorCode::IoError, "the extraction gave no report"))?;
    if report.not_extracted_total == 0 {
        return Ok(());
    }
    let (code, why) = report.not_extracted.first().map_or(
        (ErrorCode::IoError, "more than can be listed".to_owned()),
        |e| {
            (
                dragout::code_of(&e.code),
                format!("{}: {}", e.path.text, e.reason.text),
            )
        },
    );
    Err(MochiError::new(
        code,
        format!(
            "{} entr{} could not be extracted ({why}), so nothing was written. Use Extract to \
             choose a folder and see the full report",
            report.not_extracted_total,
            if report.not_extracted_total == 1 {
                "y"
            } else {
                "ies"
            }
        ),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests;
