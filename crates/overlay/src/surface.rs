//! A premultiplied-alpha surface owned by the menu window.
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0},
            Direct3D11::*,
            DirectComposition::*,
            Dxgi::{Common::*, *},
        },
    },
    core::Interface,
};

pub struct Surface {
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain1,
    render_target: ID3D11RenderTargetView,
    renderer: egui_directx11::Renderer,
    // Keep the composition tree alive for the entire surface lifetime.
    _composition: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

impl Surface {
    pub fn new(window: usize, width: u32, height: u32) -> windows::core::Result<Self> {
        unsafe {
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.expect("D3D11 returned success without a device");
            let context = context.expect("D3D11 returned success without a context");
            let dxgi_device: IDXGIDevice = device.cast()?;
            let adapter = dxgi_device.GetAdapter()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let description = DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap_chain = factory.CreateSwapChainForComposition(&device, &description, None)?;
            let buffer: ID3D11Texture2D = swap_chain.GetBuffer(0)?;
            let mut render_target = None;
            device.CreateRenderTargetView(&buffer, None, Some(&mut render_target))?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
            let target = composition.CreateTargetForHwnd(HWND(window as _), true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&swap_chain)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            let renderer = egui_directx11::Renderer::new(&device)?;
            Ok(Self {
                context,
                swap_chain,
                render_target: render_target.expect("Render target missing"),
                renderer,
                _composition: composition,
                _target: target,
                _visual: visual,
            })
        }
    }

    pub fn render(
        &mut self,
        context: &egui::Context,
        output: egui::FullOutput,
    ) -> windows::core::Result<()> {
        let (output, _, _) = egui_directx11::split_output(output);
        unsafe {
            self.context
                .ClearRenderTargetView(&self.render_target, &[0., 0., 0., 0.]);
        }
        self.renderer
            .render(&self.context, &self.render_target, context, output)?;
        // A busy game GPU must not hold the menu's Windows message loop hostage.
        let result = unsafe { self.swap_chain.Present(0, DXGI_PRESENT_DO_NOT_WAIT) };
        if result == DXGI_ERROR_WAS_STILL_DRAWING {
            Ok(())
        } else {
            result.ok()
        }
    }
}
