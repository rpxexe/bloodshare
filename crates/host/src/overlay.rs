//! Windows that lie over the whole desktop: what a guest draws, and the curtain that hides what a
//! guest does. The mouse goes through both.

use crate::displays;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, Result, w};

/// Shows through on the drawing window.
const CLEAR: COLORREF = COLORREF(0);
/// Blue, green, red.
const INK: COLORREF = COLORREF(0x002A_12E0);
const WIDTH: i32 = 5;
/// A guest who draws without end does not fill the memory.
const MAX_POINTS: usize = 100_000;

#[derive(Clone, Copy)]
enum Kind {
    Board,
    Curtain,
}

struct Shown {
    kind: Kind,
    /// Of the desktop, which can begin left of the main display.
    origin: POINT,
    /// `true` begins a new line.
    points: Vec<(bool, POINT)>,
    words: Vec<u16>,
    work: mpsc::Receiver<Work>,
    on_close: Box<dyn Fn()>,
}

enum Work {
    Point(bool, POINT),
    Clear,
}

thread_local!(static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) });

/// A window on a thread of its own. Dropping it closes the window.
struct Overlay {
    window: isize,
    /// Windows gives the numbers of closed windows to new ones.
    alive: Arc<AtomicBool>,
    work: mpsc::Sender<Work>,
}

impl Overlay {
    fn open(kind: Kind, words: &str, on_close: impl Fn() + Send + 'static) -> Result<Self> {
        let (work, heard) = mpsc::channel();
        let (send, opened) = mpsc::channel();
        let words = words.encode_utf16().collect();
        let alive = Arc::new(AtomicBool::new(true));
        let open = alive.clone();
        thread::spawn(move || {
            // SAFETY: the window belongs to this thread, which runs its messages until it closes.
            unsafe {
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let of = |i| GetSystemMetrics(i);
                let origin = POINT {
                    x: of(SM_XVIRTUALSCREEN),
                    y: of(SM_YVIRTUALSCREEN),
                };
                SHOWN.set(Some(Shown {
                    kind,
                    origin,
                    points: Vec::new(),
                    words,
                    work: heard,
                    on_close: Box::new(on_close),
                }));
                let size = (of(SM_CXVIRTUALSCREEN), of(SM_CYVIRTUALSCREEN));
                let window = match make(kind, origin, size) {
                    Ok(w) => w,
                    Err(e) => {
                        send.send(Err(e)).ok();
                        return;
                    }
                };
                let hook = match kind {
                    Kind::Board => None,
                    // Without the way out for the person here there is no curtain.
                    Kind::Curtain => match SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0) {
                        Ok(h) => Some(h),
                        Err(e) => {
                            let _ = DestroyWindow(window);
                            send.send(Err(e)).ok();
                            return;
                        }
                    },
                };
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                let _ = UpdateWindow(window);
                send.send(Ok(window.0 as isize)).ok();
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    DispatchMessageW(&message);
                }
                if let Some(h) = hook {
                    let _ = UnhookWindowsHookEx(h);
                }
            }
            open.store(false, Ordering::Relaxed);
            if let Some(s) = SHOWN.take() {
                (s.on_close)();
            }
        });
        let window = opened.recv().unwrap_or_else(|_| Err(Error::from(E_FAIL)))?;
        Ok(Self {
            window,
            alive,
            work,
        })
    }

    fn tell(&self, message: u32) {
        if !self.alive.load(Ordering::Relaxed) {
            return;
        }
        let window = HWND(self.window as *mut _);
        // SAFETY: a plain call. It fails only when the window is gone.
        let _ = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.tell(WM_CLOSE);
    }
}

unsafe fn make(kind: Kind, origin: POINT, size: (i32, i32)) -> Result<HWND> {
    // SAFETY: plain calls; the names live for ever. The class is there already the second time.
    unsafe {
        let program = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: program.into(),
            lpszClassName: w!("BloodshareOverlay"),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        };
        RegisterClassW(&class);
        let style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let window = CreateWindowExW(
            style,
            class.lpszClassName,
            w!("Bloodshare"),
            WS_POPUP,
            origin.x,
            origin.y,
            size.0,
            size.1,
            None,
            None,
            Some(program.into()),
            None,
        )?;
        let ready = match kind {
            Kind::Board => SetLayeredWindowAttributes(window, CLEAR, 0, LWA_COLORKEY),
            // The guest must see through it. Where Windows cannot do that there is no curtain.
            Kind::Curtain => SetLayeredWindowAttributes(window, CLEAR, 255, LWA_ALPHA)
                .and_then(|()| SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE)),
        };
        if let Err(e) = ready {
            let _ = DestroyWindow(window);
            return Err(e);
        }
        Ok(window)
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_APP => {
            let clear = SHOWN.with_borrow_mut(|s| s.as_mut().is_some_and(Shown::take_work));
            // SAFETY: plain calls on the window of this thread.
            let _ = unsafe { InvalidateRect(Some(window), None, clear) };
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: begun and ended in one message, as Windows wants it.
            unsafe {
                let dc = BeginPaint(window, &mut paint);
                SHOWN.with_borrow(|s| s.as_ref().map(|s| s.draw(dc)));
                let _ = EndPaint(window, &paint);
            }
        }
        // SAFETY: plain calls on the window of this thread.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        // SAFETY: passes on what Windows gave.
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    LRESULT(0)
}

/// Escape on the keyboard of this computer opens the curtain. Keys from a guest do not.
unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for this code Windows passes a `KBDLLHOOKSTRUCT` that lives for the call.
        let key = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if key.vkCode == u32::from(VK_ESCAPE.0) && !key.flags.contains(LLKHF_INJECTED) {
            // SAFETY: ends the message loop of this thread, and its window goes with the thread.
            unsafe { PostQuitMessage(0) };
        }
    }
    // SAFETY: passes on what Windows gave.
    unsafe { CallNextHookEx(None, code, w, l) }
}

impl Shown {
    /// `true` when all is to be drawn anew.
    fn take_work(&mut self) -> bool {
        let mut clear = false;
        for w in self.work.try_iter() {
            match w {
                Work::Point(begins, p) if self.points.len() < MAX_POINTS => {
                    let (x, y) = (p.x - self.origin.x, p.y - self.origin.y);
                    self.points.push((begins, POINT { x, y }));
                }
                Work::Point(..) => {}
                Work::Clear => {
                    self.points.clear();
                    clear = true;
                }
            }
        }
        clear
    }

    unsafe fn draw(&self, dc: HDC) {
        // SAFETY: `dc` is good for this message, and what is made here is deleted here.
        unsafe {
            if let Kind::Curtain = self.kind {
                SetTextColor(dc, COLORREF(0x00DF_E6EF));
                SetBkMode(dc, TRANSPARENT);
                for d in displays().unwrap_or_default() {
                    let (left, top) = (d.left - self.origin.x, d.top - self.origin.y);
                    let mut room = RECT {
                        left,
                        top,
                        right: left + d.width,
                        bottom: top + d.height,
                    };
                    let how = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
                    DrawTextW(dc, &mut self.words.clone(), &mut room, how);
                }
                return;
            }
            let pen = CreatePen(PS_SOLID, WIDTH, INK);
            let old = SelectObject(dc, pen.into());
            for (begins, p) in &self.points {
                if *begins {
                    let _ = MoveToEx(dc, p.x, p.y, None);
                }
                // A line to the same place makes a dot.
                let _ = LineTo(dc, p.x, p.y);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(pen.into());
        }
    }
}

/// What a guest draws on the screen of this computer. Dropping it wipes everything off.
pub struct Board(Overlay);

impl Board {
    pub fn open() -> Result<Self> {
        Overlay::open(Kind::Board, "", || {}).map(Self)
    }

    /// Draws on to a place on the display with this number, from 0 to 65535 over its width and
    /// height, or begins a new line there.
    pub fn point(&self, begins: bool, display: usize, x: u16, y: u16) {
        let all = displays().unwrap_or_default();
        let Some(d) = all.get(display).or(all.first()) else {
            return;
        };
        let on = |at: u16, start: i32, length: i32| {
            start + (i64::from(at) * i64::from(length - 1) / 65535) as i32
        };
        let p = POINT {
            x: on(x, d.left, d.width),
            y: on(y, d.top, d.height),
        };
        self.0.work.send(Work::Point(begins, p)).ok();
        self.0.tell(WM_APP);
    }

    pub fn clear(&self) {
        self.0.work.send(Work::Clear).ok();
        self.0.tell(WM_APP);
    }
}

/// Hides the screen from whoever is at this computer, but not from the guest. Dropping it shows
/// the screen again, and so does Escape on the keyboard of this computer: a person must always be
/// able to see what happens there.
pub struct Curtain(#[allow(dead_code, reason = "closes the window when it is dropped")] Overlay);

impl Curtain {
    /// Fails before Windows 10 version 2004. `opened` is called when it is gone, however that came.
    pub fn close(opened: impl Fn() + Send + 'static) -> Result<Self> {
        let words = "Somebody is working on this computer through Bloodshare. \
                     Press Escape to see the screen.";
        Overlay::open(Kind::Curtain, words, opened).map(Self)
    }
}
