use crate::{Display, displays};
use bloodshare_wire::{Button, Message};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// Marks the keys that a guest presses here, so that [`crate::KeyGrab`] knows them again.
pub(crate) const FROM_GUEST: usize = 0x426C_6F6F;

/// Moves the mouse and keyboard for a guest. Whether the guest may is for the caller to check.
///
/// Windows itself keeps this away from programs that run as administrator, unless Bloodshare
/// does too, or is installed.
pub struct Input {
    send: fn(&[INPUT]),
    /// What the guest holds down. Let go when the session ends, however it ends.
    buttons: Vec<Button>,
    keys: Vec<(u16, bool)>,
    /// The display that the guest sees.
    display: usize,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            send,
            buttons: Vec::new(),
            keys: Vec::new(),
            display: 0,
        }
    }
}

impl Input {
    /// Does what `message` asks. `false` when it is not about input.
    pub fn apply(&mut self, message: &Message) -> bool {
        match *message {
            Message::PointerTo { x, y } => {
                // Asked for each time, as displays come and go. It takes some microseconds.
                let Some((x, y)) = on_desktop(self.display, x, y) else {
                    return true;
                };
                let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
                (self.send)(&[mouse(x, y, 0, flags)]);
            }
            Message::ShowDisplay { index } => self.display = index.into(),
            Message::PointerButton { button, down } => {
                self.buttons.retain(|b| *b != button);
                if down {
                    self.buttons.push(button);
                }
                (self.send)(&[press(button, down)]);
            }
            Message::Wheel { dx, dy } => {
                let turns = [(dy, MOUSEEVENTF_WHEEL), (dx, MOUSEEVENTF_HWHEEL)];
                for (by, flag) in turns.into_iter().filter(|(by, _)| *by != 0) {
                    (self.send)(&[mouse(0, 0, i32::from(by) as u32, flag)]);
                }
            }
            Message::Key {
                scan_code,
                extended,
                down,
            } => {
                self.keys.retain(|k| *k != (scan_code, extended));
                if down {
                    self.keys.push((scan_code, extended));
                }
                (self.send)(&[key(scan_code, extended, down)]);
            }
            _ => return false,
        }
        true
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        let buttons = self.buttons.iter().map(|b| press(*b, false));
        let all: Vec<_> = buttons
            .chain(self.keys.iter().map(|k| key(k.0, k.1, false)))
            .collect();
        if !all.is_empty() {
            (self.send)(&all);
        }
    }
}

fn on_desktop(display: usize, x: u16, y: u16) -> Option<(i32, i32)> {
    let all = displays().ok()?;
    let d: &Display = all.get(display).or(all.first())?;
    // SAFETY: plain calls.
    let of = |i| unsafe { GetSystemMetrics(i) };
    Some((
        absolute(
            x,
            d.left,
            d.width,
            of(SM_XVIRTUALSCREEN),
            of(SM_CXVIRTUALSCREEN),
        ),
        absolute(
            y,
            d.top,
            d.height,
            of(SM_YVIRTUALSCREEN),
            of(SM_CYVIRTUALSCREEN),
        ),
    ))
}

/// From 0 to 65535 over one display to 0 to 65535 over the whole desktop, at the middle of the
/// pixel, so that Windows does not round to the one before.
fn absolute(at: u16, start: i32, length: i32, all_start: i32, all: i32) -> i32 {
    let pixel = i64::from(at) * i64::from(length - 1) / 65535 + i64::from(start - all_start);
    ((pixel * 65536 + 32768) / i64::from(all.max(1))) as i32
}

fn send(inputs: &[INPUT]) {
    crate::desktop::follow();
    // SAFETY: the size is that of the elements. It fails only where Windows bars it, as on the
    // lock screen without the service, and then there is nothing to do about it.
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
}

fn mouse(dx: i32, dy: i32, data: u32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    let mi = MOUSEINPUT {
        dx,
        dy,
        mouseData: data,
        dwFlags: flags,
        ..Default::default()
    };
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    }
}

fn press(button: Button, down: bool) -> INPUT {
    let flags = match (button, down) {
        (Button::Left, true) => MOUSEEVENTF_LEFTDOWN,
        (Button::Left, false) => MOUSEEVENTF_LEFTUP,
        (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
        (Button::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
        (Button::Middle, false) => MOUSEEVENTF_MIDDLEUP,
    };
    mouse(0, 0, 0, flags)
}

fn key(scan_code: u16, extended: bool, down: bool) -> INPUT {
    let mut flags = KEYEVENTF_SCANCODE;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    let ki = KEYBDINPUT {
        wScan: scan_code,
        dwFlags: flags,
        dwExtraInfo: FROM_GUEST,
        ..Default::default()
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local!(static SENT: RefCell<Vec<(u16, u32)>> = const { RefCell::new(Vec::new()) });

    /// Notes what would be sent. The tests never touch the real mouse or keyboard.
    fn note(inputs: &[INPUT]) {
        for i in inputs {
            // SAFETY: `type` says which member of the union is set.
            let it = unsafe {
                match i.r#type {
                    INPUT_MOUSE => (0, i.Anonymous.mi.dwFlags.0),
                    _ => (i.Anonymous.ki.wScan, i.Anonymous.ki.dwFlags.0),
                }
            };
            SENT.with_borrow_mut(|s| s.push(it));
        }
    }

    const A: Message = Message::Key {
        scan_code: 0x1E,
        extended: false,
        down: true,
    };
    const LEFT: Message = Message::PointerButton {
        button: Button::Left,
        down: true,
    };

    #[test]
    fn the_pointer_lands_on_the_pixel_of_the_right_display() {
        // Windows turns the number back into a pixel like this.
        let pixel = |n: i32, all_start, all| (i64::from(n) * all / 65536) as i32 + all_start;
        // 1920 wide at the origin, with one of 1280 to its left.
        for (at, start, length, want) in [
            (0, 0, 1920, 0),
            (65535, 0, 1920, 1919),
            (0, -1280, 1280, -1280),
            (65535, -1280, 1280, -1),
        ] {
            let n = absolute(at, start, length, -1280, 3200);
            assert_eq!(pixel(n, -1280, 3200), want);
        }
    }

    #[test]
    fn what_is_still_held_is_let_go_at_the_end() {
        let mut input = Input::default();
        input.send = note;
        assert!(input.apply(&A) && input.apply(&LEFT) && !input.apply(&Message::End));
        SENT.take();
        drop(input);
        let up = (KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP).0;
        assert_eq!(SENT.take(), [(0, MOUSEEVENTF_LEFTUP.0), (0x1E, up)]);
    }
}
