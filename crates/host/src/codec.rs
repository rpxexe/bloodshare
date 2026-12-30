//! H.264 through the codec that is part of Windows, so none is shipped with the app.
//!
//! shortcut: the software codec. Upgrade to the graphics card's own when 1080p at 60 a second is
//! needed or the processor is too busy.

use crate::Picture;
use std::mem::ManuallyDrop;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, Interface, Result};

/// One compressed picture.
pub struct Packet {
    pub data: Vec<u8>,
    /// It can be shown without any before it.
    pub key_frame: bool,
}

pub(crate) fn start() -> Result<()> {
    // SAFETY: each thread may call both as often as it likes. That COM already runs here in
    // another mode is no problem, the codec works in either.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE)
    }
}

fn pair(high: usize, low: usize) -> u64 {
    (high as u64) << 32 | low as u64
}

pub(crate) fn video_type(
    subtype: &GUID,
    width: usize,
    height: usize,
    fps: u32,
) -> Result<IMFMediaType> {
    // SAFETY: plain calls on a live object.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pair(fps as usize, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        Ok(t)
    }
}

/// A sample with room for `size` bytes, of which `parts` fill the first.
pub(crate) fn sample(size: usize, parts: &[&[u8]]) -> Result<IMFSample> {
    let used: usize = parts.iter().map(|p| p.len()).sum();
    assert!(used <= size && size <= u32::MAX as usize);
    // SAFETY: the buffer holds `size` bytes between `Lock` and `Unlock`, and `used` fits in it.
    unsafe {
        let buffer = MFCreateMemoryBuffer(size as u32)?;
        let mut at = std::ptr::null_mut();
        buffer.Lock(&mut at, None, None)?;
        for part in parts {
            at.copy_from_nonoverlapping(part.as_ptr(), part.len());
            at = at.add(part.len());
        }
        buffer.Unlock()?;
        buffer.SetCurrentLength(used as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        Ok(sample)
    }
}

fn with_bytes<T>(sample: &IMFSample, f: impl FnOnce(&[u8]) -> T) -> Result<T> {
    // SAFETY: Windows gives `length` readable bytes until `Unlock`.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut at, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut at, None, Some(&mut length))?;
        let result = f(std::slice::from_raw_parts(at, length as usize));
        buffer.Unlock()?;
        Ok(result)
    }
}

enum Output {
    Sample(IMFSample),
    NeedsInput,
    NewFormat,
}

fn output(codec: &IMFTransform, at_least: usize) -> Result<Output> {
    // SAFETY: the sample is taken back out of `data` on every path, so it is dropped once.
    unsafe {
        let info = codec.GetOutputStreamInfo(0)?;
        let own = info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
        let room = if own {
            None
        } else {
            Some(sample(at_least.max(info.cbSize as usize), &[])?)
        };
        let mut data = [MFT_OUTPUT_DATA_BUFFER {
            pSample: ManuallyDrop::new(room),
            ..Default::default()
        }];
        let mut status = 0;
        let result = codec.ProcessOutput(0, &mut data, &mut status);
        let [mut data] = data;
        let sample = ManuallyDrop::take(&mut data.pSample);
        drop(ManuallyDrop::take(&mut data.pEvents));
        match result {
            Ok(()) => Ok(sample.map_or(Output::NeedsInput, Output::Sample)),
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(Output::NeedsInput),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => Ok(Output::NewFormat),
            Err(e) => Err(e),
        }
    }
}

/// Packs pictures of one size.
pub struct Encoder {
    codec: IMFTransform,
    settings: ICodecAPI,
    width: usize,
    height: usize,
    /// In units of 100 ns, as Windows counts.
    frame_time: i64,
    count: i64,
}

impl Encoder {
    /// `width` and `height` are even, as in every [`Picture`].
    pub fn new(width: usize, height: usize, fps: u32, bits_per_second: u32) -> Result<Self> {
        start()?;
        // SAFETY: plain calls on live objects, with values of the types that each setting takes.
        unsafe {
            let codec: IMFTransform =
                CoCreateInstance(&CLSID_MSH264EncoderMFT, None, CLSCTX_INPROC_SERVER)?;
            let settings: ICodecAPI = codec.cast()?;
            let set = |what: &GUID, value: VARIANT| settings.SetValue(what, &value);
            // Without this it holds pictures back to pack them better.
            set(&CODECAPI_AVLowLatencyMode, true.into())?;
            set(
                &CODECAPI_AVEncCommonRateControlMode,
                (eAVEncCommonRateControlMode_CBR.0 as u32).into(),
            )?;
            // The connection loses nothing, so whole pictures are only needed when asked for.
            set(&CODECAPI_AVEncMPVGOPSize, (fps * 60).into())?;
            // 0 is fastest, 100 is best.
            set(&CODECAPI_AVEncCommonQualityVsSpeed, 0u32.into())?;

            let out = video_type(&MFVideoFormat_H264, width, height, fps)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, bits_per_second)?;
            out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
            codec.SetOutputType(0, &out, 0)?;
            codec.SetInputType(0, &video_type(&MFVideoFormat_NV12, width, height, fps)?, 0)?;
            codec.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            codec.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            let frame_time = 10_000_000 / i64::from(fps);
            Ok(Self {
                codec,
                settings,
                width,
                height,
                frame_time,
                count: 0,
            })
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    /// Makes the next picture one that can be shown without any before it.
    pub fn ask_for_key_frame(&self) -> Result<()> {
        // SAFETY: a plain call with the type that this setting takes.
        unsafe {
            self.settings
                .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &1u32.into())
        }
    }

    /// Mostly gives one packet for one picture. `picture` has the size given to [`Self::new`].
    pub fn encode(&mut self, picture: &Picture) -> Result<Vec<Packet>> {
        assert_eq!(self.size(), (picture.width, picture.height));
        let bytes = picture.luma.len() + picture.chroma.len();
        let input = sample(bytes, &[&picture.luma, &picture.chroma])?;
        // SAFETY: plain calls on live objects.
        unsafe {
            input.SetSampleTime(self.count * self.frame_time)?;
            input.SetSampleDuration(self.frame_time)?;
            self.codec.ProcessInput(0, &input, 0)?;
        }
        self.count += 1;
        let mut packets = Vec::new();
        while let Output::Sample(s) = output(&self.codec, bytes)? {
            // SAFETY: a plain call on a live object.
            let key = unsafe { s.GetUINT32(&MFSampleExtension_CleanPoint) }.unwrap_or(0) != 0;
            packets.push(Packet {
                data: with_bytes(&s, <[u8]>::to_vec)?,
                key_frame: key,
            });
        }
        Ok(packets)
    }
}

pub struct Decoder {
    codec: IMFTransform,
    /// Of the pictures as the codec stores them, which can be larger than what is shown.
    stored: (usize, usize),
}

impl Decoder {
    pub fn new() -> Result<Self> {
        start()?;
        // SAFETY: plain calls on live objects.
        unsafe {
            let codec: IMFTransform =
                CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            codec
                .GetAttributes()?
                .SetUINT32(&CODECAPI_AVLowLatencyMode, 1)?;
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            codec.SetInputType(0, &input, 0)?;
            let mut me = Self {
                codec,
                stored: (0, 0),
            };
            me.choose_format()?;
            me.codec
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            Ok(me)
        }
    }

    fn choose_format(&mut self) -> Result<()> {
        for i in 0.. {
            // SAFETY: plain calls on live objects. The loop ends with an error after the last type.
            unsafe {
                let t = self.codec.GetOutputAvailableType(0, i)?;
                if t.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                    let size = t.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
                    self.stored = ((size >> 32) as usize, size as u32 as usize);
                    return self.codec.SetOutputType(0, &t, 0);
                }
            }
        }
        unreachable!("the types run out before the numbers do")
    }

    /// Gives the pictures that `data` completes, cut to at most `width` by `height`.
    pub fn decode(&mut self, data: &[u8], width: usize, height: usize) -> Result<Vec<Picture>> {
        if data.is_empty() {
            return Ok(Vec::new());
        }
        let input = sample(data.len(), &[data])?;
        // SAFETY: a plain call on live objects.
        unsafe { self.codec.ProcessInput(0, &input, 0)? };
        let mut pictures = Vec::new();
        loop {
            match output(&self.codec, 0)? {
                Output::Sample(s) => {
                    let stored = self.stored;
                    pictures.extend(with_bytes(&s, |bytes| cut(bytes, stored, width, height))?);
                }
                Output::NewFormat => self.choose_format()?,
                Output::NeedsInput => return Ok(pictures),
            }
        }
    }
}

/// `None` when the bytes do not hold a picture of the size that the codec announced.
fn cut(bytes: &[u8], stored: (usize, usize), width: usize, height: usize) -> Option<Picture> {
    let (row, rows) = stored;
    let (width, height) = (width.min(row) & !1, height.min(rows) & !1);
    if width == 0 || height == 0 || bytes.len() < row * rows * 3 / 2 {
        return None;
    }
    let (luma, chroma) = bytes.split_at(row * rows);
    let take = |from: &[u8], n| {
        from.chunks(row)
            .take(n)
            .flat_map(|r| &r[..width])
            .copied()
            .collect()
    };
    Some(Picture {
        width,
        height,
        luma: take(luma, height),
        chroma: take(chroma, height / 2),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moving(width: usize, height: usize, step: usize) -> Picture {
        let mut p = Picture {
            width,
            height,
            ..Default::default()
        };
        p.luma = (0..width * height)
            .map(|i| {
                if (i % width + step * 8) / 64 % 2 == i / width / 64 % 2 {
                    60
                } else {
                    190
                }
            })
            .collect();
        p.chroma = [100, 160].repeat(width * height / 4);
        p
    }

    /// 1366x768 is no multiple of the codec's blocks of 16, so this also covers the cut.
    #[test]
    fn a_picture_comes_back_at_once_and_looks_the_same() {
        let (w, h) = (1366, 768);
        let mut encoder = Encoder::new(w, h, 30, 8_000_000).unwrap();
        let mut decoder = Decoder::new().unwrap();
        for step in 0..12 {
            if step == 6 {
                encoder.ask_for_key_frame().unwrap();
            }
            let sent = moving(w, h, step);
            let packets = encoder.encode(&sent).unwrap();
            assert_eq!(packets.len(), 1, "no picture may be held back, step {step}");
            assert_eq!(packets[0].key_frame, step == 0 || step == 6, "step {step}");
            let got = decoder.decode(&packets[0].data, w, h).unwrap();
            assert_eq!(got.len(), 1, "step {step}");
            assert_eq!((got[0].width, got[0].height), (w, h));
            let off = |a: &[u8], b: &[u8]| {
                a.iter()
                    .zip(b)
                    .map(|(a, b)| u64::from(a.abs_diff(*b)))
                    .sum::<u64>()
                    / a.len() as u64
            };
            assert!(off(&sent.luma, &got[0].luma) < 6, "step {step}");
            assert!(off(&sent.chroma, &got[0].chroma) < 6, "step {step}");
        }
    }

    #[test]
    fn rubbish_gives_no_picture_and_no_crash() {
        let mut decoder = Decoder::new().unwrap();
        let rubbish: Vec<u8> = (0..5000u32).map(|i| ((i * 7919) >> 3) as u8).collect();
        assert!(
            decoder
                .decode(&rubbish, 1366, 768)
                .map_or(true, |p| p.is_empty())
        );
    }
}
