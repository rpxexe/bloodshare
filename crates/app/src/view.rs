//! What the window shows. How it looks is in `theme.rs`.

use crate::computers::computers;
use crate::install::VERSION;
use crate::store::{Looks, SIZES};
use crate::theme::{
    self, BODY, HEADING, Light, META, NAME, NUMBER, button, card, heading, ink, look, sign_button,
    soft, turning,
};
use crate::tools::{Side, guest_bar, guest_chat, panel_of, session_bar};
use crate::{Looking, Place, State, access, label};
use bloodlust_art::widgets::{
    self, Dialog, Field, Item, Kind, Segment, Tone, below, beside, dark, foot_item, page_head,
    rail_item, scrolling, segments, setting, stepper, swatch, switch, toast, uncut,
};
use bloodlust_art::{Breadth, FOOT, Look, Palette, SIDE, Sign, backdrop, frame, space};
use bloodshare_wire::{Button, Message, Permissions};
use rune::{
    Cx, Drag, El, Phase, PointerButton, SurfaceFit, Transition, Tx, WheelEvent, col, el, row, text,
};
use std::sync::atomic::Ordering;

pub(crate) fn view(s: &State, cx: &mut Cx<State>) -> El {
    // What is copied here goes to the other computer only once its window is in front.
    s.front.store(cx.window_focused(), Ordering::Relaxed);
    let zoom = theme::set(cx, Some(&s.looks));
    cx.press_on_return();
    let look = &look();
    let open = s.looking.as_ref().filter(|l| l.open.is_some());
    let narrow = look.breadth() == Breadth::Narrow;
    // A session gets all the room there is.
    let framed = open.is_none() && !narrow && !cx.is_maximized();
    let [side, foot] = if framed { [SIDE, FOOT] } else { [0.0, 0.0] };
    let system = cx.chrome_insets();
    let buttons = [system.leading / zoom, system.trailing / zoom];
    let all = col()
        .key("window")
        .w_full()
        .h_full()
        .child(backdrop(look))
        .child(theme::handle(cx, zoom))
        .children(s.guest.as_ref().map(|g| {
            let bar = guest_bar(s, g).w(0.0).grow(1.0);
            row()
                .key("guest")
                .w_full()
                .shrink_by(0.0)
                .px(side)
                .child(bar)
        }));
    let all = match open {
        Some(l) => all.child(session(l)),
        None => all
            .child(
                row()
                    .key("pages")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .px(side)
                    .pb(foot)
                    .children((!narrow).then(|| rail(s, look)))
                    .child(open_page(s, look)),
            )
            .children(narrow.then(|| foot_rail(s, look))),
    };
    let all = all.child(frame(look, "Bloodshare", framed, buttons).key("frame"));
    if open.is_some() {
        return all;
    }
    let asks = dialog(s, look);
    all.children(notice(s, look))
        .child(dark(look, "dark", asks.is_some()))
        .children(asks)
}

/// The page that is open.
fn open_page(s: &State, look: &Look) -> El {
    let (key, page) = match s.page.place {
        Place::Gate => ("gate", gate(s)),
        Place::Wards => ("wards", access::page(s)),
        Place::Keep => ("keep", keep(s)),
    };
    let page = scrolling(col().w_full().h_full().child(page));
    look.motion.page(page.key(key).grow(1.0).w(0.0).h_full())
}

/// Where one can go in this window: its name, the plain word for it, and its sign.
pub(crate) const PLACES: [(Place, &str, &str, Sign); 3] = [
    (Place::Gate, "The Gate", "Connect", Sign::Link),
    (Place::Wards, "The Wards", "Who may come in", Sign::Shield),
    (Place::Keep, "The Keep", "Settings", Sign::Sanctum),
];

/// The name of a place and the plain word for it, which may be the name itself.
fn names(s: &State, name: &'static str, plain: &'static str) -> [&'static str; 2] {
    if s.looks.plain {
        [plain, ""]
    } else {
        [name, plain]
    }
}

fn places(s: &State, make: impl Fn(&str, Item<'_>) -> El) -> Vec<El> {
    let list = s.access.list.len();
    let listed = if list == 0 {
        String::new()
    } else {
        list.to_string()
    };
    let all = PLACES.iter().map(|&(place, name, plain, sign)| {
        let [shown, plain] = names(s, name, plain);
        let item = Item {
            sign,
            name: shown,
            plain,
            count: if place == Place::Wards { &listed } else { "" },
            on: s.page.place == place,
        };
        make(name, item).on_press(move |s: &mut State| s.go(place))
    });
    all.collect()
}

/// The way through the window, and at its foot whether others can reach this computer.
fn rail(s: &State, look: &Look) -> El {
    let open = look.width >= 900.0 && look.height >= 480.0;
    let places = below(space::TIGHT)
        .key("ways")
        .role("tablist")
        .label("Places")
        .focus_group()
        .children(places(s, |key, item| rail_item(look, key, item, open)));
    let rail = col()
        .key("rail")
        .w(if open { space::RAIL } else { space::RAIL_SLIM })
        .h_full()
        .shrink_by(0.0)
        .px(if open { space::WIDE } else { space::SNUG })
        .py(space::WIDE)
        .child(places);
    if !open {
        return rail;
    }
    let (state, about) = match &s.server {
        None => ("No server", "Reached in this network only"),
        Some(server) if server.id.is_ok() => ("Connected", server.address.host.as_str()),
        Some(server) => ("Not connected", server.address.host.as_str()),
    };
    let theme = &look.theme;
    rail.child(el().grow(1.0))
        .child(heading("Server"))
        .child(widgets::line(state, NAME, theme.ink).mt(space::SNUG))
        .child(widgets::line(about, META, theme.ink_soft).help_when_truncated(about))
}

/// The same at the foot of a narrow window.
fn foot_rail(s: &State, look: &Look) -> El {
    row()
        .key("foot")
        .w_full()
        .shrink_by(0.0)
        .fill(look.theme.vault)
        .role("tablist")
        .label("Places")
        .focus_group()
        .children(places(s, |key, item| foot_item(look, key, item)))
}

pub(crate) fn bar() -> El {
    row()
        .w_full()
        .shrink_by(0.0)
        .px(16.0)
        .py(6.0)
        .gap(10.0)
        .center_y()
        .fill(look().theme.vault)
}

/// A page, with its name at the top unless it is the first one.
pub(crate) fn page(s: &State, look: &Look) -> El {
    let margin = if look.breadth() == Breadth::Narrow {
        space::GAP
    } else {
        space::ROOM
    };
    let page = col().w_full().px(margin).py(space::ROOM).gap(space::ROOM);
    let here = PLACES.iter().find(|p| p.0 == s.page.place);
    page.children(
        here.filter(|p| p.0 != Place::Gate)
            .map(|&(_, name, plain, _)| {
                let [name, plain] = names(s, name, plain);
                page_head(look, name, plain, [])
            }),
    )
}

impl State {
    pub(crate) fn light(&self) -> Light {
        match (&self.guest, &self.request) {
            (Some(_), _) => Light::Lit,
            (None, Some(_)) => Light::Stirs,
            _ if self.server.as_ref().is_some_and(|s| s.id.is_ok()) => Light::Ready,
            _ => Light::Dark,
        }
    }

    fn change_looks(&mut self, change: impl FnOnce(&mut Looks)) {
        change(&mut self.looks);
        let saved = self.own.as_ref().map(|o| o.store.set_looks(&self.looks));
        if let Some(Err(e)) = saved {
            self.notice = format!("The looks cannot be saved: {e}");
        }
    }
}

fn gate(s: &State) -> El {
    let look = &look();
    let narrow = look.breadth() == Breadth::Narrow;
    let id = s.server.as_ref().and_then(|s| s.id.as_ref().ok());
    let figures = if narrow {
        bloodlust_art::type_::NUMBER
    } else {
        NUMBER
    };
    let big = |words: String| text(words).font(figures).color(look.theme.title);
    let mut own = col().w(0.0).grow(1.0).gap(space::TIGHT).child(uncut(
        "This computer",
        bloodlust_art::type_::SECTION,
        look.theme.ink_soft,
    ));
    own = match (id, &s.address) {
        (Some(id), Ok(a)) => own
            .child(big(id.to_string()))
            .child(line(format!("In this network also {a}"))),
        (Some(id), Err(_)) => own.child(big(id.to_string())),
        (None, Ok(a)) => own.child(big(a.to_string())),
        (None, Err(why)) => own.child(line(why.clone())),
    };
    if let (Some(alias), Some(_)) = (&s.alias, id) {
        own = own.child(line(format!("At this server also {alias}")));
    }
    own = own.child(line(match &s.guest {
        Some(g) => format!("{} is connected", g.name),
        None => "Nobody is connected".into(),
    }));
    if let Some(key) = s.key() {
        own = own.child(widgets::words(
            format!("Key {key}"),
            META,
            look.theme.ink_faint,
        ));
    }
    let size = if narrow {
        space::FAMILIAR
    } else {
        space::HEART
    };
    let mut page = page(s, look).child(
        row()
            .w_full()
            .gap(space::ROOM)
            .center_y()
            .child(theme::orb(s.light(), size))
            .child(own),
    );
    if let Some(v) = s.newer.filter(|_| s.looking.is_none()) {
        let words = format!("Version {v} of Bloodshare is there. This one is {VERSION}.");
        page = page.child(
            card()
                .key("newer")
                .w_full()
                .child(line(words))
                .child(row().child(placing(s, "update", "Get it", State::update))),
        );
    }
    if let Some(g) = s.guest.as_ref().filter(|g| g.chat.open) {
        page = page.child(guest_chat(g));
    }
    page = page.child(other(s));
    page.children(s.own.is_some().then(|| computers(s)))
}

fn keep(s: &State) -> El {
    let look = &look();
    let page = page(s, look);
    if s.own.is_none() {
        return page;
    }
    page.child(server(s, s.may_set()))
        .children((!s.is_installed()).then(|| installing(s)))
        .child(looks(s, look))
}

/// How the window looks and moves.
fn looks(s: &State, look: &Look) -> El {
    const MOTIONS: [(&str, &str); 3] = [("full", "Full"), ("calm", "Calm"), ("none", "None")];
    let now = &s.looks;
    let themes = Palette::ALL.map(|palette| {
        let on = now.theme == palette.key();
        swatch(look, &format!("theme-{}", palette.key()), palette, on).on_press(
            move |s: &mut State| s.change_looks(|l| palette.key().clone_into(&mut l.theme)),
        )
    });
    let system = now.theme == "system";
    let next = if system {
        Palette::Sanguine.key()
    } else {
        "system"
    };
    let follow = switch(look, "theme-system", "Follow the system", system)
        .on_press(move |s: &mut State| s.change_looks(|l| next.clone_into(&mut l.theme)));
    let motion = segments(
        look,
        "motion",
        "Motion",
        &MOTIONS.map(|m| Segment::words(m.1)),
        MOTIONS
            .iter()
            .position(|m| m.0 == now.motion)
            .unwrap_or_default(),
        |s: &mut State, at, _: &mut Tx| {
            s.change_looks(|l| MOTIONS[at].0.clone_into(&mut l.motion));
        },
    );
    let at = SIZES.iter().position(|z| *z == now.size).unwrap_or(2) as u32;
    let size = stepper(
        look,
        "size",
        "Interface size",
        at,
        &format!("{} %", now.size),
        [0, SIZES.len() as u32 - 1],
        |s: &mut State, at, _: &mut Tx| s.change_looks(|l| l.size = SIZES[at as usize]),
    );
    let plain = switch(look, "plain", "Plain words", now.plain)
        .on_press(|s: &mut State| s.change_looks(|l| l.plain = !l.plain));
    card()
        .key("looks")
        .w_full()
        .child(heading("Looks"))
        .child(
            row()
                .role("radiogroup")
                .label("Theme")
                .w_full()
                .flex_wrap()
                .gap(space::GAP)
                .children(themes),
        )
        .child(setting(
            look,
            "Follow the system",
            "Sanguine when it is dark, Daywalker when it is light.",
            follow,
        ))
        .child(setting(
            look,
            "Motion",
            "Calm only fades. None switches at once.",
            motion,
        ))
        .child(setting(look, "Interface size", "", size))
        .child(setting(
            look,
            "Plain words",
            "Connect, Who may come in and Settings in place of our own names.",
            plain,
        ))
}

/// A button for something that puts a program in its place.
fn placing(s: &State, key: &str, words: &str, act: fn(&mut State)) -> El {
    if s.placing {
        return turning("This takes a moment. Windows may ask you to allow it.".into());
    }
    button(key, words, Kind::Second, act)
}

fn installing(s: &State) -> El {
    card()
        .key("installing")
        .w_full()
        .child(heading("Install"))
        .child(line(
            "Installed, this computer can be reached while nobody is signed in, also when this \
             window is closed. Guests with the password can then use the sign-in page, \
             Ctrl+Alt+Del and programs that run as administrator."
                .into(),
        ))
        .child(row().child(placing(s, "install", "Install", State::install)))
}

/// Sets the server that Bloodshare comes with.
fn usual_server() -> El {
    let words = "Use the Bloodshare server";
    button("usual-server", words, Kind::Second, |s: &mut State| {
        s.server_line = rune::TextEdit::new(crate::store::SERVER);
        s.save_server();
    })
}

fn server(s: &State, may_set: bool) -> El {
    let card = card().w_full().child(heading("Server"));
    let Some(server) = &s.server else {
        if !may_set {
            return card
                .child(line("None is set, so this computer has no ID.".into()))
                .child(as_admin());
        }
        return card
            .child(line(
                "With a server, others reach this computer by an ID from anywhere. \
                 Paste the line that your server printed."
                    .into(),
            ))
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .center_y()
                    .child(
                        Field::new(&look(), "server", &s.server_line, "Server line")
                            .placeholder("name:47821#key or wss://name#key")
                            .sign(Sign::Globe)
                            .el(|input| {
                                input
                                    .on_edit(|s: &mut State| &mut s.server_line)
                                    .on_submit(|s: &mut State, _| s.save_server())
                            })
                            .w(0.0)
                            .grow(1.0),
                    )
                    .child(button(
                        "save-server",
                        "Save",
                        Kind::Plain,
                        State::save_server,
                    )),
            )
            .child(row().child(usual_server()));
    };
    let state = match &server.id {
        _ if s.desk.is_none() => "Used to call others. This computer cannot be called.",
        Ok(_) => "Connected.",
        Err(why) => why,
    };
    let card = card.child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                line(format!("{}. {state}", server.address.host))
                    .w(0.0)
                    .grow(1.0),
            )
            .children(may_set.then(|| {
                button("no-server", "Remove", Kind::Plain, |s: &mut State| {
                    s.server_line = rune::TextEdit::default();
                    s.save_server();
                })
            })),
    );
    if !may_set {
        return card.child(as_admin());
    }
    if server.id.is_err() {
        let usual = server.address.to_string() == crate::store::SERVER;
        return card.children((!usual).then(|| {
            col()
                .w_full()
                .gap(14.0)
                .child(line(
                    "If that server is no longer in use, take the one that Bloodshare comes with. \
                     The ID of this computer can change with it."
                        .into(),
                ))
                .child(row().child(usual_server()))
        }));
    }
    if let Some(alias) = &s.alias {
        return card.child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    line(format!("Others also reach this computer as {alias}."))
                        .w(0.0)
                        .grow(1.0),
                )
                .child(button(
                    "no-alias",
                    "Give the name back",
                    Kind::Plain,
                    |s: &mut State| s.save_alias(String::new()),
                )),
        );
    }
    card.child(line(
        "A name is easier to remember than the ID. Others at this server can connect with it."
            .into(),
    ))
    .child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                Field::new(&look(), "alias", &s.alias_line, "Name for this computer")
                    .placeholder("front-desk")
                    .el(|input| {
                        input.on_edit(|s: &mut State| &mut s.alias_line).on_submit(
                            |s: &mut State, _| {
                                s.save_alias(s.alias_line.text.to_string());
                            },
                        )
                    })
                    .w(0.0)
                    .grow(1.0),
            )
            .child(button(
                "save-alias",
                "Take this name",
                Kind::Plain,
                |s: &mut State| s.save_alias(s.alias_line.text.to_string()),
            )),
    )
}

/// For who may only look at the server.
fn as_admin() -> El {
    col()
        .w_full()
        .gap(14.0)
        .child(line(
            "Bloodshare is installed for everyone who uses this computer, so only an administrator \
             can change the server."
                .into(),
        ))
        .child(row().child(button(
            "become-admin",
            "Continue as administrator",
            Kind::Second,
            State::become_admin,
        )))
}

/// What has to be answered before anything else.
fn dialog(s: &State, look: &Look) -> Option<El> {
    if let Some(r) = &s.request {
        let from = match r.address {
            Some(a) => format!("From {}", a.ip()),
            None => "Through the server".into(),
        };
        let mut answers = Vec::new();
        if s.may_set() {
            answers.push(button("block", "Block", Kind::Danger, |s: &mut State| {
                if let Some(r) = &s.request {
                    let (key, name) = (r.key, r.name.clone());
                    s.change_access(|a| a.put(key, name, true));
                }
                s.answer(None);
            }));
        }
        answers.push(button("refuse", "Refuse", Kind::Plain, |s: &mut State| {
            s.answer(None);
        }));
        answers.push(button(
            "look",
            "Let them look",
            Kind::Plain,
            |s: &mut State| {
                s.answer(Some(Permissions::LOOK));
            },
        ));
        answers.push(button(
            "control",
            "Let them control",
            Kind::Main,
            |s: &mut State| s.answer(Some(Permissions::CONTROL)),
        ));
        let body = below(space::GAP)
            .child(line(format!(
                "{from}. Anyone can use any name, so compare the key:"
            )))
            .child(key_of(r.key.to_string()))
            .child(line(
                "Control includes the clipboard, sound, files, recording and restarting. You can \
                 change that while they are here."
                    .into(),
            ));
        return Some(
            Dialog::new(look, "request", format!("{} wants to connect", r.name))
                .wide()
                .body(body)
                .foot(answers)
                .el(|s: &mut State, _: &mut Tx| s.answer(None)),
        );
    }
    let (target, key) = s.changed.as_ref()?;
    let body = below(space::GAP)
        .child(line(
            "It may be another computer, or Bloodshare was set up anew there, or someone sits in \
             between. Ask the person there to read out their key. Go on only if it is this one:"
                .into(),
        ))
        .child(key_of(key.to_string()));
    let title = format!("{} has a different key than before", label(target));
    Some(
        Dialog::new(look, "changed", title)
            .body(body)
            .foot([
                button(
                    "trust",
                    "Trust the new key",
                    Kind::Danger,
                    State::trust_changed,
                ),
                button("cancel", "Cancel", Kind::Plain, |s: &mut State| {
                    s.changed = None;
                }),
            ])
            .el(|s: &mut State, _: &mut Tx| s.changed = None),
    )
}

/// A key that is read out or compared.
pub(crate) fn key_of(key: String) -> El {
    text(key).font(HEADING).color(ink()).w_full().wrap()
}

/// What the program has to say, until it is read.
fn notice(s: &State, look: &Look) -> Option<El> {
    if s.notice.is_empty() {
        return None;
    }
    let foot = if look.breadth() == Breadth::Narrow {
        space::RAIL_SLIM
    } else {
        space::HALL
    };
    let close = sign_button("notice-close", Sign::Close, "Close", |s: &mut State| {
        s.notice.clear();
    });
    let wide = 460.0_f32.min(look.width - 2.0 * space::HALL);
    Some(
        col()
            .key("notices")
            .pin(None, None, Some(space::HALL), Some(foot))
            .transition(Transition::none())
            .child(toast(look, "notice", Tone::Plain, &s.notice, Some(close)).w(wide)),
    )
}

pub(crate) fn line(words: String) -> El {
    text(words).font(BODY).color(soft()).w_full().wrap()
}

fn other(s: &State) -> El {
    let other = card().w_full().child(heading("Another computer"));
    if let Some(l) = &s.looking {
        let mut other = other.child(turning(if l.asking {
            format!("Waiting for someone at {} to answer.", label(&l.target))
        } else {
            format!("Connecting to {}.", label(&l.target))
        }));
        // Not to be seen: it readies the graphics card, see `connect_to`.
        other = other.child(
            el().size(2.0, 2.0)
                .native_surface(&l.surface, SurfaceFit::Fit),
        );
        if let Some(k) = l.key {
            other = other.child(line(format!("Its key is {k}")));
        }
        if let (true, Some(code)) = (l.asking, l.password_opens) {
            other = other.child(unlock(l, code));
        }
        return other.child(
            row().child(button("stop", "Cancel", Kind::Plain, |s: &mut State| {
                (s.looking, s.returning) = (None, None)
            })),
        );
    }
    if let Some(r) = &s.returning {
        return other
            .child(turning(format!("Waiting for {}.", label(&r.target))))
            .child(
                row().child(button("stop", "Cancel", Kind::Plain, |s: &mut State| {
                    s.returning = None;
                    s.notice.clear();
                })),
            );
    }
    let field = Field::new(
        &look(),
        "target",
        &s.target,
        "ID, name or address of the other computer",
    )
    .placeholder("ID, name, or address such as 192.168.1.20")
    .sign(Sign::Link)
    .el(|input| {
        input
            .on_edit(|s: &mut State| &mut s.target)
            .on_submit(|s: &mut State, _| s.connect())
    })
    .w(0.0)
    .grow(1.0);
    other.child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(field)
            .child(sign_button(
                "wake",
                Sign::Power,
                "Wake up this computer",
                State::wake_up,
            ))
            .child(button("connect", "Connect", Kind::Main, State::connect)),
    )
}

/// For when nobody is at the other computer.
fn unlock(l: &Looking, code: bool) -> El {
    let look = &look();
    let mut all = col()
        .w_full()
        .gap(12.0)
        .child(line("Or open it with its password:".into()))
        .child(
            Field::hidden(
                look,
                "unlock-password",
                &l.password,
                "Password of the other computer",
            )
            .placeholder("Password")
            .sign(Sign::Shield)
            .el(|input| {
                input
                    .on_secret_edit_opt(|s: &mut State| s.looking.as_mut().map(|l| &mut l.password))
                    .on_submit(|s: &mut State, _| s.unlock())
            })
            .w_full(),
        );
    if code {
        let words = "Code from the authenticator app";
        all = all.child(
            Field::new(look, "unlock-code", &l.code, words)
                .placeholder(words)
                .el(|input| {
                    input
                        .on_edit_opt(|s: &mut State| s.looking.as_mut().map(|l| &mut l.code))
                        .on_submit(|s: &mut State, _| s.unlock())
                })
                .w_full(),
        );
    }
    if !l.answer.is_empty() {
        all = all.child(line(l.answer.clone()));
    }
    all.child(beside(12.0).child(button("unlock", "Open", Kind::Main, State::unlock)))
}

fn session(l: &Looking) -> El {
    let input = l.open.is_some_and(|p| p.input);
    let what = if input { "Controlling" } else { "Looking at" };
    let mut screen = el()
        .key("screen")
        .label("Screen of the other computer")
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .fill(look().theme.well)
        .native_surface(&l.surface, SurfaceFit::Fit);
    if input {
        screen = screen
            .pointer_buttons([PointerButton::Secondary, PointerButton::Middle])
            .on_pointer_move_local(|s: &mut State, p, tx| {
                // The pointer there would run along with the pen.
                if s.looking.as_ref().is_some_and(|l| !l.tools.drawing) {
                    s.point(p.x, p.y, p.w, p.h);
                }
                tx.live_only();
            })
            .on_drag(|s: &mut State, d: &mut Drag, tx| {
                if d.phase == Phase::Down {
                    // Whoever clicks there types there too, also with the chat open.
                    tx.blur();
                }
                if s.looking.as_ref().is_some_and(|l| l.tools.drawing) {
                    if tx.button() == PointerButton::Primary {
                        s.draw(d.phase == Phase::Down, d.x, d.y, d.w, d.h);
                    }
                    return tx.live_only();
                }
                s.point(d.x, d.y, d.w, d.h);
                let button = match tx.button() {
                    PointerButton::Primary => Button::Left,
                    PointerButton::Secondary => Button::Right,
                    PointerButton::Middle => Button::Middle,
                    _ => return,
                };
                if d.phase != Phase::Move {
                    let down = d.phase == Phase::Down;
                    s.tell(Message::PointerButton { button, down });
                }
                tx.live_only();
            })
            .on_wheel(|s: &mut State, e: WheelEvent, tx| {
                // Windows counts 120 to a notch. A touchpad gives points; about 100 make a notch.
                let turn = |ticks: Option<f32>, points: f32| {
                    (ticks.unwrap_or(points / 100.0) * 120.0).round() as i16
                };
                let dy = turn(e.ticks, e.dy);
                let dx = turn(e.ticks_x, e.dx).saturating_neg();
                s.tell(Message::Wheel { dx, dy });
                tx.live_only();
                true
            });
    }
    col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(session_bar(l, format!("{what} {}", label(&l.target))))
        .children((!l.news.is_empty()).then(|| bar().child(line(l.news.clone()))))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .child(screen.w(0.0).h_full())
                .children((l.side != Side::None).then(|| panel_of(l))),
        )
}

impl State {
    pub(crate) fn tell(&self, message: Message) {
        if let Some(l) = &self.looking {
            l.out.send(message).ok();
        }
    }

    fn point(&self, x: f32, y: f32, w: f32, h: f32) {
        if let Some((x, y)) = self.on_picture(x, y, w, h) {
            self.tell(Message::PointerTo { x, y });
        }
    }

    fn draw(&self, begins: bool, x: f32, y: f32, w: f32, h: f32) {
        if let Some((x, y)) = self.on_picture(x, y, w, h) {
            self.tell(Message::Draw { begins, x, y });
        }
    }

    fn on_picture(&self, x: f32, y: f32, w: f32, h: f32) -> Option<(u16, u16)> {
        let size = self.looking.as_ref()?.size.load(Ordering::Relaxed);
        place(x, y, w, h, (size >> 32) as f32, size as u32 as f32)
    }
}

/// Where a point of the element lies on the picture that is fitted in its middle. Points on the
/// bars beside the picture count as its edge.
fn place(x: f32, y: f32, w: f32, h: f32, across: f32, down: f32) -> Option<(u16, u16)> {
    let scale = (w / across).min(h / down);
    if !(scale.is_finite() && scale > 0.0) {
        return None;
    }
    let on = |at: f32, room: f32, length: f32| {
        let shown = length * scale;
        (((at - (room - shown) / 2.0) / shown).clamp(0.0, 1.0) * 65535.0).round() as u16
    };
    Some((on(x, w, across), on(y, h, down)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bloodshare_session::Target;
    use rune::{Env, NativeSurface, Runtime};
    use std::sync::atomic::AtomicU64;
    use std::sync::{Arc, mpsc};

    #[test]
    fn points_are_measured_on_the_picture_and_not_on_the_bars() {
        // 100x100 in 200x100: bars of 50 left and right.
        assert_eq!(place(50.0, 0.0, 200.0, 100.0, 100.0, 100.0), Some((0, 0)));
        assert_eq!(
            place(100.0, 50.0, 200.0, 100.0, 100.0, 100.0),
            Some((32768, 32768))
        );
        assert_eq!(
            place(199.0, 100.0, 200.0, 100.0, 100.0, 100.0),
            Some((65535, 65535))
        );
        assert_eq!(place(1.0, 1.0, 200.0, 100.0, 0.0, 0.0), None);
    }

    fn looking(input: bool) -> (Runtime<State>, mpsc::Receiver<Message>) {
        let (out, heard) = mpsc::channel();
        let mut state = State::new(None, String::new());
        let target = Target::Address("10.0.0.1:1".parse().unwrap());
        let size = Arc::new(AtomicU64::new(1920 << 32 | 1080));
        let mut l = Looking::new(1, target, out, NativeSurface::new(), size);
        l.open = Some(Permissions {
            input,
            ..Permissions::ALL
        });
        state.looking = Some(l);
        let mut rt = Runtime::new(
            state,
            view,
            (960.0, 600.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        rt.frame(0.0);
        (rt, heard)
    }

    #[test]
    fn every_button_goes_down_and_up_once_without_the_mouse_moving() {
        for (button, sent) in [
            (PointerButton::Primary, Button::Left),
            (PointerButton::Secondary, Button::Right),
            (PointerButton::Middle, Button::Middle),
        ] {
            let (mut rt, heard) = looking(true);
            rt.button_down(480.0, 300.0, button);
            rt.frame(0.1);
            rt.button_up(480.0, 300.0, button);
            rt.frame(0.1);
            let presses: Vec<_> = heard
                .try_iter()
                .filter(|m| !matches!(m, Message::PointerTo { .. }))
                .collect();
            let press = |down| Message::PointerButton { button: sent, down };
            assert_eq!(presses, [press(true), press(false)], "{button:?}");
        }
    }

    #[test]
    fn a_pen_draws_and_does_not_click() {
        let (mut rt, heard) = looking(true);
        let l = rt.state.looking.as_mut().unwrap();
        (l.tools.drawing, l.side) = (true, Side::Tools);
        rt.invalidate();
        rt.frame(0.1);
        rt.pointer_down(300.0, 300.0);
        rt.pointer_move(320.0, 300.0);
        rt.pointer_up(320.0, 300.0);
        rt.frame(0.1);
        let lines: Vec<_> = heard
            .try_iter()
            .map(|m| match m {
                Message::Draw { begins, .. } => begins,
                m => panic!("{m:?}"),
            })
            .collect();
        assert!(lines.len() > 1 && lines[0] && !lines[1..].contains(&true));
    }

    #[test]
    fn a_long_folder_and_the_chat_are_shown_beside_the_picture() {
        let (mut rt, heard) = looking(true);
        let l = rt.state.looking.as_mut().unwrap();
        l.side = Side::Files;
        l.look_into("C:\\".into());
        let entry = |i| bloodshare_wire::Entry {
            name: format!("folder {i}"),
            folder: true,
            size: 0,
        };
        l.folder
            .show("C:\\".into(), (0..5000).map(entry).collect(), None);
        rt.invalidate();
        rt.frame(0.1);
        heard.try_iter().for_each(drop);
        let (x, y) = rt.find("folder 0/open").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        let asked: Vec<_> = heard.try_iter().collect();
        let path = "C:\\folder 0".into();
        assert_eq!(asked, [Message::ListFolder { path }]);
        rt.state.looking.as_mut().unwrap().side = Side::Chat;
        rt.invalidate();
        rt.frame(0.1);
    }

    #[test]
    fn a_message_does_not_open_the_chat_by_itself() {
        let (mut rt, _heard) = looking(true);
        rt.state.hear(crate::Event::Viewer(
            1,
            bloodshare_session::ViewerEvent::Chat("hello".into()),
        ));
        let l = rt.state.looking.as_ref().unwrap();
        assert!(l.side == Side::None && l.chat.last() == Some("hello"));
        rt.state.open_chat(Side::Chat);
        assert!(rt.state.looking.as_ref().unwrap().side == Side::Chat);
    }

    #[test]
    fn every_page_is_drawn_in_every_size_and_theme() {
        for (size, narrow) in [((680.0, 440.0), true), ((1120.0, 740.0), false)] {
            for (place, name, ..) in PLACES {
                let mut state = State::new(None, "Something to say".into());
                state.page.place = place;
                state.looks.theme = "daywalker".into();
                let env = Env {
                    system_dark: true,
                    scale: 1.0,
                };
                let mut rt = Runtime::new(state, view, size, env);
                rt.frame(0.0);
                assert!(rt.find(name).is_some() && rt.find("notice").is_some());
                assert_eq!(rt.find("foot").is_some(), narrow);
                let (x, y) = rt.find("notice-close").unwrap();
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                rt.frame(0.1);
                assert_eq!(rt.state.notice, "");
            }
        }
    }

    #[test]
    fn the_server_box_says_how_to_change_a_server_that_is_gone() {
        const GONE: &str = "10.0.0.1:47821#\
            b74c5c2a1f9b8867b67b0676c173ca5cf06664f8c8947efca7c58a3f1d04e92d";
        let shown = |line: Option<&str>, may_set: bool| {
            let mut state = State::new(None, String::new());
            state.server = line.map(|line| crate::Server {
                online: None,
                address: bloodshare_wire::ServerAddress::parse(line).unwrap(),
                id: Err("It does not answer.".into()),
            });
            let draw: fn(&State, &mut Cx<State>) -> El = if may_set {
                |s, cx| {
                    theme::set(cx, Some(&s.looks));
                    server(s, true)
                }
            } else {
                |s, cx| {
                    theme::set(cx, Some(&s.looks));
                    server(s, false)
                }
            };
            let env = Env {
                system_dark: true,
                scale: 1.0,
            };
            let mut rt = Runtime::new(state, draw, (800.0, 600.0), env);
            rt.frame(0.0);
            ["become-admin", "no-server", "usual-server"].map(|key| rt.find(key).is_some())
        };
        assert_eq!(shown(Some(GONE), false), [true, false, false]);
        assert_eq!(shown(Some(GONE), true), [false, true, true]);
        assert_eq!(
            shown(Some(crate::store::SERVER), true),
            [false, true, false]
        );
        assert_eq!(shown(None, false), [true, false, false]);
        assert_eq!(shown(None, true), [false, false, true]);
    }

    #[test]
    fn a_changed_key_is_asked_about_and_escape_says_no() {
        let target = Target::Address("10.0.0.1:1".parse().unwrap());
        let mut state = State::new(None, String::new());
        state.changed = Some((target, bloodshare_wire::PeerKey([7; 32])));
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut rt = Runtime::new(state, view, (1120.0, 740.0), env);
        rt.frame(0.0);
        assert!(rt.find("trust").is_some());
        let (key, mods) = (rune::Key::Escape, rune::Mods::default());
        rt.key(rune::KeyEvent { key, mods });
        rt.frame(0.1);
        assert!(rt.state.changed.is_none());
    }

    #[test]
    fn someone_who_may_only_look_sends_nothing() {
        let (mut rt, heard) = looking(false);
        rt.pointer_move(480.0, 300.0);
        rt.button_down(480.0, 300.0, PointerButton::Primary);
        rt.button_up(480.0, 300.0, PointerButton::Primary);
        rt.wheel(480.0, 300.0, 30.0);
        rt.frame(0.1);
        assert_eq!(heard.try_iter().count(), 0);
    }
}
