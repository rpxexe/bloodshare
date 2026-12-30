use crate::Picture;
use std::path::Path;
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::{HSTRING, Result};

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

/// Writes a picture as PNG.
pub fn save_png(picture: &Picture, path: &Path) -> Result<()> {
    let (width, height) = (picture.width as u32, picture.height as u32);
    let data = picture.bgr();
    // SAFETY: plain calls on live objects; `data` holds `height` rows of `3 * width` bytes.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.expect("set when the call succeeds");
        frame.Initialize(None)?;
        frame.SetSize(width, height)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(height, 3 * width, &data)?;
        frame.Commit()?;
        encoder.Commit()
    }
}

/// Reads a PNG: its width, its height, and red, green, blue and alpha of each pixel.
pub fn load_png(png: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    // SAFETY: plain calls on live objects; `png` outlives the stream, and `rgba` has the size asked.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(png)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let picture = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &decoder.GetFrame(0)?)?;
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
