//! What this computer plays, and playing what another one does. Always 48000 samples a second in
//! 16 bits, left and right: Windows converts.

use std::time::Duration;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::Result;

const RATE: u32 = 48000;
/// The most samples of one side in a packet of [`pack`].
const MOST: usize = 4800;
/// The longest packet.
pub const MAX_SOUND: usize = 2 * HEAD + MOST;
/// Windows counts in units of 100 ns.
const BUFFER: i64 = 250 * 10_000;
/// Played before the first sound and after a gap, so that small delays are not heard.
const HEAD_START: usize = RATE as usize / 20;

fn open(flow: EDataFlow, flags: u32) -> Result<IAudioClient> {
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 4,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let flags =
        flags | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // SAFETY: plain calls on live objects; `format` is valid for the call.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(flow, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER, 0, &format, None)?;
        Ok(client)
    }
}

/// Hears what the default speakers of this computer play. An error means that they changed or are
/// gone: open it again then.
pub struct Listener {
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

impl Listener {
    pub fn open() -> Result<Self> {
        let client = open(eRender, AUDCLNT_STREAMFLAGS_LOOPBACK)?;
        // SAFETY: plain calls on live objects.
        unsafe {
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture })
        }
    }

    /// Adds what was played since the last call, left and right in turn. Nothing while nothing is
    /// played. To be called every 20 ms or so.
    pub fn next(&mut self, to: &mut Vec<i16>) -> Result<()> {
        // SAFETY: Windows gives `frames` readable pairs until `ReleaseBuffer`.
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut at, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture
                    .GetBuffer(&mut at, &mut frames, &mut flags, None, None)?;
                let count = frames as usize * 2;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    to.resize(to.len() + count, 0);
                } else {
                    to.extend_from_slice(std::slice::from_raw_parts(at.cast::<i16>(), count));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: a plain call on a live object.
        unsafe { self.client.Stop() }.ok();
    }
}

/// Plays on the default speakers. An error means that they changed or are gone.
pub struct Speaker {
    client: IAudioClient,
    render: IAudioRenderClient,
    size: usize,
}

impl Speaker {
    pub fn open() -> Result<Self> {
        let client = open(eRender, 0)?;
        // SAFETY: plain calls on live objects.
        unsafe {
            let (render, size) = (client.GetService()?, client.GetBufferSize()? as usize);
            client.Start()?;
            Ok(Self {
                client,
                render,
                size,
            })
        }
    }

    /// Returns at once. What does not fit is left out, so sound never runs far behind the picture.
    pub fn play(&mut self, samples: &[i16]) -> Result<()> {
        // SAFETY: a plain call on a live object.
        let waiting = unsafe { self.client.GetCurrentPadding()? } as usize;
        let start = if waiting == 0 { HEAD_START } else { 0 };
        let free = self.size - waiting;
        let frames = (start + samples.len() / 2).min(free);
        if frames <= start {
            return Ok(());
        }
        // SAFETY: Windows gives room for `frames` pairs until `ReleaseBuffer`.
        unsafe {
            let at = self.render.GetBuffer(frames as u32)?.cast::<i16>();
            let to = std::slice::from_raw_parts_mut(at, frames * 2);
            let (silence, rest) = to.split_at_mut(start * 2);
            silence.fill(0);
            rest.copy_from_slice(&samples[..rest.len()]);
            self.render.ReleaseBuffer(frames as u32, 0)
        }
    }

    /// How much is still to be played.
    pub fn left(&self) -> Result<Duration> {
        // SAFETY: a plain call on a live object.
        let frames = unsafe { self.client.GetCurrentPadding()? };
        Ok(Duration::from_secs(1) * frames / RATE)
    }
}

const HEAD: usize = 3;
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// One side of the sound in IMA ADPCM: four bits for the way to the next sample.
#[derive(Clone, Copy, Default)]
struct Side {
    at: i32,
    step: usize,
}

impl Side {
    fn follow(&mut self, code: u8) -> i16 {
        let step = STEPS[self.step];
        let mut by = step >> 3;
        for (bit, part) in [(4, step), (2, step >> 1), (1, step >> 2)] {
            if code & bit != 0 {
                by += part;
            }
        }
        let to = if code & 8 != 0 {
            self.at - by
        } else {
            self.at + by
        };
        self.at = to.clamp(i16::MIN.into(), i16::MAX.into());
        let change = [-1, -1, -1, -1, 2, 4, 6, 8][usize::from(code & 7)];
        self.step = self.step.saturating_add_signed(change).min(STEPS.len() - 1);
        self.at as i16
    }

    fn code(&mut self, sample: i16) -> u8 {
        let by = i32::from(sample) - self.at;
        let (mut code, mut left, mut step) = (0, by.abs(), STEPS[self.step]);
        for bit in [4, 2, 1] {
            if left >= step {
                code |= bit;
                left -= step;
            }
            step >>= 1;
        }
        if by < 0 {
            code |= 8;
        }
        self.follow(code);
        code
    }
}

/// Packs samples, left and right in turn, to a quarter of their size. Each packet can be played
/// without the ones before. Takes the first tenth of a second when there are more.
///
/// shortcut: 384 kbit/s, and a little noise. Upgrade to Opus or AAC when that matters.
pub fn pack(samples: &[i16]) -> Vec<u8> {
    let pairs = samples.as_chunks::<2>().0;
    let pairs = &pairs[..pairs.len().min(MOST)];
    let Some(first) = pairs.first() else {
        return Vec::new();
    };
    // Starting at the size of the first step saves a click.
    let mut sides = [0, 1].map(|i| {
        let far = pairs
            .get(1)
            .map_or(0, |p| i32::from(p[i]) - i32::from(first[i]));
        Side {
            at: first[i].into(),
            step: STEPS
                .partition_point(|s| *s < far.abs())
                .min(STEPS.len() - 1),
        }
    });
    let mut data = Vec::with_capacity(2 * HEAD + pairs.len());
    for s in &sides {
        data.extend((s.at as i16).to_le_bytes());
        data.push(s.step as u8);
    }
    data.extend(
        pairs
            .iter()
            .map(|p| sides[0].code(p[0]) | sides[1].code(p[1]) << 4),
    );
    data
}

/// Undoes [`pack`]. `None` when it cannot come from there.
pub fn unpack(data: &[u8]) -> Option<Vec<i16>> {
    let (head, codes) = data.split_at_checked(2 * HEAD)?;
    if codes.len() > MOST {
        return None;
    }
    let mut sides = [Side::default(); 2];
    for (s, h) in sides.iter_mut().zip(head.as_chunks::<HEAD>().0) {
        s.at = i16::from_le_bytes([h[0], h[1]]).into();
        s.step = usize::from(h[2]);
        if s.step >= STEPS.len() {
            return None;
        }
    }
    let both = codes
        .iter()
        .flat_map(|c| [(0, c & 15), (1, c >> 4)])
        .map(|(i, code)| sides[i].follow(code));
    Some(both.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_comes_back_nearly_the_same_and_rubbish_is_refused() {
        let tone = |i: usize, hz: f32| {
            (i as f32 * hz * std::f32::consts::TAU / RATE as f32).sin() * 12000.0
        };
        let samples: Vec<i16> = (0..960)
            .flat_map(|i| [tone(i, 440.0) as i16, tone(i, 1000.0) as i16])
            .collect();
        let packed = pack(&samples);
        assert_eq!(packed.len(), 966);
        let back = unpack(&packed).unwrap();
        assert_eq!(back.len(), samples.len());
        let square = |x: f64| x * x;
        let sum = |f: &dyn Fn(usize) -> f64| (0..samples.len()).map(|i| square(f(i))).sum::<f64>();
        let noise = sum(&|i| f64::from(samples[i]) - f64::from(back[i]));
        let ratio = sum(&|i| samples[i].into()) / noise;
        assert!(ratio > 1000.0, "30 dB above the noise, not {ratio}");

        assert_eq!(pack(&[]), []);
        assert!(pack(&[i16::MIN; 20000]).len() <= MAX_SOUND);
        assert!(unpack(&[]).is_none() && unpack(&[0, 0, 89, 0, 0, 0]).is_none());
        assert!(unpack(&vec![0; MAX_SOUND + 1]).is_none());
        let wild: Vec<u8> = (0..MAX_SOUND).map(|i| (i * 7 % 89) as u8).collect();
        assert!(unpack(&wild).is_some());
    }
}
