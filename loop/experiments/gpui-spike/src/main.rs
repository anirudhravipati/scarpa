//! Scarpa gpui spike — a timeboxed validation of Zed Industries' GPUI 0.3.0 on Windows:
//! native window, bundled IBM Plex TTFs, a custom-painted 2D plan viewport (lines, arc,
//! circles, polygon fill, PROPOSED ghost, selection halo + grips, cursor crosshair),
//! wheel zoom at the cursor, middle-drag pan, a single-line command line with real text
//! input and a status row.
//!
//! Flags:
//!   --smoke <ms>    open the window, wait <ms>, close it and exit 0 (no window left open)
//!   --bench <n>     force continuous redraws, print frame-interval p50/p95/max, exit 0
//!   --demo          pre-select `walls` and park the pointer on the column ring (screenshots)
//!   --print-plan    print the sample plan and exit without opening a window

mod camera;
mod command_line;
mod plan;
mod shell;
mod theme;
mod viewport;

use std::borrow::Cow;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Bounds, QuitMode, TaskExt as _, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};
use gpui_platform::application;

use crate::plan::Plan;
use crate::shell::{Shell, ShellOptions};
use crate::theme::Theme;

#[derive(Debug, Default)]
struct Args {
    smoke_ms: Option<u64>,
    bench_frames: Option<u64>,
    demo: bool,
    print_plan: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--smoke" => {
                let v = it.next().ok_or("--smoke needs a millisecond value")?;
                let ms: u64 = v.parse().map_err(|_| format!("--smoke: '{v}' is not a number"))?;
                args.smoke_ms = Some(ms);
            }
            "--bench" => {
                let v = it.next().ok_or("--bench needs a frame count")?;
                let n: u64 = v.parse().map_err(|_| format!("--bench: '{v}' is not a number"))?;
                if n < 10 {
                    return Err("--bench needs at least 10 frames".into());
                }
                args.bench_frames = Some(n);
            }
            "--demo" => args.demo = true,
            "--print-plan" => args.print_plan = true,
            "-h" | "--help" => {
                println!("usage: scarpa-gpui-spike [--smoke <ms>] [--bench <frames>] [--demo] [--print-plan]");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(args)
}

/// Register the bundled IBM Plex TTFs (OFL 1.1, unmodified upstream files) with GPUI.
/// On Windows this feeds GPUI's DirectWrite text system; returns the Plex families it reports.
fn load_fonts(cx: &App) -> Result<Vec<String>, String> {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Bold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexMono-SemiBold.ttf").as_slice()),
    ];
    cx.text_system().add_fonts(fonts).map_err(|e| format!("add_fonts failed: {e:#}"))?;
    Ok(cx
        .text_system()
        .all_font_names()
        .into_iter()
        .filter(|name| name.contains("Plex"))
        .collect())
}

fn print_plan() {
    let plan = Plan::sample();
    let (issued, proposed) = plan.counts();
    println!("sample plan: {issued} issued, {proposed} proposed");
    for e in &plan.entities {
        println!("  {:<16} layer={:<10} state={:?} pen={:.1}px", e.id, e.layer, e.state, e.pen_px);
    }
    let (min, max) = plan.bounds().expect("sample plan has entities");
    println!("bounds: ({:.1}, {:.1}) .. ({:.1}, {:.1}) mm", min.x, min.y, max.x, max.y);
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("scarpa-gpui-spike: {e}");
            std::process::exit(2);
        }
    };
    if args.print_plan {
        print_plan();
        return;
    }

    let startup = Instant::now();
    let smoke_ms = args.smoke_ms;
    let bench_frames = args.bench_frames;
    let demo = args.demo;

    application().with_quit_mode(QuitMode::LastWindowClosed).run(move |cx: &mut App| {
        match load_fonts(cx) {
            Ok(names) => println!("scarpa-gpui-spike: IBM Plex families registered: [{}]", names.join(", ")),
            Err(e) => eprintln!("scarpa-gpui-spike: font registration failed: {e}"),
        }
        command_line::bind_keys(cx);
        let theme = Theme::TOKYONIGHT;
        let bounds = Bounds::centered(None, size(px(1180.0), px(760.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Scarpa — gpui spike".into()),
                ..Default::default()
            }),
            focus: true,
            app_id: Some("scarpa-gpui-spike".into()),
            window_min_size: Some(size(px(760.0), px(480.0))),
            ..Default::default()
        };
        let opening = cx.open_window(options, move |window, cx| {
            let shell = cx.new(|cx| Shell::new(window, cx, ShellOptions { theme, bench_frames, demo }));
            let focus = shell.read(cx).command.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            shell
        });
        cx.activate(true);

        if let Some(ms) = smoke_ms {
            cx.spawn(async move |cx| {
                match opening.await {
                    Ok(_handle) => {
                        println!(
                            "scarpa-gpui-spike: window opened after {:.0} ms; smoke timer {ms} ms",
                            startup.elapsed().as_secs_f64() * 1000.0
                        );
                        cx.background_executor().timer(Duration::from_millis(ms)).await;
                        println!("scarpa-gpui-spike: smoke closing");
                    }
                    Err(e) => eprintln!("scarpa-gpui-spike: open_window failed: {e:#}"),
                }
                let _ = cx.update(|cx| cx.quit());
            })
            .detach();
        } else {
            opening.detach_and_log_err(cx);
        }
    });
}
