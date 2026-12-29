//! Direct3D 11: the textures Direct2D draws into, the glass shader that puts
//! them together, and a swap chain shown through DirectComposition and paced to
//! the monitor's refresh.

use windows::core::{Interface, Result};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows_numerics::Matrix3x2;

use crate::snapshot::{Backdrop, Image};

const VERTEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fullscreen_vs.cso"));
const SCENE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/scene_ps.cso"));
const FINAL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/final_ps.cso"));

pub const SURFACES: usize = 4;
pub const BUBBLES: usize = 3;
pub const SHEETS: usize = 2;

/// Frames that may wait for the screen. With one, a frame whose drawing ends
/// after the compositor's deadline halves the rate; the second gives it slack,
/// for one refresh more between input and picture while animating.
const FRAME_LATENCY: u32 = 2;

/// The shader constants; see `glass.hlsl`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Globals {
    pub window: [f32; 4],
    pub panel: [f32; 4],
    pub open: [f32; 4],
    pub tint: [f32; 4],
    pub look: [f32; 4],
    pub solid: [f32; 4],
    pub grid: [f32; 4],
    pub slide: [f32; 4],
    pub surface_rect: [[f32; 4]; SURFACES],
    pub surface_style: [[f32; 4]; SURFACES],
    pub surface_fill: [[f32; 4]; SURFACES],
    pub bubble_rect: [[f32; 4]; BUBBLES],
    pub bubble_style: [[f32; 4]; BUBBLES],
    pub sheet_rect: [[f32; 4]; SHEETS],
    pub sheet_style: [[f32; 4]; SHEETS],
    pub sheet_tint: [f32; 4],
    pub line: [f32; 4],
    pub edges: [f32; 4],
    pub left_edges: [f32; 4],
    pub extent: [f32; 4],
}

/// The layers Direct2D draws.
#[derive(Clone, Copy)]
pub enum Layer {
    Content,
    /// The content of the view being left, while it slides out.
    Previous,
    /// What lies on the floating sheets.
    Overlay,
}

fn made<T>(value: Option<T>) -> Result<T> {
    value.ok_or_else(windows::core::Error::empty)
}

struct Texture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
}

struct Drawable {
    texture: Texture,
    bitmap: ID2D1Bitmap1,
}

enum Output {
    Window {
        swapchain: IDXGISwapChain1,
        waitable: HANDLE,
        composition: IDCompositionDevice,
        _target: IDCompositionTarget,
        _visual: IDCompositionVisual,
    },
    Offscreen {
        texture: ID3D11Texture2D,
        staging: ID3D11Texture2D,
    },
}

pub struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pub factory: ID2D1Factory1,
    pub d2d: ID2D1DeviceContext,
    vertex: ID3D11VertexShader,
    scene_shader: ID3D11PixelShader,
    final_shader: ID3D11PixelShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    layers: [Drawable; 3],
    scene: Texture,
    scene_target: ID3D11RenderTargetView,
    soft: Texture,
    blurred: Texture,
    output: Output,
    out_target: ID3D11RenderTargetView,
    /// Sizes in pixels.
    pub panel: (u32, u32),
    pub window: (u32, u32),
}

/// Which driver draws: the graphics card's, or Windows' software rasteriser.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Driver {
    Hardware,
    Software,
}

/// A Direct3D device that nothing has used yet. Creating one takes tens of
/// milliseconds, so it can be done on another thread while the rest is prepared.
pub struct Device(ID3D11Device, ID3D11DeviceContext);

// SAFETY: a device is free-threaded, and its context is handed over before its
// first use: only one thread ever has the two.
unsafe impl Send for Device {}

/// The wanted driver, or the software one where that cannot be had.
pub fn device(driver: Driver) -> Result<Device> {
    create(driver).or_else(|_| create(Driver::Software))
}

fn create(driver: Driver) -> Result<Device> {
    let kind = match driver {
        Driver::Hardware => D3D_DRIVER_TYPE_HARDWARE,
        Driver::Software => D3D_DRIVER_TYPE_WARP,
    };
    let levels = [
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let (mut device, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(
            None,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT
                | D3D11_CREATE_DEVICE_SINGLETHREADED
                // No driver worker threads: less memory, and no difference for a
                // handful of draw calls.
                | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    Ok(Device(made(device)?, made(context)?))
}

fn description(width: u32, height: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

fn texture(
    device: &ID3D11Device,
    description: &D3D11_TEXTURE2D_DESC,
    pixels: Option<&[u8]>,
) -> Result<Texture> {
    let data = pixels.map(|p| D3D11_SUBRESOURCE_DATA {
        pSysMem: p.as_ptr().cast(),
        SysMemPitch: description.Width * 4,
        SysMemSlicePitch: 0,
    });
    let (mut texture, mut view) = (None, None);
    unsafe {
        device.CreateTexture2D(
            description,
            data.as_ref().map(std::ptr::from_ref),
            Some(&mut texture),
        )?;
        let texture = made(texture)?;
        device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
        Ok(Texture {
            texture,
            view: made(view)?,
        })
    }
}

fn render_target(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
) -> Result<ID3D11RenderTargetView> {
    let mut view = None;
    unsafe { device.CreateRenderTargetView(texture, None, Some(&mut view))? };
    made(view)
}

impl Gpu {
    /// `window` is shown on the screen; without one everything is drawn
    /// offscreen and read back with [`Gpu::read`].
    pub fn new(
        device: Device,
        window: Option<HWND>,
        panel: (u32, u32),
        size: (u32, u32),
        scale: f32,
    ) -> Result<Self> {
        let Device(device, context) = device;
        let dxgi: IDXGIDevice = device.cast()?;
        let factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let d2d = unsafe {
            factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?
        };
        let (mut vertex, mut scene_shader, mut final_shader) = (None, None, None);
        let (mut constants, mut sampler) = (None, None);
        unsafe {
            device.CreateVertexShader(VERTEX, None, Some(&mut vertex))?;
            device.CreatePixelShader(SCENE, None, Some(&mut scene_shader))?;
            device.CreatePixelShader(FINAL, None, Some(&mut final_shader))?;
            let buffer = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<Globals>() as u32,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            device.CreateBuffer(&buffer, None, Some(&mut constants))?;
            let state = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            device.CreateSamplerState(&state, Some(&mut sampler))?;
        }
        let layer = || -> Result<Drawable> {
            let texture = texture(&device, &description(panel.0, panel.1), None)?;
            let properties = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0 * scale,
                dpiY: 96.0 * scale,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let surface: IDXGISurface = texture.texture.cast()?;
            let bitmap = unsafe { d2d.CreateBitmapFromDxgiSurface(&surface, Some(&properties))? };
            Ok(Drawable { texture, bitmap })
        };
        let layers = [layer()?, layer()?, layer()?];
        unsafe { d2d.SetDpi(96.0 * scale, 96.0 * scale) };

        let mut mipped = description(panel.0, panel.1);
        mipped.MipLevels = 0;
        mipped.MiscFlags = D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32;
        let scene = texture(&device, &mipped, None)?;
        let scene_target = render_target(&device, &scene.texture)?;
        let black = [0, 0, 0, 255];
        let one = description(1, 1);
        let soft = texture(&device, &one, Some(&black))?;
        let blurred = texture(&device, &one, Some(&black))?;

        let (output, out_target) = match window {
            Some(window) => swapchain(&device, &dxgi, window, size)?,
            None => offscreen(&device, size)?,
        };
        Ok(Self {
            vertex: made(vertex)?,
            scene_shader: made(scene_shader)?,
            final_shader: made(final_shader)?,
            constants: made(constants)?,
            sampler: made(sampler)?,
            device,
            context,
            factory,
            d2d,
            layers,
            scene,
            scene_target,
            soft,
            blurred,
            output,
            out_target,
            panel,
            window: size,
        })
    }

    /// The screen behind the window.
    pub fn set_backdrop(&mut self, backdrop: &Backdrop) -> Result<()> {
        let upload = |i: &Image| {
            let mut d = description(i.width, i.height);
            d.BindFlags = D3D11_BIND_SHADER_RESOURCE.0 as u32;
            texture(&self.device, &d, Some(&i.pixels))
        };
        self.soft = upload(&backdrop.soft)?;
        self.blurred = upload(&backdrop.deep)?;
        Ok(())
    }

    /// Starts Direct2D drawing on a cleared layer, in logical panel coordinates.
    pub fn begin(&self, layer: Layer) {
        unsafe {
            self.d2d.SetTarget(&self.layers[layer as usize].bitmap);
            self.d2d.BeginDraw();
            self.d2d.SetTransform(&Matrix3x2::identity());
            self.d2d.Clear(Some(&D2D1_COLOR_F::default()));
        }
    }

    pub fn end(&self) -> Result<()> {
        unsafe {
            let done = self.d2d.EndDraw(None, None);
            self.d2d.SetTarget(None);
            done
        }
    }

    /// Keeps the content drawn last as the view being left.
    pub fn keep_content(&self) {
        unsafe {
            self.context.CopyResource(
                &self.layers[Layer::Previous as usize].texture.texture,
                &self.layers[Layer::Content as usize].texture.texture,
            );
        }
    }

    fn viewport(&self, size: (u32, u32)) {
        let viewport = D3D11_VIEWPORT {
            Width: size.0 as f32,
            Height: size.1 as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        unsafe { self.context.RSSetViewports(Some(&[viewport])) };
    }

    /// Runs the two glass passes into the back buffer. `mips` is needed when a
    /// sheet frosts what is under it.
    pub fn composite(&self, globals: &Globals, mips: bool) {
        let context = &self.context;
        let view = |t: &Texture| Some(t.view.clone());
        unsafe {
            context.UpdateSubresource(
                &self.constants,
                0,
                None,
                std::ptr::from_ref(globals).cast(),
                0,
                0,
            );
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertex, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));

            context.PSSetShaderResources(0, Some(&[None, None, None, None, None, None]));
            context.OMSetRenderTargets(Some(&[Some(self.scene_target.clone())]), None);
            self.viewport(self.panel);
            context.PSSetShader(&self.scene_shader, None);
            context.PSSetShaderResources(
                0,
                Some(&[
                    view(&self.soft),
                    view(&self.blurred),
                    view(&self.layers[Layer::Content as usize].texture),
                    view(&self.layers[Layer::Previous as usize].texture),
                ]),
            );
            context.Draw(3, 0);

            context.OMSetRenderTargets(Some(&[Some(self.out_target.clone())]), None);
            if mips {
                context.GenerateMips(&self.scene.view);
            }
            self.viewport(self.window);
            context.PSSetShader(&self.final_shader, None);
            context.PSSetShaderResources(
                4,
                Some(&[
                    view(&self.scene),
                    view(&self.layers[Layer::Overlay as usize].texture),
                ]),
            );
            context.Draw(3, 0);
            context.OMSetRenderTargets(None, None);
        }
    }

    /// Shows the back buffer at the next refresh.
    pub fn present(&self) -> Result<()> {
        match &self.output {
            Output::Window { swapchain, .. } => unsafe {
                swapchain.Present(1, DXGI_PRESENT(0)).ok()
            },
            Output::Offscreen { .. } => Ok(()),
        }
    }

    /// Makes the window show the swap chain. Separate, so that the first frame
    /// is there before the window is.
    pub fn commit(&self) -> Result<()> {
        match &self.output {
            Output::Window { composition, .. } => unsafe { composition.Commit() },
            Output::Offscreen { .. } => Ok(()),
        }
    }

    /// Signalled when the next frame can be drawn without queueing up.
    pub fn waitable(&self) -> Option<HANDLE> {
        match &self.output {
            Output::Window { waitable, .. } => Some(*waitable),
            Output::Offscreen { .. } => None,
        }
    }

    /// The offscreen result as premultiplied BGRA.
    pub fn read(&self) -> Result<Vec<u8>> {
        let Output::Offscreen { texture, staging } = &self.output else {
            return Err(windows::core::Error::empty());
        };
        let (w, h) = (self.window.0 as usize, self.window.1 as usize);
        let mut pixels = vec![0u8; w * h * 4];
        unsafe {
            self.context.CopyResource(staging, texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for (y, row) in pixels.chunks_exact_mut(w * 4).enumerate() {
                let source = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                std::ptr::copy_nonoverlapping(source, row.as_mut_ptr(), w * 4);
            }
            self.context.Unmap(staging, 0);
        }
        Ok(pixels)
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
        if let Output::Window { waitable, .. } = &self.output {
            let _ = unsafe { CloseHandle(*waitable) };
        }
    }
}

fn swapchain(
    device: &ID3D11Device,
    dxgi: &IDXGIDevice,
    window: HWND,
    size: (u32, u32),
) -> Result<(Output, ID3D11RenderTargetView)> {
    let description = DXGI_SWAP_CHAIN_DESC1 {
        Width: size.0,
        Height: size.1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: FRAME_LATENCY + 1,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
        ..Default::default()
    };
    unsafe {
        let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
        let swapchain = factory.CreateSwapChainForComposition(device, &description, None)?;
        let paced: IDXGISwapChain2 = swapchain.cast()?;
        paced.SetMaximumFrameLatency(FRAME_LATENCY)?;
        let waitable = paced.GetFrameLatencyWaitableObject();
        let composition: IDCompositionDevice = DCompositionCreateDevice(dxgi)?;
        let target = composition.CreateTargetForHwnd(window, true)?;
        let visual = composition.CreateVisual()?;
        visual.SetContent(&swapchain)?;
        target.SetRoot(&visual)?;
        let buffer: ID3D11Texture2D = swapchain.GetBuffer(0)?;
        let view = render_target(device, &buffer)?;
        Ok((
            Output::Window {
                swapchain,
                waitable,
                composition,
                _target: target,
                _visual: visual,
            },
            view,
        ))
    }
}

fn offscreen(device: &ID3D11Device, size: (u32, u32)) -> Result<(Output, ID3D11RenderTargetView)> {
    let mut description = description(size.0, size.1);
    let target = texture(device, &description, None)?.texture;
    description.Usage = D3D11_USAGE_STAGING;
    description.BindFlags = 0;
    description.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    let mut staging = None;
    unsafe { device.CreateTexture2D(&description, None, Some(&mut staging))? };
    let view = render_target(device, &target)?;
    Ok((
        Output::Offscreen {
            texture: target,
            staging: made(staging)?,
        },
        view,
    ))
}
