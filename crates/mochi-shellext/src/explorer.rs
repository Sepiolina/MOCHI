//! The Windows 11 menu: one `IExplorerCommand` class per entry (Add to
//! archive..., Add to "<Name>.mochi", Find in MOCHI archives), the same three
//! entries as the classic `IContextMenu` in `shell.rs`, flat (O10).
//!
//! Windows 11 draws an `IExplorerCommand` at the top level of its menu only when
//! the class is registered by a package. MOCHI's is a signed *sparse* package
//! (`packaging/msix/`): it holds no files, points at the install folder
//! (`Add-AppxPackage -ExternalLocation`), and registers these class ids with this
//! very DLL. The installer registers it on Windows 11 only (`hooks.nsh`); the
//! classic handler stays registered for Windows 10 and for "Show more options".
//!
//! Like `shell.rs`, every entry point is wrapped in `catch_unwind`, each unsafe
//! block has a `SAFETY:` comment, and the DLL only starts the app.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use windows::core::{implement, Ref, Result, BOOL, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::System::SystemServices::SFGAO_FOLDER;
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IExplorerCommand, IExplorerCommand_Impl, IShellItemArray, SHStrDupW,
    ECF_DEFAULT, ECS_ENABLED, ECS_HIDDEN, SIGDN_FILESYSPATH,
};

use crate::plan::{Command, Item};
use crate::shell::{
    app_path, command_units, display_language, guard, launch, wide, LIVE_OBJECTS,
    MAX_COMMAND_UNITS, MAX_ITEMS, MAX_STAT,
};

/// The class ids the sparse package registers (`packaging/msix/AppxManifest.xml.in`).
pub const CLSID_WIN11_PANEL: GUID = GUID::from_u128(0x91179b38_184f_47ae_a81f_cd3fef9d37fa);
pub const CLSID_WIN11_NOW: GUID = GUID::from_u128(0x41c4b78e_65a1_46a6_bc8d_cf4db9c46123);
pub const CLSID_WIN11_FIND: GUID = GUID::from_u128(0x01654bb7_ff79_436d_903c_c473220c1aa6);

/// The entry a class id stands for, if it is one of ours.
pub fn command_for(clsid: &GUID) -> Option<Command> {
    match *clsid {
        CLSID_WIN11_PANEL => Some(Command::Panel),
        CLSID_WIN11_NOW => Some(Command::Now),
        CLSID_WIN11_FIND => Some(Command::Find),
        _ => None,
    }
}

#[implement(IExplorerCommand)]
pub struct ExplorerEntry {
    command: Command,
}

impl ExplorerEntry {
    pub fn new(command: Command) -> Self {
        LIVE_OBJECTS.fetch_add(1, Ordering::AcqRel);
        Self { command }
    }
}

impl Drop for ExplorerEntry {
    fn drop(&mut self) {
        let _ =
            LIVE_OBJECTS.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
    }
}

/// The selection as file-system items. Anything that is not a file-system path
/// (a virtual folder, a library root) gives no items, so the entries hide: the
/// app could not be given it. More than `MAX_ITEMS`, or a command line too long
/// to start, gives no items too, as in the classic menu.
fn read_items(array: Option<&IShellItemArray>) -> Vec<Item> {
    let Some(array) = array else {
        return Vec::new();
    };
    // SAFETY: `array` is the shell's live item array for this call.
    let count = unsafe { array.GetCount() }.unwrap_or(0) as usize;
    if count == 0 || count > MAX_ITEMS {
        return Vec::new();
    }
    let mut items = Vec::with_capacity(count);
    for i in 0..count {
        // SAFETY: `i` < count.
        let Ok(item) = (unsafe { array.GetItemAt(i as u32) }) else {
            return Vec::new();
        };
        // SAFETY: `item` is a live IShellItem; on success the call returns a
        // CoTaskMem string that is freed below, once.
        let Ok(name) = (unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }) else {
            return Vec::new();
        };
        // SAFETY: `name` is a NUL-terminated wide string from the call above.
        let path = PathBuf::from(OsString::from_wide(unsafe { name.as_wide() }));
        // SAFETY: `name` was allocated by the shell with CoTaskMemAlloc.
        unsafe { CoTaskMemFree(Some(name.0 as *const _)) };
        if path.as_os_str().is_empty() {
            return Vec::new();
        }
        // The shell knows whether the item is a folder without touching the
        // disk; up to MAX_STAT items are asked, the rest count as files.
        let is_dir = i < MAX_STAT
            // SAFETY: `item` is live; SFGAO_FOLDER is a plain attribute query.
            && unsafe { item.GetAttributes(SFGAO_FOLDER) }
                .is_ok_and(|a| a.0 & SFGAO_FOLDER.0 != 0);
        items.push(Item { path, is_dir });
    }
    let paths: Vec<PathBuf> = items.iter().map(|i| i.path.clone()).collect();
    if command_units(&paths) > MAX_COMMAND_UNITS {
        return Vec::new();
    }
    items
}

/// A string the shell frees with CoTaskMemFree.
fn shell_string(s: &str) -> Result<PWSTR> {
    let w = wide(s);
    // SAFETY: `w` is NUL-terminated and outlives the call, which copies it.
    unsafe { SHStrDupW(PCWSTR(w.as_ptr())) }
}

impl IExplorerCommand_Impl for ExplorerEntry_Impl {
    fn GetTitle(&self, items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        guard(|| {
            let items = read_items(items.as_ref());
            // Hidden entries are never drawn, but Explorer may still ask: give
            // the plain label then.
            let title = self
                .command
                .title(&items, display_language())
                .unwrap_or_else(|| display_language().panel_label().to_owned());
            shell_string(&title)
        })
    }

    fn GetIcon(&self, _items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        guard(|| {
            // "<path to mochi-desktop.exe>,0": the app's own icon.
            let exe = app_path().ok_or(E_FAIL)?;
            shell_string(&format!("{},0", exe.display()))
        })
    }

    fn GetToolTip(&self, _items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        guard(|| {
            Ok(match self.command {
                Command::Panel => CLSID_WIN11_PANEL,
                Command::Now => CLSID_WIN11_NOW,
                Command::Find => CLSID_WIN11_FIND,
            })
        })
    }

    fn GetState(&self, items: Ref<'_, IShellItemArray>, _ok_to_be_slow: BOOL) -> Result<u32> {
        guard(|| {
            let items = read_items(items.as_ref());
            let shown = self.command.title(&items, display_language()).is_some();
            Ok(if shown { ECS_ENABLED.0 } else { ECS_HIDDEN.0 } as u32)
        })
    }

    fn Invoke(&self, items: Ref<'_, IShellItemArray>, _bind: Ref<'_, IBindCtx>) -> Result<()> {
        guard(|| {
            let items = read_items(items.as_ref());
            if self.command.title(&items, display_language()).is_none() {
                return Err(E_INVALIDARG.into());
            }
            let paths = self.command.paths(&items);
            if paths.is_empty() {
                return Err(E_FAIL.into());
            }
            launch(self.command.verb(), &paths)
        })
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

/// Make the entry for `command` as an `IUnknown` (for the class factory).
pub fn create(command: Command) -> windows::core::IUnknown {
    ExplorerEntry::new(command).into()
}
