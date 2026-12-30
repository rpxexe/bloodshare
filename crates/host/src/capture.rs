use crate::Picture;
use std::time::Duration;
use windows::Win32::Foundation::{E_ACCESSDENIED, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result};

/// Where a display lies on the desktop, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// The displays in use, the main one first.
pub fn displays() -> Result<Vec<Display>> {
    Ok(outputs()?.into_iter().map(|o| o.2).collect())
}

fn outputs() -> Result<Vec<(IDXGIAdapter1, IDXGIOutput, Display)>> {
    let mut all = Vec::new();
    // SAFETY: plain calls on live objects. The loops end with the error that says "no more".
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for adapter in (0..).map_while(|i| factory.EnumAdapters1(i).ok()) {
            for output in (0..).map_while(|i| adapter.EnumOutputs(i).ok()) {
                let desc = output.GetDesc()?;
                if desc.AttachedToDesktop.as_bool() {
                    let r = desc.DesktopCoordinates;
                    let display = Display {
                        left: r.left,
                        top: r.top,
                        width: r.right - r.left,
                        height: r.bottom - r.top,
                    };
                    all.push((adapter.clone(), output, display));
                }
            }
        }
    }
    // The main display is the one that starts at the origin.
    all.sort_by_key(|o| (o.2.left, o.2.top) != (0, 0));
    Ok(all)
}

/// The picture of one display. The mouse pointer is not in it.
///
/// shortcut: a display turned on its side arrives lying down. Upgrade when somebody has one.
pub struct Screen {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    output: IDXGIOutput1,
    /// Gone while Windows shows a page of its own, such as the lock screen or a prompt for an
    /// administrator, and after the resolution changes.
    duplication: Option<IDXGIOutputDuplication>,
    staging: Option<(ID3D11Texture2D, u32, u32)>,
    follow: bool,
}

impl Screen {
    /// `index` counts as [`displays`] does. The main display when there is none of that number.
    /// With `follow`, the system also sees the pages that Windows shows of its own.
    pub fn open(index: usize, follow: bool) -> Result<Self> {
        let mut all = outputs()?;
        if all.is_empty() {
            return Err(windows::core::Error::new(
                DXGI_ERROR_NOT_FOUND,
                "no display is connected",
            ));
        }
        let index = if index < all.len() { index } else { 0 };
        let (adapter, output, _) = all.swap_remove(index);
        let (mut device, mut context) = (None, None);
        // SAFETY: the out-pointers are valid for the call.
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device: ID3D11Device = device.expect("set when the call succeeds");
        Ok(Self {
            device,
            context: context.expect("set when the call succeeds"),
            output: output.cast()?,
            duplication: None,
            staging: None,
            follow,
        })
    }

    /// Waits for the screen to change and puts it in `picture`. `false` when it did not change in
    /// time, or cannot be seen at the moment.
    pub fn next(&mut self, wait: Duration, picture: &mut Picture) -> Result<bool> {
        if self.duplication.is_none() {
            if self.follow {
                crate::desktop::follow();
            }
            // SAFETY: both objects are live.
            match unsafe { self.output.DuplicateOutput(&self.device) } {
                Ok(d) => self.duplication = Some(d),
                Err(e) if is_passing(&e) => {
                    std::thread::sleep(wait);
                    return Ok(false);
                }
                Err(e) => return Err(e),
            }
        }
        let duplication = self.duplication.clone().expect("made above");
        let (mut info, mut resource) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        // SAFETY: the out-pointers are valid for the call.
        let got = unsafe {
            duplication.AcquireNextFrame(wait.as_millis() as u32, &mut info, &mut resource)
        };
        match got {
            Ok(()) => {}
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
            Err(e) if is_passing(&e) => {
                self.duplication = None;
                return Ok(false);
            }
            Err(e) => return Err(e),
        }
        // Zero means that only the mouse pointer moved.
        let copied = match resource {
            Some(r) if info.LastPresentTime != 0 => self.read(&r, picture).map(|()| true),
            _ => Ok(false),
        };
        // SAFETY: the frame acquired above is held.
        if unsafe { duplication.ReleaseFrame() }.is_err() {
            self.duplication = None;
        }
        copied
    }

    fn read(&mut self, frame: &IDXGIResource, picture: &mut Picture) -> Result<()> {
        let texture: ID3D11Texture2D = frame.cast()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `desc` is valid for the call.
        unsafe { texture.GetDesc(&mut desc) };
        let (width, height) = (desc.Width, desc.Height);
        if !matches!(self.staging, Some((_, w, h)) if (w, h) == (width, height)) {
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            desc.MiscFlags = 0;
            let mut staging = None;
            // SAFETY: `desc` and the out-pointer are valid for the call.
            unsafe {
                self.device
                    .CreateTexture2D(&desc, None, Some(&mut staging))?
            };
            self.staging = Some((staging.expect("set when the call succeeds"), width, height));
        }
        let (staging, ..) = self.staging.as_ref().expect("made above");
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: both textures have the same size and format. Desktop duplication always gives
        // 4-byte BGRA, so the mapping holds `RowPitch * height` bytes until `Unmap`.
        unsafe {
            self.context.CopyResource(staging, &texture);
            self.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let stride = mapped.RowPitch as usize;
            let bytes =
                std::slice::from_raw_parts(mapped.pData.cast::<u8>(), stride * height as usize);
            picture.fill_from_bgra(bytes, stride, width as usize, height as usize);
            self.context.Unmap(staging, 0);
        }
        Ok(())
    }
}

/// Errors that end by themselves, when the user is back on the normal desktop.
fn is_passing(e: &windows::core::Error) -> bool {
    [
        DXGI_ERROR_ACCESS_LOST,
        DXGI_ERROR_INVALID_CALL,
        DXGI_ERROR_SESSION_DISCONNECTED,
        DXGI_ERROR_MODE_CHANGE_IN_PROGRESS,
        E_ACCESSDENIED,
    ]
    .contains(&e.code())
}
