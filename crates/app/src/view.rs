//! What the window shows. The colours are those of `docs/PLAN.md`; what gives them their look is in `theme.rs`.

use crate::computers::computers;
use crate::install::VERSION;
use crate::theme::{self, BODY, HEAD, Light, NUMBER, heading};
use crate::tools::{Side, guest_bar, guest_chat, panel_of, session_bar};
use crate::{Looking, Place, State, access, label};
use bloodshare_wire::{Button, Message, Permissions};
use rune::{
    Color, Cx, Drag, El, Phase, PointerButton, ScrollSpec, SurfaceFit, WheelEvent, col, el, row,
    text, text_input,
};
use std::sync::atomic::Ordering;

pub(crate) fn panel() -> Color {
    Color::srgb(0x171215)
}
pub(crate) fn sunk() -> Color {
    Color::srgb(0x080607)
}
pub(crate) fn ink() -> Color {
    Color::srgb(0xEFE6DF)
}
pub(crate) fn soft() -> Color {
    Color::srgb(0xB3A5A0)
}
pub(crate) fn red() -> Color {
    Color::srgb(0xA3122A)
}

pub(crate) fn view(s: &State, cx: &mut Cx<State>) -> El {
    // What is copied here goes to the other computer only once its window is in front.
    s.front.store(cx.window_focused(), Ordering::Relaxed);
    theme::set(cx);
    let (width, _) = cx.window_size();
    let all = theme::stone(col().w_full().h_full()).child(theme::beam());
    let all = all.children(s.guest.as_ref().map(|g| guest_bar(s, g)));
    if let Some(l) = s.looking.as_ref().filter(|l| l.open.is_some()) {
        return all.child(session(l));
    }
    let page = match s.page.place {
        Place::Gate => scrolled("gate", gate(s)),
        Place::Wards => scrolled("wards", access::page(s)),
        Place::Keep => scrolled("keep", keep(s)),
    };
    let pages = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(theme::side(s, width < 820.0))
        .child(page.w(0.0).h_full());
    let all = all.child(pages);
    // Over the bar of a guest the name would hide words.
    all.children(s.guest.is_none().then(|| theme::plate(width)))
}

pub(crate) fn bar(fill: Color) -> El {
    row()
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .fill(fill)
}

pub(crate) fn button(
    key: impl ToString,
    label: impl Into<String>,
    fill: Color,
    act: impl Fn(&mut State) + 'static,
) -> El {
    plain_button(key, label, fill).on_press(act)
}

/// Does nothing yet when it is pressed.
pub(crate) fn plain_button(key: impl ToString, label: impl Into<String>, fill: Color) -> El {
    let label = label.into();
    let lit = fill == red();
    theme::enamel(el().key(key.to_string()), lit)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .h(42.0)
        .px(20.0)
        .center()
        .radius(6.0)
        .hover_brightness(1.3)
        .press_brightness(0.8)
        .child(text(label).font(BODY).color(ink()))
}

fn scrolled(key: &'static str, page: El) -> El {
    col()
        .key(key)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page)
}

/// A page, with what is urgent first.
pub(crate) fn page(s: &State) -> El {
    urgent(
        s,
        col().w_full().pt(28.0).pb(28.0).pl(12.0).pr(28.0).gap(20.0),
    )
}

fn gate(s: &State) -> El {
    let mut page = page(s);
    let light = match (&s.guest, &s.request) {
        (Some(_), _) => Light::Lit,
        (None, Some(_)) => Light::Stirs,
        (None, None) => Light::Dark,
    };
    let id = s.server.as_ref().and_then(|s| s.id.as_ref().ok());
    let big = |words: String| text(words).font(NUMBER).color(ink());
    let mut own = col()
        .w(0.0)
        .grow(1.0)
        .gap(4.0)
        .child(heading("This computer"));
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
        own = own.child(line(format!("Key {key}")));
    }
    page = page.child(
        row()
            .w_full()
            .gap(20.0)
            .center_y()
            .child(theme::mirror(light))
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
    page = page.child(other(s));
    page.children(s.own.is_some().then(|| computers(s)))
}

fn keep(s: &State) -> El {
    let page = page(s);
    if s.own.is_none() {
        return page;
    }
    page.child(server(s))
        .children((!s.is_installed()).then(|| installing(s)))
}

/// A button for something that puts a program in its place.
fn placing(s: &State, key: &str, words: &str, act: fn(&mut State)) -> El {
    if s.placing {
        return line("This takes a moment. Windows may ask you to allow it.".into());
    }
    button(key, words, sunk(), act)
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

fn server(s: &State) -> El {
    let card = card().w_full().child(heading("Server"));
    let Some(server) = &s.server else {
        if !s.may_set() {
            return card.child(line(
                "None is set. An administrator can set one, under \"Who may come in\".".into(),
            ));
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
                    .child(
                        field(
                            &s.server_line,
                            "Server line",
                            "name:47821#key or wss://name#key",
                        )
                        .key("server")
                        .w(0.0)
                        .grow(1.0)
                        .on_edit(|s: &mut State| &mut s.server_line)
                        .on_submit(|s: &mut State, _| s.save_server()),
                    )
                    .child(button("save-server", "Save", sunk(), State::save_server)),
            )
            .child(row().child(button(
                "usual-server",
                "Use the Bloodshare server",
                sunk(),
                |s| {
                    s.server_line = rune::TextEdit::new(crate::store::SERVER);
                    s.save_server();
                },
            )));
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
            .children(s.may_set().then(|| {
                button("no-server", "Remove", sunk(), |s| {
                    s.server_line = rune::TextEdit::default();
                    s.save_server();
                })
            })),
    );
    if !s.may_set() || server.id.is_err() {
        return card;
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
                .child(button("no-alias", "Give the name back", sunk(), |s| {
                    s.save_alias(String::new());
                })),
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
            .child(
                field(&s.alias_line, "Name for this computer", "front-desk")
                    .key("alias")
                    .w(0.0)
                    .grow(1.0)
                    .on_edit(|s: &mut State| &mut s.alias_line)
                    .on_submit(|s: &mut State, _| s.save_alias(s.alias_line.text.to_string())),
            )
            .child(button("save-alias", "Take this name", sunk(), |s| {
                s.save_alias(s.alias_line.text.to_string());
            })),
    )
}

pub(crate) fn field(edit: &rune::TextEdit, label: &'static str, hint: &'static str) -> El {
    boxed(text_input(edit, BODY), label, hint)
}

pub(crate) fn secret_field(
    edit: &rune::SecretInput,
    label: &'static str,
    hint: &'static str,
) -> El {
    boxed(rune::secret_input(edit, BODY), label, hint).w_full()
}

fn boxed(input: El, label: &'static str, hint: &'static str) -> El {
    theme::well(input)
        .label(label)
        .placeholder(hint, soft())
        .color(ink())
        .single_line()
        .h(44.0)
        .padding(12.0)
}

/// Questions and news, which every page shows.
pub(crate) fn urgent(s: &State, mut page: El) -> El {
    if let Some(r) = &s.request {
        page = page.child(
            card()
                .key("request")
                .border(1.0, red())
                .child(
                    text(format!("{} wants to connect", r.name))
                        .font(HEAD)
                        .color(ink()),
                )
                .child(line(format!(
                    "{}. Anyone can use any name, so compare the key:",
                    match r.address {
                        Some(a) => format!("From {}", a.ip()),
                        None => "Through the server".into(),
                    }
                )))
                .child(line(r.key.to_string()))
                .child(line(
                    "Control includes the clipboard, sound, files, recording and restarting. You \
                     can change that while they are here."
                        .into(),
                ))
                .child(
                    row()
                        .gap(12.0)
                        .children(s.may_set().then(|| {
                            button("block", "Block", sunk(), |s| {
                                if let Some(r) = &s.request {
                                    let (key, name) = (r.key, r.name.clone());
                                    s.change_access(|a| a.put(key, name, true));
                                }
                                s.answer(None);
                            })
                        }))
                        .child(button("refuse", "Refuse", sunk(), |s| s.answer(None)))
                        .child(button("look", "Let them look", sunk(), |s| {
                            s.answer(Some(Permissions::LOOK));
                        }))
                        .child(button("control", "Let them control", red(), |s| {
                            s.answer(Some(Permissions::CONTROL));
                        })),
                ),
        );
    }
    if let Some((target, key)) = &s.changed {
        page = page.child(
            card()
                .key("changed")
                .border(1.0, red())
                .child(text(format!("{} has a different key than before", label(target))).font(HEAD).color(ink()))
                .child(line("It may be another computer, or Bloodshare was set up anew there, or someone sits in between. Ask the person there to read out their key. Go on only if it is this one:".into()))
                .child(line(key.to_string()))
                .child(
                    row()
                        .gap(12.0)
                        .child(button("cancel", "Cancel", sunk(), |s| s.changed = None))
                        .child(button("trust", "Trust the new key", sunk(), State::trust_changed)),
                ),
        );
    }
    if let Some(g) = s.guest.as_ref().filter(|g| g.chat.open) {
        page = page.child(guest_chat(g));
    }
    if !s.notice.is_empty() {
        page = page.child(
            text(s.notice.clone())
                .key("notice")
                .font(BODY)
                .color(ink())
                .w_full()
                .wrap(),
        );
    }
    page
}

pub(crate) fn card() -> El {
    theme::frame(col().padding(20.0).gap(12.0))
}

pub(crate) fn line(words: String) -> El {
    text(words).font(BODY).color(soft()).w_full().wrap()
}

fn other(s: &State) -> El {
    let other = card().w_full().child(heading("Another computer"));
    if let Some(l) = &s.looking {
        let mut other = other.child(line(if l.asking {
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
        return other.child(row().child(button("stop", "Cancel", sunk(), |s| {
            (s.looking, s.returning) = (None, None);
        })));
    }
    if let Some(r) = &s.returning {
        return other
            .child(line(format!("Waiting for {}.", label(&r.target))))
            .child(row().child(button("stop", "Cancel", sunk(), |s| {
                s.returning = None;
                s.notice.clear();
            })));
    }
    let hint = "ID, name, or address such as 192.168.1.20";
    let field = field(&s.target, "ID, name or address of the other computer", hint)
        .key("target")
        .w(0.0)
        .grow(1.0)
        .on_edit(|s: &mut State| &mut s.target)
        .on_submit(|s: &mut State, _| s.connect());
    other.child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(field)
            .child(button("connect", "Connect", red(), State::connect))
            .child(button("wake", "Wake up", sunk(), State::wake_up)),
    )
}

/// For when nobody is at the other computer.
fn unlock(l: &Looking, code: bool) -> El {
    let mut all = col()
        .w_full()
        .gap(12.0)
        .child(line("Or open it with its password:".into()))
        .child(
            secret_field(&l.password, "Password of the other computer", "Password")
                .key("unlock-password")
                .on_secret_edit_opt(|s: &mut State| s.looking.as_mut().map(|l| &mut l.password))
                .on_submit(|s: &mut State, _| s.unlock()),
        );
    if code {
        all = all.child(
            field(
                &l.code,
                "Code from the authenticator app",
                "Code from the authenticator app",
            )
            .key("unlock-code")
            .w_full()
            .on_edit_opt(|s: &mut State| s.looking.as_mut().map(|l| &mut l.code))
            .on_submit(|s: &mut State, _| s.unlock()),
        );
    }
    if !l.answer.is_empty() {
        all = all.child(line(l.answer.clone()));
    }
    all.child(row().child(button("unlock", "Open", red(), State::unlock)))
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
        .fill(sunk())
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
        .children((!l.news.is_empty()).then(|| bar(panel()).child(line(l.news.clone()))))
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
