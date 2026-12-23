//! A real drag onto a real Explorer window, with the mouse driven by the test.
//! Ignored by default: it moves the pointer and needs a desktop with Explorer.
//! CI runs it on Windows (`cargo test -p mochi-dragsource -- --ignored`).

#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mochi_dragsource::{drag, Outcome, Payload, State, Words};
use windows::core::{w, BOOL, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, TRUE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEINPUT, MOUSE_EVENT_FLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, EnumWindows, GetClassNameW, GetWindowRect,
    GetWindowTextW, PeekMessageW, PostMessageW, SetCursorPos, SetWindowPos, HWND_TOPMOST, MSG,
    PM_REMOVE, SWP_SHOWWINDOW, WINDOW_STYLE, WM_CLOSE, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const SIZE: usize = 5_000_000;

/// The file appears only a while after the button was let go.
struct Late {
    path: PathBuf,
    released: Arc<AtomicBool>,
    since: Cell<Option<Instant>>,
}

impl Payload for Late {
    fn state(&self) -> State {
        if !self.released.load(Ordering::SeqCst) {
            return State::Working;
        }
        let since = self.since.get().unwrap_or_else(Instant::now);
        self.since.set(Some(since));
        if since.elapsed() < Duration::from_millis(1500) {
            return State::Working;
        }
        if !self.path.exists() {
            std::fs::write(&self.path, vec![7u8; SIZE]).unwrap();
        }
        State::Ready
    }
    fn progress(&self) -> (u64, u64) {
        (1, 3)
    }
    fn cancel(&self) {}
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    // SAFETY: one fully initialised INPUT of the size given.
    let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(sent, 1, "the mouse input was blocked");
}

struct Search {
    title: String,
    found: Option<HWND>,
}

unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
    // SAFETY: `search` is the `Search` that `explorer_window` passed, alive and
    // not otherwise borrowed during EnumWindows.
    let search = unsafe { &mut *(search.0 as *mut Search) };
    let (mut class, mut title) = ([0u16; 64], [0u16; 256]);
    // SAFETY: both buffers are writable for the calls.
    let (c, t) = unsafe {
        (
            GetClassNameW(window, &mut class) as usize,
            GetWindowTextW(window, &mut title) as usize,
        )
    };
    if String::from_utf16_lossy(&class[..c]) == "CabinetWClass"
        && String::from_utf16_lossy(&title[..t]).contains(&search.title)
    {
        search.found = Some(window);
    }
    TRUE
}

fn explorer_window(folder: &Path) -> HWND {
    let mut search = Search {
        title: folder.file_name().unwrap().to_string_lossy().into_owned(),
        found: None,
    };
    let began = Instant::now();
    loop {
        // SAFETY: `search` outlives the call, which runs `look` on this thread.
        let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut search as isize)) };
        if let Some(window) = search.found {
            return window;
        }
        assert!(
            began.elapsed() < Duration::from_secs(40),
            "no Explorer window"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn pump_for(time: Duration) {
    let began = Instant::now();
    let mut message = MSG::default();
    while began.elapsed() < time {
        // SAFETY: `message` is writable, and dispatched only once filled in.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The drive letter part of an absolute path.
fn drive(path: &Path) -> std::ffi::OsString {
    let first = path.components().next().unwrap();
    first.as_os_str().to_ascii_uppercase()
}

fn icacls(args: &[&std::ffi::OsStr]) -> String {
    let out = std::process::Command::new("icacls")
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "icacls: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
#[ignore = "drives the real mouse and needs Explorer"]
fn a_drop_on_explorer_gets_a_file_finished_after_the_button_was_let_go() {
    let temp = tempfile::tempdir().unwrap();
    let build = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    drop_from(temp.path(), &temp.path().join("mochi-same-drive"));
    if drive(temp.path()) == drive(build.path()) {
        println!("one drive only: the drop onto another drive was not run");
    } else {
        drop_from(build.path(), &temp.path().join("mochi-other-drive"));
    }
}

/// Drag a file from below `base` onto an Explorer window that shows `to`.
/// Within one drive it must be moved, else copied; either way it must end up
/// with the permissions of the folder it was dropped in.
fn drop_from(base: &Path, to: &Path) {
    let same_drive = drive(base) == drive(to);
    let from = base.join("from");
    let to = to.to_path_buf();
    std::fs::create_dir(&from).unwrap();
    std::fs::create_dir(&to).unwrap();
    // Everyone may read what is in `to`: a mark that is inherited.
    icacls(&[
        to.as_os_str(),
        "/grant".as_ref(),
        "*S-1-1-0:(OI)(CI)R".as_ref(),
    ]);
    // Not waited for: it may hand the folder to the running shell or stay.
    #[allow(clippy::zombie_processes)]
    std::process::Command::new("explorer.exe")
        .arg(&to)
        .spawn()
        .unwrap();
    let explorer = explorer_window(&to);
    std::thread::sleep(Duration::from_secs(3));

    // SAFETY: plain values and strings that live across the calls; the window
    // belongs to this thread and is destroyed at the end.
    let (mine, area) = unsafe {
        SetWindowPos(
            explorer,
            Some(HWND_TOPMOST),
            220,
            20,
            760,
            620,
            SWP_SHOWWINDOW,
        )
        .unwrap();
        let mine = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("STATIC"),
            &HSTRING::from("drag from here"),
            // SS_NOTIFY: a static control that takes the mouse.
            WS_POPUP | WS_VISIBLE | WINDOW_STYLE(0x100),
            10,
            300,
            150,
            100,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let mut area = RECT::default();
        GetWindowRect(explorer, &mut area).unwrap();
        SetCursorPos(80, 350).unwrap();
        (mine, area)
    };
    pump_for(Duration::from_millis(500));
    mouse(MOUSEEVENTF_LEFTDOWN, 0);
    pump_for(Duration::from_millis(200));

    let released = Arc::new(AtomicBool::new(false));
    let hand = {
        let released = Arc::clone(&released);
        // The middle of the file list, right of the navigation pane.
        let (x, y) = (
            area.left + (area.right - area.left) * 3 / 5,
            area.top + (area.bottom - area.top) * 3 / 4,
        );
        std::thread::spawn(move || {
            for step in 1..=30 {
                // SAFETY: plain values.
                unsafe { SetCursorPos(80 + (x - 80) * step / 30, 350 + (y - 350) * step / 30) }
                    .unwrap();
                mouse(MOUSEEVENTF_MOVE, 1);
                std::thread::sleep(Duration::from_millis(30));
            }
            std::thread::sleep(Duration::from_millis(700));
            mouse(MOUSEEVENTF_LEFTUP, 0);
            released.store(true, Ordering::SeqCst);
        })
    };
    let payload = Rc::new(Late {
        path: from.join("Ärchive ço.bin"),
        released,
        since: Cell::new(None),
    });
    let began = Instant::now();
    let outcome = drag(
        vec![payload.path.clone()],
        Rc::clone(&payload) as Rc<dyn Payload>,
        Words {
            title: "MOCHI".into(),
            line: "Extracting".into(),
        },
        None,
    )
    .unwrap();
    hand.join().unwrap();
    println!("the drag took {:?}", began.elapsed());
    assert_eq!(outcome, Outcome::Dropped);

    let copied = to.join("Ärchive ço.bin");
    let began = Instant::now();
    while std::fs::read(&copied).map_or(0, |b| b.len()) != SIZE {
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "Explorer copied nothing: {:?}",
            std::fs::read_dir(&to)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .collect::<Vec<_>>()
        );
        pump_for(Duration::from_millis(100));
    }
    assert!(std::fs::read(&copied).unwrap().iter().all(|b| *b == 7));
    println!(
        "same drive: {same_drive}; arrived after {:?}",
        began.elapsed()
    );
    assert_eq!(payload.path.exists(), !same_drive, "moved within a drive");
    let rights = icacls(&[copied.as_os_str()]);
    assert!(rights.contains("Everyone"), "not the folder's: {rights}");
    // SAFETY: both windows exist; Explorer's is only asked to close.
    unsafe {
        let _ = DestroyWindow(mine);
        let _ = PostMessageW(
            Some(explorer),
            WM_CLOSE,
            Default::default(),
            Default::default(),
        );
    }
}
