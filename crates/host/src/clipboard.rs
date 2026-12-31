use crate::picture_file::Pixels;
use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_BITMAP, CF_DIB, CF_HDROP, CF_UNICODETEXT, CLIPBOARD_FORMAT};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::{Result, w};

/// The longest text that is shared, in bytes.
pub const MAX_CLIPBOARD: usize = 1024 * 1024;
/// The most files and folders that are looked at. One more than any caller takes.
const MAX_PATHS: u32 = 1001;
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// How often in a row the same content is tried.
const MAX_FAILED: u32 = 30;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Copied {
    Text(String),
    /// As PNG.
    Picture(Vec<u8>),
    /// Files and folders of this computer.
    Files(Vec<PathBuf>),
}

/// What is on the clipboard, as it is there.
#[derive(Hash)]
enum Content {
    Text(String),
    Picture(Pixels),
    Files(Vec<PathBuf>),
}

impl Content {
    fn mark(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }
}

/// Watches what is copied on this computer, and puts something there. Dropping it stops that.
pub struct Clipboard {
    put: mpsc::Sender<Copied>,
}

impl Clipboard {
    /// Calls `copied` with everything new, and with what is there already only if `also_present`.
    ///
    /// It waits while `may_share` says no, and is left out when password managers mark it as not
    /// for others.
    pub fn start(
        also_present: bool,
        may_share: impl Fn() -> bool + Send + 'static,
        copied: impl Fn(Copied) + Send + 'static,
    ) -> Self {
        let (put, come) = mpsc::channel();
        // SAFETY: a plain call.
        let number = || unsafe { GetClipboardSequenceNumber() };
        // Windows counts from 1; 0 means that it cannot be known.
        let mut seen = if also_present { 0 } else { number() };
        thread::spawn(move || {
            // The mark of the last that went either way, so that two computers do not send one
            // thing back and forth for ever.
            let mut last = None;
            let mut failed = 0;
            loop {
                match come.recv_timeout(LOOK_EVERY) {
                    Ok(new) => {
                        // It fails while another program holds the clipboard for long. The person
                        // copies again then.
                        let content = match new {
                            Copied::Text(t) if t.len() > MAX_CLIPBOARD => continue,
                            Copied::Text(t) => Content::Text(t),
                            Copied::Files(f) => Content::Files(f),
                            Copied::Picture(png) => match Pixels::from_png(&png) {
                                Ok(p) => Content::Picture(p),
                                Err(_) => continue,
                            },
                        };
                        if write(&content).is_ok() {
                            seen = number();
                            last = Some(content.mark());
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {
                        let now = number();
                        if now == seen || !may_share() {
                            continue;
                        }
                        // Read again next time when the clipboard is busy, or the program that
                        // copied has not brought it yet. Some never do.
                        let content = read();
                        if content.is_err() && failed < MAX_FAILED {
                            failed += 1;
                            continue;
                        }
                        failed = 0;
                        let content = content.unwrap_or_default();
                        seen = now;
                        let Some(content) = content else { continue };
                        let mark = Some(content.mark());
                        if last == mark {
                            continue;
                        }
                        last = mark;
                        match content {
                            Content::Text(t) => copied(Copied::Text(t)),
                            Content::Files(f) => copied(Copied::Files(f)),
                            Content::Picture(p) => {
                                if let Ok(png) = p.to_png() {
                                    copied(Copied::Picture(png));
                                }
                            }
                        }
                    }
                }
            }
        });
        Self { put }
    }

    pub fn put(&self, new: Copied) {
        self.put.send(new).ok();
    }
}

struct Open;

impl Open {
    fn new() -> Result<Self> {
        let mut tries = 0;
        loop {
            // SAFETY: closed again by `drop`.
            match unsafe { OpenClipboard(None) } {
                Ok(()) => return Ok(Self),
                // Clipboard managers and other remote programs hold it for a while after a change.
                Err(e) if tries == 100 => return Err(e),
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
            tries += 1;
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: this thread opened it.
        unsafe { CloseClipboard() }.ok();
    }
}

/// `None` when there is nothing that can be shared, too much of it, or it is not for others.
fn read() -> Result<Option<Content>> {
    let _open = Open::new()?;
    // SAFETY: the clipboard is open, so what it gives stays as it is.
    unsafe {
        let secret = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        if IsClipboardFormatAvailable(secret).is_ok() {
            return Ok(None);
        }
        // Programs that copy text add a picture of it, so pictures come last.
        let is_there = |f: &CLIPBOARD_FORMAT| IsClipboardFormatAvailable(f.0.into()).is_ok();
        let formats = [CF_HDROP, CF_UNICODETEXT, CF_BITMAP];
        let Some(format) = formats.into_iter().find(is_there) else {
            return Ok(None);
        };
        let data = GetClipboardData(format.0.into())?;
        Ok(match format {
            CF_HDROP => paths(HDROP(data.0)).map(Content::Files),
            CF_UNICODETEXT => words(HGLOBAL(data.0)).map(Content::Text),
            _ => {
                let picture = Pixels::from_bitmap(HBITMAP(data.0));
                picture.ok().map(Content::Picture)
            }
        })
    }
}

unsafe fn words(memory: HGLOBAL) -> Option<String> {
    // SAFETY: the memory stays while it is locked, and `size` is how much there is of it.
    unsafe {
        let size = GlobalSize(memory);
        let at = GlobalLock(memory).cast::<u16>();
        if at.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(at, size / 2);
        let words = all.split(|c| *c == 0).next().unwrap_or_default();
        let text = (words.len() <= MAX_CLIPBOARD).then(|| String::from_utf16_lossy(words));
        GlobalUnlock(memory).ok();
        text.filter(|t| !t.is_empty() && t.len() <= MAX_CLIPBOARD)
    }
}

unsafe fn paths(files: HDROP) -> Option<Vec<PathBuf>> {
    // SAFETY: plain calls on what the open clipboard gave.
    unsafe {
        let count = DragQueryFileW(files, u32::MAX, None).min(MAX_PATHS);
        let path = |i| {
            let mut words = vec![0; DragQueryFileW(files, i, None) as usize + 1];
            let length = DragQueryFileW(files, i, Some(&mut words)) as usize;
            PathBuf::from(OsString::from_wide(&words[..length]))
        };
        (count > 0).then(|| (0..count).map(path).collect())
    }
}

/// The bytes that Windows wants for it.
fn pack(content: &Content) -> (CLIPBOARD_FORMAT, Vec<u8>) {
    let bytes = |words: Vec<u16>| words.into_iter().flat_map(u16::to_le_bytes);
    match content {
        Content::Text(t) => {
            let words = t.encode_utf16().filter(|c| *c != 0).chain([0]).collect();
            (CF_UNICODETEXT, bytes(words).collect())
        }
        Content::Files(files) => {
            let mut words: Vec<u16> = Vec::new();
            for f in files {
                words.extend(f.as_os_str().encode_wide().chain([0]));
            }
            words.push(0);
            // `DROPFILES`: where the paths begin, a point that says nothing, and wide letters.
            let head = [20_u32, 0, 0, 0, 1].into_iter().flat_map(u32::to_le_bytes);
            (CF_HDROP, head.chain(bytes(words)).collect())
        }
        Content::Picture(p) => {
            // `BITMAPINFOHEADER`: its size, width, height, 1 plane of 24 bits, not packed.
            let head = [40, p.width, p.height, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
            let mut all: Vec<u8> = head.into_iter().flat_map(u32::to_le_bytes).collect();
            all.reserve(p.bgr.len());
            // The lowest row comes first.
            let stride = Pixels::stride(p.width).max(1) as usize;
            for row in p.bgr.chunks(stride).rev() {
                all.extend_from_slice(row);
            }
            (CF_DIB, all)
        }
    }
}

fn write(content: &Content) -> Result<()> {
    let (format, bytes) = pack(content);
    let _open = Open::new()?;
    // SAFETY: the memory has room for `bytes`. Windows owns it once `SetClipboardData` succeeds,
    // and until then it is ours to free.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let at = GlobalLock(memory).cast::<u8>();
        if !at.is_null() {
            at.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            GlobalUnlock(memory).ok();
        }
        let set = EmptyClipboard()
            .and_then(|()| SetClipboardData(format.0.into(), Some(HANDLE(memory.0))).map(|_| ()));
        if set.is_err() {
            let _ = GlobalFree(Some(memory));
        }
        set
    }
}
