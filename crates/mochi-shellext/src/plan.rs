//! What the menu entries say and run. Pure: no Windows types, so the rules
//! are tested on every platform.
//!
//! Ten entries exist. The archive entries come first, as in WinRAR's menu, and
//! appear only when everything selected is an archive MOCHI opens, judged by its
//! name alone ([`is_archive`]; owner requests 2026-12-21 and 2026-12-22): "Open
//! with MOCHI" (`--open`) and "Extract Files..." (`--extract-to`) for one
//! archive, Extract to "<name>\" (`--extract-to-folder`) and "Extract Here"
//! (`--extract-here`) for one or several, up to [`MAX_EXTRACT_ARCHIVES`]. "Add to archive..." appears for any
//! selection, and one Add to "<Name>.<ext>" for each of [`NowFormat::ALL`] (.zip
//! first, owner request 2026-12-24) unless only archives are selected: those are
//! opened and extracted, seldom packed again, and the form still can (owner
//! request 2026-12-25). "Find in MOCHI archives" (`--find`) appears only when the
//! selection contains a folder (it searches the names inside every `.mochi` under
//! the folders, and is given only the folders), and on a folder's background
//! (right-click on the empty space of an open folder: that folder alone, with no
//! "Add" entries).
//!
//! The labels of Add to "<Name>.<ext>" must match the archive that
//! `mochi-desktop --add-now...` makes (`quick::add_target` in the desktop app):
//! one item gives that item's file name without its extension (a folder keeps
//! its whole name); several items give the name of the folder they are in; a
//! name that cannot be found is `archive`. A name already taken becomes
//! `<name> (2).<ext>` in the app; the label cannot know that and names the
//! first choice.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Longest name shown in the label, in characters; longer ones end in an ellipsis.
pub const MAX_LABEL_NAME: usize = 40;

/// English text of the panel entry.
pub const PANEL_LABEL: &str = "Add to archive...";

/// English text of the Find entry.
pub const FIND_LABEL: &str = "Find in MOCHI archives";

/// English text of the entry that opens MOCHI's "Extract to..." window.
pub const EXTRACT_FILES_LABEL: &str = "Extract Files...";

/// English text of the entry that opens the archive in MOCHI.
pub const OPEN_LABEL: &str = "Open with MOCHI";

/// English text of the entry that extracts several archives, each into a new
/// folder of its own (one archive's entry names the folder instead).
pub const EXTRACT_EACH_LABEL: &str = "Extract each archive to separate folder";

/// English text of the entry that extracts next to the archive at once.
pub const EXTRACT_HERE_LABEL: &str = "Extract Here";

/// The names of the archives MOCHI opens: `.mochi` and what the app's
/// `launch::foreign_kind` lists (a test there compares the two). A name is a
/// hint: the menu reads no file, and the app decides what the bytes are.
pub const ARCHIVE_SUFFIXES: [&str; 10] = [
    ".mochi", ".zip", ".7z", ".rar", ".tar", ".tar.gz", ".tgz", ".tar.zst", ".tzst", ".gz",
];

/// Most archives the extract entries are offered for at once: each opens a small
/// window of its own (Explorer's own limit for one-process-per-item verbs).
pub const MAX_EXTRACT_ARCHIVES: usize = 15;

/// The language of the menu text. Chosen from the Windows display language
/// (`shell.rs`), the same three languages the app ships; anything else is English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Th,
    ZhCn,
}

impl Lang {
    /// From a Windows LANGID (primary language in the low ten bits): Thai is
    /// 0x1E, Chinese 0x04 (every Chinese variant maps to the one Chinese
    /// translation, as the app does for `zh*`).
    pub fn from_langid(langid: u16) -> Self {
        match langid & 0x03ff {
            0x1e => Lang::Th,
            0x04 => Lang::ZhCn,
            _ => Lang::En,
        }
    }

    /// Text of the panel entry.
    pub fn panel_label(self) -> &'static str {
        match self {
            Lang::En => PANEL_LABEL,
            Lang::Th => "เพิ่มไปยังไฟล์เก็บถาวร...",
            Lang::ZhCn => "添加到压缩文件...",
        }
    }

    /// Text of the Find entry (searches the file names inside `.mochi` archives).
    pub fn find_label(self) -> &'static str {
        match self {
            Lang::En => FIND_LABEL,
            Lang::Th => "ค้นหาในไฟล์เก็บถาวร MOCHI",
            Lang::ZhCn => "在 MOCHI 压缩文件中查找",
        }
    }

    /// Text of the entry that asks where to extract.
    pub fn extract_files_label(self) -> &'static str {
        match self {
            Lang::En => EXTRACT_FILES_LABEL,
            Lang::Th => "แตกไฟล์...",
            Lang::ZhCn => "解压文件...",
        }
    }

    /// Text of the entry that opens the archive.
    pub fn open_label(self) -> &'static str {
        match self {
            Lang::En => OPEN_LABEL,
            Lang::Th => "เปิดด้วย MOCHI",
            Lang::ZhCn => "用 MOCHI 打开",
        }
    }

    /// Text of the entry that extracts each of several archives into its own folder.
    pub fn extract_each_label(self) -> &'static str {
        match self {
            Lang::En => EXTRACT_EACH_LABEL,
            Lang::Th => "แตกแต่ละไฟล์เก็บถาวรไปยังโฟลเดอร์แยกกัน",
            Lang::ZhCn => "将每个压缩文件解压到单独的文件夹",
        }
    }

    /// Text before and after the folder name of Extract to "<name>\".
    fn extract_folder_frame(self) -> (&'static str, &'static str) {
        match self {
            Lang::En => ("Extract to \"", "\\\""),
            Lang::Th => ("แตกไฟล์ไปยัง \"", "\\\""),
            Lang::ZhCn => ("解压到 \"", "\\\""),
        }
    }

    /// Text of the entry that extracts into the archive's own folder.
    pub fn extract_here_label(self) -> &'static str {
        match self {
            Lang::En => EXTRACT_HERE_LABEL,
            Lang::Th => "แตกไฟล์ที่นี่",
            Lang::ZhCn => "解压到当前文件夹",
        }
    }

    /// Text before the archive's file name of an Add to "<Name>.<ext>" entry (a
    /// closing quote follows the name).
    fn add_now_prefix(self) -> &'static str {
        match self {
            Lang::En => "Add to \"",
            Lang::Th => "เพิ่มไปยัง \"",
            Lang::ZhCn => "添加到 \"",
        }
    }
}

/// The format of an Add to "<Name>.<ext>" entry, which makes the archive at once.
/// Plain `.tar`, which compresses nothing, is only in the "Add to archive..." form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NowFormat {
    Zip,
    Mochi,
    TarGz,
    TarZst,
}

impl NowFormat {
    /// In the order the menu shows them: .zip, the default, first.
    pub const ALL: [NowFormat; 4] = [
        NowFormat::Zip,
        NowFormat::Mochi,
        NowFormat::TarGz,
        NowFormat::TarZst,
    ];

    /// The archive's extension, with its dot.
    pub fn extension(self) -> &'static str {
        match self {
            NowFormat::Zip => ".zip",
            NowFormat::Mochi => ".mochi",
            NowFormat::TarGz => ".tar.gz",
            NowFormat::TarZst => ".tar.zst",
        }
    }

    /// The verb the app is started with.
    pub fn verb(self) -> &'static str {
        match self {
            NowFormat::Zip => VERB_NOW_ZIP,
            NowFormat::Mochi => VERB_NOW,
            NowFormat::TarGz => VERB_NOW_TAR_GZ,
            NowFormat::TarZst => VERB_NOW_TAR_ZST,
        }
    }

    /// The command offset in the classic menu.
    pub fn offset(self) -> u32 {
        match self {
            NowFormat::Zip => CMD_NOW_ZIP,
            NowFormat::Mochi => CMD_NOW,
            NowFormat::TarGz => CMD_NOW_TAR_GZ,
            NowFormat::TarZst => CMD_NOW_TAR_ZST,
        }
    }
}

/// Verbs of the entry, as the app's command line spells them (`launch.rs`).
pub const VERB_PANEL: &str = "--add";
/// `--add-now` alone makes a `.mochi`: after an update Explorer may still run the
/// older DLL, whose one entry says so.
pub const VERB_NOW: &str = "--add-now";
pub const VERB_NOW_ZIP: &str = "--add-now-zip";
pub const VERB_NOW_TAR_GZ: &str = "--add-now-tar-gz";
pub const VERB_NOW_TAR_ZST: &str = "--add-now-tar-zst";
pub const VERB_FIND: &str = "--find";
pub const VERB_EXTRACT_FILES: &str = "--extract-to";
pub const VERB_EXTRACT_HERE: &str = "--extract-here";
pub const VERB_EXTRACT_FOLDER: &str = "--extract-to-folder";
pub const VERB_OPEN: &str = "--open";

/// Command-string verbs for `IContextMenu::GetCommandString` (not shown to users).
pub const CANONICAL_PANEL: &str = "MochiAdd";
pub const CANONICAL_NOW: &str = "MochiAddNow";
pub const CANONICAL_NOW_ZIP: &str = "MochiAddNowZip";
pub const CANONICAL_NOW_TAR_GZ: &str = "MochiAddNowTarGz";
pub const CANONICAL_NOW_TAR_ZST: &str = "MochiAddNowTarZst";
pub const CANONICAL_FIND: &str = "MochiFind";
// Not "MochiExtractHere": that was a static verb on `.mochi` files (to 0.9.28).
pub const CANONICAL_EXTRACT_FILES: &str = "MochiMenuExtractFiles";
pub const CANONICAL_EXTRACT_HERE: &str = "MochiMenuExtractHere";
// Not "MochiExtractToFolder" or "MochiOpen": static verbs on `.mochi` files (to 1.1.0).
pub const CANONICAL_EXTRACT_FOLDER: &str = "MochiMenuExtractToFolder";
pub const CANONICAL_OPEN: &str = "MochiMenuOpen";

/// One selected item. `is_dir` is whether it is a folder (the shell extension
/// asks the file system for each item, up to a limit; beyond it, `false`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    pub is_dir: bool,
}

/// Command offsets of the entries (added to the first id the shell grants).
pub const CMD_PANEL: u32 = 0;
pub const CMD_NOW: u32 = 1;
pub const CMD_FIND: u32 = 2;
pub const CMD_EXTRACT_FILES: u32 = 3;
pub const CMD_EXTRACT_HERE: u32 = 4;
pub const CMD_EXTRACT_FOLDER: u32 = 5;
pub const CMD_OPEN: u32 = 6;
pub const CMD_NOW_ZIP: u32 = 7;
pub const CMD_NOW_TAR_GZ: u32 = 8;
pub const CMD_NOW_TAR_ZST: u32 = 9;
/// Number of ids the handler asks the shell for (the most it can use).
pub const CMD_COUNT: u32 = 10;

/// One menu row: its command offset and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub offset: u32,
    pub label: String,
}

/// The rows in the order they are inserted into the classic menu's "MOCHI"
/// submenu (`shell.rs` puts one "MOCHI" entry with the icon at the top level,
/// like the Windows 11 menu): "Add to archive..." directly followed by
/// one Add to "<Name>.<ext>" per format. No items, no rows.
pub fn menu_entries(items: &[Item], lang: Lang) -> Vec<Entry> {
    if items.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![Entry {
        offset: CMD_PANEL,
        label: lang.panel_label().to_owned(),
    }];
    rows.extend(
        NowFormat::ALL
            .into_iter()
            .filter(|&format| offers_now(items, format))
            .map(|format| Entry {
                offset: format.offset(),
                label: add_now_label(items, format, lang),
            }),
    );
    rows
}

/// Whether an item is an archive MOCHI opens, by its name alone.
pub fn is_archive(item: &Item) -> bool {
    !item.is_dir && is_archive_name(&item.path)
}

/// Whether a path is named like an archive MOCHI opens.
pub fn is_archive_name(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    let name = name.to_string_lossy().to_ascii_lowercase();
    ARCHIVE_SUFFIXES
        .iter()
        .any(|s| name.len() > s.len() && name.ends_with(s))
}

/// The "Open with MOCHI" row: one archive and nothing else is selected.
pub fn open_entry(items: &[Item], lang: Lang) -> Option<Entry> {
    (items.len() == 1 && items.iter().all(is_archive)).then(|| Entry {
        offset: CMD_OPEN,
        label: lang.open_label().to_owned(),
    })
}

/// The "Extract Files..." row: one archive and nothing else is selected.
pub fn extract_files_entry(items: &[Item], lang: Lang) -> Option<Entry> {
    (items.len() == 1 && items.iter().all(is_archive)).then(|| Entry {
        offset: CMD_EXTRACT_FILES,
        label: lang.extract_files_label().to_owned(),
    })
}

/// Whether every selected item is an archive, and not too many of them.
fn all_archives(items: &[Item]) -> bool {
    (1..=MAX_EXTRACT_ARCHIVES).contains(&items.len()) && items.iter().all(is_archive)
}

/// The "Extract Here" row: every selected item is an archive.
pub fn extract_here_entry(items: &[Item], lang: Lang) -> Option<Entry> {
    all_archives(items).then(|| Entry {
        offset: CMD_EXTRACT_HERE,
        label: lang.extract_here_label().to_owned(),
    })
}

/// The Extract to "<name>\" row: every selected item is an archive. One archive
/// names its folder; several say that each gets its own.
pub fn extract_folder_entry(items: &[Item], lang: Lang) -> Option<Entry> {
    extract_folder_text(items, lang, true).map(|label| Entry {
        offset: CMD_EXTRACT_FOLDER,
        label,
    })
}

fn extract_folder_text(items: &[Item], lang: Lang, classic: bool) -> Option<String> {
    if !all_archives(items) {
        return None;
    }
    let [one] = items else {
        return Some(lang.extract_each_label().to_owned());
    };
    let shown = shown_name(&extract_stem(&one.path)?, classic);
    let (before, after) = lang.extract_folder_frame();
    Some(format!("{before}{shown}{after}"))
}

/// The name of the folder `--extract-to-folder` makes for an archive: its file
/// name without the extension, and for a foreign archive without a `.tar`
/// before it (`photos.tar.gz` gives `photos`), as the app chooses it (a test
/// there compares the two). If a folder of that name exists the app makes
/// `<name> (2)`; the label cannot know that and names the first choice.
pub fn extract_stem(archive: &Path) -> Option<String> {
    let mut stem = archive.file_stem()?.to_string_lossy().into_owned();
    let mochi = archive
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mochi"));
    if !mochi {
        if stem.len() > 4 && stem.to_ascii_lowercase().ends_with(".tar") {
            stem.truncate(stem.len() - 4);
        }
        stem = stem.trim().to_owned();
    }
    (!stem.is_empty()).then_some(stem)
}

/// The Find row, if the items hold a folder.
pub fn find_entry(items: &[Item], lang: Lang) -> Option<Entry> {
    items.iter().any(|i| i.is_dir).then(|| Entry {
        offset: CMD_FIND,
        label: lang.find_label().to_owned(),
    })
}

/// Every row for a menu, in the order inserted: the Open and
/// Extract rows (archives only), the Add rows, then Find for a selection; Find
/// alone on a folder's background (where "Add" would act on nothing the user selected). `items` is the selection, or the one folder.
pub fn menu_rows(items: &[Item], lang: Lang, background: bool) -> Vec<Entry> {
    let mut rows = Vec::new();
    if !background {
        rows.extend(open_entry(items, lang));
        rows.extend(extract_files_entry(items, lang));
        rows.extend(extract_folder_entry(items, lang));
        rows.extend(extract_here_entry(items, lang));
        rows.extend(menu_entries(items, lang));
    }
    rows.extend(find_entry(items, lang));
    rows
}

/// The ids a set of rows uses: one more than the highest offset (what
/// `QueryContextMenu` returns), 0 for none.
pub fn ids_used(rows: &[Entry]) -> u32 {
    rows.iter().map(|r| r.offset + 1).max().unwrap_or(0)
}

/// What Find is given: the folders among `items`, in order. Files are not passed.
pub fn find_paths(items: &[Item]) -> Vec<PathBuf> {
    items
        .iter()
        .filter(|i| i.is_dir)
        .map(|i| i.path.clone())
        .collect()
}

/// The archive's name, without its extension, exactly as the app chooses it.
pub fn archive_stem(items: &[Item]) -> String {
    let stem = match items {
        [] => None,
        [one] => {
            let name = if one.is_dir {
                one.path.file_name()
            } else {
                one.path.file_stem()
            };
            name.map(|n| n.to_string_lossy().into_owned())
        }
        [first, ..] => first
            .path
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned()),
    };
    stem.filter(|s| !s.is_empty())
        .unwrap_or_else(|| "archive".to_owned())
}

/// Whether Add to "<Name>.<ext>" is offered: not when only archives are selected
/// (however many), nor when a selected item already has that very name (on `a.txt`
/// and `trip.zip` in the folder `trip` the entry would say Add to "trip.zip" and
/// make `trip (2).zip`).
pub fn offers_now(items: &[Item], format: NowFormat) -> bool {
    if items.iter().all(is_archive) {
        return false;
    }
    let target = format!("{}{}", archive_stem(items), format.extension()).to_lowercase();
    !items.iter().any(|i| {
        i.path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().to_lowercase() == target)
    })
}

/// Menu text for Add to "<Name>.<ext>". `&` is doubled because a menu reads a
/// single one as an accelerator marker.
pub fn add_now_label(items: &[Item], format: NowFormat, lang: Lang) -> String {
    add_now_text(items, format, lang, true)
}

fn add_now_text(items: &[Item], format: NowFormat, lang: Lang, classic: bool) -> String {
    let shown = shown_name(&archive_stem(items), classic);
    format!("{}{shown}{}\"", lang.add_now_prefix(), format.extension())
}

/// A name as a label shows it: cut when long, and for the classic menu with
/// each `&` doubled.
fn shown_name(name: &str, classic: bool) -> String {
    let shown = if name.chars().count() > MAX_LABEL_NAME {
        let head: String = name.chars().take(MAX_LABEL_NAME - 1).collect();
        format!("{head}\u{2026}")
    } else {
        name.to_owned()
    };
    if classic {
        shown.replace('&', "&&")
    } else {
        shown
    }
}

/// Text of the Windows 11 menu's one top-level entry, which opens the MOCHI
/// submenu. The product name: the same in every language.
pub const WIN11_MENU_TITLE: &str = "MOCHI";

/// The Windows 11 menu's top-level entry (`explorer.rs`): "MOCHI", with the
/// app's icon, opening a submenu of [`Command`]s, as WinRAR's does. Windows 11
/// groups several entries of one package under its name anyway, without an
/// icon, so MOCHI draws that one entry itself (owner request 2026-12-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// Files and folders: the Open and Extract entries when archives are selected, the
    /// Add entries, and Find when a folder is selected.
    Selection,
    /// A folder's background: Find alone, as in the classic menu.
    Background,
}

impl Menu {
    /// The submenu's entries in order, before hiding the ones that do not apply.
    pub fn commands(self) -> &'static [Command] {
        match self {
            Menu::Selection => &[
                Command::Open,
                Command::ExtractFiles,
                Command::ExtractFolder,
                Command::ExtractHere,
                Command::Panel,
                Command::Now(NowFormat::Zip),
                Command::Now(NowFormat::Mochi),
                Command::Now(NowFormat::TarGz),
                Command::Now(NowFormat::TarZst),
                Command::Find,
            ],
            Menu::Background => &[Command::Find],
        }
    }

    /// Whether the top-level entry is shown: when any of its entries is.
    pub fn shown(self, items: &[Item], lang: Lang) -> bool {
        self.commands()
            .iter()
            .any(|c| c.title(items, lang).is_some())
    }
}

/// One entry of the MOCHI submenu in the Windows 11 menu (`explorer.rs`): the
/// same entries as the classic menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    ExtractFiles,
    ExtractFolder,
    ExtractHere,
    Panel,
    Now(NowFormat),
    Find,
}

impl Command {
    /// The verb the app is started with.
    pub fn verb(self) -> &'static str {
        match self {
            Command::Open => VERB_OPEN,
            Command::ExtractFiles => VERB_EXTRACT_FILES,
            Command::ExtractFolder => VERB_EXTRACT_FOLDER,
            Command::ExtractHere => VERB_EXTRACT_HERE,
            Command::Panel => VERB_PANEL,
            Command::Now(format) => format.verb(),
            Command::Find => VERB_FIND,
        }
    }

    /// The entry's text for `items`, or `None` when it is hidden: no items,
    /// Open or Extract on anything that is not an archive, an Add in a format
    /// that does not apply ([`offers_now`]), or Find without a folder. Windows 11 draws the text as is, so an `&` in a name is not doubled here. Add is registered only on files and
    /// folders, never on a folder's background, so the background (whose one
    /// item is the open folder) shows Find alone, as the classic menu does.
    pub fn title(self, items: &[Item], lang: Lang) -> Option<String> {
        if items.is_empty() {
            return None;
        }
        match self {
            Command::Open => open_entry(items, lang).map(|e| e.label),
            Command::ExtractFiles => extract_files_entry(items, lang).map(|e| e.label),
            Command::ExtractFolder => extract_folder_text(items, lang, false),
            Command::ExtractHere => extract_here_entry(items, lang).map(|e| e.label),
            Command::Panel => Some(lang.panel_label().to_owned()),
            Command::Now(format) => {
                offers_now(items, format).then(|| add_now_text(items, format, lang, false))
            }
            Command::Find => find_entry(items, lang).map(|e| e.label),
        }
    }

    /// What the app is given: the whole selection for Open, Extract and Add, the
    /// folders for Find.
    pub fn paths(self, items: &[Item]) -> Vec<PathBuf> {
        match self {
            Command::Find => find_paths(items),
            _ => items.iter().map(|i| i.path.clone()).collect(),
        }
    }
}

/// The arguments after the program name: `VERB -- PATH...`. `--` ends the
/// options, so a file named like an option stays a path. Never a shell string.
pub fn launch_args(verb: &str, paths: &[PathBuf]) -> Vec<OsString> {
    let mut args = Vec::with_capacity(paths.len() + 2);
    args.push(OsString::from(verb));
    args.push(OsString::from("--"));
    args.extend(paths.iter().map(|p| p.clone().into_os_string()));
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(p: &str) -> Item {
        Item {
            path: PathBuf::from(p),
            is_dir: false,
        }
    }
    fn dir(p: &str) -> Item {
        Item {
            path: PathBuf::from(p),
            is_dir: true,
        }
    }

    #[test]
    fn windows_11_menu_is_one_entry_with_a_submenu() {
        assert_eq!(
            Menu::Selection.commands(),
            &[
                Command::Open,
                Command::ExtractFiles,
                Command::ExtractFolder,
                Command::ExtractHere,
                Command::Panel,
                Command::Now(NowFormat::Zip),
                Command::Now(NowFormat::Mochi),
                Command::Now(NowFormat::TarGz),
                Command::Now(NowFormat::TarZst),
                Command::Find
            ]
        );
        assert_eq!(Menu::Background.commands(), &[Command::Find]);
        assert!(Menu::Selection.shown(&[file("/x/a.txt")], Lang::En));
        // The background's one item is the open folder: Find, never Add.
        assert!(Menu::Background.shown(&[dir("/x/photos")], Lang::En));
        assert!(!Menu::Background.shown(&[file("/x/a.txt")], Lang::En));
        assert!(!Menu::Selection.shown(&[], Lang::En));
    }

    #[test]
    fn windows_11_entries_match_the_classic_ones() {
        let files = [file("/x/a&b.txt")];
        assert_eq!(
            Command::Panel.title(&files, Lang::En).as_deref(),
            Some("Add to archive...")
        );
        // Windows 11 draws an `&` as is; the classic menu needs it doubled.
        assert_eq!(
            Command::Now(NowFormat::Zip)
                .title(&files, Lang::En)
                .as_deref(),
            Some("Add to \"a&b.zip\"")
        );
        assert_eq!(
            add_now_label(&files, NowFormat::Zip, Lang::En),
            "Add to \"a&&b.zip\""
        );
        assert_eq!(
            Command::Find.title(&files, Lang::En),
            None,
            "no folder: Find is hidden"
        );
        let mixed = [file("/x/a.txt"), dir("/x/photos")];
        assert_eq!(
            Command::Find.title(&mixed, Lang::En).as_deref(),
            Some(FIND_LABEL)
        );
        assert_eq!(
            Command::Find.paths(&mixed),
            vec![PathBuf::from("/x/photos")]
        );
        for format in NowFormat::ALL {
            assert_eq!(Command::Now(format).paths(&mixed).len(), 2);
            assert_eq!(Command::Now(format).verb(), format.verb());
        }
        for c in Menu::Selection.commands() {
            assert_eq!(c.title(&[], Lang::En), None);
        }
    }

    #[test]
    fn extract_entries_come_first_and_only_for_archives() {
        let labels = |items: &[Item]| -> Vec<String> {
            menu_rows(items, Lang::En, false)
                .into_iter()
                .map(|r| r.label)
                .collect()
        };
        for name in [
            "a.mochi",
            "a.zip",
            "a.ZIP",
            "a.7z",
            "a.rar",
            "a.tar",
            "a.tar.gz",
            "a.tgz",
            "a.tar.zst",
            "a.tzst",
            "a.gz",
        ] {
            let one = [file(&format!("/x/{name}"))];
            let rows = labels(&one);
            assert_eq!(
                rows,
                [
                    "Open with MOCHI",
                    "Extract Files...",
                    "Extract to \"a\\\"",
                    "Extract Here",
                    "Add to archive..."
                ],
                "{name}"
            );
            // The Windows 11 menu shows the same rows, in the same order.
            let win11: Vec<String> = Menu::Selection
                .commands()
                .iter()
                .filter_map(|c| c.title(&one, Lang::En))
                .collect();
            assert_eq!(win11, rows, "{name}");
        }
        for other in ["a.txt", "a.docx", "zip", ".zip", "a.zip.txt", "a.zst"] {
            assert_eq!(labels(&[file(&format!("/x/{other}"))]).len(), 5, "{other}");
        }
        // A folder named like an archive is a folder.
        assert!(!labels(&[dir("/x/a.zip")]).contains(&EXTRACT_HERE_LABEL.to_owned()));
        // Several archives: each to its own folder, or Extract Here, for all of
        // them; one file that is no archive hides both.
        let two = [file("/x/a.zip"), file("/x/b.rar")];
        assert_eq!(
            labels(&two),
            [EXTRACT_EACH_LABEL, "Extract Here", "Add to archive..."]
        );
        assert_eq!(Command::ExtractFolder.paths(&two).len(), 2);
        assert_eq!(Command::ExtractHere.paths(&two).len(), 2);
        assert_eq!(labels(&[file("/x/a.zip"), file("/x/b.txt")]).len(), 5);
        let many: Vec<Item> = (0..=MAX_EXTRACT_ARCHIVES)
            .map(|n| file(&format!("/x/{n}.zip")))
            .collect();
        assert!(extract_here_entry(&many, Lang::En).is_none());
        assert!(extract_folder_entry(&many, Lang::En).is_none());
        assert_eq!(labels(&many), ["Add to archive..."]);
        assert!(extract_here_entry(&many[1..], Lang::En).is_some());
        // Never on a folder's background, and the ids fit what is asked for.
        assert!(menu_rows(&[file("/x/a.zip")], Lang::En, true).is_empty());
        assert_eq!(
            ids_used(&menu_rows(&[file("/x/a.txt")], Lang::En, false)),
            CMD_COUNT
        );
        assert_eq!(Command::ExtractFiles.verb(), "--extract-to");
        assert_eq!(Command::ExtractHere.verb(), "--extract-here");
        assert_eq!(Command::ExtractFolder.verb(), "--extract-to-folder");
        assert_eq!(Command::Open.verb(), "--open");
        for lang in [Lang::Th, Lang::ZhCn] {
            assert_ne!(lang.extract_files_label(), EXTRACT_FILES_LABEL);
            assert_ne!(lang.extract_here_label(), EXTRACT_HERE_LABEL);
            assert_ne!(lang.extract_each_label(), EXTRACT_EACH_LABEL);
            assert_ne!(lang.open_label(), OPEN_LABEL);
        }
    }

    #[test]
    fn extract_to_names_the_folder_the_archive_gets() {
        for (name, stem) in [
            ("silent-wire.zip", "silent-wire"),
            ("frontier-lab-tycoon(1).zip", "frontier-lab-tycoon(1)"),
            ("photos.tar.gz", "photos"),
            ("photos.TAR.ZST", "photos"),
            ("photos.tgz", "photos"),
            ("v1.2.rar", "v1.2"),
            ("a.tar.mochi", "a.tar"),
        ] {
            assert_eq!(extract_stem(Path::new(name)).as_deref(), Some(stem));
        }
        // `&` is doubled in the classic menu only, and a long name is cut.
        let and = [file("/x/a&b.zip")];
        assert_eq!(
            extract_folder_entry(&and, Lang::En).map(|e| e.label),
            Some("Extract to \"a&&b\\\"".to_owned())
        );
        assert_eq!(
            Command::ExtractFolder.title(&and, Lang::En).as_deref(),
            Some("Extract to \"a&b\\\"")
        );
        let long = [file(&format!("/x/{}.zip", "n".repeat(100)))];
        let label = extract_folder_text(&long, Lang::En, true).unwrap_or_default();
        assert!(label.contains('\u{2026}'), "{label}");
        for lang in [Lang::Th, Lang::ZhCn] {
            let label = extract_folder_text(&and, lang, true).unwrap_or_default();
            assert!(label.ends_with("a&&b\\\""), "{label}");
        }
    }

    #[test]
    fn the_form_then_one_entry_per_format_with_zip_first() {
        let rows = menu_entries(&[file("/x/notes.txt")], Lang::En);
        let rows: Vec<_> = rows.iter().map(|r| (r.offset, r.label.as_str())).collect();
        assert_eq!(
            rows,
            [
                (CMD_PANEL, "Add to archive..."),
                (CMD_NOW_ZIP, "Add to \"notes.zip\""),
                (CMD_NOW, "Add to \"notes.mochi\""),
                (CMD_NOW_TAR_GZ, "Add to \"notes.tar.gz\""),
                (CMD_NOW_TAR_ZST, "Add to \"notes.tar.zst\""),
            ]
        );
        assert!(menu_entries(&[], Lang::En).is_empty());
    }

    #[test]
    fn a_format_is_not_offered_for_archives_alone_or_for_a_name_that_is_selected() {
        let offered = |items: &[Item]| NowFormat::ALL.map(|f| offers_now(items, f));
        assert_eq!(offered(&[file("/x/a.txt")]), [true; 4]);
        assert_eq!(offered(&[dir("/x/a.zip")]), [true; 4], "a folder");
        assert_eq!(offered(&[file("/x/a.ZIP")]), [false; 4]);
        assert_eq!(offered(&[file("/x/a.zip"), file("/x/b.gz")]), [false; 4]);
        // An archive among other files is packed with them.
        assert_eq!(offered(&[file("/x/a.zip"), file("/x/b.txt")]), [true; 4]);
        // Several items: the folder's name counts.
        let two = [file("/x/trip/a.txt"), file("/x/trip/trip.zip")];
        assert_eq!(offered(&two), [false, true, true, true]);
        assert_eq!(Command::Now(NowFormat::Zip).title(&two, Lang::En), None);
    }

    #[test]
    fn the_windows_display_language_picks_the_labels() {
        assert_eq!(Lang::from_langid(0x0409), Lang::En); // en-US
        assert_eq!(Lang::from_langid(0x041e), Lang::Th); // th-TH
        assert_eq!(Lang::from_langid(0x0804), Lang::ZhCn); // zh-CN
        assert_eq!(Lang::from_langid(0x0404), Lang::ZhCn); // zh-TW
        assert_eq!(Lang::from_langid(0x0407), Lang::En); // de-DE
        let items = [file("/x/notes.txt")];
        for lang in [Lang::En, Lang::Th, Lang::ZhCn] {
            let rows = menu_entries(&items, lang);
            assert_eq!(rows[0].label, lang.panel_label());
            for (row, format) in rows[1..].iter().zip(NowFormat::ALL) {
                let name = format!("\"notes{}\"", format.extension());
                assert!(row.label.ends_with(&name), "{}", row.label);
            }
        }
        assert_ne!(Lang::Th.panel_label(), PANEL_LABEL);
        assert_ne!(Lang::ZhCn.panel_label(), PANEL_LABEL);
    }

    #[test]
    fn one_file_drops_its_extension() {
        assert_eq!(
            archive_stem(&[file("/home/a/report.final.txt")]),
            "report.final"
        );
        assert_eq!(
            add_now_label(&[file("/x/notes.txt")], NowFormat::Mochi, Lang::En),
            "Add to \"notes.mochi\""
        );
    }

    #[test]
    fn one_folder_keeps_its_whole_name() {
        assert_eq!(archive_stem(&[dir("/x/photos.2026")]), "photos.2026");
    }

    #[test]
    fn several_items_use_the_parent_folder() {
        let items = [
            file("/x/trip/a.jpg"),
            dir("/x/trip/b"),
            file("/x/trip/c.txt"),
        ];
        assert_eq!(archive_stem(&items), "trip");
    }

    #[test]
    fn nameless_cases_fall_back_to_archive() {
        assert_eq!(archive_stem(&[]), "archive");
        assert_eq!(archive_stem(&[file("/a.txt"), file("/b.txt")]), "archive");
        assert_eq!(archive_stem(&[dir("/")]), "archive");
    }

    #[test]
    fn ampersand_is_doubled_and_long_names_are_cut() {
        assert_eq!(
            add_now_label(&[file("/x/Tom & Jerry.avi")], NowFormat::Mochi, Lang::En),
            "Add to \"Tom && Jerry.mochi\""
        );
        let long = "n".repeat(100);
        let label = add_now_label(&[dir(&format!("/x/{long}"))], NowFormat::Mochi, Lang::En);
        assert_eq!(
            label.chars().count(),
            "Add to \"\".mochi".len() + MAX_LABEL_NAME
        );
        assert!(label.contains('\u{2026}'));
    }

    #[test]
    fn find_appears_only_when_the_selection_holds_a_folder() {
        let rows = |items: &[Item]| menu_rows(items, Lang::En, false);
        let labels =
            |items: &[Item]| -> Vec<String> { rows(items).into_iter().map(|r| r.label).collect() };
        // Files only: the Add rows, no Find.
        assert_eq!(
            labels(&[file("/x/a.txt"), file("/x/b.txt")]),
            [
                "Add to archive...",
                "Add to \"x.zip\"",
                "Add to \"x.mochi\"",
                "Add to \"x.tar.gz\"",
                "Add to \"x.tar.zst\""
            ]
        );
        // One folder: the Add rows and Find, Find last, at offset 2.
        let one = rows(&[dir("/x/photos")]);
        assert_eq!(
            one.iter().map(|r| r.offset).collect::<Vec<_>>(),
            [
                CMD_PANEL,
                CMD_NOW_ZIP,
                CMD_NOW,
                CMD_NOW_TAR_GZ,
                CMD_NOW_TAR_ZST,
                CMD_FIND
            ]
        );
        assert_eq!(one[5].label, "Find in MOCHI archives");
        // Several folders, or folders among files, show Find once.
        assert_eq!(rows(&[dir("/x/a"), dir("/x/b")]).len(), 6);
        assert_eq!(rows(&[file("/x/a.txt"), dir("/x/b")]).len(), 6);
        // No items, no rows.
        assert!(rows(&[]).is_empty());
        assert!(find_entry(&[file("/x/a.txt")], Lang::En).is_none());
    }

    #[test]
    fn on_a_folders_background_only_find_is_offered() {
        let rows = menu_rows(&[dir("/x/open-folder")], Lang::En, true);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].offset, CMD_FIND);
        assert_eq!(rows[0].label, "Find in MOCHI archives");
        // A background with no folder resolved shows nothing.
        assert!(menu_rows(&[], Lang::En, true).is_empty());
        assert!(menu_rows(&[file("/x/a.txt")], Lang::En, true).is_empty());
    }

    #[test]
    fn ids_used_covers_the_highest_row() {
        assert_eq!(ids_used(&[]), 0);
        assert_eq!(ids_used(&menu_rows(&[file("/x/a")], Lang::En, false)), 10);
        assert_eq!(ids_used(&menu_rows(&[dir("/x/a")], Lang::En, false)), 10);
        assert_eq!(ids_used(&menu_rows(&[dir("/x/a")], Lang::En, true)), 3);
        assert!(ids_used(&menu_rows(&[dir("/x/a")], Lang::En, false)) <= CMD_COUNT);
    }

    #[test]
    fn find_is_given_the_folders_only() {
        let items = [
            file("/x/a.txt"),
            dir("/x/d1"),
            file("/x/b.txt"),
            dir("/x/d2"),
        ];
        assert_eq!(
            find_paths(&items),
            [PathBuf::from("/x/d1"), PathBuf::from("/x/d2")]
        );
        let args = launch_args(VERB_FIND, &find_paths(&items));
        assert_eq!(
            args,
            vec![
                OsString::from("--find"),
                OsString::from("--"),
                OsString::from("/x/d1"),
                OsString::from("/x/d2")
            ]
        );
        assert!(find_paths(&[file("/x/a.txt")]).is_empty());
    }

    #[test]
    fn the_find_label_is_localized_and_keeps_the_product_name() {
        assert_eq!(Lang::En.find_label(), "Find in MOCHI archives");
        for lang in [Lang::Th, Lang::ZhCn] {
            let label = lang.find_label();
            assert_ne!(label, FIND_LABEL);
            assert!(label.contains("MOCHI"), "{label}");
            assert!(!label.contains('&'), "no accelerator marker");
        }
        let rows = menu_rows(&[dir("/x/d")], Lang::Th, false);
        assert_eq!(rows[5].label, Lang::Th.find_label());
        let rows = menu_rows(&[dir("/x/d")], Lang::ZhCn, false);
        assert_eq!(rows[5].label, Lang::ZhCn.find_label());
    }

    #[test]
    fn arguments_are_verb_separator_then_each_path() {
        let paths = [PathBuf::from("-rf"), PathBuf::from("/x/a b.txt")];
        let args = launch_args(VERB_NOW, &paths);
        assert_eq!(
            args,
            vec![
                OsString::from("--add-now"),
                OsString::from("--"),
                OsString::from("-rf"),
                OsString::from("/x/a b.txt")
            ]
        );
    }
}
