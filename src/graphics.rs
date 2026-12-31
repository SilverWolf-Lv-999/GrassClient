use anyhow::{Context, Result, ensure};
use skia_safe::{
    Canvas, Color, ColorType, Surface,
    gpu::{
        self, DirectContext, Protected, SurfaceOrigin,
        d3d::{BackendContext, TextureResourceInfo},
    },
};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct3D::D3D_FEATURE_LEVEL_11_0,
            Direct3D12::*,
            DirectComposition::*,
            Dxgi::{Common::*, *},
        },
    },
    core::Interface,
};

pub struct Graphics {
    context: DirectContext,
    backend: BackendContext,
    factory: IDXGIFactory4,
    composition: IDCompositionDevice,
}

pub struct Layer {
    buffers: Vec<Surface>,
    swap: IDXGISwapChain3,
    _target: IDCompositionTarget,
}

impl Graphics {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory1()?;
            let mut index = 0;
            let backend = loop {
                let adapter = factory
                    .EnumAdapters1(index)
                    .context("No Direct3D 12 GPU found")?;
                index += 1;
                if adapter.GetDesc1()?.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                    continue;
                }
                let mut device = None;
                if D3D12CreateDevice::<_, ID3D12Device>(
                    &adapter,
                    D3D_FEATURE_LEVEL_11_0,
                    &mut device,
                )
                .is_err()
                {
                    continue;
                }
                let device = device.unwrap();
                break BackendContext {
                    queue: device.CreateCommandQueue(&Default::default())?,
                    adapter,
                    device,
                    memory_allocator: None,
                    protected_context: Protected::No,
                };
            };
            let context = gpu::direct_contexts::make_d3d(&backend, None)
                .context("Skia D3D12 initialization failed")?;
            let composition = DCompositionCreateDevice(None::<&IDXGIDevice>)?;
            Ok(Self {
                context,
                backend,
                factory,
                composition,
            })
        }
    }

    pub fn layer(&mut self, window: HWND, width: i32, height: i32) -> Result<Layer> {
        unsafe {
            let swap: IDXGISwapChain3 = self
                .factory
                .CreateSwapChainForComposition(
                    &self.backend.queue,
                    &DXGI_SWAP_CHAIN_DESC1 {
                        Width: width as u32,
                        Height: height as u32,
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                        BufferCount: 2,
                        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                        ..Default::default()
                    },
                    None,
                )?
                .cast()?;
            let mut buffers = Vec::with_capacity(2);
            for index in 0..2 {
                let target = gpu::backend_render_targets::make_d3d(
                    (width, height),
                    &TextureResourceInfo {
                        resource: swap.GetBuffer(index)?,
                        alloc: None,
                        resource_state: D3D12_RESOURCE_STATE_PRESENT,
                        format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        sample_count: 1,
                        level_count: 1,
                        sample_quality_pattern: DXGI_STANDARD_MULTISAMPLE_QUALITY_PATTERN,
                        protected: Protected::No,
                    },
                );
                buffers.push(
                    gpu::surfaces::wrap_backend_render_target(
                        &mut self.context,
                        &target,
                        SurfaceOrigin::TopLeft,
                        ColorType::RGBA8888,
                        None,
                        None,
                    )
                    .context("Skia swap chain surface creation failed")?,
                );
            }
            let visual = self.composition.CreateVisual()?;
            visual.SetContent(&swap)?;
            let target = self.composition.CreateTargetForHwnd(window, false)?;
            target.SetRoot(&visual)?;
            Ok(Layer {
                buffers,
                swap,
                _target: target,
            })
        }
    }

    pub fn commit(&mut self) -> Result<()> {
        ensure!(
            self.context.submit(gpu::SyncCpu::Yes),
            "D3D12 frame completion failed"
        );
        unsafe {
            self.composition.Commit()?;
            self.composition.WaitForCommitCompletion()?;
        }
        Ok(())
    }

    pub fn draw(
        &mut self,
        layer: &mut Layer,
        scale: f32,
        paint: impl FnOnce(&Canvas),
    ) -> Result<()> {
        let index = unsafe { layer.swap.GetCurrentBackBufferIndex() };
        let surface = &mut layer.buffers[index as usize];
        let canvas = surface.canvas();
        canvas.clear(Color::TRANSPARENT);
        canvas.save();
        canvas.scale((scale, scale));
        paint(canvas);
        canvas.restore();
        self.context.flush_surface_with_access(
            surface,
            skia_safe::surface::BackendSurfaceAccess::Present,
            &Default::default(),
        )?;
        ensure!(
            self.context.submit(gpu::SyncCpu::No),
            "D3D12 submission failed"
        );
        unsafe { layer.swap.Present(1, DXGI_PRESENT::default()).ok()? };
        Ok(())
    }
}

#[cfg(test)]
mod tests;
