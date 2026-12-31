//! Veluna's living wallpaper: folded silk in the colours of the hour, and the
//! V of Veluna in glass before it, behind the desktop's icons.
//!
//! It runs in a process of its own (`veluna.exe --wallpaper <dock>`), so
//! nothing it does can slow or stop the dock. Frames are drawn only while the
//! desktop can be seen: a window that covers it, energy saver or a locked
//! session leave the last frame standing at no cost.

use std::{
    os::windows::process::CommandExt,
    process::{Child, Command},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use veluna_shell::{log, power, system};
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM},
        Graphics::{
            Direct3D::{
                D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
                D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
                Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile},
                ID3DBlob,
            },
            Direct3D11::*,
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Dxgi::{
                Common::{
                    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM,
                    DXGI_FORMAT_R16G16_SNORM, DXGI_SAMPLE_DESC,
                },
                DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
                DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice1,
                IDXGIFactory2, IDXGISwapChain1,
            },
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            Threading::{CREATE_NO_WINDOW, IDLE_PRIORITY_CLASS, OpenProcess, PROCESS_SYNCHRONIZE},
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, Interface, Owned, PCSTR, s, w},
};

mod panes;
mod scene;
pub mod still;

use panes::Panes;
use scene::{Palette, Scene};

use crate::glass_board::{Board, Glass, SLOTS};

pub const FLAG: &str = "--wallpaper";
const SHADER: &[u8] = include_bytes!("wallpaper/ipak.hlsl");
/// `Present` says so when nothing of it reaches a screen.
const DXGI_STATUS_OCCLUDED: windows::core::HRESULT = windows::core::HRESULT(0x087A_0001);
/// Frames a second it moves at, or a little more: as many as a usual screen
/// shows, so the wave never steps.
const RATE: u32 = 60;
/// How often it is asked whether the desktop can be seen.
const LOOK: Duration = Duration::from_millis(400);
/// The V has come, or the colours have turned into others.
const ARRIVED: Duration = Duration::from_secs(5);
/// An end sooner than this counts as a failure, and so many are enough.
const SETTLED: Duration = Duration::from_secs(20);
const TRIES: u32 = 4;
/// Shortest time between two starts.
const AGAIN: Duration = Duration::from_secs(3);
/// Share of the screen's work area a window must cover to hide the desktop.
const COVERED: f64 = 0.94;

/// The silk's width at most: it is soft, so past this more pixels only cost.
const WIDEST: u32 = 1920;
/// How finely the silk is drawn, from the best on. It steps down by itself
/// when the graphics card cannot keep up.
const FINENESS: [f32; 4] = [1.0, 0.75, 0.55, 0.4];
/// The height and width the V reaches from its middle, in its half widths.
const REACH: (f32, f32) = (1.75, 1.45);

/// A picture the silk is drawn to, with its smaller copies for the blur.
struct Cloth {
    size: (u32, u32),
    target: ID3D11RenderTargetView,
    seen: ID3D11ShaderResourceView,
}

struct Painter {
    context: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    device: ID3D11Device,
    view: ID3D11RenderTargetView,
    constants: ID3D11Buffer,
    cover: ID3D11VertexShader,
    silk: ID3D11PixelShader,
    plain: ID3D11PixelShader,
    glass: ID3D11PixelShader,
    panes: ID3D11PixelShader,
    pieces: ID3D11Buffer,
    outline: ID3D11ShaderResourceView,
    even: ID3D11SamplerState,
    cloth: Cloth,
    /// The finished picture, for glass that lies over the V. Made when the
    /// first such glass comes.
    finished: std::cell::OnceCell<(ID3D11Texture2D, ID3D11ShaderResourceView)>,
    /// Asks the card how long a frame took: whether the clock held, and its
    /// readings before and after. Asked again once it has answered.
    clock: [ID3D11Query; 3],
    asking: std::cell::Cell<bool>,
    size: (u32, u32),
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let (mut code, mut errors) = (None, None);
    // SAFETY: The source is a constant and the outputs are owned here.
    unsafe {
        let done = D3DCompile(
            SHADER.as_ptr().cast(),
            SHADER.len(),
            s!("ipak.hlsl"),
            None,
            None,
            entry,
            target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        );
        if let Err(error) = done {
            let text = errors.map(|errors: ID3DBlob| {
                String::from_utf8_lossy(std::slice::from_raw_parts(
                    errors.GetBufferPointer().cast::<u8>(),
                    errors.GetBufferSize(),
                ))
                .into_owned()
            });
            return Err(error).context(text.unwrap_or_default());
        }
    }
    code.context("no shader")
}

fn code(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: The blob owns that many bytes for as long as it is borrowed.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

impl Painter {
    fn new(window: HWND, size: (u32, u32), fineness: f32) -> Result<Self> {
        // SAFETY: Plain Direct3D set up on one thread; every description and
        // buffer outlives its call.
        unsafe {
            let (mut device, mut context) = (None, None);
            let mut create = |kind| {
                D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            };
            // Without a graphics card a moving wallpaper would cost the
            // processor too much; only the tests may draw it that way.
            create(D3D_DRIVER_TYPE_HARDWARE).or_else(|error| {
                if cfg!(test) {
                    create(D3D_DRIVER_TYPE_WARP)
                } else {
                    Err(error)
                }
            })?;
            let device: ID3D11Device = device.context("no device")?;
            let context = context.context("no context")?;
            let dxgi: IDXGIDevice1 = device.cast()?;
            // One frame in flight: no queue of finished frames held in memory.
            dxgi.SetMaximumFrameLatency(1)?;
            // Everything on screen goes before a wallpaper.
            let _ = dxgi.SetGPUThreadPriority(-7);
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let swap = factory.CreateSwapChainForHwnd(
                &device,
                window,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.0,
                    Height: size.1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    ..Default::default()
                },
                None,
                None,
            )?;
            let mut view = None;
            let buffer: ID3D11Texture2D = swap.GetBuffer(0)?;
            device.CreateRenderTargetView(&buffer, None, Some(&mut view))?;
            let numbers = |size: usize| -> Result<ID3D11Buffer> {
                let mut buffer = None;
                device.CreateBuffer(
                    &D3D11_BUFFER_DESC {
                        ByteWidth: size as u32,
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                        ..Default::default()
                    },
                    None,
                    Some(&mut buffer),
                )?;
                buffer.context("no constants")
            };
            let vertex = |entry| -> Result<ID3D11VertexShader> {
                let mut shader = None;
                device.CreateVertexShader(
                    code(&compile(entry, s!("vs_4_0"))?),
                    None,
                    Some(&mut shader),
                )?;
                shader.context("no shader")
            };
            let pixel = |entry| -> Result<ID3D11PixelShader> {
                let mut shader = None;
                device.CreatePixelShader(
                    code(&compile(entry, s!("ps_4_0"))?),
                    None,
                    Some(&mut shader),
                )?;
                shader.context("no shader")
            };
            let mut faces = None;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    ScissorEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut faces),
            )?;
            context.RSSetState(faces.as_ref());
            let mut even = None;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: D3D11_FLOAT32_MAX,
                    ..Default::default()
                },
                Some(&mut even),
            )?;
            let query = |kind| -> Result<ID3D11Query> {
                let mut query = None;
                device.CreateQuery(
                    &D3D11_QUERY_DESC {
                        Query: kind,
                        MiscFlags: 0,
                    },
                    Some(&mut query),
                )?;
                query.context("no query")
            };
            Ok(Self {
                clock: [
                    query(D3D11_QUERY_TIMESTAMP_DISJOINT)?,
                    query(D3D11_QUERY_TIMESTAMP)?,
                    query(D3D11_QUERY_TIMESTAMP)?,
                ],
                asking: std::cell::Cell::new(false),
                cover: vertex(s!("cover"))?,
                silk: pixel(s!("silk"))?,
                plain: pixel(s!("plain"))?,
                glass: pixel(s!("glass"))?,
                panes: pixel(s!("panes"))?,
                pieces: numbers(size_of::<panes::Constants>())?,
                outline: Self::outline(&device)?,
                cloth: Self::cloth(&device, size, fineness)?,
                finished: std::cell::OnceCell::new(),
                even: even.context("no sampler")?,
                view: view.context("no view")?,
                constants: numbers(size_of::<scene::Constants>())?,
                context,
                swap,
                device,
                size,
            })
        }
    }

    /// The mark's outline as distances, worked out once.
    fn outline(device: &ID3D11Device) -> Result<ID3D11ShaderResourceView> {
        let (width, height) = scene::OUTLINE;
        let map = scene::outline();
        // SAFETY: The picture is as large as described and outlives the call.
        unsafe {
            let (mut picture, mut seen) = (None, None);
            device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: width as u32,
                    Height: height as u32,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R16G16_SNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_IMMUTABLE,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ..Default::default()
                },
                Some(&D3D11_SUBRESOURCE_DATA {
                    pSysMem: map.as_ptr().cast(),
                    SysMemPitch: (width * size_of::<[i16; 2]>()) as u32,
                    SysMemSlicePitch: 0,
                }),
                Some(&mut picture),
            )?;
            device.CreateShaderResourceView(
                &picture.context("no outline")?,
                None,
                Some(&mut seen),
            )?;
            seen.context("no outline")
        }
    }

    fn cloth(device: &ID3D11Device, screen: (u32, u32), fineness: f32) -> Result<Cloth> {
        let width = (screen.0.min(WIDEST) as f32 * fineness).round().max(64.0);
        let height = (width * screen.1 as f32 / screen.0 as f32).round().max(1.0);
        let size = (width as u32, height as u32);
        // SAFETY: Resources of this device, described by values that live here.
        unsafe {
            let (mut picture, mut target, mut seen) = (None, None, None);
            device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: size.0,
                    Height: size.1,
                    MipLevels: 0,
                    ArraySize: 1,
                    // Ten bits a colour: dark silk shows no bands.
                    Format: DXGI_FORMAT_R10G10B10A2_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                    MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut picture),
            )?;
            let picture = picture.context("no cloth")?;
            device.CreateRenderTargetView(&picture, None, Some(&mut target))?;
            device.CreateShaderResourceView(&picture, None, Some(&mut seen))?;
            Ok(Cloth {
                size,
                target: target.context("no cloth")?,
                seen: seen.context("no cloth")?,
            })
        }
    }

    /// A copy of the screen's picture with smaller ones for the blur.
    fn finished(&self) -> Result<&(ID3D11Texture2D, ID3D11ShaderResourceView)> {
        if let Some(made) = self.finished.get() {
            return Ok(made);
        }
        // SAFETY: Resources of this device, described by values that live here.
        let made = unsafe {
            let (mut picture, mut seen) = (None, None);
            self.device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: self.size.0,
                    Height: self.size.1,
                    // Down to a sixteenth: no frost here asks for less.
                    MipLevels: 5,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                    MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut picture),
            )?;
            let picture = picture.context("no copy")?;
            self.device.CreateShaderResourceView(&picture, None, Some(&mut seen))?;
            (picture, seen.context("no copy")?)
        };
        Ok(self.finished.get_or_init(|| made))
    }

    /// Draws the silk finer or coarser from now on.
    fn weave(&mut self, fineness: f32) -> Result<()> {
        self.cloth = Self::cloth(&self.device, self.size, fineness)?;
        Ok(())
    }

    fn draw(&self, scene: &Scene, panes: &Panes, pointer: [f32; 2]) -> Result<()> {
        let real = |(width, height): (u32, u32)| [width as f32, height as f32];
        let (screen, cloth) = (real(self.size), real(self.cloth.size));
        let constants = scene.constants(screen, cloth);
        let whole = |(width, height): (u32, u32)| RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        // Only the square the V can reach pays for its glass.
        let [x, y, half, _] = constants.mark;
        let reach = RECT {
            left: ((x - half * REACH.0).floor() as i32).max(0),
            top: ((y - half * REACH.1).floor() as i32).max(0),
            right: ((x + half * REACH.0).ceil() as i32).min(self.size.0 as i32),
            bottom: ((y + half * REACH.1).ceil() as i32).min(self.size.1 as i32),
        };
        let context = &self.context;
        // SAFETY: Resources of this device, used on its only thread; the
        // constants are as large as their buffer.
        unsafe {
            let place = |[width, height]: [f32; 2]| {
                context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                    Width: width,
                    Height: height,
                    MaxDepth: 1.0,
                    ..Default::default()
                }]));
            };
            context.UpdateSubresource(
                &self.constants,
                0,
                None,
                (&raw const constants).cast(),
                0,
                0,
            );
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.even.clone())]));
            context.VSSetShader(&self.cover, None);
            // The silk, which must not be read while it is drawn to.
            context.PSSetShaderResources(0, Some(&[None, None]));
            context.OMSetRenderTargets(Some(&[Some(self.cloth.target.clone())]), None);
            place(cloth);
            context.RSSetScissorRects(Some(&[whole(self.cloth.size)]));
            context.PSSetShader(&self.silk, None);
            context.Draw(3, 0);
            // The screen: the silk, then the V before it.
            context.OMSetRenderTargets(Some(&[Some(self.view.clone())]), None);
            context.GenerateMips(&self.cloth.seen);
            context.PSSetShaderResources(
                0,
                Some(&[Some(self.cloth.seen.clone()), Some(self.outline.clone())]),
            );
            place(screen);
            context.RSSetScissorRects(Some(&[whole(self.size)]));
            context.PSSetShader(&self.plain, None);
            context.Draw(3, 0);
            context.RSSetScissorRects(Some(&[reach]));
            context.PSSetShader(&self.glass, None);
            context.Draw(3, 0);
            // Veluna's own glass, only where there is some. Over the V, and the
            // shade it throws, the glass has to bend them too.
            let marked = |[left, top, right, bottom]: &[i32; 4]| {
                constants.pointer[2] > 0.0
                    && *left < reach.right
                    && *right > reach.left
                    && *top < reach.bottom
                    && *bottom > reach.top
            };
            let (over, beside): (Vec<_>, Vec<_>) =
                panes.regions(self.size).into_iter().partition(marked);
            if over.is_empty() && beside.is_empty() {
                return Ok(());
            }
            let pointer = [pointer[0] * screen[0], pointer[1] * screen[1]];
            context.PSSetConstantBuffers(1, Some(&[Some(self.pieces.clone())]));
            let lay = |regions: Vec<[i32; 4]>, picture: (f32, bool)| {
                let pieces = panes.constants(pointer, picture);
                context.UpdateSubresource(
                    &self.pieces,
                    0,
                    None,
                    (&raw const pieces).cast(),
                    0,
                    0,
                );
                for [left, top, right, bottom] in regions {
                    context.RSSetScissorRects(Some(&[RECT { left, top, right, bottom }]));
                    context.Draw(3, 0);
                }
            };
            context.PSSetShader(&self.panes, None);
            if !over.is_empty() {
                // Copied before any glass is laid.
                let (picture, seen) = self.finished()?;
                let shown: ID3D11Resource = self.view.GetResource()?;
                context.PSSetShaderResources(0, Some(&[None]));
                context.CopySubresourceRegion(picture, 0, 0, 0, 0, &shown, 0, None);
                context.GenerateMips(seen);
                context.PSSetShaderResources(0, Some(&[Some(seen.clone())]));
                lay(over, (1.0, true));
                context.PSSetShaderResources(0, Some(&[Some(self.cloth.seen.clone())]));
            }
            if !beside.is_empty() {
                lay(beside, (constants.mark[3], false));
            }
        }
        Ok(())
    }

    /// Draws a frame and says how long an earlier one kept the card busy, in
    /// seconds, when it has just learned that.
    fn draw_timed(
        &self,
        scene: &Scene,
        panes: &Panes,
        pointer: [f32; 2],
    ) -> Result<Option<f32>> {
        let [held, before, after] = &self.clock;
        if !self.asking.get() {
            // SAFETY: Queries of this device, begun and ended in order.
            unsafe {
                self.context.Begin(held);
                self.context.End(before);
                self.draw(scene, panes, pointer)?;
                self.context.End(after);
                self.context.End(held);
            }
            self.asking.set(true);
            return Ok(None);
        }
        self.draw(scene, panes, pointer)?;
        let mut held_for = D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default();
        let (mut from, mut to) = (0u64, 0u64);
        // SAFETY: Each answer is as large as its query says; asking does not
        // wait. A null pointer says whether the last one is there.
        unsafe {
            let ask = |query: &ID3D11Query, answer: *mut std::ffi::c_void, size: usize| {
                self.context.GetData(
                    query,
                    Some(answer),
                    size as u32,
                    D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32,
                )
            };
            held_for.Frequency = 0;
            let known = ask(held, (&raw mut held_for).cast(), size_of_val(&held_for)).is_ok()
                && held_for.Frequency != 0;
            if !known {
                return Ok(None);
            }
            self.asking.set(false);
            let read = ask(before, (&raw mut from).cast(), 8).is_ok()
                && ask(after, (&raw mut to).cast(), 8).is_ok();
            let sound = read && from != 0 && to > from && !held_for.Disjoint.as_bool();
            Ok(sound.then(|| ((to - from) as f64 / held_for.Frequency as f64) as f32))
        }
    }

    /// Shows the frame; `true` when there is no screen to see it on.
    fn present(&self, every: u32) -> Result<bool> {
        // SAFETY: This thread's own swap chain; waits for the screen.
        unsafe {
            let shown = self.swap.Present(every, DXGI_PRESENT(0));
            shown.ok()?;
            self.device.GetDeviceRemovedReason()?;
            Ok(shown == DXGI_STATUS_OCCLUDED)
        }
    }
}

/// Keeps the wallpaper's process running from the dock, or ends it.
#[derive(Default)]
pub struct Runner {
    child: Option<Child>,
    started: Option<Instant>,
    /// Times in a row it ended soon after it started.
    failed: u32,
}

/// A moving wallpaper is wanted, so the still one is not what is seen.
static PLAYING: AtomicBool = AtomicBool::new(false);

pub fn playing() -> bool {
    PLAYING.load(Ordering::Relaxed)
}

impl Runner {
    /// Called after every event of the dock; asks Windows one thing at most.
    pub fn keep(&mut self, wanted: bool) {
        PLAYING.store(wanted, Ordering::Relaxed);
        if !wanted {
            self.stop();
            self.failed = 0;
            return;
        }
        if let Some(child) = &mut self.child {
            if matches!(child.try_wait(), Ok(None)) {
                return;
            }
            self.child = None;
            crate::glass_board::alone();
            let lasted = self.started.map_or(Duration::ZERO, |at| at.elapsed());
            self.failed = if lasted < SETTLED { self.failed + 1 } else { 0 };
        }
        // It ends by itself when the screen changes or Explorer restarts,
        // and is started again; one that cannot run is let be.
        if self.failed >= TRIES || self.started.is_some_and(|at| at.elapsed() < AGAIN) {
            return;
        }
        self.started = Some(Instant::now());
        crate::glass_board::ready();
        let child = std::env::current_exe().and_then(|exe| {
            Command::new(exe)
                .args([FLAG, &std::process::id().to_string()])
                .creation_flags(CREATE_NO_WINDOW.0 | IDLE_PRIORITY_CLASS.0)
                .spawn()
        });
        match child {
            Ok(child) => self.child = Some(child),
            Err(error) => {
                self.failed += 1;
                log::line(&format!("jonli fon ishga tushmadi: {error}"));
            }
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
            crate::glass_board::alone();
            self.started = None;
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The window behind the desktop's icons, which draws the still wallpaper.
/// Explorer makes it when asked with a message of its own.
pub fn behind_icons() -> Option<HWND> {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` points to the caller's variable during the call.
        unsafe {
            if FindWindowExW(Some(window), None, w!("SHELLDLL_DefView"), None).is_ok() {
                *(found.0 as *mut Option<HWND>) =
                    FindWindowExW(None, Some(window), w!("WorkerW"), None).ok();
            }
        }
        true.into()
    }
    // SAFETY: Messages to Explorer's desktop with a time limit, and lookups.
    unsafe {
        let desktop = FindWindowW(w!("Progman"), None).ok()?;
        for wparam in [0, 0xD] {
            SendMessageTimeoutW(
                desktop,
                0x052C,
                WPARAM(wparam),
                LPARAM(isize::from(wparam != 0)),
                SMTO_ABORTIFHUNG,
                1_000,
                None,
            );
        }
        let mut found: Option<HWND> = None;
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut found as isize));
        // Newer versions keep it inside the desktop's own window.
        found.or_else(|| FindWindowExW(Some(desktop), None, w!("WorkerW"), None).ok())
    }
}

/// Whether some window leaves nothing of the desktop to be seen.
fn covered(work: RECT) -> bool {
    struct Search {
        work: RECT,
        covered: bool,
    }
    unsafe extern "system" fn visit(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `search` points to the caller's variable during the call;
        // the rest are read-only queries.
        unsafe {
            let search = &mut *(search.0 as *mut Search);
            if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                return true.into();
            }
            let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
            if style & (WS_EX_TRANSPARENT.0 | WS_EX_NOREDIRECTIONBITMAP.0) != 0
                && style & WS_EX_TOPMOST.0 != 0
            {
                return true.into();
            }
            let mut class = [0u16; 32];
            let length = GetClassNameW(window, &mut class) as usize;
            let class = String::from_utf16_lossy(&class[..length]);
            // The desktop itself, and Veluna's own sheets of glass over it: the
            // frame around chosen icons spans every screen and hides nothing.
            if matches!(class.as_str(), "Progman" | "WorkerW" | "VelunaOverlay") {
                return true.into();
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            );
            let mut area = RECT::default();
            if cloaked != 0
                || DwmGetWindowAttribute(
                    window,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&raw mut area).cast(),
                    size_of::<RECT>() as u32,
                )
                .is_err()
            {
                return true.into();
            }
            search.covered = share(area, search.work) >= COVERED;
            (!search.covered).into()
        }
    }
    let mut search = Search {
        work,
        covered: false,
    };
    // SAFETY: The callback only uses `search` until the call returns.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut search as isize));
    }
    search.covered
}

/// How much of `work` lies under `area`, from 0 to 1.
fn share(area: RECT, work: RECT) -> f64 {
    let width = (area.right.min(work.right) - area.left.max(work.left)).max(0);
    let height = (area.bottom.min(work.bottom) - area.top.max(work.top)).max(0);
    let whole = f64::from(work.right - work.left) * f64::from(work.bottom - work.top);
    if whole <= 0.0 {
        return 0.0;
    }
    f64::from(width) * f64::from(height) / whole
}

/// Screen refreshes per frame; `None` to stand still.
fn pace(refresh: u32) -> Option<u32> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: Fills in a structure of ours.
    let known = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
    if known && status.SystemStatusFlag == 1 {
        return None;
    }
    let every = (refresh / RATE).clamp(1, 4);
    // On battery or on a modest PC, half the frames: the wave is slow enough
    // for thirty.
    let spare = veluna_shell::performance::light();
    Some(if spare || known && status.ACLineStatus == 0 {
        (every * 2).min(4)
    } else {
        every
    })
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Standard window handling with the arguments Windows passed.
    unsafe {
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

fn create_window(parent: HWND, size: (u32, u32)) -> Result<HWND> {
    // SAFETY: A plain child window whose procedure lives with the program.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("VelunaWallpaper");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        });
        Ok(CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            class,
            w!("Veluna"),
            WS_CHILD,
            0,
            0,
            size.0 as i32,
            size.1 as i32,
            Some(parent),
            None,
            Some(instance.into()),
            None,
        )?)
    }
}

/// The wallpaper's process, until the dock with this process id ends.
pub fn run(dock: u32) -> Result<()> {
    // SAFETY: First thing this process does, before any window.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    power::set_thread_efficiency(true);
    // SAFETY: Only waited on; closed with this function.
    let board = Board::open(dock);
    let owner = dock;
    // SAFETY: Only waited on; closed with this function.
    let dock = unsafe { Owned::new(OpenProcess(PROCESS_SYNCHRONIZE, false, dock)?) };
    let monitor = system::primary_monitor().context("no screen")?;
    let screen = monitor.screen;
    let size = (
        (screen.right - screen.left) as u32,
        (screen.bottom - screen.top) as u32,
    );
    ensure!(size.0 > 0 && size.1 > 0, "no screen");
    let parent = behind_icons().context("the window behind the desktop icons was not found")?;
    let window = create_window(parent, size)?;
    let mut origin = [POINT {
        x: screen.left,
        y: screen.top,
    }];
    // SAFETY: Converts a point to the parent's coordinates.
    unsafe {
        windows::Win32::Graphics::Gdi::MapWindowPoints(None, Some(parent), &mut origin);
        SetWindowPos(
            window,
            None,
            origin[0].x,
            origin[0].y,
            size.0 as i32,
            size.1 as i32,
            SWP_NOACTIVATE | SWP_NOZORDER,
        )?;
    }
    let work = RECT {
        left: monitor.work_left,
        top: monitor.work_top,
        right: monitor.work_right,
        bottom: monitor.work_bottom,
    };
    let mut weaver = Weaver::new(veluna_shell::performance::light());
    let mut painter = Painter::new(window, size, weaver.fineness())?;
    // SAFETY: Reads one number of the screen.
    let refresh = unsafe {
        let screen = windows::Win32::Graphics::Gdi::GetDC(None);
        let rate = windows::Win32::Graphics::Gdi::GetDeviceCaps(
            Some(screen),
            windows::Win32::Graphics::Gdi::VREFRESH,
        );
        windows::Win32::Graphics::Gdi::ReleaseDC(None, screen);
        rate.clamp(30, 480) as u32
    };
    let mut wish = Wish::read(None);
    let mut colors = Palette::of(wish.world, hour());
    let mut scene = Scene::new(colors);
    let mut panes = Panes::default();
    painter.draw(&scene, &panes, [0.5; 2])?;
    painter.present(0)?;
    // SAFETY: Shown only now that its first frame is there.
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNA);
    }
    log::line("living wallpaper: on");
    let mut pointer = [0.5f32; 2];
    let mut pressed = false;
    let mut looked = Instant::now();
    let mut pace_now = pace(refresh).filter(|_| !covered(work));
    let mut last = Instant::now();
    // Whether the picture has moved since its still was left. The first one is
    // left soon after the start, once the V has come: Win+Tab may be opened
    // before any window covers the desktop. New colours get theirs as well.
    let mut moved = false;
    let mut still_at = Some(Instant::now() + ARRIVED);
    // The glass as last written, and by which writing.
    let mut glass = Glass::default();
    let mut turn = None;
    let mut drawn = None;
    let mut covered_pieces = [false; SLOTS];
    loop {
        if let Some((now, wanted)) = board.as_ref().and_then(Board::read) {
            glass = wanted;
            if turn.replace(now).is_none()
                && let Some(board) = &board
            {
                covered_pieces = over(&glass, screen, owner);
                board.answer(true, covered_pieces);
            }
        }
        let mut message = MSG::default();
        // SAFETY: This thread's own messages.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return Ok(());
                }
                DispatchMessageW(&message);
            }
        }
        if looked.elapsed() >= LOOK {
            looked = Instant::now();
            pace_now = pace(refresh).filter(|_| !covered(work));
            if let Some(board) = &board {
                covered_pieces = over(&glass, screen, owner);
                board.answer(true, covered_pieces);
            }
            // SAFETY: A live handle, not waited on.
            if unsafe { windows::Win32::System::Threading::WaitForSingleObject(*dock, 0) }
                == WAIT_OBJECT_0
                || system::primary_monitor().is_none_or(|now| now.screen != screen)
            {
                return Ok(());
            }
            let before = wish.world;
            wish = Wish::read(Some(wish));
            if wish.world != before {
                still_at = Some(Instant::now() + ARRIVED);
            }
            colors = Palette::of(wish.world, hour());
        }
        let Some(every) = pace_now else {
            if std::mem::take(&mut moved) {
                // The still is the bare picture: no glass is frozen in it.
                painter.draw(&scene, &Panes::default(), pointer)?;
                if let Err(error) = painter.leave_still() {
                    log::line(&format!("jonli fon surati saqlanmadi: {error:#}"));
                }
            }
            // The silk stands still, the glass over it may not: the Dock
            // grows under the pointer while a window covers all the rest.
            let step = last.elapsed().as_secs_f32().min(0.05);
            last = Instant::now();
            if panes.go(step, &glass.seen(covered_pieces)) || drawn != turn {
                drawn = turn;
                painter.draw(&scene, &panes, pointer)?;
                if !painter.present(1)? {
                    continue;
                }
            }
            wait(board.as_ref(), LOOK);
            continue;
        };
        // Time stands still with the picture, so it goes on without a jump.
        let step = last.elapsed().as_secs_f32().min(0.1);
        last = Instant::now();
        let mut at = POINT::default();
        // SAFETY: Fills in a point of ours.
        if unsafe { GetCursorPos(&mut at) }.is_ok() {
            let along = |value: i32, from: i32, length: u32| (value - from) as f32 / length as f32;
            let now = [
                along(at.x, screen.left, size.0),
                along(at.y, screen.top, size.1),
            ];
            pointer = now.map(|part| part.clamp(0.0, 1.0));
            // SAFETY: Reads the state of a button.
            let down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
            if down && !pressed && now == pointer && on_desktop(at) {
                scene.touch(now);
            }
            pressed = down;
        }
        scene.go(step, &colors, pointer);
        moved = true;
        panes.go(step, &glass.seen(covered_pieces));
        drawn = turn;
        if let Some(busy) = painter.draw_timed(&scene, &panes, pointer)?
            && let Some(fineness) = weaver.heard(busy, every as f32 / refresh as f32)
        {
            painter.weave(fineness)?;
        }
        if still_at.is_some_and(|at| Instant::now() >= at) {
            still_at = None;
            painter.draw(&scene, &Panes::default(), pointer)?;
            if let Err(error) = painter.leave_still() {
                log::line(&format!("jonli fon surati saqlanmadi: {error:#}"));
            }
            painter.draw(&scene, &panes, pointer)?;
        }
        if painter.present(every)? {
            // Locked, or the screen is off: nobody sees it.
            std::thread::sleep(LOOK);
            last = Instant::now();
        }
    }
}

/// Rests until the glass changes, or as long as `most`.
fn wait(board: Option<&Board>, most: Duration) {
    match board {
        // SAFETY: A live event of the board's.
        Some(board) => unsafe {
            windows::Win32::System::Threading::WaitForSingleObject(
                board.wake(),
                most.as_millis() as u32,
            );
        },
        None => std::thread::sleep(most),
    }
}

/// Over which pieces of glass a window lies, other than the dock's own.
fn over(glass: &Glass, screen: RECT, dock: u32) -> [bool; SLOTS] {
    struct Search {
        pieces: [RECT; SLOTS],
        over: [bool; SLOTS],
        dock: u32,
    }
    unsafe extern "system" fn visit(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `search` points to the caller's variable during the call;
        // the rest are read-only queries.
        unsafe {
            let search = &mut *(search.0 as *mut Search);
            if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                return true.into();
            }
            let mut area = RECT::default();
            if GetWindowRect(window, &mut area).is_err() {
                return true.into();
            }
            let meets = |piece: &RECT| {
                piece.left < piece.right
                    && area.left < piece.right
                    && piece.left < area.right
                    && area.top < piece.bottom
                    && piece.top < area.bottom
            };
            if !search.pieces.iter().any(meets) {
                return true.into();
            }
            // The rest is asked only of the few that are there.
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            let mut class = [0u16; 32];
            let length = GetClassNameW(window, &mut class) as usize;
            let class = String::from_utf16_lossy(&class[..length]);
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            );
            let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
            if process == search.dock
                || process == std::process::id()
                || cloaked != 0
                || style & WS_EX_TRANSPARENT.0 != 0
                || matches!(
                    class.as_str(),
                    "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
                )
            {
                return true.into();
            }
            // Without the invisible borders of a window next to it.
            let _ = DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut area).cast(),
                size_of::<RECT>() as u32,
            );
            for (piece, over) in search.pieces.iter().zip(&mut search.over) {
                *over |= piece.left < piece.right
                    && area.left < piece.right
                    && piece.left < area.right
                    && area.top < piece.bottom
                    && piece.top < area.bottom;
            }
            true.into()
        }
    }
    let mut search = Search {
        pieces: glass.shapes.map(|shape| RECT {
            left: screen.left + shape.left as i32,
            top: screen.top + shape.top as i32,
            right: screen.left + (shape.left + shape.width) as i32,
            bottom: screen.top + (shape.top + shape.height) as i32,
        }),
        over: [false; SLOTS],
        dock,
    };
    // SAFETY: The callback only uses `search` until the call returns.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut search as isize));
    }
    // It lies on the desktop, under every window it passes.
    search.over[crate::glass_board::Slot::Choice as usize] = false;
    search.over
}

/// What the settings ask of the wallpaper, read again when they are written.
#[derive(Clone, Copy)]
struct Wish {
    world: veluna_config::WallpaperWorld,
    written: Option<std::time::SystemTime>,
}

impl Wish {
    fn read(last: Option<Self>) -> Self {
        let path = veluna_config::default_path();
        let written = std::fs::metadata(&path)
            .and_then(|file| file.modified())
            .ok();
        if let Some(last) = last
            && last.written == written
        {
            return last;
        }
        match veluna_config::load(&path) {
            Ok(Some(config)) => Self {
                world: config.live_wallpaper_world,
                written,
            },
            // Half written or gone: what was wanted before still is.
            _ => last.unwrap_or(Self {
                world: veluna_config::WallpaperWorld::default(),
                written: None,
            }),
        }
    }
}

/// Hours since midnight.
fn hour() -> f32 {
    // SAFETY: Only reads the clock.
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    f32::from(now.wHour) + f32::from(now.wMinute) / 60.0 + f32::from(now.wSecond) / 3600.0
}

/// Whether the desktop itself is what lies there, and not a window over it.
fn on_desktop(at: POINT) -> bool {
    let mut class = [0u16; 32];
    // SAFETY: Read-only questions about whichever window is there.
    let length = unsafe { GetClassNameW(WindowFromPoint(at), &mut class) } as usize;
    matches!(
        String::from_utf16_lossy(&class[..length]).as_str(),
        "SysListView32" | "SHELLDLL_DefView" | "WorkerW" | "Progman"
    )
}

/// How finely the silk is drawn, by how long the card works on a frame.
struct Weaver {
    level: usize,
    /// Share of a frame's time the card is busy, smoothed.
    share: Option<f32>,
    /// Answers heard at this level, and how many to wait for before trying a
    /// finer one: more after each time that was too much.
    heard: u32,
    patience: u32,
}

impl Weaver {
    /// Answers before a level is judged: the card's clock settles meanwhile.
    const SETTLE: u32 = 40;
    const TOO_BUSY: f32 = 0.60;
    const AT_EASE: f32 = 0.34;

    fn new(light: bool) -> Self {
        Self {
            level: if light { 2 } else { 0 },
            share: None,
            heard: 0,
            patience: 600,
        }
    }

    fn fineness(&self) -> f32 {
        FINENESS[self.level]
    }

    /// `busy` seconds of work in a frame of `whole`; the new fineness, if it
    /// changes.
    fn heard(&mut self, busy: f32, whole: f32) -> Option<f32> {
        let now = busy / whole;
        let share = self.share.map_or(now, |share| share + (now - share) * 0.1);
        self.share = Some(share);
        self.heard += 1;
        if self.heard < Self::SETTLE {
            return None;
        }
        let finer = self.level.checked_sub(1).is_some_and(|finer| {
            let more = (FINENESS[finer] / self.fineness()).powi(2);
            self.heard >= self.patience && share * more < Self::AT_EASE
        });
        if share > Self::TOO_BUSY && self.level + 1 < FINENESS.len() {
            self.level += 1;
            self.patience = self.patience.saturating_mul(2);
        } else if finer {
            self.level -= 1;
        } else {
            return None;
        }
        self.share = None;
        self.heard = 0;
        Some(self.fineness())
    }
}

#[cfg(test)]
#[path = "wallpaper/tests.rs"]
mod tests;
