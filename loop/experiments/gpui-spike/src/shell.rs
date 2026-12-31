//! Root view of the spike: title strip, plan viewport, command history echo, command line
//! and status row — wired together with GPUI entities, events and mouse/scroll/wheel input.

use std::time::{Duration, Instant};

use gpui::{
    AsyncApp, Context, CursorStyle, Entity, Hsla, MouseButton, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollDelta, ScrollEvent, Subscription,
    Window, canvas, div, point, prelude::*, px,
};

use crate::camera::{Camera, ScreenRect};
use crate::command_line::{CommandLine, CommandSubmitted};
use crate::plan::{Plan, Pt};
use crate::theme::{Theme, hex, hex_a};
use crate::viewport::paint_plan;

/// Gap in pixels between the crosshair arms; also the pickbox tolerance (radius 6 px).
pub const PICK_TOLERANCE_PX: f64 = 6.0;
pub const FIT_MARGIN_PX: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Command,
    Info,
    Normal,
    Error,
}

#[derive(Clone, Debug)]
pub struct EchoLine {
    pub text: String,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Help,
    Line { a: Pt, b: Pt },
    Circle { center: Pt, radius: f64 },
    Select(Option<String>),
    ZoomExtents,
    ZoomIn,
    ZoomOut,
    Grid(bool),
    ToggleGrid,
}

fn parse_point(s: &str) -> Result<Pt, String> {
    let (xs, ys) = s
        .split_once(',')
        .ok_or_else(|| format!("expected a point as x,y — got '{s}'"))?;
    let x: f64 = xs.trim().parse().map_err(|_| format!("'{xs}' is not a number"))?;
    let y: f64 = ys.trim().parse().map_err(|_| format!("'{ys}' is not a number"))?;
    if !x.is_finite() || !y.is_finite() {
        return Err(format!("point '{s}' is not finite"));
    }
    Ok(Pt::new(x, y))
}

/// Parse one typed command line. AutoCAD-style aliases: `L`, `C`, `Z`, `?`.
pub fn parse_command(raw: &str) -> Result<Command, String> {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    let Some((name, args)) = tokens.split_first() else {
        return Err("empty command".into());
    };
    let name = name.to_ascii_uppercase();
    match name.as_str() {
        "HELP" | "?" => Ok(Command::Help),
        "L" | "LINE" => {
            if args.len() != 2 {
                return Err("LINE expects two points: LINE x1,y1 x2,y2".into());
            }
            Ok(Command::Line { a: parse_point(args[0])?, b: parse_point(args[1])? })
        }
        "C" | "CIRCLE" => {
            if args.len() != 2 {
                return Err("CIRCLE expects a centre and radius: CIRCLE x,y r".into());
            }
            let center = parse_point(args[0])?;
            let radius: f64 = args[1].parse().map_err(|_| format!("'{}' is not a number", args[1]))?;
            if !radius.is_finite() || radius <= 0.0 {
                return Err("CIRCLE radius must be a positive number of mm".into());
            }
            Ok(Command::Circle { center, radius })
        }
        "SELECT" | "SEL" => {
            if args.len() > 1 {
                return Err("SELECT takes one entity id (or none to clear)".into());
            }
            Ok(Command::Select(args.first().map(|s| s.to_string())))
        }
        "Z" | "ZOOM" => match args.first().map(|s| s.to_ascii_uppercase()).as_deref() {
            Some("E") | Some("EXTENTS") => Ok(Command::ZoomExtents),
            Some("IN") => Ok(Command::ZoomIn),
            Some("OUT") => Ok(Command::ZoomOut),
            _ => Err("ZOOM expects E (extents), IN or OUT".into()),
        },
        "GRID" => match args.first().map(|s| s.to_ascii_uppercase()).as_deref() {
            Some("ON") | Some("1") | Some("TRUE") => Ok(Command::Grid(true)),
            Some("OFF") | Some("0") | Some("FALSE") => Ok(Command::Grid(false)),
            None | Some("TOGGLE") => Ok(Command::ToggleGrid),
            Some(other) => Err(format!("GRID expects ON, OFF or TOGGLE — got '{other}'")),
        },
        _ => Err(format!("Unknown command '{raw}'. Type HELP.")),
    }
}

pub struct ShellOptions {
    pub theme: Theme,
    pub bench_frames: Option<u64>,
    pub demo: bool,
}

struct Bench {
    target: u64,
    last: Option<Instant>,
    durations: Vec<Duration>,
}

pub struct Shell {
    theme: Theme,
    pub plan: Plan,
    pub camera: Camera,
    camera_fitted: bool,
    pub selection: Option<String>,
    pub hover: Option<String>,
    pub pointer: Option<Point<Pixels>>,
    pub pointer_world: Option<Pt>,
    pub viewport: Option<ScreenRect>,
    pub show_grid: bool,
    pub pan: Option<Point<Pixels>>,
    pub command: Entity<CommandLine>,
    echo: Vec<EchoLine>,
    frames: u64,
    bench: Option<Bench>,
    demo: bool,
    demo_applied: bool,
    _command_subscription: Subscription,
}

impl Shell {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>, opts: ShellOptions) -> Self {
        let theme = opts.theme;
        let command = cx.new(|cx| CommandLine::new(theme, cx));
        let _command_subscription = cx.subscribe(&command, |shell, _emitter, event: &CommandSubmitted, cx| {
            shell.submit_command(&event.0, cx);
        });
        if opts.demo {
            // Demo only: after the window has settled under the OS cursor, re-park the
            // crosshair on the column ring so a screenshot shows hover + pickbox + selection.
            cx.spawn(async move |shell, cx: &mut AsyncApp| {
                cx.background_executor().timer(Duration::from_millis(1100)).await;
                let _ = shell.update(cx, |shell, cx| shell.park_demo_pointer(cx));
            })
            .detach();
        }
        Self {
            theme,
            plan: Plan::sample(),
            camera: Camera::new(Pt::new(4500.0, 2500.0), 0.08),
            camera_fitted: false,
            selection: None,
            hover: None,
            pointer: None,
            pointer_world: None,
            viewport: None,
            show_grid: true,
            pan: None,
            command,
            echo: vec![EchoLine {
                text: "Scarpa gpui spike ready. Wheel = zoom at cursor · middle-drag = pan · click = pick · type HELP.".into(),
                tone: Tone::Info,
            }],
            frames: 0,
            bench: opts.bench_frames.map(|target| Bench { target, last: None, durations: Vec::new() }),
            demo: opts.demo,
            demo_applied: false,
            _command_subscription,
        }
    }

    pub fn push_echo(&mut self, text: impl Into<String>, tone: Tone) {
        self.echo.push(EchoLine { text: text.into(), tone });
        let overflow = self.echo.len().saturating_sub(2);
        if overflow > 0 {
            self.echo.drain(0..overflow);
        }
    }

    pub fn submit_command(&mut self, raw: &str, cx: &mut Context<Self>) {
        self.push_echo(format!("> {raw}"), Tone::Command);
        match parse_command(raw) {
            Ok(command) => self.apply_command(command, cx),
            Err(message) => {
                self.push_echo(message, Tone::Error);
                cx.notify();
            }
        }
    }

    fn fit_camera(&mut self) -> bool {
        if let (Some(v), Some((min, max))) = (self.viewport, self.plan.bounds()) {
            self.camera = Camera::fit(min, max, v, FIT_MARGIN_PX);
            self.camera_fitted = true;
            true
        } else {
            false
        }
    }

    fn apply_command(&mut self, command: Command, cx: &mut Context<Self>) {
        match command {
            Command::Help => {
                self.push_echo(
                    "HELP: LINE x1,y1 x2,y2 (L) · CIRCLE x,y r (C) · SELECT id (SEL) · ZOOM E|IN|OUT (Z) · GRID ON|OFF|TOGGLE · Enter repeats",
                    Tone::Normal,
                );
            }
            Command::Line { a, b } => {
                let id = self.plan.add_line(a, b);
                self.selection = Some(id.clone());
                self.push_echo(
                    format!("LINE: added {id} ({:.1}, {:.1}) -> ({:.1}, {:.1}) mm", a.x, a.y, b.x, b.y),
                    Tone::Info,
                );
            }
            Command::Circle { center, radius } => {
                let id = self.plan.add_circle(center, radius);
                self.selection = Some(id.clone());
                self.push_echo(format!("CIRCLE: added {id} at ({:.1}, {:.1}) r {radius:.1} mm", center.x, center.y), Tone::Info);
            }
            Command::Select(Some(id)) => {
                if self.plan.entity(&id).is_some() {
                    self.selection = Some(id.clone());
                    self.push_echo(format!("SELECT: {id} highlighted (primary outline + grips)"), Tone::Info);
                } else {
                    self.push_echo(format!("SELECT: no entity '{id}'. Type HELP."), Tone::Error);
                }
            }
            Command::Select(None) => {
                self.selection = None;
                self.push_echo("SELECT: cleared", Tone::Normal);
            }
            Command::ZoomExtents => {
                if self.fit_camera() {
                    self.push_echo("ZOOM: extents", Tone::Info);
                } else {
                    self.push_echo("ZOOM: viewport not measured yet", Tone::Error);
                }
            }
            Command::ZoomIn | Command::ZoomOut => {
                let factor = if matches!(command, Command::ZoomIn) { 1.25 } else { 0.8 };
                if let Some(v) = self.viewport {
                    self.camera.zoom_at(factor, v.x + v.w * 0.5, v.y + v.h * 0.5, &v);
                    self.push_echo(
                        if matches!(command, Command::ZoomIn) { "ZOOM: in (centre)" } else { "ZOOM: out (centre)" },
                        Tone::Info,
                    );
                } else {
                    self.push_echo("ZOOM: viewport not measured yet", Tone::Error);
                }
            }
            Command::Grid(on) => {
                self.show_grid = on;
                self.push_echo(format!("GRID: {}", if on { "on" } else { "off" }), Tone::Info);
            }
            Command::ToggleGrid => {
                self.show_grid = !self.show_grid;
                self.push_echo(format!("GRID: {}", if self.show_grid { "on" } else { "off" }), Tone::Info);
            }
        }
        cx.notify();
    }

    /// Called from the viewport canvas prepaint with the measured bounds (window coordinates).
    pub fn set_viewport(&mut self, rect: ScreenRect, cx: &mut Context<Self>) {
        if self.viewport == Some(rect) {
            return;
        }
        self.viewport = Some(rect);
        if !self.camera_fitted {
            self.fit_camera();
        }
        if self.demo && !self.demo_applied {
            self.demo_applied = true;
            self.park_demo_pointer(cx);
            return;
        }
        cx.notify();
    }

    /// Demo/--demo only: select `walls` and place the pointer on the column ring (world
    /// 6850, 2500 mm) so the crosshair, info-hued pickbox, hover highlight, selection halo
    /// and grips are all visible in a screenshot.
    fn park_demo_pointer(&mut self, cx: &mut Context<Self>) {
        let Some(rect) = self.viewport else { return };
        self.selection = Some("walls".into());
        self.pan = None;
        let (sx, sy) = self.camera.world_to_screen(Pt::new(6850.0, 2500.0), &rect);
        self.pointer = Some(point(px(sx), px(sy)));
        self.update_pointer_world();
        self.update_hover();
        cx.notify();
    }

    fn update_pointer_world(&mut self) {
        self.pointer_world = match (self.pointer, self.viewport) {
            (Some(p), Some(v)) => Some(self.camera.screen_to_world(p.x.as_f32(), p.y.as_f32(), &v)),
            _ => None,
        };
    }

    fn update_hover(&mut self) {
        let tol_world = PICK_TOLERANCE_PX / self.camera.px_per_mm;
        self.hover = if self.pan.is_some() {
            None
        } else {
            self.pointer_world.and_then(|w| self.plan.hit_test(w, tol_world))
        };
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.pointer = Some(ev.position);
        if let (Some(v), Some(last)) = (self.viewport, self.pan) {
            self.camera.pan_by_screen(
                ev.position.x.as_f32() - last.x.as_f32(),
                ev.position.y.as_f32() - last.y.as_f32(),
            );
            self.pan = Some(ev.position);
            self.pointer_world =
                Some(self.camera.screen_to_world(ev.position.x.as_f32(), ev.position.y.as_f32(), &v));
            self.hover = None;
        } else {
            self.update_pointer_world();
            self.update_hover();
        }
        // Every pointer move notifies: the crosshair must track the cursor on the next frame.
        cx.notify();
    }

    fn on_mouse_down_left(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Clicking the drawing keeps the command line as the typing surface.
        let focus = self.command.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
        self.pointer = Some(ev.position);
        self.update_pointer_world();
        self.update_hover();
        self.selection = self.hover.clone();
        cx.notify();
    }

    fn on_mouse_down_middle(&mut self, ev: &MouseDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.pan = Some(ev.position);
        self.pointer = Some(ev.position);
        self.hover = None;
        cx.notify();
    }

    fn on_mouse_up(&mut self, _ev: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.pan.take().is_some() {
            self.update_hover();
            cx.notify();
        }
    }

    fn on_mouse_exit(&mut self, _ev: &MouseExitEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.pointer = None;
        self.pointer_world = None;
        self.hover = None;
        self.pan = None;
        cx.notify();
    }

    fn on_scroll(&mut self, ev: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(v) = self.viewport else { return };
        let notches = match ev.delta {
            ScrollDelta::Lines(p) => f64::from(p.y),
            ScrollDelta::Pixels(p) => f64::from(p.y) / 40.0,
        };
        if notches == 0.0 || !notches.is_finite() {
            return;
        }
        // Wheel up (positive y) zooms in, anchored at the pointer.
        let factor = 1.15_f64.powf(notches);
        self.camera
            .zoom_at(factor, ev.position.x.as_f32(), ev.position.y.as_f32(), &v);
        self.pointer = Some(ev.position);
        self.update_pointer_world();
        self.update_hover();
        cx.notify();
    }
}

fn status_cell(text: String, color: Hsla) -> impl IntoElement {
    div().text_color(color).child(text)
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // ---- optional continuous-redraw frame benchmark ----
        let mut bench_result: Option<(usize, f64, f64, f64, f64)> = None;
        if let Some(bench) = self.bench.as_mut() {
            window.request_animation_frame();
            let now = Instant::now();
            if let Some(last) = bench.last {
                bench.durations.push(now.duration_since(last));
            }
            bench.last = Some(now);
            if bench.durations.len() as u64 >= bench.target {
                let mut d = std::mem::take(&mut bench.durations);
                d.sort();
                let n = d.len();
                let ms = |dur: Duration| dur.as_secs_f64() * 1000.0;
                let mean = d.iter().map(|x| ms(*x)).sum::<f64>() / n as f64;
                bench_result = Some((
                    n,
                    ms(d[n / 2]),
                    ms(d[(n * 95 / 100).min(n - 1)]),
                    ms(d[n - 1]),
                    mean,
                ));
            }
        }
        if let Some((n, p50, p95, max, mean)) = bench_result {
            println!("BENCH frames={n} p50_ms={p50:.2} p95_ms={p95:.2} max_ms={max:.2} mean_ms={mean:.2}");
            self.bench = None;
            cx.quit();
        }
        self.frames += 1;

        let theme = self.theme;
        let (issued, proposed) = self.plan.counts();
        let selection = self.selection.clone();
        let hover = self.hover.clone();
        let pointer = self.pointer;
        let camera = self.camera;
        let show_grid = self.show_grid;
        let panning = self.pan.is_some();
        let world_text = match self.pointer_world {
            Some(w) => format!("x {:.3}  y {:.3} mm", w.x, w.y),
            None => "x —  y — mm".to_string(),
        };
        let scale_text = format!("{} ({:.4} px/mm)", camera.scale_label(), camera.px_per_mm);
        let grid_text = if show_grid { "GRID on" } else { "GRID off" };
        let sel_text = format!("SEL {}", selection.clone().unwrap_or_else(|| "none".into()));
        let hover_text = format!("HOVER {}", hover.clone().unwrap_or_else(|| "—".into()));
        let focus_text = if self.command.read(cx).focus_handle().is_focused(window) {
            ("command line has focus".to_string(), hex(theme.success))
        } else {
            ("click command line to type".to_string(), hex(theme.warning))
        };

        // ---- viewport element (custom-painted canvas + pointer/wheel handlers) ----
        let paint_plan_data = self.plan.clone();
        let paint_selection = selection.clone();
        let paint_hover = hover.clone();
        let prepaint_shell = cx.entity().downgrade();
        let viewport_el = div()
            .id("plan-viewport")
            .relative()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .bg(hex(theme.canvas))
            .cursor(if panning { CursorStyle::ClosedHand } else { CursorStyle::Crosshair })
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down_left))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down_middle))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::on_mouse_up))
            .on_mouse_exit(cx.listener(Self::on_mouse_exit))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(
                canvas(
                    move |bounds, _window, cx| {
                        let rect = ScreenRect {
                            x: bounds.origin.x.as_f32(),
                            y: bounds.origin.y.as_f32(),
                            w: bounds.size.width.as_f32(),
                            h: bounds.size.height.as_f32(),
                        };
                        let _ = prepaint_shell.update(cx, |shell, cx| shell.set_viewport(rect, cx));
                    },
                    move |bounds, _state, window, _cx| {
                        paint_plan(
                            window,
                            bounds,
                            &paint_plan_data,
                            &camera,
                            paint_selection.as_deref(),
                            paint_hover.as_deref(),
                            pointer,
                            show_grid,
                            panning,
                            &theme,
                        );
                    },
                )
                .size_full(),
            );

        // ---- title strip ----
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(30.0))
            .px_3()
            .bg(hex(theme.chrome))
            .border_b_1()
            .border_color(hex(theme.border))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("SCARPA — gpui spike"))
                    .child(
                        div()
                            .text_color(hex(theme.ink_muted))
                            .child("Tokyonight dark · Win32 + Direct3D 11 + DirectWrite · spike, not an issued drawing"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .font_family("IBM Plex Mono")
                    .text_size(px(11.0))
                    .child(
                        div()
                            .px_1()
                            .rounded(px(2.0))
                            .bg(hex(theme.panel_raised))
                            .text_color(hex(theme.ink_muted))
                            .child(format!("ISSUED {issued}")),
                    )
                    .child(
                        div()
                            .px_1()
                            .rounded(px(2.0))
                            .bg(hex_a(theme.proposed, 0.18))
                            .text_color(hex(0xb794f6))
                            .child(format!("PROPOSED {proposed} · ghost, never issued")),
                    ),
            );

        // ---- command history echo (last two lines) ----
        let echo_rows = self
            .echo
            .iter()
            .map(|line| {
                let color = match line.tone {
                    Tone::Command => hex(theme.ink_muted),
                    Tone::Info => hex(theme.info),
                    Tone::Normal => hex(theme.ink),
                    Tone::Error => hex(theme.error),
                };
                div()
                    .h(px(17.0))
                    .w_full()
                    .truncate()
                    .font_family("IBM Plex Mono")
                    .text_size(px(11.5))
                    .text_color(color)
                    .child(line.text.clone())
            })
            .collect::<Vec<_>>();
        let echo_strip = div()
            .flex()
            .flex_col()
            .w_full()
            .px_3()
            .py_1()
            .children(echo_rows);

        // ---- command line row ----
        let command_row = div()
            .w_full()
            .px_3()
            .border_t_1()
            .border_color(hex(theme.border))
            .child(self.command.clone());

        // ---- status row ----
        let status_row = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(24.0))
            .px_3()
            .gap_3()
            .bg(hex(theme.chrome))
            .border_t_1()
            .border_color(hex(theme.border))
            .font_family("IBM Plex Mono")
            .text_size(px(11.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(status_cell(world_text, hex(theme.ink)))
                    .child(status_cell(grid_text.to_string(), if show_grid { hex(theme.success) } else { hex(theme.ink_muted) }))
                    .child(status_cell(sel_text, if selection.is_some() { hex(theme.primary) } else { hex(theme.ink_muted) }))
                    .child(status_cell(hover_text, if hover.is_some() { hex(theme.info) } else { hex(theme.ink_muted) })),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(status_cell(scale_text, hex(theme.ink_muted)))
                    .child(status_cell(focus_text.0, focus_text.1))
                    .child(status_cell(format!("frame {}", self.frames), hex(theme.ink_muted))),
            );

        // ---- bottom assembly ----
        let bottom = div()
            .flex()
            .flex_col()
            .w_full()
            .bg(hex(theme.panel))
            .border_t_1()
            .border_color(hex(theme.border))
            .child(echo_strip)
            .child(command_row);

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(hex(theme.canvas))
            .text_color(hex(theme.ink))
            .font_family("IBM Plex Sans")
            .text_size(px(12.0))
            .child(header)
            .child(viewport_el)
            .child(bottom)
            .child(status_row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_aliases_and_arguments() {
        assert_eq!(parse_command("?"), Ok(Command::Help));
        assert_eq!(parse_command("help"), Ok(Command::Help));
        assert_eq!(
            parse_command("L 100,200 300,400"),
            Ok(Command::Line { a: Pt::new(100.0, 200.0), b: Pt::new(300.0, 400.0) })
        );
        assert_eq!(
            parse_command("c 1000,2e3 450.5"),
            Ok(Command::Circle { center: Pt::new(1000.0, 2000.0), radius: 450.5 })
        );
        assert_eq!(parse_command("select walls"), Ok(Command::Select(Some("walls".into()))));
        assert_eq!(parse_command("SEL"), Ok(Command::Select(None)));
        assert_eq!(parse_command("Z E"), Ok(Command::ZoomExtents));
        assert_eq!(parse_command("zoom extents"), Ok(Command::ZoomExtents));
        assert_eq!(parse_command("zoom in"), Ok(Command::ZoomIn));
        assert_eq!(parse_command("zoom out"), Ok(Command::ZoomOut));
        assert_eq!(parse_command("grid off"), Ok(Command::Grid(false)));
        assert_eq!(parse_command("GRID"), Ok(Command::ToggleGrid));
    }

    #[test]
    fn rejects_bad_input_with_plain_words() {
        assert!(parse_command("line 1,2").unwrap_err().contains("two points"));
        assert!(parse_command("line 1 2 3 4").unwrap_err().contains("two points"));
        assert!(parse_command("circle 0,0 -5").unwrap_err().contains("positive"));
        assert!(parse_command("circle 0,0 nan").unwrap_err().contains("positive"));
        assert!(parse_command("select a b").unwrap_err().contains("one entity id"));
        assert!(parse_command("zoom sideways").unwrap_err().contains("E (extents)"));
        assert!(parse_command("grid maybe").unwrap_err().contains("ON, OFF or TOGGLE"));
        assert!(parse_command("frobnicate").unwrap_err().contains("Unknown command 'frobnicate'"));
    }

    /// Headless GPUI test: a simulated window with the real Shell root view. Literal text is
    /// typed into the focused command line and Enter is dispatched as a key binding; the
    /// action emits CommandSubmitted, the Shell's subscription runs the command, and the
    /// plan/selection change. No desktop window is opened.
    #[gpui::test]
    async fn typing_in_a_simulated_window_runs_commands(cx: &mut gpui::TestAppContext) {
        use gpui::VisualTestContext;

        let _ = cx.update(|cx| {
            let _ = crate::load_fonts(cx);
            crate::command_line::bind_keys(cx);
        });
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |window, cx| {
                    let shell = cx.new(|cx| {
                        Shell::new(
                            window,
                            cx,
                            ShellOptions { theme: Theme::TOKYONIGHT, bench_frames: None, demo: false },
                        )
                    });
                    let focus = shell.read(cx).command.read(cx).focus_handle().clone();
                    window.focus(&focus, cx);
                    shell
                })
            })
            .await
            .unwrap();
        let handle = window.into();
        let mut vcx = VisualTestContext::from_window(handle, cx);
        let shell = window.root(&mut vcx).unwrap();
        vcx.run_until_parked();

        vcx.simulate_input("line 100,100 500,100");
        let typed = shell.read_with(&vcx, |shell, app| shell.command.read(app).text.clone());
        assert_eq!(typed, "line 100,100 500,100", "simulated typing should reach the command line");
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();

        let (ids, selection) = shell.read_with(&vcx, |shell, _| {
            (
                shell.plan.entities.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
                shell.selection.clone(),
            )
        });
        assert!(ids.iter().any(|id| id == "line-1"), "LINE should add line-1, ids: {ids:?}");
        assert_eq!(selection.as_deref(), Some("line-1"));

        vcx.simulate_input("select walls");
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        let selection = shell.read_with(&vcx, |shell, _| shell.selection.clone());
        assert_eq!(selection.as_deref(), Some("walls"));

        // Backspace edits the line: "grix" -> backspace -> "d" gives "grid"; Enter runs it.
        vcx.simulate_input("grix");
        vcx.simulate_keystrokes("backspace");
        vcx.simulate_input("d");
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        let grid = shell.read_with(&vcx, |shell, _| shell.show_grid);
        assert!(!grid, "GRID toggled by typed command should turn the grid off");
        // Enter on an empty line repeats the last command (AutoCAD habit).
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        let (grid, tone) = shell.read_with(&vcx, |shell, _| {
            (shell.show_grid, shell.echo.last().map(|e| e.tone))
        });
        assert!(grid, "Enter on an empty line should repeat GRID and turn the grid back on");
        assert_eq!(tone, Some(Tone::Info));
    }

    #[test]
    fn echo_keeps_only_the_last_two_lines() {
        let theme = Theme::TOKYONIGHT;
        // Exercise the pure echo bookkeeping without building a window.
        let mut echo: Vec<EchoLine> = Vec::new();
        for i in 0..5 {
            echo.push(EchoLine { text: format!("line {i}"), tone: Tone::Normal });
            let overflow = echo.len().saturating_sub(2);
            if overflow > 0 {
                echo.drain(0..overflow);
            }
        }
        assert_eq!(echo.len(), 2);
        assert_eq!(echo[0].text, "line 3");
        assert_eq!(echo[1].text, "line 4");
        let _ = theme;
    }
}
