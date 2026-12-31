use crate::PeerKey;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// What the controlled computer lets the other side do. That computer checks every message
/// against its own copy; the viewer gets one only to grey out what it may not use.
///
/// In a file each has its name. Between computers they are bits, so that a version that knows more
/// kinds can still talk to one that knows fewer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Permissions {
    /// Mouse and keyboard.
    pub input: bool,
    /// Text that is copied on one side can be pasted on the other.
    pub clipboard: bool,
    /// Hearing what this computer plays.
    pub sound: bool,
    /// Its folders and files: looking, taking, leaving, renaming and deleting.
    pub files: bool,
    /// Keeping pictures and recordings of the screen. Only the viewer's own program can hold to
    /// this one: nobody can keep another person from filming what they see.
    pub record: bool,
    /// Connections to other programs and computers that this computer can reach.
    pub tunnel: bool,
    /// Locking and restarting Windows.
    pub restart: bool,
    /// Hiding the screen from whoever is at this computer.
    pub privacy: bool,
}

impl Permissions {
    pub const LOOK: Self = Self {
        input: false,
        clipboard: false,
        sound: false,
        files: false,
        record: false,
        tunnel: false,
        restart: false,
        privacy: false,
    };
    pub const ALL: Self = Self {
        input: true,
        clipboard: true,
        sound: true,
        files: true,
        record: true,
        tunnel: true,
        restart: true,
        privacy: true,
    };
    /// What helping somebody takes. Without the way into the network and the curtain, which a
    /// person has to choose knowingly.
    pub const CONTROL: Self = Self {
        tunnel: false,
        privacy: false,
        ..Self::ALL
    };

    /// Bit 0 is `input`, and so on in the order of the fields. The rules in `core/` count alike.
    pub fn bits(self) -> u32 {
        [
            self.input,
            self.clipboard,
            self.sound,
            self.files,
            self.record,
            self.tunnel,
            self.restart,
            self.privacy,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, on)| u32::from(on) << i)
        .sum()
    }

    /// Bits that this version does not know are left out.
    pub fn from_bits(bits: u32) -> Self {
        let on = |i: u32| bits >> i & 1 != 0;
        Self {
            input: on(0),
            clipboard: on(1),
            sound: on(2),
            files: on(3),
            record: on(4),
            tunnel: on(5),
            restart: on(6),
            privacy: on(7),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Named {
    input: bool,
    clipboard: bool,
    sound: bool,
    files: bool,
    record: bool,
    tunnel: bool,
    restart: bool,
    privacy: bool,
}

impl Serialize for Permissions {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        if !to.is_human_readable() {
            return self.bits().serialize(to);
        }
        let Self {
            input,
            clipboard,
            sound,
            files,
            record,
            tunnel,
            restart,
            privacy,
        } = *self;
        let named = Named {
            input,
            clipboard,
            sound,
            files,
            record,
            tunnel,
            restart,
            privacy,
        };
        named.serialize(to)
    }
}

impl<'de> Deserialize<'de> for Permissions {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        if !from.is_human_readable() {
            return Ok(Self::from_bits(u32::deserialize(from)?));
        }
        let Named {
            input,
            clipboard,
            sound,
            files,
            record,
            tunnel,
            restart,
            privacy,
        } = Named::deserialize(from)?;
        Ok(Self {
            input,
            clipboard,
            sound,
            files,
            record,
            tunnel,
            restart,
            privacy,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quality {
    /// For slow connections: fewer pictures, packed hard.
    Fast,
    #[default]
    Balanced,
    Sharp,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// A password on its way. Its `Debug` keeps it out of logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

/// Other versions of Bloodshare know this list too. So nothing in it changes any more: what is new
/// comes at the end, and a computer that does not know it leaves it out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Message {
    /// Viewer: may I come in? `name` is only a claim, the key is what identifies a computer.
    Ask {
        name: String,
    },
    /// Host, while its person is asked: the unattended password opens too. With `code`, a code from
    /// the authenticator app must come along.
    PasswordOpens {
        code: bool,
    },
    /// Viewer: an answer to [`Self::PasswordOpens`].
    Unlock {
        password: Secret,
        code: String,
    },
    /// Not opened. Which part was wrong is not said. The next try counts after `wait_s` seconds.
    Wrong {
        wait_s: u32,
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
    /// Viewer: a picture arrived. The host sends only so many ahead of these.
    Seen,
    /// Host: what the guest may do from now on.
    Allowed {
        permissions: Permissions,
    },
    /// Host: how many displays there are. The first is the main one.
    Displays {
        count: u8,
    },
    ShowDisplay {
        index: u8,
    },
    SetQuality {
        quality: Quality,
    },
    Chat {
        text: String,
    },
    /// Text that was copied.
    Clipboard {
        text: String,
    },
    /// Host: a piece of sound, packed.
    Sound {
        data: Vec<u8>,
    },
    /// Viewer: whether it wants sound.
    WantSound {
        on: bool,
    },
    /// Viewer: what is in this folder? The empty path stands for the drives.
    ListFolder {
        path: String,
    },
    Folder {
        path: String,
        entries: Vec<Entry>,
        /// Why it cannot be read.
        problem: Option<String>,
    },
    /// Viewer: send me this file. The viewer gives every transfer its number.
    GetFile {
        id: u32,
        path: String,
    },
    /// Viewer: may I leave a file there? Answered by `FileReady` or `FileStop`.
    PutFile {
        id: u32,
        folder: String,
        name: String,
        size: u64,
    },
    FileReady {
        id: u32,
    },
    /// Host: the size of the file of `GetFile`. Its parts follow after `FileReady`.
    FileSize {
        id: u32,
        size: u64,
    },
    FilePart {
        id: u32,
        data: Vec<u8>,
    },
    /// The other side has written so many bytes. After the last one the transfer is done.
    FileGot {
        id: u32,
        bytes: u64,
    },
    /// Either side gives up on a transfer.
    FileStop {
        id: u32,
        why: String,
    },
    /// A physical key, so that each computer's own keyboard layout applies.
    Key {
        scan_code: u16,
        extended: bool,
        down: bool,
    },
    /// Viewer: everything in a folder, also in the folders inside it.
    Walk {
        id: u32,
        path: String,
    },
    /// Host: the answer to `Walk`. The paths begin inside the folder, and a folder comes before
    /// what is in it.
    Tree {
        id: u32,
        folders: Vec<String>,
        files: Vec<(String, u64)>,
        /// How many folders could not be read.
        skipped: u32,
        problem: Option<String>,
    },
    /// Viewer: answered by `Folder` of the folder around it, but only if `show`.
    MakeFolder {
        path: String,
        show: bool,
    },
    /// Viewer: gives a file or folder another name. Answered by `Folder` as well.
    Rename {
        path: String,
        name: String,
    },
    /// Viewer: to the recycle bin. Answered by `Folder` as well.
    Delete {
        path: String,
    },
    /// Host: something that the viewer asked for did not work.
    Notice {
        text: String,
    },
    /// Viewer: make the next picture one that can be shown without any before it.
    KeyFrame,
    /// Viewer: draws on the screen there, in the measures of `PointerTo`.
    Draw {
        begins: bool,
        x: u16,
        y: u16,
    },
    WipeDrawing,
    /// Viewer: hide the screen from whoever is there, or show it again.
    SetPrivacy {
        on: bool,
    },
    /// Host: whether it is hidden now.
    Privacy {
        on: bool,
    },
    /// Viewer: what computer is this? Answered by `Information`.
    AskInformation,
    Information {
        lines: Vec<(String, String)>,
    },
    Lock,
    Restart,
    /// Host: its network cards, so that it can be woken later.
    Adapters {
        macs: Vec<[u8; 6]>,
    },
    /// Viewer: look at me instead. With the number of the ID, for when there is no direct way.
    SwitchSides {
        id: Option<u32>,
    },
    /// Viewer: connect to a port that you can reach.
    TunnelOpen {
        id: u32,
        host: String,
        port: u16,
    },
    TunnelOpened {
        id: u32,
    },
    TunnelPart {
        id: u32,
        data: Vec<u8>,
    },
    /// So many bytes have reached the program.
    TunnelGot {
        id: u32,
        bytes: u64,
    },
    /// Nothing more comes from this side.
    TunnelClose {
        id: u32,
        why: String,
    },
    /// Viewer: press Ctrl+Alt+Del, which no program can send as keys.
    SecureAttention,
    /// Either side: the key that this computer shows when it takes the other part, the viewer's
    /// as a host and the host's as a viewer. An installed Bloodshare has two.
    OtherKey {
        key: PeerKey,
    },
    /// Either side: a picture was copied, so many bytes as PNG. It goes in parts that the other
    /// side asks for, so that it does not hold up the screen.
    ClipboardPicture {
        size: u32,
    },
    AskPicture {
        from: u32,
    },
    PicturePart {
        from: u32,
        data: Vec<u8>,
    },
    /// Host: files and folders were copied, all of them in `root`. The other paths begin in there,
    /// and a folder comes before what is in it. The viewer fetches them with `GetFile`.
    ClipboardFiles {
        root: String,
        folders: Vec<String>,
        files: Vec<(String, u64)>,
    },
    /// Viewer: these files and folders of yours can be pasted now. It has left them there with
    /// `PutFile`, in a folder whose path is `clipboard:\\` and a number.
    PasteFiles {
        paths: Vec<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_keep_their_bits_and_unknown_ones_do_no_harm() {
        assert_eq!(Permissions::ALL.bits(), 0xFF);
        assert_eq!(Permissions::from_bits(u32::MAX), Permissions::ALL);
        for i in 0..8 {
            assert_eq!(Permissions::from_bits(1 << i).bits(), 1 << i);
        }
        let accepted = |bits: u32| postcard::to_stdvec(&(4_u32, bits)).unwrap();
        let read: Message = postcard::from_bytes(&accepted(u32::MAX)).unwrap();
        let permissions = Permissions::ALL;
        assert_eq!(read, Message::Accepted { permissions });
    }
}
