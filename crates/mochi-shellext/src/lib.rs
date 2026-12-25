//! The MOCHI Explorer context-menu handler (plan D6, decision O10, owner
//! decision 2026-10-20): a classic `IContextMenu` shell extension, an
//! in-process COM DLL that the per-user installer registers under
//! `HKCU\Software\Classes` for every file and folder, and for a folder's
//! background. On archives it adds "Open with MOCHI", "Extract Files...", Extract to
//! "<name>\" and "Extract Here" (owner requests 2026-12-21, 2026-12-22); and it adds "Add to archive..." and the dynamic
//! Add to "<Name>.zip", ".mochi", ".tar.gz" and ".tar.zst" (any selection), and "Find in MOCHI archives" (only
//! when the selection holds a folder, and alone on a folder's background).
//! Windows 11 shows them under "Show more options". The same entries are
//! also `IExplorerCommand` classes (`explorer.rs`, owner decision 2026-12-17),
//! which a signed sparse package (`packaging/msix/`) puts at the top level of
//! the Windows 11 menu.
//!
//! The DLL only starts `mochi-desktop.exe` (next to the DLL) with
//! `--open|--extract-to|--extract-to-folder|--extract-here|--add|--add-now|--add-now-zip|--add-now-tar-gz|--add-now-tar-zst|--find -- PATH...` through `std::process::Command`, never a
//! shell string. It parses no archive and writes nothing itself. Empty on other
//! platforms.

#![cfg_attr(not(windows), forbid(unsafe_code))]
#![cfg_attr(windows, deny(unsafe_op_in_unsafe_fn))]

pub mod plan;

#[cfg(windows)]
mod explorer;
#[cfg(windows)]
mod shell;

// The DLL's exports (also forced by `#[no_mangle]`; re-exported so they are plainly public).
#[cfg(windows)]
pub use shell::{DllCanUnloadNow, DllGetClassObject, DllMain};
