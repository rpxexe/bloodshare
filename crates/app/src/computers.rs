//! The other computers: those with a name of ours, those we were at lately, and those that are in
//! this network now.

use crate::store::Contact;
use crate::theme::{META, NAME, SECOND, button, card, heading, look, sign_button, small, turning};
use crate::view::line;
use crate::{Event, PORT, State, address};
use bloodlust_art::widgets::{self, Field, Kind, between, chosen};
use bloodlust_art::{Sign, Thing, object};
use bloodshare_session::{Nearby, Target, Who, look_around};
use bloodshare_wire::{Alias, DeviceId};
use rune::{El, TextEdit, col, row};
use std::time::{SystemTime, UNIX_EPOCH};

/// From so many computers on there is a field to search them.
const MANY: usize = 6;

/// How many computers without a name are remembered.
const RECENT: usize = 10;

#[derive(Default)]
pub(crate) struct Computers {
    pub(crate) list: Vec<Contact>,
    /// The computer that is given a name, and the name.
    naming: Option<(String, TextEdit)>,
    searching: bool,
    /// Only computers with these letters are shown.
    filter: TextEdit,
    found: Option<Vec<Nearby>>,
}

pub(crate) fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// The newest first, and of those without a name only the newest.
fn tidy(list: &mut Vec<Contact>) {
    list.sort_by_key(|c| std::cmp::Reverse(c.last));
    let mut unnamed = 0;
    list.retain(|c| {
        unnamed += usize::from(c.name.is_empty());
        !c.name.is_empty() || unnamed <= RECENT
    });
}

fn ago(seconds: u64) -> String {
    let (n, unit) = match seconds {
        0..60 => return "just now".into(),
        60..3600 => (seconds / 60, "minute"),
        3600..86_400 => (seconds / 3600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {unit}{s} ago")
}

impl State {
    fn change_computers(&mut self, change: impl FnOnce(&mut Vec<Contact>)) {
        let mut list = self.computers.list.clone();
        change(&mut list);
        tidy(&mut list);
        let saved = self.own.as_ref().map(|o| o.store.set_contacts(&list));
        match saved {
            Some(Err(e)) => self.notice = format!("The list of computers cannot be saved: {e}"),
            _ => self.computers.list = list,
        }
    }

    /// A session with this computer has opened.
    pub(crate) fn was_at(&mut self, computer: String) {
        self.change_computers(|list| {
            let old = list.iter().position(|c| c.computer == computer);
            let name = old.map(|i| list.remove(i).name).unwrap_or_default();
            let last = now();
            list.push(Contact {
                computer,
                last,
                name,
            });
        });
    }

    /// The way to a computer in the list. `None` for one that another server knows.
    pub(crate) fn target_of(&self, computer: &str) -> Option<Target> {
        if let Some(a) = address(computer) {
            return Some(Target::Address(a));
        }
        let (who, host) = computer.split_once('@')?;
        let server = &self.server.as_ref().filter(|s| s.address.host == host)?;
        let id = DeviceId::parse(who).map(Who::Id);
        let who = id.or_else(|| Alias::parse(who).map(Who::Alias))?;
        Some(Target::Server(server.address.clone(), who))
    }

    pub(crate) fn named(&self, name: &str) -> Option<&Contact> {
        let name = name.trim().to_lowercase();
        let mut all = self.computers.list.iter();
        all.find(|c| !name.is_empty() && c.name.to_lowercase() == name)
    }

    fn go_to(&mut self, computer: &str) {
        match self.target_of(computer) {
            Some(target) => self.connect_to(target, None),
            None => self.notice = "That computer is at a server that is not set here now.".into(),
        }
    }

    fn save_name(&mut self) {
        let Some((computer, edit)) = self.computers.naming.take() else {
            return;
        };
        // It is one line in a file.
        let name: String = edit.text.chars().filter(|c| !c.is_control()).collect();
        let name: String = name.trim().chars().take(64).collect();
        self.change_computers(|list| {
            if let Some(c) = list.iter_mut().find(|c| c.computer == computer) {
                c.name = name;
            }
        });
    }

    fn look_for_computers(&mut self) {
        let Some(wake) = self.wake.clone() else {
            return;
        };
        self.computers.searching = true;
        let (send, own) = (self.events.0.clone(), self.key());
        std::thread::spawn(move || {
            let found = look_around(PORT, own).map_err(|e| e.to_string());
            send.send(Event::Nearby(found)).ok();
            wake();
        });
    }

    pub(crate) fn hear_nearby(&mut self, found: Result<Vec<Nearby>, String>) {
        self.computers.searching = false;
        match found {
            Ok(all) => self.computers.found = Some(all),
            Err(e) => self.notice = format!("This network cannot be searched: {e}"),
        }
    }
}

/// How a computer in the list is called when it has no name.
fn shown(computer: &str) -> String {
    let (who, host) = computer.split_once('@').unwrap_or((computer, ""));
    let who = DeviceId::parse(who).map_or_else(|| who.to_owned(), |id| id.to_string());
    if host.is_empty() {
        let usual = format!(":{PORT}");
        return who.strip_suffix(&usual).unwrap_or(&who).to_owned();
    }
    who
}

impl Computers {
    /// Those that the person searches for.
    fn shown(&self) -> impl Iterator<Item = &Contact> {
        let wanted = if self.list.len() < MANY {
            String::new()
        } else {
            self.filter.text.trim().to_lowercase()
        };
        self.list.iter().filter(move |c| {
            let place = shown(&c.computer);
            [&c.name, &c.computer, &place]
                .iter()
                .any(|t| t.to_lowercase().contains(&wanted))
        })
    }
}

fn contact(s: &State, c: &Contact) -> El {
    let look = &look();
    let when = ago(now().saturating_sub(c.last));
    let place = shown(&c.computer);
    let title = if c.name.is_empty() { &place } else { &c.name };
    let mut about = when;
    if !c.name.is_empty() {
        about = format!("{place}, {about}");
    }
    let all = row()
        .key(c.computer.clone())
        .w_full()
        .h(68.0)
        .px(12.0)
        .gap(12.0)
        .center_y();
    if let Some((_, edit)) = s.computers.naming.as_ref().filter(|n| n.0 == c.computer) {
        let words = "Name for this computer";
        return all
            .child(
                Field::new(look, "name", edit, words)
                    .placeholder(words)
                    .sign(Sign::Edit)
                    .el(|input| {
                        input
                            .on_edit_opt(|s: &mut State| {
                                s.computers.naming.as_mut().map(|n| &mut n.1)
                            })
                            .on_submit(|s: &mut State, _| s.save_name())
                    })
                    .w(0.0)
                    .grow(1.0),
            )
            .child(button("no-name", "Cancel", Kind::Plain, |s: &mut State| {
                s.computers.naming = None
            }))
            .child(button("save-name", "Save", Kind::Second, State::save_name));
    }
    let (go, name, gone) = (c.computer.clone(), c.clone(), c.computer.clone());
    let theme = &look.theme;
    let words = col()
        .w(0.0)
        .grow(1.0)
        .child(widgets::line(title.clone(), NAME, theme.title).help_when_truncated(title.clone()))
        .child(widgets::line(about, SECOND, theme.ink_soft));
    let all = chosen(look, all, false)
        .child(object(look, Thing::Press, 48.0))
        .child(words)
        .child(sign_button(
            "name-it",
            Sign::Edit,
            format!("Rename {title}"),
            move |s: &mut State| {
                let edit = TextEdit::new(name.name.clone());
                s.computers.naming = Some((name.computer.clone(), edit));
            },
        ))
        .child(sign_button(
            "forget",
            Sign::Trash,
            format!("Remove {title}"),
            move |s: &mut State| {
                s.change_computers(|list| list.retain(|c| c.computer != gone));
            },
        ))
        .child(
            small("go", Sign::Link, "Connect", false, move |s: &mut State| {
                s.go_to(&go);
            })
            .label(format!("Connect to {title}")),
        );
    look.motion.row(all)
}

pub(crate) fn computers(s: &State) -> El {
    let look = &look();
    let c = &s.computers;
    let mut card = card()
        .w_full()
        .child(heading("Computers"))
        .child(if c.searching {
            turning("Searching this network".into())
        } else {
            row().child(small(
                "search",
                Sign::Search,
                "Search this network",
                false,
                State::look_for_computers,
            ))
        });
    if let Some(found) = &c.found {
        if found.is_empty() {
            card = card.child(line("No other computer answered in this network.".into()));
        }
        for n in found {
            let to = n.address;
            // The key in the answer is only a claim, so it is not taken as the one to expect.
            let go = small("go", Sign::Link, "Connect", true, move |s: &mut State| {
                s.connect_to(Target::Address(to), None);
            });
            card = card.child(
                row()
                    .key(format!("near-{to}"))
                    .w_full()
                    .gap(12.0)
                    .center_y()
                    .child(
                        line(format!("{}, in this network at {}", n.name, to.ip()))
                            .w(0.0)
                            .grow(1.0),
                    )
                    .child(go.label(format!("Connect to {}", n.name))),
            );
        }
    }
    if c.list.is_empty() {
        return card.child(line(
            "Computers you connect to are listed here. Give one a name to keep it.".into(),
        ));
    }
    if c.list.len() >= MANY {
        card = card.child(
            Field::new(look, "filter", &c.filter, "Search your computers")
                .placeholder("Search")
                .sign(Sign::Search)
                .clear(|s: &mut State, _| s.computers.filter = TextEdit::default())
                .el(|input| input.on_edit(|s: &mut State| &mut s.computers.filter))
                .w_full(),
        );
    }
    let mut rows = col().key("contacts").w_full().growth(look.motion.rows());
    let mut none = true;
    for c in c.shown() {
        none = false;
        rows = rows.child(contact(s, c));
    }
    card.child(between(look))
        .child(rows)
        .children(none.then(|| {
            widgets::line(
                "None of them is called like that.",
                META,
                look.theme.ink_soft,
            )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_computers_stay_and_of_the_others_only_the_newest() {
        let contact = |i: u64, name: &str| Contact {
            computer: i.to_string(),
            last: i,
            name: name.into(),
        };
        let mut list: Vec<_> = (1..=20).map(|i| contact(i, "")).collect();
        list.push(contact(0, "Mother"));
        tidy(&mut list);
        assert_eq!(list.len(), RECENT + 1);
        assert_eq!((list[0].last, &*list[RECENT].name), (20, "Mother"));
    }

    #[test]
    fn a_long_list_can_be_searched_by_name_and_by_id() {
        let mut all = Computers::default();
        for i in 0..MANY as u64 {
            all.list.push(Contact {
                computer: format!("12345678{i}@desk:1"),
                last: i,
                name: if i == 2 { "Mother" } else { "" }.into(),
            });
        }
        let mut found = |words: &str| {
            all.filter = TextEdit::new(words);
            all.shown().count()
        };
        assert_eq!(found(""), MANY);
        assert_eq!((found("moth"), found("456 783"), found("x")), (1, 1, 0));
    }

    #[test]
    fn times_and_places_are_short() {
        for (s, words) in [
            (5, "just now"),
            (60, "1 minute ago"),
            (7200, "2 hours ago"),
            (90_000, "1 day ago"),
        ] {
            assert_eq!(ago(s), words);
        }
        assert_eq!(shown("10.0.0.1:47820"), "10.0.0.1");
        assert_eq!(shown("10.0.0.1:9"), "10.0.0.1:9");
        assert_eq!(shown("123456789@desk:1"), "123 456 789");
        assert_eq!(shown("front-desk@desk:1"), "front-desk");
    }
}
