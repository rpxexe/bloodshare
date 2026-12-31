//! What can be done in an open session, on either side: permissions, chat, files, displays,
//! quality and sound.

use crate::theme::{
    self, BODY, META, NAME, button, card, heading, ink, look, sign_button, small, soft,
};
use crate::view::{bar, line};
use crate::{Looking, PORT, State};
use bloodlust_art::widgets::{
    self, Field, Kind, checkbox, chosen_line, crested, scrolling, section,
};
use bloodlust_art::{Blade, BladeState, Breadth, Sign, blade, pour, sign};
use bloodshare_session::{Target, Transfer, TransferState, Tunnel, Who};
use bloodshare_wire::{DeviceId, Entry, Message, PeerKey, Permissions, Quality};
use rune::{
    El, FileDialogOptions, GrowthSpec, IntoPressHandler, Live, ScrollSpec, TextEdit, Tx, col, row,
    text,
};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

type Get = fn(Permissions) -> bool;
type Turn = fn(&mut Permissions);

/// What can be allowed one by one: a key, the words, and how to read and turn it.
pub(crate) const KINDS: [(&str, &str, Get, Turn); 8] = [
    (
        "input",
        "Mouse and keyboard",
        |p| p.input,
        |p| p.input = !p.input,
    ),
    (
        "clipboard",
        "Clipboard",
        |p| p.clipboard,
        |p| p.clipboard = !p.clipboard,
    ),
    ("sound", "Sound", |p| p.sound, |p| p.sound = !p.sound),
    ("files", "Files", |p| p.files, |p| p.files = !p.files),
    (
        "record",
        "Recording",
        |p| p.record,
        |p| p.record = !p.record,
    ),
    (
        "restart",
        "Lock and restart",
        |p| p.restart,
        |p| p.restart = !p.restart,
    ),
    (
        "tunnel",
        "Network tunnels",
        |p| p.tunnel,
        |p| p.tunnel = !p.tunnel,
    ),
    (
        "privacy",
        "Hide this screen",
        |p| p.privacy,
        |p| p.privacy = !p.privacy,
    ),
];

/// A box to tick for each kind of permission.
pub(crate) fn toggles(
    place: &str,
    now: Permissions,
    change: impl Fn(&mut State, Permissions) + Clone + 'static,
) -> El {
    let look = look();
    row()
        .w_full()
        .flex_wrap()
        .gaps(0.0, 22.0)
        .children(KINDS.map(|(key, words, get, turn)| {
            let change = change.clone();
            checkbox(&look, &format!("{place}-{key}"), words, get(now)).on_press(
                move |s: &mut State| {
                    let mut p = now;
                    turn(&mut p);
                    change(s, p);
                },
            )
        }))
}

/// Who is looking at this computer.
pub(crate) struct Guest {
    pub(crate) key: PeerKey,
    pub(crate) name: String,
    pub(crate) permissions: Permissions,
    pub(crate) address: Option<SocketAddr>,
    /// The guest wants to be looked at instead. With the number of its ID, and its key if that is
    /// another one then.
    pub(crate) offers: Option<(Option<u32>, Option<PeerKey>)>,
    pub(crate) chat: Chat,
}

#[derive(Default)]
pub(crate) struct Chat {
    pub(crate) open: bool,
    /// `true` for what was written here.
    said: Vec<(bool, String)>,
    draft: TextEdit,
}

impl Chat {
    pub(crate) fn add(&mut self, own: bool, text: String) {
        self.said.push((own, text));
    }

    #[cfg(test)]
    pub(crate) fn last(&self) -> Option<&str> {
        self.said.last().map(|s| s.1.as_str())
    }

    /// What was typed, unless it is nothing.
    fn take(&mut self) -> Option<String> {
        let text = std::mem::take(&mut self.draft).text.trim().to_owned();
        if text.is_empty() {
            return None;
        }
        self.add(true, text.clone());
        Some(text)
    }

    fn lines(&self) -> El {
        let mut all = col()
            .key("said")
            .w_full()
            .gap(8.0)
            .scroll(ScrollSpec::stick_bottom());
        for (i, (own, words)) in self.said.iter().enumerate() {
            let who = if *own { "You" } else { "They" };
            let words = text(format!("{who}: {words}"))
                .key(i.to_string())
                .font(BODY)
                .color(if *own { soft() } else { ink() });
            all = all.child(words.w_full().wrap());
        }
        all
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Side {
    #[default]
    None,
    Chat,
    Files,
    Tools,
}

/// The folder of the other computer that is shown.
#[derive(Default)]
pub(crate) struct Folder {
    pub(crate) path: String,
    entries: Vec<Entry>,
    problem: Option<String>,
    /// The path that was asked for and has not come yet.
    waiting: Option<String>,
    /// With how much of each is there, from 0 to 1.
    transfers: Vec<(String, Transfer, Live<f32>)>,
    /// The entry whose buttons are shown.
    chosen: Option<String>,
    /// The next click on "Delete" does it.
    sure: bool,
    /// A new name, or that of a new folder.
    name: TextEdit,
}

/// What the panel with the other tools holds.
#[derive(Default)]
pub(crate) struct Tools {
    pub(crate) recording: bool,
    pub(crate) hidden: bool,
    pub(crate) drawing: bool,
    /// The next click on "Restart" does it.
    sure: bool,
    /// When the other computer was told to restart.
    pub(crate) restarted: Option<Instant>,
    pub(crate) information: Vec<(String, String)>,
    to: TextEdit,
    tunnels: Vec<(String, Tunnel)>,
}

impl Folder {
    pub(crate) fn show(&mut self, path: String, entries: Vec<Entry>, problem: Option<String>) {
        // The answer to an earlier click comes too late.
        if self.waiting.as_ref() != Some(&path) {
            return;
        }
        self.waiting = None;
        (self.path, self.entries, self.problem) = (path, entries, problem);
        self.choose(None);
    }

    /// `true` when a file arrived there, so that the folder shows something old.
    pub(crate) fn hear(&mut self, news: Transfer) -> bool {
        let Some((_, t, share)) = self.transfers.iter_mut().find(|t| t.1.id == news.id) else {
            return false;
        };
        let now = match &news.state {
            TransferState::Done(_) => 1.0,
            _ if news.size == 0 => 0.0,
            _ => (news.bytes as f64 / news.size as f64).min(1.0) as f32,
        };
        // As long as the blade is on the screen, more or less.
        pour(share, now, (now - share.get()) * 300.0);
        *t = news;
        t.state == TransferState::Done(None)
    }

    fn choose(&mut self, name: Option<String>) {
        self.name = TextEdit::new(name.clone().unwrap_or_default());
        (self.chosen, self.sure) = (name, false);
    }

    fn begin(&mut self, id: u32, name: String) {
        let state = TransferState::Going;
        let (bytes, size) = (0, 0);
        let transfer = Transfer {
            id,
            bytes,
            size,
            state,
        };
        self.transfers.push((name, transfer, Live::new(0.0)));
    }

    pub(crate) fn is_moving(&self) -> bool {
        let going = |t: &Transfer| t.state == TransferState::Going;
        self.transfers.iter().any(|t| going(&t.1))
    }
}

/// Where a folder leads, on the other computer.
fn join(path: &str, name: &str) -> String {
    match path {
        "" => name.to_owned(),
        p if p.ends_with('\\') => format!("{p}{name}"),
        p => format!("{p}\\{name}"),
    }
}

/// The folder around one. The empty path stands for the drives.
fn above(path: &str) -> String {
    let path = path.trim_end_matches('\\');
    match path.rsplit_once('\\') {
        Some((drive, _)) if drive.ends_with(':') => format!("{drive}\\"),
        Some((folder, _)) => folder.to_owned(),
        None => String::new(),
    }
}

/// A path that can go on in the next line after each folder.
fn breakable(path: &str) -> String {
    path.replace('\\', "\\\u{200b}")
}

fn amount(bytes: u64) -> String {
    let mut n = bytes as f64;
    for unit in ["bytes", "KB", "MB", "GB"] {
        if n < 1000.0 {
            return if unit == "bytes" {
                format!("{bytes} bytes")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1024.0;
    }
    format!("{n:.1} TB")
}

/// How it goes with files that were copied. Pasting them too early would paste something older.
pub(crate) fn copied(t: &Transfer) -> String {
    match &t.state {
        TransferState::Going => format!(
            "The copied files are on their way: {} of {}. Paste them when they are there.",
            amount(t.bytes),
            amount(t.size)
        ),
        TransferState::Done(None) => "The copied files can be pasted there now.".into(),
        TransferState::Done(Some(_)) => "The copied files can be pasted here now.".into(),
        TransferState::Failed(why) => format!("The copied files cannot be pasted: {why}"),
    }
}

impl Looking {
    pub(crate) fn look_into(&mut self, path: String) {
        self.folder.waiting = Some(path.clone());
        self.out.send(Message::ListFolder { path }).ok();
    }

    /// Asks for a change in the folder shown. The answer is that folder as it is then.
    fn change(&mut self, message: Message) {
        self.folder.waiting = Some(self.folder.path.clone());
        self.out.send(message).ok();
    }

    /// Gives the chosen entry the name that was typed, or makes a folder with it.
    fn name_it(&mut self) {
        let name = self.folder.name.text.trim().to_owned();
        if name.is_empty() || self.folder.path.is_empty() {
            return;
        }
        let path = |n: &str| join(&self.folder.path, n);
        let message = match &self.folder.chosen {
            Some(old) => Message::Rename {
                path: path(old),
                name,
            },
            None => Message::MakeFolder {
                path: path(&name),
                show: true,
            },
        };
        self.change(message);
    }

    /// A file of this name and the time now, in a folder of this person.
    fn new_file(&mut self, folder: &str, ending: &str) -> Option<PathBuf> {
        let made = std::env::var_os("USERPROFILE").and_then(|home| {
            let folder = PathBuf::from(home).join(folder).join("Bloodshare");
            std::fs::create_dir_all(&folder).ok()?;
            let since = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
            Some(folder.join(format!("Bloodshare {}.{ending}", since.as_millis())))
        });
        if made.is_none() {
            self.news = format!("There is no folder {folder} to save to.");
        }
        made
    }

    pub(crate) fn record(&mut self) {
        let path = if self.tools.recording {
            None
        } else {
            let Some(p) = self.new_file("Videos", "mp4") else {
                return;
            };
            Some(p)
        };
        self.tools.recording = path.is_some();
        if let Some(v) = &self.viewer {
            v.record(path);
        }
    }

    fn save_picture(&mut self) {
        if let (Some(path), Some(v)) = (self.new_file("Pictures", "png"), &self.viewer) {
            v.save_picture(path);
        }
    }

    fn open_tunnel(&mut self) {
        let typed = self.tools.to.text.trim().to_owned();
        let Some((host, port)) = place(&typed) else {
            self.news = "Type where it shall lead, such as localhost:3389.".into();
            return;
        };
        let Some(v) = &self.viewer else { return };
        // The same port here is easiest to remember, but it can be taken.
        let tunnel = v
            .tunnel(port, host.clone(), port)
            .or_else(|_| v.tunnel(0, host, port));
        match tunnel {
            Ok(t) => {
                self.tools.tunnels.push((typed, t));
                self.tools.to = TextEdit::default();
            }
            Err(e) => self.news = format!("No tunnel can be opened: {e}"),
        }
    }

    /// Fetches a file or folder into the folder for downloads.
    ///
    /// shortcut: the usual place of that folder. Upgrade by asking Windows, for people who moved
    /// it.
    fn take(&mut self, name: String, folder: bool) {
        let Some(home) = std::env::var_os("USERPROFILE") else {
            self.news = "This computer has no folder for downloads.".into();
            return;
        };
        if let Some(v) = &self.viewer {
            let into = PathBuf::from(home).join("Downloads");
            let id = v.take(join(&self.folder.path, &name), folder, into);
            self.folder.begin(id, name);
        }
    }

    fn leave(&mut self, files: &[PathBuf]) {
        // The list of drives is no place for a file.
        if self.folder.path.is_empty() {
            self.news = "Open the folder first that the files shall go to.".into();
            return;
        }
        for f in files {
            if let Some(v) = &self.viewer {
                let id = v.leave(f.clone(), self.folder.path.clone());
                let name = f.file_name().unwrap_or_default().to_string_lossy();
                self.folder.begin(id, name.into_owned());
            }
        }
    }
}

/// For buttons that belong to the session, which may have ended just now.
fn on(act: impl Fn(&mut Looking) + 'static) -> impl Fn(&mut State) + 'static {
    move |s| {
        if let Some(l) = &mut s.looking {
            l.news.clear();
            act(l);
        }
    }
}

/// Where a tunnel leads: a name or address, and a port.
fn place(typed: &str) -> Option<(String, u16)> {
    let (host, port) = typed.rsplit_once(':')?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port = port.parse().ok().filter(|p| *p != 0)?;
    (!host.is_empty()).then(|| (host.to_owned(), port))
}

impl State {
    /// Asks the other computer to look at this one, and lets it in when it does.
    fn switch_sides(&mut self) {
        let Some(h) = &self.desk else {
            self.say_news("This computer cannot be called, so the sides cannot be switched.");
            return;
        };
        let key = self.looking.as_ref().and_then(|l| l.other_key.or(l.key));
        let Some(key) = key else { return };
        h.expect(key, Permissions::CONTROL);
        if let Some(s) = &self.service {
            self.tell(Message::OtherKey { key: s.key });
        }
        let id = self.server.as_ref().and_then(|s| s.id.as_ref().ok());
        self.tell(Message::SwitchSides {
            id: id.map(|i| i.number()),
        });
        self.say_news("The person there was asked to look at this computer.");
    }

    fn say_news(&mut self, news: &str) {
        if let Some(l) = &mut self.looking {
            l.news = news.into();
        }
    }

    /// Looks at the guest instead.
    fn look_back(&mut self) {
        let Some(g) = &self.guest else { return };
        let (id, key) = g.offers.unwrap_or_default();
        let (id, key) = (id.and_then(DeviceId::new), key.unwrap_or(g.key));
        let target = match (g.address, id, &self.server) {
            (Some(a), ..) => Target::Address(SocketAddr::new(a.ip(), PORT)),
            (None, Some(id), Some(s)) => Target::Server(s.address.clone(), Who::Id(id)),
            _ => {
                self.notice = "There is no way to reach that computer from here.".into();
                return;
            }
        };
        if let Some(h) = &self.desk {
            h.end_session();
        }
        self.connect_to(target, Some(key));
    }

    /// The chat with the computer that is looked at for `Side::Chat`, otherwise with the guest.
    pub(crate) fn open_chat(&mut self, side: Side) {
        if side == Side::Chat {
            if let Some(l) = &mut self.looking {
                l.side = side;
            }
        } else if let Some(g) = &mut self.guest {
            g.chat.open = true;
            self.go(crate::Place::Gate);
        }
    }

    fn chat_to_guest(&mut self) {
        let text = self.guest.as_mut().and_then(|g| g.chat.take());
        if let (Some(text), Some(h)) = (text, &self.desk) {
            h.chat(text);
        }
    }

    fn chat_to_host(&mut self) {
        if let Some(text) = self.looking.as_mut().and_then(|l| l.chat.take()) {
            self.tell(Message::Chat { text });
        }
    }
}

/// Shown on top of everything while somebody looks at this computer.
pub(crate) fn guest_bar(s: &State, g: &Guest) -> El {
    let Guest {
        key,
        name,
        permissions,
        ..
    } = g;
    let who = text(format!("{name} is connected to this computer. Key {key}"));
    let first = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(who.font(NAME).color(ink()).w(0.0).grow(1.0).wrap())
        .children((s.may_set() && !s.access.is_listed(*key)).then(|| {
            small(
                "list-guest",
                Sign::Plus,
                "Add to list",
                false,
                |s: &mut State| {
                    if let Some((key, name)) = s.guest.as_ref().map(|g| (g.key, g.name.clone())) {
                        s.change_access(|a| a.put(key, name, false));
                    }
                },
            )
        }))
        .child(button(
            "end-guest",
            "End session",
            Kind::Danger,
            |s: &mut State| {
                if let Some(h) = &s.desk {
                    h.end_session();
                }
            },
        ));
    let second = row()
        .w_full()
        .gap(12.0)
        .child(
            toggles("guest", *permissions, |s, p| {
                if let (Some(h), Some(g)) = (&s.desk, &mut s.guest)
                    && h.allow(p)
                {
                    g.permissions = p;
                }
            })
            .w(0.0)
            .grow(1.0),
        )
        .child(small(
            "guest-chat",
            Sign::Scroll,
            "Chat",
            g.chat.open,
            |s: &mut State| {
                if let Some(g) = &mut s.guest {
                    g.chat.open = !g.chat.open;
                }
            },
        ));
    let offer = g.offers.is_some().then(|| {
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                line(format!("{name} wants to show you their screen instead."))
                    .w(0.0)
                    .grow(1.0),
            )
            .child(button("no-switch", "No", Kind::Plain, |s: &mut State| {
                if let Some(g) = &mut s.guest {
                    g.offers = None;
                }
            }))
            .child(button(
                "switch-now",
                "Look at theirs",
                Kind::Second,
                State::look_back,
            ))
    });
    let theme = look().theme;
    col()
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(8.0)
        .shrink_by(0.0)
        .fill(theme.vault)
        .border(1.0, theme.blood)
        .child(first)
        .children(offer)
        .child(second)
}

/// A field whose words are for this computer. Else the keys would go to the other one.
fn own_field<'a>(
    look: &'a bloodlust_art::Look,
    key: &str,
    edit: &TextEdit,
    label: &str,
    get: impl for<'b> Fn(&'b mut Looking) -> &'b mut TextEdit + 'static,
    done: impl Fn(&mut State) + 'static,
) -> (Field<'a>, impl FnOnce(El) -> El) {
    let hang = move |input: El| {
        input
            .on_edit_opt(move |s: &mut State| s.looking.as_mut().map(&get))
            .on_focus_change(|s: &mut State, here, _| own_keys(s, here))
            .on_submit(move |s: &mut State, _| done(s))
    };
    (Field::new(look, key, edit, label), hang)
}

pub(crate) fn guest_chat(g: &Guest) -> El {
    card()
        .key("guest-chat-card")
        .w_full()
        .child(heading(format!("Chat with {}", g.name)))
        .child(g.chat.lines().max_h(200.0))
        .child(
            Field::new(
                &look(),
                "guest-draft",
                &g.chat.draft,
                "Message to the guest",
            )
            .placeholder("Write something")
            .el(|input| {
                input
                    .on_edit_opt(|s: &mut State| s.guest.as_mut().map(|g| &mut g.chat.draft))
                    .on_submit(|s: &mut State, _| s.chat_to_guest())
            })
            .w_full(),
        )
}

/// Something to press in the bar over the picture: only its sign where there is little room.
fn tool<M>(
    key: &str,
    own: Sign,
    words: impl Into<String>,
    on: bool,
    act: impl IntoPressHandler<M>,
) -> El {
    let look = look();
    if look.breadth() == Breadth::Wide {
        return small(key, own, words, on, act);
    }
    widgets::Button::sign(&look, key, own, words)
        .on(on)
        .on_press(act)
}

/// Above the picture of the other computer.
pub(crate) fn session_bar(l: &Looking, what: String) -> El {
    let may = l.open.unwrap_or(Permissions::LOOK);
    let side = |key, own, words, side: Side| {
        tool(
            key,
            own,
            words,
            l.side == side,
            on(move |l| {
                l.side = if l.side == side { Side::None } else { side };
                l.keys_go.store(true, Ordering::Relaxed);
                if l.side == Side::Files && l.folder.waiting.is_none() {
                    l.look_into(l.folder.path.clone());
                }
            }),
        )
    };
    let quality = match l.quality {
        Quality::Fast => "Fast",
        Quality::Balanced => "Balanced",
        Quality::Sharp => "Sharp",
    };
    bar()
        .child(
            text(what)
                .font(NAME)
                .color(ink())
                .w(0.0)
                .grow(1.0)
                .max_lines(1),
        )
        .children((l.displays > 1).then(|| {
            let words = format!("Display {} of {}", l.display + 1, l.displays);
            let next = |l: &mut Looking| {
                l.display = (l.display + 1) % l.displays.max(1);
                let index = l.display;
                l.out.send(Message::ShowDisplay { index }).ok();
            };
            tool("display", Sign::Windows, words, false, on(next))
        }))
        .child(tool(
            "quality",
            Sign::Eye,
            format!("Picture: {quality}"),
            false,
            on(|l| {
                l.quality = match l.quality {
                    Quality::Fast => Quality::Balanced,
                    Quality::Balanced => Quality::Sharp,
                    Quality::Sharp => Quality::Fast,
                };
                let quality = l.quality;
                l.out.send(Message::SetQuality { quality }).ok();
            }),
        ))
        .children(may.sound.then(|| {
            let words = if l.sound { "Sound on" } else { "Sound off" };
            tool(
                "sound",
                Sign::Music,
                words,
                l.sound,
                on(|l| {
                    l.sound = !l.sound;
                    l.out.send(Message::WantSound { on: l.sound }).ok();
                }),
            )
        }))
        .children(
            may.files
                .then(|| side("files", Sign::Folder, "Files", Side::Files)),
        )
        .child(side("tools", Sign::Sanctum, "Tools", Side::Tools))
        .child(side("chat", Sign::Scroll, "Chat", Side::Chat))
        .child(button(
            "leave",
            "End session",
            Kind::Danger,
            |s: &mut State| s.looking = None,
        ))
}

/// Beside the picture.
pub(crate) fn panel_of(l: &Looking) -> El {
    let look = look();
    let all = col()
        .key("side")
        .w(340.0)
        .h_full()
        .shrink_by(0.0)
        .px(26.0)
        .py(28.0)
        .gap(12.0)
        .fill(look.theme.vault);
    let all = crested(&look, all);
    if l.side == Side::Files {
        return files(l, all);
    }
    if l.side == Side::Tools {
        return tools(l, all);
    }
    let (field, hang) = own_field(
        &look,
        "draft",
        &l.chat.draft,
        "Message to the other computer",
        |l| &mut l.chat.draft,
        State::chat_to_host,
    );
    all.child(heading("Chat"))
        .child(l.chat.lines().h(0.0).grow(1.0))
        .child(field.placeholder("Write something").el(hang).w_full())
}

/// Keys that are typed into a field here must not go to the other computer.
fn own_keys(s: &mut State, here: bool) {
    if let Some(l) = &s.looking {
        l.keys_go.store(!here, Ordering::Relaxed);
    }
}

fn tools(l: &Looking, all: El) -> El {
    let look = &look();
    let may = l.open.unwrap_or(Permissions::LOOK);
    let t = &l.tools;
    let group = || row().w_full().flex_wrap().gap(8.0);
    let part = |words| section(look, words, None);
    let send = |key: &str, own: Sign, words: &str, message: Message| {
        let act = move |l: &mut Looking| {
            l.out.send(message.clone()).ok();
        };
        small(key, own, words, false, on(act))
    };
    let mut page = scrolling(col().key("tools-page").w_full().h(0.0).grow(1.0).gap(12.0));
    if may.record {
        let words = if t.recording {
            "Stop recording"
        } else {
            "Record"
        };
        page = page.child(part("Picture")).child(
            group()
                .child(small(
                    "picture",
                    Sign::Picture,
                    "Save picture",
                    false,
                    on(Looking::save_picture),
                ))
                .child(small(
                    "record",
                    Sign::Film,
                    words,
                    t.recording,
                    on(Looking::record),
                )),
        );
    }
    if may.input {
        let draw = small(
            "draw",
            Sign::Paint,
            "Draw",
            t.drawing,
            on(|l| l.tools.drawing = !l.tools.drawing),
        );
        page = page
            .child(part("Whiteboard"))
            .child(group().child(draw).child(send(
                "wipe",
                Sign::Trash,
                "Wipe drawing",
                Message::WipeDrawing,
            )));
    }
    page = page.child(part("The other computer"));
    if may.input {
        page = page.child(
            group()
                .child(send(
                    "information",
                    Sign::Info,
                    "System information",
                    Message::AskInformation,
                ))
                .child(send(
                    "attention",
                    Sign::Keys,
                    "Press Ctrl+Alt+Del",
                    Message::SecureAttention,
                )),
        );
    }
    for (name, value) in &t.information {
        page = page.child(line(format!("{name}: {}", breakable(value))));
    }
    if may.privacy {
        let on_now = t.hidden;
        let words = if on_now {
            "Show their screen again"
        } else {
            "Hide their screen"
        };
        page = page.child(group().child(small(
            "privacy",
            Sign::Eye,
            words,
            on_now,
            on(move |l| {
                l.out.send(Message::SetPrivacy { on: !on_now }).ok();
            }),
        )));
    }
    if may.restart {
        let restart = if t.sure {
            button(
                "restart",
                "Really restart",
                Kind::Danger,
                on(|l| {
                    l.tools.sure = false;
                    l.tools.restarted = Some(Instant::now());
                    l.out.send(Message::Restart).ok();
                }),
            )
        } else {
            small(
                "restart",
                Sign::Retry,
                "Restart",
                false,
                on(|l| l.tools.sure = true),
            )
        };
        page = page
            .child(
                group()
                    .child(send("lock", Sign::Shield, "Lock", Message::Lock))
                    .child(restart),
            )
            .child(line(
                "After a restart it is called again until it is back: at once where Bloodshare is \
                 installed, and else when somebody has signed in there."
                    .into(),
            ));
    }
    page = page.child(group().child(small(
        "switch",
        Sign::Sort,
        "Switch sides",
        false,
        State::switch_sides,
    )));
    if may.tunnel {
        let (field, hang) = own_field(
            look,
            "tunnel-to",
            &t.to,
            "Where the tunnel leads",
            |l| &mut l.tools.to,
            |s| on(Looking::open_tunnel)(s),
        );
        page = page
            .child(part("Tunnels"))
            .child(line(
                "Tunnel to a port that the other computer can reach:".into(),
            ))
            .child(field.placeholder("localhost:3389").el(hang).w_full())
            .child(group().child(small(
                "open-tunnel",
                Sign::Wire,
                "Open tunnel",
                false,
                on(Looking::open_tunnel),
            )));
        for (i, (to, tunnel)) in t.tunnels.iter().enumerate() {
            page = page.child(
                row()
                    .key(format!("tunnel-{}", tunnel.port))
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        line(format!("localhost:{} leads to {to}", tunnel.port))
                            .w(0.0)
                            .grow(1.0),
                    )
                    .child(sign_button(
                        "close-tunnel",
                        Sign::Close,
                        "Close this tunnel",
                        on(move |l| {
                            if i < l.tools.tunnels.len() {
                                l.tools.tunnels.remove(i);
                            }
                        }),
                    )),
            );
        }
    }
    all.child(heading("Tools")).child(page)
}

/// What can be done with the chosen entry, or in the folder.
fn manage(f: &Folder) -> El {
    let (hint, words, own) = match &f.chosen {
        Some(_) => ("New name", "Rename", Sign::Edit),
        None => ("Name of a new folder", "Make folder", Sign::Plus),
    };
    let mut buttons = row().w_full().flex_wrap().gap(8.0);
    if let Some(name) = &f.chosen {
        let folder = f.entries.iter().any(|e| e.name == *name && e.folder);
        let (get, gone) = (name.clone(), name.clone());
        buttons = buttons
            .child(small(
                "get",
                Sign::Download,
                "Get",
                false,
                on(move |l| l.take(get.clone(), folder)),
            ))
            .child(if f.sure {
                button(
                    "delete",
                    "Really delete",
                    Kind::Danger,
                    on(move |l| {
                        let path = join(&l.folder.path, &gone);
                        l.change(Message::Delete { path });
                    }),
                )
            } else {
                small(
                    "delete",
                    Sign::Trash,
                    "Delete",
                    false,
                    on(|l| l.folder.sure = true),
                )
            });
    }
    buttons = buttons.child(small("name-it", own, words, false, on(Looking::name_it)));
    let look = look();
    let (field, hang) = own_field(
        &look,
        "entry-name",
        &f.name,
        hint,
        |l| &mut l.folder.name,
        |s| on(Looking::name_it)(s),
    );
    col()
        .key("manage")
        .w_full()
        .gap(8.0)
        .child(field.placeholder(hint).el(hang).w_full())
        .child(buttons)
}

fn files(l: &Looking, all: El) -> El {
    let f = &l.folder;
    let place = if f.path.is_empty() {
        "Drives of the other computer"
    } else {
        &f.path
    };
    // Only the rows in sight are laid out: a folder can hold thousands.
    let entries = col()
        .key(format!("in {}", f.path))
        .w_full()
        .h(0.0)
        .grow(1.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .key("entries")
                .w_full()
                .growth(GrowthSpec::default())
                .virtualize(36.0)
                .children(f.entries.iter().map(|e| {
                    // A drive cannot be renamed, deleted or fetched.
                    let more = !f.path.is_empty();
                    entry(e, more, f.chosen.as_ref() == Some(&e.name))
                })),
        );
    let up = small(
        "up",
        Sign::Up,
        "Up",
        false,
        on(|l| {
            let path = above(&l.folder.path);
            l.look_into(path);
        }),
    );
    let send = small(
        "send",
        Sign::Document,
        "Send files",
        false,
        |s: &mut State, tx: &mut Tx| {
            let Some(l) = &s.looking else { return };
            // The dialog is a window of this program too, and what is typed there is for here.
            l.keys_go.store(false, Ordering::Relaxed);
            tx.open_files(FileDialogOptions::default(), |s: &mut State, answer, _| {
                let Some(l) = &mut s.looking else { return };
                l.keys_go.store(true, Ordering::Relaxed);
                match answer {
                    Ok(Some(files)) => l.leave(&files),
                    Ok(None) => {}
                    Err(e) => l.news = format!("No files can be chosen: {e}"),
                }
            });
        },
    );
    let mut all = all
        .on_drop_files(|s: &mut State, files, _| {
            if let Some(l) = &mut s.looking {
                l.leave(files);
            }
        })
        .child(heading("Files"))
        .child(line(breakable(place)))
        .child(row().gap(12.0).child(up).child(send))
        .children(f.problem.clone().map(line))
        .child(entries)
        .children((!f.path.is_empty()).then(|| manage(f)));
    if f.transfers.is_empty() {
        return all.child(line(
            "Click a file to get it. Drop files or folders here to send them.".into(),
        ));
    }
    let mut moving = col()
        .key("transfers")
        .w_full()
        .gap(8.0)
        .max_h(200.0)
        .scroll(ScrollSpec::stick_bottom());
    for (name, t, share) in &f.transfers {
        moving = moving.child(transfer(name, t, share));
    }
    all = all.child(moving);
    all
}

/// One line of the list, and with `more` a button that chooses it.
fn entry(e: &Entry, more: bool, chosen: bool) -> El {
    let name = e.name.clone();
    let choose = widgets::Button::sign(&look(), "more", Sign::Edit, format!("More about {name}"))
        .on(chosen)
        .on_press(on(move |l| {
            let same = l.folder.chosen.as_ref() == Some(&name);
            l.folder.choose((!same).then(|| name.clone()));
        }));
    chosen_line(&look(), row(), chosen)
        .key(e.name.clone())
        .w_full()
        .h(36.0)
        .gap(8.0)
        .center_y()
        .child(open_entry(e).w(0.0).grow(1.0))
        .children(more.then_some(choose))
}

fn open_entry(e: &Entry) -> El {
    let look = look();
    let (name, folder) = (e.name.clone(), e.folder);
    let (own, size) = if folder {
        (Sign::Folder, String::new())
    } else {
        (Sign::Document, amount(e.size))
    };
    let color = if folder { ink() } else { soft() };
    row()
        .key("open")
        .role("button")
        .label(name.clone())
        .focusable(true)
        // Inside, as the list cuts off what sticks out.
        .focus_ring(2.0, -2.0, look.theme.blood_bright)
        .h(36.0)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .child(sign(own, 18.0, look.theme.metal[3]))
        .child(
            text(name.clone())
                .font(BODY)
                .color(color)
                .w(0.0)
                .grow(1.0)
                .max_lines(1),
        )
        .child(text(size).font(META).color(soft()))
        .on_press(on(move |l| {
            if folder {
                l.look_into(join(&l.folder.path, &name));
            } else {
                l.take(name.clone(), false);
            }
        }))
}

fn transfer(name: &str, t: &Transfer, share: &Live<f32>) -> El {
    let look = look();
    let id = t.id;
    let (state, words) = match &t.state {
        TransferState::Going if t.size == 0 => (BladeState::Waiting, "Waiting".into()),
        TransferState::Going => (
            BladeState::Running,
            format!("{} of {}", amount(t.bytes), amount(t.size)),
        ),
        TransferState::Done(Some(path)) => (
            BladeState::Finished,
            format!("Saved as {}", breakable(&path.to_string_lossy())),
        ),
        TransferState::Done(None) => (BladeState::Finished, "Sent".into()),
        TransferState::Failed(why) => (BladeState::Failed, why.clone()),
    };
    let steel = Blade {
        state,
        share,
        tide: &theme::tide(),
        measured: true,
        chosen: false,
        sign: None,
    };
    col()
        .key(format!("transfer-{id}"))
        .w_full()
        .gap(2.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(widgets::line(name, NAME, look.theme.title).w(0.0).grow(1.0))
                .children((t.state == TransferState::Going).then(|| {
                    sign_button(
                        format!("stop-{id}"),
                        Sign::Close,
                        format!("Cancel {name}"),
                        on(move |l| {
                            if let Some(v) = &l.viewer {
                                v.cancel(id);
                            }
                        }),
                    )
                })),
        )
        .child(blade(&look, &format!("blade-{id}"), name, steel, 20.0))
        .child(line(words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_lead_down_and_up_again() {
        for (path, name, inside) in [
            ("", "C:\\", "C:\\"),
            ("C:\\", "Users", "C:\\Users"),
            ("C:\\Users", "me", "C:\\Users\\me"),
        ] {
            assert_eq!(join(path, name), inside);
            assert_eq!(above(inside), path);
        }
        assert_eq!(above(""), "");
    }

    #[test]
    fn a_late_folder_is_not_shown() {
        let mut f = Folder {
            waiting: Some("C:\\b".into()),
            ..Folder::default()
        };
        f.show("C:\\a".into(), Vec::new(), None);
        assert_eq!(f.path, "");
        f.show("C:\\b".into(), Vec::new(), None);
        assert_eq!(f.path, "C:\\b");
    }

    #[test]
    fn tunnels_lead_to_a_name_and_a_port() {
        let to = |h: &str, p| Some((h.to_owned(), p));
        assert_eq!(place("localhost:3389"), to("localhost", 3389));
        assert_eq!(place("[::1]:80"), to("::1", 80));
        for bad in ["", "localhost", ":80", "a:0", "a:70000", "a:b"] {
            assert_eq!(place(bad), None, "{bad}");
        }
    }

    #[test]
    fn amounts_are_short() {
        assert_eq!(amount(999), "999 bytes");
        assert_eq!(amount(1000), "1.0 KB");
        assert_eq!(amount(5 * 1024 * 1024), "5.0 MB");
    }
}
