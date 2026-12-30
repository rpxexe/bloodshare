use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::core::{Result, w};

/// The longest text that is shared, in bytes.
pub const MAX_CLIPBOARD: usize = 1024 * 1024;
const LOOK_EVERY: Duration = Duration::from_millis(300);

/// Watches the text that is copied on this computer, and puts text there. Dropping it stops that.
///
/// shortcut: text only. Upgrade to pictures and files when people miss them.
pub struct Clipboard {
    put: mpsc::Sender<String>,
}

impl Clipboard {
    /// Calls `copied` with each new text. What was there before is not looked at.
    ///
    /// Text waits while `may_share` says no, and is left out when password managers mark it as not
    /// for others.
    pub fn start(
        may_share: impl Fn() -> bool + Send + 'static,
        copied: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (put, texts) = mpsc::channel::<String>();
        // SAFETY: a plain call.
        let number = || unsafe { GetClipboardSequenceNumber() };
        let mut seen = number();
        thread::spawn(move || {
            // The last text that went either way, so that two computers do not send one text back
            // and forth for ever.
            let mut last = None;
            loop {
                match texts.recv_timeout(LOOK_EVERY) {
                    Ok(text) => {
                        // It fails while another program holds the clipboard for long. The person
                        // copies again then.
                        if text.len() <= MAX_CLIPBOARD && write(&text).is_ok() {
                            seen = number();
                            last = Some(text);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {
                        let now = number();
                        if now == seen || !may_share() {
                            continue;
                        }
                        // Read again next time when the clipboard is busy.
                        let Ok(text) = read() else { continue };
                        seen = now;
                        if let Some(t) = text.filter(|t| last.as_ref() != Some(t)) {
                            copied(t.clone());
                            last = Some(t);
                        }
                    }
                }
            }
        });
        Self { put }
    }

    pub fn put(&self, text: String) {
        self.put.send(text).ok();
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
                Err(e) if tries == 5 => return Err(e),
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

/// `None` when there is no text, too much of it, or it is not for others.
fn read() -> Result<Option<String>> {
    let _open = Open::new()?;
    // SAFETY: the clipboard is open, so the memory stays as it is while it is locked, and `size`
    // is how much there is of it.
    unsafe {
        let secret = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let text = u32::from(CF_UNICODETEXT.0);
        if IsClipboardFormatAvailable(secret).is_ok() || IsClipboardFormatAvailable(text).is_err() {
            return Ok(None);
        }
        let memory = HGLOBAL(GetClipboardData(text)?.0);
        let size = GlobalSize(memory);
        let at = GlobalLock(memory).cast::<u16>();
        if at.is_null() {
            return Ok(None);
        }
        let all = std::slice::from_raw_parts(at, size / 2);
        let words = all.split(|c| *c == 0).next().unwrap_or_default();
        let text = (words.len() <= MAX_CLIPBOARD).then(|| String::from_utf16_lossy(words));
        GlobalUnlock(memory).ok();
        Ok(text.filter(|t| !t.is_empty() && t.len() <= MAX_CLIPBOARD))
    }
}

fn write(text: &str) -> Result<()> {
    let words: Vec<u16> = text.encode_utf16().filter(|c| *c != 0).chain([0]).collect();
    let _open = Open::new()?;
    // SAFETY: the memory has room for `words`. Windows owns it once `SetClipboardData` succeeds,
    // and until then it is ours to free.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(&words[..]))?;
        let at = GlobalLock(memory).cast::<u16>();
        if !at.is_null() {
            at.copy_from_nonoverlapping(words.as_ptr(), words.len());
            GlobalUnlock(memory).ok();
        }
        let set = EmptyClipboard().and_then(|()| {
            SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0))).map(|_| ())
        });
        if set.is_err() {
            let _ = GlobalFree(Some(memory));
        }
        set
    }
}
