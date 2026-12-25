//! The Windows 11 menu: one top-level `IExplorerCommand`, "MOCHI" with the
//! app's icon, whose submenu holds the same entries as the classic
//! `IContextMenu` in `shell.rs` (on archives Open with MOCHI, Extract Files...,
//! Extract to "<name>\" and Extract Here; Add to archive..., Add to "<Name>.zip" and
//! the other formats,
//! Find in MOCHI archives), each with the icon too, as WinRAR's does. Windows
//! 11 would group separate entries of one package under its name anyway, but
//! without an icon (owner request 2026-12-17).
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
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use std::sync::atomic::AtomicUsize;

use windows::core::{implement, Ref, Result, BOOL, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER, S_FALSE, S_OK};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IEnumExplorerCommand_Impl, IExplorerCommand, IExplorerCommand_Impl,
    IShellItem, IShellItemArray, SHStrDupW, ECF_DEFAULT, ECF_HASSUBCOMMANDS, ECS_ENABLED,
    ECS_HIDDEN, SIGDN_FILESYSPATH,
};

use crate::plan::{is_archive_name, Command, Item, Menu, NowFormat, WIN11_MENU_TITLE};
use crate::shell::{
    app_path, command_units, display_language, guard, launch, wide, LIVE_OBJECTS,
    MAX_COMMAND_UNITS, MAX_ITEMS, MAX_STAT,
};

/// The class ids the sparse package registers (`packaging/msix/AppxManifest.xml.in`):
/// the top-level "MOCHI" entry on files and folders, and on a folder's background.
pub const CLSID_WIN11_MENU: GUID = GUID::from_u128(0x6f2c0776_fed0_45d0_8a0a_540e883ba59c);
pub const CLSID_WIN11_MENU_BACKGROUND: GUID =
    GUID::from_u128(0xb0d117b1_425b_40f7_94c4_0a3f857ecdd4);

/// The submenu entries' canonical names (not registered classes: the top-level
/// entry makes them itself).
pub const CLSID_WIN11_PANEL: GUID = GUID::from_u128(0x91179b38_184f_47ae_a81f_cd3fef9d37fa);
pub const CLSID_WIN11_NOW: GUID = GUID::from_u128(0x41c4b78e_65a1_46a6_bc8d_cf4db9c46123);
pub const CLSID_WIN11_NOW_ZIP: GUID = GUID::from_u128(0xcd6fbd2e_846a_4601_a351_7db01a5fe635);
pub const CLSID_WIN11_NOW_TAR_GZ: GUID = GUID::from_u128(0x72155ff9_4985_4604_ae9e_d3864a23748b);
pub const CLSID_WIN11_NOW_TAR_ZST: GUID = GUID::from_u128(0xae0821f6_c980_4db6_a274_405c2d2eabd1);
pub const CLSID_WIN11_FIND: GUID = GUID::from_u128(0x01654bb7_ff79_436d_903c_c473220c1aa6);
pub const CLSID_WIN11_OPEN: GUID = GUID::from_u128(0x5c3e9a27_b1f4_4d08_8e65_f2097ad3c61b);
pub const CLSID_WIN11_EXTRACT_FOLDER: GUID =
    GUID::from_u128(0x97a0d4f3_2e68_4b1c_b7d9_16c85e30fa42);
pub const CLSID_WIN11_EXTRACT_FILES: GUID = GUID::from_u128(0x2d1f6c0e_6a3b_4c52_9f0d_7e5a81c4b396);
pub const CLSID_WIN11_EXTRACT_HERE: GUID = GUID::from_u128(0xe84b7a15_0c9d_4f6e_a2b8_35d67f1e9c04);

/// The top-level menu a registered class id stands for, if it is one of ours.
pub fn menu_for(clsid: &GUID) -> Option<Menu> {
    match *clsid {
        CLSID_WIN11_MENU => Some(Menu::Selection),
        CLSID_WIN11_MENU_BACKGROUND => Some(Menu::Background),
        _ => None,
    }
}

/// What an entry is: the top-level "MOCHI" or one entry of its submenu.
#[derive(Clone, Copy)]
enum Node {
    Root(Menu),
    Leaf(Command),
}

#[implement(IExplorerCommand)]
pub struct ExplorerEntry {
    node: Node,
}

impl ExplorerEntry {
    fn new(node: Node) -> Self {
        LIVE_OBJECTS.fetch_add(1, Ordering::AcqRel);
        Self { node }
    }

    /// Whether the entry shows for `items`.
    fn shown(&self, items: &[Item]) -> bool {
        match self.node {
            Node::Root(menu) => menu.shown(items, display_language()),
            Node::Leaf(c) => c.title(items, display_language()).is_some(),
        }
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
        // The shell knows whether the item is a folder; up to MAX_STAT items are
        // asked, the rest count as files.
        let is_dir = i < MAX_STAT && is_real_folder(&item, &path);
        items.push(Item { path, is_dir });
    }
    let paths: Vec<PathBuf> = items.iter().map(|i| i.path.clone()).collect();
    if command_units(&paths) > MAX_COMMAND_UNITS {
        return Vec::new();
    }
    items
}

/// Whether an item is a folder on disk. The shell also calls a file a folder
/// when Explorer can browse into it: a `.zip`, and on newer Windows 11 `.7z`,
/// `.rar`, `.tar` and more (owner report 2026-12-22: those archives had no
/// extract entries). Such a file has a stream as well, which a folder has not;
/// and for a "folder" named like an archive the disk has the last word.
fn is_real_folder(item: &IShellItem, path: &Path) -> bool {
    // SAFETY: `item` is live; this is a plain attribute query.
    let Ok(is) = (unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM) }) else {
        return false;
    };
    is.0 & (SFGAO_FOLDER | SFGAO_STREAM).0 == SFGAO_FOLDER.0
        && (!is_archive_name(path) || std::fs::metadata(path).is_ok_and(|m| m.is_dir()))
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
            let title = match self.node {
                Node::Root(_) => WIN11_MENU_TITLE.to_owned(),
                // Hidden entries are never drawn, but Explorer may still ask:
                // give the plain label then.
                Node::Leaf(c) => c
                    .title(&read_items(items.as_ref()), display_language())
                    .unwrap_or_else(|| display_language().panel_label().to_owned()),
            };
            shell_string(&title)
        })
    }

    fn GetIcon(&self, _items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        guard(|| {
            // "<path to mochi-desktop.exe>,0": the app's own icon, on "MOCHI"
            // and on each entry of its submenu.
            let exe = app_path().ok_or(E_FAIL)?;
            shell_string(&format!("{},0", exe.display()))
        })
    }

    fn GetToolTip(&self, _items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        guard(|| {
            Ok(match self.node {
                Node::Root(Menu::Selection) => CLSID_WIN11_MENU,
                Node::Root(Menu::Background) => CLSID_WIN11_MENU_BACKGROUND,
                Node::Leaf(Command::Open) => CLSID_WIN11_OPEN,
                Node::Leaf(Command::ExtractFolder) => CLSID_WIN11_EXTRACT_FOLDER,
                Node::Leaf(Command::ExtractFiles) => CLSID_WIN11_EXTRACT_FILES,
                Node::Leaf(Command::ExtractHere) => CLSID_WIN11_EXTRACT_HERE,
                Node::Leaf(Command::Panel) => CLSID_WIN11_PANEL,
                Node::Leaf(Command::Now(NowFormat::Mochi)) => CLSID_WIN11_NOW,
                Node::Leaf(Command::Now(NowFormat::Zip)) => CLSID_WIN11_NOW_ZIP,
                Node::Leaf(Command::Now(NowFormat::TarGz)) => CLSID_WIN11_NOW_TAR_GZ,
                Node::Leaf(Command::Now(NowFormat::TarZst)) => CLSID_WIN11_NOW_TAR_ZST,
                Node::Leaf(Command::Find) => CLSID_WIN11_FIND,
            })
        })
    }

    fn GetState(&self, items: Ref<'_, IShellItemArray>, _ok_to_be_slow: BOOL) -> Result<u32> {
        guard(|| {
            let shown = self.shown(&read_items(items.as_ref()));
            Ok(if shown { ECS_ENABLED.0 } else { ECS_HIDDEN.0 } as u32)
        })
    }

    fn Invoke(&self, items: Ref<'_, IShellItemArray>, _bind: Ref<'_, IBindCtx>) -> Result<()> {
        guard(|| {
            // "MOCHI" only opens its submenu; Explorer does not invoke it.
            let Node::Leaf(command) = self.node else {
                return Err(E_NOTIMPL.into());
            };
            let items = read_items(items.as_ref());
            if command.title(&items, display_language()).is_none() {
                return Err(E_INVALIDARG.into());
            }
            let paths = command.paths(&items);
            if paths.is_empty() {
                return Err(E_FAIL.into());
            }
            launch(command.verb(), &paths)
        })
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(match self.node {
            Node::Root(_) => ECF_HASSUBCOMMANDS.0,
            Node::Leaf(_) => ECF_DEFAULT.0,
        } as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        guard(|| {
            let Node::Root(menu) = self.node else {
                return Err(E_NOTIMPL.into());
            };
            // Every entry of the submenu; Explorer asks each one's GetState
            // with the selection and hides those that do not apply.
            let entries: Vec<IExplorerCommand> = menu
                .commands()
                .iter()
                .map(|&c| ExplorerEntry::new(Node::Leaf(c)).into())
                .collect();
            Ok(SubCommands::new(entries, 0).into())
        })
    }
}

/// The submenu's entries, handed to Explorer one at a time.
#[implement(IEnumExplorerCommand)]
struct SubCommands {
    entries: Vec<IExplorerCommand>,
    next: AtomicUsize,
}

impl SubCommands {
    fn new(entries: Vec<IExplorerCommand>, next: usize) -> Self {
        LIVE_OBJECTS.fetch_add(1, Ordering::AcqRel);
        Self {
            entries,
            next: AtomicUsize::new(next),
        }
    }
}

impl Drop for SubCommands {
    fn drop(&mut self) {
        let _ =
            LIVE_OBJECTS.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
    }
}

impl IEnumExplorerCommand_Impl for SubCommands_Impl {
    fn Next(&self, celt: u32, out: *mut Option<IExplorerCommand>, fetched: *mut u32) -> HRESULT {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if out.is_null() {
                return E_POINTER;
            }
            let wanted = celt as usize;
            let mut n = 0;
            while n < wanted {
                let i = self.next.fetch_add(1, Ordering::AcqRel);
                let Some(entry) = self.entries.get(i) else {
                    self.next.store(self.entries.len(), Ordering::Release);
                    break;
                };
                // SAFETY: the caller's array has room for `celt` entries and
                // `n` < celt; each slot is written once with an owned reference.
                unsafe { out.add(n).write(Some(entry.clone())) };
                n += 1;
            }
            if !fetched.is_null() {
                // SAFETY: `fetched` is non-null and, by the contract, writable.
                unsafe { *fetched = n as u32 };
            }
            if n == wanted {
                S_OK
            } else {
                S_FALSE
            }
        }))
        .unwrap_or(E_FAIL)
    }

    fn Skip(&self, celt: u32) -> Result<()> {
        guard(|| {
            let i = self.next.fetch_add(celt as usize, Ordering::AcqRel);
            if i.saturating_add(celt as usize) <= self.entries.len() {
                Ok(())
            } else {
                self.next.store(self.entries.len(), Ordering::Release);
                Err(windows::core::Error::from_hresult(S_FALSE))
            }
        })
    }

    fn Reset(&self) -> Result<()> {
        self.next.store(0, Ordering::Release);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        guard(|| {
            let next = self.next.load(Ordering::Acquire);
            Ok(SubCommands::new(self.entries.clone(), next).into())
        })
    }
}

/// Make the top-level entry for `menu` as an `IUnknown` (for the class factory).
pub fn create(menu: Menu) -> windows::core::IUnknown {
    ExplorerEntry::new(Node::Root(menu)).into()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem,
    };

    fn shell_item(path: &Path) -> IShellItem {
        let w = wide(path.to_str().unwrap());
        // SAFETY: `w` is NUL-terminated and outlives the call.
        unsafe { SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None) }.unwrap()
    }

    /// What Explorer would draw for a right-click on `path`: the titles of the
    /// submenu's entries that are not hidden.
    fn shown_titles(path: &Path) -> Vec<String> {
        // SAFETY: the shell item is live for the call.
        let array: IShellItemArray =
            unsafe { SHCreateShellItemArrayFromShellItem(&shell_item(path)) }.unwrap();
        let root: IExplorerCommand = ExplorerEntry::new(Node::Root(Menu::Selection)).into();
        // SAFETY: a live command of ours, called on this thread.
        let commands = unsafe { root.EnumSubCommands() }.unwrap();
        let mut titles = Vec::new();
        loop {
            let mut one = [None];
            // SAFETY: `one` has room for the one entry asked for.
            if unsafe { commands.Next(&mut one, None) } != S_OK {
                return titles;
            }
            let command = one[0].take().unwrap();
            // SAFETY: `array` is live; the title is a CoTaskMem string freed once.
            unsafe {
                if command.GetState(&array, false).unwrap() == ECS_ENABLED.0 as u32 {
                    let title = command.GetTitle(&array).unwrap();
                    titles.push(title.to_string().unwrap());
                    CoTaskMemFree(Some(title.0 as *const _));
                }
            }
        }
    }

    /// Windows calls a `.zip` a folder (Explorer opens it as one), which hid the
    /// extract entries on it and offered Find (owner report 2026-12-22).
    #[test]
    fn real_archives_get_the_extract_entries_and_a_folder_does_not() {
        // SAFETY: initialises COM for this test's own thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
        let dir = std::env::temp_dir().join(format!("mochi-shellext-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("photos.zip")).unwrap();
        // An empty ZIP: its end record alone.
        let mut empty = b"PK\x05\x06".to_vec();
        empty.resize(22, 0);
        let zip = dir.join("silent-wire(1).zip");
        std::fs::write(&zip, empty).unwrap();
        std::fs::write(dir.join("a.txt"), b"a").unwrap();

        // The case this is about: the shell does say "folder" for the file.
        // SAFETY: a live shell item, plain attribute query.
        let says = unsafe { shell_item(&zip).GetAttributes(SFGAO_FOLDER) }.unwrap();
        assert_ne!(says.0 & SFGAO_FOLDER.0, 0, "Windows browses into ZIP files");

        let lang = display_language();
        let on_zip = shown_titles(&zip);
        // Every other archive type, whichever of them this Windows browses into.
        for suffix in crate::plan::ARCHIVE_SUFFIXES {
            let archive = dir.join(format!("b{suffix}"));
            std::fs::write(&archive, b"x").unwrap();
            let titles = shown_titles(&archive);
            let own_name = [".zip", ".mochi"].contains(&suffix);
            assert_eq!(
                titles.len(),
                if own_name { 8 } else { 9 },
                "{suffix}: {titles:?}"
            );
            assert_eq!(titles[3], lang.extract_here_label(), "{suffix}");
        }
        let on_folder = shown_titles(&dir.join("photos.zip"));
        let on_text = shown_titles(&dir.join("a.txt"));
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(on_zip.len(), 8, "{on_zip:?}");
        assert_eq!(on_zip[0], lang.open_label());
        assert_eq!(on_zip[1], lang.extract_files_label());
        assert!(on_zip[2].contains("silent-wire(1)\\"), "{on_zip:?}");
        assert_eq!(on_zip[3], lang.extract_here_label());
        // Never Add to its own name; `.mochi` is next.
        assert!(on_zip[5].contains("silent-wire(1).mochi"), "{on_zip:?}");
        // A folder, even one named like an archive, keeps Find and no Extract.
        assert_eq!(on_folder.len(), 6, "{on_folder:?}");
        assert_eq!(on_folder[5], lang.find_label());
        assert_eq!(on_text.len(), 5, "{on_text:?}");
    }
}
