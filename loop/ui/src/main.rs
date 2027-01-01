//! Scarpa UI-0 — native gpui drafting shell (Windows first) for the paper loop.
//!
//! Flags:
//!   [path.scarpa]        open a plan at startup (with no path, opens the Start/Home state)
//!   --home               force the Start/Home state even if a path is given (capture/smoke)
//!   --theme dark|light   Tokyonight dark (default) or Catppuccin light
//!   --demo               park selection + pointer for a screenshot
//!   --demo-tool <TOOL>   start a draw tool with a first point (ghost + dynamic input + snaps)
//!   --sheet <id|name>    open on a sheet/layout tab instead of the Model tab
//!   --preferences        open the Preferences panel at startup
//!   --smoke <ms>         open, wait <ms>, close and exit 0 (no window left behind)
//!   --version            print `scarpa-ui <version> (<target-triple>)`
//!   --help

mod camera;
mod command_line;
mod commands;
mod core_link;
mod drafting;
mod gallery;
mod model;
mod path_input;
mod platform;
mod prefs;
mod shell;
mod theme;
mod viewport;
mod window_chrome;

use std::borrow::Cow;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Bounds, QuitMode, TaskExt as _, TitlebarOptions, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};
use gpui_platform::application;

use crate::shell::{Shell, ShellOptions};
use crate::theme::ThemeMode;

#[derive(Debug, Default)]
struct Args {
    smoke_ms: Option<u64>,
    theme_mode: Option<ThemeMode>,
    demo: bool,
    demo_tool: Option<String>,
    tab: Option<String>,
    open_sheet: Option<String>,
    open_preferences: bool,
    home: bool,
    open_path: Option<PathBuf>,
}

pub(crate) fn version_line() -> String {
    format!(
        "scarpa-ui {} ({})",
        env!("SCARPA_VERSION"),
        env!("SCARPA_TARGET")
    )
}

fn parse_args_from<I: IntoIterator<Item = String>>(iter: I) -> Result<Args, String> {
    let mut args = Args::default();
    let mut it = iter.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--smoke" => {
                let v = it.next().ok_or("--smoke needs a millisecond value")?;
                let ms: u64 = v.parse().map_err(|_| format!("--smoke: '{v}' is not a number"))?;
                args.smoke_ms = Some(ms);
            }
            "--theme" => {
                let v = it.next().ok_or("--theme needs dark or light")?;
                args.theme_mode = Some(ThemeMode::parse(&v).ok_or_else(|| format!("--theme: expected dark or light, got '{v}'"))?);
            }
            "--tab" => {
                let v = it.next().ok_or("--tab needs home|insert|annotate|view|output")?;
                args.tab = Some(v);
            }
            "--sheet" => {
                let v = it.next().ok_or("--sheet needs a sheet id or name")?;
                args.open_sheet = Some(v);
            }
            "--preferences" | "--prefs" => args.open_preferences = true,
            "--home" => args.home = true,
            "--demo" => args.demo = true,
            "--demo-tool" => {
                let v = it.next().ok_or("--demo-tool needs a tool name")?;
                args.demo = true;
                args.demo_tool = Some(v);
            }
            "-V" | "--version" => {
                println!("{}", version_line());
                std::process::exit(0);
            }
            "-h" | "--help" => {
                println!("usage: scarpa-ui [path.scarpa] [--home] [--theme dark|light] [--tab home|insert|annotate|view|output] [--sheet <id|name>] [--preferences] [--demo] [--demo-tool <LINE|PLINE|ARC|CIRCLE|ELLIPSE|SPLINE|RECTANG>] [--smoke <ms>] [--version]");
                std::process::exit(0);
            }
            other if other.starts_with("--") => return Err(format!("unknown argument '{other}'")),
            other => {
                if args.open_path.is_some() {
                    return Err(format!("unexpected extra path '{other}'"));
                }
                args.open_path = Some(PathBuf::from(other));
            }
        }
    }
    Ok(args)
}

fn parse_args() -> Result<Args, String> {
    parse_args_from(std::env::args().skip(1))
}

/// Register the bundled IBM Plex TTFs (OFL 1.1, unmodified upstream files; licence beside
/// them) with GPUI's DirectWrite text system and return the families it reports.
pub(crate) fn load_fonts(cx: &App) -> Result<Vec<String>, String> {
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

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("scarpa-ui: {e}");
            std::process::exit(2);
        }
    };
    let startup = Instant::now();
    let smoke_ms = args.smoke_ms;
    // None lets saved settings choose the theme; an explicit --theme overrides it.
    let theme_mode = args.theme_mode;
    let open_path = args.open_path.clone();
    let demo = args.demo;
    let demo_tool = args.demo_tool.clone();
    let tab = args.tab.clone();
    let open_sheet = args.open_sheet.clone();
    let open_preferences = args.open_preferences;
    let home = args.home;
    // Snapshot the updater data dir once at startup (`SCARPA_UPDATE_DATA_DIR` > platform
    // default; None skips the boot-ok marker silently). Passed explicitly so the shell's
    // unit tests never touch the real user directory or mutate global env.
    let update_data_dir = crate::platform::resolve_update_data_dir(crate::platform::CURRENT, |k| std::env::var(k).ok());

    application().with_quit_mode(QuitMode::LastWindowClosed).run(move |cx: &mut App| {
        match load_fonts(cx) {
            Ok(names) => println!("scarpa-ui: IBM Plex families registered: [{}]", names.join(", ")),
            Err(e) => eprintln!("scarpa-ui: font registration failed: {e}"),
        }
        command_line::bind_keys(cx);
        shell::bind_shortcuts(cx);

        let bounds = Bounds::centered(None, size(px(1480.0), px(800.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // Native OS titlebar on every platform: opaque server-side decorations
            // (Windows WS_CAPTION, macOS Titled without FullSizeContentView) and an explicit
            // Server request on Linux (xdg-decoration / X11 _MOTIF_WM_HINTS). The Linux CSD
            // fallback bar is rendered by the shell only if the compositor forces Client.
            titlebar: Some(TitlebarOptions {
                title: Some("Scarpa".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_decorations: Some(WindowDecorations::Server),
            focus: true,
            app_id: Some("scarpa-ui".into()),
            window_min_size: Some(size(px(1080.0), px(620.0))),
            ..Default::default()
        };
        let shell_opts = ShellOptions {
            open_path,
            home,
            theme_mode,
            demo,
            demo_tool,
            app_start: Some(startup),
            tab,
            open_sheet,
            open_preferences,
            smoke: smoke_ms.is_some(),
            update_data_dir,
            ..Default::default()
        };
        let opening = cx.open_window(options, move |window, cx| {
            let shell = cx.new(|cx| Shell::new(cx, shell_opts));
            let focus = shell.read(cx).command.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            // Unsaved-changes guard: dirty plans show the inline confirm strip and keep the
            // window open until the user confirms QUIT (or cancels). Smoke mode bypasses it.
            let weak = shell.downgrade();
            window.on_window_should_close(cx, move |_window, cx| {
                weak.update(cx, |shell, cx| shell.allow_close(cx)).unwrap_or(true)
            });
            shell
        });
        cx.activate(true);

        if let Some(ms) = smoke_ms {
            cx.spawn(async move |cx| {
                match opening.await {
                    Ok(_handle) => {
                        println!(
                            "scarpa-ui: window opened after {} ms; smoke timer {ms} ms",
                            startup.elapsed().as_millis()
                        );
                        cx.background_executor().timer(Duration::from_millis(ms)).await;
                        println!("scarpa-ui: smoke closing");
                    }
                    Err(e) => eprintln!("scarpa-ui: open_window failed: {e:#}"),
                }
                let _ = cx.update(|cx| cx.quit());
            })
            .detach();
        } else {
            opening.detach_and_log_err(cx);
        }
    });

    // Leave no working files behind (this process owns the `scarpa-ui-<pid>-*` temp folders).
    let prefix = format!("scarpa-ui-{}-", std::process::id());
    if let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) {
        for entry in rd.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_line_uses_build_version_and_target() {
        let line = version_line();
        assert!(line.starts_with("scarpa-ui "), "{line}");
        assert!(line.contains('(') && line.ends_with(')'), "{line}");
        assert!(!env!("SCARPA_VERSION").is_empty());
        assert!(!env!("SCARPA_TARGET").is_empty());
    }

    #[test]
    fn args_parse_home_path_and_portable_flags() {
        let a = parse_args_from(vec!["--home".into(), "plan.scarpa".into(), "--theme".into(), "light".into()]).unwrap();
        assert!(a.home);
        assert_eq!(a.open_path, Some(PathBuf::from("plan.scarpa")));
        assert_eq!(a.theme_mode, Some(ThemeMode::Light));
        let b = parse_args_from(Vec::<String>::new()).unwrap();
        assert!(!b.home && b.open_path.is_none());
        assert!(parse_args_from(vec!["--unknown".into()]).is_err());
    }
}
