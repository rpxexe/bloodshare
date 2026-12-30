use crate::Packet;
use crate::codec::{sample, start, video_type};
use std::path::Path;
use std::time::Duration;
use windows::Win32::Media::MediaFoundation::*;
use windows::core::{HSTRING, Result};

/// Writes the pictures of a session to an MP4 file as they came, so it costs next to no work.
///
/// shortcut: pictures only. Upgrade with sound when somebody misses it.
pub struct Recorder {
    writer: IMFSinkWriter,
    stream: u32,
    /// The last picture waits, as only the next one tells how long it was seen.
    last: Option<(IMFSample, Duration)>,
}

impl Recorder {
    /// `first` must be a key frame, and the first that is given to [`Self::add`].
    pub fn start(path: &Path, width: usize, height: usize, first: &Packet) -> Result<Self> {
        start()?;
        // SAFETY: plain calls on live objects.
        unsafe {
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, None)?;
            let format = video_type(&MFVideoFormat_H264, width, height, 30)?;
            format.SetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &settings(&first.data))?;
            let stream = writer.AddStream(&format)?;
            writer.SetInputMediaType(stream, &format, None)?;
            writer.BeginWriting()?;
            Ok(Self {
                writer,
                stream,
                last: None,
            })
        }
    }

    /// `at` counts from the start of the recording.
    pub fn add(&mut self, packet: &Packet, at: Duration) -> Result<()> {
        self.write_last(at)?;
        let s = sample(packet.data.len(), &[&packet.data])?;
        // SAFETY: plain calls on a live object.
        unsafe {
            s.SetSampleTime(ticks(at))?;
            if packet.key_frame {
                s.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
            }
        }
        self.last = Some((s, at));
        Ok(())
    }

    fn write_last(&mut self, until: Duration) -> Result<()> {
        let Some((s, at)) = self.last.take() else {
            return Ok(());
        };
        let length = until.saturating_sub(at).max(Duration::from_millis(1));
        // SAFETY: plain calls on live objects.
        unsafe {
            s.SetSampleDuration(ticks(length))?;
            self.writer.WriteSample(self.stream, &s)
        }
    }

    /// Without this the file cannot be played.
    pub fn finish(mut self) -> Result<()> {
        let end = self.last.as_ref().map(|l| l.1).unwrap_or_default();
        self.write_last(end + Duration::from_millis(33))?;
        // SAFETY: a plain call on a live object.
        unsafe { self.writer.Finalize() }
    }
}

/// Windows counts in units of 100 ns.
fn ticks(d: Duration) -> i64 {
    (d.as_nanos() / 100) as i64
}

/// The parts of a key frame that say how the rest is to be read (SPS and PPS), each after its
/// start code.
fn settings(data: &[u8]) -> Vec<u8> {
    let starts: Vec<_> = data
        .windows(3)
        .enumerate()
        .filter(|(_, w)| *w == [0, 0, 1])
        .map(|(i, _)| i + 3)
        .collect();
    let mut all = Vec::new();
    for (n, from) in starts.iter().enumerate() {
        let to = starts.get(n + 1).map_or(data.len(), |next| next - 3);
        let mut part = &data[*from..to];
        // A longer start code of the next part begins with one more zero.
        while let [rest @ .., 0] = part {
            part = rest;
        }
        if part.first().is_some_and(|b| matches!(b & 31, 7 | 8)) {
            all.extend([0, 0, 0, 1]);
            all.extend(part);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Encoder, Picture};

    #[test]
    fn a_recording_has_all_pictures_at_their_times() {
        let (w, h) = (320, 180);
        let mut encoder = Encoder::new(w, h, 30, 1_000_000).unwrap();
        let path = std::env::temp_dir().join(format!("bloodshare-{}.mp4", std::process::id()));
        let mut recorder = None;
        // A gap of a second, as when nothing moves on the screen.
        let times = [0, 33, 66, 1066, 1100].map(Duration::from_millis);
        for (i, at) in times.into_iter().enumerate() {
            let picture = Picture {
                width: w,
                height: h,
                luma: vec![40 * i as u8 + 16; w * h],
                chroma: vec![128; w * h / 2],
            };
            for p in encoder.encode(&picture).unwrap() {
                let r = recorder.get_or_insert_with(|| Recorder::start(&path, w, h, &p).unwrap());
                r.add(&p, at).unwrap();
            }
        }
        recorder.unwrap().finish().unwrap();
        let mut seen = Vec::new();
        // SAFETY: plain calls on live objects, and the out-pointers are valid for each call.
        unsafe {
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_path()), None).unwrap();
            loop {
                let (mut flags, mut at, mut s) = (0, 0, None);
                let video = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
                reader
                    .ReadSample(
                        video,
                        0,
                        None,
                        Some(&mut flags),
                        Some(&mut at),
                        Some(&mut s),
                    )
                    .unwrap();
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    break;
                }
                if s.is_some() {
                    seen.push(at / 10_000);
                }
            }
        }
        std::fs::remove_file(path).unwrap();
        assert_eq!(seen.len(), times.len(), "{seen:?}");
        for (got, want) in seen.iter().zip(times) {
            assert!(got.abs_diff(want.as_millis() as i64) <= 2, "{seen:?}");
        }
    }
}
