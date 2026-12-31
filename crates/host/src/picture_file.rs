use crate::Picture;
use std::path::Path;
use windows::Win32::Foundation::{E_INVALIDARG, E_OUTOFMEMORY, GENERIC_WRITE};
use windows::Win32::Graphics::Gdi::{HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, IStream,
    STREAM_SEEK_END, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, Interface, Result};

impl Picture {
    /// The way back from [`Self::fill_from_bgra`]: packed rows of blue, green and red.
    fn bgr(&self) -> Vec<u8> {
        let mut to = Vec::with_capacity(self.width * self.height * 3);
        for (i, y) in self.luma.iter().enumerate() {
            let (row, x) = (i / self.width, i % self.width);
            let at = row / 2 * self.width + (x & !1);
            let c = 298 * (i32::from(*y) - 16);
            let u = i32::from(self.chroma[at]) - 128;
            let v = i32::from(self.chroma[at + 1]) - 128;
            for n in [541 * u, -55 * u - 136 * v, 459 * v] {
                to.push(((c + n + 128) >> 8).clamp(0, 255) as u8);
            }
        }
        to
    }
}

/// The most pixels of a picture on the clipboard: more than the largest screens have.
const MAX_PIXELS: u64 = 40_000_000;

/// A picture as the clipboard has it: rows of blue, green and red from the top, each filled up to
/// a multiple of four bytes.
#[derive(Hash)]
pub(crate) struct Pixels {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bgr: Vec<u8>,
}

impl Pixels {
    pub(crate) fn stride(width: u32) -> u32 {
        (width * 3).next_multiple_of(4)
    }

    /// `picture` must be a bitmap that stays while this runs.
    ///
    /// shortcut: what can be seen through becomes solid. Upgrade by taking the format "PNG", which
    /// some programs copy as well.
    pub(crate) fn from_bitmap(picture: HBITMAP) -> Result<Self> {
        // SAFETY: plain calls on live objects.
        unsafe {
            let bitmap = factory()?.CreateBitmapFromHBITMAP(
                picture,
                HPALETTE::default(),
                WICBitmapIgnoreAlpha,
            )?;
            Self::copy(&bitmap.cast()?)
        }
    }

    /// `png` comes from the other computer. Nothing but PNG is tried.
    pub(crate) fn from_png(png: &[u8]) -> Result<Self> {
        if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: `png` outlives the decoder.
        unsafe { Self::copy(&decode(&factory()?, png)?) }
    }

    unsafe fn copy(from: &IWICBitmapSource) -> Result<Self> {
        // SAFETY: plain calls on live objects, and `bgr` has the size asked.
        unsafe {
            let (mut width, mut height) = (0, 0);
            from.GetSize(&mut width, &mut height)?;
            if u64::from(width) * u64::from(height) > MAX_PIXELS {
                return Err(E_INVALIDARG.into());
            }
            let stride = Self::stride(width);
            let mut bgr = vec![0; stride as usize * height as usize];
            WICConvertBitmapSource(&GUID_WICPixelFormat24bppBGR, from)?.CopyPixels(
                std::ptr::null(),
                stride,
                &mut bgr,
            )?;
            Ok(Self { width, height, bgr })
        }
    }

    pub(crate) fn to_png(&self) -> Result<Vec<u8>> {
        // SAFETY: plain calls on live objects; `png` has room for what is read.
        unsafe {
            let stream = SHCreateMemStream(None).ok_or(E_OUTOFMEMORY)?;
            let stride = Self::stride(self.width);
            encode(
                &factory()?,
                &stream,
                (self.width, self.height),
                stride,
                &self.bgr,
            )?;
            let mut size = 0;
            stream.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            let mut png = vec![0; size as usize];
            let mut read = 0;
            stream
                .Read(png.as_mut_ptr().cast(), size as u32, Some(&mut read))
                .ok()?;
            png.truncate(read as usize);
            Ok(png)
        }
    }
}

fn factory() -> Result<IWICImagingFactory> {
    // SAFETY: plain calls.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

/// `data` must hold rows of `stride` bytes of blue, green and red.
unsafe fn encode(
    factory: &IWICImagingFactory,
    to: &IStream,
    (width, height): (u32, u32),
    stride: u32,
    data: &[u8],
) -> Result<()> {
    // SAFETY: plain calls on live objects.
    unsafe {
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(to, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.expect("set when the call succeeds");
        frame.Initialize(None)?;
        frame.SetSize(width, height)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(height, stride, data)?;
        frame.Commit()?;
        encoder.Commit()
    }
}

/// `png` must outlive what comes out.
unsafe fn decode(factory: &IWICImagingFactory, png: &[u8]) -> Result<IWICBitmapSource> {
    // SAFETY: plain calls on live objects.
    unsafe {
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(png)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        decoder.GetFrame(0)?.cast()
    }
}

/// Writes a picture as PNG.
pub fn save_png(picture: &Picture, path: &Path) -> Result<()> {
    let (width, height) = (picture.width as u32, picture.height as u32);
    let data = picture.bgr();
    // SAFETY: plain calls on live objects; `data` holds `height` rows of `3 * width` bytes.
    unsafe {
        let factory = factory()?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        encode(&factory, &stream, (width, height), 3 * width, &data)
    }
}

/// Reads a PNG: its width, its height, and red, green, blue and alpha of each pixel.
pub fn load_png(png: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    // SAFETY: plain calls on live objects; `png` outlives the decoder, and `rgba` has the size
    // asked.
    unsafe {
        let picture = decode(&factory()?, png)?;
        let picture = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &picture)?;
        let (mut width, mut height) = (0, 0);
        picture.GetSize(&mut width, &mut height)?;
        let mut rgba = vec![0; width as usize * height as usize * 4];
        picture.CopyPixels(std::ptr::null(), width * 4, &mut rgba)?;
        Ok((width, height, rgba))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_back_and_a_png_is_written() {
        let mut p = Picture::default();
        for bgr in [[0, 0, 0], [255, 255, 255], [20, 40, 200], [250, 10, 30]] {
            let row = [bgr[0], bgr[1], bgr[2], 255].repeat(4);
            p.fill_from_bgra(&row.repeat(2), 16, 4, 2);
            for (got, want) in p.bgr().iter().zip(bgr.repeat(8)) {
                assert!(got.abs_diff(want) < 6, "{bgr:?}: {got} for {want}");
            }
        }
        let path = std::env::temp_dir().join(format!("bloodshare-{}.png", std::process::id()));
        save_png(&p, &path).unwrap();
        let file = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(file.starts_with(b"\x89PNG"));
        assert_eq!(file[16..24], [0, 0, 0, 4, 0, 0, 0, 2]);
        let (width, height, rgba) = load_png(&file).unwrap();
        assert_eq!((width, height, rgba[3]), (4, 2, 255));
        assert!(rgba[0].abs_diff(30) < 6 && rgba[2].abs_diff(250) < 6);
        assert!(load_png(b"no picture").is_err());
    }
}
