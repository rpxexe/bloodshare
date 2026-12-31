//! What Bloodshare does with this computer: takes its picture, packs and unpacks video and
//! sound, moves its mouse and keyboard, and shares its clipboard. No windows and no network here.

mod capture;
mod clipboard;
mod codec;
mod desktop;
mod disk;
mod input;
mod keys;
mod overlay;
mod person;
mod picture_file;
mod pipe;
mod record;
mod secret;
mod service;
mod setup;
mod sound;
mod system;

pub use capture::{Display, Screen, displays};
pub use clipboard::{Clipboard, Copied, MAX_CLIPBOARD};
pub use codec::{Decoder, Encoder, Packet};
pub use desktop::become_agent;
pub use disk::{drives, move_new, recycle};
pub use input::Input;
pub use keys::KeyGrab;
pub use overlay::{Board, Curtain};
pub use person::{
    RECYCLE, Started, act_as_person, attach_console, attention, is_at_screen, is_other_account,
    is_signed_in, recycle_for_person, start_as_admin, start_for_person, tell, temp_folder,
    wait_for_end_of,
};
pub use picture_file::{load_png, save_png};
pub use pipe::{Pipe, PipeListener, is_admin};
pub use record::Recorder;
pub use secret::{protect, protect_for_computer, unprotect};
pub use service::{AGENT, is_installed, is_running, run as run_service};
pub use setup::{
    make_private_folder, program_folder, register, replace_files, start_service, stop_service,
    sweep, unregister,
};
pub use sound::{Listener, MAX_SOUND, Speaker, pack, unpack};
pub use system::{adapters, information, lock, restart, wake};

/// A picture as video codecs take it: brightness for every pixel, then colour for every 2x2
/// block. BT.709, video range. Rows are packed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub luma: Vec<u8>,
    pub chroma: Vec<u8>,
}

impl Picture {
    /// Fills this picture from BGRA rows that are `stride` bytes apart. An odd last row or column
    /// is left out, because colour is stored for pairs.
    pub fn fill_from_bgra(&mut self, bgra: &[u8], stride: usize, width: usize, height: usize) {
        let (width, height) = (width & !1, height & !1);
        (self.width, self.height) = (width, height);
        self.luma.resize(width * height, 0);
        self.chroma.resize(width * height / 2, 0);
        if width == 0 || height == 0 {
            return;
        }
        let rows = self
            .luma
            .chunks_exact_mut(width * 2)
            .zip(self.chroma.chunks_exact_mut(width));
        for ((luma, chroma), source) in rows.zip(bgra.chunks(stride * 2)) {
            let (top, bottom) = source.split_at(stride);
            let (top, bottom) = (&top[..width * 4], &bottom[..width * 4]);
            let (luma_top, luma_bottom) = luma.split_at_mut(width);
            for (to, row) in [(luma_top, top), (luma_bottom, bottom)] {
                for (y, p) in to.iter_mut().zip(row.as_chunks::<4>().0) {
                    let (b, g, r) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
                    *y = (((47 * r + 157 * g + 16 * b + 128) >> 8) + 16) as u8;
                }
            }
            let pairs = top.as_chunks::<8>().0.iter().zip(bottom.as_chunks::<8>().0);
            for (uv, (a, c)) in chroma.as_chunks_mut::<2>().0.iter_mut().zip(pairs) {
                let sum = |i: usize| {
                    i32::from(a[i]) + i32::from(a[i + 4]) + i32::from(c[i]) + i32::from(c[i + 4])
                };
                let (b, g, r) = (sum(0), sum(1), sum(2));
                uv[0] = (((-26 * r - 86 * g + 112 * b + 512) >> 10) + 128) as u8;
                uv[1] = (((112 * r - 102 * g - 10 * b + 512) >> 10) + 128) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_match_the_standard_and_padding_is_skipped() {
        for (bgr, want) in [
            ([0, 0, 0], [16, 128, 128]),
            ([255, 255, 255], [235, 128, 128]),
            ([0, 0, 255], [63, 102, 240]),
            ([255, 0, 0], [32, 240, 118]),
        ] {
            // 3x3 pixels in rows of 16 bytes: the odd edge and the padding must not show.
            let mut bgra = [77; 48];
            for y in 0..2 {
                for x in 0..2 {
                    bgra[y * 16 + x * 4..][..3].copy_from_slice(&bgr);
                }
            }
            let mut p = Picture::default();
            p.fill_from_bgra(&bgra, 16, 3, 3);
            assert_eq!((p.width, p.height, p.luma.len()), (2, 2, 4));
            for (got, want) in [p.luma[3], p.chroma[0], p.chroma[1]].into_iter().zip(want) {
                assert!(
                    i32::from(got).abs_diff(want) <= 1,
                    "{bgr:?}: {got} for {want}"
                );
            }
        }
    }
}
