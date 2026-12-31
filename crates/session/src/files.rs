//! Folders and files. The viewer asks for everything; the parts of a file go either way.

use bloodshare_wire::{Entry, Message};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::mpsc;

/// How much waits for the disk before the connection has to wait.
pub(crate) const JOBS: usize = 64;
const PART: usize = 32 * 1024;
/// How much of a file is under way. More would hold up the pictures on a slow connection.
const AHEAD: u64 = 256 * 1024;
/// Files of one folder that go at once.
const TOGETHER: usize = 8;
/// The most in one folder that is sent whole, files and folders each.
const MAX_TREE: usize = 20_000;
/// The paths of a folder take at most so many bytes, so that they fit in one message.
const MAX_PATHS: usize = 6 * 1024 * 1024;
/// Transfers that a guest can have at once.
const MAX_TRANSFERS: usize = 64;
/// The most that goes along when files are copied. They go at once, so that they are there when
/// somebody pastes them.
const MAX_PASTE: u64 = 256 * 1024 * 1024;
/// Files and folders that are copied together, not counting what is in the folders.
const MAX_COPIED: usize = 1000;
/// The number of the transfer of files that were copied.
pub const PASTE: u32 = (1 << 31) - 1;
/// Paths in the folder of the controlled computer for files that were copied begin with this.
const PASTE_ROOT: &str = "clipboard:";
/// Shown of one folder.
const MAX_ENTRIES: usize = 5000;

/// How far a transfer is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub id: u32,
    pub bytes: u64,
    pub size: u64,
    pub state: State,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Going,
    /// Where it is now, for a file that came here.
    Done(Option<PathBuf>),
    Failed(String),
}

pub(crate) enum Job {
    /// A message for which [`is_about_files`] says yes.
    Heard(Message),
    Take {
        id: u32,
        path: String,
        into: PathBuf,
    },
    TakeFolder {
        id: u32,
        path: String,
        into: PathBuf,
    },
    Leave {
        id: u32,
        from: PathBuf,
        folder: String,
    },
    Cancel(u32),
    /// These were copied here.
    Offer(Vec<PathBuf>),
}

pub(crate) fn is_about_files(m: &Message) -> bool {
    matches!(
        m,
        Message::ListFolder { .. }
            | Message::GetFile { .. }
            | Message::PutFile { .. }
            | Message::FileReady { .. }
            | Message::FileSize { .. }
            | Message::FilePart { .. }
            | Message::FileGot { .. }
            | Message::FileStop { .. }
            | Message::Walk { .. }
            | Message::Tree { .. }
            | Message::MakeFolder { .. }
            | Message::Rename { .. }
            | Message::Delete { .. }
            | Message::ClipboardFiles { .. }
            | Message::PasteFiles { .. }
    )
}

struct Outgoing {
    file: File,
    size: u64,
    sent: u64,
}

/// A file that comes in. It has another name until it is whole.
struct Incoming {
    file: Option<File>,
    part: PathBuf,
    folder: PathBuf,
    name: String,
    size: u64,
    bytes: u64,
}

impl Drop for Incoming {
    fn drop(&mut self) {
        if self.file.take().is_some() {
            fs::remove_file(&self.part).ok();
        }
    }
}

/// One file of a folder that is on its way.
enum Step {
    Get {
        path: String,
        name: String,
        into: PathBuf,
        most: u64,
    },
    Put {
        from: PathBuf,
        folder: String,
    },
}

/// A whole folder that goes either way. Its files have numbers of their own.
struct Batch {
    waiting: VecDeque<Step>,
    /// Bytes that have arrived of the files under way.
    going: HashMap<u32, u64>,
    bytes: u64,
    size: u64,
    failed: usize,
    first_problem: String,
    /// The new folder, when it is here.
    place: Option<PathBuf>,
    /// [`Message::PasteFiles`] for the side that has the files then.
    paste: Option<Message>,
}

/// Does away with a file or folder that a guest wants gone.
pub(crate) type Discard = fn(&Path) -> Result<(), String>;

/// All transfers of one session, on either side.
pub(crate) struct Files<'a> {
    tell: mpsc::Sender<Message>,
    news: Box<dyn Fn(Transfer) + Send>,
    /// Puts files on the clipboard here, with a [`Message::PasteFiles`].
    paste: Box<dyn Fn(Message) + Send + 'a>,
    outgoing: HashMap<u32, Outgoing>,
    incoming: HashMap<u32, Incoming>,
    /// Asked for by this side: the name, the folder here, and the most that may come.
    asked: HashMap<u32, (String, PathBuf, u64)>,
    /// Folders whose content was asked for: the path there, and the folder here.
    walks: HashMap<u32, (String, PathBuf)>,
    batches: HashMap<u32, Batch>,
    /// The batch that a file belongs to.
    parents: HashMap<u32, u32>,
    next_child: u32,
    /// Only on the controlled computer. The other one asks and never answers: nobody may look
    /// through the files of the person who looks.
    discard: Option<Discard>,
}

impl Batch {
    fn lose(&mut self, child: u32, why: String) {
        self.going.remove(&child);
        if self.failed == 0 {
            self.first_problem = why;
        }
        self.failed += 1;
    }
}

impl<'a> Files<'a> {
    pub(crate) fn new(
        tell: mpsc::Sender<Message>,
        news: Box<dyn Fn(Transfer) + Send>,
        paste: Box<dyn Fn(Message) + Send + 'a>,
        discard: Option<Discard>,
    ) -> Self {
        Self {
            tell,
            news,
            paste,
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            asked: HashMap::new(),
            walks: HashMap::new(),
            batches: HashMap::new(),
            parents: HashMap::new(),
            // Far from the numbers that the app counts from 0.
            next_child: 1 << 31,
            discard,
        }
    }

    /// Works until nobody can give it a job any more. What is not whole then is deleted.
    pub(crate) fn serve(mut self, jobs: mpsc::Receiver<Job>, may: impl Fn() -> bool) {
        for job in jobs {
            if !may() {
                self.forbid(&job);
                continue;
            }
            match job {
                Job::Heard(m) => self.hear(m),
                Job::Take { id, path, into } => {
                    // The last part of the path is chosen by the other computer.
                    let name = last(&path).to_owned();
                    self.take(id, path, name, into, u64::MAX);
                }
                Job::TakeFolder { id, path, into } => {
                    self.walks.insert(id, (path.clone(), into));
                    self.say(Message::Walk { id, path });
                }
                Job::Leave { id, from, folder } if from.is_dir() => {
                    self.leave_folder(id, &from, &folder);
                }
                Job::Leave { id, from, folder } => {
                    if let Err(why) = self.leave(id, &from, folder) {
                        self.news(id, 0, 0, State::Failed(why));
                    }
                }
                Job::Cancel(id) => self.cancel(id),
                Job::Offer(files) => self.offer(&files),
            }
        }
    }

    fn say(&self, message: Message) {
        self.tell.send(message).ok();
    }

    fn take(&mut self, id: u32, path: String, name: String, into: PathBuf, most: u64) {
        self.asked.insert(id, (name, into, most));
        self.say(Message::GetFile { id, path });
    }

    fn leave(&mut self, id: u32, from: &Path, folder: String) -> Result<(), String> {
        let (file, size) = open(from)?;
        let name = from.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        let sent = 0;
        self.outgoing.insert(id, Outgoing { file, size, sent });
        self.say(Message::PutFile {
            id,
            folder,
            name,
            size,
        });
        Ok(())
    }

    fn cancel(&mut self, id: u32) {
        let why = "Cancelled.".to_owned();
        if let Some(batch) = self.batches.remove(&id) {
            for child in batch.going.into_keys() {
                self.parents.remove(&child);
                self.forget(child);
                let why = why.clone();
                self.say(Message::FileStop { id: child, why });
            }
            self.news(id, 0, 0, State::Failed(why));
        } else if self.walks.remove(&id).is_some() {
            self.news(id, 0, 0, State::Failed(why));
        } else if self.forget(id) {
            self.stop(id, why);
        }
    }

    fn leave_folder(&mut self, id: u32, from: &Path, folder: &str) {
        let tree = match walk(from) {
            Ok(t) => t,
            Err(why) => return self.news(id, 0, 0, State::Failed(why)),
        };
        let Some(name) = from.file_name() else {
            let why = "A whole drive cannot be sent.".into();
            return self.news(id, 0, 0, State::Failed(why));
        };
        let root = join(folder, &name.to_string_lossy());
        self.put_tree(id, from, &root, &tree, None);
    }

    /// Makes a folder there and puts all of `tree` into it, which is in `from` here.
    fn put_tree(&mut self, id: u32, from: &Path, root: &str, tree: &Tree, paste: Option<Message>) {
        let make = |path| Message::MakeFolder { path, show: false };
        self.say(make(root.to_owned()));
        for f in &tree.folders {
            self.say(make(join(root, f)));
        }
        let waiting = tree.files.iter().map(|(path, _)| Step::Put {
            from: from.join(path),
            folder: match path.rsplit_once('\\') {
                Some((inside, _)) => join(root, inside),
                None => root.to_owned(),
            },
        });
        let waiting = waiting.collect();
        self.start_batch(id, waiting, tree, None, paste);
    }

    /// Files and folders were copied here, and the other side shall be able to paste them.
    fn offer(&mut self, files: &[PathBuf]) {
        let offered = gather(files);
        if self.discard.is_some() {
            // The viewer fetches them.
            let offered = offered.and_then(|(root, tree)| {
                let root = root.to_str().ok_or("Its name cannot be sent.")?.to_owned();
                local(&root).map(|_| (root, tree))
            });
            return self.say(match offered {
                Ok((root, tree)) => Message::ClipboardFiles {
                    root,
                    folders: tree.folders,
                    files: tree.files,
                },
                Err(why) => Message::Notice {
                    text: format!("What was copied there cannot be pasted here: {why}"),
                },
            });
        }
        self.cancel(PASTE);
        match offered {
            Ok((from, tree)) => {
                let root = format!("{PASTE_ROOT}\\{}", now());
                let paths = tree.tops().map(|t| join(&root, t)).collect();
                let paste = Message::PasteFiles { paths };
                self.put_tree(PASTE, &from, &root, &tree, Some(paste));
            }
            Err(why) => self.news(PASTE, 0, 0, State::Failed(why)),
        }
    }

    /// Files and folders were copied there. Fetches them, so that they can be pasted here.
    fn fetch(&mut self, root: &str, tree: &Tree) {
        self.cancel(PASTE);
        let begin = || {
            tree.check()?;
            let place = new_paste_folder()?;
            let waiting = lay_out(root, &place, tree, true)?;
            let path = |t| Some(place.join(t).to_str()?.to_owned());
            let paths = tree.tops().filter_map(path).collect();
            Ok((place, waiting, Message::PasteFiles { paths }))
        };
        match begin() {
            Ok((place, waiting, paste)) => {
                self.start_batch(PASTE, waiting, tree, Some(place), Some(paste));
            }
            Err(why) => self.news(PASTE, 0, 0, State::Failed(why)),
        }
    }

    /// The content of a folder that was asked for. Its paths come from the other computer.
    fn take_folder(&mut self, id: u32, tree: &Tree) {
        let Some((path, into)) = self.walks.remove(&id) else {
            return;
        };
        let begin = || -> Result<_, String> {
            let root = into.join(plain_name(last(&path))?);
            let waiting = lay_out(&path, &root, tree, false)?;
            Ok((root, waiting))
        };
        match begin() {
            Ok((root, waiting)) => self.start_batch(id, waiting, tree, Some(root), None),
            Err(why) => self.news(id, 0, 0, State::Failed(why)),
        }
    }

    fn start_batch(
        &mut self,
        id: u32,
        waiting: VecDeque<Step>,
        tree: &Tree,
        place: Option<PathBuf>,
        paste: Option<Message>,
    ) {
        let batch = Batch {
            waiting,
            going: HashMap::new(),
            bytes: 0,
            size: tree.files.iter().fold(0, |n, f| f.1.saturating_add(n)),
            failed: tree.skipped as usize,
            first_problem: "A folder cannot be read.".into(),
            place,
            paste,
        };
        self.batches.insert(id, batch);
        self.fill(id);
    }

    /// Lets the next files of a folder go, or says that all are through.
    fn fill(&mut self, id: u32) {
        while let Some(b) = self.batches.get_mut(&id) {
            if b.going.len() >= TOGETHER {
                return;
            }
            let Some(step) = b.waiting.pop_front() else {
                if b.going.is_empty() {
                    let b = self.batches.remove(&id).expect("found above");
                    match b.paste {
                        Some(m) if b.failed == 0 && b.place.is_some() => (self.paste)(m),
                        Some(m) if b.failed == 0 => self.say(m),
                        _ => {}
                    }
                    let state = match b.failed {
                        0 => State::Done(b.place),
                        1 => State::Failed(format!("One part is missing: {}", b.first_problem)),
                        n => State::Failed(format!(
                            "{n} parts are missing. The first: {}",
                            b.first_problem
                        )),
                    };
                    self.news(id, b.bytes, b.size, state);
                }
                return;
            };
            let child = self.next_child;
            self.next_child = child.checked_add(1).unwrap_or(1 << 31);
            b.going.insert(child, 0);
            self.parents.insert(child, id);
            match step {
                Step::Get {
                    path,
                    name,
                    into,
                    most,
                } => self.take(child, path, name, into, most),
                Step::Put { from, folder } => {
                    if let Err(why) = self.leave(child, &from, folder) {
                        // Not through `news`, which would come back here for each such file.
                        self.parents.remove(&child);
                        if let Some(b) = self.batches.get_mut(&id) {
                            b.lose(child, why);
                        }
                    }
                }
            }
        }
    }

    fn news(&mut self, id: u32, bytes: u64, size: u64, state: State) {
        let Some(parent) = self.parents.get(&id).copied() else {
            return (self.news)(Transfer {
                id,
                bytes,
                size,
                state,
            });
        };
        let over = state != State::Going;
        if over {
            self.parents.remove(&id);
        }
        let Some(b) = self.batches.get_mut(&parent) else {
            return;
        };
        match state {
            State::Going => {
                b.going.insert(id, bytes);
            }
            State::Done(_) => {
                b.going.remove(&id);
                b.bytes += bytes;
            }
            State::Failed(why) => b.lose(id, why),
        }
        let (bytes, size) = (b.bytes + b.going.values().sum::<u64>(), b.size);
        (self.news)(Transfer {
            id: parent,
            bytes,
            size,
            state: State::Going,
        });
        if over {
            self.fill(parent);
        }
    }

    fn forget(&mut self, id: u32) -> bool {
        let one = self.outgoing.remove(&id).is_some();
        let two = self.incoming.remove(&id).is_some();
        self.asked.remove(&id).is_some() || one || two
    }

    /// Tells both sides that a transfer is over without success.
    fn stop(&mut self, id: u32, why: String) {
        self.forget(id);
        self.say(Message::FileStop {
            id,
            why: why.clone(),
        });
        self.news(id, 0, 0, State::Failed(why));
    }

    fn forbid(&mut self, job: &Job) {
        self.outgoing.clear();
        self.incoming.clear();
        let why =
            "The other computer does not allow files, or nobody is signed in there.".to_owned();
        match job {
            Job::Heard(Message::ListFolder { path }) => self.show(path, Vec::new(), Some(why)),
            Job::Heard(
                Message::MakeFolder { path, show: true }
                | Message::Rename { path, .. }
                | Message::Delete { path },
            ) => self.show(around(path), Vec::new(), Some(why)),
            Job::Heard(Message::Walk { id, .. }) => self.say_tree(*id, Err(why)),
            Job::Heard(
                Message::GetFile { id, .. }
                | Message::PutFile { id, .. }
                | Message::FileReady { id }
                | Message::FilePart { id, .. }
                | Message::FileGot { id, .. },
            ) => self.say(Message::FileStop { id: *id, why }),
            _ => {}
        }
    }

    fn show(&self, path: &str, entries: Vec<Entry>, problem: Option<String>) {
        self.say(Message::Folder {
            path: path.to_owned(),
            entries,
            problem,
        });
    }

    /// Shows a folder after something in it was to change, and why it did not.
    fn show_after(&self, folder: &str, result: Result<(), String>) {
        let (entries, problem) = list(folder);
        self.show(folder, entries, result.err().or(problem));
    }

    fn say_tree(&self, id: u32, tree: Result<Tree, String>) {
        let (tree, problem) = match tree {
            Ok(t) => (t, None),
            Err(why) => (Tree::default(), Some(why)),
        };
        self.say(Message::Tree {
            id,
            folders: tree.folders,
            files: tree.files,
            skipped: tree.skipped,
            problem,
        });
    }

    fn hear(&mut self, message: Message) {
        let asks = matches!(
            message,
            Message::ListFolder { .. }
                | Message::GetFile { .. }
                | Message::PutFile { .. }
                | Message::Walk { .. }
                | Message::MakeFolder { .. }
                | Message::Rename { .. }
                | Message::Delete { .. }
                | Message::PasteFiles { .. }
        );
        let discard = match (asks, self.discard) {
            (true, None) => return,
            (_, discard) => discard,
        };
        match message {
            Message::ListFolder { path } => self.show_after(&path, Ok(())),
            Message::Walk { id, path } => {
                let tree = local(&path).and_then(|p| walk(&p));
                self.say_tree(id, tree);
            }
            Message::Tree {
                id,
                folders,
                files,
                skipped,
                problem,
            } => {
                if let Some(why) = problem {
                    if self.walks.remove(&id).is_some() {
                        self.news(id, 0, 0, State::Failed(crate::line::tidy(&why)));
                    }
                    return;
                }
                let tree = Tree {
                    folders,
                    files,
                    skipped,
                };
                self.take_folder(id, &tree);
            }
            // Only the viewer fetches: a guest may not make this computer ask.
            Message::ClipboardFiles {
                root,
                folders,
                files,
            } if self.discard.is_none() => {
                let tree = Tree {
                    folders,
                    files,
                    skipped: 0,
                };
                self.fetch(&root, &tree);
            }
            Message::PasteFiles { paths } => {
                let path = |p: &String| Some(local(p).ok()?.to_str()?.to_owned());
                let paths: Vec<_> = paths.iter().filter_map(path).collect();
                if !paths.is_empty() {
                    (self.paste)(Message::PasteFiles { paths });
                }
            }
            Message::MakeFolder { path, show } => {
                if around(&path) == PASTE_ROOT {
                    sweep();
                }
                let made = local(&path).and_then(|p| {
                    plain_name(last(&path))?;
                    let made = if show {
                        fs::create_dir(p)
                    } else {
                        fs::create_dir_all(p)
                    };
                    made.map_err(|e| format!("The folder cannot be made: {e}"))
                });
                // Otherwise the files that were to go there say what is wrong.
                if show {
                    self.show_after(around(&path), made);
                }
            }
            Message::Rename { path, name } => {
                let moved = local(&path).and_then(|from| {
                    let to = from.parent().ok_or("A drive has no other name.")?;
                    let to = to.join(plain_name(&name)?);
                    bloodshare_host::move_new(&from, &to)
                });
                self.show_after(around(&path), moved);
            }
            Message::Delete { path } => {
                let gone = local(&path).and_then(|p| {
                    if p.file_name().is_none() {
                        return Err("A whole drive is not deleted.".into());
                    }
                    discard.map_or(Ok(()), |d| d(&p))
                });
                self.show_after(around(&path), gone);
            }
            Message::GetFile { id, path } => {
                let opened = self
                    .room(id)
                    .and_then(|()| local(&path))
                    .and_then(|p| open(&p));
                match opened {
                    Ok((file, size)) => {
                        let sent = 0;
                        self.outgoing.insert(id, Outgoing { file, size, sent });
                        self.say(Message::FileSize { id, size });
                    }
                    Err(why) => self.say(Message::FileStop { id, why }),
                }
            }
            Message::PutFile {
                id,
                folder,
                name,
                size,
            } => {
                let folder = self.room(id).and_then(|()| local(&folder));
                match folder {
                    Ok(folder) => self.begin(id, folder, &name, size),
                    Err(why) => self.say(Message::FileStop { id, why }),
                }
            }
            Message::FileSize { id, size } => {
                if let Some((name, folder, most)) = self.asked.remove(&id) {
                    if size > most {
                        return self.stop(id, "It has grown meanwhile.".into());
                    }
                    self.begin(id, folder, &name, size);
                }
            }
            Message::FileReady { id } => self.go_on(id, 0),
            Message::FileGot { id, bytes } => {
                if self.outgoing.get(&id).is_some_and(|o| o.size == bytes) {
                    self.outgoing.remove(&id);
                    self.news(id, bytes, bytes, State::Done(None));
                } else {
                    self.go_on(id, bytes);
                }
            }
            Message::FilePart { id, data } => self.write(id, &data),
            Message::FileStop { id, why } if self.forget(id) => {
                self.news(id, 0, 0, State::Failed(crate::line::tidy(&why)));
            }
            _ => {}
        }
    }

    /// Whether another transfer with this number can start.
    fn room(&self, id: u32) -> Result<(), String> {
        let count = self.outgoing.len() + self.incoming.len();
        let taken = self.outgoing.contains_key(&id) || self.incoming.contains_key(&id);
        if taken || count >= MAX_TRANSFERS {
            return Err("Too many files at once.".into());
        }
        Ok(())
    }

    fn begin(&mut self, id: u32, folder: PathBuf, name: &str, size: u64) {
        let made = plain_name(name).and_then(|name| {
            let made = fresh(&folder, &format!("{name}.part"));
            let (file, part) = made.map_err(|e| format!("It cannot be saved: {e}"))?;
            Ok(Incoming {
                file: Some(file),
                part,
                folder,
                name,
                size,
                bytes: 0,
            })
        });
        match made {
            Ok(i) => {
                self.incoming.insert(id, i);
                self.say(Message::FileReady { id });
                self.news(id, 0, size, State::Going);
                if size == 0 {
                    self.write(id, &[]);
                }
            }
            Err(why) => self.stop(id, why),
        }
    }

    fn write(&mut self, id: u32, data: &[u8]) {
        let Some(i) = self.incoming.get_mut(&id) else {
            return;
        };
        let (bytes, size) = (i.bytes + data.len() as u64, i.size);
        let mut state = State::Going;
        let result = if bytes > size {
            Err("More came than was said.".to_owned())
        } else {
            i.bytes = bytes;
            let file = i.file.as_mut().expect("there until it is whole");
            let written = file.write_all(data);
            written.map_err(|e| format!("It cannot be saved: {e}"))
        };
        let result = result.and_then(|()| {
            if bytes == size {
                let i = self.incoming.remove(&id).expect("found above");
                state = State::Done(Some(i.finish()?));
            }
            Ok(())
        });
        match result {
            Ok(()) => {
                self.say(Message::FileGot { id, bytes });
                self.news(id, bytes, size, state);
            }
            Err(why) => self.stop(id, why),
        }
    }

    /// The other side has `bytes` of a file and waits for more.
    fn go_on(&mut self, id: u32, bytes: u64) {
        let Some(o) = self.outgoing.get_mut(&id) else {
            return;
        };
        let size = o.size;
        while o.sent < size && o.sent < bytes.saturating_add(AHEAD) {
            let mut data = vec![0; (size - o.sent).min(PART as u64) as usize];
            if let Err(e) = o.file.read_exact(&mut data) {
                return self.stop(id, format!("It cannot be read any further: {e}"));
            }
            o.sent += data.len() as u64;
            self.tell.send(Message::FilePart { id, data }).ok();
        }
        self.news(id, bytes, size, State::Going);
    }
}

impl Incoming {
    fn finish(mut self) -> Result<PathBuf, String> {
        // Closed first, as Windows does not rename every open file.
        drop(self.file.take());
        let moved = fresh(&self.folder, &self.name).and_then(|(place, path)| {
            drop(place);
            // It takes the place of the empty file that keeps the name.
            fs::rename(&self.part, &path).inspect_err(|_| {
                fs::remove_file(&path).ok();
            })?;
            Ok(path)
        });
        moved.map_err(|e| {
            fs::remove_file(&self.part).ok();
            format!("It cannot be saved: {e}")
        })
    }
}

/// A new file, with a number in its name when there is one already. Never an old one.
fn fresh(folder: &Path, name: &str) -> std::io::Result<(File, PathBuf)> {
    let path = Path::new(name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let end = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()));
    let end = end.unwrap_or_default();
    let mut number = 0;
    loop {
        let path = match number {
            0 => folder.join(name),
            n => folder.join(format!("{stem} ({n}){end}")),
        };
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists && number < 1000 => number += 1,
            Err(e) => return Err(e),
        }
    }
}

/// The name of a file and nothing more: no way to another folder, a device or a hidden stream.
fn plain_name(name: &str) -> Result<String, String> {
    let bad = |c: char| c.is_control() || "\\/:*?\"<>|".contains(c);
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = |d: &str| {
        stem.strip_prefix(d)
            .is_some_and(|n| n.chars().count() == 1 && !n.starts_with(|c: char| c.is_alphabetic()))
    };
    let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
        || numbered("COM")
        || numbered("LPT");
    if name.is_empty() || name.contains(bad) || name.ends_with(['.', ' ']) || device {
        return Err("Windows does not take this name.".into());
    }
    Ok(name.to_owned())
}

/// A way down from a folder, each part of it a plain name.
fn plain_path(path: &str) -> Result<PathBuf, String> {
    path.split('\\').map(plain_name).collect()
}

fn last(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or_default()
}

fn join(folder: &str, name: &str) -> String {
    let gap = if folder.ends_with('\\') { "" } else { "\\" };
    format!("{folder}{gap}{name}")
}

/// The folder that something is in, as the viewer writes it.
fn around(path: &str) -> &str {
    match path.rfind('\\') {
        // The slash of a drive belongs to it.
        Some(2) => &path[..3],
        Some(i) => &path[..i],
        None => "",
    }
}

#[derive(Default)]
struct Tree {
    folders: Vec<String>,
    files: Vec<(String, u64)>,
    skipped: u32,
}

impl Tree {
    /// What is not inside a folder of it.
    fn tops(&self) -> impl Iterator<Item = &String> {
        let files = self.files.iter().map(|(path, _)| path);
        self.folders
            .iter()
            .chain(files)
            .filter(|p| !p.contains('\\'))
    }

    /// Whether it may go through the clipboard.
    fn check(&self) -> Result<(), String> {
        let size = self.files.iter().fold(0, |n, f| f.1.saturating_add(n));
        let names = self.files.iter().map(|f| &f.0).chain(&self.folders);
        let bytes: usize = names.map(|n| n.len() + 16).sum();
        if size > MAX_PASTE {
            let most = MAX_PASTE / 1024 / 1024;
            return Err(format!(
                "It is more than {most} MB. Send it with the Files panel."
            ));
        }
        if self.files.len().max(self.folders.len()) > MAX_TREE || bytes > MAX_PATHS {
            return Err("These are too many files. Send them with the Files panel.".into());
        }
        Ok(())
    }
}

/// Files and folders that were copied, with all that is in them, and the folder they are in.
fn gather(paths: &[PathBuf]) -> Result<(PathBuf, Tree), String> {
    let first = paths.first().ok_or("Nothing was copied.")?;
    let root = first.parent().ok_or("A whole drive cannot be copied.")?;
    if paths.len() > MAX_COPIED {
        return Err(format!(
            "More than {MAX_COPIED} files and folders were copied at once."
        ));
    }
    let mut tree = Tree::default();
    for p in paths {
        if p.parent() != Some(root) {
            return Err("Only files of one folder can be copied together.".into());
        }
        let name = p.file_name().and_then(|n| n.to_str());
        let name = name.ok_or("Its name cannot be sent.")?.to_owned();
        let about = fs::metadata(p).map_err(|e| format!("It cannot be read: {e}"))?;
        if !about.is_dir() {
            tree.files.push((name, about.len()));
            continue;
        }
        let inside = walk(p)?;
        let below = |f: String| join(&name, &f);
        tree.folders.push(name.clone());
        tree.folders.extend(inside.folders.into_iter().map(below));
        let files = inside.files.into_iter();
        tree.files
            .extend(files.map(|(f, size)| (join(&name, &f), size)));
        tree.skipped += inside.skipped;
    }
    tree.check()?;
    Ok((root.to_owned(), tree))
}

/// Makes the folders of `tree` in `root`, and says how to get its files from `path` on the other
/// computer. With `strict` no file may be larger than was said.
fn lay_out(path: &str, root: &Path, tree: &Tree, strict: bool) -> Result<VecDeque<Step>, String> {
    let make = |p: &Path| {
        let made = fs::create_dir_all(p);
        made.map_err(|e| format!("The folder cannot be made: {e}"))
    };
    make(root)?;
    for f in &tree.folders {
        make(&root.join(plain_path(f)?))?;
    }
    let step = |(file, size): &(String, u64)| {
        let inside = plain_path(file)?;
        let folder = inside.parent().unwrap_or(Path::new(""));
        Ok(Step::Get {
            path: join(path, file),
            name: last(file).to_owned(),
            into: root.join(folder),
            most: if strict { *size } else { u64::MAX },
        })
    };
    tree.files.iter().map(step).collect()
}

/// A number for a folder that is higher than those before.
fn now() -> u128 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_millis())
}

/// Where files that were copied on the other computer wait to be pasted here.
fn paste_root() -> Result<PathBuf, String> {
    let name = if cfg!(test) {
        "Bloodshare clipboard test"
    } else {
        "Bloodshare clipboard"
    };
    Ok(bloodshare_host::temp_folder()?.join(name))
}

fn new_paste_folder() -> Result<PathBuf, String> {
    sweep();
    let place = paste_root()?.join(now().to_string());
    fs::create_dir_all(&place).map_err(|e| format!("The folder cannot be made: {e}"))?;
    Ok(place)
}

/// Deletes what was copied earlier, but not the last: it may still be on the clipboard.
fn sweep() {
    let read = paste_root().ok().and_then(|r| fs::read_dir(r).ok());
    let numbered = |e: fs::DirEntry| {
        let number: u128 = e.file_name().to_str()?.parse().ok()?;
        Some((number, e.path()))
    };
    let all = read.into_iter().flatten().flatten();
    let mut old: Vec<_> = all.filter_map(numbered).collect();
    old.sort();
    old.pop();
    for (_, path) in old {
        fs::remove_dir_all(path).ok();
    }
}

/// All that is in a folder. Links to other places are left out, as they can lead in circles.
fn walk(root: &Path) -> Result<Tree, String> {
    let mut tree = Tree::default();
    let mut bytes = 0;
    let mut open = vec![String::new()];
    while let Some(inside) = open.pop() {
        let read = match fs::read_dir(root.join(&inside)) {
            Ok(r) => r,
            Err(e) if inside.is_empty() => return Err(format!("It cannot be opened: {e}")),
            Err(_) => {
                tree.skipped += 1;
                continue;
            }
        };
        for e in read.flatten() {
            let (Ok(about), Ok(name)) = (e.metadata(), e.file_name().into_string()) else {
                tree.skipped += 1;
                continue;
            };
            let path = if inside.is_empty() {
                name
            } else {
                format!("{inside}\\{name}")
            };
            bytes += path.len() + 16;
            if about.is_dir() {
                tree.folders.push(path.clone());
                open.push(path);
            } else if about.is_file() {
                tree.files.push((path, about.len()));
            }
            let most = tree.folders.len().max(tree.files.len());
            if most > MAX_TREE || bytes > MAX_PATHS {
                return Err(format!(
                    "There is too much in this folder: more than {MAX_TREE} files, or very long \
                     names. Send its folders one by one."
                ));
            }
        }
    }
    Ok(tree)
}

/// A whole path on a drive of this computer. Not one on the network: Windows would sign in there
/// with this person's name.
fn local(path: &str) -> Result<PathBuf, String> {
    if let Some(inside) = path.strip_prefix(PASTE_ROOT) {
        let inside = inside.strip_prefix('\\').unwrap_or_default();
        return Ok(paste_root()?.join(plain_path(inside)?));
    }
    let path = PathBuf::from(path);
    let mut parts = path.components();
    let drive = matches!(
        parts.next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_))
    );
    if drive && parts.next() == Some(Component::RootDir) {
        Ok(path)
    } else {
        Err("This is no folder or file on a drive.".into())
    }
}

fn open(path: &Path) -> Result<(File, u64), String> {
    let words = |e: std::io::Error| format!("It cannot be read: {e}");
    let about = fs::metadata(path).map_err(words)?;
    if !about.is_file() {
        return Err("Only files can be sent, not folders.".into());
    }
    let file = File::open(path).map_err(words)?;
    let size = file.metadata().map_err(words)?.len();
    Ok((file, size))
}

fn list(path: &str) -> (Vec<Entry>, Option<String>) {
    if path.is_empty() {
        let folder = |name| Entry {
            name,
            folder: true,
            size: 0,
        };
        let home = std::env::var("USERPROFILE").ok();
        let all = home.into_iter().chain(bloodshare_host::drives());
        return (all.map(folder).collect(), None);
    }
    let read = local(path).and_then(|p| {
        let read = fs::read_dir(p);
        read.map_err(|e| format!("It cannot be opened: {e}"))
    });
    let read = match read {
        Ok(r) => r,
        Err(why) => return (Vec::new(), Some(why)),
    };
    let mut entries: Vec<_> = read
        .filter_map(|e| {
            let e = e.ok()?;
            let about = e.metadata().ok()?;
            Some(Entry {
                name: e.file_name().into_string().ok()?,
                folder: about.is_dir(),
                size: about.len(),
            })
        })
        .take(MAX_ENTRIES + 1)
        .collect();
    let problem = (entries.len() > MAX_ENTRIES)
        .then(|| format!("Only {MAX_ENTRIES} of the things in this folder are shown."));
    entries.truncate(MAX_ENTRIES);
    entries.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase()));
    (entries, problem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_their_folder_and_paths_on_this_computer() {
        for good in [
            "a.txt",
            "Grüße 2.tar.gz",
            ".hidden",
            "COM10.txt",
            "console.log",
        ] {
            assert!(plain_name(good).is_ok(), "{good}");
        }
        for bad in [
            "", ".", "..", "../a", "..\\a", "C:\\a", "a:b", "nul", "NUL.txt", "com1.txt", "COM¹",
            "a.", "a ", "a\n", "CON .txt",
        ] {
            assert!(plain_name(bad).is_err(), "{bad}");
        }
        assert!(local("C:\\Users").is_ok());
        for bad in [
            "",
            "C:",
            "C:a",
            "a",
            "\\a",
            "\\\\evil\\share",
            "//evil/share",
            "\\\\.\\pipe\\a",
            "\\\\?\\UNC\\evil\\a",
        ] {
            assert!(local(bad).is_err(), "{bad}");
        }
        assert_eq!(plain_path("a\\b.c").unwrap(), Path::new("a\\b.c"));
        for bad in ["", "a\\", "\\a", "..\\a", "a\\..\\..\\b", "a/../b", "C:\\a"] {
            assert!(plain_path(bad).is_err(), "{bad}");
        }
        for (path, folder) in [("C:\\a", "C:\\"), ("C:\\a\\b", "C:\\a"), ("a", "")] {
            assert_eq!(around(path), folder);
        }
    }

    /// A computer that is looked at must not get at the files of the one who looks.
    #[test]
    fn the_side_that_looks_answers_no_questions_about_its_files() {
        let (tell, said) = mpsc::channel();
        let (jobs, work) = mpsc::sync_channel(JOBS);
        let folder = std::env::temp_dir();
        let own = folder.join(format!("bloodshare-own-{}", std::process::id()));
        fs::write(&own, "secret").unwrap();
        let path = own.to_str().unwrap().to_owned();
        for m in [
            Message::ListFolder {
                path: "C:\\".into(),
            },
            Message::Walk {
                id: 1,
                path: folder.to_str().unwrap().into(),
            },
            Message::GetFile {
                id: 2,
                path: path.clone(),
            },
            Message::PutFile {
                id: 3,
                folder: folder.to_str().unwrap().into(),
                name: "x".into(),
                size: 1,
            },
            Message::Rename {
                path: path.clone(),
                name: "y".into(),
            },
            Message::Delete { path: path.clone() },
            Message::PasteFiles { paths: vec![path] },
        ] {
            jobs.send(Job::Heard(m)).unwrap();
        }
        drop(jobs);
        Files::new(tell, Box::new(|_| {}), Box::new(|_| panic!()), None).serve(work, || true);
        assert_eq!(said.try_iter().count(), 0);
        fs::remove_file(own).unwrap();
    }
}
