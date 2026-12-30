//! What both sides of a session say, one thing after the other.

use bloodshare_wire::{Message, Sender};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc;

/// The longest thing to write in a chat, in characters.
const MAX_CHAT: usize = 4000;

/// Somebody else's words, fit to be shown.
pub(crate) fn tidy(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(MAX_CHAT)
        .collect()
}

/// Sends all of `messages` up to the end, and closes the connection.
pub(crate) fn write(mut stream: &TcpStream, mut sender: Sender, messages: mpsc::Receiver<Message>) {
    let mut next = messages.recv().ok();
    while let Some(message) = next.take() {
        let following = messages.try_recv().ok();
        // Only the last of several places in a row matters.
        let stale = matches!(
            (&message, &following),
            (Message::PointerTo { .. }, Some(Message::PointerTo { .. }))
        );
        if !stale && sender.send(&mut stream, &message).is_err() || message == Message::End {
            break;
        }
        next = following.or_else(|| messages.recv().ok());
    }
    stream.shutdown(Shutdown::Both).ok();
}
