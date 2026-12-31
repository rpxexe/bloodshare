//! A message that came while its chat was out of sight, in the corner of the screen. It takes
//! neither the keys nor the place of what the person is doing.

use crate::State;
use crate::theme::{self, BODY, HEADING, button};
use crate::tools::Side;
use bloodlust_art::seal;
use bloodlust_art::widgets::{Kind, plaque};
use rune::{
    Align, App, AppHandle, ContentSizing, Cx, El, OverlayHandle, OverlaySpec, ScreenEdge, Tx, col,
    row, text,
};
use std::time::Duration;

/// Seconds. The message stays in the chat.
const STAYS: f64 = 8.0;
const FADES: Duration = Duration::from_millis(200);

pub(crate) struct Toast {
    window: AppHandle<State>,
    /// Which chat it is from, as `State::open_chat` takes it.
    side: Side,
    from: String,
    words: String,
    /// `None` while nothing is shown.
    until: Option<f64>,
    me: Option<OverlayHandle<Toast>>,
}

pub(crate) fn add(app: &mut App<State>) -> OverlayHandle<Toast> {
    let spec = OverlaySpec::new("Bloodshare message", (380.0, 160.0), view)
        .edge(ScreenEdge::Bottom)
        .align(Align::End)
        .margin(16.0)
        .inset(16.0)
        .interactive(true)
        .sizing(ContentSizing::FitHeight)
        .poll(poll);
    let state = Toast {
        window: app.handle(),
        side: Side::None,
        from: String::new(),
        words: String::new(),
        until: None,
        me: None,
    };
    let toast = app.overlay(spec, state);
    let me = toast.clone();
    toast.update(move |t, _| t.me = Some(me));
    toast
}

pub(crate) fn show(toast: &Option<OverlayHandle<Toast>>, side: Side, from: &str, words: &str) {
    let Some(toast) = toast else { return };
    let (from, words) = (from.to_owned(), words.to_owned());
    toast.update(move |t, tx| {
        let until = tx.clock() + STAYS;
        (t.side, t.from, t.words, t.until) = (side, from, words, Some(until));
        tx.wake_at(until);
    });
    toast.show();
}

fn poll(t: &mut Toast, clock: f64, tx: &mut Tx) -> bool {
    match t.until {
        Some(until) if clock >= until => t.hide(),
        Some(until) => tx.wake_at(until),
        None => {}
    }
    false
}

impl Toast {
    fn hide(&mut self) {
        self.until = None;
        if let Some(me) = &self.me {
            me.fade_out(FADES);
        }
    }
}

fn view(t: &Toast, cx: &mut Cx<Toast>) -> El {
    theme::set(cx, None);
    let look = &theme::look();
    let words = col()
        .w(0.0)
        .grow(1.0)
        .gap(2.0)
        .child(
            text(t.from.clone())
                .font(HEADING)
                .color(look.theme.title)
                .max_lines(1),
        )
        .child(
            text(t.words.clone())
                .font(BODY)
                .color(look.theme.ink_soft)
                .w_full()
                .wrap()
                .max_lines(4),
        );
    let close = button("close", "Close", Kind::Plain, |t: &mut Toast| t.hide());
    let answer = button("answer", "Answer", Kind::Second, |t: &mut Toast| {
        let side = t.side;
        t.window.update(move |s, _| s.open_chat(side));
        t.window.focus();
        t.hide();
    });
    let card = plaque(look, col().w_full().padding(18.0).gap(12.0))
        .key("message")
        .role("status")
        .child(
            row()
                .w_full()
                .gap(14.0)
                .child(seal(look, "seal", 48.0, false))
                .child(words),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .justify_end()
                .child(close)
                .child(answer),
        );
    // The frame reaches out over it.
    col().w_full().padding(4.0).child(card)
}
