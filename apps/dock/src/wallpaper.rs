//! Veluna's living wallpaper: the V ribbon of the still picture, moving as
//! slow silk behind the desktop's icons.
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
                D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
                Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile},
                ID3DBlob,
            },
            Direct3D11::*,
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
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
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, Interface, Owned, PCSTR, s, w},
};

pub const FLAG: &str = "--wallpaper";
const SHADER: &[u8] = include_bytes!("wallpaper/lenta.hlsl");
/// One: the shader softens the edges itself. Four samples took two and a half
/// times as long on a laptop's graphics.
const SAMPLES: u32 = 1;
/// `Present` says so when nothing of it reaches a screen.
const DXGI_STATUS_OCCLUDED: windows::core::HRESULT = windows::core::HRESULT(0x087A_0001);
/// Frames a second it moves at, or a little more: as many as a usual screen
/// shows, so the wave never steps.
const RATE: u32 = 60;
/// Vertices of a sheet: `ALONG` × `ACROSS` cells in the shader.
const VERTICES: u32 = 288 * 8 * 6;
/// How often it is asked whether the desktop can be seen.
const LOOK: Duration = Duration::from_millis(400);
/// An end sooner than this counts as a failure, and so many are enough.
const SETTLED: Duration = Duration::from_secs(20);
const TRIES: u32 = 4;
/// Shortest time between two starts.
const AGAIN: Duration = Duration::from_secs(3);
/// Share of the screen's work area a window must cover to hide the desktop.
const COVERED: f64 = 0.94;

type Point = (f32, f32);
type Rgb = [f32; 3];

/// One sheet of silk, between two curves.
struct Ribbon {
    edges: [&'static [Point]; 2],
    ramp: [(f32, Rgb); 4],
    turn: f32,
    phase: f32,
    rim: [f32; 2],
    shadow: f32,
    /// How far its points wander, how much its light does, and how much it
    /// follows the pointer: the nearer, the more.
    sway: f32,
    shimmer: f32,
    depth: f32,
}

const DEEP: [(f32, Rgb); 4] = [
    (0.0, [10.0, 9.0, 28.0]),
    (0.6, [27.0, 22.0, 72.0]),
    (1.0, [52.0, 44.0, 128.0]),
    (1.01, [52.0, 44.0, 128.0]),
];
const SEA: [(f32, Rgb); 4] = [
    (0.0, [10.0, 16.0, 48.0]),
    (0.45, [22.0, 52.0, 118.0]),
    (0.8, [44.0, 112.0, 190.0]),
    (1.0, [98.0, 196.0, 232.0]),
];
const NIGHT: [(f32, Rgb); 4] = [
    (0.0, [14.0, 11.0, 40.0]),
    (0.45, [38.0, 30.0, 100.0]),
    (0.8, [74.0, 63.0, 180.0]),
    (1.0, [112.0, 102.0, 222.0]),
];

/// From the farthest to the nearest, as in the still picture.
const RIBBONS: [Ribbon; 4] = [
    Ribbon {
        edges: [
            &[
                (-0.1, 0.62),
                (0.2, 0.70),
                (0.5, 0.98),
                (0.8, 0.86),
                (1.1, 0.40),
            ],
            &[
                (-0.1, 0.98),
                (0.2, 1.05),
                (0.5, 1.28),
                (0.85, 1.16),
                (1.1, 0.78),
            ],
        ],
        ramp: DEEP,
        turn: 1.6,
        phase: 0.6,
        rim: [0.45, 0.05],
        shadow: 0.5,
        sway: 0.034,
        shimmer: 0.8,
        depth: 0.002,
    },
    Ribbon {
        edges: [
            &[(0.55, -0.12), (0.72, 0.10), (0.9, 0.22), (1.12, 0.18)],
            &[(0.72, -0.22), (0.86, -0.02), (1.0, 0.06), (1.12, 0.04)],
        ],
        ramp: DEEP,
        turn: 1.2,
        phase: 2.4,
        rim: [0.30, 0.25],
        shadow: 0.4,
        sway: 0.032,
        shimmer: 0.8,
        depth: 0.002,
    },
    Ribbon {
        edges: [
            &[
                (0.50, 0.80),
                (0.57, 0.68),
                (0.68, 0.40),
                (0.80, 0.12),
                (1.10, -0.14),
            ],
            &[
                (0.62, 0.88),
                (0.72, 0.72),
                (0.83, 0.48),
                (0.93, 0.26),
                (1.12, 0.02),
            ],
        ],
        ramp: SEA,
        turn: 1.5,
        phase: 1.9,
        rim: [0.62, 0.40],
        shadow: 0.6,
        sway: 0.024,
        shimmer: 1.0,
        depth: 0.006,
    },
    Ribbon {
        edges: [
            &[
                (-0.12, -0.06),
                (0.14, -0.05),
                (0.29, 0.18),
                (0.42, 0.50),
                (0.55, 0.68),
                (0.73, 0.55),
                (0.90, 0.24),
                (1.12, -0.20),
            ],
            &[
                (-0.12, 0.24),
                (0.05, 0.25),
                (0.17, 0.46),
                (0.29, 0.80),
                (0.52, 1.06),
                (0.77, 0.78),
                (0.945, 0.36),
                (1.13, -0.12),
            ],
        ],
        ramp: NIGHT,
        turn: 2.0,
        phase: -1.75,
        rim: [0.62, 0.50],
        shadow: 0.7,
        sway: 0.050,
        shimmer: 1.0,
        depth: 0.011,
    },
];

#[repr(C)]
#[derive(Clone, Copy)]
struct Constants {
    edge: [[f32; 4]; 16],
    ramp: [[f32; 4]; 4],
    light: [f32; 4],
    place: [f32; 4],
    frame: [f32; 4],
}

/// The curve's points at `time`, with one more past each end, so it starts
/// and ends where the first and last are. At zero they are the picture's.
fn points(ribbon: &Ribbon, side: usize, time: f32, pointer: Point) -> Vec<Point> {
    let base = ribbon.edges[side];
    let count = base.len();
    let moved = |index: usize| {
        let (x, y) = base[index];
        // The ends are off screen and stay; the middle moves most.
        let part = index as f32 / (count - 1) as f32;
        let free = (part * std::f32::consts::PI).sin().max(0.0);
        let step = index as f32 * 0.9 + side as f32 * 0.35;
        let wave = |speed: f32, shift: f32| (time * speed + shift).sin() - shift.sin();
        // The shift falls along the ribbon, so the wave runs down it like a
        // breeze through cloth instead of the whole sheet rocking in place.
        let sway = ribbon.sway * free;
        (
            x + sway * 0.5 * wave(0.41, -step * 0.8) + pointer.0 * ribbon.depth,
            y + sway * (wave(0.62, -step * 1.15) + 0.45 * wave(0.29, 1.0 - step * 1.9))
                + pointer.1 * ribbon.depth,
        )
    };
    let mut points = Vec::with_capacity(count + 2);
    let mirrored = |a: Point, b: Point| (2.0 * a.0 - b.0, 2.0 * a.1 - b.1);
    points.push(mirrored(moved(0), moved(1)));
    points.extend((0..count).map(moved));
    points.push(mirrored(moved(count - 1), moved(count - 2)));
    points
}

impl Constants {
    fn new(ribbon: &Ribbon, size: (f32, f32), time: f32, pointer: Point, shadow: bool) -> Self {
        let (a, b) = (
            points(ribbon, 0, time, pointer),
            points(ribbon, 1, time, pointer),
        );
        let mut edge = [[0.0; 4]; 16];
        for (slot, (a, b)) in edge.iter_mut().zip(a.iter().zip(&b)) {
            *slot = [a.0, a.1, b.0, b.1];
        }
        Self {
            edge,
            ramp: ribbon.ramp.map(|(at, [r, g, b])| [r, g, b, at]),
            light: [ribbon.turn, ribbon.phase, ribbon.rim[0], ribbon.rim[1]],
            place: [
                a.len() as f32,
                f32::from(u8::from(shadow)),
                ribbon.shadow,
                if shadow { 0.16 } else { 0.0 },
            ],
            frame: [size.0, size.1, time, ribbon.shimmer],
        }
    }
}

struct Painter {
    context: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    device: ID3D11Device,
    canvas: Option<ID3D11Texture2D>,
    view: ID3D11RenderTargetView,
    constants: ID3D11Buffer,
    sheet: ID3D11VertexShader,
    screen: ID3D11VertexShader,
    night: ID3D11PixelShader,
    silk: ID3D11PixelShader,
    shade: ID3D11PixelShader,
    blend: ID3D11BlendState,
    size: (u32, u32),
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let (mut code, mut errors) = (None, None);
    // SAFETY: The source is a constant and the outputs are owned here.
    unsafe {
        let done = D3DCompile(
            SHADER.as_ptr().cast(),
            SHADER.len(),
            s!("lenta.hlsl"),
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
    fn new(window: HWND, size: (u32, u32), samples: u32) -> Result<Self> {
        // SAFETY: Plain Direct3D set up on one thread; every description and
        // buffer outlives its call.
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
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
            // Drawn with more samples than the screen has, then resolved.
            let mut canvas = None;
            device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: size.0,
                    Height: size.1,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: samples,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut canvas),
            )?;
            // One sample needs no resolving: straight onto the screen's buffer.
            let canvas = if samples > 1 { canvas } else { None };
            let mut view = None;
            match &canvas {
                Some(canvas) => device.CreateRenderTargetView(canvas, None, Some(&mut view))?,
                None => {
                    let buffer: ID3D11Texture2D = swap.GetBuffer(0)?;
                    device.CreateRenderTargetView(&buffer, None, Some(&mut view))?;
                }
            }
            let mut constants = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Constants>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut constants),
            )?;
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
            let mut over = D3D11_BLEND_DESC::default();
            over.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_SRC_ALPHA,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_ONE,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend = None;
            device.CreateBlendState(&over, Some(&mut blend))?;
            // A sheet folds over itself: both of its faces show.
            let mut faces = None;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    MultisampleEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut faces),
            )?;
            context.RSSetState(faces.as_ref());
            Ok(Self {
                sheet: vertex(s!("sheet"))?,
                screen: vertex(s!("screen"))?,
                night: pixel(s!("night"))?,
                silk: pixel(s!("silk"))?,
                shade: pixel(s!("shade"))?,
                blend: blend.context("no blend")?,
                view: view.context("no view")?,
                constants: constants.context("no constants")?,
                canvas,
                context,
                swap,
                device,
                size,
            })
        }
    }

    fn draw(&self, time: f32, pointer: Point) -> Result<ID3D11Texture2D> {
        let size = (self.size.0 as f32, self.size.1 as f32);
        let context = &self.context;
        // SAFETY: Resources of this device, used on its only thread.
        unsafe {
            let send = |constants: &Constants| {
                context.UpdateSubresource(
                    &self.constants,
                    0,
                    None,
                    std::ptr::from_ref(constants).cast(),
                    0,
                    0,
                );
            };
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: size.0,
                Height: size.1,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            context.OMSetRenderTargets(Some(&[Some(self.view.clone())]), None);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            let buffers = [Some(self.constants.clone())];
            context.VSSetConstantBuffers(0, Some(&buffers));
            context.PSSetConstantBuffers(0, Some(&buffers));
            context.OMSetBlendState(None, None, u32::MAX);
            send(&Constants::new(&RIBBONS[0], size, time, pointer, false));
            context.VSSetShader(&self.screen, None);
            context.PSSetShader(&self.night, None);
            context.Draw(3, 0);
            context.VSSetShader(&self.sheet, None);
            for ribbon in &RIBBONS {
                context.OMSetBlendState(&self.blend, None, u32::MAX);
                context.PSSetShader(&self.shade, None);
                send(&Constants::new(ribbon, size, time, pointer, true));
                context.Draw(VERTICES, 0);
                context.PSSetShader(&self.silk, None);
                send(&Constants::new(ribbon, size, time, pointer, false));
                context.Draw(VERTICES, 0);
            }
            let buffer: ID3D11Texture2D = self.swap.GetBuffer(0)?;
            if let Some(canvas) = &self.canvas {
                context.ResolveSubresource(&buffer, 0, canvas, 0, DXGI_FORMAT_B8G8R8A8_UNORM);
            }
            Ok(buffer)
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
            let lasted = self.started.map_or(Duration::ZERO, |at| at.elapsed());
            self.failed = if lasted < SETTLED { self.failed + 1 } else { 0 };
        }
        // It ends by itself when the screen changes or Explorer restarts,
        // and is started again; one that cannot run is let be.
        if self.failed >= TRIES || self.started.is_some_and(|at| at.elapsed() < AGAIN) {
            return;
        }
        self.started = Some(Instant::now());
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
            if matches!(class.as_str(), "Progman" | "WorkerW") {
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
    // Pixel for pixel: stretching a smaller picture shows on the thin rims.
    let painter = Painter::new(window, size, SAMPLES)?;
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
    painter.draw(0.0, (0.0, 0.0))?;
    painter.present(0)?;
    // SAFETY: Shown only now that its first frame is there.
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNA);
    }
    log::line("living wallpaper: on");
    let (mut time, mut pointer) = (0.0f32, (0.0f32, 0.0f32));
    let mut looked = Instant::now();
    let mut pace_now = pace(refresh).filter(|_| !covered(work));
    let mut last = Instant::now();
    loop {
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
            // SAFETY: A live handle, not waited on.
            if unsafe { windows::Win32::System::Threading::WaitForSingleObject(*dock, 0) }
                == WAIT_OBJECT_0
                || system::primary_monitor().is_none_or(|now| now.screen != screen)
            {
                return Ok(());
            }
        }
        let Some(every) = pace_now else {
            std::thread::sleep(LOOK);
            last = Instant::now();
            continue;
        };
        // Time stands still with the picture, so it goes on without a jump.
        let step = last.elapsed().as_secs_f32().min(0.1);
        last = Instant::now();
        time += step;
        let mut at = POINT::default();
        // SAFETY: Fills in a point of ours.
        if unsafe { GetCursorPos(&mut at) }.is_ok() {
            let aim = |value: i32, from: i32, length: u32| {
                (((value - from) as f32 / length as f32) * 2.0 - 1.0).clamp(-1.0, 1.0)
            };
            let ease = 1.0 - (-step * 1.8).exp();
            pointer.0 += (aim(at.x, screen.left, size.0) - pointer.0) * ease;
            pointer.1 += (aim(at.y, screen.top, size.1) - pointer.1) * ease;
        }
        painter.draw(time, pointer)?;
        if painter.present(every)? {
            // Locked, or the screen is off: nobody sees it.
            std::thread::sleep(LOOK);
            last = Instant::now();
        }
    }
}

#[cfg(test)]
#[path = "wallpaper/tests.rs"]
mod tests;
