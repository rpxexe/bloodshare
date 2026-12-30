use serde::{Deserialize, Serialize};

/// What the controlled computer lets the other side do. That computer checks every message
/// against its own copy; the viewer gets one only to grey out what it may not use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissions {
    /// Mouse and keyboard.
    pub input: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Message {
    /// Viewer: may I come in? `name` is only a claim, the key is what identifies a computer.
    Ask {
        name: String,
    },
    Accepted {
        permissions: Permissions,
    },
    Refused,
    /// Either side ends the session.
    End,
    /// One encoded picture of the screen.
    Video {
        width: u16,
        height: u16,
        key_frame: bool,
        data: Vec<u8>,
    },
    /// Position over the shared screen, from 0 at the left and top to 65535 at the right and bottom.
    PointerTo {
        x: u16,
        y: u16,
    },
    PointerButton {
        button: Button,
        down: bool,
    },
    /// In the system's wheel units, 120 to a notch.
    Wheel {
        dx: i16,
        dy: i16,
    },
    /// A physical key, so that each computer's own keyboard layout applies.
    Key {
        scan_code: u16,
        extended: bool,
        down: bool,
    },
}
