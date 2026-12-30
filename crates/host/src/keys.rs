use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LWIN, VK_RWIN, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

type OnKey = Box<dyn Fn(u16, bool, bool)>;

struct Grab {
    active: Arc<AtomicBool>,
    on_key: OnKey,
    held: Vec<(u16, bool)>,
}

thread_local!(static GRAB: RefCell<Option<Grab>> = const { RefCell::new(None) });

/// Takes the keys that are pressed in a session window, by their place on the keyboard, so that
/// they work on the other computer and not on this one.
///
/// It looks at keys only while a window of this program is in front and `active` is set. The
/// Windows key and Alt+Tab stay with this computer, so there is always a way out.
pub struct KeyGrab {
    thread: u32,
}

impl KeyGrab {
    /// Calls `on_key(scan_code, extended, down)`, which must be quick: Windows waits for it.
    pub fn start(
        active: Arc<AtomicBool>,
        on_key: impl Fn(u16, bool, bool) + Send + 'static,
    ) -> Result<Self> {
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            GRAB.set(Some(Grab {
                active,
                on_key: Box::new(on_key),
                held: Vec::new(),
            }));
            // SAFETY: the hook runs on this thread, which has the message loop it needs, and is
            // removed before the thread ends.
            unsafe {
                let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
                    Ok(hook) => hook,
                    Err(e) => {
                        send.send(Err(e)).ok();
                        return;
                    }
                };
                // Makes the message queue, so that the message of `drop` cannot come too early.
                let mut message = MSG::default();
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                send.send(Ok(GetCurrentThreadId())).ok();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
                let _ = UnhookWindowsHookEx(hook);
            }
            GRAB.with_borrow_mut(|g| g.as_mut().map(Grab::let_go));
        });
        Ok(Self {
            thread: receive.recv().expect("the thread always answers")?,
        })
    }
}

impl Drop for KeyGrab {
    fn drop(&mut self) {
        // SAFETY: a plain call. It fails only if the thread is gone already.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

impl Grab {
    /// `true` when the key was for the other computer, and this one must not see it.
    fn key(&mut self, key: &KBDLLHOOKSTRUCT) -> bool {
        // Keys that a program sent, as our own host side does, would go round in circles.
        if key.flags.contains(LLKHF_INJECTED) {
            return false;
        }
        let code = (key.scanCode as u16, key.flags.contains(LLKHF_EXTENDED));
        let down = !key.flags.contains(LLKHF_UP);
        let virtual_key = key.vkCode as u16;
        let stays = [VK_LWIN.0, VK_RWIN.0].contains(&virtual_key)
            || virtual_key == VK_TAB.0 && key.flags.contains(LLKHF_ALTDOWN);
        if stays || !self.active.load(Ordering::Relaxed) || !in_front() {
            self.let_go();
            return false;
        }
        // The release of a key that was pressed before the grab belongs to this computer.
        if !down && !self.held.contains(&code) {
            return false;
        }
        self.held.retain(|k| *k != code);
        if down {
            self.held.push(code);
        }
        (self.on_key)(code.0, code.1, down);
        true
    }

    fn let_go(&mut self) {
        for (code, extended) in self.held.drain(..) {
            (self.on_key)(code, extended, false);
        }
    }
}

fn in_front() -> bool {
    let mut process = 0;
    // SAFETY: plain calls; `process` is valid for the call and stays 0 without a window.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process));
        process == GetCurrentProcessId()
    }
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for this code Windows passes a `KBDLLHOOKSTRUCT` that lives for the call.
        let key = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if GRAB.with_borrow_mut(|g| g.as_mut().is_some_and(|g| g.key(key))) {
            return LRESULT(1);
        }
    }
    // SAFETY: passes on what Windows gave.
    unsafe { CallNextHookEx(None, code, w, l) }
}
