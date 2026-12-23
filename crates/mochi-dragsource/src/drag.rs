//! The COM side: `IDataObject`, `IDropSource`, `DoDragDrop`, the drag image and
//! the progress window. Everything unsafe in this crate is here, each block
//! with a `SAFETY:` comment.

use std::cell::Cell;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::core::{implement, Error, Ref, Result, BOOL, GUID, HRESULT, HSTRING};
use windows::Win32::Foundation::{
    GlobalFree, COLORREF, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
    DV_E_FORMATETC, E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY, HGLOBAL, OLE_E_ADVISENOTSUPPORTED,
    POINT, SIZE, S_OK, TRUE,
};
use windows::Win32::Graphics::Gdi::{
    CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Com::{
    CoCreateInstance, IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA,
    CLSCTX_INPROC_SERVER, DATADIR_GET, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0,
    TYMED_HGLOBAL,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize, OleUninitialize, CF_HDROP,
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::{
    CLSID_DragDropHelper, IDragSourceHelper, IProgressDialog, SHCreateDataObject,
    SHCreateStdEnumFmtEtc, DROPFILES, PROGDLG_AUTOTIME, PROGDLG_NOMINIMIZE, SHDRAGIMAGE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetAncestor, GetCursorPos, GetWindowThreadProcessId,
    MsgWaitForMultipleObjectsEx, PeekMessageW, PostQuitMessage, TranslateMessage, WindowFromPoint,
    GA_ROOT, MSG, MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS, PEEK_MESSAGE_REMOVE_TYPE, PM_QS_PAINT,
    PM_QS_POSTMESSAGE, PM_QS_SENDMESSAGE, PM_REMOVE, QS_PAINT, QS_POSTMESSAGE, QS_SENDMESSAGE,
    QS_TIMER, WM_QUIT,
};

use crate::{Outcome, Payload, Picture, State, Words};

/// `CLSID_ProgressDialog` (shlguid.h).
const CLSID_PROGRESS_DIALOG: GUID = GUID::from_u128(0xf8383852_fcd3_11d1_a6b9_006097df5bd4);

/// A wait shorter than this shows no progress window.
const SHOW_AFTER: Duration = Duration::from_millis(400);

/// How long one turn of the wait sleeps when no message comes.
const TURN_MS: u32 = 40;

/// Most messages handled in one turn, so the payload is looked at again.
const MESSAGES_PER_TURN: usize = 64;

/// The one format offered besides what the drag image helper stores.
fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn is_hdrop(format: &FORMATETC) -> bool {
    format.cfFormat == CF_HDROP.0
        && format.dwAspect == DVASPECT_CONTENT.0
        && format.tymed & TYMED_HGLOBAL.0 as u32 != 0
}

/// A `CF_HDROP` block (`DROPFILES`, then the paths in UTF-16, each ended by a
/// zero, then one more zero). The caller owns the memory.
fn hdrop(paths: &[PathBuf]) -> Result<HGLOBAL> {
    let mut names: Vec<u16> = Vec::new();
    for path in paths {
        names.extend(path.as_os_str().encode_wide());
        names.push(0);
    }
    names.push(0);
    let header = std::mem::size_of::<DROPFILES>();
    let size = header + names.len() * 2;
    // SAFETY: takes plain values and returns a new block or an error.
    let block = unsafe { GlobalAlloc(GMEM_MOVEABLE, size)? };
    // SAFETY: `block` was just allocated and is not locked elsewhere.
    let at = unsafe { GlobalLock(block) };
    if at.is_null() {
        // SAFETY: `block` is ours and unlocked; nobody else has it yet.
        let _ = unsafe { GlobalFree(Some(block)) };
        return Err(Error::from(E_OUTOFMEMORY));
    }
    let head = DROPFILES {
        pFiles: header as u32,
        fWide: TRUE,
        ..Default::default()
    };
    // SAFETY: the block holds `size` = header + names bytes, so both writes
    // stay inside it; `write_unaligned` and a byte copy need no alignment.
    unsafe {
        at.cast::<DROPFILES>().write_unaligned(head);
        std::ptr::copy_nonoverlapping(
            names.as_ptr().cast::<u8>(),
            at.cast::<u8>().add(header),
            names.len() * 2,
        );
    }
    // SAFETY: undoes the lock above. It reports "no longer locked" as an
    // error with code 0, which is success here.
    let _ = unsafe { GlobalUnlock(block) };
    Ok(block)
}

/// The dragged files by path. The paths are answered at any time, also while
/// the files are still being written: programs under the pointer look at them
/// to choose a cursor. Only a drop makes a program open them, and that is held
/// back until they are complete.
#[implement(IDataObject)]
struct Files {
    paths: Vec<PathBuf>,
    /// The shell's own data object keeps what the drag image helper stores.
    extras: IDataObject,
}

#[allow(non_snake_case)]
impl IDataObject_Impl for Files_Impl {
    fn GetData(&self, format: *const FORMATETC) -> Result<STGMEDIUM> {
        // SAFETY: null or a FORMATETC valid for this call, by the COM contract.
        let wanted = unsafe { format.as_ref() }.ok_or_else(|| Error::from(E_INVALIDARG))?;
        if is_hdrop(wanted) {
            return Ok(STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 {
                    hGlobal: hdrop(&self.paths)?,
                },
                pUnkForRelease: ManuallyDrop::new(None),
            });
        }
        // SAFETY: passes the caller's valid pointer on.
        unsafe { self.extras.GetData(format) }
    }

    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
        Err(Error::from(DV_E_FORMATETC))
    }

    fn QueryGetData(&self, format: *const FORMATETC) -> HRESULT {
        // SAFETY: null or a FORMATETC valid for this call, by the COM contract.
        match unsafe { format.as_ref() } {
            None => E_INVALIDARG,
            Some(f) if is_hdrop(f) => S_OK,
            // SAFETY: passes the caller's valid pointer on.
            Some(_) => unsafe { self.extras.QueryGetData(format) },
        }
    }

    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        // SAFETY: null or writable for this call, by the COM contract.
        if let Some(out) = unsafe { out.as_mut() } {
            out.ptd = std::ptr::null_mut();
        }
        E_NOTIMPL
    }

    fn SetData(
        &self,
        format: *const FORMATETC,
        medium: *const STGMEDIUM,
        release: BOOL,
    ) -> Result<()> {
        // SAFETY: passes the caller's valid pointers, and with `release` the
        // ownership of the medium, on unchanged.
        unsafe { self.extras.SetData(format, medium, release.as_bool()) }
    }

    fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
        if direction != DATADIR_GET.0 as u32 {
            return Err(Error::from(E_NOTIMPL));
        }
        // SAFETY: the slice lives across the call, which copies it.
        unsafe { SHCreateStdEnumFmtEtc(&[hdrop_format()]) }
    }

    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> {
        Err(Error::from(OLE_E_ADVISENOTSUPPORTED))
    }

    fn DUnadvise(&self, _: u32) -> Result<()> {
        Err(Error::from(OLE_E_ADVISENOTSUPPORTED))
    }

    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        Err(Error::from(OLE_E_ADVISENOTSUPPORTED))
    }
}

fn cursor() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: `at` is writable for the call.
    unsafe { GetCursorPos(&mut at) }.ok().map(|()| (at.x, at.y))
}

/// Whether the pointer is over a window of this process. The web view under it
/// belongs to another process, so its top-level window is what counts.
fn over_own_window() -> bool {
    let Some((x, y)) = cursor() else {
        return false;
    };
    let mut owner = 0u32;
    // SAFETY: plain values; a null window gives a null root, which gives thread
    // 0 and leaves `owner` at 0. `owner` is writable for the call.
    unsafe {
        let root = GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT);
        GetWindowThreadProcessId(root, Some(&mut owner));
        owner == GetCurrentProcessId()
    }
}

#[implement(IDropSource)]
struct Source {
    payload: Rc<dyn Payload>,
    words: Words,
    /// The last answer of the program under the pointer, and where the pointer
    /// was then.
    last: Cell<Option<(DROPEFFECT, (i32, i32))>>,
}

impl Source {
    /// Whether letting go here is known to drop nothing: the place under the
    /// pointer refused, and the pointer has not moved since it was asked. After
    /// a quick fling the last answer is about an earlier place and says nothing.
    fn refused_here(&self) -> bool {
        match self.last.get() {
            Some((effect, at)) => effect == DROPEFFECT_NONE && cursor() == Some(at),
            None => false,
        }
    }

    /// Wait until the files are complete. `false`: they will not come, or the
    /// user pressed Cancel.
    fn wait(&self) -> bool {
        let began = Instant::now();
        let mut window: Option<ProgressWindow> = None;
        loop {
            match self.payload.state() {
                State::Ready => return true,
                State::Failed => return false,
                State::Working => {}
            }
            match &window {
                Some(w) if w.cancelled() => {
                    self.payload.cancel();
                    return false;
                }
                Some(w) => w.show(self.payload.progress()),
                None if began.elapsed() >= SHOW_AFTER => {
                    window = ProgressWindow::open(&self.words);
                }
                None => {}
            }
            if !pump() {
                self.payload.cancel();
                return false;
            }
        }
    }
}

#[allow(non_snake_case)]
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() || self.payload.state() == State::Failed {
            return DRAGDROP_S_CANCEL;
        }
        if keys.contains(MK_LBUTTON) {
            return S_OK;
        }
        if over_own_window() || self.refused_here() || !self.wait() {
            return DRAGDROP_S_CANCEL;
        }
        DRAGDROP_S_DROP
    }

    fn GiveFeedback(&self, effect: DROPEFFECT) -> HRESULT {
        self.last.set(cursor().map(|at| (effect, at)));
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Sleep for a moment, then handle this thread's waiting messages, so that its
/// windows keep painting and answering. Mouse and keyboard messages stay in the
/// queue: the drag still owns the pointer. `false`: the app is quitting.
fn pump() -> bool {
    // SAFETY: waits on no handles; plain values only.
    unsafe {
        MsgWaitForMultipleObjectsEx(
            None,
            TURN_MS,
            QS_SENDMESSAGE | QS_POSTMESSAGE | QS_PAINT | QS_TIMER,
            MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS(0),
        );
    }
    let which = PEEK_MESSAGE_REMOVE_TYPE(
        PM_REMOVE.0 | PM_QS_SENDMESSAGE.0 | PM_QS_POSTMESSAGE.0 | PM_QS_PAINT.0,
    );
    let mut message = MSG::default();
    for _ in 0..MESSAGES_PER_TURN {
        // SAFETY: `message` is writable for the call.
        if !unsafe { PeekMessageW(&mut message, None, 0, 0, which) }.as_bool() {
            break;
        }
        if message.message == WM_QUIT {
            // SAFETY: plain value; puts the message back for the app's own loop.
            unsafe { PostQuitMessage(message.wParam.0 as i32) };
            return false;
        }
        // SAFETY: `message` was filled in by PeekMessageW.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    true
}

/// The system's progress window. It runs on a thread of its own.
struct ProgressWindow(IProgressDialog);

impl ProgressWindow {
    fn open(words: &Words) -> Option<Self> {
        // SAFETY: COM is initialised on this thread (`drag`); the strings live
        // across the calls, which copy them.
        unsafe {
            let window: IProgressDialog =
                CoCreateInstance(&CLSID_PROGRESS_DIALOG, None, CLSCTX_INPROC_SERVER).ok()?;
            let _ = window.SetTitle(&HSTRING::from(words.title.as_str()));
            let _ = window.SetLine(1, &HSTRING::from(words.line.as_str()), false, None);
            window
                .StartProgressDialog(None, None, PROGDLG_AUTOTIME | PROGDLG_NOMINIMIZE, None)
                .ok()?;
            Some(ProgressWindow(window))
        }
    }

    fn cancelled(&self) -> bool {
        // SAFETY: a live interface pointer.
        unsafe { self.0.HasUserCancelled() }.as_bool()
    }

    fn show(&self, (done, total): (u64, u64)) {
        if total > 0 {
            // SAFETY: a live interface pointer and plain values.
            let _ = unsafe { self.0.SetProgress64(done.min(total), total) };
        }
    }
}

impl Drop for ProgressWindow {
    fn drop(&mut self) {
        // SAFETY: a live interface pointer.
        let _ = unsafe { self.0.StopProgressDialog() };
    }
}

/// `picture` as a 32-bit bitmap with premultiplied alpha.
fn bitmap(picture: &Picture<'_>) -> Option<HBITMAP> {
    let (w, h) = (picture.width as usize, picture.height as usize);
    let bytes = w.checked_mul(h)?.checked_mul(4)?;
    if bytes == 0 || picture.rgba.len() != bytes {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: i32::try_from(w).ok()?,
            // Negative: rows from the top.
            biHeight: -i32::try_from(h).ok()?,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    // SAFETY: `info` describes a w x h 32-bit bitmap and `bits` is writable.
    let made = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    if bits.is_null() {
        // SAFETY: the bitmap is ours and selected nowhere.
        let _ = unsafe { DeleteObject(made.into()) };
        return None;
    }
    let scaled = |c: u8, a: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
    let pixels: Vec<u8> = picture
        .rgba
        .chunks_exact(4)
        .flat_map(|p| {
            [
                scaled(p[2], p[3]),
                scaled(p[1], p[3]),
                scaled(p[0], p[3]),
                p[3],
            ]
        })
        .collect();
    // SAFETY: the section holds exactly w * h * 4 bytes, the length of `pixels`.
    unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len()) };
    Some(made)
}

/// Put `picture` under the pointer. Best effort: without it the drag shows the
/// system's plain cursor.
fn attach_picture(data: &IDataObject, picture: &Picture<'_>) {
    let Some(made) = bitmap(picture) else {
        return;
    };
    let image = SHDRAGIMAGE {
        sizeDragImage: SIZE {
            cx: picture.width as i32,
            cy: picture.height as i32,
        },
        ptOffset: POINT { x: 0, y: 0 },
        hbmpDragImage: made,
        crColorKey: COLORREF(0),
    };
    // SAFETY: COM is initialised on this thread; `image` and `data` live across
    // the call. The helper owns the bitmap once it has accepted it.
    let taken = unsafe {
        CoCreateInstance::<_, IDragSourceHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)
            .and_then(|helper| helper.InitializeFromBitmap(&image, data))
    };
    if taken.is_err() {
        // SAFETY: the helper did not take the bitmap, so it is still ours.
        let _ = unsafe { DeleteObject(made.into()) };
    }
}

fn data_object(paths: Vec<PathBuf>) -> Result<IDataObject> {
    // SAFETY: no folder, no items and no inner object: an empty data object.
    let extras: IDataObject = unsafe { SHCreateDataObject(None, None, None)? };
    Ok(Files { paths, extras }.into())
}

/// Leaves OLE again when the drag is over.
struct Ole;

impl Ole {
    fn enter() -> Result<Self> {
        // SAFETY: takes no pointer. On a thread that already entered OLE it
        // only counts; it fails on a thread of a multithreaded apartment.
        unsafe { OleInitialize(None)? };
        Ok(Ole)
    }
}

impl Drop for Ole {
    fn drop(&mut self) {
        // SAFETY: balances the successful OleInitialize of `enter`.
        unsafe { OleUninitialize() };
    }
}

/// Run a drag of the files at `paths` and return when it has ended. Call it on
/// the thread that owns the window the mouse button went down in, while the
/// button is still held.
///
/// `paths` need not exist yet: a drop waits for `payload` to be
/// [`State::Ready`]. The files are offered for copying and for moving, and the
/// program dropped on picks: Explorer moves within one drive, which is a rename
/// and takes no time or space however large the file, and copies to another
/// drive. So hand over only files nobody else needs.
pub fn drag(
    paths: Vec<PathBuf>,
    payload: Rc<dyn Payload>,
    words: Words,
    picture: Option<Picture<'_>>,
) -> Result<Outcome> {
    let _ole = Ole::enter()?;
    let data = data_object(paths)?;
    if let Some(picture) = picture {
        attach_picture(&data, &picture);
    }
    let source: IDropSource = Source {
        payload,
        words,
        last: Cell::new(None),
    }
    .into();
    let mut effect = DROPEFFECT_NONE;
    // SAFETY: both objects live across the call and `effect` is writable.
    let ended = unsafe {
        DoDragDrop(
            &data,
            &source,
            DROPEFFECT_COPY | DROPEFFECT_MOVE,
            &mut effect,
        )
    };
    match ended {
        DRAGDROP_S_DROP => Ok(Outcome::Dropped),
        DRAGDROP_S_CANCEL => Ok(Outcome::Cancelled),
        other => {
            other.ok()?;
            Ok(Outcome::Cancelled)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::cell::RefCell;

    use windows::Win32::System::Ole::ReleaseStgMedium;
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

    use super::*;

    /// Ready after `turns` looks, or never.
    struct Fake {
        turns: Cell<Option<u32>>,
        fails: bool,
        log: RefCell<Vec<&'static str>>,
    }

    impl Fake {
        fn new(turns: Option<u32>, fails: bool) -> Rc<Self> {
            Rc::new(Fake {
                turns: Cell::new(turns),
                fails,
                log: RefCell::default(),
            })
        }
    }

    impl Payload for Fake {
        fn state(&self) -> State {
            match self.turns.get() {
                Some(0) if self.fails => State::Failed,
                Some(0) => State::Ready,
                Some(n) => {
                    self.turns.set(Some(n - 1));
                    State::Working
                }
                None => State::Working,
            }
        }
        fn progress(&self) -> (u64, u64) {
            (1, 2)
        }
        fn cancel(&self) {
            self.log.borrow_mut().push("cancel");
        }
    }

    fn source(payload: Rc<Fake>) -> Source {
        Source {
            payload,
            words: Words::default(),
            last: Cell::new(None),
        }
    }

    #[test]
    fn the_data_object_names_files_that_do_not_exist_yet() {
        let _ole = Ole::enter().unwrap();
        let paths = vec![
            PathBuf::from(r"C:\nowhere\Ärchive & ço.bin"),
            PathBuf::from(r"C:\nowhere\文件"),
        ];
        let data = data_object(paths.clone()).unwrap();
        let format = hdrop_format();
        // SAFETY: `format` lives across the calls; the medium is an HGLOBAL
        // holding a DROPFILES block, released once at the end.
        unsafe {
            assert_eq!(data.QueryGetData(&format), S_OK);
            let mut medium = data.GetData(&format).unwrap();
            let drop = HDROP(medium.u.hGlobal.0);
            assert_eq!(DragQueryFileW(drop, u32::MAX, None), 2);
            for (n, path) in paths.iter().enumerate() {
                let mut buffer = [0u16; 260];
                let len = DragQueryFileW(drop, n as u32, Some(&mut buffer)) as usize;
                assert_eq!(
                    String::from_utf16_lossy(&buffer[..len]),
                    path.to_string_lossy()
                );
            }
            ReleaseStgMedium(&mut medium);
            let formats = data.EnumFormatEtc(DATADIR_GET.0 as u32).unwrap();
            let mut one = [FORMATETC::default()];
            assert_eq!(formats.Next(&mut one, None), S_OK);
            assert_eq!(one[0].cfFormat, CF_HDROP.0);
        }
    }

    #[test]
    fn a_drop_waits_until_the_files_are_complete() {
        assert!(source(Fake::new(Some(3), false)).wait());
        assert!(!source(Fake::new(Some(3), true)).wait());
    }

    #[test]
    fn a_long_wait_shows_the_progress_window_and_still_ends() {
        let _ole = Ole::enter().unwrap();
        // About 25 turns of 40 ms: past the moment the window opens.
        let fake = Fake::new(Some(25), false);
        assert!(source(Rc::clone(&fake)).wait());
        assert!(fake.log.borrow().is_empty(), "nobody pressed Cancel");
    }

    #[test]
    fn the_drag_goes_on_while_the_button_is_down_and_ends_on_escape_or_failure() {
        let held: IDropSource = source(Fake::new(None, false)).into();
        let failed: IDropSource = source(Fake::new(Some(0), true)).into();
        // SAFETY: live interface pointers and plain values.
        unsafe {
            assert_eq!(held.QueryContinueDrag(false, MK_LBUTTON), S_OK);
            assert_eq!(held.QueryContinueDrag(true, MK_LBUTTON), DRAGDROP_S_CANCEL);
            assert_eq!(
                failed.QueryContinueDrag(false, MK_LBUTTON),
                DRAGDROP_S_CANCEL
            );
        }
    }

    #[test]
    fn the_picture_is_premultiplied_and_a_wrong_size_is_refused() {
        let rgba = [255, 128, 0, 128, 1, 2, 3, 0];
        let good = Picture {
            rgba: &rgba,
            width: 2,
            height: 1,
        };
        let made = bitmap(&good).unwrap();
        // SAFETY: the bitmap is ours and selected nowhere.
        assert!(unsafe { DeleteObject(made.into()) }.as_bool());
        assert!(bitmap(&Picture { width: 3, ..good }).is_none());
        assert!(bitmap(&Picture { width: 0, ..good }).is_none());
    }
}
