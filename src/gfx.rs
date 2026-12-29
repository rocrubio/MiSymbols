//! Direct2D and WIC helpers: bitmaps, PNG decoding and encoding.

use windows::core::{Interface, Result};
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

use crate::win::{pcwstr, wide};

/// Needs COM to be initialised on the calling thread.
pub struct Wic(pub IWICImagingFactory);

impl Wic {
    pub fn new() -> Result<Self> {
        let factory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
        Ok(Self(factory))
    }

    /// Decodes a PNG to premultiplied BGRA pixels of the wanted size.
    pub fn decode(&self, png: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
        unsafe {
            let stream = self.0.CreateStream()?;
            stream.InitializeFromMemory(png)?;
            let decoder = self.0.CreateDecoderFromStream(
                &stream,
                std::ptr::null(),
                WICDecodeMetadataCacheOnDemand,
            )?;
            let frame = decoder.GetFrame(0)?;
            // Premultiply before scaling, or transparent pixels bleed in.
            let converter = self.0.CreateFormatConverter()?;
            converter.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            let scaler = self.0.CreateBitmapScaler()?;
            scaler.Initialize(&converter, width, height, WICBitmapInterpolationModeFant)?;
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            scaler.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
            Ok(pixels)
        }
    }

    /// A picture of premultiplied BGRA pixels, ready to save.
    pub fn from_pixels(&self, pixels: &[u8], width: u32, height: u32) -> Result<IWICBitmap> {
        unsafe {
            self.0.CreateBitmapFromMemory(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                width * 4,
                pixels,
            )
        }
    }

    pub fn save_png(&self, source: &IWICBitmap, path: &str) -> Result<()> {
        let path = wide(path);
        unsafe {
            let stream = self.0.CreateStream()?;
            stream.InitializeFromFilename(pcwstr(&path), GENERIC_WRITE.0)?;
            let encoder = self
                .0
                .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.ok_or_else(windows::core::Error::empty)?;
            frame.Initialize(None)?;
            frame.WriteSource(&source.cast::<IWICBitmapSource>()?, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()
        }
    }
}

/// A Direct2D bitmap of premultiplied BGRA pixels, one per device pixel.
pub fn bitmap(
    target: &ID2D1RenderTarget,
    pixels: &[u8],
    width: u32,
    height: u32,
    scale: f32,
) -> Result<ID2D1Bitmap> {
    let properties = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0 * scale,
        dpiY: 96.0 * scale,
    };
    unsafe {
        target.CreateBitmap(
            D2D_SIZE_U { width, height },
            Some(pixels.as_ptr().cast()),
            width * 4,
            &properties,
        )
    }
}
