//! RQ-037 / RQ-181 — the interactive window host (winit 0.31 + wgpu surface)
//! and the headless scripted host.
//!
//! Blood (`src/viewer_window.blood`) drives the loop and owns the handler and
//! every camera/input decision; this module is the pump and the painter:
//!
//!   open        parse the first `scarpa.view.request/1` (+ `window` object)
//!               and the SCN1 scene; window mode creates the winit event loop
//!               (the window and surface are created on the first `poll`,
//!               inside `ApplicationHandler::can_create_surfaces`);
//!   poll        pump winit events (window mode only, 16 ms timeout) and
//!               translate them to the raw event vocabulary of
//!               docs/phase10-window-contract.md §3;
//!   frame_begin drain the async HoverPicker and report the resolved pick:
//!               scripted mode waits (bounded) on the previous submission's
//!               fence every frame after the first (the headless vsync
//!               analogue); the window relies on the Fifo swapchain for
//!               pacing and waits (bounded) on the fence only while a pick
//!               copy is in flight, so the hover answer is drained on the
//!               frame after its request on any frame time. Both waits are
//!               fence waits (pacing, counted in `fence_waits`); readback
//!               waits (`sync_waits`) stay 0 — the map callback delivers;
//!   paint       build one frame (fonts cached, layout re-measured with the
//!               renderer's font metrics, atlas/mesh/UI rebuilt) on the
//!               session's `GpuContext` and paint it through the one
//!               `encode_frame(target_view)` — the acquired surface view in
//!               window mode, the offscreen colour view in scripted mode;
//!   shot        write the last request's frame as PNG + `scarpa.view.shot/1`
//!               sidecar: the presented swapchain texture copied before
//!               `present()` in window mode (the surface is configured with
//!               COPY_SRC), the offscreen target in scripted mode (never
//!               claimed as presented);
//!   layout      the measured layout JSON of the last painted frame;
//!   close       drop everything.
//!
//! One session per process (the CLI runs one). The Blood side is the only
//! caller and calls on one thread, so the host lives in a thread-local slot.

use crate::camera::{Projection, Projector};
use crate::hover::HoverPicker;
use crate::render::{CullPath, GpuContext, GpuDevice, PreparedRender};
use crate::request::Request;
use crate::scn1::Scn1;
use crate::text::{Fonts, GlyphAtlas};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ButtonSource, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::pump_events::PumpStatus;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowAttributes, WindowId};

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

enum Host {
    Window(Box<WindowHost>),
    Offscreen(Box<OffscreenHost>),
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// `SCARPA_WINDOW_TRACE=1` prints a line per host step to stderr (diagnostics
/// only; nothing is written into any artefact).
fn trace(msg: &str) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("SCARPA_WINDOW_TRACE").is_some()) {
        let t0 = T0.get_or_init(Instant::now);
        eprintln!("[window {:8.1} ms] {msg}", t0.elapsed().as_secs_f64() * 1000.0);
    }
}

fn dpr_for_scale(scale: f64) -> u32 {
    if scale >= 1.5 {
        2
    } else {
        1
    }
}

fn report_failure(building_path: &str, code: i32, reason: &str) -> i32 {
    if code == 2 {
        eprintln!("scarpa view: {reason}");
        2
    } else {
        eprintln!("scarpa view for {building_path}: {reason}");
        1
    }
}

fn write_buf(buf: &mut [u8], text: &str) -> i32 {
    let bytes = text.as_bytes();
    if bytes.len() > buf.len() {
        return -1;
    }
    buf[..bytes.len()].copy_from_slice(bytes);
    bytes.len() as i32
}

fn pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}

// ------------------------------------------------------------------ winit ---

#[derive(Clone)]
struct OpenMeta {
    building_path: String,
    title: String,
    adapter: String,
    /// The request's dpr — the offscreen (scripted) host's sidecar scale; the
    /// window host uses the OS scale factor and the initial fit instead.
    dpr: u32,
}

// ------------------------------------------------------- initial window fit ---

/// The smallest initial inner size, in logical px (docs/phase10-window-contract.md
/// §2: 320x200 .. 4096x2560). The fit never opens the window below it.
const MIN_INNER_LOGICAL: [i32; 2] = [320, 200];

/// The initial window placement: what the OS is asked to make the window, in
/// physical pixels, computed by [`fit_window`] (contract §2, "Initial window
/// fit").
#[derive(Clone, Copy, Debug, PartialEq)]
struct WindowFit {
    /// Physical inner (surface) size the window opens at: the requested logical
    /// size × the OS scale, snapped to the integer dpr grid, clamped to the
    /// work area less the frame and floored at the 320x200 minimum.
    inner_px: [i32; 2],
    /// Physical outer size (inner + frame) — the rectangle the person sees.
    outer_px: [i32; 2],
    /// Physical outer top-left position on the desktop, `[x, y]`.
    outer_pos: [i32; 2],
    /// Physical inner size the request wanted before any clamping (logical ×
    /// scale); `inner_px != requested_px` means the display could not hold it.
    requested_px: [i32; 2],
    /// True when the display forced a different inner size than the request
    /// wanted on the dpr grid: clamped down to the work area, or raised to the
    /// 320x200 floor.
    clamped: bool,
}

/// The initial window fit (docs/phase10-window-contract.md §2).
///
/// `requested_logical` is the logical inner size the caller asked for (the
/// 1600x1000 default or `--size WxH`), `scale` the window's OS scale factor,
/// `frame_px` the frame the window was created with (outer minus inner, in
/// physical px) and `work_area_px` the monitor's usable work area `[x, y, w, h]`
/// in physical px (the display less the taskbar and other reserved strips).
///
/// Rules, in order:
///   * the wanted physical inner size is `requested_logical × scale`, rounded
///     and snapped down to a multiple of the integer dpr the renderer uses
///     (`dpr_for_scale`: 2 at scale >= 1.5, else 1), so the swapchain's physical
///     size is exactly `logical × dpr` on every frame like the rest of the host;
///   * the ceiling is the work area less the frame (snapped to the same grid): a
///     window that fits is opened at its requested size; one that does not is
///     shrunk to the largest size that fits — the whole outer rectangle,
///     title bar included, lies inside the work area;
///   * the 320x200 logical minimum is a floor: `inner >= 320*dpr x 200*dpr`
///     (logical >= 320x200 once divided by dpr). On a work area too small even
///     for the minimum the window keeps the minimum and overhangs it — it is
///     never opened smaller than the documented minimum;
///   * the window is centred in the work area (`work.x + (slack)/2`), and pinned
///     to the work-area origin when it fills or overhangs it, so the title bar,
///     top strip, viewport, legend and status bar are all on screen.
fn fit_window(requested_logical: [i32; 2], scale: f64, frame_px: [i32; 2], work_area_px: [i32; 4]) -> WindowFit {
    let dpr = dpr_for_scale(scale) as i32;
    let snap = |v: i32| -> i32 { v - v.rem_euclid(dpr) };
    let want = [((requested_logical[0] as f64) * scale).round() as i32, ((requested_logical[1] as f64) * scale).round() as i32];
    let want_snapped = [snap(want[0]), snap(want[1])];
    let min_inner = [MIN_INNER_LOGICAL[0] * dpr, MIN_INNER_LOGICAL[1] * dpr];
    let max_inner = [snap((work_area_px[2] - frame_px[0]).max(0)), snap((work_area_px[3] - frame_px[1]).max(0))];
    let mut inner = [0i32; 2];
    for axis in 0..2 {
        let ceiling = max_inner[axis].max(min_inner[axis]);
        inner[axis] = want_snapped[axis].max(min_inner[axis]).min(ceiling);
    }
    let outer = [inner[0] + frame_px[0], inner[1] + frame_px[1]];
    let pos = [
        work_area_px[0] + ((work_area_px[2] - outer[0]) / 2).max(0),
        work_area_px[1] + ((work_area_px[3] - outer[1]) / 2).max(0),
    ];
    WindowFit {
        inner_px: inner,
        outer_px: outer,
        outer_pos: pos,
        requested_px: want,
        clamped: inner[0] != want_snapped[0] || inner[1] != want_snapped[1],
    }
}

/// The usable work area of the monitor nearest to the window (the display's
/// bounds less the taskbar and other reserved strips), `[x, y, w, h]` in
/// physical pixels on the desktop. `None` when the platform cannot say (the
/// window then opens at its requested size, as before the fit).
fn monitor_work_area(window: &dyn Window) -> Option<[i32; 4]> {
    #[cfg(windows)]
    {
        use wgpu::rwh::HasWindowHandle;
        use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        let handle = window.window_handle().ok()?;
        let wgpu::rwh::RawWindowHandle::Win32(h) = handle.as_raw() else {
            return None;
        };
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        // MonitorFromWindow(MONITOR_DEFAULTTONEAREST) is the monitor the OS placed
        // the (still hidden) window on; the fit keeps it there.
        let ok = unsafe { GetMonitorInfoW(MonitorFromWindow(h.hwnd.get() as _, MONITOR_DEFAULTTONEAREST), &mut info) };
        if ok == 0 {
            return None;
        }
        let r = info.rcWork;
        Some([r.left, r.top, r.right - r.left, r.bottom - r.top])
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}

/// The window's outer rectangle `[x, y, w, h]` in physical pixels on the
/// desktop (frame included), read from the live window.
fn window_outer_rect(window: &dyn Window) -> Option<[i32; 4]> {
    let pos = window.outer_position().ok()?;
    let size = window.outer_size();
    Some([pos.x, pos.y, size.width as i32, size.height as i32])
}

/// Place the window at the fitted rectangle. On Windows the synchronous
/// `SetWindowPos` (outer rect: position and size in physical pixels) makes the
/// fit effective before the window is ever shown and before the swapchain is
/// configured; winit's `request_surface_size` / `set_outer_position` post
/// asynchronous messages and are the fallback where no Win32 handle exists.
fn apply_window_fit(window: &dyn Window, fit: &WindowFit) {
    #[cfg(windows)]
    {
        use wgpu::rwh::HasWindowHandle;
        if let Ok(handle) = window.window_handle() {
            if let wgpu::rwh::RawWindowHandle::Win32(h) = handle.as_raw() {
                use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
                let ok = unsafe {
                    SetWindowPos(
                        h.hwnd.get() as _,
                        std::ptr::null_mut(),
                        fit.outer_pos[0],
                        fit.outer_pos[1],
                        fit.outer_px[0],
                        fit.outer_px[1],
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                if ok != 0 {
                    return;
                }
            }
        }
    }
    let _ = window.request_surface_size(PhysicalSize::new(fit.inner_px[0] as u32, fit.inner_px[1] as u32).into());
    window.set_outer_position(winit::dpi::Position::Physical(PhysicalPosition::new(fit.outer_pos[0], fit.outer_pos[1])));
}

/// The winit application: creates the window + surface + `GpuContext` on the
/// first pump (`can_create_surfaces`), translates every window event.
/// Field order matters: `surface` is declared before `window`, so the surface
/// is dropped first (it borrows the window handle unsafely — see `create`).
struct WindowApp {
    pending: Option<OpenMeta>,
    created: bool,
    create_error: Option<String>,
    surface: Option<wgpu::Surface<'static>>,
    window: Option<Box<dyn Window>>,
    ctx: Option<GpuContext>,
    presented_copy: bool,
    scale: f64,
    size_px: [u32; 2],
    cursor: (f64, f64),
    dirty_config: bool,
    announced: bool,
    events: Vec<Value>,
    // Initial window fit (docs/phase10-window-contract.md §2): the logical
    // inner size the caller asked for (the 1600x1000 default or `--size WxH`),
    // the frame the window was created with (outer minus inner, physical px),
    // the monitor work area the fit used, and whether the display forced the
    // request to be clamped. Reported by `scarpa_viewer_window_info`.
    requested_logical: [u32; 2],
    frame_px: [i32; 2],
    work_area_px: Option<[i32; 4]>,
    fit_clamped: bool,
}

impl WindowApp {
    fn create(&mut self, event_loop: &dyn ActiveEventLoop, meta: &OpenMeta) -> Result<(), String> {
        // The window is created hidden at the requested logical size: the frame
        // and the monitor's usable work area are measured from the real window,
        // the initial fit places it so its whole outer rectangle lies inside the
        // work area on any DPI, and it is shown — at its final size and position
        // — only after the GPU setup below succeeded.
        let attrs = WindowAttributes::default()
            .with_title(meta.title.clone())
            .with_visible(false)
            .with_surface_size(LogicalSize::new(self.requested_logical[0] as f64, self.requested_logical[1] as f64));
        let window = event_loop.create_window(attrs).map_err(|e| format!("cannot open window: {e}"))?;
        let scale = window.scale_factor();
        let created = window.surface_size();
        let created_outer = window.outer_size();
        let frame = [
            (created_outer.width as i32 - created.width as i32).max(0),
            (created_outer.height as i32 - created.height as i32).max(0),
        ];
        let work = monitor_work_area(window.as_ref());
        self.scale = scale;
        self.frame_px = frame;
        self.work_area_px = work;
        let mut fitted = [created.width.max(1), created.height.max(1)];
        if let Some(work_area) = work {
            let fit = fit_window([self.requested_logical[0] as i32, self.requested_logical[1] as i32], scale, frame, work_area);
            apply_window_fit(window.as_ref(), &fit);
            self.fit_clamped = fit.clamped;
            let sized = window.surface_size();
            fitted = [sized.width.max(1), sized.height.max(1)];
        }
        // The window path builds its wgpu Instance with the event loop's
        // display handle: wgpu 31's `create_surface` needs a display handle on
        // the Instance (or the surface target) and returns
        // `MissingDisplayHandle` without one. The headless paths never create
        // a surface and keep their display-handle-free Instance.
        let display = event_loop.owned_display_handle();
        let dev = GpuDevice::new_with_display_handle(&meta.adapter, Box::new(display)).map_err(|f| format!("cannot open window: {}", f.message()))?;
        // SAFETY: the surface is stored in the same struct as the window that
        // owns the handle and is declared before it, so the surface is always
        // dropped before the window; `create_surface_unsafe` only needs the
        // handle valid for the surface's lifetime, which this guarantees.
        // The display handle comes from the Instance (the event loop's
        // OwnedDisplayHandle), so `SurfaceTargetUnsafe::from_window` — which
        // carries only the window handle — is enough.
        let surface: wgpu::Surface<'static> = unsafe {
            let target = wgpu::SurfaceTargetUnsafe::from_window(&window).map_err(|e| format!("cannot open window: {e}"))?;
            dev.instance.create_surface_unsafe(target).map_err(|e| format!("cannot open window: {e}"))?
        };
        let caps = surface.get_capabilities(&dev.adapter);
        let format = if caps.formats.contains(&wgpu::TextureFormat::Rgba8Unorm) {
            wgpu::TextureFormat::Rgba8Unorm
        } else if caps.formats.contains(&wgpu::TextureFormat::Bgra8Unorm) {
            wgpu::TextureFormat::Bgra8Unorm
        } else {
            return Err(format!("cannot open window: surface formats {caps:?} list neither Rgba8Unorm nor Bgra8Unorm"));
        };
        let presented_copy = caps.usages.contains(wgpu::TextureUsages::COPY_SRC);
        let ctx = dev.context(format).map_err(|f| format!("cannot open window: {}", f.message()))?;
        self.size_px = fitted;
        self.presented_copy = presented_copy;
        self.configure(&ctx, &surface, self.size_px)?;
        self.ctx = Some(ctx);
        self.surface = Some(surface);
        window.set_visible(true);
        window.focus_window();
        self.window = Some(window);
        Ok(())
    }

    fn configure(&self, ctx: &GpuContext, surface: &wgpu::Surface<'static>, size_px: [u32; 2]) -> Result<(), String> {
        let mut config = surface
            .get_default_config(&ctx.adapter, size_px[0].max(1), size_px[1].max(1))
            .ok_or_else(|| "cannot open window: the surface has no default configuration".to_string())?;
        config.format = ctx.format;
        config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT | if self.presented_copy { wgpu::TextureUsages::COPY_SRC } else { wgpu::TextureUsages::empty() };
        config.present_mode = wgpu::PresentMode::Fifo;
        surface.configure(&ctx.device, &config);
        Ok(())
    }

    fn reconfigure(&mut self) -> Result<(), String> {
        self.dirty_config = false;
        let (Some(ctx), Some(surface), Some(window)) = (self.ctx.as_ref(), self.surface.as_ref(), self.window.as_ref()) else {
            return Ok(());
        };
        let size = window.surface_size();
        self.size_px = [size.width.max(1), size.height.max(1)];
        self.configure(ctx, surface, self.size_px)
    }
}

impl ApplicationHandler for WindowApp {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        if self.created || self.create_error.is_some() {
            return;
        }
        let Some(meta) = self.pending.take() else {
            return;
        };
        match self.create(event_loop, &meta) {
            Ok(()) => {
                self.created = true;
            }
            Err(reason) => {
                self.create_error = Some(reason);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, _event_loop: &dyn ActiveEventLoop, _window_id: WindowId, event: WindowEvent) {
        // A runtime DPI change carries the new scale in the event itself: refresh
        // `scale` before translating it (and before the sidecar reads it), so
        // resize translation and `dpi_scale` follow the OS scale factor.
        if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = &event {
            self.scale = *scale_factor;
        }
        if let Some(ev) = translate(&mut self.cursor, self.scale, &event) {
            self.events.push(ev);
        }
        if matches!(event, WindowEvent::SurfaceResized(_) | WindowEvent::ScaleFactorChanged { .. }) {
            self.dirty_config = true;
        }
        if !self.announced {
            // The window exists now: report its real logical size and dpr so
            // the layout follows the host's scale factor from the first frame.
            self.announced = true;
            if let Some(window) = self.window.as_ref() {
                let scale = window.scale_factor();
                let dpr = dpr_for_scale(scale);
                let size = window.surface_size();
                self.scale = scale;
                // Integers: the raw event vocabulary's resize fields are u64
                // on the Blood side (the same reason as in `translate`).
                let w = (size.width as f64 / dpr as f64).round().max(1.0) as u64;
                let h = (size.height as f64 / dpr as f64).round().max(1.0) as u64;
                self.events.push(json!({"kind": "resize", "width": w, "height": h, "dpr": dpr as u64}));
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &dyn ActiveEventLoop) {}
}

fn translate(cursor: &mut (f64, f64), scale: f64, event: &WindowEvent) -> Option<Value> {
    let dpr_u = dpr_for_scale(scale) as u64;
    let dpr = dpr_u as f64;
    match event {
        WindowEvent::PointerMoved { position, .. } => {
            let x = position.x / dpr;
            let y = position.y / dpr;
            *cursor = (x, y);
            Some(json!({"kind": "pointer_move", "x_px": round3(x), "y_px": round3(y)}))
        }
        WindowEvent::PointerButton { state, position, button, .. } => {
            let name = match button {
                ButtonSource::Mouse(MouseButton::Left) => "left",
                ButtonSource::Mouse(MouseButton::Middle) => "middle",
                ButtonSource::Mouse(MouseButton::Right) => "right",
                _ => return None,
            };
            let x = position.x / dpr;
            let y = position.y / dpr;
            *cursor = (x, y);
            let kind = if *state == ElementState::Pressed { "pointer_down" } else { "pointer_up" };
            Some(json!({"kind": kind, "button": name, "x_px": round3(x), "y_px": round3(y)}))
        }
        WindowEvent::MouseWheel { delta, .. } => {
            let notches = match delta {
                MouseScrollDelta::LineDelta(_, y) => *y as f64,
                MouseScrollDelta::PixelDelta(p) => p.y / 120.0,
                _ => return None,
            };
            if notches == 0.0 {
                return None;
            }
            Some(json!({"kind": "wheel", "delta_y": notches, "x_px": round3(cursor.0), "y_px": round3(cursor.1)}))
        }
        WindowEvent::KeyboardInput { event, .. } => {
            let key = key_name(&event.logical_key)?;
            Some(json!({"kind": "key", "key": key, "pressed": event.state == ElementState::Pressed, "repeat": event.repeat}))
        }
        WindowEvent::ModifiersChanged(m) => {
            let s = m.state();
            Some(json!({"kind": "modifiers", "shift": s.shift_key(), "ctrl": s.control_key(), "alt": s.alt_key()}))
        }
        WindowEvent::SurfaceResized(size) => {
            // width, height and dpr are integers in the raw event vocabulary
            // (contract §3): Blood's poll parser reads them as u64, so a
            // float like 2000.0 would read as 0 and the handler would clamp
            // the window to its 320x200 minimum.
            let w = (size.width as f64 / dpr).round().max(1.0) as u64;
            let h = (size.height as f64 / dpr).round().max(1.0) as u64;
            Some(json!({"kind": "resize", "width": w, "height": h, "dpr": dpr_u}))
        }
        WindowEvent::Focused(focused) => Some(json!({"kind": "focus", "focused": focused})),
        WindowEvent::CloseRequested => Some(json!({"kind": "close"})),
        WindowEvent::RedrawRequested => Some(json!({"kind": "redraw"})),
        _ => None,
    }
}

fn key_name(key: &Key) -> Option<String> {
    match key {
        Key::Named(NamedKey::Escape) => Some("Escape".to_string()),
        Key::Named(NamedKey::Tab) => Some("Tab".to_string()),
        Key::Named(NamedKey::Enter) => Some("Enter".to_string()),
        Key::Named(NamedKey::Backspace) => Some("Backspace".to_string()),
        Key::Character(s) => {
            // keyboard-types has no NamedKey::Space: space arrives as the
            // character " ".
            if s.as_str() == " " {
                return Some("Space".to_string());
            }
            let up = s.as_str().to_ascii_uppercase();
            let mut chars = up.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_alphabetic() => Some(up),
                _ => None,
            }
        }
        _ => None,
    }
}

// ----------------------------------------------------------------- frames ---

/// One built frame: the GPU resources, the measured layout document and the
/// pick request (device px in the viewport id texture) if this request asked
/// for a fresh async pick.
struct BuiltFrame {
    render: PreparedRender,
    layout_json: Value,
    pick: Option<(u32, u32)>,
}

fn build_frame(ctx: &GpuContext, scn1: &Scn1, fonts: &Fonts, request_bytes: &[u8]) -> Result<BuiltFrame, (i32, String)> {
    let req = Request::parse(request_bytes).map_err(|e| (2, e))?;
    let expected_items = req.scene.visible_items as usize;
    if req.scene.draw_empty {
        if !scn1.items.is_empty() {
            return Err((1, "scene pack is not empty for an empty draw".to_string()));
        }
    } else if scn1.items.len() != expected_items {
        return Err((1, format!("scene pack item count {} != manifest visible_items {}", scn1.items.len(), expected_items)));
    }
    if scn1.triangles.len() as u64 != req.scene.triangles && !req.scene.draw_empty {
        return Err((1, format!("scene pack triangle count {} != {}", scn1.triangles.len(), req.scene.triangles)));
    }
    let measured = crate::text::measure_layout(&req.layout, fonts, req.dpr, req.size, req.state.ui_scale).map_err(|e| (1, e))?;
    let atlas = GlyphAtlas::build(fonts, &measured.texts).map_err(|e| (1, e))?;
    let cam = crate::camera::Camera {
        projection: if req.state.projection == "perspective" { Projection::Perspective } else { Projection::Ortho },
        target: req.effective_camera.target_m,
        yaw_deg: req.effective_camera.yaw_deg,
        pitch_deg: req.effective_camera.pitch_deg,
        distance_m: req.effective_camera.distance_m,
        ortho_height_m: req.effective_camera.ortho_height_m.unwrap_or(0.0),
        fov_deg: req.effective_camera.fov_deg.unwrap_or(45.0),
    };
    let vp = measured.viewport;
    let projector: Projector = crate::camera::projector(&cam, scn1.origin_m, vp[2], vp[3], &scn1.rel_m);
    let (types, instanced_mask) = crate::instancing::build_inst_types(scn1, &req);
    let mesh = crate::render::build_mesh_masked(scn1, &req, Some(&instanced_mask));
    let ui_verts = crate::build_ui(&req, &measured, &atlas);
    let (render, _load_ms) = PreparedRender::build(ctx, &req, &projector, &mesh, &types, &ui_verts, &atlas.pixels, crate::text::ATLAS_W, crate::text::ATLAS_H, CullPath::Auto, Instant::now());
    let pick_want = req.window.as_ref().map(|w| w.pick).unwrap_or(false);
    let pick = if pick_want {
        req.state.hover.as_ref().map(|h| {
            let dpr = req.dpr as f64;
            ((h.x_px * dpr).floor().max(0.0) as u32, (h.y_px * dpr).floor().max(0.0) as u32)
        })
    } else {
        None
    };
    Ok(BuiltFrame { render, layout_json: measured.json, pick })
}

fn status_json(ring: &HoverPicker, frame: u32, dt_ms: f64) -> Value {
    let resolved_frame: i64 = if ring.resolved > 0 { ring.last_frame as i64 } else { -1 };
    json!({
        "frame": frame,
        "resolved": ring.resolved,
        "resolved_frame": resolved_frame,
        "item_index": ring.last_item,
        "sync_waits": ring.sync_waits,
        "fence_waits": ring.fence_waits,
        "in_flight": (0..ring.slots()).any(|s| ring.in_flight(s)),
        "dt_ms": dt_ms,
    })
}

fn zero_status(frame: u32) -> Value {
    json!({"frame": frame, "resolved": 0, "resolved_frame": -1, "item_index": 0, "sync_waits": 0, "fence_waits": 0, "in_flight": false, "dt_ms": 0.0})
}

// --------------------------------------------------------------- sidecar ---

fn utc_rfc3339() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil-from-days (Howard Hinnant's days_from_civil inverse).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y0 = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y0 + 1 } else { y0 };
    format!("{y:04}-{mo:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// Write `<png>.shot.json` in the fixed key order of `scarpa.view.shot/1`.
fn write_sidecar(building_path: &str, sidecar_path: &str, meta_json: &str, kind: &str, presented: bool, title: &str, rect: [u32; 2], dpi_scale: f64, captured_at: &str, default_note: &str) -> i32 {
    let meta: Value = match serde_json::from_str(meta_json) {
        Ok(v) => v,
        Err(e) => return report_failure(building_path, 2, &format!("shot meta JSON: {e}")),
    };
    let get = |k: &str| meta.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let note = {
        let n = get("note");
        if n.is_empty() { default_note.to_string() } else { n }
    };
    let exe = {
        let e = get("app_build_sha256");
        if e.is_empty() { crate::current_exe_sha256() } else { e }
    };
    let doc = json!({
        "schema": "scarpa.view.shot/1",
        "kind": kind,
        "window_title": title,
        "window_rect_px": [rect[0], rect[1]],
        "dpi_scale": dpi_scale,
        "captured_at": captured_at,
        "app_build_sha256": exe,
        "design_hash": get("design_hash"),
        "state_hash": get("state_hash"),
        "presented": presented,
        "note": note,
    });
    if let Err(e) = std::fs::write(sidecar_path, pretty_json(&doc)) {
        return report_failure(building_path, 1, &format!("cannot write shot sidecar: {e}"));
    }
    0
}

// -------------------------------------------------------------- offscreen ---

struct OffscreenHost {
    ctx: GpuContext,
    scn1: Scn1,
    fonts: Fonts,
    meta: OpenMeta,
    frame: u32,
    ring: HoverPicker,
    last_request: Vec<u8>,
    last_layout_json: String,
}

impl OffscreenHost {
    fn frame_begin(&mut self) -> Value {
        trace("frame_begin: start");
        // Frame pacing and pick resolution: wait (bounded) until the work
        // submitted so far — the previous paint and its async pick copy — has
        // completed, so the HoverPicker's map callback has fired and `drain`
        // reads the answer. `Wait { submission_index: None, timeout }` is the
        // wait the capture path does per frame; the timeout bounds it so a
        // wedged device can never block the loop forever (a pick that misses
        // its frame simply resolves on a later one). The wait is a fence wait
        // (pacing), never a readback wait: the pick answer is read from the
        // map callback's channel, not from a block on the map. `fence_waits`
        // counts WAITED FRAMES — one per frame_begin that waited at all, set
        // once after the loop — not the number of Wait slices, which is a
        // timing quantity and would make summary.json differ between runs.
        let mut waited = false;
        if self.frame > 0 {
            let deadline = Instant::now() + Duration::from_secs(120);
            loop {
                waited = true;
                let _ = self.ctx.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_millis(2000)) });
                self.ring.drain(self.frame, 0);
                let pending = (0..self.ring.slots()).any(|s| self.ring.in_flight(s));
                if !pending || Instant::now() > deadline {
                    break;
                }
            }
        }
        if waited {
            self.ring.fence_waits += 1;
        }
        trace("frame_begin: drained");
        let st = status_json(&self.ring, self.frame, 0.0);
        trace(&format!("frame_begin: status {st}"));
        st
    }

    fn paint(&mut self, request_bytes: &[u8]) -> i32 {
        trace("paint: start");
        let built = match build_frame(&self.ctx, &self.scn1, &self.fonts, request_bytes) {
            Ok(b) => b,
            Err((code, reason)) => return report_failure(&self.meta.building_path, code, &reason),
        };
        trace("paint: built frame");
        self.last_request = request_bytes.to_vec();
        self.last_layout_json = pretty_json(&built.layout_json);
        let cmd = built.render.encode_frame(&built.render.colour_view, false);
        let mut cmds = vec![cmd];
        let slot = (self.frame as usize) % crate::hover::SLOTS;
        let mut map_after: Option<(usize, u32, u32)> = None;
        if let Some((px, py)) = built.pick {
            if !self.ring.in_flight(slot) {
                let mut enc = self.ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pick-copy") });
                let (col, row) = self.ring.copy_at(&mut enc, &built.render.id_tex, built.render.vp_px[2], built.render.vp_px[3], px, py, slot);
                cmds.push(enc.finish());
                map_after = Some((slot, col, row));
            } else {
                trace("paint: pick skipped, slot in flight");
            }
        }
        self.ctx.queue.submit(cmds);
        if let Some((slot, col, row)) = map_after {
            self.ring.map(slot, self.frame, col, row);
        }
        self.frame += 1;
        trace("paint: submitted");
        0
    }

    fn shot(&mut self, png_path: &str, sidecar_path: &str, meta_json: &str) -> i32 {
        trace("shot: start");
        if self.last_request.is_empty() {
            return report_failure(&self.meta.building_path, 1, "shot before the first painted frame");
        }
        let built = match build_frame(&self.ctx, &self.scn1, &self.fonts, &self.last_request) {
            Ok(b) => b,
            Err((code, reason)) => return report_failure(&self.meta.building_path, code, &reason),
        };
        let cmd = built.render.encode_frame(&built.render.colour_view, false);
        self.ctx.queue.submit(std::iter::once(cmd));
        trace("shot: submitted, waiting");
        let _ = self.ctx.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(60)) });
        trace("shot: waited, reading colour");
        let rgba = match built.render.read_colour() {
            Ok(v) => v,
            Err(f) => return report_failure(&self.meta.building_path, 1, &f.message()),
        };
        trace("shot: colour read");
        let (w, h) = (built.render.width_px, built.render.height_px);
        if let Err(e) = crate::write_png(png_path, w, h, &rgba) {
            return report_failure(&self.meta.building_path, 1, &format!("cannot write PNG: {e}"));
        }
        let captured_at = meta_json
            .parse::<Value>()
            .ok()
            .and_then(|v| v.get("captured_at").and_then(|c| c.as_str()).map(|s| s.to_string()))
            .unwrap_or_else(|| format!("virtual-frame:{}", self.frame));
        write_sidecar(
            &self.meta.building_path,
            sidecar_path,
            meta_json,
            "offscreen",
            false,
            &self.meta.title,
            [w, h],
            self.meta.dpr as f64,
            &captured_at,
            "offscreen target pixels (colour texture), not a presented swapchain frame: scripted mode has no surface",
        )
    }
}

// ----------------------------------------------------------------- window ---

struct WindowHost {
    event_loop: EventLoop,
    app: WindowApp,
    scn1: Scn1,
    fonts: Fonts,
    meta: OpenMeta,
    frame: u32,
    ring: Option<HoverPicker>,
    last_request: Vec<u8>,
    last_layout_json: String,
    last_begin: Option<Instant>,
    // Window-smoke counters (`scarpa_viewer_window_info`): frames actually
    // handed to the compositor, frames skipped (outdated/timeout/occluded),
    // and whether the presented-frame shot read its swapchain texture back.
    frames_presented: u64,
    present_skips: u64,
    readback_ok: bool,
}

enum Acquired {
    Tex(wgpu::SurfaceTexture),
    Skip,
    Fail(String),
}

impl WindowHost {
    fn frame_begin(&mut self) -> Value {
        let now = Instant::now();
        let dt = match self.last_begin {
            Some(t) => now.duration_since(t).as_secs_f64() * 1000.0,
            None => 0.0,
        };
        self.last_begin = Some(now);
        let Some(ctx) = self.app.ctx.as_ref() else {
            return zero_status(self.frame);
        };
        // The Fifo swapchain's acquire/present paces the window loop. On top
        // of that, when the async hover picker has a tile copy in flight, wait
        // (bounded) on the previous submission's completion fence until its
        // map callback has fired and `drain` reads the answer — the one-frame
        // hover latency then holds on any frame time (a bare non-blocking
        // `Poll` here left the highlight waiting for the next input event
        // whenever a frame outran the 16 ms pump gap, e.g. on WARP).
        // This is a fence wait (pacing, counted in `fence_waits`), never a
        // readback wait: the answer is read from the map callback's channel.
        // With nothing in flight the frame_begin does not block at all.
        let mut fence_waited = false;
        let deadline = Instant::now() + Duration::from_millis(2000);
        loop {
            let _ = ctx.device.poll(wgpu::PollType::Poll);
            let pending = match self.ring.as_mut() {
                Some(ring) => {
                    ring.drain(self.frame, 0);
                    (0..ring.slots()).any(|s| ring.in_flight(s))
                }
                None => false,
            };
            if !pending || Instant::now() > deadline {
                break;
            }
            let _ = ctx.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_millis(50)) });
            fence_waited = true;
        }
        match self.ring.as_mut() {
            Some(ring) => {
                if fence_waited {
                    ring.fence_waits += 1;
                }
                status_json(ring, self.frame, dt)
            }
            None => zero_status(self.frame),
        }
    }

    fn paint(&mut self, request_bytes: &[u8]) -> i32 {
        // No unwrap/expect on the window path: every missing piece is a typed
        // failure attributed to the building, never a panic.
        if self.app.ctx.is_none() {
            let reason = self.app.create_error.clone().unwrap_or_else(|| "cannot open window: the window was not created".to_string());
            return report_failure(&self.meta.building_path, 1, &reason);
        }
        if self.app.dirty_config {
            if let Err(reason) = self.app.reconfigure() {
                return report_failure(&self.meta.building_path, 1, &reason);
            }
        }
        let built = {
            let Some(ctx0) = self.app.ctx.as_ref() else {
                return report_failure(&self.meta.building_path, 1, "cannot open window: the window was not created");
            };
            match build_frame(ctx0, &self.scn1, &self.fonts, request_bytes) {
                Ok(b) => b,
                Err((code, reason)) => return report_failure(&self.meta.building_path, code, &reason),
            }
        };
        if self.ring.is_none() {
            let Some(ctx0) = self.app.ctx.as_ref() else {
                return report_failure(&self.meta.building_path, 1, "cannot open window: the window was not created");
            };
            self.ring = Some(HoverPicker::new(&ctx0.device, crate::hover::SLOTS));
        }
        self.last_request = request_bytes.to_vec();
        self.last_layout_json = pretty_json(&built.layout_json);
        let Some(ctx) = self.app.ctx.as_ref() else {
            return report_failure(&self.meta.building_path, 1, "cannot open window: the window was not created");
        };
        let Some(surface) = self.app.surface.as_ref() else {
            return report_failure(&self.meta.building_path, 1, "cannot open window: the window has no surface");
        };
        let acquired = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => Acquired::Tex(t),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => Acquired::Skip,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => Acquired::Skip,
            wgpu::CurrentSurfaceTexture::Validation => Acquired::Fail("surface texture validation error".to_string()),
        };
        let tex = match acquired {
            Acquired::Tex(t) => t,
            Acquired::Skip => {
                // Outdated/lost: reconfigure on the next frame (dirty_config);
                // timed out/occluded: skip this frame. Never blocks.
                self.present_skips += 1;
                if self.app.window.is_some() {
                    self.app.dirty_config = true;
                }
                self.frame += 1;
                return 0;
            }
            Acquired::Fail(reason) => return report_failure(&self.meta.building_path, 1, &reason),
        };
        // The frame's attachments (colour/depth) are sized for the layout's
        // window size; the swapchain texture is the surface's real size. If
        // they differ (a first frame painted before the OS resize event told
        // the handler the real size, a mid-resize acquire) encoding would
        // trip wgpu validation ("Attachments have differing sizes"), so skip
        // this frame and reconfigure on the next one.
        if tex.texture.width() != built.render.width_px || tex.texture.height() != built.render.height_px {
            self.present_skips += 1;
            self.app.dirty_config = true;
            self.frame += 1;
            return 0;
        }
        let view = tex.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let cmd = built.render.encode_frame(&view, false);
        let mut cmds = vec![cmd];
        let slot = (self.frame as usize) % crate::hover::SLOTS;
        let mut map_after: Option<(usize, u32, u32)> = None;
        if let (Some((px, py)), Some(ring)) = (built.pick, self.ring.as_ref()) {
            if !ring.in_flight(slot) {
                let mut enc = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pick-copy") });
                let (col, row) = ring.copy_at(&mut enc, &built.render.id_tex, built.render.vp_px[2], built.render.vp_px[3], px, py, slot);
                cmds.push(enc.finish());
                map_after = Some((slot, col, row));
            }
        }
        ctx.queue.submit(cmds);
        ctx.queue.present(tex);
        self.frames_presented += 1;
        if let (Some((slot, col, row)), Some(ring)) = (map_after, self.ring.as_mut()) {
            ring.map(slot, self.frame, col, row);
        }
        self.frame += 1;
        0
    }

    /// A presented shot: paint the last request into the acquired swapchain
    /// texture, copy that texture to a readback buffer in the same submission,
    /// present, then read the buffer. Requires a surface with COPY_SRC;
    /// refuses typed rather than substituting an offscreen frame.
    fn shot(&mut self, png_path: &str, sidecar_path: &str, meta_json: &str) -> i32 {
        if self.last_request.is_empty() {
            return report_failure(&self.meta.building_path, 1, "shot before the first painted frame");
        }
        if self.app.ctx.is_none() || self.app.surface.is_none() {
            return report_failure(&self.meta.building_path, 1, "cannot open window: the window was not created");
        }
        if !self.app.presented_copy {
            return report_failure(&self.meta.building_path, 1, "presented shot unavailable: the surface capabilities do not list COPY_SRC");
        }
        if self.app.dirty_config {
            if let Err(reason) = self.app.reconfigure() {
                return report_failure(&self.meta.building_path, 1, &reason);
            }
        }
        let Some(ctx) = self.app.ctx.as_ref() else {
            return report_failure(&self.meta.building_path, 1, "cannot open window: the window was not created");
        };
        let built = match build_frame(ctx, &self.scn1, &self.fonts, &self.last_request) {
            Ok(b) => b,
            Err((code, reason)) => return report_failure(&self.meta.building_path, code, &reason),
        };
        let Some(surface) = self.app.surface.as_ref() else {
            return report_failure(&self.meta.building_path, 1, "cannot open window: the window has no surface");
        };
        let tex = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            _ => return report_failure(&self.meta.building_path, 1, "presented shot: the surface returned no texture"),
        };
        let (w, h) = (built.render.width_px, built.render.height_px);
        if tex.texture.width() != w || tex.texture.height() != h {
            return report_failure(
                &self.meta.building_path,
                1,
                &format!(
                    "presented shot: surface texture {}x{} != frame {w}x{h} (the window was resized; retry after the next frame)",
                    tex.texture.width(),
                    tex.texture.height()
                ),
            );
        }
        let view = tex.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let cmd = built.render.encode_frame(&view, false);
        let bpr = ((w * 4 + 255) / 256) * 256;
        let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shot-readback"),
            size: (bpr as u64) * (h as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("shot-copy") });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &tex.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let copy = enc.finish();
        ctx.queue.submit([cmd, copy]);
        ctx.queue.present(tex);
        self.frames_presented += 1;
        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = ctx.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        match rx.recv() {
            Ok(Ok(())) => {}
            _ => return report_failure(&self.meta.building_path, 1, "presented shot: readback map failed"),
        }
        let swap = ctx.format == wgpu::TextureFormat::Bgra8Unorm;
        let rgba = {
            let data = match slice.get_mapped_range() {
                Ok(d) => d,
                Err(e) => return report_failure(&self.meta.building_path, 1, &format!("presented shot: mapped range: {e}")),
            };
            let mut out = vec![0u8; (w * h * 4) as usize];
            for row in 0..h as usize {
                for col in 0..w as usize {
                    let s = row * bpr as usize + col * 4;
                    let d = row * (w as usize) * 4 + col * 4;
                    if swap {
                        out[d] = data[s + 2];
                        out[d + 1] = data[s + 1];
                        out[d + 2] = data[s];
                        out[d + 3] = data[s + 3];
                    } else {
                        out[d..d + 4].copy_from_slice(&data[s..s + 4]);
                    }
                }
            }
            out
        };
        buf.unmap();
        if let Err(e) = crate::write_png(png_path, w, h, &rgba) {
            return report_failure(&self.meta.building_path, 1, &format!("cannot write PNG: {e}"));
        }
        let sidecar_code = write_sidecar(
            &self.meta.building_path,
            sidecar_path,
            meta_json,
            "presented",
            true,
            &self.meta.title,
            [w, h],
            self.app.scale,
            &utc_rfc3339(),
            "pixels copied from the acquired swapchain texture before present()",
        );
        if sidecar_code == 0 {
            self.readback_ok = true;
        }
        sidecar_code
    }
}

// ------------------------------------------------------------------ hosts ---

fn open_host(request_bytes: &[u8], scene_bytes: &[u8]) -> i32 {
    let req = match Request::parse(request_bytes) {
        Ok(r) => r,
        Err(e) => return report_failure("", 2, &e),
    };
    let bp = req.building_path.clone();
    let scn1 = match Scn1::parse(scene_bytes) {
        Ok(s) => s,
        Err(e) => return report_failure(&bp, 1, &format!("scene pack rejected: {e}")),
    };
    let expected_items = req.scene.visible_items as usize;
    if req.scene.draw_empty {
        if !scn1.items.is_empty() {
            return report_failure(&bp, 1, "scene pack is not empty for an empty draw");
        }
    } else if scn1.items.len() != expected_items {
        return report_failure(&bp, 1, &format!("scene pack item count {} != manifest visible_items {}", scn1.items.len(), expected_items));
    }
    if scn1.triangles.len() as u64 != req.scene.triangles && !req.scene.draw_empty {
        return report_failure(&bp, 1, &format!("scene pack triangle count {} != {}", scn1.triangles.len(), req.scene.triangles));
    }
    let Some(spec) = req.window.clone() else {
        return report_failure(&bp, 2, "window host request has no `window` object");
    };
    let fonts = match Fonts::load() {
        Ok(f) => f,
        Err(e) => return report_failure(&bp, 1, &e),
    };
    let meta = OpenMeta { building_path: bp.clone(), title: spec.title.clone(), adapter: req.adapter.clone(), dpr: req.dpr };
    if spec.mode == "offscreen" {
        let dev = match GpuDevice::new(&req.adapter) {
            Ok(d) => d,
            Err(f) => return report_failure(&bp, 1, &f.message()),
        };
        let ctx = match dev.context(wgpu::TextureFormat::Rgba8Unorm) {
            Ok(c) => c,
            Err(f) => return report_failure(&bp, 1, &f.message()),
        };
        let ring = HoverPicker::new(&ctx.device, crate::hover::SLOTS);
        let host = OffscreenHost { ctx, scn1, fonts, meta, frame: 0, ring, last_request: Vec::new(), last_layout_json: String::new() };
        HOST.with(|h| {
            *h.borrow_mut() = Some(Host::Offscreen(Box::new(host)));
        });
        0
    } else if spec.mode == "window" {
        let event_loop = match EventLoop::new() {
            Ok(e) => e,
            Err(e) => return report_failure(&bp, 1, &format!("cannot open window: {e}")),
        };
        let app = WindowApp {
            pending: Some(meta.clone()),
            created: false,
            create_error: None,
            surface: None,
            window: None,
            ctx: None,
            presented_copy: false,
            scale: 1.0,
            size_px: [req.size[0] * req.dpr, req.size[1] * req.dpr],
            cursor: (0.0, 0.0),
            dirty_config: false,
            announced: false,
            events: Vec::new(),
            requested_logical: req.size,
            frame_px: [0, 0],
            work_area_px: None,
            fit_clamped: false,
        };
        let host = WindowHost { event_loop, app, scn1, fonts, meta, frame: 0, ring: None, last_request: Vec::new(), last_layout_json: String::new(), last_begin: None, frames_presented: 0, present_skips: 0, readback_ok: false };
        HOST.with(|h| {
            *h.borrow_mut() = Some(Host::Window(Box::new(host)));
        });
        0
    } else {
        report_failure(&bp, 2, &format!("window mode {} unsupported", spec.mode))
    }
}

fn poll_window(host: &mut WindowHost, buf: &mut [u8]) -> i32 {
    let timeout = Some(Duration::from_millis(16));
    let status = {
        let host = &mut *host;
        match host.event_loop.pump_events_ext() {
            Some(pump) => pump.pump_app_events(timeout, &mut host.app),
            None => {
                eprintln!("scarpa view for {}: cannot open window: this platform cannot pump events", host.meta.building_path);
                return -3;
            }
        }
    };
    if let Some(err) = host.app.create_error.as_ref() {
        eprintln!("scarpa view for {}: {}", host.meta.building_path, err);
        return -3;
    }
    let exit = matches!(status, PumpStatus::Exit(_));
    let events: Vec<Value> = host.app.events.drain(..).collect();
    let doc = json!({"events": events, "exit": exit});
    write_buf(buf, &doc.to_string())
}

// ------------------------------------------------------------------- C ABI ---
/// A caught panic in a window host entry point is reported as a typed line
/// on stderr (the default hook already printed the panic; this names the
/// step and keeps the exit typed) and turned into the fallback return value.
fn panicked(what: &str, payload: Box<dyn std::any::Any + Send>, fallback: i64) -> i64 {
    let msg = if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    };
    eprintln!("scarpa view: internal error in {what}: {msg}");
    fallback
}


// All scarpa_viewer_window_* exports use 64-bit lengths/targets and i64
// returns (Blood u64 / i64): >= 0 byte count or status, < 0 error codes.

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_open(request: *const u8, request_len: u64, scene: *const u8, scene_len: u64) -> i64 {
    if request.is_null() || scene.is_null() {
        eprintln!("scarpa view: window request is null");
        return 2;
    }
    let request_bytes = unsafe { std::slice::from_raw_parts(request, request_len as usize) };
    let scene_bytes = unsafe { std::slice::from_raw_parts(scene, scene_len as usize) };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| open_host(request_bytes, scene_bytes))) {
        Ok(code) => code as i64,
        Err(_) => {
            eprintln!("scarpa view: window host panicked");
            1
        }
    }
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_poll(buf: *mut u8, cap: u64) -> i64 {
    if buf.is_null() {
        return -1;
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(buf, cap as usize) };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        HOST.with(|h| {
            let mut b = h.borrow_mut();
            match b.as_mut() {
                Some(Host::Window(w)) => poll_window(w, slice) as i64,
                _ => -2,
            }
        })
    }));
    match r { Ok(v) => v, Err(p) => panicked("scarpa_viewer_window_poll", p, -3) }
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_frame_begin(buf: *mut u8, cap: u64) -> i64 {
    if buf.is_null() {
        return -1;
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(buf, cap as usize) };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        HOST.with(|h| {
            let mut b = h.borrow_mut();
            let status = match b.as_mut() {
                Some(Host::Window(w)) => w.frame_begin(),
                Some(Host::Offscreen(o)) => o.frame_begin(),
                None => return -2,
            };
            write_buf(slice, &status.to_string()) as i64
        })
    }));
    match r { Ok(v) => v, Err(p) => panicked("scarpa_viewer_window_frame_begin", p, -2) }
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_paint(request: *const u8, request_len: u64, target: i64) -> i64 {
    if request.is_null() {
        eprintln!("scarpa view: window paint request is null");
        return 2;
    }
    let request_bytes = unsafe { std::slice::from_raw_parts(request, request_len as usize) };
    let target = target as i32;
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        HOST.with(|h| {
            let mut b = h.borrow_mut();
            match b.as_mut() {
                Some(Host::Window(w)) => {
                    if target != 0 {
                        return report_failure(&w.meta.building_path, 2, "a window session paints the surface view (target 0)") as i64;
                    }
                    w.paint(request_bytes) as i64
                }
                Some(Host::Offscreen(o)) => {
                    if target != 1 {
                        return report_failure(&o.meta.building_path, 2, "an offscreen session paints the offscreen colour view (target 1)") as i64;
                    }
                    o.paint(request_bytes) as i64
                }
                None => {
                    eprintln!("scarpa view: window paint without an open session");
                    2
                }
            }
        })
    }));
    match r { Ok(v) => v, Err(p) => panicked("scarpa_viewer_window_paint", p, 1) }
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_shot(png_path: *const u8, png_len: u64, sidecar_path: *const u8, sidecar_len: u64, meta: *const u8, meta_len: u64) -> i64 {
    if png_path.is_null() || sidecar_path.is_null() || meta.is_null() {
        eprintln!("scarpa view: window shot arguments are null");
        return 2;
    }
    let png = unsafe { std::slice::from_raw_parts(png_path, png_len as usize) };
    let sidecar = unsafe { std::slice::from_raw_parts(sidecar_path, sidecar_len as usize) };
    let meta_bytes = unsafe { std::slice::from_raw_parts(meta, meta_len as usize) };
    let (Ok(png), Ok(sidecar), Ok(meta_text)) = (std::str::from_utf8(png), std::str::from_utf8(sidecar), std::str::from_utf8(meta_bytes)) else {
        eprintln!("scarpa view: window shot arguments are not UTF-8");
        return 2;
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        HOST.with(|h| {
            let mut b = h.borrow_mut();
            match b.as_mut() {
                Some(Host::Window(w)) => w.shot(png, sidecar, meta_text) as i64,
                Some(Host::Offscreen(o)) => o.shot(png, sidecar, meta_text) as i64,
                None => {
                    eprintln!("scarpa view: window shot without an open session");
                    2
                }
            }
        })
    }));
    match r { Ok(v) => v, Err(p) => panicked("scarpa_viewer_window_shot", p, 1) }
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_layout(buf: *mut u8, cap: u64) -> i64 {
    if buf.is_null() {
        return -1;
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(buf, cap as usize) };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        HOST.with(|h| {
            let b = h.borrow();
            match b.as_ref() {
                Some(Host::Window(w)) => write_buf(slice, &w.last_layout_json) as i64,
                Some(Host::Offscreen(o)) => write_buf(slice, &o.last_layout_json) as i64,
                None => -2,
            }
        })
    }));
    match r { Ok(v) => v, Err(p) => panicked("scarpa_viewer_window_layout", p, -2) }
}

/// SHA-256 of a text as 64 lowercase hex characters (the state hash in
/// observers and shot sidecars; Blood's std has no plain SHA-256).
#[no_mangle]
pub extern "C" fn scarpa_viewer_window_sha256(text: *const u8, text_len: u64, out: *mut u8, out_cap: u64) -> i64 {
    if text.is_null() || out.is_null() || out_cap < 64 {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(text, text_len as usize) };
    let digest = Sha256::digest(bytes);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut hex = [0u8; 64];
    for i in 0..32 {
        hex[i * 2] = HEX[(digest[i] >> 4) as usize];
        hex[i * 2 + 1] = HEX[(digest[i] & 15) as usize];
    }
    unsafe {
        std::ptr::copy_nonoverlapping(hex.as_ptr(), out, 64);
    }
    64
}

/// Win32 client-area HWND of the open window (the raw handle from winit's
/// HasWindowHandle), as `isize`; None when the session is not a created
/// window.
fn window_hwnd(w: &WindowHost) -> Option<isize> {
    let window = w.app.window.as_ref()?;
    use wgpu::rwh::HasWindowHandle;
    let raw = window.window_handle().ok()?.as_raw();
    match raw {
        wgpu::rwh::RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// Posted Win32 input for the interactive real-window smoke (P10-16, the
/// `--window-smoke` interaction phase): posts a real window message to the
/// open window's HWND so the message goes through winit's own Win32 wndproc
/// (WM_LBUTTONDOWN → `capture_mouse` → `PointerButton`, WM_MOUSEMOVE →
/// `PointerMoved`, WM_MOUSEWHEEL → `MouseWheel`, WM_KEYDOWN/UP →
/// `KeyboardInput`), the winit pump dispatches it, the translator turns it
/// into the contract's raw event and Blood's `handle_event` runs — the same
/// path a real mouse and keyboard take, without moving the OS cursor or
/// needing the window to be foreground.
///
/// kind: 1 move (x, y) · 2 left down · 3 left up · 4 wheel (`extra` = delta,
/// ±120 per notch) · 5 key (`extra` = virtual-key code; down + up) ·
/// 6 middle down · 7 middle up · 8 right down · 9 right up.
/// Returns 0 when posted, -1 when there is no window, -2 when PostMessageW
/// failed or the kind is unknown.
#[no_mangle]
pub extern "C" fn scarpa_viewer_window_input(kind: i64, x: i64, y: i64, extra: i64) -> i64 {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        HOST.with(|h| {
            let b = h.borrow();
            let Some(Host::Window(w)) = b.as_ref() else { return -1 };
            let Some(hwnd) = window_hwnd(w) else { return -1 };
            #[cfg(windows)]
            {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    PostMessageW, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
                    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
                };
                let lparam = (((y as u32) & 0xFFFF) << 16 | ((x as u32) & 0xFFFF)) as i32 as isize;
                let wparam: usize = match kind {
                    1 => 0,
                    2 => 0x0001, // MK_LBUTTON
                    3 => 0,
                    4 => ((extra as i32) as u16 as usize) << 16,
                    6 => 0x0010, // MK_MBUTTON
                    7 => 0,
                    8 => 0x0002, // MK_RBUTTON
                    9 => 0,
                    _ => 0,
                };
                let post = |msg: u32, wp: usize, lp: isize| -> bool {
                    unsafe { PostMessageW(hwnd as _, msg, wp, lp) != 0 }
                };
                let ok = match kind {
                    1 => post(WM_MOUSEMOVE, 0, lparam),
                    2 => post(WM_LBUTTONDOWN, wparam, lparam),
                    3 => post(WM_LBUTTONUP, 0, lparam),
                    4 => post(WM_MOUSEWHEEL, wparam, lparam),
                    6 => post(WM_MBUTTONDOWN, wparam, lparam),
                    7 => post(WM_MBUTTONUP, 0, lparam),
                    8 => post(WM_RBUTTONDOWN, wparam, lparam),
                    9 => post(WM_RBUTTONUP, 0, lparam),
                    5 => {
                        use windows_sys::Win32::UI::Input::KeyboardAndMouse::MapVirtualKeyW;
                        let vk = (extra as u32) & 0xFF;
                        let scan = unsafe { MapVirtualKeyW(vk, 0) } & 0xFF;
                        let down = (1isize) | ((scan as isize) << 16);
                        let up = down | (1isize << 30) | (1isize << 31);
                        // A real keystroke goes WM_KEYDOWN -> TranslateMessage ->
                        // WM_CHAR -> WM_KEYUP: winit builds the logical key
                        // (Key::Character("p")) from the WM_CHAR text, so a
                        // posted WM_KEYDOWN alone is an unidentified key. Post
                        // the WM_CHAR for a plain letter (A-Z; no modifiers).
                        let mut ok = post(WM_KEYDOWN, vk as usize, down);
                        if ok && (0x41..=0x5A).contains(&vk) {
                            ok = post(WM_CHAR, (vk + 32) as usize, down);
                        }
                        ok && post(WM_KEYUP, vk as usize, up)
                    }
                    _ => return -2,
                };
                if ok { 0 } else { -2 }
            }
            #[cfg(not(windows))]
            {
                let _ = (kind, x, y, extra, hwnd);
                -2
            }
        })
    }));
    match r { Ok(v) => v, Err(p) => panicked("scarpa_viewer_window_input", p, -3) }
}

/// Host state for the window smoke (`--window-smoke N`): one JSON object
/// with what the real window actually did — surface created and configured,
/// the format the pipelines were built for, whether the surface allows
/// COPY_SRC (presented shot), the swapchain pixel size, the OS scale,
/// frames handed to the presenter, frames skipped and whether the presented
/// shot read back.
#[no_mangle]
pub extern "C" fn scarpa_viewer_window_info(buf: *mut u8, cap: u64) -> i64 {
    if buf.is_null() {
        return -1;
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(buf, cap as usize) };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        HOST.with(|h| {
            let b = h.borrow();
            match b.as_ref() {
                Some(Host::Window(w)) => {
                    let fmt = w.app.ctx.as_ref().map(|c| match c.format {
                        wgpu::TextureFormat::Bgra8Unorm => "bgra8unorm",
                        wgpu::TextureFormat::Rgba8Unorm => "rgba8unorm",
                        _ => "other",
                    }).unwrap_or("none");
                    // The initial window fit (contract §2): the request, the frame,
                    // the work area the fit used and the live outer rectangle — the
                    // harness asserts the outer rectangle lies inside the work area.
                    let quad = |a: [i32; 4]| json!([a[0], a[1], a[2], a[3]]);
                    let work_json = w.app.work_area_px.map(quad).unwrap_or(Value::Null);
                    let outer_json = w.app.window.as_ref().and_then(|win| window_outer_rect(win.as_ref())).map(quad).unwrap_or(Value::Null);
                    let doc = json!({
                        "mode": "window",
                        "created": w.app.created,
                        "create_error": w.app.create_error.clone().unwrap_or_default(),
                        "format": fmt,
                        "presented_copy": w.app.presented_copy,
                        "size_px": [w.app.size_px[0], w.app.size_px[1]],
                        "dpi_scale": w.app.scale,
                        "painted_frames": w.frame,
                        "frames_presented": w.frames_presented,
                        "present_skips": w.present_skips,
                        "readback_ok": w.readback_ok,
                        "requested_logical": [w.app.requested_logical[0], w.app.requested_logical[1]],
                        "frame_px": [w.app.frame_px[0], w.app.frame_px[1]],
                        "work_area_px": work_json,
                        "window_outer_px": outer_json,
                        "fit_clamped": w.app.fit_clamped,
                    });
                    write_buf(slice, &doc.to_string()) as i64
                }
                Some(Host::Offscreen(o)) => {
                    let doc = json!({"mode": "offscreen", "created": true, "painted_frames": o.frame});
                    write_buf(slice, &doc.to_string()) as i64
                }
                None => -2,
            }
        })
    }));
    match r { Ok(v) => v, Err(p) => panicked("scarpa_viewer_window_info", p, -2) }
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_close() -> i64 {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        HOST.with(|h| {
            *h.borrow_mut() = None;
        });
    }));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    // This laptop: 1920x1080 at 125 % scaling, work area 1920x1020 (60 px
    // taskbar), window frame 18x47 (measured on the real window).
    const LAPTOP_WORK: [i32; 4] = [0, 0, 1920, 1020];
    const LAPTOP_FRAME: [i32; 2] = [18, 47];

    #[test]
    fn default_window_fits_the_work_area_on_a_125_percent_laptop() {
        let f = fit_window([1600, 1000], 1.25, LAPTOP_FRAME, LAPTOP_WORK);
        // 1600x1000 logical at 125 % = 2000x1250 physical: 80 px wider and
        // 183 px taller than the work area can hold.
        assert_eq!(f.requested_px, [2000, 1250]);
        assert!(f.clamped);
        // Fits exactly: outer == work area, at the work-area origin.
        assert_eq!(f.outer_px, [1920, 1020]);
        assert_eq!(f.inner_px, [1902, 973]);
        assert_eq!(f.outer_pos, [0, 0]);
        // The whole outer rectangle lies inside the work area.
        assert!(f.outer_pos[0] >= LAPTOP_WORK[0] && f.outer_pos[1] >= LAPTOP_WORK[1]);
        assert!(f.outer_pos[0] + f.outer_px[0] <= LAPTOP_WORK[0] + LAPTOP_WORK[2]);
        assert!(f.outer_pos[1] + f.outer_px[1] <= LAPTOP_WORK[1] + LAPTOP_WORK[3]);
        // Never below the documented 320x200 logical minimum.
        assert!(f.inner_px[0] / 1 >= 320 && f.inner_px[1] / 1 >= 200);
    }

    #[test]
    fn default_window_keeps_1600x1000_and_centres_on_a_large_display() {
        // 2560x1440 at 100 %: work area 2560x1380, frame 18x47.
        let f = fit_window([1600, 1000], 1.0, [18, 47], [0, 0, 2560, 1380]);
        assert!(!f.clamped);
        assert_eq!(f.requested_px, [1600, 1000]);
        assert_eq!(f.inner_px, [1600, 1000]);
        assert_eq!(f.outer_px, [1618, 1047]);
        // Centred: (2560-1618)/2 = 471, (1380-1047)/2 = 166.
        assert_eq!(f.outer_pos, [471, 166]);
    }

    #[test]
    fn default_window_at_100_percent_fits_a_1080p_work_area() {
        // 1920x1080 at 100 %: the 1000 logical px plus the 47 px frame is 1047
        // > 1020 work area, so the height is clamped by the frame.
        let f = fit_window([1600, 1000], 1.0, [18, 47], [0, 0, 1920, 1020]);
        assert!(f.clamped);
        assert_eq!(f.inner_px, [1600, 973]);
        assert_eq!(f.outer_px, [1618, 1020]);
        assert_eq!(f.outer_pos, [(1920 - 1618) / 2, 0]);
    }

    #[test]
    fn an_explicit_size_that_fits_is_honoured_and_centred() {
        // `--window-smoke --size 640x400` on this laptop: 640x400 logical at
        // 125 % = 800x500 physical, inside the 1920x1020 work area.
        let f = fit_window([640, 400], 1.25, LAPTOP_FRAME, LAPTOP_WORK);
        assert!(!f.clamped);
        assert_eq!(f.requested_px, [800, 500]);
        assert_eq!(f.inner_px, [800, 500]);
        assert_eq!(f.outer_px, [818, 547]);
        // Centred: (1920-818)/2 = 551, (1020-547)/2 = 236.
        assert_eq!(f.outer_pos, [551, 236]);
    }

    #[test]
    fn an_explicit_size_larger_than_the_display_is_clamped_to_the_work_area() {
        let f = fit_window([4096, 2560], 1.0, LAPTOP_FRAME, LAPTOP_WORK);
        assert!(f.clamped);
        assert_eq!(f.requested_px, [4096, 2560]);
        assert_eq!(f.inner_px, [1902, 973]);
        assert_eq!(f.outer_px, [1920, 1020]);
        assert_eq!(f.outer_pos, [0, 0]);
    }

    #[test]
    fn dpr_two_keeps_the_inner_size_on_the_render_grid() {
        // 150 % scaling -> dpr 2: the renderer paints at inner x 2 px, so the
        // physical inner size must be a multiple of 2 on both axes.
        let f = fit_window([1600, 1000], 1.5, [20, 60], LAPTOP_WORK);
        assert!(f.clamped);
        assert_eq!(f.requested_px, [2400, 1500]);
        assert_eq!(f.inner_px, [1900, 960]);
        assert_eq!(f.outer_px, [1920, 1020]);
        assert_eq!(f.outer_pos, [0, 0]);
        assert!(f.inner_px[0] % 2 == 0 && f.inner_px[1] % 2 == 0);
        // Announced logical size (physical / dpr) is still >= 320x200.
        assert!(f.inner_px[0] / 2 >= 320 && f.inner_px[1] / 2 >= 200);
        // A fitting request at dpr 2 is honoured on the grid.
        let g = fit_window([640, 400], 1.5, [20, 60], [0, 0, 2560, 1380]);
        assert!(!g.clamped);
        assert_eq!(g.inner_px, [960, 600]);
        assert_eq!(g.outer_px, [980, 660]);
        assert_eq!(g.outer_pos, [(2560 - 980) / 2, (1380 - 660) / 2]);
    }

    #[test]
    fn a_work_area_too_small_for_the_minimum_keeps_the_320x200_floor() {
        // A 300x160 work area cannot hold a 320x200 window plus its frame: the
        // window keeps the minimum and is pinned to the work-area origin (its
        // title bar stays visible) rather than opening smaller.
        let f = fit_window([640, 400], 1.0, [18, 47], [0, 0, 300, 160]);
        assert!(f.clamped);
        assert_eq!(f.inner_px, [320, 200]);
        assert_eq!(f.outer_px, [338, 247]);
        assert_eq!(f.outer_pos, [0, 0]);
    }

    #[test]
    fn the_floor_is_the_logical_minimum_at_dpr_two_as_well() {
        // 320x200 logical is the minimum: at dpr 2 that is 640x400 physical.
        let f = fit_window([320, 200], 2.0, [24, 63], [0, 0, 1920, 1020]);
        assert!(!f.clamped);
        assert_eq!(f.inner_px, [640, 400]);
        assert!(f.inner_px[0] / 2 >= 320 && f.inner_px[1] / 2 >= 200);
        // A below-minimum request cannot come from the CLI (it rejects < 320x200),
        // but the fit still floors it.
        let g = fit_window([100, 100], 1.0, [18, 47], LAPTOP_WORK);
        assert_eq!(g.inner_px, [320, 200]);
        assert!(g.clamped);
    }

    #[test]
    fn a_secondary_monitor_work_area_is_respected() {
        // A monitor to the right of the primary: work area starts at x = 1920.
        let work = [1920, 0, 1920, 1020];
        let f = fit_window([640, 400], 1.25, LAPTOP_FRAME, work);
        assert!(!f.clamped);
        assert_eq!(f.outer_px, [818, 547]);
        assert_eq!(f.outer_pos, [1920 + 551, 236]);
        assert!(f.outer_pos[0] >= work[0] && f.outer_pos[0] + f.outer_px[0] <= work[0] + work[2]);
        let g = fit_window([1600, 1000], 1.25, LAPTOP_FRAME, work);
        assert_eq!(g.outer_pos, [1920, 0]);
        assert_eq!(g.outer_px, [1920, 1020]);
    }

    #[test]
    fn every_fit_fits_inside_the_work_area_and_never_drops_below_the_minimum() {
        let scales = [1.0, 1.25, 1.5, 1.75, 2.0];
        let works: [[i32; 4]; 7] = [
            [0, 0, 1920, 1020],
            [0, 0, 1366, 728],
            [0, 0, 2560, 1380],
            [0, 0, 3840, 2100],
            [0, 0, 800, 560],
            [0, 0, 600, 420],
            [-1920, 0, 1920, 1020],
        ];
        let frames = [[0, 0], [18, 47], [24, 63]];
        let requests = [[1600, 1000], [640, 400], [4096, 2560], [320, 200]];
        for &scale in &scales {
            let dpr = dpr_for_scale(scale) as i32;
            for &work in &works {
                for &frame in &frames {
                    for &req in &requests {
                        let f = fit_window(req, scale, frame, work);
                        let tag = format!("scale {scale} work {work:?} frame {frame:?} req {req:?} -> {f:?}");
                        // Never below the documented 320x200 logical minimum.
                        assert!(f.inner_px[0] >= 320 * dpr && f.inner_px[1] >= 200 * dpr, "below minimum: {tag}");
                        assert!(f.inner_px[0] % dpr == 0 && f.inner_px[1] % dpr == 0, "off the dpr grid: {tag}");
                        // Outer = inner + frame.
                        assert_eq!(f.outer_px, [f.inner_px[0] + frame[0], f.inner_px[1] + frame[1]], "outer != inner + frame: {tag}");
                        // A request is honoured exactly when it fits (on the grid).
                        let want = [((req[0] as f64) * scale).round() as i32, ((req[1] as f64) * scale).round() as i32];
                        assert_eq!(f.requested_px, want, "requested: {tag}");
                        let want_snapped = [want[0] - want[0].rem_euclid(dpr), want[1] - want[1].rem_euclid(dpr)];
                        if !f.clamped {
                            assert_eq!(f.inner_px, want_snapped, "not clamped but not honoured: {tag}");
                        }
                        // The fit law on each axis: the wanted size raised to the
                        // floor and clamped to the work area less the frame, never
                        // below the floor.
                        let max_inner = [((work[2] - frame[0]).max(0) / dpr) * dpr, ((work[3] - frame[1]).max(0) / dpr) * dpr];
                        let expect = [
                            want_snapped[0].max(320 * dpr).min(max_inner[0].max(320 * dpr)),
                            want_snapped[1].max(200 * dpr).min(max_inner[1].max(200 * dpr)),
                        ];
                        assert_eq!(f.inner_px, expect, "inner: {tag}");
                        // When the display can hold the minimum window, the whole
                        // outer rectangle lies inside the work area.
                        let can_hold = work[2] - frame[0] >= 320 * dpr && work[3] - frame[1] >= 200 * dpr;
                        let inside = f.outer_pos[0] >= work[0]
                            && f.outer_pos[1] >= work[1]
                            && f.outer_pos[0] + f.outer_px[0] <= work[0] + work[2]
                            && f.outer_pos[1] + f.outer_px[1] <= work[1] + work[3];
                        if can_hold {
                            assert!(inside, "outer rectangle not inside the work area: {tag}");
                            // Clamped because it did not fit: tight to at least one axis
                            // — within the dpr grid remainder (the ceiling is snapped down
                            // to a multiple of dpr) — or at the floor, when the floor
                            // itself raised the size.
                            if f.clamped && (want_snapped[0] > 320 * dpr || want_snapped[1] > 200 * dpr) {
                                let near_w = work[2] - f.outer_px[0] < dpr;
                                let near_h = work[3] - f.outer_px[1] < dpr;
                                assert!(near_w || near_h || f.inner_px == [320 * dpr, 200 * dpr], "clamped but not tight to the work area: {tag}");
                            }
                            // A window with slack on an axis is centred on it.
                            if f.outer_px[0] < work[2] {
                                assert_eq!(f.outer_pos[0], work[0] + (work[2] - f.outer_px[0]) / 2, "centred x: {tag}");
                            }
                            if f.outer_px[1] < work[3] {
                                assert_eq!(f.outer_pos[1], work[1] + (work[3] - f.outer_px[1]) / 2, "centred y: {tag}");
                            }
                        } else {
                            // Cannot hold the minimum on at least one axis: that axis keeps
                            // the floor; on each axis the window is pinned to the work-area
                            // origin when it overhangs it and centred when it does not.
                            if work[2] - frame[0] < 320 * dpr {
                                assert_eq!(f.inner_px[0], 320 * dpr, "floor on the width: {tag}");
                            }
                            if work[3] - frame[1] < 200 * dpr {
                                assert_eq!(f.inner_px[1], 200 * dpr, "floor on the height: {tag}");
                            }
                            for axis in 0..2 {
                                let (w0, wl, o, p) = if axis == 0 {
                                    (work[0], work[2], f.outer_px[0], f.outer_pos[0])
                                } else {
                                    (work[1], work[3], f.outer_px[1], f.outer_pos[1])
                                };
                                if o > wl {
                                    assert_eq!(p, w0, "overhanging axis pinned to the work origin: {tag}");
                                } else {
                                    assert!(p == w0 + (wl - o) / 2 && p >= w0 && p + o <= w0 + wl, "centred on the axis: {tag}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
