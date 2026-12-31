//! What can be asked of this program on the command line.

use crate::Place;
use crate::agent::{self, Line, News, Order, PIPE, Word};
use crate::install;
use crate::store::Store;
use bloodshare_host::{AGENT, RECYCLE, attach_console, is_admin, is_running, start_as_admin, tell};
use bloodshare_session::Unattended;
use bloodshare_wire::Permissions;
use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const USAGE: &str =
    "usage: bloodshare [ID, NAME OR ADDRESS]   open the window, and connect if one is given
       bloodshare --id                    print the ID of this computer
       bloodshare --install               install it on this computer
       bloodshare --uninstall             take it off this computer
       bloodshare --set-password          set the password that is piped in;
                                          needs an administrator and an installed Bloodshare
       bloodshare --version
       bloodshare --help";

/// Both begin with a page of the settings: who may come in, or the server.
pub(crate) const SETTINGS: &str = "--settings";
pub(crate) const SERVER: &str = "--server";
pub(crate) const INSTALL: &str = "--install";
pub(crate) const UPDATE: &str = "--update";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Window {
        target: Option<String>,
        page: Place,
    },
    Id,
    Install,
    Uninstall,
    SetPassword,
    Version,
    Help,
    /// The rest is for Bloodshare itself.
    Update(PathBuf),
    Service,
    Agent(u32),
    Recycle(PathBuf),
}

pub(crate) fn parse(args: impl Iterator<Item = OsString>) -> Option<Command> {
    let args: Vec<OsString> = args.collect();
    let words: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
    let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    Some(match words[..] {
        [] => Command::Window {
            target: None,
            page: Place::Gate,
        },
        [SETTINGS] => Command::Window {
            target: None,
            page: Place::Wards,
        },
        [SERVER] => Command::Window {
            target: None,
            page: Place::Keep,
        },
        ["--id"] => Command::Id,
        [INSTALL] => Command::Install,
        ["--uninstall"] => Command::Uninstall,
        ["--set-password"] => Command::SetPassword,
        ["--version"] => Command::Version,
        ["--help" | "-h" | "/?"] => Command::Help,
        ["--service"] => Command::Service,
        [AGENT, number] => Command::Agent(number.parse().ok()?),
        [UPDATE, _] => Command::Update(PathBuf::from(&args[1])),
        [RECYCLE, _] => Command::Recycle(PathBuf::from(&args[1])),
        [first, ..] if first.starts_with('-') => return None,
        // An ID may be typed with its spaces.
        _ => Command::Window {
            target: Some(words.join(" ")),
            page: Place::Gate,
        },
    })
}

/// Does it and gives the exit code. Not for [`Command::Window`].
pub(crate) fn run(command: Option<Command>) -> i32 {
    let done = match command {
        // These have nobody to talk to.
        Some(Command::Service) => {
            return i32::from(bloodshare_host::run_service().is_err());
        }
        Some(Command::Agent(service)) => return i32::from(agent::run(service).is_err()),
        Some(Command::Recycle(path)) => {
            return i32::from(bloodshare_host::recycle(&path).is_err());
        }
        Some(Command::Update(path)) => update(&path),
        Some(Command::Install) => as_admin(INSTALL, install::install),
        Some(Command::Uninstall) => as_admin("--uninstall", install::uninstall),
        rest => {
            attach_console();
            let said = match rest {
                Some(Command::Id) => id(),
                Some(Command::SetPassword) => set_password(),
                Some(Command::Version) => Ok(install::VERSION.to_owned()),
                Some(Command::Help) => Ok(USAGE.to_owned()),
                _ => Err(USAGE.to_owned()),
            };
            return match said {
                Ok(words) => {
                    println!("{words}");
                    0
                }
                Err(why) => {
                    eprintln!("{why}");
                    1
                }
            };
        }
    };
    match done {
        Ok(()) => 0,
        Err(why) => {
            tell(&why);
            1
        }
    }
}

/// Does it here, or in a second program that Windows gives the rights of an administrator. That one
/// tells the person itself what went wrong.
fn as_admin(word: &str, act: fn() -> Result<(), String>) -> Result<(), String> {
    if is_admin() {
        return act();
    }
    let started = start_as_admin(&[word.as_ref()])?;
    match started.wait() {
        Ok(0) => Ok(()),
        _ => std::process::exit(1),
    }
}

fn update(path: &Path) -> Result<(), String> {
    // Read once: what is checked is what is used, whatever becomes of the file.
    let file = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    install::update(&file)
}

/// Talks to the installed Bloodshare.
struct Talk {
    line: Line,
    words: mpsc::Receiver<Word>,
    until: Instant,
}

impl Talk {
    fn new() -> Result<Self, String> {
        let (send, words) = mpsc::channel();
        let until = Instant::now() + Duration::from_secs(15);
        let line = Line::open(PIPE, true, None, move |w| send.send(w).is_ok());
        Ok(Self { line, words, until })
    }

    fn next(&self) -> Result<News, String> {
        loop {
            let left = self.until.saturating_duration_since(Instant::now());
            match self.words.recv_timeout(left) {
                Ok(Word::News(n)) => return Ok(n),
                Ok(_) => {}
                Err(_) => return Err("The installed Bloodshare does not answer.".into()),
            }
        }
    }
}

fn id() -> Result<String, String> {
    if !is_running() {
        let store = Store::open().map_err(|e| e.to_string())?;
        return store
            .id()
            .ok_or_else(|| "This computer has no ID yet. Set a server first.".into());
    }
    let talk = Talk::new()?;
    let mut why = String::from("This computer has no server, so it has no ID.");
    loop {
        match talk.next() {
            Ok(News::Hello(h)) if h.server.is_none() => return Err(why),
            Ok(News::Server(Ok(id))) => return Ok(id.to_string()),
            Ok(News::Server(Err(e))) => why = e,
            Ok(_) => {}
            Err(_) => return Err(why),
        }
    }
}

/// From the input and not from the command line, which every program here can read.
fn set_password() -> Result<String, String> {
    if !is_running() {
        return Err("Install Bloodshare first: bloodshare --install".into());
    }
    // The console does not wait for a program with windows, so what is typed would show there and
    // could be taken for a command.
    if std::io::stdin().is_terminal() {
        return Err("Pipe the password in, such as: type FILE | bloodshare --set-password".into());
    }
    let mut password = String::new();
    std::io::stdin()
        .read_line(&mut password)
        .map_err(|e| e.to_string())?;
    let password = password.trim_end_matches(['\r', '\n']);
    let talk = Talk::new()?;
    let mut said = false;
    loop {
        match talk.next()? {
            News::Hello(h) if !h.admin => return Err("Run this as an administrator.".into()),
            News::Hello(_) if said => return Ok("The password is set.".into()),
            News::Hello(mut h) => {
                let old = h.access.unattended.take();
                let may = old.as_ref().map_or(Permissions::CONTROL, |u| u.permissions);
                let mut new = Unattended::new(password, may)?;
                new.two_factor = old.and_then(|u| u.two_factor);
                h.access.unattended = Some(new);
                talk.line.say(&Order::SetAccess(h.access));
                said = true;
            }
            News::Notice(why) => return Err(why),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_become_commands_and_unknown_ones_are_refused() {
        let read = |line: &str| parse(line.split_whitespace().map(OsString::from));
        let window = |t: Option<&str>| {
            Some(Command::Window {
                target: t.map(str::to_owned),
                page: Place::Gate,
            })
        };
        assert_eq!(read(""), window(None));
        assert_eq!(read("123 456 789"), window(Some("123 456 789")));
        for (word, page) in [(SETTINGS, Place::Wards), (SERVER, Place::Keep)] {
            let target = None;
            assert_eq!(read(word), Some(Command::Window { target, page }));
        }
        assert_eq!(read("--id"), Some(Command::Id));
        assert_eq!(read("--agent 7"), Some(Command::Agent(7)));
        assert_eq!(read("--agent x"), None);
        for wrong in ["--idd", "--id now", "--update", "--set-password secret"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
