//! One Windows Graphics Capture frame from a specific HWND. A covered window
//! still renders its own pixels. Never fall back to cropping a monitor.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::time::{Duration, Instant};
use windows::{
    core::{factory, Interface},
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        Imaging::{BitmapPixelFormat, SoftwareBitmap},
    },
    Storage::Streams::{Buffer, DataReader},
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION},
            Dxgi::IDXGIDevice,
        },
        System::{
            Com::CoIncrementMTAUsage,
            WinRT::{
                Direct3D11::CreateDirect3D11DeviceFromDXGIDevice,
                Graphics::Capture::IGraphicsCaptureItemInterop, RoInitialize, RoUninitialize,
                RO_INIT_MULTITHREADED,
            },
        },
    },
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

fn device() -> Result<IDirect3DDevice> {
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let mut device = None;
        unsafe {
            if D3D11CreateDevice(
                None,
                driver,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
            .is_ok()
            {
                if let Some(device) = device {
                    let dxgi: IDXGIDevice = device.cast()?;
                    return Ok(CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?);
                }
            }
        }
    }
    anyhow::bail!("Direct3D 设备不可用")
}

pub(super) fn window(hwnd: usize) -> Result<String> {
    // windows-rs caches agile WinRT factories for the process lifetime.
    // Keep one matching MTA reference across captures, even when Tokio
    // retires the last blocking thread. Otherwise the next IsSupported()
    // can call a factory unloaded by the previous RoUninitialize().
    static MTA: std::sync::LazyLock<windows::core::Result<()>> =
        std::sync::LazyLock::new(|| unsafe { CoIncrementMTAUsage().map(|_| ()) });
    MTA.as_ref().map_err(Clone::clone)?;
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let _apartment = Apartment;
    ensure!(GraphicsCaptureSession::IsSupported()?, "窗口捕获不可用");
    let factory = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { factory.CreateForWindow(HWND(hwnd as _))? };
    let size = item.Size()?;
    let (w, h) = (size.Width, size.Height);
    ensure!(
        w > 0 && h > 0 && i64::from(w) * i64::from(h) <= 16_777_216,
        "窗口尺寸异常"
    );
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &device()?,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        1,
        size,
    )?;
    let session = pool.CreateCaptureSession(&item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    session.StartCapture()?;
    let bitmap = (|| -> Result<_> {
        let start = Instant::now();
        loop {
            if let Ok(frame) = pool.TryGetNextFrame() {
                let content = frame.ContentSize()?;
                ensure!(
                    content.Width > 0
                        && content.Height > 0
                        && content.Width <= w
                        && content.Height <= h,
                    "窗口尺寸已变化"
                );
                let bitmap =
                    SoftwareBitmap::CreateCopyFromSurfaceAsync(&frame.Surface()?)?.join()?;
                frame.Close()?;
                return Ok((bitmap, content));
            }
            ensure!(start.elapsed() < Duration::from_secs(2), "等待窗口画面超时");
            std::thread::sleep(Duration::from_millis(16));
        }
    })();
    session.Close()?;
    pool.Close()?;
    let (bitmap, content) = bitmap?;
    ensure!(
        bitmap.BitmapPixelFormat()? == BitmapPixelFormat::Bgra8
            && bitmap.PixelWidth()? == w
            && bitmap.PixelHeight()? == h,
        "窗口图像格式异常"
    );
    let buffer = Buffer::Create((w * h * 4) as u32)?;
    bitmap.CopyToBuffer(&buffer)?;
    let mut pixels = vec![0; buffer.Length()? as usize];
    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut pixels)?;
    // The DWM frame can exclude invisible resize borders. Never encode the
    // undefined padding outside the frame's actual content rectangle.
    let stride = w as usize * 4;
    let row = content.Width as usize * 4;
    ensure!(pixels.len() == stride * h as usize, "窗口数据不完整");
    if row < stride {
        for y in 1..content.Height as usize {
            pixels.copy_within(y * stride..y * stride + row, y * row);
        }
    }
    pixels.truncate(row * content.Height as usize);
    encode(content.Width as u32, content.Height as u32, &pixels)
}

fn encode(w: u32, h: u32, bgra: &[u8]) -> Result<String> {
    ensure!(bgra.len() == (w * h * 4) as usize, "窗口数据不完整");
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for pixel in bgra.chunks_exact(4) {
        rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
    }
    let first = rgb.get(..3).context("窗口为空")?;
    ensure!(rgb.chunks_exact(3).any(|p| p != first), "画面为空或受保护");
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header()?.write_image_data(&rgb)?;
    ensure!(bytes.len() <= 15 * 1024 * 1024, "窗口画面过大");
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_blank_or_short_frames_and_converts_bgra() {
        assert!(encode(2, 1, &[0; 8]).is_err());
        assert!(encode(2, 1, &[1, 2, 3]).is_err());
        let url = encode(2, 1, &[3, 2, 1, 255, 6, 5, 4, 255]).unwrap();
        let bytes = STANDARD
            .decode(url.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut rgb = [0; 6];
        reader.next_frame(&mut rgb).unwrap();
        assert_eq!(rgb, [1, 2, 3, 4, 5, 6]);
    }
}
