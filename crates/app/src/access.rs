//! The page on who may come in: unattended access, two-factor, and the list of computers.

use crate::State;
use crate::tools::{KINDS, toggles};
use crate::view::{
    BODY, HEAD, TITLE, button, card, field, ink, line, red, secret_field, sunk, urgent,
};
use bloodshare_session::{Access, Listed, MIN_PASSWORD, TwoFactor, Unattended};
use bloodshare_wire::Permissions;
use rune::{El, SecretInput, TextEdit, col, row, text};
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Page {
    pub(crate) open: bool,
    /// The file is there and cannot be read. Nothing is changed then, to keep what is in it.
    pub(crate) unreadable: bool,
    password: SecretInput,
    again: SecretInput,
    /// What the new password shall allow.
    permissions: Permissions,
    /// Shown to the person, and not in force before a code confirmed it.
    setup: Option<TwoFactor>,
    code: TextEdit,
}

impl State {
    /// In force once it is saved, and not at all when it cannot be saved.
    pub(crate) fn change_access(&mut self, change: impl FnOnce(&mut Access)) -> bool {
        let Some(own) = &self.own else { return false };
        if !self.may_set() {
            self.notice = "Only an administrator can change this.".into();
            return false;
        }
        if self.page.unreadable {
            self.notice = "Nothing was changed: the access settings cannot be read.".into();
            return false;
        }
        let mut access = self.access.clone();
        change(&mut access);
        // The installed Bloodshare saves them itself.
        if !self.is_installed()
            && let Err(e) = own.store.set_access(&access)
        {
            self.notice = format!("The access settings cannot be saved: {e}");
            return false;
        }
        if let Some(h) = &self.desk {
            h.set_access(access.clone());
        }
        self.access = access;
        self.notice.clear();
        true
    }

    fn turn_on(&mut self) {
        if !self.page.password.ct_eq(&self.page.again) {
            self.notice = "The two passwords differ.".into();
            return;
        }
        let permissions = self.page.permissions;
        let new = self
            .page
            .password
            .expose_secret(|p| Unattended::new(p, permissions));
        match new {
            Ok(u) => {
                if self.change_access(|a| a.unattended = Some(u)) {
                    self.page.password.clear();
                    self.page.again.clear();
                }
            }
            Err(why) => self.notice = why,
        }
    }

    fn turn_off(&mut self) {
        self.page.setup = None;
        self.change_access(|a| a.unattended = None);
    }

    fn set_two_factor(&mut self, two_factor: Option<TwoFactor>) -> bool {
        self.change_access(|a| {
            if let Some(u) = &mut a.unattended {
                u.two_factor = two_factor;
            }
        })
    }

    fn start_two_factor(&mut self) {
        match TwoFactor::new() {
            Ok(t) => self.page.setup = Some(t),
            Err(e) => self.notice = format!("No secret could be made: {e}"),
        }
    }

    fn confirm_two_factor(&mut self) {
        let right = |t: &TwoFactor| t.confirm(&self.page.code.text);
        if !self.page.setup.as_ref().is_some_and(right) {
            self.notice =
                "That code is not right. Check that the clocks of both devices are right.".into();
            return;
        }
        let setup = self.page.setup.clone();
        if self.set_two_factor(setup) {
            self.page.setup = None;
            self.page.code = TextEdit::default();
        }
    }
}

pub(crate) fn page(s: &State) -> El {
    let page = col().w_full().padding(32.0).gap(20.0).child(
        row()
            .w_full()
            .center_y()
            .child(
                text("Who may come in")
                    .font(TITLE)
                    .color(ink())
                    .w(0.0)
                    .grow(1.0),
            )
            .child(button("back", "Back", sunk(), |s| {
                // A half-typed password does not stay behind.
                s.page = Page {
                    unreadable: s.page.unreadable,
                    ..Page::default()
                };
                s.notice.clear();
            })),
    );
    let mut page = urgent(s, page);
    if !s.may_set() {
        return page.child(
            card()
                .w_full()
                .child(head(
                    "These settings are for everyone who uses this computer",
                ))
                .child(line(
                    "Bloodshare is installed here, so only an administrator can see and change \
                     who may come in."
                        .into(),
                ))
                .child(row().child(button(
                    "become-admin",
                    "Continue as administrator",
                    red(),
                    State::become_admin,
                ))),
        );
    }
    if !s.page.unreadable {
        page = page.child(unattended(s));
        if let Some(u) = &s.access.unattended {
            page = page.child(two_factor(s, u));
        }
        page = page.child(list(s)).child(nearby(s));
    }
    page
}

fn head(words: &'static str) -> El {
    text(words).font(HEAD).color(ink())
}

/// What a guest may do besides seeing the screen, in words.
fn profile(p: Permissions) -> String {
    let names: Vec<_> = KINDS.iter().filter(|k| (k.2)(p)).map(|k| k.1).collect();
    if names.is_empty() {
        return "Look only".into();
    }
    names.join(", ")
}

fn unattended(s: &State) -> El {
    let card = card()
        .w_full()
        .child(head("Password for when nobody is here"));
    if let Some(u) = &s.access.unattended {
        return card
            .child(line(format!(
                "On, for: {}. Whoever has the password gets in without being accepted.",
                profile(u.permissions)
            )))
            .child(
                row()
                    .gap(12.0)
                    .child(button("off", "Turn off", sunk(), State::turn_off)),
            );
    }
    card.child(line(format!(
        "Off. With a password of at least {MIN_PASSWORD} characters, you can open this computer \
         from elsewhere while {}.",
        if s.is_installed() {
            "it is on"
        } else {
            "Bloodshare runs here"
        }
    )))
    .child(
        secret_field(&s.page.password, "New password", "New password")
            .key("password")
            .on_secret_edit(|s: &mut State| &mut s.page.password),
    )
    .child(
        secret_field(&s.page.again, "New password again", "The same again")
            .key("again")
            .on_secret_edit(|s: &mut State| &mut s.page.again)
            .on_submit(|s: &mut State, _| s.turn_on()),
    )
    .child(line(
        "Whoever has it sees the screen. What else may they use?".into(),
    ))
    .child(toggles("new", s.page.permissions, |s, p| {
        s.page.permissions = p;
    }))
    .child(row().child(button("on", "Turn on", red(), State::turn_on)))
}

fn two_factor(s: &State, u: &Unattended) -> El {
    let card = card().w_full().child(head("Code from your phone"));
    if u.two_factor.is_some() {
        return card
            .child(line(
                "On. The password opens only together with a code from the authenticator app."
                    .into(),
            ))
            .child(
                row().child(button("2fa-off", "Turn off the code", sunk(), |s| {
                    s.set_two_factor(None);
                })),
            );
    }
    let Some(setup) = &s.page.setup else {
        return card
            .child(line(
                "Off. With it, a stolen password alone does not open this computer.".into(),
            ))
            .child(row().child(button("2fa-on", "Set up", sunk(), State::start_two_factor)));
    };
    card.child(line(
        "Add an account to your authenticator app by hand, based on time, with this key:".into(),
    ))
    .child(
        text(setup.text())
            .key("2fa-key")
            .font(BODY)
            .color(ink())
            .w_full()
            .wrap(),
    )
    .child(
        row().child(button("2fa-copy", "Copy the key", sunk(), |_| {}).on_press(
            |s: &mut State, tx: &mut rune::Tx| {
                if let Some(t) = &s.page.setup {
                    tx.copy_secret(t.text(), Duration::from_secs(60));
                }
            },
        )),
    )
    .child(line("Then type the code that it shows:".into()))
    .child(
        field(&s.page.code, "Code to confirm", "Six digits")
            .key("2fa-code")
            .w_full()
            .on_edit(|s: &mut State| &mut s.page.code)
            .on_submit(|s: &mut State, _| s.confirm_two_factor()),
    )
    .child(
        row()
            .gap(12.0)
            .child(button(
                "2fa-confirm",
                "Confirm",
                red(),
                State::confirm_two_factor,
            ))
            .child(button("2fa-cancel", "Cancel", sunk(), |s| {
                s.page.setup = None
            })),
    )
}

fn list(s: &State) -> El {
    let only = s.access.only_listed;
    let nobody = !s.access.list.iter().any(|l| !l.blocked);
    let mut card = card()
        .w_full()
        .child(head("Computers on the list"))
        .child(line(
            match (only, nobody) {
                (true, true) => {
                    "Only computers on the list may connect, and none is allowed, so nobody can."
                }
                (true, false) => "Only the computers allowed here may connect.",
                (false, _) => "Any computer may ask to connect, except the blocked ones.",
            }
            .into(),
        ))
        .child(row().child(button(
            "only",
            if only {
                "Let any computer ask"
            } else {
                "Allow only the list"
            },
            sunk(),
            |s| {
                s.change_access(|a| a.only_listed = !a.only_listed);
            },
        )));
    if s.access.list.is_empty() {
        card = card.child(line(
            "The list is empty. Add a computer while it is connected, or block it when it asks."
                .into(),
        ));
    }
    for l in &s.access.list {
        card = card.child(entry(l));
    }
    card
}

fn nearby(s: &State) -> El {
    let hidden = s.access.hidden;
    let (words, turn) = if hidden {
        ("Computers in this network do not find this one.", "Show it")
    } else {
        (
            "Computers in this network that search for others see the name of this one. They still \
             have to ask to come in.",
            "Hide it",
        )
    };
    card()
        .w_full()
        .child(head("In this network"))
        .child(line(words.into()))
        .child(row().child(button("hidden", turn, sunk(), |s| {
            s.change_access(|a| a.hidden = !a.hidden);
        })))
}

fn entry(l: &Listed) -> El {
    let (key, name, blocked) = (l.key, l.name.clone(), l.blocked);
    let state = if blocked { "Blocked" } else { "Allowed" };
    let turn = if blocked { "Allow" } else { "Block" };
    row()
        .key(key.hex())
        .w_full()
        .gap(12.0)
        .center_y()
        .child(line(format!("{state}: {name}. Key {key}")).w(0.0).grow(1.0))
        .child(
            button("turn", turn, sunk(), {
                let name = name.clone();
                move |s| {
                    s.change_access(|a| a.put(key, name.clone(), !blocked));
                }
            })
            .label(format!("{turn} {name}")),
        )
        .child(
            button("remove", "Remove", sunk(), move |s| {
                s.change_access(|a| a.list.retain(|l| l.key != key));
            })
            .label(format!("Remove {name}")),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Own, store::Store, view::view};
    use bloodshare_wire::Identity;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use std::sync::Arc;

    fn write(rt: &mut Runtime<State>, words: &str, y: f32) {
        rt.pointer_down(300.0, y);
        rt.pointer_up(300.0, y);
        rt.frame(0.1);
        for c in words.chars() {
            let key = Key::Text(c.to_string());
            let mods = Mods::default();
            rt.key(KeyEvent { key, mods });
            rt.frame(0.1);
        }
    }

    #[test]
    fn a_password_typed_twice_turns_access_on_and_is_saved() {
        let folder = std::env::temp_dir().join(format!("bloodshare-page-{}", std::process::id()));
        let own = Own {
            store: Store::at(folder.clone()).unwrap(),
            me: Arc::new(Identity::generate().unwrap()),
        };
        let mut state = State::new(Some(own), String::new());
        state.page.open = true;
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut rt = Runtime::new(state, view, (960.0, 600.0), env);
        rt.frame(0.0);
        // Where the two fields are on the page.
        write(&mut rt, "correct horse", 199.0);
        write(&mut rt, "correct hors", 255.0);
        assert!(
            rt.state
                .page
                .password
                .expose_secret(|p| p == "correct horse")
        );
        rt.state.turn_on();
        assert!(rt.state.access.unattended.is_none(), "they differ");
        write(&mut rt, "e", 255.0);
        rt.state.turn_on();
        assert_eq!(rt.state.notice, "");
        assert!(rt.state.access.unattended.is_some());
        assert!(rt.state.page.password.expose_secret(str::is_empty));
        let own = rt.state.own.as_ref().unwrap();
        assert!(own.store.access().unwrap().unattended.is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
