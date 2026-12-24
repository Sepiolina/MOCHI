//! The Windows side of dragging entries out of an archive: an OLE drag source
//! whose files may still be on their way.
//!
//! The drag starts at once with the paths the files *will* have. The caller
//! extracts on a thread of its own while the user moves the pointer. When the
//! button is let go, the drop is held back ([`IDropSource::QueryContinueDrag`]
//! does not answer yet) until the [`Payload`] says the files are complete, so
//! the program dropped on is only ever told to take finished files. If that
//! takes longer than a moment, the system's own progress window shows it, with
//! a Cancel button.
//!
//! This crate reads no archive and writes no file. Everything unsafe is the
//! COM and Win32 boundary in `drag.rs`.
//!
//! [`IDropSource::QueryContinueDrag`]: https://learn.microsoft.com/windows/win32/api/oleidl/nf-oleidl-idropsource-querycontinuedrag

#![cfg_attr(not(windows), forbid(unsafe_code))]
#![cfg_attr(windows, deny(unsafe_op_in_unsafe_fn))]

#[cfg(windows)]
mod drag;
#[cfg(windows)]
pub use drag::drag;

/// Where the dragged files stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Still being written; a drop has to wait.
    Working,
    /// Complete, at the paths the drag names.
    Ready,
    /// They will not come; the drag ends without a drop.
    Failed,
}

/// The files behind a drag. Called on the thread that runs the drag, often,
/// so every method must return quickly.
pub trait Payload {
    fn state(&self) -> State;
    /// Done and total, in any one unit; a total of 0 means not known.
    fn progress(&self) -> (u64, u64);
    /// The user pressed Cancel in the progress window.
    fn cancel(&self);
}

/// The words of the progress window.
#[derive(Debug, Clone, Default)]
pub struct Words {
    pub title: String,
    pub line: String,
}

/// The picture under the pointer: straight-alpha RGBA, rows from the top.
#[derive(Debug, Clone, Copy)]
pub struct Picture<'a> {
    pub rgba: &'a [u8],
    pub width: u32,
    pub height: u32,
}

/// How a drag ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Something was dropped on; it may still be copying the files.
    Dropped,
    /// Esc, Cancel, a place that takes no files, the app's own window, or a
    /// payload that failed. Nobody will read the files.
    Cancelled,
}
