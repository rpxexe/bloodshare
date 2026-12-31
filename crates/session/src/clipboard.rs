//! What is copied on one side can be pasted on the other.

use bloodshare_host::{Clipboard, Copied};
use bloodshare_wire::Message;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, mpsc};

/// The largest picture, as PNG. A screenshot of a large screen takes some megabytes.
const MAX_PICTURE: usize = 32 * 1024 * 1024;
/// How much of a picture goes at once. The next part is asked for when this one is there.
const PART: usize = 128 * 1024;

/// The clipboard of this computer, on either side of a session. Dropping it ends the sharing.
pub struct SharedClipboard {
    clipboard: Clipboard,
    pictures: Pictures,
}

impl SharedClipboard {
    /// Tells the other side what is copied here, and what is there already only if
    /// `also_present`. Files are for `offer`, as they go another way.
    pub fn start(
        also_present: bool,
        may_share: impl Fn() -> bool + Send + 'static,
        tell: mpsc::Sender<Message>,
        offer: impl Fn(Vec<PathBuf>) + Send + 'static,
    ) -> Self {
        let pictures = Pictures::new(tell.clone());
        let own = pictures.own.clone();
        let copied = move |new| match new {
            Copied::Text(text) => drop(tell.send(Message::Clipboard { text })),
            Copied::Picture(png) => own.show(png, &tell),
            Copied::Files(files) => offer(files),
        };
        Self {
            clipboard: Clipboard::start(also_present, may_share, copied),
            pictures,
        }
    }

    /// Takes any message for which [`is_about_clipboard`] says yes, and [`Message::PasteFiles`]
    /// with paths of this computer.
    pub fn hear(&mut self, message: &Message) {
        match message {
            Message::Clipboard { text } => self.clipboard.put(Copied::Text(text.clone())),
            Message::PasteFiles { paths } => {
                let paths = paths.iter().map(PathBuf::from).collect();
                self.clipboard.put(Copied::Files(paths));
            }
            m => {
                if let Some(png) = self.pictures.hear(m) {
                    self.clipboard.put(Copied::Picture(png));
                }
            }
        }
    }
}

pub(crate) fn is_about_clipboard(m: &Message) -> bool {
    matches!(
        m,
        Message::Clipboard { .. }
            | Message::ClipboardPicture { .. }
            | Message::AskPicture { .. }
            | Message::PicturePart { .. }
    )
}

/// The last picture that was copied here.
#[derive(Clone, Default)]
struct Own(Arc<Mutex<Vec<u8>>>);

impl Own {
    fn show(&self, png: Vec<u8>, tell: &mpsc::Sender<Message>) {
        if png.len() > MAX_PICTURE {
            return;
        }
        // Held while it is said, so that no part of the old picture comes after it.
        let mut own = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let size = png.len() as u32;
        *own = png;
        tell.send(Message::ClipboardPicture { size }).ok();
    }
}

/// Pictures on their way, in both directions.
struct Pictures {
    tell: mpsc::Sender<Message>,
    own: Own,
    /// The size of the one that comes, or 0, and what is there of it.
    size: usize,
    coming: Vec<u8>,
}

impl Pictures {
    fn new(tell: mpsc::Sender<Message>) -> Self {
        Self {
            tell,
            own: Own::default(),
            size: 0,
            coming: Vec::new(),
        }
    }

    /// Gives a picture once it is whole.
    fn hear(&mut self, message: &Message) -> Option<Vec<u8>> {
        match message {
            Message::ClipboardPicture { size } => {
                self.coming.clear();
                self.size = *size as usize;
                if self.size > MAX_PICTURE {
                    self.size = 0;
                }
            }
            Message::PicturePart { from, data } => {
                let there = self.coming.len();
                // Parts of a picture that was given up are of no use.
                if *from as usize != there || data.is_empty() || there + data.len() > self.size {
                    return None;
                }
                self.coming.extend_from_slice(data);
            }
            Message::AskPicture { from } => {
                let own = self.own.0.lock().unwrap_or_else(PoisonError::into_inner);
                let rest = own.get(*from as usize..).unwrap_or_default();
                let data = rest[..rest.len().min(PART)].to_vec();
                let from = *from;
                self.tell.send(Message::PicturePart { from, data }).ok();
                return None;
            }
            _ => return None,
        }
        if self.coming.len() < self.size {
            let from = self.coming.len() as u32;
            self.tell.send(Message::AskPicture { from }).ok();
            return None;
        }
        (std::mem::take(&mut self.size) > 0).then(|| std::mem::take(&mut self.coming))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_whole_also_when_another_is_copied_meanwhile() {
        let picture = |n: usize, by: usize| -> Vec<u8> { (0..n).map(|i| (i * by) as u8).collect() };
        let (first, second) = (picture(3 * PART, 3), picture(2 * PART + 5, 7));
        let ((to_two, from_one), (to_one, from_two)) = (mpsc::channel(), mpsc::channel());
        let mut one = Pictures::new(to_two.clone());
        let mut two = Pictures::new(to_one);
        one.own.show(first, &to_two);
        let mut came = Vec::new();
        for turn in 0..20 {
            if turn == 2 {
                one.own.show(second.clone(), &to_two);
            }
            came.extend(from_one.try_iter().filter_map(|m| two.hear(&m)));
            assert!(from_two.try_iter().all(|m| one.hear(&m).is_none()));
        }
        assert!(came == [second]);
    }

    #[test]
    fn nobody_can_send_more_than_was_said_or_too_much() {
        let (tell, said) = mpsc::channel();
        let mut p = Pictures::new(tell);
        let part = |from, n| Message::PicturePart {
            from,
            data: vec![1; n],
        };
        assert_eq!(p.hear(&part(0, 1)), None);
        p.hear(&Message::ClipboardPicture { size: u32::MAX });
        assert!(said.try_recv().is_err());
        p.hear(&Message::ClipboardPicture { size: 4 });
        assert_eq!(said.try_recv(), Ok(Message::AskPicture { from: 0 }));
        assert_eq!(p.hear(&part(0, 5)), None);
        assert_eq!(p.hear(&part(0, 4)), Some(vec![1; 4]));
        // Nothing was copied here, and beyond the end there is nothing.
        p.hear(&Message::AskPicture { from: 9 });
        assert_eq!(said.try_recv(), Ok(part(9, 0)));
    }
}
