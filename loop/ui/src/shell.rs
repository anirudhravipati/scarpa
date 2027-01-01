//! Root view of the Scarpa UI-0 drafting shell.
//!
//! Layout: QAT/document strip · ribbon tabs + panel · plan viewport with real
//! `[Model][Layout1]…[+]` space tabs · docked Properties/Layers/Proposals/Error Inbox palettes
//! · fixed bottom-left command line (echo + history + suggestions) · status bar in AutoCAD order.
//!
//! Blood owns the plan. This shell keeps only display state, drafts, selection, camera,
//! undo snapshots and the Error Inbox; every committed edit is a `scarpa.command/1`
//! envelope executed against the working copy by `CoreClient`.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, App, AsyncApp, BoxShadow, ClickEvent, ClipboardItem, Context, CursorStyle,
    Decorations, Entity, FontWeight, Hsla, KeyBinding, MouseButton, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, PathPromptOptions, Pixels, Point, Render, ScrollDelta,
    ScrollEvent, ScrollHandle, SharedString, Subscription, Window, WindowControlArea, actions,
    canvas, div, point, prelude::*, px, relative,
};
use serde_json::{Value, json};

use crate::camera::{Camera, ScreenRect};
use crate::command_line::{CommandEvent, CommandLine};
use crate::commands;
use crate::core_link::{
    CoreClient, Report, affected_ids_from_message, locate_core, status_word, strip_error_prefix,
};
use crate::drafting::{
    self, CursorOpts, CursorState, Guide, PolarGuide, SnapResult, parse_point_input,
};
use crate::gallery::GalleryDiscovery;
use crate::path_input::{PathInput, PathInputEvent};
use crate::model::{
    EntitySpace, Layer, PlanModel, Pt, Shape, Sheet, ViewMode, arc_from_three_points,
    flatten_ellipse_tol, flatten_entity, flatten_spline_tol, fmt_mm, mm_to_um, norm_deg, sample_arc,
    text_bbox,
};
use crate::prefs::{self, CleanupStyle, SpeechLanguage};
use crate::theme::{Theme, ThemeMode, hex, hex_a, hex_string, parse_hex};
use crate::viewport::{MarqueePaint, PaintInput, PreviewStroke, paint_plan};

pub const PICK_RADIUS_PX: f64 = 6.0;
pub const SNAP_RADIUS_PX: f64 = 10.0;
pub const ALIGN_RADIUS_PX: f64 = 8.0;
pub const FIT_MARGIN_PX: f32 = 40.0;
const DEFAULT_TEXT_HEIGHT_MM: f64 = 2.8;
const DEFAULT_OFFSET_MM: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonTab {
    Home,
    Insert,
    Annotate,
    View,
    Output,
}

impl RibbonTab {
    fn label(self) -> &'static str {
        match self {
            RibbonTab::Home => "Home",
            RibbonTab::Insert => "Insert",
            RibbonTab::Annotate => "Annotate",
            RibbonTab::View => "View",
            RibbonTab::Output => "Output",
        }
    }

    fn all() -> [RibbonTab; 5] {
        [RibbonTab::Home, RibbonTab::Insert, RibbonTab::Annotate, RibbonTab::View, RibbonTab::Output]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteKind {
    Properties,
    Layers,
    Proposals,
    Inbox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxFilter {
    All,
    Errors,
    Warnings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleKind {
    Grid,
    Snap,
    Ortho,
    Polar,
    Osnap,
    Otrack,
    Dyn,
    Lineweight,
    Cycle,
    Isolate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Command,
    Info,
    Normal,
    Error,
    Success,
}

#[derive(Clone, Debug)]
pub struct EchoLine {
    pub text: String,
    pub tone: Tone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    fn label(self) -> &'static str {
        match self {
            Severity::Error => "ERROR",
            Severity::Warning => "WARN",
            Severity::Info => "NOTE",
        }
    }

    fn tone(self) -> Tone {
        match self {
            Severity::Error => Tone::Error,
            Severity::Warning => Tone::Info,
            Severity::Info => Tone::Normal,
        }
    }
}

#[derive(Clone, Debug)]
pub struct InboxEntry {
    pub seq: u64,
    pub severity: Severity,
    pub source: String,
    pub message: String,
    pub status: String,
    pub affected: Vec<String>,
    pub time: String,
}

#[derive(Clone)]
struct Snapshot {
    name: String,
    bytes: Vec<u8>,
    plan: Arc<PlanModel>,
    report: Report,
    selection: Vec<String>,
    current_layer: String,
}

/// Action waiting on the unsaved-changes confirmation strip.
#[derive(Clone, Debug, PartialEq)]
pub enum PendingAction {
    New,
    Open(PathBuf),
    Home,
    Quit,
}

impl PendingAction {
    fn verb(&self) -> &'static str {
        match self {
            PendingAction::New => "NEW",
            PendingAction::Open(_) => "OPEN",
            PendingAction::Home => "HOME",
            PendingAction::Quit => "QUIT",
        }
    }

    fn detail(&self) -> String {
        match self {
            PendingAction::New => "create a new blank plan".into(),
            PendingAction::Open(p) => format!("open {}", p.display()),
            PendingAction::Home => "return to the Start state".into(),
            PendingAction::Quit => "close Scarpa".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PendingConfirm {
    pub action: PendingAction,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArcMode {
    ThreePoint,
    CenterStartEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModifyKind {
    Move,
    Copy,
    Rotate,
}

#[derive(Clone, Debug)]
enum ActiveTool {
    Line { base: Option<Pt> },
    Pline { pts: Vec<Pt> },
    Arc { mode: ArcMode, pts: Vec<Pt> },
    Circle { center: Option<Pt> },
    Ellipse { center: Option<Pt>, major: Option<Pt> },
    Spline { pts: Vec<Pt> },
    Rect { first: Option<Pt> },
    Text { pos: Option<Pt>, height: Option<f64> },
    Move { base: Option<Pt> },
    Copy { base: Option<Pt> },
    Rotate { base: Option<Pt> },
    ErasePick,
    Trim { cutter: Option<String> },
    Extend { boundary: Option<String> },
    Offset { distance: Option<f64>, target: Option<String> },
    Pan,
    SelectForModify { kind: ModifyKind },
}

#[derive(Clone, Debug)]
struct CyclePicker {
    /// Window-space click position (converted to viewport-local at render).
    x: f32,
    y: f32,
    ids: Vec<String>,
}

#[derive(Clone, Debug)]
struct MarqueeState {
    start: Point<Pixels>,
    current: Point<Pixels>,
    active: bool,
    additive: bool,
}

#[derive(Clone, Debug)]
pub enum UiAction {
    New,
    OpenDialog,
    Save,
    SaveAs,
    Plot,
    Undo,
    Redo,
    ThemeToggle,
    SetTab(RibbonTab),
    RunCmd(&'static str),
    ZoomExtents,
    ZoomIn,
    ZoomOut,
    Toggle(ToggleKind),
    PolarStep(f64),
    SetViewMode(ViewMode),
    /// Switch to a concrete space tab (Model or a sheet index).
    SetSpace(EntitySpace),
    /// Create a new default sheet layout through `sheet.create`.
    NewSheet,
    /// Scroll the view tab strip horizontally by `dx` pixels (negative = right).
    ScrollTabs(f32),
    Palette(PaletteKind),
    HistoryToggle,
    RegisterToggle,
    InboxAck(u64),
    InboxClear,
    InboxFilter(InboxFilter),
    InboxRow(u64),
    LayerCurrent(String),
    LayerToggleVisible(String),
    LayerToggleLocked(String),
    SelectEntity(String),
    ZoomEntity(String),
    AcceptOne(String),
    AcceptAll,
    CyclePick(String),
    CopyRegister,
    CleanToggle,
    ConfirmDiscard,
    CancelPending,
    SaveThenPending,
    // Start/Home state actions.
    HomeOpenSubmit,
    HomeOpenExample(usize),
    HomeOpenRecent(String),
    HomeClearRecent,
    // Preferences surface (non-modal overlay).
    TogglePreferences,
    ClosePreferences,
    PrefRefreshSpeech,
    PrefSetTheme(ThemeMode),
    PrefSetLanguage(SpeechLanguage),
    PrefSetCleanup(CleanupStyle),
    PrefEditVocabulary,
    PrefClearVocabulary,
    PrefToggleSpeaking,
    PrefDownload(String),
    PrefCancel(String),
    PrefRemove(String),
    PrefSetActive(String),
    PrefOpenFolder,
    PrefCopyPath,
}

#[derive(Default)]
pub struct ShellOptions {
    pub open_path: Option<PathBuf>,
    /// Force the Start/Home state even when `open_path` is given (`--home`).
    pub home: bool,
    /// Test/capture override: explicit installed examples directory.
    pub examples_dir: Option<PathBuf>,
    pub theme_mode: Option<ThemeMode>,
    pub demo: bool,
    pub demo_tool: Option<String>,
    pub app_start: Option<Instant>,
    /// Initial ribbon tab (screenshot/demo helper; defaults to Home).
    pub tab: Option<String>,
    /// Open on this sheet tab (sheet id or name) instead of the Model tab (capture helper).
    pub open_sheet: Option<String>,
    /// Test/capture override for the settings file path (defaults to `%APPDATA%\Scarpa\settings.json`
    /// or `SCARPA_SETTINGS_PATH`).
    pub settings_path: Option<PathBuf>,
    /// Open the Preferences panel at startup (capture helper / `--preferences`).
    pub open_preferences: bool,
    /// Non-interactive smoke/capture mode: the timed auto-close skips the unsaved-changes guard.
    pub smoke: bool,
    /// Updater data dir for the first-frame `boot-ok.json` marker. The real app resolves
    /// `SCARPA_UPDATE_DATA_DIR` / platform default once at startup and passes it here; `None`
    /// (the test default) skips the marker silently and never touches the user's directory.
    pub update_data_dir: Option<PathBuf>,
}

#[derive(Clone, Debug)]
enum SpeechState {
    Unloaded,
    Missing { message: String },
    Error { message: String },
    Ready {
        exe: PathBuf,
        models: Vec<prefs::SpeechModel>,
        status: prefs::SpeechStatusInfo,
        /// `models status --json` failure surfaced honestly; catalogue rows come from `models list`.
        status_error: Option<String>,
    },
}

#[derive(Clone, Debug)]
enum VoiceState {
    Unloaded,
    Unavailable { message: String },
    Ready(prefs::VoiceInfo),
}

struct DownloadJob {
    token: u64,
    model_name: String,
    /// Resolved CLI/models folder at spawn time, so cancel still works if a catalog refresh
    /// later fails and `SpeechState` becomes `Error`/`Missing`.
    exe: PathBuf,
    models_dir: PathBuf,
    child: Arc<Mutex<Option<std::process::Child>>>,
    cancel: Arc<AtomicBool>,
    downloaded: u64,
    total: u64,
    status: String,
    error: Option<String>,
    /// Cancel was requested; the job stays visible (controls disabled, one-at-a-time guard
    /// active) until the background cancel worker reports cleanup/kill outcome.
    cancelling: bool,
}

/// Fallback plan if the core cannot be reached at startup; replaced immediately on boot.
fn fallback_plan() -> PlanModel {
    PlanModel {
        name: "untitled".into(),
        paper_w_mm: 420.0,
        paper_h_mm: 297.0,
        layers: vec![Layer {
            name: "0".into(),
            color: 0x1b222a,
            lineweight_mm: 0.25,
            linetype: "continuous".into(),
            visible: true,
            locked: false,
        }],
        entities: Vec::new(),
        sheets: vec![Sheet::default_page(420.0, 297.0, "layout1", "Layout1")],
        next_id: 1,
    }
}

/// Child index of a space tab in the view-tab scroll strip: Model is 0, sheet `i` is `i + 1`
/// (the trailing `+` button is at `plan.sheets.len() + 1`).
fn tab_item_index(space: EntitySpace) -> usize {
    match space {
        EntitySpace::Model => 0,
        EntitySpace::Sheet(i) => i + 1,
    }
}

/// Clamp a requested horizontal tab-strip scroll offset. Offsets are ≤ 0 (negative = scrolled
/// right); `max_x` is the positive maximum scroll distance reported by GPUI.
fn tab_scroll_target(current_x: f32, max_x: f32, delta: f32) -> f32 {
    (current_x + delta).clamp(-max_x.max(0.0), 0.0)
}

/// Stable accessible names for the status Model/Paper toggle buttons: they describe the toggle
/// itself and must not embed the active sheet's name/size/scale (which changes per tab).
fn space_toggle_aria(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::Model => "Model tab toggle — true-size model space (View 1:1). Switch to the Model tab.",
        ViewMode::Paper => "Paper tab toggle — composed sheet page (white paper, viewports at the sheet View scale). Switch to a sheet tab.",
    }
}

/// View scale label for a sheet page: `1:1` when it has no viewports or one 1:1 viewport,
/// `1:N` when all its viewports share a scale, else `1:<first> (+<other scales>)`.
fn sheet_scale_label(sheet: &Sheet) -> String {
    let mut ds: Vec<i64> = sheet.viewports.iter().map(|v| v.scale_denominator).collect();
    ds.sort_unstable();
    ds.dedup();
    match ds.as_slice() {
        [] => "1:1".into(),
        [n] => format!("1:{n}"),
        [a, ..] => format!("1:{a} (+{})", ds.len() - 1),
    }
}

fn utc_clock() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    format!("{:02}:{:02}:{:02}Z", (secs / 3600) % 24, (secs / 60) % 60, secs % 60)
}

/// Native OS window title: `Scarpa` in Start/Home, `Scarpa — <plan name>` with a plan open,
/// plus a ` *` dirty marker while the working copy differs from the saved baseline.
pub(crate) fn native_window_title(home: bool, doc_name: Option<&str>, plan_name: &str, dirty: bool) -> String {
    if home {
        return "Scarpa".to_string();
    }
    let name = doc_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let p = plan_name.trim();
            (!p.is_empty()).then_some(p)
        })
        .unwrap_or("untitled");
    if dirty {
        format!("Scarpa — {name} *")
    } else {
        format!("Scarpa — {name}")
    }
}

fn parse_bool_arg(rest: &str, current: bool) -> Result<bool, String> {
    match rest.trim().to_ascii_lowercase().as_str() {
        "" | "toggle" => Ok(!current),
        "on" | "1" | "true" | "yes" | "show" => Ok(true),
        "off" | "0" | "false" | "no" | "hide" => Ok(false),
        other => Err(format!("expected on, off or toggle — got '{other}'")),
    }
}

fn mdeg_norm(deg: f64) -> i64 {
    (norm_deg(deg) * 1000.0).round() as i64 % 360_000
}

fn mdeg_signed(deg: f64) -> i64 {
    (deg * 1000.0).round() as i64
}

fn fmt_pt(p: Pt) -> String {
    format!("{},{}", fmt_mm(p.x), fmt_mm(p.y))
}

fn sanitize_stem(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    if s.is_empty() { "plan".into() } else { s }
}

fn split_tokens(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

/// Smoothly centre a world box without changing zoom.
fn center_on_bounds(camera: &mut Camera, min: Pt, max: Pt) {
    camera.center = Pt::new((min.x + max.x) * 0.5, (min.y + max.y) * 0.5);
}

// ---------------------------------------------------------- atomic file I/O ----

static TEMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn temp_counter() -> u64 {
    TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A unique temporary sibling in the same directory as `dest` (same volume, so replace is atomic).
fn sibling_temp_path(dest: &Path, tag: &str) -> Result<PathBuf, String> {
    let parent = dest.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("destination '{}' has no file name", dest.display()))?;
    if name.is_empty() {
        return Err(format!("destination '{}' has no file name", dest.display()));
    }
    Ok(parent.join(format!(".{name}.{tag}-{}-{}", std::process::id(), temp_counter())))
}

#[cfg(windows)]
fn replace_path(tmp: &Path, dest: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new_name: *const u16, flags: u32) -> i32;
    }
    let src: Vec<u16> = tmp.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let dst: Vec<u16> = dest.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // MoveFileExW with REPLACE_EXISTING atomically swaps the directory entry; the old
    // destination is never deleted before the replacement is in place, and a failure
    // (read-only target, directory target, sharing violation) leaves it untouched.
    let ok = unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn replace_path(tmp: &Path, dest: &Path) -> std::io::Result<()> {
    fs::rename(tmp, dest)
}

/// Write `bytes` to a temp sibling, fsync it, then atomically replace `dest`.
/// On any failure the old `dest` is left intact and the temp sibling is removed.
pub fn atomic_write_bytes(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    if dest.as_os_str().is_empty() {
        return Err("destination path is empty".into());
    }
    if dest.is_dir() {
        return Err(format!("cannot write {}: destination is a directory", dest.display()));
    }
    let tmp = sibling_temp_path(dest, "tmp")?;
    let write_result = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot write temporary file beside {}: {e}", dest.display()));
    }
    if let Err(e) = replace_path(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot atomically replace {}: {e}", dest.display()));
    }
    Ok(())
}

/// Write `<dir>/boot-ok.json` after the app's first frame is up. Creates the data directory
/// and atomically replaces the marker (temp sibling + replace). Callers treat errors as
/// non-fatal best-effort; the marker format matches the updater's `BootOk` struct.
pub fn write_boot_ok_marker(dir: &Path, version: &str, at: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create updates data dir {}: {e}", dir.display()))?;
    let path = dir.join("boot-ok.json");
    let json = crate::platform::boot_ok_json(version, at);
    atomic_write_bytes(&path, json.as_bytes())?;
    Ok(path)
}

pub struct Shell {
    theme: Theme,
    core: CoreClient,
    work_plan: PathBuf,
    /// Start/Home state: no plan buffer, no working-copy file; plan controls are disabled.
    home: bool,
    /// Display name held for an opened example working copy (no doc_path; SAVE asks for a path).
    doc_title: Option<String>,
    /// Source path of a held example, guarded against accidental overwrite by SAVE.
    example_source: Option<PathBuf>,
    /// Discovered built-in example gallery (installed bundle, repo fallback or honest empty).
    gallery: GalleryDiscovery,
    examples_dir_override: Option<PathBuf>,
    pub path_input: Entity<PathInput>,
    /// Exact bytes of the working `.scarpa` copy; never re-read with a lossy fallback.
    working_bytes: Vec<u8>,
    /// Bytes of the last opened/new/saved state; `dirty = working_bytes != clean_bytes`.
    clean_bytes: Vec<u8>,
    doc_path: Option<PathBuf>,
    plan: Arc<PlanModel>,
    report: Report,
    dirty: bool,
    /// Inline unsaved-changes confirmation awaiting an explicit discard/cancel.
    pending_confirm: Option<PendingConfirm>,
    /// Set only after the user confirms QUIT (or in non-interactive smoke mode).
    force_close: bool,
    smoke_mode: bool,
    selection: Vec<String>,
    hover: Option<String>,
    inbox: Vec<InboxEntry>,
    next_inbox_seq: u64,
    inbox_filter: InboxFilter,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    camera: Camera,
    camera_fitted: bool,
    viewport: Option<ScreenRect>,
    pointer: Option<Point<Pixels>>,
    /// Cursor point after running snaps / ortho / polar / tracking / grid snap.
    pointer_world: Option<Pt>,
    snapped: Option<SnapResult>,
    tracking_points: Vec<Pt>,
    tracking_guides: Vec<Guide>,
    polar_guide: Option<PolarGuide>,
    active_tool: Option<ActiveTool>,
    last_command: Option<String>,
    history: VecDeque<EchoLine>,
    show_grid: bool,
    snap: bool,
    ortho: bool,
    polar: bool,
    polar_step: f64,
    osnap: bool,
    otrack: bool,
    dyn_input: bool,
    lineweights: bool,
    sel_cycle: bool,
    isolate_proposed: bool,
    clean_screen: bool,
    /// Active space tab: Model (true-size model space) or Sheet(i) (composed sheet page).
    active_space: EntitySpace,
    /// Last sheet tab shown; the Paper status/ribbon toggle returns to it.
    last_sheet: usize,
    /// Horizontal scroll state for the `[Model][sheets…][+]` view tab strip.
    tab_scroll: ScrollHandle,
    /// Persisted `scarpa.settings/1` preferences and their path (atomic saves on change).
    settings: prefs::Settings,
    settings_path: PathBuf,
    settings_error: Option<String>,
    preferences_open: bool,
    prefs_vocab_edit: bool,
    speech: SpeechState,
    voice_state: VoiceState,
    downloads: HashMap<String, DownloadJob>,
    next_download_seq: u64,
    last_download_error: Option<(String, String)>,
    ribbon_tab: RibbonTab,
    open_properties: bool,
    open_layers: bool,
    open_proposals: bool,
    open_inbox: bool,
    current_layer: String,
    history_open: bool,
    register_popup: bool,
    cycle_picker: Option<CyclePicker>,
    marquee: Option<MarqueeState>,
    pan_drag: Option<Point<Pixels>>,
    shift_held: bool,
    frames: u64,
    /// Last title pushed to the OS window (`Window::set_window_title`) so we only update on change.
    last_window_title: Option<String>,
    /// Last native titlebar chrome applied (Windows DWM); applied on first render and theme change.
    last_native_chrome: Option<crate::window_chrome::NativeChrome>,
    /// `<data-dir>` for the first-frame `boot-ok.json` marker (`None` = skip silently).
    update_data_dir: Option<PathBuf>,
    app_start: Instant,
    boot_open_ms: u64,
    first_frame_ms: Option<u64>,
    demo: bool,
    demo_tool: Option<String>,
    demo_applied: bool,
    catalog_entries: usize,
    /// Custom keyboard focus ring index over chrome controls (Tab / Shift+Tab from the
    /// empty command line). `None` = the command line owns the focus (primary top rule).
    kb_focus: Option<usize>,
    pub command: Entity<CommandLine>,
    _sub: Subscription,
    _path_sub: Subscription,
}

thread_local! {
    /// The button id currently wearing the keyboard focus ring during render.
    static KB_FOCUS_ID: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Test-only probe for the CSD fallback titlebar child bounds. GPUI's
/// `debug_selector`/`debug_bounds` are compiled out when `debug_assertions` is
/// off (release-profile tests), so the layout assertions use the ordinary
/// `on_children_prepainted` hook instead.
#[cfg(test)]
thread_local! {
    static CSD_BOUNDS_PROBE: std::cell::RefCell<
        std::collections::HashMap<&'static str, gpui::Bounds<gpui::Pixels>>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
}

#[cfg(test)]
fn clear_csd_bounds_probe() {
    CSD_BOUNDS_PROBE.with(|cell| cell.borrow_mut().clear());
}

#[cfg(test)]
fn csd_bounds_probe(name: &'static str) -> Option<gpui::Bounds<gpui::Pixels>> {
    CSD_BOUNDS_PROBE.with(|cell| cell.borrow().get(name).copied())
}

#[derive(Clone, Debug)]
struct FocusItem {
    id: String,
    label: String,
    key: FocusKey,
}

#[derive(Clone, Debug)]
enum FocusKey {
    New,
    Open,
    Save,
    Plot,
    Undo,
    Redo,
    Theme,
    Register,
    Tab(RibbonTab),
    Toggle(ToggleKind),
    Clean,
    Palette(PaletteKind),
    InboxFilter(InboxFilter),
    InboxClear,
    InboxRow(u64),
    InboxAck(u64),
    CyclePick(String),
    ConfirmDiscard,
    CancelPending,
    SaveThenPending,
    HomeNew,
    HomeOpenSubmit,
    HomeExample(usize),
    HomeRecent(String),
    HomeClearRecent,
    PrefsToggle,
    PrefsClose,
    PrefsTheme(ThemeMode),
    PrefsRefresh,
    PrefsDownload(String),
    PrefsCancel(String),
    PrefsRemove(String),
    PrefsSetActive(String),
    PrefsLanguage(SpeechLanguage),
    PrefsCleanup(CleanupStyle),
    PrefsEditVocab,
    PrefsClearVocab,
    PrefsSpeaking,
    PrefsOpenFolder,
    PrefsCopyPath,
    CommandLine,
}

fn fitem(id: impl Into<String>, label: impl Into<String>, key: FocusKey) -> FocusItem {
    FocusItem { id: id.into(), label: label.into(), key }
}

/// Keyboard focus order. Tab / Shift+Tab on an empty command line steps through:
/// confirm-strip buttons (when asking), selection-cycling rows (when open), QAT/theme/
/// register, ribbon tabs, status toggles, palette headers, Error Inbox filters/rows/Ack
/// (when expanded), and finally the command line itself (Enter returns focus to typing).
/// Drawing/modify tools stay keyboard-reachable through the command line and F-keys.
fn focus_items(shell: &Shell) -> Vec<FocusItem> {
    let mut v: Vec<FocusItem> = Vec::new();
    if let Some(p) = &shell.pending_confirm {
        v.push(fitem("confirm-discard", format!("Discard edits and {}", p.action.verb()), FocusKey::ConfirmDiscard));
        let save_label = if shell.doc_path.is_some() { "Save, then continue" } else { "Save As, then continue" };
        v.push(fitem("confirm-save", save_label, FocusKey::SaveThenPending));
        v.push(fitem("confirm-cancel", "Cancel unsaved-changes prompt", FocusKey::CancelPending));
        v.push(fitem("command-line", "Command line", FocusKey::CommandLine));
        return v;
    }
    if shell.preferences_open {
        let mut pv = prefs_focus_items(shell);
        pv.push(fitem("command-line", "Command line", FocusKey::CommandLine));
        return pv;
    }
    if shell.home {
        return home_focus_items(shell);
    }
    if let Some(p) = &shell.cycle_picker {
        for (i, id) in p.ids.iter().take(10).enumerate() {
            let label = shell
                .plan
                .entity(id)
                .map(|e| format!("Pick {} ({}, layer {})", e.id, e.kind(), e.layer))
                .unwrap_or_else(|| format!("Pick {id}"));
            v.push(fitem(format!("cycle-row-{i}"), label, FocusKey::CyclePick(id.clone())));
        }
    }
    v.extend([
        fitem("qat-new", "New", FocusKey::New),
        fitem("qat-open", "Open", FocusKey::Open),
        fitem("qat-save", "Save", FocusKey::Save),
        fitem("qat-plot", "Plot", FocusKey::Plot),
    ]);
    // Disabled Undo/Redo are not focusable (ui_btn draws no ring when disabled).
    if !shell.undo_stack.is_empty() {
        v.push(fitem("qat-undo", "Undo", FocusKey::Undo));
    }
    if !shell.redo_stack.is_empty() {
        v.push(fitem("qat-redo", "Redo", FocusKey::Redo));
    }
    v.extend([
        fitem("title-theme", "Theme switch", FocusKey::Theme),
        fitem("title-register", "Register chip", FocusKey::Register),
    ]);
    if !shell.clean_screen {
        for tab in [RibbonTab::Home, RibbonTab::View, RibbonTab::Output, RibbonTab::Insert, RibbonTab::Annotate] {
            v.push(fitem(format!("ribbon-tab-{}", tab.label()), format!("{} ribbon tab", tab.label()), FocusKey::Tab(tab)));
        }
    }
    v.extend([
        fitem("st-grid", "Grid toggle", FocusKey::Toggle(ToggleKind::Grid)),
        fitem("st-snap", "Snap toggle", FocusKey::Toggle(ToggleKind::Snap)),
        fitem("st-ortho", "Ortho toggle", FocusKey::Toggle(ToggleKind::Ortho)),
        fitem("st-polar", "Polar tracking toggle", FocusKey::Toggle(ToggleKind::Polar)),
        fitem("st-osnap", "OSNAP toggle", FocusKey::Toggle(ToggleKind::Osnap)),
        fitem("st-otrack", "OTracking toggle", FocusKey::Toggle(ToggleKind::Otrack)),
        fitem("st-dyn", "Dynamic Input toggle", FocusKey::Toggle(ToggleKind::Dyn)),
        fitem("st-lwt", "Lineweight toggle", FocusKey::Toggle(ToggleKind::Lineweight)),
        fitem("st-cycle", "Selection Cycling toggle", FocusKey::Toggle(ToggleKind::Cycle)),
        fitem("st-isolate", "Isolate Proposed toggle", FocusKey::Toggle(ToggleKind::Isolate)),
        fitem("st-clean", "Clean Screen toggle", FocusKey::Clean),
        fitem("st-prefs", "Preferences panel", FocusKey::PrefsToggle),
    ]);
    if !shell.clean_screen {
        v.push(fitem("palette-header-PROPERTIES", "Properties palette", FocusKey::Palette(PaletteKind::Properties)));
        v.push(fitem("palette-header-LAYERS", "Layers palette", FocusKey::Palette(PaletteKind::Layers)));
        v.push(fitem("palette-header-PROPOSALS", "Proposals palette", FocusKey::Palette(PaletteKind::Proposals)));
        v.push(fitem("palette-header-ERROR INBOX", "Error Inbox palette", FocusKey::Palette(PaletteKind::Inbox)));
        if shell.open_inbox {
            v.push(fitem("inbox-f-all", "Error Inbox filter: All", FocusKey::InboxFilter(InboxFilter::All)));
            v.push(fitem("inbox-f-err", "Error Inbox filter: Errors", FocusKey::InboxFilter(InboxFilter::Errors)));
            v.push(fitem("inbox-f-warn", "Error Inbox filter: Warnings", FocusKey::InboxFilter(InboxFilter::Warnings)));
            v.push(fitem("inbox-clear", "Error Inbox: Clear all", FocusKey::InboxClear));
            for e in &shell.inbox {
                // Only rows whose affected ids exist in the plan are actionable/focusable.
                if e.affected.iter().any(|id| shell.plan.entity(id).is_some()) {
                    v.push(fitem(format!("inbox-row-{}", e.seq), format!("Error Inbox item #{}: {}", e.seq, e.message), FocusKey::InboxRow(e.seq)));
                }
                v.push(fitem(format!("inbox-ack-{}", e.seq), format!("Acknowledge Error Inbox item #{}", e.seq), FocusKey::InboxAck(e.seq)));
            }
        }
    }
    v.push(fitem("command-line", "Command line", FocusKey::CommandLine));
    v
}

/// Keyboard focus ring for the Start/Home state: only Start actions plus app-level chrome.
fn home_focus_items(shell: &Shell) -> Vec<FocusItem> {
    let mut v = vec![
        fitem("home-new", "New plan", FocusKey::HomeNew),
        fitem("home-open-submit", "Open path", FocusKey::HomeOpenSubmit),
    ];
    for (i, e) in shell.gallery.entries.iter().enumerate() {
        let missing = if shell.gallery.resolved_path(e).is_file() { "" } else { " (unavailable)" };
        v.push(fitem(format!("home-example-{i}"), format!("Open example {}{missing}", e.title), FocusKey::HomeExample(i)));
    }
    for (i, p) in shell.settings.recent_plans.iter().take(5).enumerate() {
        v.push(fitem(format!("home-recent-{i}"), format!("Open recent plan {p}"), FocusKey::HomeRecent(p.clone())));
    }
    if !shell.settings.recent_plans.is_empty() {
        v.push(fitem("home-clear-recent", "Clear recent plans", FocusKey::HomeClearRecent));
    }
    v.push(fitem("title-theme", "Theme switch", FocusKey::Theme));
    v.push(fitem("st-prefs", "Preferences panel", FocusKey::PrefsToggle));
    v.push(fitem("st-clean", "Clean Screen toggle", FocusKey::Clean));
    if !shell.clean_screen {
        for e in &shell.inbox {
            v.push(fitem(format!("inbox-ack-{}", e.seq), format!("Acknowledge Error Inbox item #{}", e.seq), FocusKey::InboxAck(e.seq)));
        }
    }
    v.push(fitem("command-line", "Command line", FocusKey::CommandLine));
    v
}

/// UI actions that remain valid in the Start/Home state (app chrome + Start card actions).
fn home_action_allowed(action: &UiAction) -> bool {
    matches!(
        action,
        UiAction::New
            | UiAction::HomeOpenSubmit
            | UiAction::HomeOpenExample(_)
            | UiAction::HomeOpenRecent(_)
            | UiAction::HomeClearRecent
            | UiAction::ThemeToggle
            | UiAction::SetTab(_)
            | UiAction::CleanToggle
            | UiAction::HistoryToggle
            | UiAction::Palette(_)
            | UiAction::InboxFilter(_)
            | UiAction::InboxAck(_)
            | UiAction::InboxClear
            | UiAction::InboxRow(_)
            | UiAction::TogglePreferences
            | UiAction::ClosePreferences
            | UiAction::PrefRefreshSpeech
            | UiAction::PrefSetTheme(_)
            | UiAction::PrefSetLanguage(_)
            | UiAction::PrefSetCleanup(_)
            | UiAction::PrefEditVocabulary
            | UiAction::PrefClearVocabulary
            | UiAction::PrefToggleSpeaking
            | UiAction::PrefDownload(_)
            | UiAction::PrefCancel(_)
            | UiAction::PrefRemove(_)
            | UiAction::PrefSetActive(_)
            | UiAction::PrefOpenFolder
            | UiAction::PrefCopyPath
    )
}

fn focus_action(key: &FocusKey) -> UiAction {
    match key {
        FocusKey::New => UiAction::New,
        FocusKey::Open => UiAction::OpenDialog,
        FocusKey::Save => UiAction::Save,
        FocusKey::Plot => UiAction::Plot,
        FocusKey::Undo => UiAction::Undo,
        FocusKey::Redo => UiAction::Redo,
        FocusKey::Theme => UiAction::ThemeToggle,
        FocusKey::Register => UiAction::RegisterToggle,
        FocusKey::Tab(tab) => UiAction::SetTab(*tab),
        FocusKey::Toggle(kind) => UiAction::Toggle(*kind),
        FocusKey::Clean => UiAction::CleanToggle,
        FocusKey::Palette(kind) => UiAction::Palette(*kind),
        FocusKey::InboxFilter(f) => UiAction::InboxFilter(*f),
        FocusKey::InboxClear => UiAction::InboxClear,
        FocusKey::InboxRow(seq) => UiAction::InboxRow(*seq),
        FocusKey::InboxAck(seq) => UiAction::InboxAck(*seq),
        FocusKey::CyclePick(id) => UiAction::CyclePick(id.clone()),
        FocusKey::ConfirmDiscard => UiAction::ConfirmDiscard,
        FocusKey::CancelPending => UiAction::CancelPending,
        FocusKey::SaveThenPending => UiAction::SaveThenPending,
        FocusKey::PrefsToggle => UiAction::TogglePreferences,
        FocusKey::PrefsClose => UiAction::ClosePreferences,
        FocusKey::PrefsTheme(mode) => UiAction::PrefSetTheme(*mode),
        FocusKey::PrefsRefresh => UiAction::PrefRefreshSpeech,
        FocusKey::PrefsDownload(id) => UiAction::PrefDownload(id.clone()),
        FocusKey::PrefsCancel(id) => UiAction::PrefCancel(id.clone()),
        FocusKey::PrefsRemove(id) => UiAction::PrefRemove(id.clone()),
        FocusKey::PrefsSetActive(id) => UiAction::PrefSetActive(id.clone()),
        FocusKey::PrefsLanguage(lang) => UiAction::PrefSetLanguage(*lang),
        FocusKey::PrefsCleanup(style) => UiAction::PrefSetCleanup(*style),
        FocusKey::PrefsEditVocab => UiAction::PrefEditVocabulary,
        FocusKey::PrefsClearVocab => UiAction::PrefClearVocabulary,
        FocusKey::PrefsSpeaking => UiAction::PrefToggleSpeaking,
        FocusKey::PrefsOpenFolder => UiAction::PrefOpenFolder,
        FocusKey::PrefsCopyPath => UiAction::PrefCopyPath,
        FocusKey::HomeNew => UiAction::New,
        FocusKey::HomeOpenSubmit => UiAction::HomeOpenSubmit,
        FocusKey::HomeExample(i) => UiAction::HomeOpenExample(*i),
        FocusKey::HomeRecent(p) => UiAction::HomeOpenRecent(p.clone()),
        FocusKey::HomeClearRecent => UiAction::HomeClearRecent,
        FocusKey::CommandLine => UiAction::CleanToggle, // handled before dispatch in kb_focus_activate
    }
}

/// Keyboard focus order for the non-modal Preferences overlay: only currently actionable
/// controls are included (disabled buttons are skipped, matching the shell's ring rules).
fn prefs_focus_items(shell: &Shell) -> Vec<FocusItem> {
    let mut v = vec![fitem("pref-close", "Close Preferences (Esc)", FocusKey::PrefsClose)];
    v.push(fitem("pref-theme-dark", "Theme: Tokyonight dark", FocusKey::PrefsTheme(ThemeMode::Dark)));
    v.push(fitem("pref-theme-light", "Theme: Catppuccin light", FocusKey::PrefsTheme(ThemeMode::Light)));
    v.push(fitem("pref-refresh", "Refresh speech service status", FocusKey::PrefsRefresh));
    let any_download = !shell.downloads.is_empty();
    let mut rendered_jobs: Vec<String> = Vec::new();
    if let SpeechState::Ready { models, status, .. } = &shell.speech {
        let cli_active = prefs::cli_active_id(models, status);
        for m in models {
            if let Some(job) = shell.downloads.get(&m.id) {
                rendered_jobs.push(m.id.clone());
                if !job.cancelling {
                    v.push(fitem(format!("pref-model-cancel-{}", m.id), format!("Cancel download of {}", m.name), FocusKey::PrefsCancel(m.id.clone())));
                }
            } else if !any_download {
                if m.is_usable() {
                    if !prefs::row_is_active(m, &shell.settings.speech.model_id, cli_active.as_deref()) {
                        v.push(fitem(format!("pref-model-active-{}", m.id), format!("Set active speech model {}", m.name), FocusKey::PrefsSetActive(m.id.clone())));
                    }
                    v.push(fitem(format!("pref-model-remove-{}", m.id), format!("Remove speech model {}", m.name), FocusKey::PrefsRemove(m.id.clone())));
                } else if m.file_unavailable() {
                    // Manifest entry exists but file is missing or size-mismatched: offer repair
                    // download and Remove, never Set active.
                    v.push(fitem(format!("pref-model-download-{}", m.id), format!("Repair download for speech model {}", m.name), FocusKey::PrefsDownload(m.id.clone())));
                    v.push(fitem(format!("pref-model-remove-{}", m.id), format!("Remove speech model {}", m.name), FocusKey::PrefsRemove(m.id.clone())));
                } else {
                    v.push(fitem(format!("pref-model-download-{}", m.id), format!("Download speech model {}", m.name), FocusKey::PrefsDownload(m.id.clone())));
                }
            }
        }
    }
    // Active downloads stay actionable even when the catalog is missing, errored or refreshing:
    // their Cancel control is rendered and focusable outside the model list.
    let mut orphan_jobs: Vec<String> = shell
        .downloads
        .keys()
        .filter(|id| !rendered_jobs.iter().any(|r| r == *id))
        .cloned()
        .collect();
    orphan_jobs.sort();
    for id in orphan_jobs {
        if let Some(job) = shell.downloads.get(&id) {
            if !job.cancelling {
                v.push(fitem(format!("pref-model-cancel-{id}"), format!("Cancel download of {}", job.model_name), FocusKey::PrefsCancel(id)));
            }
        }
    }
    for lang in SpeechLanguage::ALL {
        v.push(fitem(format!("pref-language-{}", lang.id()), format!("Recognition language: {}", lang.label()), FocusKey::PrefsLanguage(lang)));
    }
    for style in CleanupStyle::ALL {
        v.push(fitem(format!("pref-cleanup-{}", style.id()), format!("Cleanup style: {}", style.label()), FocusKey::PrefsCleanup(style)));
    }
    v.push(fitem("pref-vocab-edit", "Edit vocabulary note", FocusKey::PrefsEditVocab));
    if !shell.settings.speech.vocabulary_note.trim().is_empty() {
        v.push(fitem("pref-vocab-clear", "Clear vocabulary note", FocusKey::PrefsClearVocab));
    }
    v.push(fitem("pref-speaking", "Speaking toggle", FocusKey::PrefsSpeaking));
    v.push(fitem("pref-open-folder", "Open models folder", FocusKey::PrefsOpenFolder));
    v.push(fitem("pref-copy-path", "Copy models folder path", FocusKey::PrefsCopyPath));
    v
}

impl Shell {
    // ------------------------------------------------------------ lifecycle ----

    pub fn new(cx: &mut Context<Self>, opts: ShellOptions) -> Self {
        let settings_path = opts.settings_path.clone().unwrap_or_else(prefs::default_settings_path);
        let prefs::SettingsLoad { settings, status: settings_status, warnings: settings_warnings } = prefs::load_settings(&settings_path);
        let theme = Theme::for_mode(opts.theme_mode.unwrap_or(settings.theme));
        let command = cx.new(|cx| CommandLine::new(theme, cx));
        let sub = cx.subscribe(&command, |shell, _emitter, event: &CommandEvent, cx| match event {
            CommandEvent::Submitted(raw) => shell.on_submit(raw.clone(), cx),
            CommandEvent::Cancelled => shell.on_cancel(cx),
            CommandEvent::ToggleHistory => {
                if shell.pending_blocks("opening command history", cx) {
                    return;
                }
                shell.history_open = !shell.history_open;
                shell.refresh(cx);
            }
            CommandEvent::FocusStep(back) => shell.kb_focus_step(*back, cx),
        });
        let path_input = cx.new(|cx| PathInput::new(theme, cx));
        let path_sub = cx.subscribe(&path_input, |shell, _emitter, event: &PathInputEvent, cx| match event {
            PathInputEvent::Submit(path) => shell.home_submit_open(path.clone(), cx),
            PathInputEvent::Cancelled => {
                shell.echo("OPEN: path entry cancelled — type a .scarpa path or pick an example.", Tone::Normal);
                shell.refresh(cx);
            }
        });
        let app_start = opts.app_start.unwrap_or_else(Instant::now);
        let (exe, core_err) = match locate_core() {
            Ok(p) => (p, None),
            Err(e) => (PathBuf::from(crate::platform::current_exe_file_name("scarpa-loop")), Some(e)),
        };
        let core = CoreClient::new(exe);
        let work_plan = core.work_plan();
        let smoke_mode = opts.smoke;
        let mut shell = Self {
            theme,
            core,
            work_plan,
            home: true,
            doc_title: None,
            example_source: None,
            gallery: GalleryDiscovery::default(),
            examples_dir_override: opts.examples_dir.clone(),
            path_input,
            working_bytes: Vec::new(),
            clean_bytes: Vec::new(),
            doc_path: None,
            plan: Arc::new(fallback_plan()),
            report: Report::default(),
            dirty: false,
            pending_confirm: None,
            force_close: false,
            smoke_mode,
            selection: Vec::new(),
            hover: None,
            inbox: Vec::new(),
            next_inbox_seq: 1,
            inbox_filter: InboxFilter::All,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            camera: Camera::new(Pt::new(210.0, 148.5), 1.7),
            camera_fitted: false,
            viewport: None,
            pointer: None,
            pointer_world: None,
            snapped: None,
            tracking_points: Vec::new(),
            tracking_guides: Vec::new(),
            polar_guide: None,
            active_tool: None,
            last_command: None,
            history: VecDeque::new(),
            show_grid: true,
            snap: false,
            ortho: false,
            polar: false,
            polar_step: 45.0,
            osnap: true,
            otrack: true,
            dyn_input: true,
            lineweights: true,
            sel_cycle: true,
            isolate_proposed: false,
            clean_screen: false,
            active_space: EntitySpace::Model,
            last_sheet: 0,
            tab_scroll: ScrollHandle::new(),
            settings,
            settings_path,
            settings_error: None,
            preferences_open: false,
            prefs_vocab_edit: false,
            speech: SpeechState::Unloaded,
            voice_state: VoiceState::Unloaded,
            downloads: HashMap::new(),
            next_download_seq: 0,
            last_download_error: None,
            ribbon_tab: RibbonTab::Home,
            open_properties: true,
            open_layers: true,
            open_proposals: true,
            open_inbox: true,
            current_layer: "0".into(),
            history_open: false,
            register_popup: false,
            cycle_picker: None,
            marquee: None,
            pan_drag: None,
            shift_held: false,
            frames: 0,
            last_window_title: None,
            last_native_chrome: None,
            update_data_dir: opts.update_data_dir.clone(),
            app_start,
            boot_open_ms: 0,
            first_frame_ms: None,
            demo: opts.demo,
            demo_tool: opts.demo_tool.clone(),
            demo_applied: false,
            catalog_entries: 0,
            kb_focus: None,
            command,
            _sub: sub,
            _path_sub: path_sub,
        };
        if let Some(e) = core_err {
            shell.report_error("core", e, vec![]);
        }
        if let Some(tab) = &opts.tab {
            shell.ribbon_tab = match tab.to_ascii_lowercase().as_str() {
                "view" => RibbonTab::View,
                "output" | "plot" => RibbonTab::Output,
                "insert" => RibbonTab::Insert,
                "annotate" => RibbonTab::Annotate,
                _ => RibbonTab::Home,
            };
        }
        let open_sheet = opts.open_sheet.clone();
        let open_preferences = opts.open_preferences;
        shell.boot(opts, cx);
        // Settings are loaded before boot so the saved theme applies to the first frame; the
        // fallback notice is pushed after boot because NEW/OPEN clear the Inbox.
        match settings_status {
            prefs::SettingsLoadStatus::Loaded => {}
            prefs::SettingsLoadStatus::Missing => {
                shell.push_inbox(
                    Severity::Warning,
                    "SETTINGS",
                    format!("settings file not found at {} — using defaults (skipped load)", shell.settings_path.display()),
                    vec![],
                );
                shell.refresh(cx);
            }
            prefs::SettingsLoadStatus::Corrupt(err) => {
                shell.push_inbox(
                    Severity::Error,
                    "SETTINGS",
                    format!(
                        "settings file {} is invalid ({err}) — using defaults; the next saved change replaces it atomically",
                        shell.settings_path.display()
                    ),
                    vec![],
                );
                shell.refresh(cx);
            }
        }
        let had_setting_warnings = !settings_warnings.is_empty();
        for w in settings_warnings {
            shell.push_inbox_once(Severity::Warning, "SETTINGS", format!("settings: {w}"));
        }
        if had_setting_warnings {
            shell.refresh(cx);
        }
        if let Some(want) = open_sheet {
            if shell.home {
                shell.report_error("SHEET", format!("--sheet '{want}': no plan open — run NEW, OPEN <path>, or pick an example"), vec![]);
                shell.refresh(cx);
            } else if let Some(idx) = shell.find_sheet(&want) {
                shell.switch_space(EntitySpace::Sheet(idx), cx);
            } else {
                shell.report_error("SHEET", format!("--sheet '{want}': no such sheet id or name — showing Model space"), vec![]);
                shell.refresh(cx);
            }
        }
        if open_preferences {
            shell.open_preferences(cx);
        }
        shell
    }

    fn boot(&mut self, opts: ShellOptions, cx: &mut Context<Self>) {
        let t0 = Instant::now();
        if self.core.ensure_work_dir().is_err() {
            self.report_error("core", "cannot create the UI work directory", vec![]);
        }
        match self.core.load_catalog() {
            Ok(n) => self.catalog_entries = n,
            Err(e) => {
                self.catalog_entries = 0;
                self.report_error("core catalog", e, vec![]);
            }
        }
        if opts.home {
            // --home forces Start even when a path was supplied.
            self.reset_to_home(false, cx);
        } else if let Some(path) = opts.open_path {
            self.open_plan_path(&path, cx);
            if self.home {
                // Startup OPEN failed: stay in Start state (preserve the typed OPEN error row),
                // never create a silent blank plan fallback.
                self.reset_to_home(false, cx);
            }
        } else {
            // No plan path: proper Start/Home state with no plan buffer or working temp file.
            self.reset_to_home(false, cx);
        }
        if !self.home && !self.has_valid_working() {
            // Never claim an unbacked document is clean; SAVE stays guarded.
            self.dirty = true;
            self.report_error(
                "startup",
                "no valid working plan could be created — SAVE is blocked until the core is available and a blank plan or edit succeeds",
                vec![],
            );
        }
        self.boot_open_ms = t0.elapsed().as_millis() as u64;
        println!("scarpa-ui: boot + plan load {} ms (catalog {} entries, core {})", self.boot_open_ms, self.catalog_entries, self.core.exe.display());
        self.refresh(cx);
    }

    fn load_gallery(&mut self) {
        self.gallery = if let Some(dir) = &self.examples_dir_override {
            crate::gallery::discover_examples_in(dir)
        } else {
            let exe_path = std::env::current_exe().ok();
            let mut roots: Vec<PathBuf> = Vec::new();
            if let Ok(cwd) = std::env::current_dir() {
                roots.push(cwd);
            }
            if let Some(exe) = &exe_path {
                roots.push(exe.clone());
            }
            roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
            crate::gallery::discover_examples(
                crate::platform::CURRENT,
                |k| std::env::var(k).ok(),
                exe_path.as_deref(),
                &roots,
            )
        };
    }

    fn push_gallery_warnings(&mut self) {
        let warnings = self.gallery.warnings.clone();
        for w in warnings {
            self.push_inbox_once(Severity::Warning, "GALLERY", w);
        }
    }

    /// Enter the Start state: no plan buffer, no working copy/temp plan, plan controls disabled.
    fn reset_to_home(&mut self, announce: bool, cx: &mut Context<Self>) {
        let _ = fs::remove_file(&self.work_plan);
        self.home = true;
        self.doc_title = None;
        self.example_source = None;
        self.doc_path = None;
        self.working_bytes.clear();
        self.clean_bytes.clear();
        self.dirty = false;
        self.plan = Arc::new(fallback_plan());
        self.report = Report::default();
        self.selection.clear();
        self.hover = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.active_tool = None;
        self.marquee = None;
        self.cycle_picker = None;
        self.pan_drag = None;
        self.pending_confirm = None;
        self.kb_focus = None;
        self.register_popup = false;
        self.history_open = false;
        self.active_space = EntitySpace::Model;
        self.last_sheet = 0;
        self.tab_scroll.scroll_to_item(0);
        self.current_layer = "0".into();
        self.camera_fitted = false;
        self.pointer_world = None;
        self.snapped = None;
        self.tracking_points.clear();
        self.tracking_guides.clear();
        self.polar_guide = None;
        self.load_gallery();
        self.push_gallery_warnings();
        self.path_input.update(cx, |p, cx| p.set_value("", None, cx));
        if announce {
            self.echo("HOME: Start state — no plan open. Run NEW, OPEN <path>, or pick an example.", Tone::Info);
        }
        self.refresh(cx);
    }

    fn record_recent_path(&mut self, path: &Path) {
        let s = path.to_string_lossy().to_string();
        if prefs::record_recent_plan(&mut self.settings, &s) {
            match prefs::save_settings(&self.settings_path, &self.settings) {
                Ok(()) => self.settings_error = None,
                Err(e) => {
                    self.settings_error = Some(e.clone());
                    self.report_error("SETTINGS", e, vec![]);
                }
            }
        }
    }

    fn load_working(&mut self) -> Result<(PlanModel, Report), String> {
        let work = self.work_plan.clone();
        self.validate_plan_at(&work)
    }

    /// Validate a `.scarpa` file without touching the working copy: export-json must
    /// succeed, the exported JSON must parse into our display model, and report must run.
    fn validate_plan_at(&mut self, path: &Path) -> Result<(PlanModel, Report), String> {
        let text = self.core.export_plan_text(path)?;
        let model = PlanModel::from_json(&text)?;
        let report = self.core.report(path)?;
        Ok((model, report))
    }

    /// Document name shown in the title bar (None in Start state; example title for held copies).
    fn doc_display_name(&self) -> Option<String> {
        if self.home {
            return None;
        }
        if let Some(p) = &self.doc_path {
            return Some(
                p.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.display().to_string()),
            );
        }
        if let Some(t) = &self.doc_title {
            return Some(t.clone());
        }
        Some(format!("{}.scarpa", self.plan.name))
    }

    /// The user-facing document name for prompts/echo.
    fn doc_label(&self) -> String {
        self.doc_display_name().unwrap_or_else(|| "no plan open".to_string())
    }

    fn native_title(&self) -> String {
        let doc = self.doc_display_name();
        native_window_title(self.home, doc.as_deref(), &self.plan.name, self.dirty)
    }

    /// True when the shell is backed by a non-empty SCMB working copy that matches the
    /// on-disk working file. An unbacked fallback document must never look clean/saveable.
    fn has_valid_working(&self) -> bool {
        self.working_bytes.len() >= 4
            && &self.working_bytes[..4] == b"SCMB"
            && fs::metadata(&self.work_plan).map(|m| m.len() as usize == self.working_bytes.len()).unwrap_or(false)
    }

    fn swap_working(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        atomic_write_bytes(&self.work_plan, &bytes)?;
        self.working_bytes = bytes;
        self.dirty = self.working_bytes != self.clean_bytes;
        Ok(())
    }

    /// Immediate NEW (no unsaved-changes check). Used at boot, after confirmation, and by tests.
    /// Builds and validates a blank candidate before atomically replacing the working copy.
    pub fn new_blank(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.core.ensure_work_dir() {
            self.report_error("NEW", e, vec![]);
            self.refresh(cx);
            return;
        }
        let candidate = self.core.work_dir.join(format!("new-candidate-{}.scarpa", temp_counter()));
        let staged: Result<(Vec<u8>, PlanModel, Report), String> = (|| {
            self.core.import_blank(&candidate)?;
            let bytes = fs::read(&candidate).map_err(|e| format!("cannot read staged blank plan: {e}"))?;
            let (plan, report) = self.validate_plan_at(&candidate)?;
            Ok((bytes, plan, report))
        })();
        let _ = fs::remove_file(&candidate);
        let (bytes, plan, report) = match staged {
            Ok(x) => x,
            Err(e) => {
                self.report_error("NEW", e, vec![]);
                self.refresh(cx);
                return;
            }
        };
        if let Err(e) = self.swap_working(bytes.clone()) {
            self.report_error("NEW", e, vec![]);
            self.refresh(cx);
            return;
        }
        self.active_tool = None;
        self.marquee = None;
        self.cycle_picker = None;
        self.pending_confirm = None;
        self.force_close = false;
        self.home = false;
        self.doc_title = None;
        self.example_source = None;
        self.clean_bytes = bytes;
        self.dirty = false;
        self.plan = Arc::new(plan);
        self.report = report;
        self.doc_path = None;
        self.selection.clear();
        self.hover = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.inbox.clear();
        self.current_layer = "0".into();
        self.active_space = EntitySpace::Model;
        self.last_sheet = 0;
        self.tab_scroll.scroll_to_item(0);
        self.camera_fitted = false;
        self.fit_camera();
        self.echo("NEW: blank A3 plan created — SAVE path\\plan.scarpa to keep it".to_string(), Tone::Success);
        self.refresh(cx);
    }

    /// Immediate OPEN (no unsaved-changes check). Fully validates a candidate copy
    /// (`export-json` → JSON parse → `report`) BEFORE touching the working copy or any
    /// state; on failure the current state remains and the candidate is deleted.
    pub fn open_plan_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.open_plan_file(path, None, cx);
    }

    /// Open an example as a held, unsaved working copy: no doc_path, never recorded as recent,
    /// and SAVE requires Save-As (with the source example path guarded against overwrite).
    pub fn open_example_path(&mut self, path: &Path, title: &str, cx: &mut Context<Self>) {
        self.open_plan_file(path, Some(title), cx);
    }

    fn open_plan_file(&mut self, path: &Path, example_title: Option<&str>, cx: &mut Context<Self>) {
        if let Err(e) = self.core.ensure_work_dir() {
            self.report_error("OPEN", e, vec![]);
            self.refresh(cx);
            return;
        }
        if !path.is_file() {
            let msg = if example_title.is_some() {
                format!("example {} cannot be read: file not found or not a file — pick another example or OPEN <path>", path.display())
            } else {
                format!("cannot read {}: file not found or not a file", path.display())
            };
            self.report_error("OPEN", msg, vec![]);
            self.refresh(cx);
            return;
        }
        let candidate = self.core.work_dir.join(format!("open-candidate-{}.scarpa", temp_counter()));
        let staged: Result<(Vec<u8>, PlanModel, Report), String> = (|| {
            let bytes = fs::read(path).map_err(|e| {
                if example_title.is_some() {
                    format!("example {} cannot be read: {e}", path.display())
                } else {
                    format!("cannot read {}: {e}", path.display())
                }
            })?;
            fs::write(&candidate, &bytes).map_err(|e| format!("cannot stage open candidate: {e}"))?;
            let (plan, report) = self.validate_plan_at(&candidate).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok((bytes, plan, report))
        })();
        let _ = fs::remove_file(&candidate);
        let (bytes, plan, report) = match staged {
            Ok(x) => x,
            Err(e) => {
                // Nothing in the live document was modified before this point.
                self.report_error("OPEN", e, vec![]);
                self.refresh(cx);
                return;
            }
        };
        // Candidate is valid: atomically swap the working copy, then adopt its state.
        if let Err(e) = self.swap_working(bytes.clone()) {
            self.report_error("OPEN", e, vec![]);
            self.refresh(cx);
            return;
        }
        self.active_tool = None;
        self.marquee = None;
        self.cycle_picker = None;
        self.pending_confirm = None;
        self.force_close = false;
        self.home = false;
        self.clean_bytes = bytes;
        self.dirty = false;
        self.plan = Arc::new(plan);
        self.report = report;
        let is_example = example_title.is_some();
        self.doc_title = example_title.map(str::to_string);
        self.example_source = if is_example { Some(path.to_path_buf()) } else { None };
        self.doc_path = if is_example { None } else { Some(path.to_path_buf()) };
        self.selection.clear();
        self.hover = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.inbox.clear();
        self.current_layer = if self.plan.layer("0").is_some() {
            "0".into()
        } else {
            self.plan.layers.first().map(|l| l.name.clone()).unwrap_or_else(|| "0".into())
        };
        self.active_space = EntitySpace::Model;
        self.last_sheet = 0;
        self.tab_scroll.scroll_to_item(0);
        self.camera_fitted = false;
        self.fit_camera();
        if is_example {
            let title = self.doc_title.clone().unwrap_or_else(|| path.display().to_string());
            let summary = format!(
                "OPEN: example '{title}' — {} confirmed, {} proposed · register {} · held as an unsaved working copy (SAVE asks for a new path; the example file is never overwritten)",
                self.report.confirmed,
                self.report.proposed,
                self.report.register.chip_full()
            );
            self.echo(summary, Tone::Success);
        } else {
            self.record_recent_path(path);
            let summary = format!(
                "OPEN: {} — {} confirmed, {} proposed · register {}",
                path.display(),
                self.report.confirmed,
                self.report.proposed,
                self.report.register.chip_full()
            );
            self.echo(summary, Tone::Success);
        }
        self.refresh(cx);
    }

    fn home_submit_open(&mut self, path: String, cx: &mut Context<Self>) {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            self.report_error("OPEN", "OPEN needs a path — type a .scarpa path in the Open path field or pick an example", vec![]);
            self.refresh(cx);
            return;
        }
        self.request_open(Path::new(trimmed), cx);
        if !self.home {
            self.path_input.update(cx, |p, cx| p.set_value("", None, cx));
        }
    }

    // ---------------------------------------------- unsaved-changes confirmation ----

    fn request_pending(&mut self, action: PendingAction, cx: &mut Context<Self>) {
        let doc = self.doc_label();
        let message = format!("Unsaved changes in '{}' — {} will discard them.", doc, action.verb());
        self.pending_confirm = Some(PendingConfirm { action, message: message.clone() });
        self.kb_focus = None;
        self.cycle_picker = None;
        self.marquee = None;
        self.pan_drag = None;
        self.active_tool = None;
        self.register_popup = false;
        self.echo(
            format!("{message} Type Y or press Discard to confirm; N / Esc cancels; SAVE first to keep the edits."),
            Tone::Error,
        );
        self.refresh(cx);
    }

    /// Gate for NEW: clean plans switch immediately, dirty plans wait on the confirm strip.
    fn request_new(&mut self, cx: &mut Context<Self>) {
        if self.dirty {
            self.request_pending(PendingAction::New, cx);
        } else {
            self.new_blank(cx);
        }
    }

    /// Gate for OPEN: clean plans open immediately, dirty plans wait on the confirm strip.
    fn request_open(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.dirty {
            self.request_pending(PendingAction::Open(path.to_path_buf()), cx);
        } else {
            self.open_plan_path(path, cx);
        }
    }

    /// Gate for HOME: returning to Start state never silently discards unsaved edits.
    fn request_home(&mut self, cx: &mut Context<Self>) {
        if self.home {
            self.echo("HOME: already in Start state — no plan open.", Tone::Normal);
            self.refresh(cx);
        } else if self.dirty {
            self.request_pending(PendingAction::Home, cx);
        } else {
            self.reset_to_home(true, cx);
        }
    }

    fn home_refuse_plan(&mut self, what: &str, cx: &mut Context<Self>) {
        self.report_error(
            "command line",
            format!("{what}: no plan open — run NEW, OPEN <path>, or pick an example."),
            vec![],
        );
        self.refresh(cx);
    }

    fn cancel_pending(&mut self, cx: &mut Context<Self>) {
        self.kb_focus = None;
        if let Some(p) = self.pending_confirm.take() {
            self.echo(format!("{} cancelled — current plan and edits kept.", p.action.verb()), Tone::Normal);
            self.refresh(cx);
        }
    }

    /// Apply the pending action only after explicit confirmation. Undo/redo are cleared
    /// inside the NEW/OPEN routines; QUIT marks the close as forced so the window closes.
    fn confirm_pending(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.pending_confirm.take() else { return };
        // The confirm-strip focus ring must not linger on an unrelated control afterwards.
        self.kb_focus = None;
        match p.action {
            PendingAction::New => self.new_blank(cx),
            PendingAction::Open(path) => self.open_plan_path(&path, cx),
            PendingAction::Home => self.reset_to_home(true, cx),
            PendingAction::Quit => {
                self.dirty = false;
                self.force_close = true;
                self.pending_confirm = None;
                self.echo("QUIT: confirmed — closing without saving.", Tone::Normal);
                self.refresh(cx);
                cx.quit();
            }
        }
    }

    /// Save first, then continue the pending NEW/OPEN/QUIT action. With an existing doc
    /// path this saves synchronously; without one it opens Save As and continues once the
    /// chosen path has been saved (cancelling the dialog leaves the prompt cleanly pending).
    fn save_then_pending(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc_path.clone() else {
            self.echo("SAVE: choose a path in Save As — the pending action continues after a successful save.", Tone::Info);
            self.ui_save_as_dialog_then(cx, true);
            return;
        };
        self.save_to(&doc, cx);
        if !self.dirty && self.pending_confirm.is_some() {
            self.confirm_pending(cx);
        }
    }

    /// While the unsaved-changes strip is up, every non-confirm action is refused with a
    /// plain reminder instead of running against a document that is about to be discarded.
    fn pending_blocks(&mut self, what: &str, cx: &mut Context<Self>) -> bool {
        if self.pending_confirm.is_some() {
            self.echo(
                format!("Unsaved changes prompt is open — use Y/N, Esc, or the Save / Discard / Cancel controls before {what}."),
                Tone::Normal,
            );
            self.refresh(cx);
            true
        } else {
            false
        }
    }

    /// Window-close guard (`on_window_should_close`). Returns false when dirty and not yet
    /// confirmed, showing the same inline confirmation strip; dialog stays open.
    pub fn allow_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.force_close || self.smoke_mode || !self.dirty {
            return true;
        }
        if !matches!(self.pending_confirm.as_ref().map(|p| &p.action), Some(PendingAction::Quit)) {
            self.request_pending(PendingAction::Quit, cx);
        }
        false
    }

    fn fit_camera(&mut self) -> bool {
        let Some(v) = self.viewport else {
            self.camera_fitted = false;
            return false;
        };
        let bounds = match self.active_space {
            EntitySpace::Model => self.plan.bounds().or_else(|| Some(self.plan.paper_bounds())),
            EntitySpace::Sheet(i) => self.plan.sheets.get(i).map(|s| s.paper_bounds()),
        };
        if let Some((min, max)) = bounds {
            self.camera = Camera::fit(min, max, v, FIT_MARGIN_PX);
            self.camera_fitted = true;
            return true;
        }
        false
    }

    // ------------------------------------------------------------ spaces ----

    fn active_sheet(&self) -> Option<&Sheet> {
        match self.active_space {
            EntitySpace::Sheet(i) => self.plan.sheets.get(i),
            EntitySpace::Model => None,
        }
    }

    /// Status/ribbon Model vs Paper mode derived from the active space tab.
    fn view_mode(&self) -> ViewMode {
        match self.active_space {
            EntitySpace::Model => ViewMode::Model,
            EntitySpace::Sheet(_) => ViewMode::Paper,
        }
    }

    fn active_sheet_id(&self) -> Option<String> {
        self.active_sheet().map(|s| s.id.clone())
    }

    /// Attach `sheet_id` when drawing on a sheet tab (paper-space entity); absent on Model.
    fn draw_args(&self, mut args: Value) -> Value {
        if let Some(id) = self.active_sheet_id() {
            args["sheet_id"] = json!(id);
        }
        args
    }

    fn find_sheet(&self, needle: &str) -> Option<usize> {
        let n = needle.trim();
        if n.is_empty() {
            return None;
        }
        if let Ok(idx) = n.parse::<usize>() {
            if idx >= 1 && idx <= self.plan.sheets.len() {
                return Some(idx - 1);
            }
        }
        self.plan
            .sheets
            .iter()
            .position(|s| s.id.eq_ignore_ascii_case(n) || s.name.eq_ignore_ascii_case(n))
    }

    /// Status-bar View scale: 1:N of the active sheet's viewport(s), 1:1 on Model.
    fn view_scale_label(&self) -> String {
        match self.active_space {
            EntitySpace::Model => "1:1".into(),
            EntitySpace::Sheet(i) => self.plan.sheets.get(i).map(sheet_scale_label).unwrap_or_else(|| "1:1".into()),
        }
    }

    /// If an edit/undo removed the active sheet, fall back to Model space cleanly.
    fn clamp_active_space(&mut self) {
        if let EntitySpace::Sheet(i) = self.active_space {
            if i >= self.plan.sheets.len() {
                self.active_space = EntitySpace::Model;
                self.active_tool = None;
                self.marquee = None;
                self.cycle_picker = None;
                self.pan_drag = None;
                self.hover = None;
                self.selection.clear();
                self.camera_fitted = false;
                self.fit_camera();
            }
        }
    }

    /// Keep only selected ids that live in the active space (used after undo/redo/plan swaps).
    fn filter_selection_to_active(&mut self) {
        let space = self.active_space;
        self.selection.retain(|id| self.plan.entity_space(id) == Some(space));
        if let Some(h) = &self.hover {
            if self.plan.entity_space(h) != Some(space) {
                self.hover = None;
            }
        }
    }

    /// Switch space tabs: keep plan/undo/redo/layers/path untouched, clear space-local
    /// selection/tool/marquee/hover, and refit the camera to model extents or the page.
    fn switch_space(&mut self, space: EntitySpace, cx: &mut Context<Self>) {
        let space = match space {
            EntitySpace::Model => EntitySpace::Model,
            EntitySpace::Sheet(i) if i < self.plan.sheets.len() => EntitySpace::Sheet(i),
            EntitySpace::Sheet(_) => return,
        };
        if self.active_space == space {
            return;
        }
        self.active_space = space;
        if let EntitySpace::Sheet(i) = space {
            self.last_sheet = i;
        }
        // Keep the active tab visible when the strip overflows (wheel + scroll buttons also work).
        self.tab_scroll.scroll_to_item(tab_item_index(space));
        self.active_tool = None;
        self.marquee = None;
        self.cycle_picker = None;
        self.pan_drag = None;
        self.selection.clear();
        self.hover = None;
        self.snapped = None;
        self.polar_guide = None;
        self.tracking_guides.clear();
        self.tracking_points.clear();
        self.pointer_world = None;
        self.camera_fitted = false;
        self.fit_camera();
        let msg = match space {
            EntitySpace::Model => format!(
                "MODEL: true-size model space · {} entities · View {}",
                self.plan.entities.len(),
                self.view_scale_label()
            ),
            EntitySpace::Sheet(i) => {
                let s = &self.plan.sheets[i];
                format!(
                    "SHEET {} ({}): {} × {} mm · {} paper entities · {} viewport(s) · View {}",
                    s.name,
                    s.id,
                    fmt_mm(s.paper_w_mm),
                    fmt_mm(s.paper_h_mm),
                    s.entities.len(),
                    s.viewports.len(),
                    self.view_scale_label()
                )
            }
        };
        self.echo(msg, Tone::Info);
        self.refresh(cx);
    }

    pub fn set_viewport(&mut self, rect: ScreenRect, cx: &mut Context<Self>) {
        if self.viewport == Some(rect) {
            return;
        }
        self.viewport = Some(rect);
        if !self.camera_fitted {
            self.fit_camera();
            if self.demo && !self.demo_applied {
                self.demo_applied = true;
                self.apply_demo(cx);
            }
        }
        cx.notify();
    }

    fn apply_demo(&mut self, cx: &mut Context<Self>) {
        let Some(v) = self.viewport else { return };
        let model = self.plan.clone();
        let space = self.active_space;
        let ents: Vec<crate::model::Entity> = model.space_entities(space).to_vec();
        // Choose a selection target in the active space: proposed first, else a circle/polyline/first.
        let largest_circle = |exclude: &[String]| -> Option<(String, Pt, f64)> {
            ents.iter()
                .filter_map(|e| match &e.shape {
                    Shape::Circle { center, radius } if !exclude.contains(&e.id) => Some((e.id.clone(), *center, *radius)),
                    _ => None,
                })
                .max_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
        };
        let sel = ents
            .iter()
            .find(|e| e.is_proposed())
            .map(|e| e.id.clone())
            .or_else(|| largest_circle(&[]).map(|c| c.0))
            .or_else(|| ents.iter().find(|e| e.kind() == "polyline").map(|e| e.id.clone()))
            .or_else(|| ents.first().map(|e| e.id.clone()));
        if let Some(mode) = &self.demo_tool {
            // Start a tool with a first point so ghost + dynamic boxes + snaps are visible.
            let m = mode.to_ascii_uppercase();
            self.start_tool(match m.as_str() {
                "CIRCLE" | "C" => "CIRCLE",
                "PLINE" | "PL" => "PLINE",
                "RECTANG" | "REC" => "RECTANG",
                "LINE" | "L" => "LINE",
                "ARC" | "A" => "ARC",
                "SPLINE" | "SPL" => "SPLINE",
                "ELLIPSE" | "EL" => "ELLIPSE",
                _ => "LINE",
            });
            // Feed a first point at a prominent circle centre / polyline vertex / first endpoint.
            let first = ents
                .iter()
                .find_map(|e| match &e.shape {
                    Shape::Circle { center, .. } => Some(*center),
                    _ => None,
                })
                .or_else(|| match ents.first().map(|e| &e.shape) {
                    Some(Shape::Line { a, .. }) => Some(*a),
                    Some(Shape::Polyline { pts, .. }) => pts.first().copied(),
                    _ => None,
                });
            if let Some(p) = first {
                self.tool_accept_point(p, cx);
            }
            // Park the pointer at a nearby world point.
            let target = match self.active_tool.clone() {
                Some(ActiveTool::Circle { center: Some(c) }) => Pt::new(c.x + 28.0, c.y + 16.0),
                _ => first.map(|p| Pt::new(p.x + 60.0, p.y + 35.0)).unwrap_or(Pt::new(120.0, 90.0)),
            };
            let (sx, sy) = self.camera.world_to_screen(target, &v);
            self.pointer = Some(point(px(sx), px(sy)));
            self.pointer_world = Some(target);
            self.update_pointer_at(self.pointer.unwrap(), false);
        } else {
            if let Some(id) = sel {
                self.selection = vec![id];
            }
            // Park the pointer on a stroke that is unambiguously the hovered entity (topmost at that point).
            let tol = PICK_RADIUS_PX / self.camera.px_per_mm;
            let mut hover_target: Option<Pt> = None;
            for e in ents.iter().rev() {
                if self.selection.contains(&e.id) {
                    continue;
                }
                let cand = match &e.shape {
                    Shape::Circle { center, radius } => Pt::new(center.x + radius, center.y),
                    Shape::Line { a, b } => a.lerp(*b, 0.5),
                    _ => continue,
                };
                if model.hit_test_in(space, cand, tol * 0.6).map(|id| id == e.id).unwrap_or(false) {
                    hover_target = Some(cand);
                    break;
                }
            }
            if let Some(w) = hover_target {
                let (sx, sy) = self.camera.world_to_screen(w, &v);
                self.pointer = Some(point(px(sx), px(sy)));
                self.update_pointer_at(self.pointer.unwrap(), false);
            }
        }
        self.refresh(cx);
    }

    // -------------------------------------------------------------- echo/inbox ----

    fn echo(&mut self, text: impl Into<String>, tone: Tone) {
        self.history.push_back(EchoLine { text: text.into(), tone });
        while self.history.len() > 400 {
            self.history.pop_front();
        }
    }

    fn push_inbox(&mut self, severity: Severity, source: impl Into<String>, message: String, affected_hint: Vec<String>) {
        let mut affected = affected_ids_from_message(&message);
        for id in affected_hint {
            if !affected.contains(&id) {
                affected.push(id);
            }
        }
        let status = status_word(&message).to_string();
        let seq = self.next_inbox_seq;
        self.next_inbox_seq += 1;
        self.inbox.push(InboxEntry {
            seq,
            severity,
            source: source.into(),
            message,
            status,
            affected,
            time: utc_clock(),
        });
    }

    fn report_error(&mut self, source: impl Into<String>, message: impl Into<String>, affected_hint: Vec<String>) {
        let source = source.into();
        let message = message.into();
        self.push_inbox(Severity::Error, source.clone(), message.clone(), affected_hint);
        let line = if source == "command line" {
            format!("{message}")
        } else {
            format!("{source}: {message}")
        };
        self.echo(line, Tone::Error);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(i) = self.kb_focus {
            let len = focus_items(self).len();
            self.kb_focus = if len == 0 { None } else { Some(i.min(len - 1)) };
        }
        let prompt = if self.prefs_vocab_edit {
            "Vocabulary note ▸ type terms/names [Enter saves · Esc cancels]:".into()
        } else if let Some(p) = &self.pending_confirm {
            format!(
                "Unsaved changes ▸ {} will discard them [Y discard · N/Esc cancel · or SAVE first]:",
                p.action.verb()
            )
        } else if let Some(i) = self.kb_focus {
            let items = focus_items(self);
            items
                .get(i)
                .map(|it| format!("Keyboard focus ▸ {} [Enter activates · Tab next · Esc returns]:", it.label))
                .unwrap_or_else(|| self.tool_prompt())
        } else if self.preferences_open {
            "Preferences open ▸ Tab focuses controls · Esc closes · Command:".into()
        } else if self.home {
            "Start ▸ NEW, OPEN <path>, or pick an example · Command:".into()
        } else {
            self.tool_prompt()
        };
        let active = self.pending_confirm.is_some()
            || self.active_tool.is_some()
            || self.kb_focus.is_some()
            || self.prefs_vocab_edit
            || self.preferences_open
            || self.home;
        let theme = self.theme;
        self.command.update(cx, |c, cx| {
            if c.prompt != prompt || c.active_prompt != active || c.theme != theme {
                c.set_prompt(prompt, active, theme);
                cx.notify();
            }
        });
        cx.notify();
    }

    // --------------------------------------------------------- command events ----

    fn kb_focus_step(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.active_tool.is_some() && self.pending_confirm.is_none() {
            return;
        }
        let items = focus_items(self);
        let n = items.len();
        if n == 0 {
            return;
        }
        let idx = match self.kb_focus {
            None => if back { n - 1 } else { 0 },
            Some(i) if i >= n => 0,
            Some(i) => if back { (i + n - 1) % n } else { (i + 1) % n },
        };
        self.kb_focus = Some(idx);
        let label = items[idx].label.clone();
        self.echo(format!("Keyboard focus: {label} — Enter activates, Tab moves, Esc returns to the command line."), Tone::Info);
        self.refresh(cx);
    }

    fn kb_focus_activate(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.kb_focus else { return };
        let Some(item) = focus_items(self).get(i).cloned() else {
            self.kb_focus = None;
            self.refresh(cx);
            return;
        };
        if matches!(item.key, FocusKey::CommandLine) {
            self.kb_focus = None;
            self.echo("Keyboard focus: command line ready — type a command.", Tone::Info);
            self.refresh(cx);
            return;
        }
        self.echo(format!("> {} ({})", item.label, item.id), Tone::Command);
        let action = focus_action(&item.key);
        self.on_ui(action, cx);
        self.refresh(cx);
    }

    fn on_submit(&mut self, raw: String, cx: &mut Context<Self>) {
        let trimmed = raw.trim().to_string();
        if self.kb_focus.is_some() && trimmed.is_empty() {
            self.kb_focus_activate(cx);
            return;
        }
        if self.kb_focus.is_some() {
            // Typing takes over from the focus ring immediately.
            self.kb_focus = None;
        }
        // Unsaved-changes confirmation is answered only by an explicit Y/N (buttons also work);
        // SAVE and HELP remain available so the user can keep edits before deciding.
        if let Some(p) = self.pending_confirm.clone() {
            if trimmed.is_empty() {
                self.echo(
                    format!("Unsaved changes: {} will discard them — type Y to discard, N or Esc to cancel, or SAVE first.", p.action.verb()),
                    Tone::Normal,
                );
                self.refresh(cx);
                return;
            }
            let upper = trimmed.to_ascii_uppercase();
            match upper.as_str() {
                "Y" | "YES" | "DISCARD" => {
                    self.echo(format!("> {trimmed}"), Tone::Command);
                    self.confirm_pending(cx);
                    return;
                }
                "N" | "NO" | "CANCEL" => {
                    self.echo(format!("> {trimmed}"), Tone::Command);
                    self.cancel_pending(cx);
                    return;
                }
                _ => {}
            }
            let first = upper.split_whitespace().next().unwrap_or("");
            let allowed = matches!(commands::resolve(first).map(|c| c.name), Some("SAVE"));
            if !allowed {
                self.echo(
                    format!("Unsaved changes: {} will discard them — type Y to discard, N or Esc to cancel, or SAVE first.", p.action.verb()),
                    Tone::Error,
                );
                self.refresh(cx);
                return;
            }
        }
        if self.prefs_vocab_edit {
            if trimmed.is_empty() {
                self.echo("Vocabulary note: type terms/names and press Enter, or Esc to cancel (use Clear note to remove the saved list).", Tone::Normal);
                self.refresh(cx);
                return;
            }
            if let Some(problem) = prefs::vocabulary_note_problem(&trimmed) {
                self.report_error("SETTINGS", format!("vocabulary note not saved — {problem}"), vec![]);
                self.refresh(cx);
                return;
            }
            self.settings.speech.vocabulary_note = trimmed.to_string();
            self.prefs_vocab_edit = false;
            self.echo(format!("PREFERENCES: vocabulary note saved ({} characters).", self.settings.speech.vocabulary_note.chars().count()), Tone::Success);
            self.persist_settings(cx);
            return;
        }
        if trimmed.is_empty() {
            // Enter or Space on an empty line: confirm/finish an active tool, else repeat the last command.
            if self.active_tool.is_some() {
                self.tool_enter(cx);
                self.refresh(cx);
                return;
            }
            if let Some(last) = self.last_command.clone() {
                self.echo(format!("> {last}"), Tone::Command);
                self.execute_command_line(&last, cx);
            } else {
                self.echo("Type HELP to see commands and aliases.", Tone::Normal);
            }
            self.refresh(cx);
            return;
        }
        if self.active_tool.is_some() {
            self.on_tool_input(&raw, cx);
            self.refresh(cx);
            return;
        }
        self.echo(format!("> {}", raw.trim()), Tone::Command);
        self.last_command = Some(raw.trim().to_string());
        self.execute_command_line(&raw, cx);
        self.refresh(cx);
    }

    fn on_cancel(&mut self, cx: &mut Context<Self>) {
        if self.pending_confirm.is_some() {
            self.cancel_pending(cx);
            return;
        }
        if self.prefs_vocab_edit {
            self.prefs_vocab_edit = false;
            self.echo("PREFERENCES: vocabulary note edit cancelled — saved note kept.", Tone::Normal);
            self.refresh(cx);
            return;
        }
        if self.preferences_open {
            self.close_preferences(cx);
            return;
        }
        if self.kb_focus.take().is_some() {
            self.echo("Keyboard focus: returned to the command line.", Tone::Normal);
            self.refresh(cx);
            return;
        }
        if self.cycle_picker.take().is_some() {
            self.echo("Selection cycling closed.", Tone::Normal);
        } else if self.active_tool.is_some() {
            self.cancel_tool("cancelled", cx);
        } else if self.marquee.take().is_some() {
            self.echo("Selection cancelled.", Tone::Normal);
        } else if !self.selection.is_empty() {
            self.selection.clear();
            self.echo("SELECT: cleared.", Tone::Normal);
        } else if self.register_popup {
            self.register_popup = false;
        } else if self.history_open {
            self.history_open = false;
        } else {
            self.echo("Nothing to cancel.", Tone::Normal);
        }
        self.refresh(cx);
    }

    fn cancel_tool(&mut self, why: &str, cx: &mut Context<Self>) {
        let name = self.active_tool.as_ref().map(tool_name).unwrap_or("Command");
        self.active_tool = None;
        self.snapped = None;
        self.polar_guide = None;
        self.tracking_guides.clear();
        self.tracking_points.clear();
        self.marquee = None;
        self.pan_drag = None;
        self.echo(format!("{name}: {why}."), Tone::Normal);
        self.refresh(cx);
    }

    // -------------------------------------------------------------- commits ----

    /// Run a chain of commands atomically, snapshot for undo, reload the display model.
    /// Returns the affected ids on success; reports failures into the Error Inbox.
    fn apply_edit(
        &mut self,
        base_name: &str,
        cmds: Vec<(String, Value)>,
        selection_after: Option<Vec<String>>,
        success_template: &str,
    ) -> Option<Vec<String>> {
        if cmds.is_empty() {
            return None;
        }
        let outcome = match self.core.exec_chain(&self.work_plan, &cmds) {
            Ok(o) => o,
            Err(msg) => {
                let affected = self.selection.clone();
                self.report_error(base_name, msg, affected);
                return None;
            }
        };
        let snapshot = Snapshot {
            name: base_name.to_string(),
            bytes: self.working_bytes.clone(),
            plan: self.plan.clone(),
            report: self.report.clone(),
            selection: self.selection.clone(),
            current_layer: self.current_layer.clone(),
        };
        if let Err(e) = self.swap_working(outcome.bytes.clone()) {
            self.report_error(base_name, e, vec![]);
            return None;
        }
        let reloaded = match self.load_working() {
            Ok(x) => x,
            Err(e) => {
                // Roll back to the snapshot bytes so the working plan never drifts from the model.
                if let Ok(()) = self.swap_working(snapshot.bytes.clone()) {
                    // restored working_bytes + dirty baseline
                } else {
                    self.working_bytes = snapshot.bytes.clone();
                    self.dirty = self.working_bytes != self.clean_bytes;
                }
                self.report_error(base_name, format!("reload after edit failed: {e}"), vec![]);
                return None;
            }
        };
        let affected = outcome.affected_ids.clone();
        let mut snapshot = snapshot;
        if !affected.is_empty() {
            snapshot.name = format!("{base_name} {}", affected.join(", "));
        }
        self.undo_stack.push(snapshot);
        self.redo_stack.clear();
        self.plan = Arc::new(reloaded.0);
        self.report = reloaded.1;
        self.dirty = self.working_bytes != self.clean_bytes;
        self.hover = None;
        let selected = selection_after.unwrap_or_else(|| affected.clone());
        // Only keep ids that still exist; an edit may remove the active sheet.
        self.selection = selected.into_iter().filter(|id| self.plan.entity(id).is_some()).collect();
        self.clamp_active_space();
        self.filter_selection_to_active();
        for w in outcome.warnings {
            self.push_inbox(Severity::Warning, base_name, w, vec![]);
        }
        let detail = if affected.is_empty() { "done".to_string() } else { affected.join(", ") };
        let line = success_template.replace("{ids}", &detail);
        self.echo(line, Tone::Success);
        Some(affected)
    }

    fn restore_current_layer(&mut self) {
        if self.plan.layer(&self.current_layer).is_some() {
            return;
        }
        self.current_layer = if self.plan.layer("0").is_some() {
            "0".into()
        } else {
            self.plan.layers.first().map(|l| l.name.clone()).unwrap_or_else(|| "0".into())
        };
    }

    fn do_undo(&mut self, cx: &mut Context<Self>) {
        if self.home {
            self.home_refuse_plan("UNDO", cx);
            return;
        }
        if self.pending_blocks("undoing", cx) {
            return;
        }
        let Some(prev) = self.undo_stack.pop() else {
            self.echo("UNDO: nothing to undo.", Tone::Normal);
            self.refresh(cx);
            return;
        };
        let cur = Snapshot {
            name: prev.name.clone(),
            bytes: self.working_bytes.clone(),
            plan: self.plan.clone(),
            report: self.report.clone(),
            selection: self.selection.clone(),
            current_layer: self.current_layer.clone(),
        };
        match self.swap_working(prev.bytes.clone()) {
            Ok(()) => {
                self.redo_stack.push(cur);
                self.plan = prev.plan;
                self.report = prev.report;
                self.selection = prev.selection;
                self.current_layer = prev.current_layer;
                self.restore_current_layer();
                self.active_tool = None;
                self.hover = None;
                self.clamp_active_space();
                self.filter_selection_to_active();
                self.echo(format!("UNDO: {} undone.", prev.name), Tone::Info);
            }
            Err(e) => {
                self.undo_stack.push(prev);
                self.report_error("UNDO", e, vec![]);
            }
        }
        self.refresh(cx);
    }

    fn do_redo(&mut self, cx: &mut Context<Self>) {
        if self.home {
            self.home_refuse_plan("REDO", cx);
            return;
        }
        if self.pending_blocks("redoing", cx) {
            return;
        }
        let Some(next) = self.redo_stack.pop() else {
            self.echo("REDO: nothing to redo.", Tone::Normal);
            self.refresh(cx);
            return;
        };
        let cur = Snapshot {
            name: next.name.clone(),
            bytes: self.working_bytes.clone(),
            plan: self.plan.clone(),
            report: self.report.clone(),
            selection: self.selection.clone(),
            current_layer: self.current_layer.clone(),
        };
        match self.swap_working(next.bytes.clone()) {
            Ok(()) => {
                self.undo_stack.push(cur);
                self.plan = next.plan;
                self.report = next.report;
                self.selection = next.selection;
                self.current_layer = next.current_layer;
                self.restore_current_layer();
                self.active_tool = None;
                self.hover = None;
                self.clamp_active_space();
                self.filter_selection_to_active();
                self.echo(format!("REDO: {}.", next.name), Tone::Info);
            }
            Err(e) => {
                self.redo_stack.push(next);
                self.report_error("REDO", e, vec![]);
            }
        }
        self.refresh(cx);
    }

    fn save_to(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.home {
            self.home_refuse_plan("SAVE", cx);
            return;
        }
        if let Some(src) = &self.example_source {
            let same = src == path
                || match (fs::canonicalize(src), fs::canonicalize(path)) {
                    (Ok(a), Ok(b)) => a == b,
                    _ => false,
                };
            if same {
                self.report_error(
                    "SAVE",
                    format!(
                        "refusing to overwrite the shipped example {} — save the working copy to a different path (Save As)",
                        src.display()
                    ),
                    vec![],
                );
                self.refresh(cx);
                return;
            }
        }
        let bytes = self.working_bytes.clone();
        // Guard: never write 0 bytes or unvalidated bytes over an existing destination.
        if bytes.len() < 4 || &bytes[..4] != b"SCMB" {
            self.report_error(
                "SAVE",
                format!(
                    "cannot save: no valid working plan is loaded ({} bytes) — nothing was written; {} left intact",
                    bytes.len(),
                    path.display()
                ),
                vec![],
            );
            self.refresh(cx);
            return;
        }
        // Validate the exact bytes that would be written, using the core on a temp candidate.
        let _ = self.core.ensure_work_dir();
        let candidate = self.core.work_dir.join(format!("save-validate-{}.scarpa", temp_counter()));
        let validation: Result<(), String> = (|| {
            fs::write(&candidate, &bytes).map_err(|e| format!("cannot stage save validation: {e}"))?;
            self.validate_plan_at(&candidate).map(|_| ())
        })();
        let _ = fs::remove_file(&candidate);
        if let Err(e) = validation {
            self.report_error(
                "SAVE",
                format!("cannot save: working plan failed validation ({e}) — nothing was written; {} left intact", path.display()),
                vec![],
            );
            self.refresh(cx);
            return;
        }
        match atomic_write_bytes(path, &bytes) {
            Ok(()) => {
                self.doc_path = Some(path.to_path_buf());
                self.doc_title = None;
                self.example_source = None;
                self.clean_bytes = bytes;
                self.dirty = false;
                self.record_recent_path(path);
                self.echo(format!("SAVE: {} ({} bytes, validated + atomic replace)", path.display(), self.clean_bytes.len()), Tone::Success);
            }
            Err(e) => {
                // Failure leaves the existing destination untouched and the plan dirty.
                self.report_error("SAVE", e, vec![]);
            }
        }
        self.refresh(cx);
    }

    fn plot_to_svg(&mut self, out_arg: Option<&str>, paper: Option<&str>, cx: &mut Context<Self>) {
        if self.home {
            self.home_refuse_plan("PLOT", cx);
            return;
        }
        let out: PathBuf = if let Some(p) = out_arg {
            PathBuf::from(p.trim().trim_matches('"'))
        } else if let Some(doc) = &self.doc_path {
            let stem = doc.file_stem().and_then(|s| s.to_str()).unwrap_or("plan");
            let dir = doc.parent().map(|p| p.to_path_buf()).unwrap_or_default();
            dir.join(format!("{stem}-plot.svg"))
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| self.core.work_dir.clone())
                .join(format!("{}-plot.svg", sanitize_stem(&self.plan.name)))
        };
        if out.is_dir() {
            self.report_error("PLOT", format!("cannot write {}: destination is a directory", out.display()), vec![]);
            self.refresh(cx);
            return;
        }
        // Render into a unique sibling temp ending in .svg, then atomically replace the target.
        let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let stem = out.file_stem().and_then(|s| s.to_str()).unwrap_or("plan");
        let tmp = parent.join(format!(".{stem}.plot-{}-{}.svg", std::process::id(), temp_counter()));
        let mut args = vec![
            "render".to_string(),
            self.work_plan.to_string_lossy().to_string(),
            tmp.to_string_lossy().to_string(),
        ];
        // On a sheet tab plot that composed sheet; on Model tab use scarpa-loop's default
        // (first sheet: the migrated default page for legacy plans).
        if let Some(id) = self.active_sheet_id() {
            args.push("--sheet".into());
            args.push(id);
        }
        if let Some(p) = paper {
            args.push("--paper".into());
            args.push(p.to_string());
        }
        match self.core.run(&args) {
            Ok((true, _, stderr)) => {
                let staged = fs::read(&tmp);
                let _ = fs::remove_file(&tmp);
                match staged {
                    Ok(bytes) => match atomic_write_bytes(&out, &bytes) {
                        Ok(()) => {
                            if !stderr.trim().is_empty() {
                                self.push_inbox(Severity::Warning, "PLOT", format!("render stderr: {}", strip_error_prefix(&stderr)), vec![]);
                            }
                            self.echo(format!("PLOT: SVG written atomically to {}", out.display()), Tone::Success);
                        }
                        Err(e) => self.report_error("PLOT", e, vec![]),
                    },
                    Err(e) => self.report_error("PLOT", format!("cannot read staged SVG: {e}"), vec![]),
                }
            }
            Ok((false, _, stderr)) => {
                let _ = fs::remove_file(&tmp);
                self.report_error("PLOT", strip_error_prefix(&stderr), vec![]);
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                self.report_error("PLOT", e, vec![]);
            }
        }
        self.refresh(cx);
    }

    // ------------------------------------------------------------ tools state ----

    fn start_tool(&mut self, token: &str) {
        let Some(spec) = commands::resolve(token) else {
            self.report_error("command line", format!("unknown command '{token}'"), vec![]);
            return;
        };
        let tool = match spec.name {
            "LINE" => ActiveTool::Line { base: None },
            "PLINE" => ActiveTool::Pline { pts: Vec::new() },
            "ARC" => ActiveTool::Arc { mode: ArcMode::ThreePoint, pts: Vec::new() },
            "CIRCLE" => ActiveTool::Circle { center: None },
            "ELLIPSE" => ActiveTool::Ellipse { center: None, major: None },
            "SPLINE" => ActiveTool::Spline { pts: Vec::new() },
            "RECTANG" => ActiveTool::Rect { first: None },
            "TEXT" => ActiveTool::Text { pos: None, height: None },
            "MOVE" => {
                if self.selection.is_empty() {
                    ActiveTool::SelectForModify { kind: ModifyKind::Move }
                } else {
                    ActiveTool::Move { base: None }
                }
            }
            "COPY" => {
                if self.selection.is_empty() {
                    ActiveTool::SelectForModify { kind: ModifyKind::Copy }
                } else {
                    ActiveTool::Copy { base: None }
                }
            }
            "ROTATE" => {
                if self.selection.is_empty() {
                    ActiveTool::SelectForModify { kind: ModifyKind::Rotate }
                } else {
                    ActiveTool::Rotate { base: None }
                }
            }
            "ERASE" => ActiveTool::ErasePick,
            "TRIM" => ActiveTool::Trim { cutter: None },
            "EXTEND" => ActiveTool::Extend { boundary: None },
            "OFFSET" => ActiveTool::Offset { distance: None, target: None },
            "PAN" => ActiveTool::Pan,
            other => {
                self.report_error("command line", format!("{other} is not an interactive tool — type it on the command line"), vec![]);
                return;
            }
        };
        self.active_tool = Some(tool);
        self.cycle_picker = None;
        self.marquee = None;
        self.snapped = None;
        self.polar_guide = None;
        self.tracking_guides.clear();
        self.tracking_points.clear();
    }

    fn tool_needs_point(&self) -> bool {
        match &self.active_tool {
            Some(ActiveTool::Line { .. })
            | Some(ActiveTool::Pline { .. })
            | Some(ActiveTool::Arc { .. })
            | Some(ActiveTool::Circle { .. })
            | Some(ActiveTool::Ellipse { .. })
            | Some(ActiveTool::Spline { .. })
            | Some(ActiveTool::Rect { .. })
            | Some(ActiveTool::Move { .. })
            | Some(ActiveTool::Copy { .. })
            | Some(ActiveTool::Rotate { .. }) => true,
            Some(ActiveTool::Text { pos: None, .. }) => true,
            Some(ActiveTool::Offset { target: Some(_), .. }) => true,
            _ => false,
        }
    }

    fn tool_base(&self) -> Option<Pt> {
        match &self.active_tool {
            Some(ActiveTool::Line { base }) => *base,
            Some(ActiveTool::Pline { pts }) => pts.last().copied(),
            Some(ActiveTool::Arc { pts, .. }) => pts.last().copied(),
            Some(ActiveTool::Circle { center }) => *center,
            Some(ActiveTool::Ellipse { center, .. }) => *center,
            Some(ActiveTool::Spline { pts }) => pts.last().copied(),
            Some(ActiveTool::Rect { first }) => *first,
            Some(ActiveTool::Text { pos, .. }) => *pos,
            Some(ActiveTool::Move { base }) | Some(ActiveTool::Copy { base }) | Some(ActiveTool::Rotate { base }) => *base,
            _ => None,
        }
    }

    fn tool_prompt(&self) -> String {
        if self.home {
            return "Start ▸ NEW, OPEN <path>, or pick an example · Command:".into();
        }
        match &self.active_tool {
            None => "Command:".into(),
            Some(ActiveTool::Line { base: None }) => "LINE ▸ First point [0.000,0.000]:".into(),
            Some(ActiveTool::Line { base: Some(_) }) => "LINE ▸ Next point [Enter finishes]:".into(),
            Some(ActiveTool::Pline { pts }) if pts.is_empty() => "PLINE ▸ Start point [0.000,0.000]:".into(),
            Some(ActiveTool::Pline { .. }) => "PLINE ▸ Next point [Enter finishes · C closes]:".into(),
            Some(ActiveTool::Arc { mode: ArcMode::ThreePoint, pts }) if pts.is_empty() => {
                "ARC ▸ Start point [0.000,0.000] · C for centre-start-end:".into()
            }
            Some(ActiveTool::Arc { mode: ArcMode::ThreePoint, pts }) if pts.len() == 1 => {
                "ARC ▸ Second point on arc [use cursor]:".into()
            }
            Some(ActiveTool::Arc { mode: ArcMode::ThreePoint, .. }) => "ARC ▸ End point [use cursor]:".into(),
            Some(ActiveTool::Arc { mode: ArcMode::CenterStartEnd, pts }) if pts.is_empty() => {
                "ARC ▸ Centre point [0.000,0.000]:".into()
            }
            Some(ActiveTool::Arc { mode: ArcMode::CenterStartEnd, pts }) if pts.len() == 1 => {
                "ARC ▸ Start point [use cursor]:".into()
            }
            Some(ActiveTool::Arc { mode: ArcMode::CenterStartEnd, .. }) => "ARC ▸ End point (CCW) [use cursor]:".into(),
            Some(ActiveTool::Circle { center: None }) => "CIRCLE ▸ Centre point [0.000,0.000]:".into(),
            Some(ActiveTool::Circle { center: Some(_) }) => "CIRCLE ▸ Radius [type a number or pick]:".into(),
            Some(ActiveTool::Ellipse { center: None, .. }) => "ELLIPSE ▸ Centre point [0.000,0.000]:".into(),
            Some(ActiveTool::Ellipse { center: Some(_), major: None }) => {
                "ELLIPSE ▸ End of major axis [use cursor]:".into()
            }
            Some(ActiveTool::Ellipse { major: Some(_), .. }) => "ELLIPSE ▸ Distance to minor axis [use cursor]:".into(),
            Some(ActiveTool::Spline { pts }) if pts.is_empty() => "SPLINE ▸ First control point [0.000,0.000]:".into(),
            Some(ActiveTool::Spline { pts }) if pts.len() == 1 => "SPLINE ▸ Next control point [use cursor]:".into(),
            Some(ActiveTool::Spline { .. }) => "SPLINE ▸ Next control point [Enter finishes]:".into(),
            Some(ActiveTool::Rect { first: None }) => "RECTANG ▸ First corner [0.000,0.000]:".into(),
            Some(ActiveTool::Rect { first: Some(_) }) => "RECTANG ▸ Opposite corner [use cursor]:".into(),
            Some(ActiveTool::Text { pos: None, .. }) => "TEXT ▸ Insertion point [0.000,0.000]:".into(),
            Some(ActiveTool::Text { height: None, .. }) => {
                format!("TEXT ▸ Height [{DEFAULT_TEXT_HEIGHT_MM:.3}] mm:")
            }
            Some(ActiveTool::Text { .. }) => "TEXT ▸ Text string [type and Enter]:".into(),
            Some(ActiveTool::Move { base: None }) => "MOVE ▸ Base point [use cursor]:".into(),
            Some(ActiveTool::Move { base: Some(_) }) => "MOVE ▸ Second point [@dx,dy or pick]:".into(),
            Some(ActiveTool::Copy { base: None }) => "COPY ▸ Base point [use cursor]:".into(),
            Some(ActiveTool::Copy { base: Some(_) }) => "COPY ▸ Second point [@dx,dy or pick]:".into(),
            Some(ActiveTool::Rotate { base: None }) => "ROTATE ▸ Base point [use cursor]:".into(),
            Some(ActiveTool::Rotate { base: Some(_) }) => "ROTATE ▸ Rotation angle [0.000°]:".into(),
            Some(ActiveTool::ErasePick) => "ERASE ▸ Pick object to erase [click or id]:".into(),
            Some(ActiveTool::Trim { cutter: None }) => "TRIM ▸ Pick cutting edge [click or id]:".into(),
            Some(ActiveTool::Trim { cutter: Some(_) }) => "TRIM ▸ Pick object to trim [click or id]:".into(),
            Some(ActiveTool::Extend { boundary: None }) => "EXTEND ▸ Pick boundary edge [click or id]:".into(),
            Some(ActiveTool::Extend { boundary: Some(_) }) => "EXTEND ▸ Pick object to extend [click or id]:".into(),
            Some(ActiveTool::Offset { distance: None, .. }) => {
                format!("OFFSET ▸ Distance [{DEFAULT_OFFSET_MM:.3}] mm:")
            }
            Some(ActiveTool::Offset { target: None, .. }) => "OFFSET ▸ Select object to offset [click or id]:".into(),
            Some(ActiveTool::Offset { target: Some(_), .. }) => "OFFSET ▸ Click side to offset [Left/Right]:".into(),
            Some(ActiveTool::Pan) => "PAN ▸ Drag to pan · Esc exits:".into(),
            Some(ActiveTool::SelectForModify { kind }) => {
                format!("{} ▸ Select objects, then Enter [{} selected]:", modify_name(*kind), self.selection.len())
            }
        }
    }

    fn current_cursor(&self) -> Option<Pt> {
        self.pointer_world
    }

    fn on_tool_input(&mut self, raw: &str, cx: &mut Context<Self>) {
        let Some(tool) = self.active_tool.clone() else { return };
        let input = raw.trim();
        if input.is_empty() {
            return;
        }
        let base = self.tool_base();
        let cursor = self.current_cursor();
        let parse_pt = |s: &str| parse_point_input(s, base, cursor);
        match tool {
            ActiveTool::Text { pos: Some(p), height: None } => {
                match input.parse::<f64>() {
                    Ok(h) if h.is_finite() && h > 0.0 && mm_to_um(h) > 0 => {
                        self.active_tool = Some(ActiveTool::Text { pos: Some(p), height: Some(h) });
                    }
                    Ok(_) => self.report_error("TEXT", "text height must be a positive number of millimetres", vec![]),
                    Err(_) => self.report_error("TEXT", format!("'{input}' is not a height — type a positive number"), vec![]),
                }
                return;
            }
            ActiveTool::Text { pos: Some(p), height: Some(h) } => {
                let text = raw.trim().to_string();
                let height_um = mm_to_um(h);
                if text.is_empty() || height_um <= 0 {
                    self.report_error("TEXT", "text string is empty", vec![]);
                    return;
                }
                let cmds = vec![(
                    "drawing.text.create".into(),
                    self.draw_args(json!({"layer": self.current_layer, "position_um": [mm_to_um(p.x), mm_to_um(p.y)], "height_um": height_um, "rotation_mdeg": 0, "text": text})),
                )];
                if self.apply_edit("TEXT", cmds, None, "TEXT: {ids} added").is_some() {
                    self.active_tool = None;
                }
                return;
            }
            ActiveTool::Circle { center: Some(c) } => {
                // A bare positive number is the radius; anything with a comma/polar is a point.
                if !input.contains(',') && !input.contains('<') && !input.starts_with('@') {
                    if let Ok(r) = input.parse::<f64>() {
                        self.commit_circle(c, r);
                        return;
                    }
                }
                match parse_pt(input) {
                    Ok(p) => self.tool_accept_point(p, cx),
                    Err(e) => self.report_error("CIRCLE", e, vec![]),
                }
                return;
            }
            ActiveTool::Ellipse { center: Some(c), major: Some(m) } => {
                if !input.contains(',') && !input.contains('<') && !input.starts_with('@') {
                    if let Ok(b) = input.parse::<f64>() {
                        self.commit_ellipse(c, m, Some(b));
                        return;
                    }
                }
                match parse_pt(input) {
                    Ok(p) => self.tool_accept_point(p, cx),
                    Err(e) => self.report_error("ELLIPSE", e, vec![]),
                }
                return;
            }
            ActiveTool::Rotate { base: Some(b) } => {
                if !input.contains(',') && !input.contains('<') {
                    if let Ok(deg) = input.parse::<f64>() {
                        if deg.is_finite() {
                            self.commit_rotation(b, deg);
                            return;
                        }
                    }
                }
                match parse_pt(input) {
                    Ok(p) => self.commit_rotation(b, p.sub(b).angle_deg()),
                    Err(e) => self.report_error("ROTATE", e, vec![]),
                }
                return;
            }
            ActiveTool::Offset { distance: None, target } => {
                match input.parse::<f64>() {
                    Ok(d) if d.is_finite() && d > 0.0 && mm_to_um(d) > 0 => {
                        self.active_tool = Some(ActiveTool::Offset { distance: Some(d), target });
                    }
                    Ok(_) => self.report_error("OFFSET", "offset distance must be a positive number of millimetres", vec![]),
                    Err(_) => self.report_error("OFFSET", format!("'{input}' is not a distance — type a positive number in mm"), vec![]),
                }
                return;
            }
            ActiveTool::Offset { distance: Some(d), target: Some(id) } => {
                let side = match input.to_ascii_lowercase().as_str() {
                    "l" | "left" => Some("left"),
                    "r" | "right" => Some("right"),
                    _ => {
                        // A typed point also picks a side.
                        match parse_point_input(input, None, None) {
                            Ok(p) => self.offset_side_for(&id, p).map(|s| if s == "left" { "left" } else { "right" }),
                            Err(_) => None,
                        }
                    }
                };
                match side {
                    Some(s) => self.commit_offset(&id, d, s),
                    None => self.report_error("OFFSET", "type L (left) or R (right), or pick a side point", vec![]),
                }
                return;
            }
            ActiveTool::Offset { distance, target: None } => {
                self.tool_pick_named(input, cx);
                return;
            }
            ActiveTool::ErasePick => {
                self.tool_pick_named(input, cx);
                return;
            }
            ActiveTool::Trim { cutter } | ActiveTool::Extend { boundary: cutter } => {
                let _ = cutter;
                self.tool_pick_named(input, cx);
                return;
            }
            ActiveTool::Pan => {
                self.echo("PAN: drag with the left or middle button — Esc exits.", Tone::Normal);
                return;
            }
            ActiveTool::SelectForModify { .. } => {
                // Typed selectors work while selecting objects for a modify command.
                match self.plan.select_by(input) {
                    Ok(ids) => {
                        for id in ids {
                            if !self.selection.contains(&id) {
                                self.selection.push(id);
                            }
                        }
                        self.echo(format!("SELECT: {} object(s) selected — Enter confirms", self.selection.len()), Tone::Info);
                    }
                    Err(e) => self.report_error("SELECT", e, vec![]),
                }
                return;
            }
            ActiveTool::Pline { pts } => {
                if input.eq_ignore_ascii_case("C") || input.eq_ignore_ascii_case("CLOSE") {
                    self.finish_pline(pts, true);
                    return;
                }
                match parse_pt(input) {
                    Ok(p) => self.tool_accept_point(p, cx),
                    Err(e) => self.report_error("PLINE", e, vec![]),
                }
                return;
            }
            ActiveTool::Spline { pts } => {
                if input.eq_ignore_ascii_case("C") || input.eq_ignore_ascii_case("CLOSE") {
                    self.finish_spline(pts, true);
                    return;
                }
                match parse_pt(input) {
                    Ok(p) => self.tool_accept_point(p, cx),
                    Err(e) => self.report_error("SPLINE", e, vec![]),
                }
                return;
            }
            ActiveTool::Arc { mode, pts } => {
                if pts.is_empty() && (input.eq_ignore_ascii_case("C") || input.eq_ignore_ascii_case("CE") || input.eq_ignore_ascii_case("CENTER")) {
                    self.active_tool = Some(ActiveTool::Arc { mode: ArcMode::CenterStartEnd, pts: Vec::new() });
                    return;
                }
                match parse_pt(input) {
                    Ok(p) => {
                        self.active_tool = Some(ActiveTool::Arc { mode, pts });
                        self.tool_accept_point(p, cx);
                    }
                    Err(e) => self.report_error("ARC", e, vec![]),
                }
                return;
            }
            _ => {}
        }
        // Tools that take a generic point.
        match parse_pt(input) {
            Ok(p) => self.tool_accept_point(p, cx),
            Err(e) => {
                let name = self.active_tool.as_ref().map(tool_name).unwrap_or("Command");
                self.report_error(name, e, vec![]);
            }
        }
    }

    fn offset_side_for(&self, id: &str, p: Pt) -> Option<&'static str> {
        let e = self.plan.entity(id)?;
        match &e.shape {
            Shape::Line { a, b } => {
                let ab = b.sub(*a);
                let ap = p.sub(*a);
                let cross = ab.x * ap.y - ab.y * ap.x;
                Some(if cross >= 0.0 { "left" } else { "right" })
            }
            Shape::Circle { center, radius } | Shape::Arc { center, radius, .. } => {
                Some(if p.distance(*center) >= *radius { "left" } else { "right" })
            }
            Shape::Polyline { pts, closed, .. } => {
                let _ = closed;
                let mut best = (f64::INFINITY, "left");
                for w in pts.windows(2) {
                    let ab = w[1].sub(w[0]);
                    let ap = p.sub(w[0]);
                    let len = ab.len();
                    if len < 1e-12 {
                        continue;
                    }
                    let t = ((ap.x * ab.x + ap.y * ab.y) / (len * len)).clamp(0.0, 1.0);
                    let q = w[0].add(ab.scale(t));
                    let d = p.distance(q);
                    if d < best.0 {
                        let cross = ab.x * ap.y - ab.y * ap.x;
                        best = (d, if cross >= 0.0 { "left" } else { "right" });
                    }
                }
                Some(best.1)
            }
            _ => None,
        }
    }

    fn tool_enter(&mut self, cx: &mut Context<Self>) {
        let Some(tool) = self.active_tool.clone() else { return };
        let cursor = self.current_cursor();
        let default_first = || cursor.unwrap_or(Pt::new(0.0, 0.0));
        match tool {
            ActiveTool::Line { .. } => {
                self.active_tool = None;
                self.echo("LINE: finished.", Tone::Normal);
            }
            ActiveTool::Pline { pts } => {
                if pts.len() >= 2 {
                    self.finish_pline(pts, false);
                } else {
                    self.report_error("PLINE", "a polyline needs at least two points — cancelled", vec![]);
                    self.active_tool = None;
                }
            }
            ActiveTool::Spline { pts } => {
                if pts.len() >= 2 {
                    self.finish_spline(pts, false);
                } else {
                    self.report_error("SPLINE", "a spline needs at least two control points — cancelled", vec![]);
                    self.active_tool = None;
                }
            }
            ActiveTool::Arc { mode, pts } => {
                if pts.is_empty() {
                    self.active_tool = Some(ActiveTool::Arc { mode, pts: Vec::new() });
                    self.tool_accept_point(default_first(), cx);
                } else {
                    let last = *pts.last().unwrap();
                    self.active_tool = Some(ActiveTool::Arc { mode, pts });
                    self.tool_accept_point(cursor.unwrap_or(last), cx);
                }
            }
            ActiveTool::Circle { center } => {
                if center.is_none() {
                    self.tool_accept_point(default_first(), cx);
                } else if let Some(c) = center {
                    self.tool_accept_point(cursor.unwrap_or(c), cx);
                }
            }
            ActiveTool::Ellipse { center, major } => {
                if center.is_none() {
                    self.tool_accept_point(default_first(), cx);
                } else if let Some(p) = cursor.or_else(|| self.plan.selection_bounds_in(self.active_space, &self.selection).map(|(a, b)| a.lerp(b, 0.25))) {
                    self.active_tool = Some(ActiveTool::Ellipse { center, major });
                    self.tool_accept_point(p, cx);
                }
            }
            ActiveTool::Rect { first } => {
                if first.is_none() {
                    self.tool_accept_point(default_first(), cx);
                } else if let Some(p) = cursor {
                    self.tool_accept_point(p, cx);
                }
            }
            ActiveTool::Text { pos: None, .. } => {
                self.tool_accept_point(default_first(), cx);
                if let Some(ActiveTool::Text { pos: Some(_), height: None }) = &self.active_tool {
                    self.active_tool = Some(ActiveTool::Text { pos: match &self.active_tool { Some(ActiveTool::Text { pos, .. }) => *pos, _ => None }, height: Some(DEFAULT_TEXT_HEIGHT_MM) });
                }
            }
            ActiveTool::Text { pos: Some(p), height: None } => {
                self.active_tool = Some(ActiveTool::Text { pos: Some(p), height: Some(DEFAULT_TEXT_HEIGHT_MM) });
                self.echo(format!("TEXT: height {DEFAULT_TEXT_HEIGHT_MM:.3} mm — type the string and press Enter"), Tone::Info);
            }
            ActiveTool::Text { pos: Some(_), height: Some(_) } => {
                self.echo("TEXT: type the text string and press Enter (Esc cancels).", Tone::Normal);
            }
            ActiveTool::Move { base: None } | ActiveTool::Copy { base: None } | ActiveTool::Rotate { base: None } => {
                if let Some(p) = cursor {
                    self.tool_accept_point(p, cx);
                }
            }
            ActiveTool::Move { base: Some(_) } | ActiveTool::Copy { base: Some(_) } => {
                self.echo("MOVE: pick a second point or type @dx,dy — Esc cancels.", Tone::Normal);
            }
            ActiveTool::Rotate { base: Some(_) } => {
                self.echo("ROTATE: type an angle in degrees or pick a direction point.", Tone::Normal);
            }
            ActiveTool::Offset { distance: None, target } => {
                self.active_tool = Some(ActiveTool::Offset { distance: Some(DEFAULT_OFFSET_MM), target });
                self.echo(format!("OFFSET: distance {DEFAULT_OFFSET_MM:.3} mm"), Tone::Info);
            }
            ActiveTool::SelectForModify { kind } => {
                if self.selection.is_empty() {
                    self.active_tool = None;
                    self.echo(format!("{}: no objects selected — cancelled.", modify_name(kind)), Tone::Normal);
                } else {
                    self.active_tool = Some(match kind {
                        ModifyKind::Move => ActiveTool::Move { base: None },
                        ModifyKind::Copy => ActiveTool::Copy { base: None },
                        ModifyKind::Rotate => ActiveTool::Rotate { base: None },
                    });
                    self.echo(format!("{}: {} object(s) selected — pick the base point.", modify_name(kind), self.selection.len()), Tone::Info);
                }
            }
            ActiveTool::Offset { target: Some(_), .. } => {
                self.echo("OFFSET: click the side to offset to, or type L (left) / R (right).", Tone::Normal);
            }
            ActiveTool::ErasePick | ActiveTool::Trim { .. } | ActiveTool::Extend { .. } | ActiveTool::Offset { target: None, .. } | ActiveTool::Pan => {
                self.cancel_tool("cancelled", cx);
            }
        }
    }

    fn tool_pick_named(&mut self, token: &str, cx: &mut Context<Self>) {
        let id = token.trim();
        if self.plan.entity(id).is_none() {
            let name = self.active_tool.as_ref().map(tool_name).unwrap_or("Command");
            self.report_error(name, format!("no entity '{id}' in this plan"), vec![]);
            return;
        }
        let pick = self.current_cursor().or_else(|| self.plan.entity(id).and_then(|e| flatten_entity(e).first().copied())).unwrap_or_default();
        self.tool_pick_entity(id.to_string(), pick, cx);
    }

    fn tool_pick_entity(&mut self, id: String, pick_pt: Pt, cx: &mut Context<Self>) {
        let Some(tool) = self.active_tool.clone() else {
            self.selection = vec![id];
            self.refresh(cx);
            return;
        };
        match tool {
            ActiveTool::ErasePick => {
                let cmds = vec![("drawing.erase".into(), json!({"id": id}))];
                let sel_after: Vec<String> = self.selection.iter().filter(|s| **s != id).cloned().collect();
                if self.apply_edit("ERASE", cmds, Some(sel_after), "ERASE: {ids} erased").is_some() {
                    self.active_tool = None;
                }
            }
            ActiveTool::Trim { cutter: None } => {
                if self.plan.entity(&id).is_none() {
                    self.report_error("TRIM", format!("no entity '{id}'"), vec![]);
                    return;
                }
                self.active_tool = Some(ActiveTool::Trim { cutter: Some(id.clone()) });
                self.echo(format!("TRIM: cutting edge {id} — pick the object to trim"), Tone::Info);
            }
            ActiveTool::Trim { cutter: Some(c) } => {
                let cmds = vec![(
                    "drawing.trim".into(),
                    json!({"target_id": id, "cutter_id": c, "pick_um": [mm_to_um(pick_pt.x), mm_to_um(pick_pt.y)]}),
                )];
                if self.apply_edit("TRIM", cmds, None, "TRIM: {ids}").is_some() {
                    self.active_tool = None;
                }
            }
            ActiveTool::Extend { boundary: None } => {
                if self.plan.layer(&self.plan.entity(&id).map(|e| e.layer.clone()).unwrap_or_default()).map(|l| l.locked).unwrap_or(false) {
                    // still allow boundary pick on locked layer? keep simple: allow
                }
                self.active_tool = Some(ActiveTool::Extend { boundary: Some(id.clone()) });
                self.echo(format!("EXTEND: boundary edge {id} — pick the line to extend near the end to move"), Tone::Info);
            }
            ActiveTool::Extend { boundary: Some(b) } => {
                let cmds = vec![(
                    "drawing.extend".into(),
                    json!({"id": id, "boundary_id": b, "pick_um": [mm_to_um(pick_pt.x), mm_to_um(pick_pt.y)]}),
                )];
                if self.apply_edit("EXTEND", cmds, None, "EXTEND: {ids}").is_some() {
                    self.active_tool = None;
                }
            }
            ActiveTool::Offset { distance, target: None } => {
                if self.plan.entity(&id).is_none() {
                    self.report_error("OFFSET", format!("no entity '{id}'"), vec![]);
                    return;
                }
                self.active_tool = Some(ActiveTool::Offset { distance, target: Some(id.clone()) });
                self.echo(format!("OFFSET: {id} — click the side to offset to (or type L / R)"), Tone::Info);
            }
            _ => {}
        }
    }

    fn tool_accept_point(&mut self, pt: Pt, cx: &mut Context<Self>) {
        let Some(tool) = self.active_tool.clone() else { return };
        match tool {
            ActiveTool::Line { base } => match base {
                None => {
                    self.active_tool = Some(ActiveTool::Line { base: Some(pt) });
                }
                Some(b) => {
                    if pt.distance(b) < 1e-6 {
                        self.report_error("LINE", "line has zero length — pick a different point", vec![]);
                        return;
                    }
                    let cmds = vec![(
                        "drawing.line.create".into(),
                        self.draw_args(json!({"layer": self.current_layer, "a_um": [mm_to_um(b.x), mm_to_um(b.y)], "b_um": [mm_to_um(pt.x), mm_to_um(pt.y)]})),
                    )];
                    if self.apply_edit("LINE", cmds, None, "LINE: {ids} added · next point or Enter to finish").is_some() {
                        self.active_tool = Some(ActiveTool::Line { base: Some(pt) });
                    }
                }
            },
            ActiveTool::Pline { mut pts } => {
                if pts.last().map(|p| p.distance(pt) < 1e-6).unwrap_or(false) {
                    self.echo("PLINE: point equals the previous vertex — ignored.", Tone::Normal);
                    return;
                }
                pts.push(pt);
                self.active_tool = Some(ActiveTool::Pline { pts });
            }
            ActiveTool::Arc { mode, mut pts } => {
                pts.push(pt);
                let needed = 3;
                if pts.len() < needed {
                    self.active_tool = Some(ActiveTool::Arc { mode, pts });
                    return;
                }
                match mode {
                    ArcMode::ThreePoint => {
                        let (p1, p2, p3) = (pts[0], pts[1], pts[2]);
                        match arc_from_three_points(p1, p2, p3) {
                            Some((c, r, s, sw)) => self.commit_arc(c, r, s, sw),
                            None => {
                                self.report_error("ARC", "the three points are collinear — no arc; pick the end point again", vec![]);
                                pts.truncate(2);
                                self.active_tool = Some(ActiveTool::Arc { mode, pts });
                            }
                        }
                    }
                    ArcMode::CenterStartEnd => {
                        let (c, st, en) = (pts[0], pts[1], pts[2]);
                        let r = c.distance(st);
                        if r < 1e-6 || c.distance(en) < 1e-6 {
                            self.report_error("ARC", "radius has zero length — pick a different point", vec![]);
                            return;
                        }
                        let start = st.sub(c).angle_deg();
                        let end = en.sub(c).angle_deg();
                        let sweep = norm_deg(end - start);
                        if sweep < 1e-6 {
                            self.report_error("ARC", "the end point lies on the start ray — pick a different end point", vec![]);
                            pts.truncate(2);
                            self.active_tool = Some(ActiveTool::Arc { mode, pts });
                            return;
                        }
                        self.commit_arc(c, r, start, sweep);
                    }
                }
            }
            ActiveTool::Circle { center: None } => {
                self.active_tool = Some(ActiveTool::Circle { center: Some(pt) });
            }
            ActiveTool::Circle { center: Some(c) } => {
                self.commit_circle(c, c.distance(pt));
            }
            ActiveTool::Ellipse { center: None, .. } => {
                self.active_tool = Some(ActiveTool::Ellipse { center: Some(pt), major: None });
            }
            ActiveTool::Ellipse { center: Some(c), major: None } => {
                if c.distance(pt) < 1e-6 {
                    self.report_error("ELLIPSE", "major axis has zero length — pick a different point", vec![]);
                    return;
                }
                self.active_tool = Some(ActiveTool::Ellipse { center: Some(c), major: Some(pt) });
            }
            ActiveTool::Ellipse { center: Some(c), major: Some(m) } => {
                self.commit_ellipse(c, m, Some(c.distance(pt)));
            }
            ActiveTool::Spline { mut pts } => {
                if pts.last().map(|p| p.distance(pt) < 1e-6).unwrap_or(false) {
                    self.echo("SPLINE: point equals the previous control point — ignored.", Tone::Normal);
                    return;
                }
                pts.push(pt);
                self.active_tool = Some(ActiveTool::Spline { pts });
            }
            ActiveTool::Rect { first: None } => {
                self.active_tool = Some(ActiveTool::Rect { first: Some(pt) });
            }
            ActiveTool::Rect { first: Some(a) } => {
                self.commit_rect(a, pt);
            }
            ActiveTool::Text { pos: None, .. } => {
                self.active_tool = Some(ActiveTool::Text { pos: Some(pt), height: None });
            }
            ActiveTool::Text { .. } => {}
            ActiveTool::Move { base } | ActiveTool::Copy { base } => {
                let is_copy = matches!(tool, ActiveTool::Copy { .. });
                match base {
                    None => {
                        self.active_tool = Some(if is_copy { ActiveTool::Copy { base: Some(pt) } } else { ActiveTool::Move { base: Some(pt) } });
                    }
                    Some(b) => self.commit_move_copy(is_copy, b, pt),
                }
            }
            ActiveTool::Rotate { base } => match base {
                None => {
                    self.active_tool = Some(ActiveTool::Rotate { base: Some(pt) });
                }
                Some(b) => self.commit_rotation(b, pt.sub(b).angle_deg()),
            },
            ActiveTool::Offset { distance: Some(d), target: Some(id) } => {
                if let Some(side) = self.offset_side_for(&id, pt) {
                    self.commit_offset(&id, d, side);
                } else {
                    self.report_error("OFFSET", "cannot determine the side for this entity kind", vec![id]);
                }
            }
            _ => {}
        }
    }

    fn finish_pline(&mut self, mut pts: Vec<Pt>, closed: bool) {
        if pts.len() >= 2 && closed && pts.first().map(|f| f.distance(*pts.last().unwrap()) < 1e-9).unwrap_or(false) {
            pts.pop();
        }
        if pts.len() < 2 {
            self.report_error("PLINE", "a polyline needs at least two distinct points — cancelled", vec![]);
            self.active_tool = None;
            return;
        }
        let points_um: Vec<[i64; 2]> = pts.iter().map(|p| [mm_to_um(p.x), mm_to_um(p.y)]).collect();
        let cmds = vec![(
            "drawing.polyline.create".into(),
            self.draw_args(json!({"layer": self.current_layer, "points_um": points_um, "closed": closed})),
        )];
        let msg = if closed { "PLINE: {ids} added (closed polyline)" } else { "PLINE: {ids} added" };
        if self.apply_edit("PLINE", cmds, None, msg).is_some() {
            self.active_tool = None;
        }
    }

    fn finish_spline(&mut self, mut pts: Vec<Pt>, closed: bool) {
        if pts.len() >= 2 && closed && pts.first().map(|f| f.distance(*pts.last().unwrap()) < 1e-9).unwrap_or(false) {
            pts.pop();
        }
        if pts.len() < 2 || (closed && pts.len() < 3) {
            self.report_error("SPLINE", "a closed spline needs at least three control points — cancelled", vec![]);
            self.active_tool = None;
            return;
        }
        let points_um: Vec<[i64; 2]> = pts.iter().map(|p| [mm_to_um(p.x), mm_to_um(p.y)]).collect();
        let degree = (pts.len() - 1).min(3) as i64;
        let cmds = vec![(
            "drawing.spline.create".into(),
            self.draw_args(json!({"layer": self.current_layer, "control_points_um": points_um, "degree": degree, "closed": closed})),
        )];
        if self.apply_edit("SPLINE", cmds, None, "SPLINE: {ids} added").is_some() {
            self.active_tool = None;
        }
    }

    fn commit_arc(&mut self, center: Pt, radius: f64, start_deg: f64, sweep_deg: f64) {
        let r_um = mm_to_um(radius);
        let sw = mdeg_signed(sweep_deg);
        if r_um <= 0 || sw == 0 {
            self.report_error("ARC", "arc radius and sweep must be non-zero", vec![]);
            return;
        }
        let cmds = vec![(
            "drawing.arc.create".into(),
            self.draw_args(json!({
                "layer": self.current_layer,
                "center_um": [mm_to_um(center.x), mm_to_um(center.y)],
                "radius_um": r_um,
                "start_mdeg": mdeg_norm(start_deg),
                "sweep_mdeg": sw
            })),
        )];
        if self.apply_edit("ARC", cmds, None, "ARC: {ids} added").is_some() {
            self.active_tool = None;
        }
    }

    fn commit_circle(&mut self, center: Pt, radius: f64) {
        let r_um = mm_to_um(radius);
        if r_um <= 0 || !radius.is_finite() {
            self.report_error("CIRCLE", "circle radius must be positive", vec![]);
            return;
        }
        let cmds = vec![(
            "drawing.circle.create".into(),
            self.draw_args(json!({"layer": self.current_layer, "center_um": [mm_to_um(center.x), mm_to_um(center.y)], "radius_um": r_um})),
        )];
        if self.apply_edit("CIRCLE", cmds, None, "CIRCLE: {ids} added").is_some() {
            self.active_tool = None;
        }
    }

    fn commit_ellipse(&mut self, center: Pt, major_pt: Pt, minor: Option<f64>) {
        let a = center.distance(major_pt);
        let Some(b) = minor else {
            self.report_error("ELLIPSE", "minor radius is missing", vec![]);
            return;
        };
        let a_um = mm_to_um(a);
        let mut b_um = mm_to_um(b);
        if a_um <= 0 || b_um <= 0 || !b.is_finite() {
            self.report_error("ELLIPSE", "ellipse radii must be positive", vec![]);
            return;
        }
        if b_um > a_um {
            if b_um - a_um <= 1 {
                b_um = a_um;
            } else {
                self.report_error("ELLIPSE", "minor radius exceeds the major radius — pick closer to the major axis", vec![]);
                return;
            }
        }
        let rot = mdeg_signed(major_pt.sub(center).angle_deg());
        let cmds = vec![(
            "drawing.ellipse.create".into(),
            self.draw_args(json!({
                "layer": self.current_layer,
                "center_um": [mm_to_um(center.x), mm_to_um(center.y)],
                "major_radius_um": a_um,
                "minor_radius_um": b_um,
                "rotation_mdeg": rot,
                "start_mdeg": 0,
                "sweep_mdeg": 360000
            })),
        )];
        if self.apply_edit("ELLIPSE", cmds, None, "ELLIPSE: {ids} added").is_some() {
            self.active_tool = None;
        }
    }

    fn commit_rect(&mut self, a: Pt, b: Pt) {
        if (b.x - a.x).abs() < 1e-6 || (b.y - a.y).abs() < 1e-6 {
            self.report_error("RECTANG", "rectangle needs a non-zero width and height", vec![]);
            return;
        }
        let corners = [a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y)];
        let points_um: Vec<[i64; 2]> = corners.iter().map(|p| [mm_to_um(p.x), mm_to_um(p.y)]).collect();
        let cmds = vec![(
            "drawing.polyline.create".into(),
            self.draw_args(json!({"layer": self.current_layer, "points_um": points_um, "closed": true})),
        )];
        if self.apply_edit("RECTANG", cmds, None, "RECTANG: {ids} added (closed polyline)").is_some() {
            self.active_tool = None;
        }
    }

    fn commit_move_copy(&mut self, is_copy: bool, base: Pt, second: Pt) {
        let dx = second.x - base.x;
        let dy = second.y - base.y;
        if dx.abs() < 1e-6 && dy.abs() < 1e-6 {
            self.report_error(if is_copy { "COPY" } else { "MOVE" }, "displacement is zero — pick a different second point", vec![]);
            return;
        }
        let ids = self.selection.clone();
        if ids.is_empty() {
            self.active_tool = None;
            self.report_error(if is_copy { "COPY" } else { "MOVE" }, "no objects are selected", vec![]);
            return;
        }
        let name = if is_copy { "drawing.copy" } else { "drawing.move" };
        let cmds: Vec<(String, Value)> = ids
            .iter()
            .map(|id| (name.to_string(), json!({"id": id, "dx_um": mm_to_um(dx), "dy_um": mm_to_um(dy)})))
            .collect();
        let label = if is_copy { "COPY" } else { "MOVE" };
        let template = format!("{label}: {{ids}} {} by ({:.3}, {:.3}) mm", if is_copy { "copied" } else { "moved" }, dx, dy);
        let sel_after = if is_copy { None } else { Some(ids) };
        if self.apply_edit(label, cmds, sel_after, &template).is_some() {
            self.active_tool = None;
        }
    }

    fn commit_rotation(&mut self, base: Pt, angle_deg: f64) {
        if !angle_deg.is_finite() {
            self.report_error("ROTATE", "rotation angle must be a finite number", vec![]);
            return;
        }
        let ids = self.selection.clone();
        if ids.is_empty() {
            self.active_tool = None;
            self.report_error("ROTATE", "no objects are selected", vec![]);
            return;
        }
        let cmds: Vec<(String, Value)> = ids
            .iter()
            .map(|id| {
                (
                    "drawing.rotate".to_string(),
                    json!({"id": id, "center_um": [mm_to_um(base.x), mm_to_um(base.y)], "angle_mdeg": mdeg_signed(angle_deg)}),
                )
            })
            .collect();
        let template = format!("ROTATE: {{ids}} rotated by {angle_deg:.3}° about ({}, {})", fmt_mm(base.x), fmt_mm(base.y));
        if self.apply_edit("ROTATE", cmds, Some(ids), &template).is_some() {
            self.active_tool = None;
        }
    }

    fn commit_offset(&mut self, id: &str, distance: f64, side: &str) {
        let d_um = mm_to_um(distance);
        if d_um <= 0 {
            self.report_error("OFFSET", "offset distance must be positive", vec![id.to_string()]);
            return;
        }
        let cmds = vec![(
            "drawing.offset".into(),
            json!({"id": id, "distance_um": d_um, "side": side}),
        )];
        let template = format!("OFFSET: {{ids}} created ({distance:.3} mm {side} of {id})");
        if self.apply_edit("OFFSET", cmds, None, &template).is_some() {
            self.active_tool = None;
        }
    }

    fn erase_ids(&mut self, ids: Vec<String>) {
        let cmds: Vec<(String, Value)> = ids.iter().map(|id| ("drawing.erase".to_string(), json!({"id": id}))).collect();
        let sel_after: Vec<String> = self.selection.iter().filter(|s| !ids.contains(s)).cloned().collect();
        self.apply_edit("ERASE", cmds, Some(sel_after), "ERASE: {ids} erased");
    }

    fn accept_ids(&mut self, ids: Vec<String>, all: bool) {
        let cmds = if all {
            vec![("drawing.accept".into(), json!({"all": true}))]
        } else {
            vec![("drawing.accept".into(), json!({"ids": ids}))]
        };
        let template = if all { "ACCEPT: {ids} confirmed as issued (PROPOSED → issued)" } else { "ACCEPT: {ids} confirmed as issued" };
        // Accepting everything clears the selection so the confirmed drawing is not buried under grips.
        let sel_after = if all { Some(Vec::new()) } else { None };
        if self.apply_edit("ACCEPT", cmds, sel_after, template).is_some() {
            self.tracking_points.clear();
        }
    }

    // --------------------------------------------------- command interpreter ----

    fn execute_command_line(&mut self, raw: &str, cx: &mut Context<Self>) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        let mut split = trimmed.splitn(2, char::is_whitespace);
        let token = split.next().unwrap_or("");
        let rest = split.next().unwrap_or("").trim();
        let Some(spec) = commands::resolve(token) else {
            self.report_error("command line", format!("unknown command '{token}' — type HELP for the list"), vec![]);
            return;
        };
        let name = spec.name;
        if self.home && !matches!(name, "NEW" | "OPEN" | "HOME" | "THEME" | "PREFERENCES" | "HELP" | "CLEAN") {
            self.report_error(
                "command line",
                format!("{name}: no plan open — run NEW, OPEN <path>, or pick an example."),
                vec![],
            );
            self.refresh(cx);
            return;
        }
        match name {
            "LINE" => self.cmd_line(rest),
            "PLINE" => self.cmd_pline(rest),
            "ARC" => self.cmd_arc(rest),
            "CIRCLE" => self.cmd_circle(rest),
            "ELLIPSE" => self.cmd_ellipse(rest),
            "SPLINE" => self.cmd_spline(rest),
            "RECTANG" => self.cmd_rect(rest),
            "TEXT" => self.cmd_text(rest),
            "MOVE" | "COPY" => self.cmd_move_copy(name, rest),
            "ROTATE" => self.cmd_rotate(rest),
            "ERASE" => self.cmd_erase(rest),
            "TRIM" => self.cmd_trim(rest),
            "EXTEND" => self.cmd_extend(rest),
            "OFFSET" => self.cmd_offset(rest),
            "UNDO" => self.do_undo(cx),
            "REDO" => self.do_redo(cx),
            "ZOOM" => self.cmd_zoom(rest),
            "PAN" => self.start_tool("PAN"),
            "SELECT" => self.cmd_select(rest, cx),
            "SHEET" => self.cmd_sheet(rest, cx),
            "VPORT" => self.cmd_vport(rest, cx),
            "LAYER" => self.cmd_layer(rest, cx),
            "ACCEPT" => self.cmd_accept(rest),
            "THEME" => self.cmd_theme(rest, cx),
            "PROPERTIES" => {
                self.clean_screen = false;
                self.open_properties = true;
                self.echo("PROPERTIES: palette opened — select an entity to inspect its fields.", Tone::Info);
            }
            "PREFERENCES" => self.open_preferences(cx),
            "SAVE" => {
                let pending = self.pending_confirm.is_some();
                if rest.is_empty() {
                    if pending {
                        self.save_then_pending(cx);
                    } else {
                        self.ui_save(cx);
                    }
                } else {
                    self.save_to(Path::new(rest.trim_matches('"')), cx);
                    // Typed SAVE while an unsaved prompt is open saves first, then continues it.
                    if pending && !self.dirty && self.pending_confirm.is_some() {
                        self.confirm_pending(cx);
                    }
                }
            }
            "OPEN" => {
                if rest.is_empty() {
                    self.report_error("OPEN", "OPEN needs a path — OPEN path\\plan.scarpa", vec![]);
                } else {
                    self.request_open(Path::new(rest.trim_matches('"')), cx);
                }
            }
            "NEW" => self.request_new(cx),
            "HOME" => self.request_home(cx),
            "PLOT" => self.cmd_plot(rest, cx),
            "HELP" => self.cmd_help(rest),
            "GRID" => self.cmd_toggle(rest, ToggleKind::Grid, cx),
            "SNAP" => self.cmd_toggle(rest, ToggleKind::Snap, cx),
            "ORTHO" => self.cmd_toggle(rest, ToggleKind::Ortho, cx),
            "OSNAP" => self.cmd_toggle(rest, ToggleKind::Osnap, cx),
            "OTRACK" => self.cmd_toggle(rest, ToggleKind::Otrack, cx),
            "DYN" => self.cmd_toggle(rest, ToggleKind::Dyn, cx),
            "LWT" => self.cmd_toggle(rest, ToggleKind::Lineweight, cx),
            "CYCLE" => self.cmd_toggle(rest, ToggleKind::Cycle, cx),
            "ISOLATE" => self.cmd_toggle(rest, ToggleKind::Isolate, cx),
            "CLEAN" => {
                let want = match parse_bool_arg(rest, self.clean_screen) {
                    Ok(b) => b,
                    Err(e) => {
                        self.report_error("CLEAN", e, vec![]);
                        return;
                    }
                };
                self.clean_screen = want;
                self.echo(format!("CLEAN SCREEN: {}", if want { "on — ribbon and palettes hidden" } else { "off" }), Tone::Info);
            }
            "POLAR" => self.cmd_polar(rest, cx),
            _ => self.report_error("command line", format!("{name} is not wired in this UI slice"), vec![]),
        }
    }

    fn parse_points(&mut self, cmd: &str, tokens: &[&str]) -> Option<Vec<Pt>> {
        let mut pts = Vec::new();
        for t in tokens {
            match parse_point_input(t, None, None) {
                Ok(p) => pts.push(p),
                Err(e) => {
                    self.report_error(cmd, e, vec![]);
                    return None;
                }
            }
        }
        Some(pts)
    }

    fn cmd_line(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.start_tool("LINE");
            self.reset_tool_aids();
            return;
        }
        let Some(pts) = self.parse_points("LINE", &tokens) else { return };
        if pts.len() == 1 {
            self.active_tool = Some(ActiveTool::Line { base: Some(pts[0]) });
            self.echo("LINE: first point set — pick or type the next point.", Tone::Info);
            return;
        }
        let mut cmds = Vec::new();
        for w in pts.windows(2) {
            if w[0].distance(w[1]) < 1e-6 {
                self.report_error("LINE", "line has zero length", vec![]);
                return;
            }
            cmds.push((
                "drawing.line.create".to_string(),
                self.draw_args(json!({"layer": self.current_layer, "a_um": [mm_to_um(w[0].x), mm_to_um(w[0].y)], "b_um": [mm_to_um(w[1].x), mm_to_um(w[1].y)]})),
            ));
        }
        self.apply_edit("LINE", cmds, None, "LINE: {ids} added");
    }

    fn cmd_pline(&mut self, rest: &str) {
        let mut tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.active_tool = Some(ActiveTool::Pline { pts: Vec::new() });
            self.reset_tool_aids();
            return;
        }
        let mut closed = false;
        if let Some(last) = tokens.last() {
            if last.eq_ignore_ascii_case("C") || last.eq_ignore_ascii_case("CLOSE") {
                closed = true;
                tokens.pop();
            }
        }
        let Some(pts) = self.parse_points("PLINE", &tokens) else { return };
        if pts.len() < 2 {
            self.report_error("PLINE", "PLINE needs at least two points", vec![]);
            return;
        }
        self.finish_pline(pts, closed);
    }

    fn cmd_arc(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.active_tool = Some(ActiveTool::Arc { mode: ArcMode::ThreePoint, pts: Vec::new() });
            self.reset_tool_aids();
            return;
        }
        if tokens[0].eq_ignore_ascii_case("C") || tokens[0].eq_ignore_ascii_case("CE") || tokens[0].eq_ignore_ascii_case("CENTER") {
            if tokens.len() != 4 {
                self.report_error("ARC", "centre mode expects: ARC C center start end", vec![]);
                return;
            }
            let Some(pts) = self.parse_points("ARC", &tokens[1..]) else { return };
            let (c, st, en) = (pts[0], pts[1], pts[2]);
            let r = c.distance(st);
            if r < 1e-6 || c.distance(en) < 1e-6 {
                self.report_error("ARC", "arc radius has zero length", vec![]);
                return;
            }
            let start = st.sub(c).angle_deg();
            let sweep = norm_deg(en.sub(c).angle_deg() - start);
            if sweep < 1e-6 {
                self.report_error("ARC", "end point lies on the start ray", vec![]);
                return;
            }
            self.commit_arc(c, r, start, sweep);
            return;
        }
        if tokens.len() != 3 {
            self.report_error("ARC", "ARC expects three points, or: ARC C center start end", vec![]);
            return;
        }
        let Some(pts) = self.parse_points("ARC", &tokens) else { return };
        match arc_from_three_points(pts[0], pts[1], pts[2]) {
            Some((c, r, s, sw)) => self.commit_arc(c, r, s, sw),
            None => self.report_error("ARC", "the three points are collinear — no arc", vec![]),
        }
    }

    fn cmd_circle(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.active_tool = Some(ActiveTool::Circle { center: None });
            self.reset_tool_aids();
            return;
        }
        if tokens.len() != 2 {
            self.report_error("CIRCLE", "CIRCLE expects a centre and a radius: CIRCLE x,y r", vec![]);
            return;
        }
        let Some(pts) = self.parse_points("CIRCLE", &tokens[..1]) else { return };
        let c = pts[0];
        let radius = if let Ok(r) = tokens[1].parse::<f64>() {
            r
        } else if let Ok(p) = parse_point_input(tokens[1], None, None) {
            c.distance(p)
        } else {
            self.report_error("CIRCLE", format!("'{}' is not a radius or point", tokens[1]), vec![]);
            return;
        };
        self.commit_circle(c, radius);
    }

    fn cmd_ellipse(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.active_tool = Some(ActiveTool::Ellipse { center: None, major: None });
            self.reset_tool_aids();
            return;
        }
        if tokens.len() != 3 {
            self.report_error("ELLIPSE", "ELLIPSE expects: center major-axis-end minor-radius", vec![]);
            return;
        }
        let Some(pts) = self.parse_points("ELLIPSE", &tokens[..2]) else { return };
        let (c, m) = (pts[0], pts[1]);
        let minor = if let Ok(b) = tokens[2].parse::<f64>() {
            Some(b)
        } else if let Ok(p) = parse_point_input(tokens[2], None, None) {
            Some(c.distance(p))
        } else {
            self.report_error("ELLIPSE", format!("'{}' is not a minor radius or point", tokens[2]), vec![]);
            return;
        };
        self.commit_ellipse(c, m, minor);
    }

    fn cmd_spline(&mut self, rest: &str) {
        let mut tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.active_tool = Some(ActiveTool::Spline { pts: Vec::new() });
            self.reset_tool_aids();
            return;
        }
        let mut closed = false;
        if tokens.len() >= 3 {
            if let Some(last) = tokens.last() {
                if last.eq_ignore_ascii_case("C") || last.eq_ignore_ascii_case("CLOSE") {
                    closed = true;
                    tokens.pop();
                }
            }
        }
        let Some(pts) = self.parse_points("SPLINE", &tokens) else { return };
        self.finish_spline(pts, closed);
    }

    fn cmd_rect(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.active_tool = Some(ActiveTool::Rect { first: None });
            self.reset_tool_aids();
            return;
        }
        if tokens.len() != 2 {
            self.report_error("RECTANG", "RECTANG expects two corners: RECTANG x1,y1 x2,y2", vec![]);
            return;
        }
        let Some(pts) = self.parse_points("RECTANG", &tokens) else { return };
        self.commit_rect(pts[0], pts[1]);
    }

    fn cmd_text(&mut self, rest: &str) {
        if rest.trim().is_empty() {
            self.active_tool = Some(ActiveTool::Text { pos: None, height: None });
            self.reset_tool_aids();
            return;
        }
        let mut it = rest.trim().splitn(2, char::is_whitespace);
        let pos_tok = it.next().unwrap_or("");
        let tail = it.next().unwrap_or("").trim();
        let pos = match parse_point_input(pos_tok, None, None) {
            Ok(p) => p,
            Err(e) => {
                self.report_error("TEXT", e, vec![]);
                return;
            }
        };
        if tail.is_empty() {
            self.report_error("TEXT", "TEXT expects text after the insertion point", vec![]);
            return;
        }
        let tail_tokens: Vec<&str> = tail.split_whitespace().collect();
        let mut height = DEFAULT_TEXT_HEIGHT_MM;
        let mut text_start = 0;
        if tail_tokens.len() >= 2 {
            if let Ok(h) = tail_tokens[0].parse::<f64>() {
                if h.is_finite() && h > 0.0 && mm_to_um(h) > 0 {
                    height = h;
                    text_start = 1;
                }
            }
        }
        // Preserve the original spacing of the text portion when no height token was consumed.
        let text = if text_start == 1 {
            tail_tokens[1..].join(" ")
        } else {
            // If the first token was a number-like text and there are no more tokens, keep it as text.
            if tail_tokens.len() == 1 && tail_tokens[0].parse::<f64>().is_ok() {
                tail_tokens.join(" ")
            } else {
                tail_tokens.join(" ")
            }
        };
        let height_um = mm_to_um(height);
        if text.is_empty() || height_um <= 0 {
            self.report_error("TEXT", "text string or height is empty", vec![]);
            return;
        }
        let cmds = vec![(
            "drawing.text.create".into(),
            self.draw_args(json!({"layer": self.current_layer, "position_um": [mm_to_um(pos.x), mm_to_um(pos.y)], "height_um": height_um, "rotation_mdeg": 0, "text": text})),
        )];
        self.apply_edit("TEXT", cmds, None, "TEXT: {ids} added");
    }

    fn cmd_move_copy(&mut self, name: &'static str, rest: &str) {
        let is_copy = name == "COPY";
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.start_tool(name);
            self.reset_tool_aids();
            return;
        }
        if tokens.len() != 1 {
            self.report_error(name, format!("{name} expects one displacement: {name} dx,dy (or @dx,dy), or run {name} with no arguments"), vec![]);
            return;
        }
        if self.selection.is_empty() {
            self.report_error(name, "nothing is selected — select objects first (click, window, or SELECT kind:...)", vec![]);
            return;
        }
        let delta = match parse_point_input(tokens[0], Some(Pt::new(0.0, 0.0)), None) {
            Ok(p) => p,
            Err(e) => {
                self.report_error(name, e, vec![]);
                return;
            }
        };
        let dx = delta.x;
        let dy = delta.y;
        if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
            self.report_error(name, "displacement is zero", vec![]);
            return;
        }
        let backend = if is_copy { "drawing.copy" } else { "drawing.move" };
        let ids = self.selection.clone();
        let cmds: Vec<(String, Value)> = ids
            .iter()
            .map(|id| (backend.to_string(), json!({"id": id, "dx_um": mm_to_um(dx), "dy_um": mm_to_um(dy)})))
            .collect();
        let template = format!("{name}: {{ids}} {} by ({:.3}, {:.3}) mm", if is_copy { "copied" } else { "moved" }, dx, dy);
        let sel_after = if is_copy { None } else { Some(ids) };
        self.apply_edit(name, cmds, sel_after, &template);
    }

    fn cmd_rotate(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.start_tool("ROTATE");
            self.reset_tool_aids();
            return;
        }
        if self.selection.is_empty() {
            self.report_error("ROTATE", "nothing is selected — select objects first", vec![]);
            return;
        }
        let angle: f64 = match tokens[0].parse::<f64>() {
            Ok(a) if a.is_finite() => a,
            _ => {
                self.report_error("ROTATE", format!("'{}' is not an angle in degrees", tokens[0]), vec![]);
                return;
            }
        };
        let base = if tokens.len() >= 2 {
            match parse_point_input(tokens[1], None, None) {
                Ok(p) => p,
                Err(e) => {
                    self.report_error("ROTATE", e, vec![]);
                    return;
                }
            }
        } else {
            match self.plan.selection_bounds_in(self.active_space, &self.selection) {
                Some((a, b)) => Pt::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5),
                None => Pt::new(0.0, 0.0),
            }
        };
        let ids = self.selection.clone();
        let cmds: Vec<(String, Value)> = ids
            .iter()
            .map(|id| ("drawing.rotate".to_string(), json!({"id": id, "center_um": [mm_to_um(base.x), mm_to_um(base.y)], "angle_mdeg": mdeg_signed(angle)})))
            .collect();
        let template = format!("ROTATE: {{ids}} rotated by {angle:.3}° about ({}, {})", fmt_mm(base.x), fmt_mm(base.y));
        self.apply_edit("ROTATE", cmds, Some(ids), &template);
    }

    fn cmd_erase(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            if self.selection.is_empty() {
                self.active_tool = Some(ActiveTool::ErasePick);
                self.reset_tool_aids();
            } else {
                let ids = self.selection.clone();
                self.erase_ids(ids);
            }
            return;
        }
        let mut ids = Vec::new();
        for t in tokens {
            match self.plan.entity(t) {
                Some(e) => ids.push(e.id.clone()),
                None => {
                    self.report_error("ERASE", format!("no entity '{t}' in this plan"), vec![t.to_string()]);
                    return;
                }
            }
        }
        self.erase_ids(ids);
    }

    fn cmd_trim(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.active_tool = Some(ActiveTool::Trim { cutter: None });
            self.reset_tool_aids();
            return;
        }
        if tokens.len() != 3 {
            self.report_error("TRIM", "TRIM expects: target_id cutter_id pickx,picky", vec![]);
            return;
        }
        let pick = match parse_point_input(tokens[2], None, None) {
            Ok(p) => p,
            Err(e) => {
                self.report_error("TRIM", e, vec![]);
                return;
            }
        };
        let cmds = vec![(
            "drawing.trim".into(),
            json!({"target_id": tokens[0], "cutter_id": tokens[1], "pick_um": [mm_to_um(pick.x), mm_to_um(pick.y)]}),
        )];
        self.apply_edit("TRIM", cmds, None, "TRIM: {ids}");
    }

    fn cmd_extend(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.active_tool = Some(ActiveTool::Extend { boundary: None });
            self.reset_tool_aids();
            return;
        }
        if tokens.len() != 3 {
            self.report_error("EXTEND", "EXTEND expects: id boundary_id pickx,picky", vec![]);
            return;
        }
        let pick = match parse_point_input(tokens[2], None, None) {
            Ok(p) => p,
            Err(e) => {
                self.report_error("EXTEND", e, vec![]);
                return;
            }
        };
        let cmds = vec![(
            "drawing.extend".into(),
            json!({"id": tokens[0], "boundary_id": tokens[1], "pick_um": [mm_to_um(pick.x), mm_to_um(pick.y)]}),
        )];
        self.apply_edit("EXTEND", cmds, None, "EXTEND: {ids}");
    }

    fn cmd_offset(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.active_tool = Some(ActiveTool::Offset { distance: None, target: None });
            self.reset_tool_aids();
            return;
        }
        if tokens.len() != 3 {
            self.report_error("OFFSET", "OFFSET expects: distance id left|right", vec![]);
            return;
        }
        let d: f64 = match tokens[0].parse::<f64>() {
            Ok(d) if d.is_finite() && d > 0.0 => d,
            _ => {
                self.report_error("OFFSET", format!("'{}' is not a positive distance", tokens[0]), vec![]);
                return;
            }
        };
        let side = match tokens[2].to_ascii_lowercase().as_str() {
            "l" | "left" => "left",
            "r" | "right" => "right",
            _ => {
                self.report_error("OFFSET", "side must be left or right", vec![]);
                return;
            }
        };
        if self.plan.entity(tokens[1]).is_none() {
            self.report_error("OFFSET", format!("no entity '{}' in this plan", tokens[1]), vec![tokens[1].to_string()]);
            return;
        }
        let cmds = vec![("drawing.offset".into(), json!({"id": tokens[1], "distance_um": mm_to_um(d), "side": side}))];
        let template = format!("OFFSET: {{ids}} created ({d:.3} mm {side} of {})", tokens[1]);
        self.apply_edit("OFFSET", cmds, None, &template);
    }

    fn zoom_center(&mut self, factor: f64) {
        let Some(v) = self.viewport else {
            self.echo("ZOOM: viewport not measured yet.", Tone::Error);
            return;
        };
        let (cx_, cy_) = v.centre();
        self.camera.zoom_at(factor, cx_ as f32, cy_ as f32, &v);
        self.echo(format!("ZOOM: {} ({})", if factor > 1.0 { "in" } else { "out" }, self.camera.scale_label()), Tone::Info);
    }

    fn cmd_zoom(&mut self, rest: &str) {
        let arg = rest.trim().to_ascii_uppercase();
        match arg.as_str() {
            "" | "E" | "EXTENTS" | "EXTENT" | "ALL" => {
                if self.fit_camera() {
                    self.echo(format!("ZOOM: extents ({})", self.camera.scale_label()), Tone::Info);
                } else {
                    self.echo("ZOOM: viewport not measured yet.", Tone::Error);
                }
            }
            "IN" | "I" => self.zoom_center(1.25),
            "OUT" | "O" => self.zoom_center(0.8),
            other => match other.parse::<f64>() {
                Ok(f) if f.is_finite() && f > 0.0 => self.zoom_center(f),
                _ => self.report_error("ZOOM", "ZOOM expects E, IN, OUT or a positive factor", vec![]),
            },
        }
    }

    fn cmd_select(&mut self, rest: &str, cx: &mut Context<Self>) {
        if rest.trim().is_empty() {
            self.selection.clear();
            self.echo("SELECT: cleared.", Tone::Normal);
            return;
        }
        let tokens = split_tokens(rest);
        let mut ids = Vec::new();
        let mut err: Option<String> = None;
        // A single selector may be "layer:walls" or "kind:line"; multiple plain ids are allowed.
        if tokens.len() == 1 {
            match self.plan.select_by(tokens[0]) {
                Ok(v) => ids = v,
                Err(e) => err = Some(e),
            }
        } else {
            for t in &tokens {
                match self.plan.select_by(t) {
                    Ok(v) => {
                        for id in v {
                            if !ids.contains(&id) {
                                ids.push(id);
                            }
                        }
                    }
                    Err(e) => {
                        err = Some(e);
                        break;
                    }
                }
            }
        }
        match err {
            Some(e) => self.report_error("SELECT", e, vec![]),
            None => {
                // If every selected id lives in one space, show that space so picking/coords match.
                let mut spaces: Vec<EntitySpace> = Vec::new();
                for id in &ids {
                    if let Some(sp) = self.plan.entity_space(id) {
                        if !spaces.contains(&sp) {
                            spaces.push(sp);
                        }
                    }
                }
                if spaces.len() == 1 && spaces[0] != self.active_space {
                    let sp = spaces[0];
                    if matches!(sp, EntitySpace::Model) || matches!(sp, EntitySpace::Sheet(i) if i < self.plan.sheets.len()) {
                        self.switch_space(sp, cx);
                    }
                }
                let n = ids.len();
                self.selection = ids;
                self.echo(format!("SELECT: {n} object(s) selected — grips visible, Esc clears"), Tone::Info);
            }
        }
    }

    /// `SHEET [list | use id|name|index | new name [w_mm h_mm] | model]`. Creating a sheet goes
    /// through the core's `sheet.create` command (honest error if the backend build lacks it).
    fn cmd_sheet(&mut self, rest: &str, cx: &mut Context<Self>) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() || tokens[0].eq_ignore_ascii_case("list") {
            let mut lines = vec![format!("Model · {} entities · View 1:1", self.plan.entities.len())];
            for (i, s) in self.plan.sheets.iter().enumerate() {
                let active = if self.active_space == EntitySpace::Sheet(i) { " [active]" } else { "" };
                lines.push(format!(
                    "{} ({}) · {} × {} mm · {} entities · {} viewports · View {}{}",
                    s.name,
                    s.id,
                    fmt_mm(s.paper_w_mm),
                    fmt_mm(s.paper_h_mm),
                    s.entities.len(),
                    s.viewports.len(),
                    sheet_scale_label(s),
                    active
                ));
            }
            self.echo(
                format!("SHEET: {} — use SHEET USE <id|name|index>, SHEET NEW name [w_mm h_mm], SHEET MODEL", lines.join(" | ")),
                Tone::Info,
            );
            return;
        }
        let sub = tokens[0].to_ascii_uppercase();
        match sub.as_str() {
            "USE" | "SWITCH" | "SET" => {
                if tokens.len() < 2 {
                    self.report_error("SHEET", "SHEET USE needs a sheet id, name or 1-based index — SHEET LIST shows them", vec![]);
                    return;
                }
                let arg = tokens[1];
                match self.find_sheet(arg) {
                    Some(i) => self.switch_space(EntitySpace::Sheet(i), cx),
                    None => self.report_error("SHEET", format!("no sheet '{arg}' — SHEET LIST shows ids and names"), vec![]),
                }
            }
            "MODEL" | "M" => self.switch_space(EntitySpace::Model, cx),
            "NEW" | "CREATE" => {
                if tokens.len() < 2 {
                    self.report_error("SHEET", "SHEET NEW needs a name: SHEET NEW name [width_mm height_mm]", vec![]);
                    return;
                }
                if !self.core.supports("sheet.create") {
                    self.report_error("SHEET", self.core.missing_message("sheet.create"), vec![]);
                    return;
                }
                let name = tokens[1];
                if name.len() > 64 || name.chars().any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '#' | '-'))) {
                    self.report_error("SHEET", format!("sheet name/id '{name}' must be a token of at most 64 ASCII letters, digits, _ . # -"), vec![]);
                    return;
                }
                if self.plan.sheets.iter().any(|s| s.id == name) {
                    self.report_error("SHEET", format!("sheet id '{name}' already exists — choose another name"), vec![]);
                    return;
                }
                let (w_mm, h_mm) = if tokens.len() == 2 {
                    (self.plan.paper_w_mm, self.plan.paper_h_mm)
                } else if tokens.len() == 4 {
                    match (tokens[2].parse::<f64>(), tokens[3].parse::<f64>()) {
                        (Ok(w), Ok(h)) if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 && mm_to_um(w) > 0 && mm_to_um(h) > 0 => (w, h),
                        _ => {
                            self.report_error("SHEET", "SHEET NEW width and height must be positive numbers in mm", vec![]);
                            return;
                        }
                    }
                } else {
                    let detail = if tokens.len() == 3 { "missing height_mm" } else { "unexpected extra arguments" };
                    self.report_error("SHEET", format!("SHEET NEW expects: name [width_mm height_mm] — {detail}"), vec![]);
                    return;
                };
                let args = json!({"id": name, "name": name, "width_um": mm_to_um(w_mm), "height_um": mm_to_um(h_mm)});
                let tpl = format!("SHEET: '{}' created ({} × {} mm) — empty sheet, no viewports yet", name, fmt_mm(w_mm), fmt_mm(h_mm));
                if self.apply_edit("SHEET", vec![("sheet.create".into(), args)], None, &tpl).is_some() {
                    if let Some(idx) = self.plan.sheets.iter().position(|s| s.id == name) {
                        self.switch_space(EntitySpace::Sheet(idx), cx);
                    }
                }
            }
            other => self.report_error("SHEET", format!("unknown SHEET option '{other}' — use list, use <id|name|index>, new name [w_mm h_mm], model"), vec![]),
        }
    }

    /// `VPORT [list]`: lists viewports on the active sheet; any editing request gets an honest
    /// message because viewport drag/resize/edit UI is deferred in UI-0.1.
    fn cmd_vport(&mut self, rest: &str, _cx: &mut Context<Self>) {
        let Some(si) = (match self.active_space {
            EntitySpace::Sheet(i) if i < self.plan.sheets.len() => Some(i),
            _ => None,
        }) else {
            self.report_error("VPORT", "VPORT needs an active sheet tab — switch to a sheet first (SHEET USE <id>)", vec![]);
            return;
        };
        let tokens = split_tokens(rest);
        let sub = tokens.first().map(|t| t.to_ascii_uppercase()).unwrap_or_default();
        let msg = {
            let sheet = &self.plan.sheets[si];
            if tokens.is_empty() || sub == "LIST" {
                if sheet.viewports.is_empty() {
                    format!("VPORT: sheet {} ({}) has no viewports — viewport create/edit UI is deferred", sheet.name, sheet.id)
                } else {
                    let parts: Vec<String> = sheet
                        .viewports
                        .iter()
                        .map(|vp| {
                            format!(
                                "{} · center ({}, {}) mm · {} × {} mm · model ({}, {}) · 1:{} · rot {:.1}°{}",
                                vp.id,
                                fmt_mm(vp.center.x),
                                fmt_mm(vp.center.y),
                                fmt_mm(vp.width),
                                fmt_mm(vp.height),
                                fmt_mm(vp.model_center.x),
                                fmt_mm(vp.model_center.y),
                                vp.scale_denominator,
                                vp.rotation_deg,
                                if vp.locked { " · locked" } else { "" }
                            )
                        })
                        .collect();
                    format!("VPORT: sheet {} ({}) — {}", sheet.name, sheet.id, parts.join(" | "))
                }
            } else {
                format!(
                    "VPORT: viewport drag/resize/edit UI is not exposed in UI-0.1 (deferred) — nothing was changed on sheet {} ({}). Backend sheet.viewport.create/set/delete are available to the agent; use VPORT LIST to inspect.",
                    sheet.name, sheet.id
                )
            }
        };
        self.echo(msg, Tone::Info);
    }

    fn cmd_layer(&mut self, rest: &str, cx: &mut Context<Self>) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() || tokens[0].eq_ignore_ascii_case("LIST") {
            let mut lines = Vec::new();
            for l in &self.plan.layers {
                let cur = if l.name == self.current_layer { " [current]" } else { "" };
                lines.push(format!(
                    "{} · {} entities · {} · {}{}",
                    l.name,
                    self.plan.layer_entity_count(&l.name),
                    hex_string(l.color),
                    if l.visible { "on" } else { "off" },
                    if l.locked { " · locked" } else { "" }
                ));
                let _ = cur;
            }
            self.clean_screen = false;
            self.open_layers = true;
            self.echo(format!("LAYER: current = {} — {}", self.current_layer, lines.join(" | ")), Tone::Info);
            return;
        }
        let sub = tokens[0].to_ascii_uppercase();
        match sub.as_str() {
            "NEW" | "CREATE" => {
                if tokens.len() < 2 {
                    self.report_error("LAYER", "LAYER NEW needs a layer name", vec![]);
                    return;
                }
                let name = tokens[1];
                if self.plan.layer(name).is_some() {
                    self.report_error("LAYER", format!("layer '{name}' already exists"), vec![]);
                    return;
                }
                let mut args = json!({"name": name});
                let mut idx = 2;
                if let Some(tok) = tokens.get(idx) {
                    if let Some(c) = parse_hex(tok) {
                        args["color"] = json!(format!("#{:06X}", c));
                        idx += 1;
                    }
                }
                if let Some(tok) = tokens.get(idx) {
                    if let Ok(lw) = tok.parse::<f64>() {
                        if lw.is_finite() && (0.0..=10.0).contains(&lw) {
                            args["lineweight_mm"] = json!(lw);
                            idx += 1;
                        }
                    }
                }
                if let Some(tok) = tokens.get(idx) {
                    let lt = tok.to_ascii_lowercase();
                    if ["continuous", "dashed", "center", "hidden", "dotted"].contains(&lt.as_str()) {
                        args["linetype"] = json!(lt);
                        idx += 1;
                    }
                }
                if let Some(tok) = tokens.get(idx) {
                    self.report_error(
                        "LAYER",
                        format!("unexpected argument '{tok}' — LAYER NEW name [#RRGGBB] [lineweight_mm] [linetype]"),
                        vec![],
                    );
                    return;
                }
                if self.apply_edit("LAYER NEW", vec![("layer.create".into(), args)], Some(self.selection.clone()), "LAYER: {ids}").is_some() {
                    self.current_layer = name.to_string();
                    self.open_layers = true;
                    self.echo(format!("LAYER: '{name}' created and made current for drawing"), Tone::Info);
                }
            }
            "SET" | "ON" | "OFF" | "LOCK" | "UNLOCK" => {
                if tokens.len() < 2 {
                    self.report_error("LAYER", format!("LAYER {sub} needs a layer name"), vec![]);
                    return;
                }
                let name = tokens[1];
                if self.plan.layer(name).is_none() {
                    self.report_error("LAYER", format!("layer '{name}' does not exist"), vec![]);
                    return;
                }
                let mut args = json!({"name": name});
                match sub.as_str() {
                    "ON" => { args["visible"] = json!(true); }
                    "OFF" => { args["visible"] = json!(false); }
                    "LOCK" => { args["locked"] = json!(true); }
                    "UNLOCK" => { args["locked"] = json!(false); }
                    _ => {
                        for tok in &tokens[2..] {
                            let Some((k, v)) = tok.split_once('=') else {
                                self.report_error("LAYER", format!("expected key=value — got '{tok}' (color, lineweight_mm, linetype, visible, locked)"), vec![]);
                                return;
                            };
                            match k.to_ascii_lowercase().as_str() {
                                "color" => match parse_hex(v) {
                                    Some(c) => args["color"] = json!(format!("#{:06X}", c)),
                                    None => {
                                        self.report_error("LAYER", format!("'{v}' is not a #RRGGBB colour"), vec![]);
                                        return;
                                    }
                                },
                                "lineweight_mm" | "lw" | "lineweight" => match v.parse::<f64>() {
                                    Ok(lw) if (0.0..=10.0).contains(&lw) => args["lineweight_mm"] = json!(lw),
                                    _ => {
                                        self.report_error("LAYER", format!("'{v}' is not a lineweight between 0 and 10 mm"), vec![]);
                                        return;
                                    }
                                },
                                "linetype" => {
                                    let lt = v.to_ascii_lowercase();
                                    if !["continuous", "dashed", "center", "hidden", "dotted"].contains(&lt.as_str()) {
                                        self.report_error("LAYER", "linetype must be continuous, dashed, center, hidden or dotted", vec![]);
                                        return;
                                    }
                                    args["linetype"] = json!(lt);
                                }
                                "visible" | "on" => args["visible"] = json!(v != "0" && !v.eq_ignore_ascii_case("false") && !v.eq_ignore_ascii_case("off")),
                                "locked" | "lock" => args["locked"] = json!(v != "0" && !v.eq_ignore_ascii_case("false") && !v.eq_ignore_ascii_case("off")),
                                other => {
                                    self.report_error("LAYER", format!("unknown layer field '{other}'"), vec![]);
                                    return;
                                }
                            }
                        }
                        if tokens.len() < 3 {
                            self.report_error("LAYER", "LAYER SET needs at least one key=value field", vec![]);
                            return;
                        }
                    }
                }
                let tpl = format!("LAYER: {name} updated");
                if self.apply_edit("LAYER", vec![("layer.set".into(), args)], Some(self.selection.clone()), &tpl).is_some() {
                    self.open_layers = true;
                }
            }
            other => self.report_error("LAYER", format!("unknown LAYER option '{other}' — use list, new, set, on, off, lock, unlock"), vec![]),
        }
        let _ = cx;
    }

    fn cmd_accept(&mut self, rest: &str) {
        let tokens = split_tokens(rest);
        let proposed = self.plan.proposed_entities();
        if tokens.is_empty() || (tokens.len() == 1 && tokens[0].eq_ignore_ascii_case("all")) {
            if proposed.is_empty() {
                self.echo("ACCEPT: no proposed entities in this plan — nothing to confirm.", Tone::Normal);
                return;
            }
            self.accept_ids(Vec::new(), true);
            return;
        }
        let mut ids = Vec::new();
        for t in tokens {
            match self.plan.entity(t) {
                Some(e) if e.is_proposed() => ids.push(e.id.clone()),
                Some(_) => {
                    self.report_error("ACCEPT", format!("entity '{t}' is already confirmed, not PROPOSED"), vec![t.to_string()]);
                    return;
                }
                None => {
                    self.report_error("ACCEPT", format!("no entity '{t}' in this plan"), vec![t.to_string()]);
                    return;
                }
            }
        }
        self.accept_ids(ids, false);
    }

    fn cmd_theme(&mut self, rest: &str, cx: &mut Context<Self>) {
        let mode = match rest.trim().to_ascii_lowercase().as_str() {
            "" | "toggle" => self.theme.mode.toggle(),
            other => match ThemeMode::parse(other) {
                Some(m) => m,
                None => {
                    self.report_error("THEME", "THEME expects dark, light or toggle", vec![]);
                    return;
                }
            },
        };
        self.set_theme(mode, cx);
    }

    fn cmd_toggle(&mut self, rest: &str, kind: ToggleKind, cx: &mut Context<Self>) {
        let current = self.toggle_value(kind);
        let want = match parse_bool_arg(rest, current) {
            Ok(b) => b,
            Err(e) => {
                self.report_error(toggle_name(kind), e, vec![]);
                return;
            }
        };
        self.set_toggle(kind, want);
        self.echo(format!("{}: {}", toggle_name(kind), if want { "on" } else { "off" }), Tone::Info);
        let _ = cx;
    }

    fn cmd_polar(&mut self, rest: &str, _cx: &mut Context<Self>) {
        let tokens = split_tokens(rest);
        if tokens.is_empty() {
            self.polar = !self.polar;
            self.echo(format!("POLAR: {} ({}° tracking)", if self.polar { "on" } else { "off" }, self.polar_step), Tone::Info);
            return;
        }
        // Optional ON/OFF/TOGGLE first, then optional 15/30/45/90 preset.
        let mut idx = 0;
        let first = tokens[0].to_ascii_lowercase();
        if ["on", "off", "toggle", "1", "0", "true", "false"].contains(&first.as_str()) {
            match parse_bool_arg(&first, self.polar) {
                Ok(b) => self.polar = b,
                Err(e) => {
                    self.report_error("POLAR", e, vec![]);
                    return;
                }
            }
            idx = 1;
        }
        if let Some(tok) = tokens.get(idx) {
            match tok.trim_end_matches('°').parse::<f64>() {
                Ok(step) if [15.0, 30.0, 45.0, 90.0].contains(&step) => {
                    self.polar_step = step;
                    self.polar = true;
                }
                _ => {
                    self.report_error("POLAR", "POLAR presets are 15, 30, 45 or 90 degrees", vec![]);
                    return;
                }
            }
        }
        self.echo(format!("POLAR: {} ({}° tracking)", if self.polar { "on" } else { "off" }, self.polar_step), Tone::Info);
    }

    fn cmd_plot(&mut self, rest: &str, cx: &mut Context<Self>) {
        // A path may contain spaces; only `--paper WxH` is a separate option. Surrounding
        // double quotes are accepted and stripped.
        let text = rest.trim();
        let (out, paper): (Option<String>, Option<String>) = if text.is_empty() {
            (None, None)
        } else if let Some(pos) = text.find("--paper") {
            let before = text[..pos].trim().trim_matches('"').trim().to_string();
            let after_tokens = split_tokens(&text[pos + "--paper".len()..]);
            let Some(pat) = after_tokens.first() else {
                self.report_error("PLOT", "--paper needs WxH in millimetres, e.g. --paper 420x297", vec![]);
                return;
            };
            (if before.is_empty() { None } else { Some(before) }, Some(pat.to_string()))
        } else {
            (Some(text.trim_matches('"').trim().to_string()), None)
        };
        self.plot_to_svg(out.as_deref(), paper.as_deref(), cx);
    }

    fn cmd_help(&mut self, rest: &str) {
        if rest.trim().is_empty() {
            let lines = commands::help_lines();
            let n = commands::COMMANDS.len();
            for l in lines {
                self.echo(l, Tone::Normal);
            }
            self.history_open = true;
            self.echo(format!("HELP: {n} commands and aliases listed in History (F2 closes)."), Tone::Info);
        } else {
            let token = rest.split_whitespace().next().unwrap_or("");
            match commands::resolve(token) {
                Some(c) => self.echo(commands::help_for(c), Tone::Info),
                None => self.report_error("HELP", format!("unknown command '{token}'"), vec![]),
            }
        }
    }

    fn reset_tool_aids(&mut self) {
        self.snapped = None;
        self.polar_guide = None;
        self.tracking_guides.clear();
        self.tracking_points.clear();
        self.cycle_picker = None;
        self.marquee = None;
    }

    // ---------------------------------------------------------- UI action hub ----

    fn toggle_value(&self, kind: ToggleKind) -> bool {
        match kind {
            ToggleKind::Grid => self.show_grid,
            ToggleKind::Snap => self.snap,
            ToggleKind::Ortho => self.ortho,
            ToggleKind::Polar => self.polar,
            ToggleKind::Osnap => self.osnap,
            ToggleKind::Otrack => self.otrack,
            ToggleKind::Dyn => self.dyn_input,
            ToggleKind::Lineweight => self.lineweights,
            ToggleKind::Cycle => self.sel_cycle,
            ToggleKind::Isolate => self.isolate_proposed,
        }
    }

    fn set_toggle(&mut self, kind: ToggleKind, want: bool) {
        match kind {
            ToggleKind::Grid => self.show_grid = want,
            ToggleKind::Snap => self.snap = want,
            ToggleKind::Ortho => self.ortho = want,
            ToggleKind::Polar => self.polar = want,
            ToggleKind::Osnap => self.osnap = want,
            ToggleKind::Otrack => {
                self.otrack = want;
                if !want {
                    self.tracking_guides.clear();
                }
            }
            ToggleKind::Dyn => self.dyn_input = want,
            ToggleKind::Lineweight => self.lineweights = want,
            ToggleKind::Cycle => self.sel_cycle = want,
            ToggleKind::Isolate => self.isolate_proposed = want,
        }
    }

    fn ui_toggle(&mut self, kind: ToggleKind, cx: &mut Context<Self>) {
        if self.home {
            self.home_refuse_plan(toggle_name(kind), cx);
            return;
        }
        if self.pending_blocks("changing drafting toggles", cx) {
            return;
        }
        let want = !self.toggle_value(kind);
        self.set_toggle(kind, want);
        self.echo(format!("{}: {}", toggle_name(kind), if want { "on" } else { "off" }), Tone::Info);
        if kind == ToggleKind::Dyn {
            // reflect in the dynamic-input overlay immediately
            cx.notify();
        }
        self.refresh(cx);
    }

    fn set_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.theme = Theme::for_mode(mode);
        self.path_input.update(cx, |p, cx| {
            p.set_theme(self.theme);
            cx.notify();
        });
        self.settings.theme = mode;
        self.echo(format!("THEME: {} {} — tokens from DESIGN.md", mode.label(), match mode { ThemeMode::Dark => "dark", ThemeMode::Light => "light" }), Tone::Info);
        self.persist_settings(cx);
    }

    // ------------------------------------------------------------ preferences ----

    fn persist_settings(&mut self, cx: &mut Context<Self>) {
        match prefs::save_settings(&self.settings_path, &self.settings) {
            Ok(()) => self.settings_error = None,
            Err(e) => {
                self.settings_error = Some(e.clone());
                self.report_error("SETTINGS", e, vec![]);
            }
        }
        self.refresh(cx);
    }

    fn push_inbox_once(&mut self, severity: Severity, source: &str, message: String) {
        if self.inbox.iter().any(|e| e.source == source && e.message == message) {
            return;
        }
        self.push_inbox(severity, source, message, vec![]);
    }

    fn speech_unavailable_message(&self) -> String {
        match &self.speech {
            SpeechState::Missing { message } | SpeechState::Error { message } => message.clone(),
            SpeechState::Unloaded => "speech service status has not loaded yet — press Refresh in Preferences".into(),
            SpeechState::Ready { .. } => String::new(),
        }
    }

    fn open_preferences(&mut self, cx: &mut Context<Self>) {
        if self.pending_confirm.is_some() {
            self.pending_blocks("opening Preferences", cx);
            return;
        }
        if self.preferences_open {
            self.refresh_speech(cx);
            return;
        }
        self.preferences_open = true;
        self.prefs_vocab_edit = false;
        self.kb_focus = None;
        self.register_popup = false;
        self.history_open = false;
        self.cycle_picker = None;
        self.echo("PREFERENCES: opened — theme, speech models, voice and storage; Esc closes.", Tone::Info);
        self.refresh_speech(cx);
    }

    fn close_preferences(&mut self, cx: &mut Context<Self>) {
        if !self.preferences_open && !self.prefs_vocab_edit {
            return;
        }
        self.preferences_open = false;
        self.prefs_vocab_edit = false;
        self.kb_focus = None;
        self.echo("PREFERENCES: closed.", Tone::Info);
        self.refresh(cx);
    }

    fn toggle_preferences(&mut self, cx: &mut Context<Self>) {
        if self.preferences_open {
            self.close_preferences(cx);
        } else {
            self.open_preferences(cx);
        }
    }

    /// Re-probe `scarpa-speech`: catalog (`models list --json`), optional `models status --json`,
    /// and voice status (`info`). Honest missing/error states; never manufactures a catalog.
    fn refresh_speech(&mut self, cx: &mut Context<Self>) {
        match prefs::locate_speech_exe() {
            prefs::SpeechExeStatus::Missing(message) => {
                self.speech = SpeechState::Missing { message: message.clone() };
                self.voice_state = VoiceState::Unavailable { message };
            }
            prefs::SpeechExeStatus::Found(exe) => {
                let models_dir = prefs::effective_models_dir(self.settings.models_dir.as_deref());
                match prefs::list_models(&exe, &models_dir) {
                    Ok(mut models) => {
                        // `models status --json` is authoritative for the active marker, installed
                        // entries and file_present (missing file or size mismatch). A status
                        // failure must not be silently dropped: keep the list data, surface a
                        // typed SPEECH Error Inbox row (deduped) and mark the Ready state with
                        // the error so the UI can say active/storage checks are stale.
                        let (status, status_error) = match prefs::models_status(&exe, &models_dir) {
                            Ok(s) => (s, None),
                            Err(e) => {
                                let msg = format!(
                                    "scarpa-speech models status --json failed: {e} — showing the catalog from models list only; active and storage checks may be stale (press Refresh status to retry)"
                                );
                                self.push_inbox_once(Severity::Error, "SPEECH", msg);
                                (prefs::SpeechStatusInfo::default(), Some(e))
                            }
                        };
                        if status_error.is_none() {
                            prefs::apply_status_snapshot(&mut models, &status);
                        } else {
                            // Even without status, the list's active flags are only a fallback;
                            // never mark a file_present:false model as usable/active (active_model
                            // requires is_usable()). No stale active flags are cleared because we
                            // have no newer snapshot.
                        }
                        if let Some(problem) = prefs::selected_model_problem(&models, &self.settings.speech.model_id) {
                            self.push_inbox_once(Severity::Warning, "SPEECH", problem);
                        }
                        if status_error.is_none() {
                            if let Some(problem) = status.active_problem.as_deref() {
                                self.push_inbox_once(
                                    Severity::Warning,
                                    "SPEECH",
                                    format!("scarpa-speech reports the active model is not usable: {problem}"),
                                );
                            }
                        }
                        self.voice_state = match prefs::speech_info(&exe, &models_dir) {
                            Ok(info) => VoiceState::Ready(info),
                            Err(e) => VoiceState::Unavailable { message: format!("scarpa-speech info unavailable: {e}") },
                        };
                        self.speech = SpeechState::Ready { exe, models, status, status_error };
                    }
                    Err(e) => {
                        self.speech = SpeechState::Error { message: e.clone() };
                        self.voice_state = VoiceState::Unavailable { message: e };
                    }
                }
            }
        }
        self.refresh(cx);
    }

    fn pref_download(&mut self, id: String, cx: &mut Context<Self>) {
        let (exe, models) = match &self.speech {
            SpeechState::Ready { exe, models, .. } => (exe.clone(), models.clone()),
            _ => {
                let msg = self.speech_unavailable_message();
                self.report_error("SPEECH", format!("cannot download '{id}': {msg}"), vec![]);
                self.refresh(cx);
                return;
            }
        };
        if !self.downloads.is_empty() {
            self.report_error("SPEECH", "a model download is already running — cancel it before starting another", vec![]);
            self.refresh(cx);
            return;
        }
        let Some(model) = models.iter().find(|m| m.id == id).cloned() else {
            self.report_error("SPEECH", format!("no speech model '{id}' in the catalog"), vec![]);
            self.refresh(cx);
            return;
        };
        if model.is_usable() {
            self.report_error("SPEECH", format!("speech model '{id}' is already installed and its file is present"), vec![]);
            self.refresh(cx);
            return;
        }
        // An installed manifest entry whose file is missing/size-mismatched (file_present:false)
        // may be re-downloaded to repair it; a genuinely missing model is a first-time download.
        let models_dir = prefs::effective_models_dir(self.settings.models_dir.as_deref());
        match prefs::spawn_download(&exe, &models_dir, &id) {
            Ok(handle) => {
                let total = model.size_bytes;
                let events = handle.events;
                self.next_download_seq += 1;
                let token = self.next_download_seq;
                self.downloads.insert(
                    id.clone(),
                    DownloadJob {
                        token,
                        model_name: model.name.clone(),
                        exe: exe.clone(),
                        models_dir: models_dir.clone(),
                        child: handle.child,
                        cancel: handle.cancel,
                        downloaded: 0,
                        total,
                        status: "starting".into(),
                        error: None,
                        cancelling: false,
                    },
                );
                self.last_download_error = None;
                self.echo(
                    format!(
                        "SPEECH: {} '{}' ({}) — one-time {} into {} (source: {}; licence: {})",
                        if model.installed { "re-downloading to repair" } else { "downloading" },
                        model.name,
                        prefs::fmt_bytes(model.size_bytes),
                        if model.installed { "repair download" } else { "download" },
                        models_dir.display(),
                        model.url.as_deref().unwrap_or("catalog"),
                        model.licence
                    ),
                    Tone::Info,
                );
                let task_id = id.clone();
                cx.spawn(async move |this: gpui::WeakEntity<Shell>, cx: &mut AsyncApp| {
                    loop {
                        let mut finished = false;
                        loop {
                            match events.try_recv() {
                                Ok(prefs::DownloadMessage::Progress(p)) => {
                                    if this.update(cx, |s, cx| s.on_download_progress(&task_id, token, p, cx)).is_err() {
                                        return;
                                    }
                                }
                                Ok(prefs::DownloadMessage::Finished { success, code, stderr, cancelled }) => {
                                    if this.update(cx, |s, cx| s.on_download_finished(&task_id, token, success, code, stderr, cancelled, cx)).is_err() {
                                        return;
                                    }
                                    finished = true;
                                    break;
                                }
                                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                    finished = true;
                                    break;
                                }
                            }
                        }
                        if finished {
                            break;
                        }
                        cx.background_executor().timer(Duration::from_millis(60)).await;
                    }
                })
                .detach();
            }
            Err(e) => self.report_error("SPEECH", e, vec![]),
        }
        self.refresh(cx);
    }

    fn on_download_progress(&mut self, id: &str, token: u64, p: prefs::DownloadProgress, cx: &mut Context<Self>) {
        let Some(job) = self.downloads.get_mut(id).filter(|j| j.token == token) else { return };
        if job.cancelling {
            return;
        }
        if p.total > 0 {
            job.total = p.total;
        }
        if p.downloaded > 0 {
            job.downloaded = p.downloaded;
        }
        if !p.status.is_empty() {
            job.status = p.status;
        }
        if let Some(err) = p.error {
            job.error = Some(err);
            job.status = "failed".into();
        }
        if p.done {
            if job.total == 0 {
                job.total = job.downloaded;
            }
            job.downloaded = job.total;
            job.status = "complete — verifying/installing".into();
        }
        self.refresh(cx);
    }

    fn on_download_finished(
        &mut self,
        id: &str,
        token: u64,
        success: bool,
        code: Option<i32>,
        stderr: String,
        cancelled: bool,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.downloads.get(id), Some(j) if j.token == token) {
            return;
        }
        // When cancellation is in flight, the background cancel worker reports the cleanup/kill
        // outcome and removes the job; the reader's cancelled finish must not remove it early
        // (one-at-a-time guard and the disabled Cancelling… control stay in place until then).
        if matches!(self.downloads.get(id), Some(j) if j.cancelling) {
            return;
        }
        let Some(job) = self.downloads.remove(id) else { return };
        if cancelled {
            self.refresh(cx);
            return;
        }
        if success {
            self.refresh_speech(cx);
            let installed = match &self.speech {
                SpeechState::Ready { models, .. } => models.iter().find(|m| m.id == id).map(|m| (m.name.clone(), m.installed)),
                _ => None,
            };
            match installed {
                Some((name, true)) => self.echo(format!("SPEECH: '{name}' downloaded and installed — click Set active to use it."), Tone::Success),
                Some((name, false)) => self.report_error(
                    "SPEECH",
                    format!("download of '{name}' exited 0 but the catalog still reports it as missing — press Refresh to re-check"),
                    vec![],
                ),
                None => self.echo(format!("SPEECH: download of '{id}' finished — speech service status refreshed."), Tone::Info),
            }
        } else {
            let err = if !stderr.trim().is_empty() {
                stderr
            } else if let Some(e) = job.error.clone() {
                e
            } else {
                format!("exit code {}", code.map(|c| c.to_string()).unwrap_or_else(|| "none".into()))
            };
            let msg = format!("download of '{id}' failed: {err}");
            self.last_download_error = Some((id.to_string(), msg.clone()));
            self.report_error("SPEECH", msg, vec![]);
            self.refresh_speech(cx);
        }
        self.refresh(cx);
    }

    fn pref_cancel(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(job) = self.downloads.get_mut(&id) else {
            self.echo(format!("SPEECH: no active download for '{id}'."), Tone::Normal);
            self.refresh(cx);
            return;
        };
        if job.cancelling {
            self.echo(format!("SPEECH: cancellation of '{id}' is already in progress — waiting for scarpa-speech."), Tone::Normal);
            self.refresh(cx);
            return;
        }
        job.cancel.store(true, Ordering::Relaxed);
        job.cancelling = true;
        job.status = "cancelling…".into();
        let token = job.token;
        let model_name = job.model_name.clone();
        let exe = job.exe.clone();
        let models_dir = job.models_dir.clone();
        let child = job.child.clone();
        let task_id = id.clone();
        self.echo(
            format!("SPEECH: cancelling download of '{model_name}' ({id}) — requesting scarpa-speech models cancel; waiting up to 600 ms for a clean exit before killing the child."),
            Tone::Normal,
        );
        // Never block the UI thread on the subprocess, the child mutex, or the grace period:
        // the cooperative cancel + grace wait + fallback kill run on a worker thread and report
        // back through a channel drained by the foreground timer below.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let outcome = prefs::cancel_download_blocking(&exe, &models_dir, &id, &child, Duration::from_millis(600));
            let _ = tx.send(outcome);
        });
        cx.spawn(async move |this: gpui::WeakEntity<Shell>, cx: &mut AsyncApp| {
            loop {
                match rx.try_recv() {
                    Ok(outcome) => {
                        let _ = this.update(cx, |s, cx| s.on_cancel_finished(&task_id, token, outcome, cx));
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor().timer(Duration::from_millis(60)).await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        let _ = this.update(cx, |s, cx| s.on_cancel_worker_lost(&task_id, token, cx));
                        break;
                    }
                }
            }
        })
        .detach();
        self.refresh(cx);
    }

    fn on_cancel_finished(&mut self, id: &str, token: u64, outcome: prefs::CancelOutcome, cx: &mut Context<Self>) {
        if !matches!(self.downloads.get(id), Some(j) if j.token == token) {
            return;
        }
        let Some(job) = self.downloads.remove(id) else { return };
        match outcome.cleanup {
            Ok(()) => {
                if outcome.exited_on_own {
                    self.echo(
                        format!("SPEECH: download of '{}' cancelled — models cancel requested; child exited and scarpa-speech cleaned the partial file.", job.model_name),
                        Tone::Normal,
                    )
                } else {
                    self.echo(
                        format!("SPEECH: download of '{}' cancelled — models cancel requested; child killed after grace period (check models status if a .part file remains).", job.model_name),
                        Tone::Normal,
                    )
                }
            }
            Err(e) => self.report_error(
                "SPEECH",
                format!(
                    "download of '{}' stopped (child {}), but cleaning the partial file via 'scarpa-speech models cancel {id}' failed: {e}",
                    job.model_name,
                    if outcome.exited_on_own { "exited" } else { "killed" }
                ),
                vec![],
            ),
        }
        self.refresh_speech(cx);
        self.refresh(cx);
    }

    fn on_cancel_worker_lost(&mut self, id: &str, token: u64, cx: &mut Context<Self>) {
        if !matches!(self.downloads.get(id), Some(j) if j.token == token) {
            return;
        }
        self.downloads.remove(id);
        self.report_error(
            "SPEECH",
            format!("cancel worker for '{id}' ended unexpectedly — the child may still be running; press Refresh status and check scarpa-speech models status."),
            vec![],
        );
        self.refresh(cx);
    }

    fn pref_set_active(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.downloads.is_empty() {
            self.report_error(
                "SPEECH",
                format!("cannot change the active model to '{id}' while a download is in progress — wait for it to finish or cancel it first"),
                vec![],
            );
            self.refresh(cx);
            return;
        }
        let (exe, model) = match &self.speech {
            SpeechState::Ready { exe, models, .. } => (exe.clone(), models.iter().find(|m| m.id == id).cloned()),
            _ => {
                let msg = self.speech_unavailable_message();
                self.report_error("SPEECH", format!("cannot set active model '{id}': {msg}"), vec![]);
                self.refresh(cx);
                return;
            }
        };
        let Some(model) = model else {
            self.report_error("SPEECH", format!("no speech model '{id}' in the catalog"), vec![]);
            self.refresh(cx);
            return;
        };
        if !model.installed {
            self.report_error("SPEECH", format!("speech model '{id}' is not installed — download it before making it active"), vec![]);
            self.refresh(cx);
            return;
        }
        if !model.file_present {
            self.report_error(
                "SPEECH",
                format!(
                    "cannot set '{id}' active — its model file is missing or its size does not match the recorded size (file_present:false); re-download to repair it first"
                ),
                vec![],
            );
            self.refresh(cx);
            return;
        }
        let models_dir = prefs::effective_models_dir(self.settings.models_dir.as_deref());
        match prefs::set_active_model(&exe, &models_dir, &id) {
            Ok(()) => {
                self.settings.speech.model_id = id.clone();
                self.echo(format!("SPEECH: active model set to '{}' ({id}).", model.name), Tone::Success);
                self.refresh_speech(cx);
                self.persist_settings(cx);
            }
            Err(e) => {
                self.report_error("SPEECH", e, vec![]);
                self.refresh(cx);
            }
        }
    }

    fn pref_remove(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.downloads.is_empty() {
            let same = self.downloads.contains_key(&id);
            let msg = if same {
                format!("cancel the active download of '{id}' before removing it")
            } else {
                format!("cannot remove model '{id}' while a download is in progress — wait for it to finish or cancel it first")
            };
            self.report_error("SPEECH", msg, vec![]);
            self.refresh(cx);
            return;
        }
        let (exe, old_models, old_status) = match &self.speech {
            SpeechState::Ready { exe, models, status, .. } => (exe.clone(), models.clone(), status.clone()),
            _ => {
                let msg = self.speech_unavailable_message();
                self.report_error("SPEECH", format!("cannot remove model '{id}': {msg}"), vec![]);
                self.refresh(cx);
                return;
            }
        };
        let removed_was_active = prefs::cli_active_id(&old_models, &old_status).as_deref() == Some(id.as_str());
        let models_dir = prefs::effective_models_dir(self.settings.models_dir.as_deref());
        match prefs::remove_model(&exe, &models_dir, &id) {
            Ok(()) => {
                let mut active_note = String::new();
                let mut changed = false;
                if self.settings.speech.model_id == id {
                    // Never silently fall back to another model the user did not pick: clear and
                    // persist the selection BEFORE refreshing speech state so selected-model
                    // derivation cannot push a stale SelectedUnavailable/Inbox warning for the
                    // model that was just removed.
                    self.settings.speech.model_id.clear();
                    active_note = " — selected model cleared, no active model selected; choose Set active on another installed model if you want one".to_string();
                    changed = true;
                } else if removed_was_active {
                    active_note = " — the removed model was active; your selected model is unchanged (check the selected model state)".to_string();
                }
                if changed {
                    match prefs::save_settings(&self.settings_path, &self.settings) {
                        Ok(()) => self.settings_error = None,
                        Err(e) => {
                            self.settings_error = Some(e.clone());
                            self.report_error("SETTINGS", e, vec![]);
                        }
                    }
                }
                self.echo(format!("SPEECH: removed model '{id}'{active_note}."), Tone::Success);
                self.refresh_speech(cx);
            }
            Err(e) => {
                self.report_error("SPEECH", e, vec![]);
                self.refresh(cx);
            }
        }
    }

    fn pref_set_language(&mut self, lang: SpeechLanguage, cx: &mut Context<Self>) {
        if self.settings.speech.language == lang {
            return;
        }
        self.settings.speech.language = lang;
        self.echo(format!("PREFERENCES: recognition language = {} ({}).", lang.label(), lang.id()), Tone::Info);
        self.persist_settings(cx);
    }

    fn pref_set_cleanup(&mut self, style: CleanupStyle, cx: &mut Context<Self>) {
        if self.settings.speech.cleanup_style == style {
            return;
        }
        self.settings.speech.cleanup_style = style;
        self.echo(format!("PREFERENCES: cleanup style = {} ({}).", style.label(), style.id()), Tone::Info);
        self.persist_settings(cx);
    }

    fn pref_edit_vocab(&mut self, cx: &mut Context<Self>) {
        self.prefs_vocab_edit = true;
        self.kb_focus = None;
        self.echo("PREFERENCES: type the vocabulary note in the command line and press Enter (Esc cancels).", Tone::Normal);
        self.refresh(cx);
    }

    fn pref_clear_vocab(&mut self, cx: &mut Context<Self>) {
        if self.settings.speech.vocabulary_note.trim().is_empty() {
            return;
        }
        self.settings.speech.vocabulary_note.clear();
        self.echo("PREFERENCES: vocabulary note cleared.", Tone::Info);
        self.persist_settings(cx);
    }

    fn pref_toggle_speaking(&mut self, cx: &mut Context<Self>) {
        self.settings.voice.enabled = !self.settings.voice.enabled;
        self.echo(
            format!(
                "PREFERENCES: speaking preference {} — playback is not wired in this shell yet; the setting is saved for the speech pipeline.",
                on_word(self.settings.voice.enabled)
            ),
            Tone::Info,
        );
        self.persist_settings(cx);
    }

    fn pref_open_folder(&mut self, cx: &mut Context<Self>) {
        let dir = prefs::effective_models_dir(self.settings.models_dir.as_deref());
        if let Err(e) = fs::create_dir_all(&dir) {
            self.report_error("STORAGE", format!("cannot create models folder {}: {e}", dir.display()), vec![]);
            self.refresh(cx);
            return;
        }
        let spawned = std::process::Command::new(crate::platform::CURRENT.folder_open_program())
            .arg(&dir)
            .spawn();
        match spawned {
            Ok(_) => self.echo(format!("STORAGE: opened models folder {}", dir.display()), Tone::Success),
            Err(e) => self.report_error("STORAGE", format!("cannot open models folder {}: {e}", dir.display()), vec![]),
        }
        self.refresh(cx);
    }

    fn pref_copy_path(&mut self, cx: &mut Context<Self>) {
        let dir = prefs::effective_models_dir(self.settings.models_dir.as_deref());
        let text = dir.to_string_lossy().to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.echo(format!("STORAGE: models folder path copied to clipboard: {text}"), Tone::Success);
        self.refresh(cx);
    }

    fn set_view_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        match mode {
            ViewMode::Model => self.switch_space(EntitySpace::Model, cx),
            ViewMode::Paper => {
                let n = self.plan.sheets.len();
                if n == 0 {
                    return;
                }
                let idx = self.last_sheet.min(n - 1);
                self.switch_space(EntitySpace::Sheet(idx), cx);
            }
        }
    }

    /// Scroll the view tab strip horizontally by `dx` pixels (negative = right), clamped to
    /// the overflow range reported by GPUI. Used by the `‹`/`›` overflow buttons.
    fn scroll_view_tabs(&mut self, dx: f32) {
        let offset = self.tab_scroll.offset().x.as_f32();
        let max_x = self.tab_scroll.max_offset().x.as_f32();
        let next = tab_scroll_target(offset, max_x, dx);
        self.tab_scroll.set_offset(Point::new(px(next), px(0.0)));
    }

    /// Create a default-paper sheet through `sheet.create` with the next free `layoutN` id.
    fn ui_new_sheet(&mut self, cx: &mut Context<Self>) {
        if !self.core.supports("sheet.create") {
            self.report_error("SHEET", self.core.missing_message("sheet.create"), vec![]);
            self.refresh(cx);
            return;
        }
        let mut n = self.plan.sheets.len() + 1;
        let id = loop {
            let cand = format!("layout{n}");
            if self.plan.sheets.iter().all(|s| s.id != cand) {
                break cand;
            }
            n += 1;
        };
        let name = format!("Layout{n}");
        let args = json!({"id": id, "name": name});
        let tpl = format!("SHEET: '{}' created — empty sheet, no viewports yet", name);
        if self.apply_edit("SHEET", vec![("sheet.create".into(), args)], None, &tpl).is_some() {
            if let Some(idx) = self.plan.sheets.iter().position(|s| s.id == id) {
                self.switch_space(EntitySpace::Sheet(idx), cx);
            }
        }
        self.refresh(cx);
    }

    fn ui_save(&mut self, cx: &mut Context<Self>) {
        if self.home {
            self.home_refuse_plan("SAVE", cx);
            return;
        }
        if let Some(p) = self.doc_path.clone() {
            self.save_to(&p, cx);
        } else {
            self.ui_save_as_dialog(cx);
        }
    }

    fn ui_save_as_dialog(&mut self, cx: &mut Context<Self>) {
        self.ui_save_as_dialog_then(cx, false);
    }

    /// Save As; when `continue_pending` is true and the save succeeds, immediately apply
    /// the pending unsaved-changes action. Cancelling or failing leaves the strip pending.
    fn ui_save_as_dialog_then(&mut self, cx: &mut Context<Self>, continue_pending: bool) {
        let dir = self
            .doc_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| self.core.work_dir.clone());
        let suggested = self
            .doc_path
            .as_ref()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| format!("{}.scarpa", sanitize_stem(&self.plan.name)));
        let rx = cx.prompt_for_new_path(&dir, Some(&suggested));
        cx.spawn(async move |this: gpui::WeakEntity<Shell>, cx: &mut AsyncApp| {
            match rx.await {
                Ok(Ok(Some(path))) => {
                    let _ = this.update(cx, |this, cx| {
                        this.save_to(&path, cx);
                        if continue_pending && !this.dirty && this.pending_confirm.is_some() {
                            this.confirm_pending(cx);
                        }
                    });
                }
                Ok(Ok(None)) => {
                    if continue_pending {
                        let _ = this.update(cx, |this, cx| {
                            if this.pending_confirm.is_some() {
                                this.echo("SAVE: Save As cancelled — unsaved-changes prompt still open.", Tone::Normal);
                                this.refresh(cx);
                            }
                        });
                    }
                }
                Ok(Err(e)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.echo(format!("SAVE: dialog failed ({e}) — type SAVE path\\plan.scarpa instead."), Tone::Error);
                        this.refresh(cx);
                    });
                }
                Err(_) => {}
            }
        })
        .detach();
    }

    fn ui_open_dialog(&mut self, cx: &mut Context<Self>) {
        let start_dir = self
            .doc_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .or_else(|| std::env::current_dir().ok());
        let _ = start_dir;
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open .scarpa plan".into()),
        });
        cx.spawn(async move |this: gpui::WeakEntity<Shell>, cx: &mut AsyncApp| {
            match rx.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        let _ = this.update(cx, |this, cx| this.request_open(&path, cx));
                    }
                }
                Ok(Ok(None)) => {}
                Ok(Err(e)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.echo(format!("OPEN: dialog failed ({e}) — type OPEN path\\plan.scarpa instead."), Tone::Error);
                        this.refresh(cx);
                    });
                }
                Err(_) => {}
            }
        })
        .detach();
    }

    fn inbox_row_click(&mut self, seq: u64, cx: &mut Context<Self>) {
        let Some(entry) = self.inbox.iter().find(|e| e.seq == seq).cloned() else { return };
        let existing: Vec<String> = entry.affected.iter().filter(|id| self.plan.entity(id).is_some()).cloned().collect();
        if existing.is_empty() {
            self.echo(format!("Inbox #{}: no plan entity to highlight for this item.", entry.seq), Tone::Normal);
        } else {
            let mut spaces: Vec<EntitySpace> = Vec::new();
            for id in &existing {
                if let Some(sp) = self.plan.entity_space(id) {
                    if !spaces.contains(&sp) {
                        spaces.push(sp);
                    }
                }
            }
            if spaces.len() == 1 && spaces[0] != self.active_space {
                let sp = spaces[0];
                if matches!(sp, EntitySpace::Model) || matches!(sp, EntitySpace::Sheet(i) if i < self.plan.sheets.len()) {
                    self.switch_space(sp, cx);
                }
            }
            self.selection = existing.clone();
            if let Some((mn, mx)) = self.plan.selection_bounds_in(self.active_space, &existing) {
                center_on_bounds(&mut self.camera, mn, mx);
            }
            self.echo(format!("Inbox #{}: highlighted {} — grips and primary outline show the target.", entry.seq, existing.join(", ")), Tone::Info);
        }
        self.refresh(cx);
    }

    fn on_ui(&mut self, action: UiAction, cx: &mut Context<Self>) {
        // While the unsaved-changes strip is up, ONLY its three actions may run. Every QAT,
        // ribbon, palette, picker and focus-ring click funnels through here.
        if self.pending_confirm.is_some()
            && !matches!(action, UiAction::ConfirmDiscard | UiAction::CancelPending | UiAction::SaveThenPending)
        {
            self.pending_blocks("using other controls", cx);
            return;
        }
        if self.home && !home_action_allowed(&action) {
            self.home_refuse_plan("plan action", cx);
            return;
        }
        match action {
            UiAction::New => self.request_new(cx),
            UiAction::OpenDialog => self.ui_open_dialog(cx),
            UiAction::HomeOpenSubmit => {
                let path = self.path_input.read(cx).value();
                self.home_submit_open(path, cx);
            }
            UiAction::HomeOpenExample(i) => {
                if let Some((entry, path)) = self.gallery.resolve_index(i).map(|(e, p)| (e.clone(), p)) {
                    self.open_example_path(&path, &entry.title, cx);
                } else {
                    self.report_error("OPEN", format!("example #{i} is not in the current gallery — press HOME to refresh examples"), vec![]);
                    self.refresh(cx);
                }
            }
            UiAction::HomeOpenRecent(path) => {
                self.path_input.update(cx, |p, cx| p.set_value(path.clone(), None, cx));
                self.home_submit_open(path, cx);
            }
            UiAction::HomeClearRecent => {
                if self.settings.recent_plans.is_empty() {
                    self.echo("HOME: recent plans is already empty.", Tone::Normal);
                    self.refresh(cx);
                } else {
                    self.settings.recent_plans.clear();
                    match prefs::save_settings(&self.settings_path, &self.settings) {
                        Ok(()) => self.settings_error = None,
                        Err(e) => {
                            self.settings_error = Some(e.clone());
                            self.report_error("SETTINGS", e, vec![]);
                        }
                    }
                    self.echo("HOME: recent plans cleared.", Tone::Info);
                    self.refresh(cx);
                }
            }
            UiAction::ConfirmDiscard => self.confirm_pending(cx),
            UiAction::CancelPending => self.cancel_pending(cx),
            UiAction::SaveThenPending => self.save_then_pending(cx),
            UiAction::Save => self.ui_save(cx),
            UiAction::SaveAs => self.ui_save_as_dialog(cx),
            UiAction::Plot => self.plot_to_svg(None, None, cx),
            UiAction::Undo => self.do_undo(cx),
            UiAction::Redo => self.do_redo(cx),
            UiAction::ThemeToggle => {
                let m = self.theme.mode.toggle();
                self.set_theme(m, cx);
            }
            UiAction::TogglePreferences => self.toggle_preferences(cx),
            UiAction::ClosePreferences => self.close_preferences(cx),
            UiAction::PrefRefreshSpeech => {
                self.refresh_speech(cx);
                self.echo("PREFERENCES: speech service status refreshed.", Tone::Info);
                self.refresh(cx);
            }
            UiAction::PrefSetTheme(mode) => self.set_theme(mode, cx),
            UiAction::PrefSetLanguage(lang) => self.pref_set_language(lang, cx),
            UiAction::PrefSetCleanup(style) => self.pref_set_cleanup(style, cx),
            UiAction::PrefEditVocabulary => self.pref_edit_vocab(cx),
            UiAction::PrefClearVocabulary => self.pref_clear_vocab(cx),
            UiAction::PrefToggleSpeaking => self.pref_toggle_speaking(cx),
            UiAction::PrefDownload(id) => self.pref_download(id, cx),
            UiAction::PrefCancel(id) => self.pref_cancel(id, cx),
            UiAction::PrefRemove(id) => self.pref_remove(id, cx),
            UiAction::PrefSetActive(id) => self.pref_set_active(id, cx),
            UiAction::PrefOpenFolder => self.pref_open_folder(cx),
            UiAction::PrefCopyPath => self.pref_copy_path(cx),
            UiAction::SetTab(tab) => {
                self.ribbon_tab = tab;
                if self.clean_screen {
                    self.clean_screen = false;
                }
                self.refresh(cx);
            }
            UiAction::RunCmd(name) => {
                // Ribbon tool buttons use the same typed command path the agent/human share.
                match name {
                    "LINE" | "PLINE" | "ARC" | "CIRCLE" | "ELLIPSE" | "SPLINE" | "RECTANG" | "TEXT" | "PAN" => {
                        self.start_tool(name);
                    }
                    _ => self.execute_command_line(name, cx),
                }
                self.refresh(cx);
            }
            UiAction::ZoomExtents => {
                if self.fit_camera() {
                    self.echo(format!("ZOOM: extents ({})", self.camera.scale_label()), Tone::Info);
                }
                self.refresh(cx);
            }
            UiAction::ZoomIn => {
                self.zoom_center(1.25);
                self.refresh(cx);
            }
            UiAction::ZoomOut => {
                self.zoom_center(0.8);
                self.refresh(cx);
            }
            UiAction::Toggle(kind) => self.ui_toggle(kind, cx),
            UiAction::PolarStep(step) => {
                self.polar_step = step;
                self.polar = true;
                self.echo(format!("POLAR: on — {step:.0}° tracking"), Tone::Info);
                self.refresh(cx);
            }
            UiAction::SetViewMode(mode) => self.set_view_mode(mode, cx),
            UiAction::SetSpace(space) => self.switch_space(space, cx),
            UiAction::NewSheet => self.ui_new_sheet(cx),
            UiAction::ScrollTabs(dx) => {
                self.scroll_view_tabs(dx);
                self.refresh(cx);
            }
            UiAction::Palette(kind) => {
                if self.clean_screen {
                    self.clean_screen = false;
                }
                match kind {
                    PaletteKind::Properties => self.open_properties = !self.open_properties,
                    PaletteKind::Layers => self.open_layers = !self.open_layers,
                    PaletteKind::Proposals => self.open_proposals = !self.open_proposals,
                    PaletteKind::Inbox => self.open_inbox = !self.open_inbox,
                }
                self.refresh(cx);
            }
            UiAction::HistoryToggle => {
                self.history_open = !self.history_open;
                self.refresh(cx);
            }
            UiAction::RegisterToggle => {
                self.register_popup = !self.register_popup;
                self.refresh(cx);
            }
            UiAction::InboxAck(seq) => {
                self.inbox.retain(|e| e.seq != seq);
                self.refresh(cx);
            }
            UiAction::InboxClear => {
                let n = self.inbox.len();
                self.inbox.clear();
                self.echo(format!("INBOX: {n} item(s) cleared after review."), Tone::Info);
                self.refresh(cx);
            }
            UiAction::InboxFilter(f) => {
                self.inbox_filter = f;
                self.refresh(cx);
            }
            UiAction::InboxRow(seq) => self.inbox_row_click(seq, cx),
            UiAction::LayerCurrent(name) => {
                if self.plan.layer(&name).is_some() {
                    self.current_layer = name.clone();
                    self.echo(format!("LAYER: current = {name} (new geometry is drawn on it)"), Tone::Info);
                }
                self.refresh(cx);
            }
            UiAction::LayerToggleVisible(name) => {
                if let Some(l) = self.plan.layer(&name).cloned() {
                    let msg_dummy = String::new();
                    let _ = msg_dummy;
                    if !self.core.supports("layer.set") {
                        self.report_error("LAYER", self.core.missing_message("layer.set"), vec![]);
                    } else {
                        let args = json!({"name": name, "visible": !l.visible});
                        let tpl = format!("LAYER: {name} {}", if l.visible { "turned off (hidden)" } else { "turned on" });
                        self.apply_edit("LAYER", vec![("layer.set".into(), args)], Some(self.selection.clone()), &tpl);
                    }
                }
                self.refresh(cx);
            }
            UiAction::LayerToggleLocked(name) => {
                if let Some(l) = self.plan.layer(&name).cloned() {
                    if !self.core.supports("layer.set") {
                        self.report_error("LAYER", self.core.missing_message("layer.set"), vec![]);
                    } else {
                        let args = json!({"name": name, "locked": !l.locked});
                        let tpl = format!("LAYER: {name} {}", if l.locked { "unlocked" } else { "locked" });
                        self.apply_edit("LAYER", vec![("layer.set".into(), args)], Some(self.selection.clone()), &tpl);
                    }
                }
                self.refresh(cx);
            }
            UiAction::SelectEntity(id) => {
                if let Some(sp) = self.plan.entity_space(&id) {
                    if sp != self.active_space {
                        self.switch_space(sp, cx);
                    }
                    self.selection = vec![id.clone()];
                    self.echo(format!("SELECT: {id} (from palette) — grips visible"), Tone::Info);
                }
                self.refresh(cx);
            }
            UiAction::ZoomEntity(id) => {
                let Some((sp, e)) = self.plan.entity_location(&id).map(|(sp, e)| (sp, e.clone())) else {
                    self.refresh(cx);
                    return;
                };
                if sp != self.active_space {
                    self.switch_space(sp, cx);
                }
                let (mn, mx) = crate::model::entity_aabb(&e);
                self.selection = vec![id.clone()];
                center_on_bounds(&mut self.camera, mn, mx);
                self.echo(format!("SELECT: {id} — view centred on its extent"), Tone::Info);
                self.refresh(cx);
            }
            UiAction::AcceptOne(id) => {
                self.accept_ids(vec![id], false);
                self.refresh(cx);
            }
            UiAction::AcceptAll => {
                self.cmd_accept("all");
                self.refresh(cx);
            }
            UiAction::CyclePick(id) => {
                self.cycle_picker = None;
                if let Some(sp) = self.plan.entity_space(&id) {
                    if sp != self.active_space {
                        self.switch_space(sp, cx);
                    }
                    self.selection = vec![id.clone()];
                    self.echo(format!("SELECT: {id} (selection cycling)"), Tone::Info);
                }
                self.refresh(cx);
            }
            UiAction::CopyRegister => {
                let line = self.report.register.full_line();
                cx.write_to_clipboard(ClipboardItem::new_string(line.clone()));
                self.echo(format!("REGISTER copied to clipboard: {line}"), Tone::Success);
                self.refresh(cx);
            }
            UiAction::CleanToggle => {
                self.clean_screen = !self.clean_screen;
                self.echo(format!("CLEAN SCREEN: {}", if self.clean_screen { "on — ribbon and palettes hidden" } else { "off" }), Tone::Info);
                self.refresh(cx);
            }
        }
        if self.kb_focus.is_some() {
            let len = focus_items(self).len();
            let i = self.kb_focus.unwrap_or(0);
            self.kb_focus = if len == 0 { None } else { Some(i.min(len - 1)) };
        }
    }

    // --------------------------------------------------- pointer / wheel / keys ----

    fn cursor_opts(&self, shift_held: bool) -> CursorOpts {
        let effective_ortho = self.ortho != shift_held;
        CursorOpts {
            osnap: self.osnap,
            snap: self.snap,
            ortho: effective_ortho,
            polar: self.polar && !effective_ortho,
            polar_step_deg: self.polar_step,
            otrack: self.otrack,
            grid_step: self.camera.adaptive_step(10.0),
            snap_tol: SNAP_RADIUS_PX / self.camera.px_per_mm,
            align_tol: ALIGN_RADIUS_PX / self.camera.px_per_mm,
        }
    }

    fn update_pointer_at(&mut self, pos: Point<Pixels>, shift_held: bool) {
        let Some(v) = self.viewport else {
            self.pointer = Some(pos);
            return;
        };
        self.pointer = Some(pos);
        let sx = pos.x.as_f32();
        let sy = pos.y.as_f32();
        let raw = self.camera.screen_to_world(sx, sy, &v);
        let needs_point = self.tool_needs_point();
        if needs_point {
            let base = self.tool_base();
            let opts = self.cursor_opts(shift_held);
            let tracking = self.tracking_points.clone();
            let space = self.active_space;
            let state: CursorState = drafting::resolve_cursor_in(&self.plan, space, raw, base, &tracking, &opts);
            self.pointer_world = Some(state.point);
            self.snapped = state.snap.clone();
            self.polar_guide = state.polar_guide.clone();
            self.tracking_guides = state.tracking_guide.clone().into_iter().collect();
            if let Some(s) = &state.snap {
                if self.otrack && base.is_some() {
                    let p = s.point;
                    if !self.tracking_points.iter().any(|t| t.distance(p) < 1e-6) {
                        self.tracking_points.push(p);
                        if self.tracking_points.len() > 4 {
                            self.tracking_points.remove(0);
                        }
                    }
                }
            }
            self.hover = None;
        } else {
            self.pointer_world = Some(raw);
            self.snapped = None;
            self.polar_guide = None;
            self.tracking_guides.clear();
            // Hover only while idle or selecting objects for a modify command.
            let hoverable = matches!(self.active_tool, None | Some(ActiveTool::SelectForModify { .. }));
            self.hover = if hoverable {
                let tol = PICK_RADIUS_PX / self.camera.px_per_mm;
                let space = self.active_space;
                self.plan.hit_test_in(space, raw, tol).map(|s| s.to_string())
            } else {
                None
            };
        }
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_confirm.is_some() {
            // The unsaved-changes strip is up: freeze viewport hover/pan/marquee until resolved.
            return;
        }
        self.shift_held = ev.modifiers.shift;
        let pos = ev.position;
        let Some(v) = self.viewport else {
            self.pointer = Some(pos);
            return;
        };
        if let Some(last) = self.pan_drag {
            self.camera.pan_by_screen(pos.x.as_f32() - last.x.as_f32(), pos.y.as_f32() - last.y.as_f32());
            self.pan_drag = Some(pos);
            self.pointer = Some(pos);
            let raw = self.camera.screen_to_world(pos.x.as_f32(), pos.y.as_f32(), &v);
            self.pointer_world = Some(raw);
            self.hover = None;
            self.refresh(cx);
            return;
        }
        if let Some(m) = &mut self.marquee {
            m.current = pos;
            let dx = pos.x.as_f32() - m.start.x.as_f32();
            let dy = pos.y.as_f32() - m.start.y.as_f32();
            if (dx * dx + dy * dy).sqrt() > 4.0 {
                m.active = true;
            }
            self.pointer = Some(pos);
            let raw = self.camera.screen_to_world(pos.x.as_f32(), pos.y.as_f32(), &v);
            self.pointer_world = Some(raw);
            self.hover = None;
            self.refresh(cx);
            return;
        }
        self.update_pointer_at(pos, self.shift_held);
        self.refresh(cx);
    }

    fn on_mouse_down_left(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Clicking the drawing keeps the command line as the typing surface.
        let focus = self.command.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
        if self.pending_confirm.is_some() {
            // The unsaved-changes strip needs an explicit Y/N or button; viewport clicks wait.
            return;
        }
        let pos = ev.position;
        let shift = ev.modifiers.shift;
        self.update_pointer_at(pos, shift);
        self.register_popup = false;
        let Some(v) = self.viewport else { return };
        let raw = self.camera.screen_to_world(pos.x.as_f32(), pos.y.as_f32(), &v);

        if self.cycle_picker.is_some() {
            self.cycle_picker = None;
        }

        match self.active_tool.clone() {
            Some(ActiveTool::Pan) => {
                self.pan_drag = Some(pos);
                self.hover = None;
            }
            Some(ActiveTool::SelectForModify { .. }) => {
                let tol = PICK_RADIUS_PX / self.camera.px_per_mm;
                let space = self.active_space;
                let cands: Vec<String> = self.plan.hit_candidates_in(space, raw, tol).into_iter().map(|e| e.id.clone()).collect();
                if let Some(id) = cands.first() {
                    if shift {
                        if let Some(i) = self.selection.iter().position(|s| s == id) {
                            self.selection.remove(i);
                        } else {
                            self.selection.push(id.clone());
                        }
                    } else {
                        self.selection = vec![id.clone()];
                    }
                    self.echo(format!("SELECT: {} object(s) selected — Enter confirms", self.selection.len()), Tone::Info);
                }
            }
            Some(ActiveTool::ErasePick) | Some(ActiveTool::Trim { cutter: None }) | Some(ActiveTool::Extend { boundary: None }) => {
                let tol = PICK_RADIUS_PX / self.camera.px_per_mm;
                let pick_pt = raw;
                let space = self.active_space;
                match self.plan.hit_test_in(space, pick_pt, tol).map(|s| s.to_string()) {
                    Some(id) => self.tool_pick_entity(id, pick_pt, cx),
                    None => self.echo("No object under the pickbox — click closer to a stroke (Esc cancels).", Tone::Normal),
                }
            }
            Some(ActiveTool::Trim { cutter: Some(_) }) | Some(ActiveTool::Extend { boundary: Some(_) }) => {
                let tol = PICK_RADIUS_PX / self.camera.px_per_mm;
                let pick_pt = raw;
                let space = self.active_space;
                match self.plan.hit_test_in(space, pick_pt, tol).map(|s| s.to_string()) {
                    Some(id) => self.tool_pick_entity(id, pick_pt, cx),
                    None => self.echo("No object under the pickbox — click closer to the object (Esc cancels).", Tone::Normal),
                }
            }
            Some(ActiveTool::Offset { distance, target: None }) => {
                let tol = PICK_RADIUS_PX / self.camera.px_per_mm;
                let space = self.active_space;
                match self.plan.hit_test_in(space, raw, tol).map(|s| s.to_string()) {
                    Some(id) => self.tool_pick_entity(id, raw, cx),
                    None => self.echo("No object under the pickbox — click the object to offset (Esc cancels).", Tone::Normal),
                }
            }
            Some(ActiveTool::Offset { distance: Some(_), target: Some(_) }) => {
                let pt = self.current_cursor().unwrap_or(raw);
                self.tool_accept_point(pt, cx);
            }
            Some(ActiveTool::Text { pos: Some(_), .. }) => {
                // Text height/string are typed; clicks are ignored so focus stays on the line.
                self.echo("TEXT: type the height/string in the command line (Esc cancels).", Tone::Normal);
            }
            Some(_) if self.tool_needs_point() => {
                let pt = self.current_cursor().unwrap_or(raw);
                self.tool_accept_point(pt, cx);
            }
            Some(_) => {}
            None => {
                // Idle: defer click selection vs marquee until mouse-up/move.
                self.marquee = Some(MarqueeState { start: pos, current: pos, active: false, additive: shift });
            }
        }
        self.refresh(cx);
    }

    fn on_mouse_down_middle(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.command.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
        if self.pending_confirm.is_some() {
            return;
        }
        self.pan_drag = Some(ev.position);
        self.pointer = Some(ev.position);
        self.hover = None;
        self.marquee = None;
        self.register_popup = false;
        self.refresh(cx);
    }

    fn finish_idle_click(&mut self, pos: Point<Pixels>, shift: bool, cx: &mut Context<Self>) {
        let Some(v) = self.viewport else { return };
        let raw = self.camera.screen_to_world(pos.x.as_f32(), pos.y.as_f32(), &v);
        let tol = PICK_RADIUS_PX / self.camera.px_per_mm;
        let space = self.active_space;
        let cands: Vec<String> = self.plan.hit_candidates_in(space, raw, tol).into_iter().map(|e| e.id.clone()).collect();
        if cands.is_empty() {
            if !shift && !self.selection.is_empty() {
                self.selection.clear();
                self.echo("SELECT: cleared.", Tone::Normal);
            }
            self.cycle_picker = None;
            return;
        }
        if cands.len() > 1 && self.sel_cycle && !shift {
            self.cycle_picker = Some(CyclePicker { x: pos.x.as_f32(), y: pos.y.as_f32(), ids: cands.clone() });
            self.echo(format!("SELECT: {} overlapping objects — choose one from the selection cycling list.", cands.len()), Tone::Info);
            return;
        }
        let id = cands[0].clone();
        if shift {
            if let Some(i) = self.selection.iter().position(|s| *s == id) {
                self.selection.remove(i);
            } else {
                self.selection.push(id.clone());
            }
            self.echo(format!("SELECT: {} object(s) selected (Shift add/remove).", self.selection.len()), Tone::Info);
        } else {
            self.selection = vec![id.clone()];
            self.echo(format!("SELECT: {id} — grips visible; Shift-click adds/removes."), Tone::Info);
        }
    }

    fn on_mouse_up(&mut self, ev: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.pan_drag.take().is_some() {
            self.update_pointer_at(ev.position, ev.modifiers.shift);
            self.refresh(cx);
            return;
        }
        if let Some(m) = self.marquee.take() {
            if m.active {
                let Some(v) = self.viewport else { return };
                let a = self.camera.screen_to_world(m.start.x.as_f32(), m.start.y.as_f32(), &v);
                let b = self.camera.screen_to_world(m.current.x.as_f32(), m.current.y.as_f32(), &v);
                let crossing = m.current.x < m.start.x;
                let space = self.active_space;
                let ids = self.plan.marquee_select_in(space, a, b, crossing);
                let n = ids.len();
                if m.additive {
                    for id in ids {
                        if !self.selection.contains(&id) {
                            self.selection.push(id);
                        }
                    }
                } else {
                    self.selection = ids;
                }
                self.echo(
                    format!(
                        "SELECT: {n} object(s) {} ({})",
                        if m.additive { "added" } else { "selected" },
                        if crossing { "crossing — touches" } else { "window — encloses" }
                    ),
                    Tone::Info,
                );
            } else {
                self.finish_idle_click(ev.position, m.additive, cx);
            }
            self.refresh(cx);
        }
    }

    fn on_mouse_exit(&mut self, _ev: &MouseExitEvent, _window: &mut Window, cx: &mut Context<Self>) {
        // Keep an in-progress marquee/pan intact if the button capture continues; otherwise clear.
        if self.pan_drag.is_none() {
            self.pointer = None;
            if self.marquee.is_none() {
                self.hover = None;
                self.snapped = None;
                self.polar_guide = None;
                self.tracking_guides.clear();
                self.pointer_world = None;
            }
        }
        cx.notify();
    }

    fn on_scroll(&mut self, ev: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_confirm.is_some() {
            return;
        }
        let Some(v) = self.viewport else { return };
        let notches = match ev.delta {
            ScrollDelta::Lines(p) => f64::from(p.y),
            ScrollDelta::Pixels(p) => f64::from(p.y) / 40.0,
        };
        if notches == 0.0 || !notches.is_finite() {
            return;
        }
        self.camera.zoom_at(1.15_f64.powf(notches), ev.position.x.as_f32(), ev.position.y.as_f32(), &v);
        self.update_pointer_at(ev.position, self.shift_held);
        self.refresh(cx);
    }

    // Keyboard shortcuts land here from the root on_action handlers (bound to the command line context).
    fn shortcut_toggle(&mut self, kind: ToggleKind, cx: &mut Context<Self>) {
        self.ui_toggle(kind, cx);
    }

    // ------------------------------------------------------------- previews ----

    fn current_preview(&self) -> Vec<PreviewStroke> {
        let Some(tool) = &self.active_tool else { return Vec::new() };
        let Some(cur) = self.current_cursor() else { return Vec::new() };
        let mut out = Vec::new();
        match tool {
            ActiveTool::Line { base: Some(b) } => out.push(PreviewStroke { pts: vec![*b, cur], closed: false }),
            ActiveTool::Pline { pts } => {
                if !pts.is_empty() {
                    let mut v = pts.clone();
                    v.push(cur);
                    out.push(PreviewStroke { pts: v, closed: false });
                }
            }
            ActiveTool::Arc { mode, pts } => match mode {
                ArcMode::ThreePoint => {
                    if pts.len() == 1 {
                        out.push(PreviewStroke { pts: vec![pts[0], cur], closed: false });
                    } else if pts.len() == 2 {
                        if let Some((c, r, s, sw)) = arc_from_three_points(pts[0], pts[1], cur) {
                            out.push(PreviewStroke { pts: sample_arc(c, r, s, sw, 48), closed: false });
                        } else {
                            out.push(PreviewStroke { pts: vec![pts[0], pts[1], cur], closed: false });
                        }
                    }
                }
                ArcMode::CenterStartEnd => {
                    if pts.len() == 1 {
                        out.push(PreviewStroke { pts: vec![pts[0], cur], closed: false });
                    } else if pts.len() == 2 {
                        let c = pts[0];
                        let r = c.distance(pts[1]);
                        let start = pts[1].sub(c).angle_deg();
                        let sweep = norm_deg(cur.sub(c).angle_deg() - start);
                        let sw = if sweep < 1e-6 { 360.0 } else { sweep };
                        out.push(PreviewStroke { pts: sample_arc(c, r, start, sw, 48), closed: false });
                    }
                }
            },
            ActiveTool::Circle { center: Some(c) } => {
                let r = c.distance(cur);
                if r > 1e-6 {
                    out.push(PreviewStroke { pts: sample_arc(*c, r, 0.0, 360.0, 64), closed: false });
                } else {
                    out.push(PreviewStroke { pts: vec![*c, cur], closed: false });
                }
            }
            ActiveTool::Ellipse { center: Some(c), major: None } => out.push(PreviewStroke { pts: vec![*c, cur], closed: false }),
            ActiveTool::Ellipse { center: Some(c), major: Some(m) } => {
                let a = c.distance(*m);
                let rot = m.sub(*c).angle_deg();
                let b = c.distance(cur).min(a).max(1e-6);
                let tol = crate::viewport::display_tol(&self.camera);
                out.push(PreviewStroke { pts: flatten_ellipse_tol(*c, a, b, rot, 0.0, 360.0, tol), closed: false });
            }
            ActiveTool::Spline { pts } => {
                let mut all = pts.clone();
                all.push(cur);
                if all.len() >= 2 {
                    let degree = (all.len() - 1).min(3);
                    let tol = crate::viewport::display_tol(&self.camera);
                    out.push(PreviewStroke { pts: flatten_spline_tol(&all, degree, false, tol), closed: false });
                }
            }
            ActiveTool::Rect { first: Some(a) } => {
                let b = cur;
                out.push(PreviewStroke { pts: vec![*a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y)], closed: true });
            }
            ActiveTool::Text { pos: Some(p), height } => {
                let h = height.unwrap_or(DEFAULT_TEXT_HEIGHT_MM);
                let (a, b) = text_bbox(*p, h, "TEXT");
                out.push(PreviewStroke { pts: vec![a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y)], closed: true });
            }
            ActiveTool::Move { base: Some(b) } | ActiveTool::Copy { base: Some(b) } => {
                let d = cur.sub(*b);
                for id in &self.selection {
                    // Previews live in active-space coordinates; cross-space ids still transform
                    // through the backend but are not ghosted in a different coordinate space.
                    if self.plan.entity_space(id) != Some(self.active_space) {
                        continue;
                    }
                    if let Some(e) = self.plan.entity(id) {
                        let pts: Vec<Pt> = flatten_entity(e).into_iter().map(|p| p.add(d)).collect();
                        if pts.len() >= 2 {
                            out.push(PreviewStroke { pts, closed: false });
                        }
                    }
                }
            }
            ActiveTool::Rotate { base: Some(b) } => {
                let ang = cur.sub(*b).angle_deg().to_radians();
                let (cs, sn) = (ang.cos(), ang.sin());
                for id in &self.selection {
                    if self.plan.entity_space(id) != Some(self.active_space) {
                        continue;
                    }
                    if let Some(e) = self.plan.entity(id) {
                        let pts: Vec<Pt> = flatten_entity(e)
                            .into_iter()
                            .map(|p| {
                                let v = p.sub(*b);
                                Pt::new(b.x + v.x * cs - v.y * sn, b.y + v.x * sn + v.y * cs)
                            })
                            .collect();
                        if pts.len() >= 2 {
                            out.push(PreviewStroke { pts, closed: false });
                        }
                    }
                }
            }
            _ => {}
        }
        out
    }

    fn typed_command_text(&self, cx: &App) -> String {
        self.command.read(cx).text.clone()
    }

    // ------------------------------------------------------------- rendering ----

    fn selected_entity_for_props(&self) -> Option<&crate::model::Entity> {
        if self.selection.len() == 1 {
            self.plan.entity(&self.selection[0])
        } else {
            None
        }
    }
}

fn tool_name(t: &ActiveTool) -> &'static str {
    match t {
        ActiveTool::Line { .. } => "LINE",
        ActiveTool::Pline { .. } => "PLINE",
        ActiveTool::Arc { .. } => "ARC",
        ActiveTool::Circle { .. } => "CIRCLE",
        ActiveTool::Ellipse { .. } => "ELLIPSE",
        ActiveTool::Spline { .. } => "SPLINE",
        ActiveTool::Rect { .. } => "RECTANG",
        ActiveTool::Text { .. } => "TEXT",
        ActiveTool::Move { .. } => "MOVE",
        ActiveTool::Copy { .. } => "COPY",
        ActiveTool::Rotate { .. } => "ROTATE",
        ActiveTool::ErasePick => "ERASE",
        ActiveTool::Trim { .. } => "TRIM",
        ActiveTool::Extend { .. } => "EXTEND",
        ActiveTool::Offset { .. } => "OFFSET",
        ActiveTool::Pan => "PAN",
        ActiveTool::SelectForModify { kind } => modify_name(*kind),
    }
}

fn modify_name(k: ModifyKind) -> &'static str {
    match k {
        ModifyKind::Move => "MOVE",
        ModifyKind::Copy => "COPY",
        ModifyKind::Rotate => "ROTATE",
    }
}

fn toggle_name(k: ToggleKind) -> &'static str {
    match k {
        ToggleKind::Grid => "GRID",
        ToggleKind::Snap => "SNAP",
        ToggleKind::Ortho => "ORTHO",
        ToggleKind::Polar => "POLAR",
        ToggleKind::Osnap => "OSNAP",
        ToggleKind::Otrack => "OTRACK",
        ToggleKind::Dyn => "DYN",
        ToggleKind::Lineweight => "LWT",
        ToggleKind::Cycle => "CYCLE",
        ToggleKind::Isolate => "ISOLATE",
    }
}

actions!(
    scarpa_shell,
    [
        KeyGrid,
        KeySnap,
        KeyOrtho,
        KeyPolar,
        KeyOsnap,
        KeyOtrack,
        KeyDyn,
        KeyUndo,
        KeyRedo,
        KeySave,
        KeyOpen,
        KeyNew,
        KeyPlot,
        KeyClean,
        KeyZoomExtents,
        KeyHelp,
        KeyPreferences,
    ]
);

/// Global drafting shortcuts, bound while the command line has focus (it is the typing
/// surface for the shell). F-keys match AutoCAD: F3 OSNAP, F7 Grid, F8 Ortho, F9 Snap,
/// F10 Polar, F11 OTracking, F12 Dynamic Input; Ctrl+0 Clean Screen.
pub fn bind_shortcuts(cx: &mut App) {
    crate::path_input::bind_keys(cx);
    let ctx = Some(crate::command_line::KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("f3", KeyOsnap, ctx),
        KeyBinding::new("f7", KeyGrid, ctx),
        KeyBinding::new("f8", KeyOrtho, ctx),
        KeyBinding::new("f9", KeySnap, ctx),
        KeyBinding::new("f10", KeyPolar, ctx),
        KeyBinding::new("f11", KeyOtrack, ctx),
        KeyBinding::new("f12", KeyDyn, ctx),
        KeyBinding::new("f1", KeyHelp, ctx),
        KeyBinding::new("ctrl-z", KeyUndo, ctx),
        KeyBinding::new("ctrl-y", KeyRedo, ctx),
        KeyBinding::new("ctrl-shift-z", KeyRedo, ctx),
        KeyBinding::new("ctrl-s", KeySave, ctx),
        KeyBinding::new("ctrl-o", KeyOpen, ctx),
        KeyBinding::new("ctrl-n", KeyNew, ctx),
        KeyBinding::new("ctrl-p", KeyPlot, ctx),
        KeyBinding::new("ctrl-0", KeyClean, ctx),
        KeyBinding::new("ctrl-e", KeyZoomExtents, ctx),
        KeyBinding::new("ctrl-,", KeyPreferences, ctx),
    ]);
}

impl Shell {
    fn act_grid(&mut self, _: &KeyGrid, _w: &mut Window, cx: &mut Context<Self>) {
        self.ui_toggle(ToggleKind::Grid, cx);
    }
    fn act_snap(&mut self, _: &KeySnap, _w: &mut Window, cx: &mut Context<Self>) {
        self.ui_toggle(ToggleKind::Snap, cx);
    }
    fn act_ortho(&mut self, _: &KeyOrtho, _w: &mut Window, cx: &mut Context<Self>) {
        self.ui_toggle(ToggleKind::Ortho, cx);
    }
    fn act_polar(&mut self, _: &KeyPolar, _w: &mut Window, cx: &mut Context<Self>) {
        self.ui_toggle(ToggleKind::Polar, cx);
    }
    fn act_osnap(&mut self, _: &KeyOsnap, _w: &mut Window, cx: &mut Context<Self>) {
        self.ui_toggle(ToggleKind::Osnap, cx);
    }
    fn act_otrack(&mut self, _: &KeyOtrack, _w: &mut Window, cx: &mut Context<Self>) {
        self.ui_toggle(ToggleKind::Otrack, cx);
    }
    fn act_dyn(&mut self, _: &KeyDyn, _w: &mut Window, cx: &mut Context<Self>) {
        self.ui_toggle(ToggleKind::Dyn, cx);
    }
    fn act_undo(&mut self, _: &KeyUndo, _w: &mut Window, cx: &mut Context<Self>) {
        self.do_undo(cx);
    }
    fn act_redo(&mut self, _: &KeyRedo, _w: &mut Window, cx: &mut Context<Self>) {
        self.do_redo(cx);
    }
    fn act_save(&mut self, _: &KeySave, _w: &mut Window, cx: &mut Context<Self>) {
        if self.home {
            self.home_refuse_plan("SAVE", cx);
            return;
        }
        if self.pending_confirm.is_some() {
            // Ctrl+S on the unsaved-changes strip = "Save, then continue".
            self.save_then_pending(cx);
        } else {
            self.ui_save(cx);
        }
    }
    fn act_open(&mut self, _: &KeyOpen, _w: &mut Window, cx: &mut Context<Self>) {
        if self.pending_blocks("opening a file", cx) {
            return;
        }
        if self.home {
            self.echo("OPEN: type a path in the Open path field on Start, or pick an example. OS native open dialogs are deferred.", Tone::Normal);
            self.refresh(cx);
            return;
        }
        self.ui_open_dialog(cx);
    }
    fn act_new(&mut self, _: &KeyNew, _w: &mut Window, cx: &mut Context<Self>) {
        if self.pending_blocks("starting a new plan", cx) {
            return;
        }
        self.request_new(cx);
    }
    fn act_plot(&mut self, _: &KeyPlot, _w: &mut Window, cx: &mut Context<Self>) {
        if self.pending_blocks("plotting", cx) {
            return;
        }
        if self.home {
            self.home_refuse_plan("PLOT", cx);
            return;
        }
        self.plot_to_svg(None, None, cx);
    }
    fn act_clean(&mut self, _: &KeyClean, _w: &mut Window, cx: &mut Context<Self>) {
        if self.pending_blocks("toggling Clean Screen", cx) {
            return;
        }
        self.clean_screen = !self.clean_screen;
        self.echo(format!("CLEAN SCREEN: {}", if self.clean_screen { "on — ribbon and palettes hidden" } else { "off" }), Tone::Info);
        self.refresh(cx);
    }
    fn act_zoom_extents(&mut self, _: &KeyZoomExtents, _w: &mut Window, cx: &mut Context<Self>) {
        if self.home {
            self.home_refuse_plan("ZOOM", cx);
            return;
        }
        if self.pending_blocks("zooming", cx) {
            return;
        }
        if self.fit_camera() {
            self.echo(format!("ZOOM: extents ({})", self.camera.scale_label()), Tone::Info);
        }
        self.refresh(cx);
    }
    fn act_help(&mut self, _: &KeyHelp, _w: &mut Window, cx: &mut Context<Self>) {
        if self.pending_blocks("opening help", cx) {
            return;
        }
        self.echo("> HELP", Tone::Command);
        self.cmd_help("");
        self.refresh(cx);
    }
    fn act_preferences(&mut self, _: &KeyPreferences, _w: &mut Window, cx: &mut Context<Self>) {
        if self.pending_blocks("opening Preferences", cx) {
            return;
        }
        self.toggle_preferences(cx);
    }
}

// ---------------------------------------------------------------- UI helpers ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Qat,
    QatPrimary,
    Ribbon,
    RibbonToggle(bool),
    Tab(bool),
    StatusToggle(bool),
    Segment(bool),
    Small,
    SmallPrimary,
    SmallDanger,
    /// 44 px-high destructive action used by Preferences' Cancel download (touch-sized target).
    DangerLarge,
    SmallToggle(bool),
    LayerName(bool),
    LayerToggle(bool),
}

fn selected_fg(theme: Theme) -> Hsla {
    if theme.is_dark() { hex(theme.primary) } else { hex(theme.ink) }
}

fn semantic_chip(theme: Theme, color: u32) -> (Hsla, Hsla, Hsla) {
    let fg = if theme.is_dark() { hex(color) } else { hex(theme.ink) };
    (hex_a(color, 0.14), hex_a(color, 0.65), fg)
}

/// 2 px ring at a 2 px visual offset, drawn as stacked zero-blur shadows (no layout shift).
/// The inner shadow matches the parent surface to create the offset gap; the outer is the
/// full-strength focus colour (`theme.focus`, ≥3:1 on every surface in both themes).
fn focus_ring(theme: Theme, gap_color: u32) -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hex(theme.focus),
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(0.0),
            spread_radius: px(4.0),
            inset: false,
        },
        BoxShadow {
            color: hex(gap_color),
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(0.0),
            spread_radius: px(2.0),
            inset: false,
        },
    ]
}

fn ui_btn(
    entity: &Entity<Shell>,
    theme: Theme,
    id: impl Into<String>,
    label: impl Into<SharedString>,
    action: UiAction,
    kind: BtnKind,
    enabled: bool,
    aria: Option<String>,
) -> gpui::Stateful<gpui::Div> {
    let id: String = id.into();
    let focused = enabled && KB_FOCUS_ID.with(|f| f.borrow().as_deref() == Some(id.as_str()));
    let label: SharedString = label.into();
    let label_string = label.to_string();
    let mut aria_label = aria.unwrap_or_else(|| label_string.clone());
    if !enabled {
        aria_label = format!("{aria_label} — unavailable");
    }
    let (h, pad_x, fs, mono, weight, bg, fg, border, radius) = match kind {
        BtnKind::Qat => (24.0, 8.0, 12.0, false, FontWeight::MEDIUM, hex_a(theme.panel, 0.0), hex(theme.ink), hex_a(theme.border, 0.0), 3.0),
        BtnKind::QatPrimary => (24.0, 9.0, 12.0, false, FontWeight::SEMIBOLD, hex_a(theme.focus, 0.14), selected_fg(theme), hex(theme.focus), 3.0),
        BtnKind::Ribbon => (24.0, 8.0, 11.5, false, FontWeight::MEDIUM, hex_a(theme.panel, 0.0), hex(theme.ink), hex_a(theme.border, 0.0), 3.0),
        BtnKind::RibbonToggle(on) => {
            if on {
                (24.0, 8.0, 11.5, false, FontWeight::SEMIBOLD, hex_a(theme.focus, 0.14), selected_fg(theme), hex(theme.focus), 3.0)
            } else {
                (24.0, 8.0, 11.5, false, FontWeight::MEDIUM, hex_a(theme.panel, 0.0), hex(theme.ink_muted), hex_a(theme.border, 0.0), 3.0)
            }
        }
        BtnKind::Tab(on) => {
            if on {
                (26.0, 11.0, 12.0, false, FontWeight::SEMIBOLD, hex(theme.panel), selected_fg(theme), hex(theme.focus), 0.0)
            } else {
                (26.0, 11.0, 12.0, false, FontWeight::MEDIUM, hex_a(theme.panel, 0.0), hex(theme.ink_muted), hex_a(theme.border, 0.0), 0.0)
            }
        }
        BtnKind::StatusToggle(on) => {
            if on {
                (19.0, 3.0, 9.5, true, FontWeight::SEMIBOLD, hex_a(theme.focus, 0.14), selected_fg(theme), hex(theme.focus), 2.0)
            } else {
                (19.0, 3.0, 9.5, true, FontWeight::NORMAL, hex_a(theme.panel_raised, 0.0), hex(theme.ink_muted), hex_a(theme.border, 0.0), 2.0)
            }
        }
        BtnKind::Segment(on) => {
            if on {
                (19.0, 4.0, 9.5, true, FontWeight::SEMIBOLD, hex(theme.panel_raised), selected_fg(theme), hex(theme.focus), 2.0)
            } else {
                (19.0, 4.0, 9.5, true, FontWeight::NORMAL, hex_a(theme.panel_raised, 0.0), hex(theme.ink_muted), hex_a(theme.border, 0.0), 2.0)
            }
        }
        BtnKind::Small => (20.0, 5.0, 10.0, false, FontWeight::MEDIUM, hex(theme.panel_raised), hex(theme.ink), hex(theme.border), 2.0),
        BtnKind::SmallPrimary => (20.0, 6.0, 10.0, false, FontWeight::SEMIBOLD, hex_a(theme.focus, 0.14), selected_fg(theme), hex(theme.focus), 2.0),
        BtnKind::SmallDanger => (20.0, 5.0, 10.0, false, FontWeight::MEDIUM, hex_a(theme.error, 0.10), if theme.is_dark() { hex(theme.error) } else { hex(theme.ink) }, hex_a(theme.error, 0.75), 2.0),
        BtnKind::DangerLarge => (44.0, 14.0, 12.5, false, FontWeight::SEMIBOLD, hex_a(theme.error, 0.12), if theme.is_dark() { hex(theme.error) } else { hex(theme.ink) }, hex_a(theme.error, 0.8), 3.0),
        BtnKind::SmallToggle(on) => {
            if on {
                (20.0, 5.0, 10.0, false, FontWeight::SEMIBOLD, hex_a(theme.focus, 0.14), selected_fg(theme), hex(theme.focus), 2.0)
            } else {
                (20.0, 5.0, 10.0, false, FontWeight::MEDIUM, hex(theme.panel_raised), hex(theme.ink_muted), hex(theme.border), 2.0)
            }
        }
        BtnKind::LayerName(on) => {
            if on {
                (17.0, 3.0, 10.0, true, FontWeight::SEMIBOLD, hex_a(theme.focus, 0.14), selected_fg(theme), hex(theme.focus), 2.0)
            } else {
                (17.0, 3.0, 10.0, true, FontWeight::MEDIUM, hex_a(theme.panel, 0.0), hex(theme.ink), hex_a(theme.border, 0.0), 2.0)
            }
        }
        BtnKind::LayerToggle(on) => {
            if on {
                (17.0, 3.0, 9.5, true, FontWeight::SEMIBOLD, hex_a(theme.focus, 0.14), selected_fg(theme), hex(theme.focus), 2.0)
            } else {
                (17.0, 3.0, 9.5, true, FontWeight::MEDIUM, hex(theme.panel_raised), hex(theme.ink_muted), hex(theme.border), 2.0)
            }
        }
    };
    let is_tab = matches!(kind, BtnKind::Tab(_));
    let is_selected = matches!(
        kind,
        BtnKind::RibbonToggle(true) | BtnKind::Tab(true) | BtnKind::StatusToggle(true) | BtnKind::Segment(true) | BtnKind::SmallPrimary | BtnKind::SmallToggle(true) | BtnKind::QatPrimary | BtnKind::LayerName(true) | BtnKind::LayerToggle(true)
    );
    let toggled: Option<bool> = match kind {
        BtnKind::RibbonToggle(on) | BtnKind::StatusToggle(on) | BtnKind::SmallToggle(on) | BtnKind::LayerToggle(on) => Some(on),
        _ => None,
    };
    let is_danger = matches!(kind, BtnKind::SmallDanger | BtnKind::DangerLarge);
    let hover_bg = if is_danger { hex_a(theme.error, 0.20) } else if is_selected { hex_a(theme.focus, 0.22) } else { hex(theme.panel_raised) };
    let hover_border = if is_danger { hex(theme.error) } else if is_selected { hex(theme.focus) } else { hex(theme.border) };
    let press_bg = if is_danger { hex_a(theme.error, 0.28) } else if is_selected { hex_a(theme.focus, 0.30) } else { hex(theme.border) };
    let gap_color = match kind {
        BtnKind::Qat | BtnKind::Tab(_) | BtnKind::StatusToggle(_) | BtnKind::Segment(_) => theme.chrome,
        _ => theme.panel,
    };
    let mut d = div()
        .id(id)
        .flex()
        .flex_none()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .h(px(h))
        .px(px(pad_x))
        .rounded(px(radius))
        .bg(if focused { if is_selected { hex_a(theme.focus, 0.20) } else { hex_a(theme.focus, 0.10) } } else { bg })
        .text_color(fg)
        .font_family(if mono { "IBM Plex Mono" } else { "IBM Plex Sans" })
        .text_size(px(fs))
        .font_weight(weight)
        .role(gpui::accesskit::Role::Button)
        .aria_label(aria_label)
        .tab_stop(enabled);
    if let Some(on) = toggled {
        d = d.aria_toggled(if on { gpui::accesskit::Toggled::True } else { gpui::accesskit::Toggled::False });
    }
    if is_tab {
        d = d.border_b(px(2.0)).border_color(if is_selected || focused { hex(theme.focus) } else { border });
    } else if is_danger {
        d = d.min_w(px(176.0)).border_1().border_color(if focused { hex(theme.focus) } else { border });
    } else {
        d = d.border_1().border_color(if is_selected { hex(theme.focus) } else { border });
    }
    if focused {
        // Focus ring: 2 px full-strength focus colour with a 2 px offset gap; never changes layout.
        d = d.shadow(focus_ring(theme, gap_color));
    }
    d = d.child(label);
    if enabled {
        d.cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(hover_bg).border_color(hover_border))
            .active(move |s| s.bg(press_bg))
            .on_click(make_click(entity, action))
    } else {
        d.text_color(hex_a(theme.ink_muted, 0.65))
    }
}

fn make_click(entity: &Entity<Shell>, action: UiAction) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let e = entity.clone();
    move |_ev, window, cx| {
        let focus = e.read(cx).command.read(cx).focus_handle().clone();
        e.update(cx, |this, cx| {
            if this.kb_focus.is_some() {
                // A mouse click hands focus back to the command line / clicked control.
                this.kb_focus = None;
            }
            this.on_ui(action.clone(), cx);
        });
        window.focus(&focus, cx);
    }
}

fn vsep(theme: Theme) -> AnyElement {
    div().w(px(1.0)).h(px(14.0)).flex_none().bg(hex(theme.border)).mx(px(1.0)).into_any_element()
}

fn on_word(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn panel_title(theme: Theme, text: impl Into<SharedString>) -> AnyElement {
    div()
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hex(theme.ink_muted))
        .child(text.into())
        .into_any_element()
}

fn small_note(theme: Theme, text: impl Into<SharedString>) -> AnyElement {
    div()
        .w_full()
        .min_w(px(0.0))
        .text_size(px(10.0))
        .line_height(px(14.0))
        .text_color(hex(theme.ink_muted))
        .child(text.into())
        .into_any_element()
}

// ------------------------------------------------------------- title + QAT ----

/// Minimal client-side titlebar used ONLY when the Linux compositor forces client-side
/// decorations (`Decorations::Client`, e.g. GNOME Wayland refusing xdg-decoration). Native
/// server-side titlebars on Windows/macOS/cooperating Linux WMs render this bar never.
fn render_csd_titlebar(t: Theme, title: &str) -> AnyElement {
    let title_text = title.to_string();
    let bar_inner = div();
    #[cfg(test)]
    let bar_inner = bar_inner.on_children_prepainted(|bounds, _window, _cx| {
        const NAMES: [&str; 4] = [
            "scarpa-csd-drag",
            "scarpa-csd-min",
            "scarpa-csd-max",
            "scarpa-csd-close",
        ];
        CSD_BOUNDS_PROBE.with(|cell| {
            let mut map = cell.borrow_mut();
            for (name, bounds) in NAMES.iter().zip(bounds.into_iter()) {
                map.insert(*name, bounds);
            }
        });
    });
    let bar = bar_inner
        .id("scarpa-csd-titlebar")
        .debug_selector(|| "scarpa-csd-titlebar".to_string())
        .role(gpui::accesskit::Role::Group)
        .aria_label(format!("Window title bar — {title_text}"))
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(32.0))
        .flex_none()
        .bg(hex(t.chrome))
        .border_b_1()
        .border_color(hex(t.border))
        .text_color(hex(t.ink))
        .child(
            div()
                .id("scarpa-csd-drag")
                .window_control_area(WindowControlArea::Drag)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .px(px(10.0))
                .cursor(CursorStyle::PointingHand)
                .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window: &mut Window, _cx: &mut App| {
                    if ev.click_count >= 2 {
                        window.titlebar_double_click();
                    } else {
                        window.start_window_move();
                    }
                })
                .child(div().flex_none().text_size(px(10.5)).font_weight(FontWeight::BOLD).text_color(hex(t.ink_muted)).child("SCARPA"))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(hex(t.ink)).child(title_text)),
        )
        .child(
            div()
                .id("scarpa-csd-min")
                .debug_selector(|| "scarpa-csd-min".to_string())
                .role(gpui::accesskit::Role::Button)
                .aria_label("Minimize window")
                .tab_stop(true)
                .window_control_area(WindowControlArea::Min)
                .flex()
                .items_center()
                .justify_center()
                .w(px(38.0))
                .h_full()
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(hex(t.panel_raised)))
                .active(|s| s.bg(hex(t.border)))
                .on_click(|_ev: &ClickEvent, window: &mut Window, _cx: &mut App| window.minimize_window())
                .child(div().text_size(px(13.0)).text_color(hex(t.ink)).child("–")),
        )
        .child(
            div()
                .id("scarpa-csd-max")
                .debug_selector(|| "scarpa-csd-max".to_string())
                .role(gpui::accesskit::Role::Button)
                .aria_label("Maximize or restore window")
                .tab_stop(true)
                .window_control_area(WindowControlArea::Max)
                .flex()
                .items_center()
                .justify_center()
                .w(px(38.0))
                .h_full()
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(hex(t.panel_raised)))
                .active(|s| s.bg(hex(t.border)))
                .on_click(|_ev: &ClickEvent, window: &mut Window, _cx: &mut App| window.zoom_window())
                .child(div().text_size(px(12.0)).text_color(hex(t.ink)).child("□")),
        )
        .child(
            div()
                .id("scarpa-csd-close")
                .debug_selector(|| "scarpa-csd-close".to_string())
                .role(gpui::accesskit::Role::Button)
                .aria_label("Close window")
                .tab_stop(true)
                .window_control_area(WindowControlArea::Close)
                .flex()
                .items_center()
                .justify_center()
                .w(px(40.0))
                .h_full()
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(hex_a(t.error, 0.25)))
                .active(|s| s.bg(hex_a(t.error, 0.35)))
                .on_click(|_ev: &ClickEvent, window: &mut Window, _cx: &mut App| window.remove_window())
                .child(div().text_size(px(14.0)).text_color(hex(t.ink)).child("×")),
        );
    bar.into_any_element()
}

fn render_title(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    let mode = t.mode;
    if shell.home {
        let errors = shell.inbox.iter().filter(|e| e.severity == Severity::Error).count();
        let warnings = shell.inbox.len() - errors;
        return div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(30.0))
            .px(px(6.0))
            .gap(px(2.0))
            .bg(hex(t.chrome))
            .border_b_1()
            .border_color(hex(t.border))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .mr(px(6.0))
                    .flex_none()
                    .child(div().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(hex(t.ink)).child("SCARPA"))
                    .child(div().text_size(px(10.5)).text_color(hex(t.ink_muted)).child("paper loop")),
            )
            .child(ui_btn(entity, t, "qat-new", "New", UiAction::New, BtnKind::Qat, true, Some("New blank A3 plan (Ctrl+N)".into())))
            .child(ui_btn(entity, t, "qat-open", "Open", UiAction::OpenDialog, BtnKind::Qat, false, Some("Open a .scarpa plan — use the Open path entry on Start (OS native dialogs are deferred)".into())))
            .child(ui_btn(entity, t, "qat-save", "Save", UiAction::Save, BtnKind::Qat, false, Some("Save the plan — unavailable: no plan open; run NEW, OPEN <path>, or pick an example".into())))
            .child(ui_btn(entity, t, "qat-plot", "Plot", UiAction::Plot, BtnKind::QatPrimary, false, Some("Plot to SVG — unavailable: no plan open; run NEW, OPEN <path>, or pick an example".into())))
            .child(vsep(t))
            .child(ui_btn(entity, t, "qat-undo", "Undo", UiAction::Undo, BtnKind::Qat, false, Some("Undo — unavailable: no plan open".into())))
            .child(ui_btn(entity, t, "qat-redo", "Redo", UiAction::Redo, BtnKind::Qat, false, Some("Redo — unavailable: no plan open".into())))
            .child(vsep(t))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .min_w(px(0.0))
                    .child(div().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(hex(t.ink_muted)).child("No plan open — Start"))
                    .child(
                        div()
                            .flex_none()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(2.0))
                            .bg(hex(t.panel_raised))
                            .text_size(px(10.0))
                            .text_color(hex(t.ink_muted))
                            .child("start state"),
                    ),
            )
            .child(div().flex_1())
            .child(div().text_size(px(10.5)).text_color(hex(t.ink_muted)).mr(px(4.0)).child(format!("No plan open · Inbox {errors} error · {warnings} warning")))
            .child(ui_btn(entity, t, "title-theme", format!("Theme: {}", mode.label()), UiAction::ThemeToggle, BtnKind::Small, true, Some(format!("Colour theme: {} {}. Switch theme.", mode.label(), if t.is_dark() { "dark" } else { "light" }))))
            .child(ui_btn(entity, t, "title-register", "REG  —", UiAction::RegisterToggle, BtnKind::Small, false, Some("Register counts — unavailable: no plan open".into())))
            .into_any_element();
    }
    let dirty_label = if shell.dirty { "modified" } else if shell.doc_path.is_some() { "saved" } else { "unsaved" };
    let dirty_color = if shell.dirty { hex(t.warning) } else if shell.doc_path.is_some() { hex(t.success) } else { hex(t.ink_muted) };
    let doc_name = shell
        .doc_display_name()
        .unwrap_or_else(|| "No plan open".to_string());
    let reg = shell.report.register.chip_full();

    div()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(30.0))
        .px(px(6.0))
        .gap(px(2.0))
        .bg(hex(t.chrome))
        .border_b_1()
        .border_color(hex(t.border))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .mr(px(6.0))
                .flex_none()
                .child(div().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(hex(t.ink)).child("SCARPA"))
                .child(div().text_size(px(10.5)).text_color(hex(t.ink_muted)).child("paper loop")),
        )
        .child(ui_btn(entity, t, "qat-new", "New", UiAction::New, BtnKind::Qat, true, Some("New blank A3 plan (Ctrl+N)".into())))
        .child(ui_btn(entity, t, "qat-open", "Open", UiAction::OpenDialog, BtnKind::Qat, true, Some("Open a .scarpa plan (Ctrl+O)".into())))
        .child(ui_btn(entity, t, "qat-save", "Save", UiAction::Save, BtnKind::Qat, true, Some("Save the plan (Ctrl+S)".into())))
        .child(ui_btn(entity, t, "qat-plot", "Plot", UiAction::Plot, BtnKind::QatPrimary, true, Some("Plot to SVG via scarpa-loop render (Ctrl+P)".into())))
        .child(vsep(t))
        .child(ui_btn(entity, t, "qat-undo", "Undo", UiAction::Undo, BtnKind::Qat, !shell.undo_stack.is_empty(), Some("Undo the last edit (Ctrl+Z)".into())))
        .child(ui_btn(entity, t, "qat-redo", "Redo", UiAction::Redo, BtnKind::Qat, !shell.redo_stack.is_empty(), Some("Redo the last undone edit (Ctrl+Y)".into())))
        .child(vsep(t))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .min_w(px(0.0))
                .child(div().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(hex(t.ink)).max_w(px(230.0)).truncate().child(doc_name))
                .child(
                    div()
                        .flex_none()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(2.0))
                        .bg(hex(t.panel_raised))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(dirty_color)
                        .child(dirty_label),
                ),
        )
        .child(div().flex_1())
        .child(
            div().text_size(px(10.5)).text_color(hex(t.ink_muted)).mr(px(4.0)).child(format!(
                "{} confirmed · {} proposed",
                shell.plan.confirmed_count(),
                shell.plan.proposed_count()
            )),
        )
        .child(ui_btn(entity, t, "title-theme", format!("Theme: {}", mode.label()), UiAction::ThemeToggle, BtnKind::Small, true, Some(format!("Colour theme: {} {}. Switch theme.", mode.label(), if t.is_dark() { "dark" } else { "light" }))))
        .child(ui_btn(entity, t, "title-register", format!("REG  {reg}"), UiAction::RegisterToggle, BtnKind::Small, true, Some(format!("Register: {}. Open register breakdown.", shell.report.register.full_line()))))
        .into_any_element()
}

// ------------------------------------------------------------------ ribbon ----

fn ribbon_group(theme: Theme, title: &'static str, rows: Vec<AnyElement>, after_sep: bool) -> AnyElement {
    let mut g = div()
        .flex()
        .flex_col()
        .justify_between()
        .h_full()
        .px(px(8.0))
        .py(px(4.0))
        .gap(px(2.0))
        .flex_none();
    for r in rows {
        g = g.child(r);
    }
    g = g.child(
        div()
            .text_size(px(9.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(hex(theme.ink_muted))
            .child(title),
    );
    let mut wrap = div().flex().flex_row().items_stretch().h_full().flex_none().child(g);
    if after_sep {
        wrap = wrap.child(div().w(px(1.0)).h_full().bg(hex(theme.border)).my(px(6.0)));
    }
    wrap.into_any_element()
}

fn row(children: Vec<AnyElement>) -> AnyElement {
    div().flex().flex_row().items_center().gap(px(3.0)).children(children).into_any_element()
}

fn tool_btn(entity: &Entity<Shell>, t: Theme, id: &'static str, label: &'static str, cmd: &'static str, aria: &'static str) -> AnyElement {
    ui_btn(entity, t, id, label, UiAction::RunCmd(cmd), BtnKind::Ribbon, true, Some(aria.into())).into_any_element()
}

fn toggle_btn(entity: &Entity<Shell>, t: Theme, id: &'static str, base: &'static str, kind: ToggleKind, on: bool, aria: String) -> AnyElement {
    let label = format!("{base} {}", on_word(on));
    ui_btn(entity, t, id, label, UiAction::Toggle(kind), BtnKind::RibbonToggle(on), true, Some(aria)).into_any_element()
}

fn render_ribbon(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    let tab = shell.ribbon_tab;

    let tab_row = div()
        .flex()
        .flex_row()
        .items_end()
        .w_full()
        .h(px(26.0))
        .px(px(6.0))
        .gap(px(1.0))
        .bg(hex(t.chrome))
        .border_b_1()
        .border_color(hex(t.border))
        .children(RibbonTab::all().into_iter().map(|tb| {
            ui_btn(
                entity,
                t,
                format!("ribbon-tab-{}", tb.label()),
                tb.label(),
                UiAction::SetTab(tb),
                BtnKind::Tab(tab == tb),
                true,
                Some(format!("{} ribbon tab{}", tb.label(), if tab == tb { ", active" } else { "" })),
            )
            .into_any_element()
        }))
        .child(div().flex_1())
        .child(
            div()
                .pb(px(6.0))
                .pr(px(4.0))
                .text_size(px(10.0))
                .text_color(hex(t.ink_muted))
                .child("only wired buttons are shown · commands match the registry"),
        );

    if shell.home {
        let panel = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .h_full()
            .px(px(14.0))
            .child(panel_title(t, "HOME · START STATE"))
            .child(ui_btn(entity, t, "rb-home-line", "Line", UiAction::RunCmd("LINE"), BtnKind::Ribbon, false, Some("Draw line segments — unavailable: no plan open; run NEW, OPEN <path>, or pick an example".into())))
            .child(ui_btn(entity, t, "rb-home-rect", "Rectangle", UiAction::RunCmd("RECTANG"), BtnKind::Ribbon, false, Some("Draw a rectangle — unavailable: no plan open".into())))
            .child(ui_btn(entity, t, "rb-home-move", "Move", UiAction::RunCmd("MOVE"), BtnKind::Ribbon, false, Some("Move the selection — unavailable: no plan open".into())))
            .child(ui_btn(entity, t, "rb-home-layers", "Layers", UiAction::RunCmd("LAYER"), BtnKind::Ribbon, false, Some("Layers — unavailable: no plan open".into())))
            .child(div().flex_1().min_w(px(0.0)).child(small_note(
                t,
                "No plan open — plan, draw, modify, view and sheet tools are disabled. Start a New plan, type an Open path, or pick an example below; each ribbon tab stays visible but inert until a plan is loaded.",
            )))
            .into_any_element();
        return div()
            .flex()
            .flex_col()
            .w_full()
            .flex_none()
            .child(tab_row)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .w_full()
                    .h(px(70.0))
                    .bg(hex(t.panel))
                    .border_b_1()
                    .border_color(hex(t.border))
                    .overflow_hidden()
                    .child(panel),
            )
            .into_any_element();
    }

    let panel_body: AnyElement = match tab {
        RibbonTab::Home => {
            let draw = ribbon_group(
                t,
                "DRAW",
                vec![
                    row(vec![
                        tool_btn(entity, t, "rb-line", "Line", "LINE", "Draw line segments (L)"),
                        tool_btn(entity, t, "rb-pline", "Polyline", "PLINE", "Draw a polyline (PL)"),
                        tool_btn(entity, t, "rb-arc", "Arc", "ARC", "Draw an arc (A)"),
                        tool_btn(entity, t, "rb-circle", "Circle", "CIRCLE", "Draw a circle (C)"),
                    ]),
                    row(vec![
                        tool_btn(entity, t, "rb-ellipse", "Ellipse", "ELLIPSE", "Draw an ellipse (EL)"),
                        tool_btn(entity, t, "rb-spline", "Spline", "SPLINE", "Draw a spline (SPL)"),
                        tool_btn(entity, t, "rb-rect", "Rectangle", "RECTANG", "Draw a rectangle as a closed polyline (REC)"),
                        tool_btn(entity, t, "rb-text", "Text", "TEXT", "Draw single-line text (TXT)"),
                    ]),
                ],
                true,
            );
            let modify = ribbon_group(
                t,
                "MODIFY",
                vec![
                    row(vec![
                        tool_btn(entity, t, "rb-move", "Move", "MOVE", "Move the selection (M)"),
                        tool_btn(entity, t, "rb-copy", "Copy", "COPY", "Copy the selection (CO)"),
                        tool_btn(entity, t, "rb-rotate", "Rotate", "ROTATE", "Rotate the selection (RO)"),
                        tool_btn(entity, t, "rb-erase", "Erase", "ERASE", "Erase selected or picked objects (E)"),
                    ]),
                    row(vec![
                        tool_btn(entity, t, "rb-trim", "Trim", "TRIM", "Trim at an intersection (TR)"),
                        tool_btn(entity, t, "rb-extend", "Extend", "EXTEND", "Extend to a boundary edge (EX)"),
                        tool_btn(entity, t, "rb-offset", "Offset", "OFFSET", "Offset an entity (O / F)"),
                    ]),
                ],
                true,
            );
            let layers = ribbon_group(
                t,
                "LAYERS & PROPERTIES",
                vec![
                    row(vec![
                        tool_btn(entity, t, "rb-layers", "Layers", "LAYER", "Open Layers palette and list layers (LA)"),
                        tool_btn(entity, t, "rb-props", "Properties", "PROPERTIES", "Open Properties palette (PR)"),
                    ]),
                    row({
                        let mut r = Vec::new();
                        if shell.plan.proposed_count() > 0 {
                            r.push(ui_btn(entity, t, "rb-accept", format!("Accept proposed ({})", shell.plan.proposed_count()), UiAction::AcceptAll, BtnKind::Ribbon, true, Some("Confirm all PROPOSED entities as issued (undoable)".into())).into_any_element());
                        } else {
                            r.push(small_note(t, "No PROPOSED entities to accept in this plan."));
                        }
                        r
                    }),
                ],
                false,
            );
            row(vec![draw, modify, layers])
        }
        RibbonTab::View => {
            let zoom = ribbon_group(
                t,
                "ZOOM · PAN",
                vec![
                    row(vec![
                        ui_btn(entity, t, "rb-zext", "Extents", UiAction::ZoomExtents, BtnKind::Ribbon, true, Some("Zoom to extents (ZOOM E)".into())).into_any_element(),
                        ui_btn(entity, t, "rb-zin", "In", UiAction::ZoomIn, BtnKind::Ribbon, true, Some("Zoom in".into())).into_any_element(),
                        ui_btn(entity, t, "rb-zout", "Out", UiAction::ZoomOut, BtnKind::Ribbon, true, Some("Zoom out".into())).into_any_element(),
                    ]),
                    row(vec![tool_btn(entity, t, "rb-pan", "Pan", "PAN", "Pan: drag with left or middle button (P)")]),
                ],
                true,
            );
            let drafting = ribbon_group(
                t,
                "DRAFTING AIDS",
                vec![
                    row(vec![
                        toggle_btn(entity, t, "rb-grid", "Grid", ToggleKind::Grid, shell.show_grid, "Grid display (F7)".into()),
                        toggle_btn(entity, t, "rb-snap", "Snap", ToggleKind::Snap, shell.snap, "Snap to grid (F9)".into()),
                        toggle_btn(entity, t, "rb-ortho", "Ortho", ToggleKind::Ortho, shell.ortho, "Ortho constraint, Shift overrides (F8)".into()),
                        toggle_btn(entity, t, "rb-polar", "Polar", ToggleKind::Polar, shell.polar, "Polar tracking (F10)".into()),
                        toggle_btn(entity, t, "rb-osnap", "OSNAP", ToggleKind::Osnap, shell.osnap, "Running object snaps (F3)".into()),
                    ]),
                    row(vec![
                        toggle_btn(entity, t, "rb-otrack", "OTracking", ToggleKind::Otrack, shell.otrack, "Object snap tracking (F11)".into()),
                        toggle_btn(entity, t, "rb-dyn", "Dynamic", ToggleKind::Dyn, shell.dyn_input, "Dynamic input boxes (F12)".into()),
                        toggle_btn(entity, t, "rb-lwt", "Lineweight", ToggleKind::Lineweight, shell.lineweights, "Display lineweights".into()),
                        toggle_btn(entity, t, "rb-cycle", "Cycling", ToggleKind::Cycle, shell.sel_cycle, "Selection cycling".into()),
                        toggle_btn(entity, t, "rb-isolate", "Isolate", ToggleKind::Isolate, shell.isolate_proposed, "Isolate PROPOSED (ghost everything else)".into()),
                    ]),
                ],
                true,
            );
            let polar = ribbon_group(
                t,
                "POLAR PRESET",
                vec![row(vec![
                    ui_btn(entity, t, "rb-p15", "15°", UiAction::PolarStep(15.0), BtnKind::RibbonToggle(shell.polar && (shell.polar_step - 15.0).abs() < 0.01), true, Some("Polar tracking preset 15 degrees".into())).into_any_element(),
                    ui_btn(entity, t, "rb-p30", "30°", UiAction::PolarStep(30.0), BtnKind::RibbonToggle(shell.polar && (shell.polar_step - 30.0).abs() < 0.01), true, Some("Polar tracking preset 30 degrees".into())).into_any_element(),
                    ui_btn(entity, t, "rb-p45", "45°", UiAction::PolarStep(45.0), BtnKind::RibbonToggle(shell.polar && (shell.polar_step - 45.0).abs() < 0.01), true, Some("Polar tracking preset 45 degrees".into())).into_any_element(),
                    ui_btn(entity, t, "rb-p90", "90°", UiAction::PolarStep(90.0), BtnKind::RibbonToggle(shell.polar && (shell.polar_step - 90.0).abs() < 0.01), true, Some("Polar tracking preset 90 degrees".into())).into_any_element(),
                ])],
                true,
            );
            let display = ribbon_group(
                t,
                "DISPLAY",
                vec![
                    row(vec![
                        ui_btn(entity, t, "rb-model", "Model", UiAction::SetViewMode(ViewMode::Model), BtnKind::RibbonToggle(shell.active_space == EntitySpace::Model), true, Some("Model tab — true-size model space, View 1:1".into())).into_any_element(),
                        ui_btn(entity, t, "rb-paper", "Paper", UiAction::SetViewMode(ViewMode::Paper), BtnKind::RibbonToggle(shell.view_mode() == ViewMode::Paper), true, Some("Paper tab — active sheet page (white paper, viewports composed)".into())).into_any_element(),
                    ]),
                    row(vec![
                        ui_btn(entity, t, "rb-theme", "Theme", UiAction::ThemeToggle, BtnKind::Ribbon, true, Some(format!("Switch theme; current {}", t.mode.label())).into()).into_any_element(),
                        ui_btn(entity, t, "rb-clean", if shell.clean_screen { "Clean Screen on" } else { "Clean Screen off" }, UiAction::CleanToggle, BtnKind::RibbonToggle(shell.clean_screen), true, Some("Clean Screen hides ribbon and palettes (Ctrl+0)".into())).into_any_element(),
                    ]),
                ],
                false,
            );
            row(vec![zoom, drafting, polar, display])
        }
        RibbonTab::Output => {
            let output = ribbon_group(
                t,
                "PLOT & SAVE",
                vec![
                    row(vec![
                        ui_btn(entity, t, "rb-plot", "Plot SVG", UiAction::Plot, BtnKind::QatPrimary, true, Some("Plot the plan to SVG through scarpa-loop render (Ctrl+P)".into())).into_any_element(),
                        ui_btn(entity, t, "rb-save", "Save", UiAction::Save, BtnKind::Ribbon, true, Some("Save the plan (Ctrl+S)".into())).into_any_element(),
                        ui_btn(entity, t, "rb-saveas", "Save As…", UiAction::SaveAs, BtnKind::Ribbon, true, Some("Save the plan to a new .scarpa path".into())).into_any_element(),
                    ]),
                    row(vec![ui_btn(entity, t, "rb-copyreg", "Copy register line", UiAction::CopyRegister, BtnKind::Ribbon, true, Some("Copy the register line from scarpa-loop report to the clipboard".into())).into_any_element()]),
                ],
                true,
            );
            // Sheet/space selector in the Output ribbon: Model + up to 3 sheet tabs + New sheet.
            let mut sheet_row: Vec<AnyElement> = vec![ui_btn(
                entity,
                t,
                "rb-space-model",
                "Model",
                UiAction::SetViewMode(ViewMode::Model),
                BtnKind::RibbonToggle(shell.active_space == EntitySpace::Model),
                true,
                Some("Switch to Model space (true size, View 1:1)".into()),
            )
            .into_any_element()];
            for (i, s) in shell.plan.sheets.iter().take(3).enumerate() {
                let active = shell.active_space == EntitySpace::Sheet(i);
                let label = if s.name.is_empty() { s.id.clone() } else { s.name.clone() };
                sheet_row.push(
                    ui_btn(
                        entity,
                        t,
                        format!("rb-sheet-{}", s.id),
                        label,
                        UiAction::SetSpace(EntitySpace::Sheet(i)),
                        BtnKind::RibbonToggle(active),
                        true,
                        Some(format!(
                            "Switch to sheet '{}' ({}) — {} × {} mm, {} viewports, View {}",
                            s.name,
                            s.id,
                            fmt_mm(s.paper_w_mm),
                            fmt_mm(s.paper_h_mm),
                            s.viewports.len(),
                            sheet_scale_label(s)
                        )),
                    )
                    .into_any_element(),
                );
            }
            let mut sheet_actions: Vec<AnyElement> = vec![ui_btn(
                entity,
                t,
                "rb-new-sheet",
                "+ New sheet",
                UiAction::NewSheet,
                BtnKind::Ribbon,
                true,
                Some("Create a new empty sheet layout through sheet.create (SHEET NEW name [w h] for a named/bespoke sheet)".into()),
            )
            .into_any_element()];
            if shell.plan.sheets.len() > 3 {
                sheet_actions.push(small_note(t, &format!("+{} more sheet tab(s) in the view tab bar", shell.plan.sheets.len() - 3)));
            }
            let sheets_group = ribbon_group(t, "SHEETS · SPACES", vec![row(sheet_row), row(sheet_actions)], true);
            row(vec![
                output,
                sheets_group,
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .min_w(px(140.0))
                    .flex_1()
                    .px(px(12.0))
                    .gap(px(3.0))
                    .child(panel_title(t, "PLOT · SHEET COMPOSITION"))
                    .child(small_note(t, "Plot writes <name>-plot.svg beside the plan for the active sheet (Model tab: first sheet), or PLOT out.svg [--paper WxH]. Viewport edit UI, sheet dialogs, PDF/DXF and plot styles are later."))
                    .into_any_element(),
            ])
        }
        RibbonTab::Insert => honest_tab(t, "Insert", "Blocks, xrefs and image/PDF underlays are planned for UI-2. No insert buttons are wired in UI-0; the ribbon shows this note instead of dead controls."),
        RibbonTab::Annotate => honest_tab(t, "Annotate", "Dimensions, leaders and hatches are planned for UI-2. The single-line Text tool is on Home and on the command line (TEXT/TXT)."),
    };

    div()
        .flex()
        .flex_col()
        .w_full()
        .flex_none()
        .child(tab_row)
        .child(
            div()
                .flex()
                .flex_row()
                .items_stretch()
                .w_full()
                .h(px(70.0))
                .bg(hex(t.panel))
                .border_b_1()
                .border_color(hex(t.border))
                .overflow_hidden()
                .child(panel_body),
        )
        .into_any_element()
}

fn honest_tab(t: Theme, title: &'static str, note: &'static str) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .h_full()
        .px(px(16.0))
        .gap(px(12.0))
        .child(panel_title(t, title))
        .child(div().max_w(px(720.0)).text_size(px(11.5)).line_height(px(17.0)).text_color(hex(t.ink)).child(note))
        .into_any_element()
}

// -------------------------------------------------- unsaved-changes confirm ----

/// Inline confirmation strip shown for NEW / OPEN / QUIT while `dirty`. Not a toast and
/// not a modal: it stays until the user clicks a button, types Y/N, or presses Esc.
fn render_confirm_strip(shell: &Shell, entity: &Entity<Shell>) -> Option<AnyElement> {
    let p = shell.pending_confirm.as_ref()?;
    let t = shell.theme;
    let (bg, border, fg) = semantic_chip(t, t.warning);
    let verb = p.action.verb();
    let mut buttons: Vec<AnyElement> = Vec::new();
    let (save_label, save_aria) = if shell.doc_path.is_some() {
        ("Save, then continue".to_string(), format!("Save {} first, then continue with {verb}", shell.doc_label()))
    } else {
        ("Save As, then continue".to_string(), format!("Choose a path in Save As, save, then continue with {verb}"))
    };
    buttons.push(
        ui_btn(entity, t, "confirm-save", save_label, UiAction::SaveThenPending, BtnKind::SmallPrimary, true, Some(save_aria)).into_any_element(),
    );
    buttons.push(
        ui_btn(
            entity,
            t,
            "confirm-discard",
            format!("Discard edits & {verb}"),
            UiAction::ConfirmDiscard,
            BtnKind::SmallDanger,
            true,
            Some(format!("Discard unsaved edits and {verb} — this cannot be undone")),
        )
        .into_any_element(),
    );
    buttons.push(
        ui_btn(entity, t, "confirm-cancel", "Cancel (Esc)", UiAction::CancelPending, BtnKind::Small, true, Some("Keep the current plan and edits (Esc)".into())).into_any_element(),
    );
    Some(
        div()
            .id("confirm-strip")
            .role(gpui::accesskit::Role::Alert)
            .aria_label(p.message.clone())
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .min_h(px(32.0))
            .px(px(8.0))
            .py(px(4.0))
            .flex_none()
            .bg(hex_a(t.warning, 0.10))
            .border_b_2()
            .border_color(hex(t.warning))
            .child(
                div()
                    .flex_none()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(2.0))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(fg)
                    .child("UNSAVED"),
            )
            .child(div().flex_1().min_w(px(240.0)).text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(hex(t.ink)).child(format!("{} Nothing is discarded until you confirm.", p.message)))
            .child(div().flex_none().text_size(px(10.0)).text_color(hex(t.ink_muted)).child("type Y to discard · N / Esc to cancel"))
            .children(buttons)
            .into_any_element(),
    )
}

// ---------------------------------------------------------------- viewport ----

fn dyn_field(t: Theme, prefix: &'static str, value: String, highlight: bool) -> AnyElement {
    let border = if highlight { hex(t.focus) } else { hex(t.border) };
    let bg = if highlight { hex_a(t.focus, 0.18) } else { hex(t.panel_raised) };
    div()
        .flex()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .px(px(5.0))
        .py(px(2.0))
        .rounded(px(2.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .font_family("IBM Plex Mono")
        .text_size(px(12.0))
        .text_color(hex(t.ink))
        .child(div().text_size(px(10.0)).text_color(hex(t.ink_muted)).child(prefix))
        .child(value)
        .into_any_element()
}

/// Start/Home view: no plan buffer; New plan, Open path entry, Recent plans and Examples gallery.
fn render_home(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    let mut sections: Vec<AnyElement> = Vec::new();

    // Title + honest one-line state.
    sections.push(
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .child(div().text_size(px(24.0)).font_weight(FontWeight::BOLD).text_color(hex(t.ink)).child("Scarpa"))
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(18.0))
                    .text_color(hex(t.ink_muted))
                    .child("No plan open — start a new plan, open a plan, or pick an example."),
            )
            .into_any_element(),
    );

    // Primary actions: New plan + Open path entry.
    let path_focused = KB_FOCUS_ID.with(|f| f.borrow().as_deref() == Some("home-open-path-input"));
    sections.push(
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .w_full()
            .max_w(px(760.0))
            .px(px(12.0))
            .py(px(9.0))
            .rounded(px(4.0))
            .bg(hex(t.panel))
            .border_1()
            .border_color(if path_focused { hex(t.focus) } else { hex(t.border) })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .w_full()
                    .child(ui_btn(
                        entity,
                        t,
                        "home-new",
                        "New plan",
                        UiAction::New,
                        BtnKind::QatPrimary,
                        true,
                        Some("Start a blank A3 model + sheet plan (NEW)".into()),
                    ))
                    .child(small_note(t, "Blank A3 plan with Model space and Layout1 — SAVE chooses where to keep it.")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .w_full()
                    .child(div().text_size(px(10.0)).text_color(hex(t.ink_muted)).child("Open a plan by path (OS native dialog is deferred — type a .scarpa path)"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .w_full()
                            .child(shell.path_input.clone())
                            .child(ui_btn(
                                entity,
                                t,
                                "home-open-submit",
                                "Open",
                                UiAction::HomeOpenSubmit,
                                BtnKind::SmallPrimary,
                                true,
                                Some("Open the .scarpa path typed in the field (Enter in the field also opens)".into()),
                            )),
                    ),
            )
            .into_any_element(),
    );

    // Recent plans.
    let recent_rows: Vec<AnyElement> = shell
        .settings
        .recent_plans
        .iter()
        .take(5)
        .enumerate()
        .map(|(i, p)| {
            let path = Path::new(p);
            let available = path.is_file();
            let focused = KB_FOCUS_ID.with(|f| f.borrow().as_deref() == Some(format!("home-recent-{i}").as_str()));
            let bg = if focused {
                hex_a(t.focus, 0.12)
            } else if available {
                hex(t.panel)
            } else {
                hex_a(t.warning, 0.10)
            };
            let border = if focused {
                hex(t.focus)
            } else if available {
                hex(t.border)
            } else {
                hex_a(t.warning, 0.65)
            };
            let fg = if available || !t.is_dark() { hex(t.ink) } else { hex(t.warning) };
            div()
                .id(format!("home-recent-{i}"))
                .role(gpui::accesskit::Role::Button)
                .aria_label(format!(
                    "Open recent plan {p} ({})",
                    if available { "available" } else { "unavailable — file not found; activating reports a typed error" }
                ))
                .tab_stop(true)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .min_w(px(0.0))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(3.0))
                .bg(bg)
                .border_1()
                .border_color(border)
                .when(focused, |d| d.shadow(focus_ring(t, t.panel)))
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(hex(t.panel_raised)))
                .on_click(make_click(entity, UiAction::HomeOpenRecent(p.clone())))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .font_family("IBM Plex Mono")
                        .text_size(px(10.5))
                        .text_color(fg)
                        .child(p.clone()),
                )
                .child(pref_chip(
                    t,
                    if available { "available" } else { "unavailable" },
                    if available { t.ink_muted } else { t.warning },
                    !available,
                ))
                .into_any_element()
        })
        .collect();
    let mut recent_children: Vec<AnyElement> = vec![div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .child(div().text_size(px(12.0)).font_weight(FontWeight::BOLD).text_color(hex(t.ink)).child("Recent plans"))
        .child(small_note(t, "Most recent first · up to 5 shown (8 stored) · created on open/save"))
        .into_any_element()];
    if !shell.settings.recent_plans.is_empty() {
        recent_children.push(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .w_full()
                .child(ui_btn(
                    entity,
                    t,
                    "home-clear-recent",
                    "Clear recent",
                    UiAction::HomeClearRecent,
                    BtnKind::SmallDanger,
                    true,
                    Some("Clear saved recent plans (persists atomically)".into()),
                ))
                .into_any_element(),
        );
        recent_children.extend(recent_rows);
    } else {
        recent_children.push(small_note(t, "No recent plans yet — plans you open or save appear here."));
    }
    sections.push(
        div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .w_full()
            .max_w(px(760.0))
            .px(px(12.0))
            .py(px(7.0))
            .rounded(px(4.0))
            .bg(hex(t.panel))
            .border_1()
            .border_color(hex(t.border))
            .children(recent_children)
            .into_any_element(),
    );

    // Examples gallery cards.
    let mut example_cards: Vec<AnyElement> = Vec::new();
    for (i, e) in shell.gallery.entries.iter().enumerate() {
        let resolved = shell.gallery.resolved_path(e);
        let available = resolved.is_file();
        let focused = KB_FOCUS_ID.with(|f| f.borrow().as_deref() == Some(format!("home-example-{i}").as_str()));
        let mut card = div()
            .id(format!("home-example-{i}"))
            .role(gpui::accesskit::Role::Button)
            .aria_label(format!(
                "Open example {} — {}. {} {}{}",
                e.title,
                e.subtitle,
                e.description,
                if available { "" } else { "File missing or unreadable; activating reports a typed Error Inbox row. " },
                if focused { "Focused." } else { "" }
            ))
            .tab_stop(true)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .w(px(350.0))
            .min_h(px(82.0))
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(4.0))
            .bg(if focused { hex_a(t.focus, 0.10) } else { hex(t.panel) })
            .border_1()
            .border_color(if focused { hex(t.focus) } else if available { hex(t.border) } else { hex_a(t.warning, 0.7) })
            .when(focused, |d| d.shadow(focus_ring(t, t.panel)))
            .cursor(CursorStyle::PointingHand)
            .hover(|s| s.bg(hex(t.panel_raised)))
            .on_click(make_click(entity, UiAction::HomeOpenExample(i)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .w_full()
                    .child(div().flex_1().min_w(px(0.0)).overflow_hidden().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(hex(t.ink)).child(e.title.clone()))
                    .child(pref_chip(t, e.badge.clone(), t.info, true)),
            );
        if !e.subtitle.is_empty() {
            card = card.child(div().w_full().overflow_hidden().text_size(px(10.5)).text_color(hex(t.primary)).child(e.subtitle.clone()));
        }
        if !e.description.is_empty() {
            card = card.child(
                div()
                    .w_full()
                    .line_clamp(2)
                    .text_size(px(10.0))
                    .line_height(px(13.5))
                    .text_color(hex(t.ink))
                    .child(e.description.clone()),
            );
        }
        card = card.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .w_full()
                .mt(px(2.0))
                .child(div().flex_1().min_w(px(0.0)).truncate().font_family("IBM Plex Mono").text_size(px(9.5)).text_color(hex(t.ink_muted)).child(e.file.clone()))
                .when(!available, |d| d.child(pref_chip(t, "file missing", t.warning, true))),
        );
        example_cards.push(card.into_any_element());
    }
    let examples_body = if example_cards.is_empty() {
        adjustable_note(t, "No examples are available — see the Error Inbox for the gallery discovery warning, or use New plan / Open path.")
    } else {
        div().flex().flex_row().flex_wrap().gap(px(10.0)).w_full().children(example_cards).into_any_element()
    };
    sections.push(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .w_full()
                    .child(div().text_size(px(12.0)).font_weight(FontWeight::BOLD).text_color(hex(t.ink)).child("Examples"))
                    .child(small_note(t, "Opening an example loads an unsaved working copy — the shipped example file is never modified; SAVE asks for a new path.")),
            )
            .child(small_note(t, &shell.gallery.honesty))
            .child(examples_body)
            .into_any_element(),
    );

    div()
        .id("home-start")
        .role(gpui::accesskit::Role::Group)
        .aria_label("Start — no plan open. Start a new plan, open a plan by path, pick a recent plan, or open an example.")
        .flex()
        .flex_col()
        .gap(px(6.0))
        .w_full()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .bg(hex(t.canvas))
        .px(px(22.0))
        .py(px(8.0))
        .children(sections)
        .into_any_element()
}

fn adjustable_note(t: Theme, text: &str) -> AnyElement {
    div()
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(3.0))
        .bg(hex(t.panel))
        .border_1()
        .border_color(hex(t.border))
        .child(small_note(t, text))
        .into_any_element()
}

fn render_home_palettes(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    let errors = shell.inbox.iter().filter(|e| e.severity == Severity::Error).count();
    let warnings = shell.inbox.len() - errors;
    let inbox_meta = format!("{errors} err · {warnings} warn");
    let inbox_cap = if shell.inbox.is_empty() { 180.0 } else { 360.0 };
    div()
        .id("palettes-scroll")
        .flex()
        .flex_col()
        .w(px(288.0))
        .flex_none()
        .h_full()
        .bg(hex(t.panel))
        .border_l_1()
        .border_color(hex(t.border))
        .overflow_y_scroll()
        .child(palette_section(
            entity,
            t,
            PaletteKind::Inbox,
            "ERROR INBOX",
            inbox_meta,
            shell.open_inbox,
            inbox_cap,
            inbox_content(shell, entity, t),
        ))
        .into_any_element()
}

fn render_viewport(shell: &Shell, _entity: &Entity<Shell>, cx: &mut Context<Shell>) -> AnyElement {
    let t = shell.theme;
    let model = shell.plan.clone();
    let camera = shell.camera;
    let selection = shell.selection.clone();
    let hover = shell.hover.clone();
    let pointer = shell.pointer.map(|p| (p.x.as_f32(), p.y.as_f32()));
    let show_grid = shell.show_grid;
    let lineweights = shell.lineweights;
    let active_space = shell.active_space;
    let on_paper = matches!(active_space, EntitySpace::Sheet(_));
    let isolate = shell.isolate_proposed;
    let snap = shell.snapped.clone();
    let polar = shell.polar_guide.clone();
    let tracking = shell.tracking_guides.clone();
    let preview = shell.current_preview();
    let panning = shell.pan_drag.is_some();
    let marquee_paint = shell.marquee.as_ref().filter(|m| m.active).map(|m| MarqueePaint {
        a: (m.start.x.as_f32(), m.start.y.as_f32()),
        b: (m.current.x.as_f32(), m.current.y.as_f32()),
        crossing: m.current.x < m.start.x,
    });

    let space_word = match active_space {
        EntitySpace::Model => "Model space (true size, View 1:1)".to_string(),
        EntitySpace::Sheet(i) => match model.sheets.get(i) {
            Some(s) => format!(
                "sheet {} ({}) — white paper {} × {} mm, {} viewports, View {}, paper entities on top",
                s.name,
                s.id,
                fmt_mm(s.paper_w_mm),
                fmt_mm(s.paper_h_mm),
                s.viewports.len(),
                sheet_scale_label(s)
            ),
            None => "sheet".to_string(),
        },
    };
    let active_ents = model.space_entities(active_space);
    let active_confirmed = active_ents.iter().filter(|e| !e.is_proposed()).count();
    let active_proposed = active_ents.len() - active_confirmed;
    let viewport_aria = format!(
        "Plan viewport, {space_word}. {} entities in this space: {} confirmed, {} proposed. {} selected. {}",
        active_ents.len(),
        active_confirmed,
        active_proposed,
        shell.selection.len(),
        if panning { "Panning." } else { "Wheel zooms at the cursor; middle-drag pans; drag empty space for window or crossing selection." }
    );

    let prepaint_shell = cx.entity().downgrade();
    let canvas_el = canvas(
        move |bounds, _window, cx| {
            let rect = ScreenRect::from_bounds(bounds);
            let _ = prepaint_shell.update(cx, |shell, cx| shell.set_viewport(rect, cx));
        },
        move |bounds, _state, window, cx| {
            let input = PaintInput {
                model: &model,
                active_space,
                camera,
                theme: t,
                selection: &selection,
                hover: hover.as_deref(),
                pointer,
                show_grid,
                lineweights,
                isolate_proposed: isolate,
                marquee: marquee_paint,
                snap: snap.as_ref(),
                polar: polar.as_ref(),
                tracking: &tracking,
                preview: &preview,
                panning,
            };
            paint_plan(window, bounds, &input, cx);
        },
    )
    .size_full();

    let cursor_style = if panning { CursorStyle::ClosedHand } else { CursorStyle::Crosshair };

    let mut wrapper = div()
        .id("plan-viewport")
        .role(gpui::accesskit::Role::Canvas)
        .aria_label(viewport_aria)
        .aria_description("Plan drawing surface. Use the command line and keyboard focus ring (Tab on an empty line) for non-pointer control.")
        .relative()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .overflow_hidden()
        .bg(hex(if on_paper { t.chrome } else { t.canvas }))
        .cursor(cursor_style)
        .on_mouse_move(cx.listener(Shell::on_mouse_move))
        .on_mouse_down(MouseButton::Left, cx.listener(Shell::on_mouse_down_left))
        .on_mouse_down(MouseButton::Middle, cx.listener(Shell::on_mouse_down_middle))
        .on_mouse_up(MouseButton::Left, cx.listener(Shell::on_mouse_up))
        .on_mouse_up(MouseButton::Middle, cx.listener(Shell::on_mouse_up))
        .on_mouse_exit(cx.listener(Shell::on_mouse_exit))
        .on_scroll(cx.listener(Shell::on_scroll))
        .child(canvas_el);

    if let Some(v) = shell.viewport {
        // Snap name chip beside the painted snap marker.
        if let Some(s) = &shell.snapped {
            let (sx, sy) = camera.world_to_screen(s.point, &v);
            let lx = sx - v.x;
            let ly = sy - v.y;
            let label = format!("{} · {}", s.kind.name(), s.entity);
            let w_est = 7.2 * label.chars().count() as f32 + 20.0;
            let left = (lx + 14.0).clamp(6.0, (v.w - w_est - 6.0).max(6.0));
            let top = (ly - 30.0).clamp(6.0, (v.h - 26.0).max(6.0));
            let (bg, border, fg) = semantic_chip(t, t.warning);
            wrapper = wrapper.child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(2.0))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(fg)
                    .child(format!("SNAP  {label}")),
            );
        }

        // Dynamic input boxes near the cursor while a draw point is expected.
        if shell.dyn_input && shell.tool_needs_point() {
            if let (Some(base), Some(pos), Some(pw)) = (shell.tool_base(), shell.pointer, shell.pointer_world) {
                if v.contains(pos.x.as_f32(), pos.y.as_f32()) {
                    let typed = shell.typed_command_text(cx);
                    let (len, ang, len_hl, ang_hl) = drafting::dynamic_values(base, Some(pw), &typed);
                    let lx = pos.x.as_f32() - v.x;
                    let ly = pos.y.as_f32() - v.y;
                    let left = if lx + 18.0 + 190.0 > v.w { (lx - 200.0).max(6.0) } else { lx + 18.0 };
                    let top = if ly + 18.0 + 34.0 > v.h { (ly - 44.0).max(6.0) } else { ly + 18.0 };
                    wrapper = wrapper.child(
                        div()
                            .absolute()
                            .left(px(left))
                            .top(px(top))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.0))
                            .child(dyn_field(t, "L", format!("{len} mm"), len_hl))
                            .child(dyn_field(t, "∠", ang, ang_hl)),
                    );
                }
            }
        }

        // Marquee word label (colour + word, never colour alone).
        if let Some(m) = &shell.marquee {
            if m.active {
                let crossing = m.current.x < m.start.x;
                let lx = m.start.x.as_f32().min(m.current.x.as_f32()) - v.x + 8.0;
                let ly = m.start.y.as_f32().min(m.current.y.as_f32()) - v.y + 8.0;
                let left = lx.clamp(6.0, (v.w - 190.0).max(6.0));
                let top = ly.clamp(6.0, (v.h - 28.0).max(6.0));
                let color = if crossing { t.marquee_crossing } else { t.marquee_window };
                let (bg, border, fg) = semantic_chip(t, color);
                wrapper = wrapper.child(
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(2.0))
                        .bg(bg)
                        .border_1()
                        .border_color(border)
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(if crossing { "CROSSING — touches" } else { "WINDOW — encloses" }),
                );
            }
        }
    }

    wrapper.into_any_element()
}

fn render_view_tabs(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    let right_text = if let Some(s) = &shell.snapped {
        format!("SNAP {} · {}", s.kind.name(), s.entity)
    } else if let Some(h) = &shell.hover {
        format!("HOVER {h}")
    } else if !shell.selection.is_empty() {
        format!("SEL {}", shell.selection.join(", "))
    } else {
        "Wheel: zoom at cursor · Middle-drag or PAN: pan · drag empty space: window/crossing select".into()
    };
    // Real space tabs: Model first, then sheet/layout tabs in plan.sheets declaration order,
    // then [+] to create a sheet. Model/Paper is also mirrored by the status/ribbon toggles.
    let mut tabs: Vec<AnyElement> = vec![ui_btn(
        entity,
        t,
        "viewtab-model",
        "Model",
        UiAction::SetViewMode(ViewMode::Model),
        BtnKind::Segment(shell.active_space == EntitySpace::Model),
        true,
        Some("Model tab — true-size model space (View 1:1)".into()),
    )
    .into_any_element()];
    for (i, s) in shell.plan.sheets.iter().enumerate() {
        let active = shell.active_space == EntitySpace::Sheet(i);
        let label = if s.name.is_empty() { s.id.clone() } else { s.name.clone() };
        tabs.push(
            ui_btn(
                entity,
                t,
                format!("viewtab-sheet-{}", s.id),
                label,
                UiAction::SetSpace(EntitySpace::Sheet(i)),
                BtnKind::Segment(active),
                true,
                Some(format!(
                    "Sheet tab '{}' ({}) — paper {} × {} mm, {} paper entities, {} viewports, View {}; click to switch",
                    s.name,
                    s.id,
                    fmt_mm(s.paper_w_mm),
                    fmt_mm(s.paper_h_mm),
                    s.entities.len(),
                    s.viewports.len(),
                    sheet_scale_label(s)
                )),
            )
            .into_any_element(),
        );
    }
    tabs.push(
        ui_btn(
            entity,
            t,
            "viewtab-new-sheet",
            "+",
            UiAction::NewSheet,
            BtnKind::Segment(false),
            true,
            Some("New sheet layout — creates an empty default-paper sheet via sheet.create".into()),
        )
        .into_any_element(),
    );
    // With >3 sheets the strip can exceed the available width: put the tabs in a horizontal
    // scroll container (wheel scrolls horizontally; active tab auto-scrolls into view) and show
    // explicit ‹ / › scroll affordances so later tabs and the trailing + stay reachable.
    let show_scroll = shell.plan.sheets.len() > 3;
    let tab_scroll = div()
        .id("view-tabs-scroll")
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .h_full()
        .flex_1()
        .min_w(px(0.0))
        .overflow_x_scroll()
        .track_scroll(&shell.tab_scroll)
        .children(tabs);
    let mut strip = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .w_full()
        .h(px(22.0))
        .px(px(6.0))
        .flex_none()
        .bg(hex(t.chrome))
        .border_t_1()
        .border_color(hex(t.border));
    if show_scroll {
        strip = strip.child(ui_btn(
            entity,
            t,
            "viewtab-scroll-left",
            "‹",
            UiAction::ScrollTabs(160.0),
            BtnKind::Segment(false),
            true,
            Some("Scroll sheet tabs left (wheel over the tab strip also scrolls)".into()),
        ));
    }
    strip = strip.child(tab_scroll).child(div().flex_1().max_w(px(8.0)));
    if show_scroll {
        strip = strip.child(ui_btn(
            entity,
            t,
            "viewtab-scroll-right",
            "›",
            UiAction::ScrollTabs(-160.0),
            BtnKind::Segment(false),
            true,
            Some("Scroll sheet tabs right (wheel over the tab strip also scrolls)".into()),
        ));
    }
    strip
        .child(div().flex_none().max_w(px(420.0)).text_size(px(10.5)).text_color(hex(t.ink_muted)).truncate().child(right_text))
        .into_any_element()
}

// ------------------------------------------------------------- command dock ----

fn tone_color(t: Theme, tone: Tone) -> Hsla {
    match tone {
        Tone::Command => hex(t.ink_muted),
        Tone::Info => {
            if t.is_dark() { hex(t.info) } else { hex(t.ink) }
        }
        Tone::Normal => hex(t.ink),
        Tone::Error => {
            if t.is_dark() { hex(t.error) } else { hex(t.accent) }
        }
        Tone::Success => {
            if t.is_dark() { hex(t.success) } else { hex(t.ink) }
        }
    }
}

fn render_command_dock(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    let mut dock = div().flex().flex_col().w_full().flex_none().bg(hex(t.panel)).border_t_1().border_color(hex(t.border));

    if shell.history_open {
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .px(px(8.0))
                .h(px(22.0))
                .bg(hex(t.panel_raised))
                .border_b_1()
                .border_color(hex(t.border))
                .child(panel_title(t, "COMMAND HISTORY — latest first · F2 or Esc closes"))
                .child(ui_btn(entity, t, "history-close", "Close", UiAction::HistoryToggle, BtnKind::Small, true, Some("Close command history".into())))
                .into_any_element(),
        );
        for (i, line) in shell.history.iter().rev().take(80).enumerate() {
            rows.push(
                div()
                    .id(("history-row", i))
                    .w_full()
                    .px(px(8.0))
                    .py(px(1.0))
                    .font_family("IBM Plex Mono")
                    .text_size(px(11.5))
                    .text_color(tone_color(t, line.tone))
                    .child(line.text.clone())
                    .into_any_element(),
            );
        }
        dock = dock.child(
            div()
                .id("history-scroll")
                .flex()
                .flex_col()
                .w_full()
                .max_h(px(150.0))
                .overflow_y_scroll()
                .bg(hex(t.panel))
                .children(rows),
        );
    }

    // Echo strip: last two lines plus History toggle.
    let tail: Vec<&EchoLine> = shell.history.iter().rev().take(2).collect();
    let mut echo_col = div().flex().flex_col().flex_1().min_w(px(0.0));
    for line in tail.into_iter().rev() {
        echo_col = echo_col.child(
            div()
                .w_full()
                .h(px(17.0))
                .truncate()
                .font_family("IBM Plex Mono")
                .text_size(px(11.5))
                .text_color(tone_color(t, line.tone))
                .child(line.text.clone()),
        );
    }
    let echo_strip = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .px(px(8.0))
        .py(px(3.0))
        .bg(hex(t.panel))
        .border_t_1()
        .border_color(hex(t.border))
        .child(echo_col)
        .child(ui_btn(entity, t, "history-toggle", format!("History (F2) {}", if shell.history_open { "on" } else { "off" }), UiAction::HistoryToggle, BtnKind::SmallToggle(shell.history_open), true, Some("Show or hide command history (F2)".into())));

    dock.child(echo_strip).child(shell.command.clone()).into_any_element()
}

// ---------------------------------------------------------------- palettes ----

fn palette_section(
    entity: &Entity<Shell>,
    t: Theme,
    kind: PaletteKind,
    title: &'static str,
    meta: String,
    open: bool,
    cap_h: f32,
    content: AnyElement,
) -> AnyElement {
    let header_id = format!("palette-header-{title}");
    let focused = KB_FOCUS_ID.with(|f| f.borrow().as_deref() == Some(header_id.as_str()));
    let header = div()
        .id(header_id)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .w_full()
        .h(px(22.0))
        .px(px(6.0))
        .flex_none()
        .bg(if focused { hex_a(t.focus, 0.16) } else { hex(t.panel) })
        // Always 2 px so gaining focus never shifts header content by a pixel.
        .border_b(px(2.0))
        .border_color(if focused { hex(t.focus) } else { hex(t.border) })
        .when(focused, |d| d.shadow(focus_ring(t, t.panel)))
        .cursor(CursorStyle::PointingHand)
        .hover(|s| s.bg(hex(t.panel_raised)))
        .role(gpui::accesskit::Role::Button)
        .aria_label(format!("{title} palette, {}. Click to {}.", if open { "expanded" } else { "collapsed" }, if open { "collapse" } else { "expand" }))
        .aria_expanded(open)
        .tab_stop(true)
        .on_click(make_click(entity, UiAction::Palette(kind)))
        .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(hex(t.ink)).child(title))
        .child(
            div()
                .px(px(4.0))
                .py(px(1.0))
                .rounded(px(2.0))
                .bg(hex(t.panel_raised))
                .text_size(px(9.5))
                .font_family("IBM Plex Mono")
                .text_color(hex(t.ink_muted))
                .child(meta),
        )
        .child(div().flex_1())
        .child(div().text_size(px(12.0)).text_color(hex(t.ink_muted)).child(if open { "–" } else { "+" }));
    let mut sec = div().flex().flex_col().w_full().child(header);
    if open {
        sec = sec.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .w_full()
                .px(px(6.0))
                .py(px(2.0))
                .bg(hex(t.panel))
                .border_b_1()
                .border_color(hex(t.border))
                .child(
                    // Each palette scrolls inside its own bounded body so all four headers stay visible.
                    div()
                        .id(format!("palette-body-{title}"))
                        .flex()
                        .flex_col()
                        .w_full()
                        .max_h(px(cap_h))
                        .overflow_y_scroll()
                        .child(content),
                ),
        );
    }
    sec.into_any_element()
}

fn prop_row(t: Theme, label: &'static str, value: impl Into<SharedString>) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(6.0))
        .w_full()
        .child(div().w(px(72.0)).flex_none().text_size(px(10.0)).text_color(hex(t.ink_muted)).child(label))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_family("IBM Plex Mono")
                .text_size(px(10.5))
                .line_height(px(14.0))
                .text_color(hex(t.ink))
                .child(value.into()),
        )
        .into_any_element()
}

fn swatch(color: u32, t: Theme, size: f32) -> AnyElement {
    div()
        .w(px(size))
        .h(px(size))
        .flex_none()
        .rounded(px(2.0))
        .bg(hex(color))
        .border_1()
        .border_color(hex(t.border))
        .into_any_element()
}

fn short_linetype(lt: &str) -> &str {
    match lt {
        "continuous" => "cont",
        "dashed" => "dash",
        "center" => "ctr",
        "hidden" => "hid",
        "dotted" => "dot",
        other => other,
    }
}

fn properties_content(shell: &Shell, t: Theme) -> AnyElement {
    if shell.selection.is_empty() {
        return div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .child(div().text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(hex(t.ink)).child("No selection"))
            .child(small_note(t, "Select an entity in the drawing — click, drag a window (left→right) or crossing (right→left), Shift-click, or type SELECT kind:line — to inspect its fields and layer."))
            .into_any_element();
    }
    if shell.selection.len() > 1 {
        let layers: Vec<String> = {
            let mut v: Vec<String> = shell
                .selection
                .iter()
                .filter_map(|id| shell.plan.entity(id))
                .map(|e| e.layer.clone())
                .collect();
            v.sort();
            v.dedup();
            v
        };
        let ids = if shell.selection.len() > 8 {
            format!("{} … (+{})", shell.selection[..8].join(", "), shell.selection.len() - 8)
        } else {
            shell.selection.join(", ")
        };
        return div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .child(div().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(hex(t.ink)).child(format!("{} objects selected", shell.selection.len())))
            .child(prop_row(t, "IDs", ids))
            .child(prop_row(t, "Layers", layers.join(", ")))
            .child(small_note(t, "MOVE / COPY / ROTATE / ERASE act on the whole selection. Properties shows one entity's fields at a time — click a single object to inspect it."))
            .into_any_element();
    }
    let Some(e) = shell.selected_entity_for_props() else {
        return small_note(t, "The selected entity is not in this plan (reopen the plan or clear the selection with Esc).");
    };
    let layer = shell.plan.layer(&e.layer);
    let layer_text = match layer {
        Some(l) => format!("{} · {} · {}mm {}", e.layer, hex_string(l.color), fmt_mm(l.lineweight_mm), short_linetype(&l.linetype)),
        None => format!("{} (layer missing)", e.layer),
    };
    let space_text = match shell.plan.entity_space(&e.id) {
        Some(EntitySpace::Model) => "Model space".to_string(),
        Some(EntitySpace::Sheet(i)) => match shell.plan.sheets.get(i) {
            Some(s) => format!("Sheet {} ({})", s.name, s.id),
            None => "Sheet".to_string(),
        },
        None => "unknown".to_string(),
    };
    let mut rows: Vec<AnyElement> = Vec::new();
    rows.push(prop_row(t, "ID", e.id.clone()));
    rows.push(prop_row(t, "Kind", e.kind()));
    rows.push(prop_row(t, "Space", space_text));
    rows.push(prop_row(t, "Layer", layer_text));
    let state_text = if e.is_proposed() { "PROPOSED — dashed ghost, never issued".to_string() } else { "confirmed / issued".to_string() };
    let state_swatch = if e.is_proposed() { t.proposed_ink } else { layer.map(|l| l.color).unwrap_or(t.ink) };
    rows.push(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .child(div().w(px(72.0)).flex_none().text_size(px(10.0)).text_color(hex(t.ink_muted)).child("State"))
            .child(swatch(state_swatch, t, 10.0))
            .child(div().flex_1().min_w(px(0.0)).font_family("IBM Plex Mono").text_size(px(10.5)).text_color(if e.is_proposed() { hex(t.proposed_ink) } else { hex(t.ink) }).child(state_text))
            .into_any_element(),
    );
    rows.push(prop_row(t, "Provenance", if e.provenance.is_empty() { "not recorded".to_string() } else { e.provenance.clone() }));
    match &e.shape {
        Shape::Line { a, b } => {
            rows.push(prop_row(t, "Start mm", format!("{}, {}", fmt_mm(a.x), fmt_mm(a.y))));
            rows.push(prop_row(t, "End mm", format!("{}, {}", fmt_mm(b.x), fmt_mm(b.y))));
            rows.push(prop_row(t, "Length mm", format!("{}  DERIVED", fmt_mm(a.distance(*b)))));
        }
        Shape::Polyline { pts, bulges_mdeg, closed } => {
            rows.push(prop_row(t, "Vertices", format!("{} · {}", pts.len(), if *closed { "closed" } else { "open" })));
            let bulged = bulges_mdeg.iter().filter(|b| **b != 0).count();
            if bulged > 0 {
                rows.push(prop_row(t, "Bulge segs", format!("{bulged} included-angle arcs")));
            }
            let flat = flatten_entity(e);
            let len: f64 = flat.windows(2).map(|w| w[0].distance(w[1])).sum();
            rows.push(prop_row(t, "Length mm", format!("{}  DERIVED", fmt_mm(len))));
        }
        Shape::Arc { center, radius, start_deg, sweep_deg } => {
            rows.push(prop_row(t, "Centre mm", format!("{}, {}", fmt_mm(center.x), fmt_mm(center.y))));
            rows.push(prop_row(t, "Radius mm", fmt_mm(*radius)));
            rows.push(prop_row(t, "Start / sweep", format!("{:.2}° / {:.2}°", start_deg, sweep_deg)));
            let len = radius * sweep_deg.abs().to_radians();
            rows.push(prop_row(t, "Arc length", format!("{} mm  DERIVED", fmt_mm(len))));
        }
        Shape::Circle { center, radius } => {
            rows.push(prop_row(t, "Centre mm", format!("{}, {}", fmt_mm(center.x), fmt_mm(center.y))));
            rows.push(prop_row(t, "Radius mm", fmt_mm(*radius)));
            rows.push(prop_row(t, "Diameter mm", format!("{}  DERIVED", fmt_mm(radius * 2.0))));
        }
        Shape::Ellipse { center, major, minor, rotation_deg, start_deg, sweep_deg } => {
            rows.push(prop_row(t, "Centre mm", format!("{}, {}", fmt_mm(center.x), fmt_mm(center.y))));
            rows.push(prop_row(t, "Major / minor", format!("{} / {} mm", fmt_mm(*major), fmt_mm(*minor))));
            rows.push(prop_row(t, "Rotation", format!("{:.2}°", rotation_deg)));
            rows.push(prop_row(t, "Start / sweep", format!("{:.2}° / {:.2}°", start_deg, sweep_deg)));
        }
        Shape::Spline { control_points, degree, closed } => {
            rows.push(prop_row(t, "Controls", format!("{} · degree {} · {}", control_points.len(), degree, if *closed { "closed" } else { "open" })));
            let pts = flatten_entity(e);
            let len: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
            rows.push(prop_row(t, "Length mm", format!("{}  DERIVED (sampled)", fmt_mm(len))));
        }
        Shape::Text { position, height, rotation_deg, text } => {
            rows.push(prop_row(t, "Text", text.clone()));
            rows.push(prop_row(t, "Insertion mm", format!("{}, {}", fmt_mm(position.x), fmt_mm(position.y))));
            rows.push(prop_row(t, "Height mm", fmt_mm(*height)));
            rows.push(prop_row(t, "Rotation", format!("{:.2}°", rotation_deg)));
        }
    }
    let nc_count = shell.report.register.not_claimed.split(',').filter(|s| !s.trim().is_empty()).count();
    rows.push(prop_row(t, "Not claimed", if nc_count == 0 { "none".to_string() } else { format!("{nc_count} items — see Register") }));
    rows.push(small_note(t, "export-json fields · DERIVED = display only."));
    div().flex().flex_col().gap(px(2.0)).w_full().children(rows).into_any_element()
}

fn layers_content(shell: &Shell, entity: &Entity<Shell>, t: Theme) -> AnyElement {
    let editable = shell.core.supports("layer.set");
    let mut col = div().flex().flex_col().gap(px(4.0)).w_full();
    if !editable {
        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .px(px(5.0))
                .py(px(3.0))
                .rounded(px(2.0))
                .bg(hex(t.panel_raised))
                .border_1()
                .border_color(hex(t.border))
                .child(div().text_size(px(10.0)).font_weight(FontWeight::SEMIBOLD).text_color(hex(t.ink)).child("Visibility / lock toggles need layer.set"))
                .child(small_note(t, &format!("{} — layers are read-only in this build; making a layer current still works.", shell.core.missing_message("layer.set").split(" — ").next().unwrap_or("layer.set is not available"))))
                .into_any_element(),
        );
    }
    let mut rows: Vec<AnyElement> = Vec::new();
    for l in &shell.plan.layers {
        let current = l.name == shell.current_layer;
        let count = shell.plan.layer_entity_count(&l.name);
        let name_label = format!("{}  ·  {}", l.name, count);
        let name_btn = ui_btn(
            entity,
            t,
            format!("layer-current-{}", l.name),
            name_label,
            UiAction::LayerCurrent(l.name.clone()),
            BtnKind::LayerName(current),
            true,
            Some(format!("Make layer '{}' current ({} entities). {} colour {}, lineweight {} mm, {}; {}, {}.", l.name, count, if current { "Current layer." } else { "" }, hex_string(l.color), fmt_mm(l.lineweight_mm), l.linetype, if l.visible { "visible" } else { "hidden" }, if l.locked { "locked" } else { "unlocked" })),
        );
        let mut row_children: Vec<AnyElement> = vec![
            swatch(l.color, t, 11.0),
            // Override the button's flex_none so the name fills the row while keeping its states.
            div().flex_1().min_w(px(0.0)).flex().flex_row().child(name_btn.flex_1().min_w(px(0.0)).justify_start()).into_any_element(),
        ];
        if editable {
            row_children.push(
                ui_btn(
                    entity,
                    t,
                    format!("layer-vis-{}", l.name),
                    if l.visible { "on" } else { "off" },
                    UiAction::LayerToggleVisible(l.name.clone()),
                    BtnKind::LayerToggle(l.visible),
                    true,
                    Some(format!("Layer '{}' visibility: {}. Toggle via layer.set.", l.name, if l.visible { "visible" } else { "hidden" })),
                )
                .into_any_element(),
            );
            row_children.push(
                ui_btn(
                    entity,
                    t,
                    format!("layer-lock-{}", l.name),
                    if l.locked { "unlock" } else { "lock" },
                    UiAction::LayerToggleLocked(l.name.clone()),
                    BtnKind::LayerToggle(l.locked),
                    true,
                    Some(format!("Layer '{}' is {}. Toggle lock via layer.set.", l.name, if l.locked { "locked" } else { "unlocked" })),
                )
                .into_any_element(),
            );
        } else {
            row_children.push(div().flex_none().font_family("IBM Plex Mono").text_size(px(10.0)).text_color(hex(t.ink_muted)).child(format!("{} · {}", if l.visible { "visible" } else { "hidden" }, if l.locked { "locked" } else { "unlocked" })).into_any_element());
        }
        if current {
            row_children.push(
                div()
                    .flex_none()
                    .px(px(4.0))
                    .py(px(1.0))
                    .rounded(px(2.0))
                    .bg(hex_a(t.focus, 0.14))
                    .border_1()
                    .border_color(hex(t.focus))
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(selected_fg(t))
                    .child("CURRENT")
                    .into_any_element(),
            );
        }
        rows.push(div().flex().flex_row().items_center().gap(px(4.0)).w_full().children(row_children).into_any_element());
    }
    col = col.child(div().flex().flex_col().gap(px(1.0)).w_full().children(rows));
    col.child(small_note(t, "Click a name to make it current · create: LAYER NEW name")).into_any_element()
}

fn proposals_content(shell: &Shell, entity: &Entity<Shell>, t: Theme) -> AnyElement {
    let proposed = shell.plan.proposed_entities();
    let mut col = div().flex().flex_col().gap(px(5.0)).w_full();
    col = col.child(
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(5.0))
            .w_full()
            .child(div().mt(px(2.0)).flex_none().child(swatch(t.proposed_ink, t, 10.0)))
            .child(div().flex_1().min_w(px(0.0)).text_size(px(10.0)).line_height(px(14.0)).text_color(hex(t.ink)).child(format!("PROPOSED = dashed purple ghost (model {}, paper {}, print #7C3AED), never issued · report: {}", hex_string(t.proposed_ink), hex_string(t.proposed_paper), shell.report.proposed)))
            .into_any_element(),
    );
    if proposed.is_empty() {
        col = col
            .child(div().text_size(px(11.0)).font_weight(FontWeight::MEDIUM).text_color(hex(t.ink)).child("No proposed changes in this plan"))
            .child(small_note(t, &format!("{} confirmed entities in report. Agent proposal cards (ghost preview, Accept / Reject / Edit) arrive in UI-1.", shell.report.confirmed)));
        return col.into_any_element();
    }
    let can_accept = shell.core.supports("drawing.accept");
    let n = proposed.len();
    let mut rows: Vec<AnyElement> = Vec::new();
    for e in proposed.iter().take(14) {
        let label = format!("{} · {} · {}", e.id, e.kind(), e.layer);
        rows.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .w_full()
                .child(
                    ui_btn(entity, t, format!("proposal-row-{}", e.id), label, UiAction::SelectEntity(e.id.clone()), BtnKind::Small, true, Some(format!("Select proposed entity {} ({}, layer {})", e.id, e.kind(), e.layer)))
                        .flex_1()
                        .min_w(px(0.0))
                        .justify_start(),
                )
                .when(can_accept, |d| {
                    d.child(ui_btn(entity, t, format!("proposal-accept-{}", e.id), "Accept", UiAction::AcceptOne(e.id.clone()), BtnKind::SmallPrimary, true, Some(format!("Confirm proposed entity {} as issued (undoable)", e.id))))
                })
                .into_any_element(),
        );
    }
    if n > 14 {
        rows.push(small_note(t, &format!("… {} more proposed entities in this plan", n - 14)).into_any_element());
    }
    col = col.child(div().flex().flex_col().gap(px(3.0)).w_full().children(rows));
    col = col.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .when(can_accept, |d| {
                d.child(ui_btn(entity, t, "proposal-accept-all", format!("Accept all proposed ({n})"), UiAction::AcceptAll, BtnKind::SmallPrimary, true, Some(format!("Confirm all {n} PROPOSED entities as issued — one undoable edit"))))
            })
            .child(small_note(t, "Reject / Edit arrive with proposal review in UI-1.")),
    );
    col.into_any_element()
}

fn inbox_content(shell: &Shell, entity: &Entity<Shell>, t: Theme) -> AnyElement {
    let total = shell.inbox.len();
    let errors = shell.inbox.iter().filter(|e| e.severity == Severity::Error).count();
    let warnings = shell.inbox.iter().filter(|e| e.severity == Severity::Warning).count();
    let filter = shell.inbox_filter;
    let chip = |id: &'static str, label: String, f: InboxFilter, active: bool, aria: String| -> AnyElement {
        ui_btn(entity, t, id, label, UiAction::InboxFilter(f), BtnKind::SmallToggle(active), true, Some(aria)).into_any_element()
    };
    let mut col = div().flex().flex_col().gap(px(5.0)).w_full();
    col = col.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .w_full()
            .child(chip("inbox-f-all", format!("All {total}"), InboxFilter::All, filter == InboxFilter::All, "Show all Error Inbox items".into()))
            .child(chip("inbox-f-err", format!("Errors {errors}"), InboxFilter::Errors, filter == InboxFilter::Errors, "Show errors only".into()))
            .child(chip("inbox-f-warn", format!("Warnings {warnings}"), InboxFilter::Warnings, filter == InboxFilter::Warnings, "Show warnings only".into()))
            .child(div().flex_1())
            .child(ui_btn(entity, t, "inbox-clear", "Clear all", UiAction::InboxClear, BtnKind::SmallDanger, total > 0, Some("Acknowledge and clear all reviewed inbox items".into()))),
    );
    let entries: Vec<&InboxEntry> = shell
        .inbox
        .iter()
        .filter(|e| match filter {
            InboxFilter::All => true,
            InboxFilter::Errors => e.severity == Severity::Error,
            InboxFilter::Warnings => e.severity != Severity::Error,
        })
        .collect();
    if entries.is_empty() {
        let (title, hint) = if total == 0 {
            if shell.home {
                ("No errors or skipped items", "Failed commands, CLI errors, gallery/settings warnings and skipped imports land here as rows — never a toast.")
            } else {
                ("No errors or skipped items in this plan", "Failed commands, CLI errors and skipped imports land here as rows — never a toast.")
            }
        } else {
            ("No items match this filter", "Switch the filter to All to see the remaining inbox items.")
        };
        col = col
            .child(div().text_size(px(11.0)).font_weight(FontWeight::MEDIUM).text_color(hex(t.ink)).child(title))
            .child(small_note(t, hint));
        return col.into_any_element();
    }
    let mut rows: Vec<AnyElement> = Vec::new();
    for e in entries {
        let color = match e.severity {
            Severity::Error => t.error,
            Severity::Warning => t.warning,
            Severity::Info => t.info,
        };
        let (bg, border, fg) = semantic_chip(t, color);
        let affected_existing: Vec<String> = e.affected.iter().filter(|id| shell.plan.entity(id).is_some()).cloned().collect();
        let clickable = !affected_existing.is_empty();
        let row_id = format!("inbox-row-{}", e.seq);
        let row_focused = KB_FOCUS_ID.with(|f| f.borrow().as_deref() == Some(row_id.as_str()));
        let row_aria = format!(
            "Error Inbox item #{}, {}. Source {}. {} Status {}. {}{}",
            e.seq,
            e.severity.label(),
            e.source,
            e.message,
            e.status,
            if e.affected.is_empty() { String::new() } else { format!("Affected id: {}. ", e.affected.join(", ")) },
            if clickable { "Activate to select and highlight the affected entity." } else { "No plan entity to highlight." }
        );
        let mut msg = div()
            .id(format!("inbox-msg-{}", e.seq))
            .role(if clickable { gpui::accesskit::Role::Button } else { gpui::accesskit::Role::Group })
            .aria_label(row_aria)
            .tab_stop(clickable)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .w_full()
            .cursor(if clickable { CursorStyle::PointingHand } else { CursorStyle::Arrow })
            .when(clickable, |d| d.hover(|s| s.bg(hex(t.panel_raised))).on_click(make_click(entity, UiAction::InboxRow(e.seq))))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .w_full()
                    .child(
                        div()
                            .flex_none()
                            .px(px(4.0))
                            .py(px(1.0))
                            .rounded(px(2.0))
                            .bg(bg)
                            .border_1()
                            .border_color(border)
                            .text_size(px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(fg)
                            .child(e.severity.label()),
                    )
                    .child(div().flex_1().min_w(px(0.0)).truncate().font_family("IBM Plex Mono").text_size(px(10.0)).text_color(hex(t.ink_muted)).child(e.source.clone()))
                    .child(div().flex_none().font_family("IBM Plex Mono").text_size(px(9.5)).text_color(hex(t.ink_muted)).child(format!("#{} {}", e.seq, e.time))),
            )
            .child(div().w_full().min_w(px(0.0)).text_size(px(10.5)).line_height(px(14.0)).text_color(hex(t.ink)).child(e.message.clone()));
        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .w_full()
            .child(
                div()
                    .flex_none()
                    .font_family("IBM Plex Mono")
                    .text_size(px(10.0))
                    .text_color(hex(t.ink_muted))
                    .child(format!("status: {}", e.status)),
            )
            .when(!e.affected.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .px(px(4.0))
                        .py(px(1.0))
                        .rounded(px(2.0))
                        .bg(hex(t.panel_raised))
                        .font_family("IBM Plex Mono")
                        .text_size(px(10.0))
                        .text_color(hex(t.ink))
                        .child(format!("id: {}", e.affected.join(", "))),
                )
            })
            .child(div().flex_1())
            .child(ui_btn(entity, t, format!("inbox-ack-{}", e.seq), "Ack", UiAction::InboxAck(e.seq), BtnKind::Small, true, Some(format!("Acknowledge inbox item #{}", e.seq))));
        rows.push(
            div()
                .id(row_id)
                .role(gpui::accesskit::Role::Group)
                .aria_label(format!("Error Inbox item #{} ({})", e.seq, e.severity.label()))
                .flex()
                .flex_col()
                .gap(px(3.0))
                .w_full()
                .px(px(6.0))
                .py(px(5.0))
                .rounded(px(2.0))
                .border_1()
                .border_color(if row_focused { hex(t.focus) } else { hex(t.border) })
                .bg(if row_focused { hex_a(t.focus, 0.10) } else { hex(t.panel) })
                .when(row_focused, |d| d.shadow(focus_ring(t, t.panel)))
                .child(msg)
                .child(footer)
                .into_any_element(),
        );
    }
    col = col.child(div().flex().flex_col().gap(px(3.0)).w_full().children(rows));
    col.child(small_note(t, "Rows stay until acknowledged or cleared. Click a row with an id to select and highlight it.")).into_any_element()
}

fn render_palettes(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    let proposed = shell.plan.proposed_count();
    let errors = shell.inbox.iter().filter(|e| e.severity == Severity::Error).count();
    let warnings = shell.inbox.len() - errors;
    let props_meta = if shell.selection.is_empty() {
        "none".to_string()
    } else if shell.selection.len() == 1 {
        shell.selection[0].clone()
    } else {
        format!("{} selected", shell.selection.len())
    };
    let layers_meta = format!("{} · current {}", shell.plan.layers.len(), shell.current_layer);
    let proposals_meta = match &shell.report.raw {
        _ => format!("{proposed} proposed"),
    };
    let inbox_meta = format!("{errors} err · {warnings} warn");
    let inbox_cap = if shell.inbox.is_empty() { 92.0 } else { 136.0 };

    div()
        .id("palettes-scroll")
        .flex()
        .flex_col()
        .w(px(288.0))
        .flex_none()
        .h_full()
        .bg(hex(t.panel))
        .border_l_1()
        .border_color(hex(t.border))
        .overflow_y_scroll()
        .child(palette_section(entity, t, PaletteKind::Properties, "PROPERTIES", props_meta, shell.open_properties, 174.0, properties_content(shell, t)))
        .child(palette_section(entity, t, PaletteKind::Layers, "LAYERS", layers_meta, shell.open_layers, 172.0, layers_content(shell, entity, t)))
        .child(palette_section(entity, t, PaletteKind::Proposals, "PROPOSALS", proposals_meta, shell.open_proposals, 92.0, proposals_content(shell, entity, t)))
        .child(palette_section(entity, t, PaletteKind::Inbox, "ERROR INBOX", inbox_meta, shell.open_inbox, inbox_cap, inbox_content(shell, entity, t)))
        .into_any_element()
}

// ------------------------------------------------------ overlays and status ----

fn render_cycle_picker(shell: &Shell, entity: &Entity<Shell>) -> Option<AnyElement> {
    let picker = shell.cycle_picker.as_ref()?;
    let v = shell.viewport?;
    let t = shell.theme;
    let lx = (picker.x - v.x + 14.0).clamp(6.0, (v.w - 286.0).max(6.0));
    let ly = (picker.y - v.y + 10.0).clamp(6.0, (v.h - 190.0).max(6.0));
    let mut rows: Vec<AnyElement> = Vec::new();
    for (i, id) in picker.ids.iter().take(10).enumerate() {
        let Some(e) = shell.plan.entity(id) else { continue };
        let label = format!("{:<6} {:<9} layer {}", e.id, e.kind(), e.layer);
        let rid = format!("cycle-row-{i}");
        let focused = KB_FOCUS_ID.with(|f| f.borrow().as_deref() == Some(rid.as_str()));
        let mut r = div()
            .id(rid)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .h(px(24.0))
            .px(px(8.0))
            .bg(if focused { hex_a(t.focus, 0.16) } else { hex(t.panel) })
            .when(focused, |d| d.shadow(focus_ring(t, t.panel)))
            .cursor(CursorStyle::PointingHand)
            .hover(|s| s.bg(hex(t.panel_raised)))
            .role(gpui::accesskit::Role::Button)
            .aria_label(format!(
                "Selection cycling: pick {} ({}, layer {}, {}). Press Enter to select.",
                e.id,
                e.kind(),
                e.layer,
                if e.is_proposed() { "PROPOSED" } else { "issued" }
            ))
            .tab_stop(true)
            .on_click(make_click(entity, UiAction::CyclePick(e.id.clone())))
            .child(div().flex_1().min_w(px(0.0)).truncate().font_family("IBM Plex Mono").text_size(px(11.0)).text_color(hex(t.ink)).child(label));
        if e.is_proposed() {
            r = r.child(div().flex_none().text_size(px(10.0)).font_weight(FontWeight::SEMIBOLD).text_color(if t.is_dark() { hex(t.proposed_ink) } else { hex(t.ink) }).child("PROPOSED"));
        } else {
            r = r.child(div().flex_none().text_size(px(10.0)).text_color(hex(t.ink_muted)).child("issued"));
        }
        rows.push(r.into_any_element());
    }
    Some(
        div()
            .id("cycle-picker")
            .occlude()
            .absolute()
            .left(px(lx))
            .top(px(ly))
            .w(px(280.0))
            .flex()
            .flex_col()
            .bg(hex(t.panel))
            .border_1()
            .border_color(hex(t.focus))
            .rounded(px(3.0))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(24.0))
                    .px(px(8.0))
                    .bg(hex(t.panel_raised))
                    .border_b_1()
                    .border_color(hex(t.border))
                    .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(hex(t.ink)).child(format!("SELECTION CYCLING · {} overlapping", picker.ids.len())))
                    .child(div().flex_1())
                    .child(div().text_size(px(10.0)).text_color(hex(t.ink_muted)).child("Esc closes")),
            )
            .children(rows)
            .into_any_element(),
    )
}

fn render_register_popup(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    let errors = shell.inbox.iter().filter(|e| e.severity == Severity::Error).count();
    let warnings = shell.inbox.len() - errors;
    let reg = &shell.report.register;
    div()
        .id("register-popup")
        .occlude()
        .absolute()
        .right(px(12.0))
        .bottom(px(38.0))
        .w(px(470.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(4.0))
        .bg(hex(t.panel))
        .border_1()
        .border_color(hex(t.focus))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .child(panel_title(t, "REGISTER — from scarpa-loop report"))
                .child(div().flex_1())
                .child(ui_btn(entity, t, "register-close", "Close", UiAction::RegisterToggle, BtnKind::Small, true, Some("Close register breakdown".into()))),
        )
        .child(div().font_family("IBM Plex Mono").text_size(px(11.5)).line_height(px(17.0)).text_color(hex(t.ink)).child(reg.full_line()))
        .child(div().w_full().h(px(1.0)).bg(hex(t.border)))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .text_size(px(11.0))
                .text_color(hex(t.ink))
                .child(format!("Error Inbox: {errors} error · {warnings} warning"))
                .child(format!("PROPOSED entities: {} (ghost)", shell.report.proposed))
                .child(format!("Confirmed: {}", shell.report.confirmed))
                .child(format!("Total: {}", shell.report.total)),
        )
        .child(small_note(t, &format!("Not claimed: {}. PROPOSED objects are dashed purple ghosts (model {}, paper {}, print/SVG #7C3AED) and are never printed as issued. Counts refresh after every committed edit.", if reg.not_claimed.is_empty() { "—" } else { &reg.not_claimed }, hex_string(t.proposed_ink), hex_string(t.proposed_paper))))
        .into_any_element()
}

// ------------------------------------------------------------ preferences ----

fn pref_chip(t: Theme, text: impl Into<SharedString>, color: u32, filled: bool) -> AnyElement {
    let (bg, border, fg) = if filled {
        let (bg, border, fg) = semantic_chip(t, color);
        (bg, border, fg)
    } else {
        (hex(t.panel_raised), hex(t.border), hex(t.ink_muted))
    };
    div()
        .flex_none()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(2.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(px(9.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(text.into())
        .into_any_element()
}

fn prefs_section(t: Theme, title: &'static str, children: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .w_full()
        .pb(px(6.0))
        .border_b_1()
        .border_color(hex(t.border))
        .child(div().text_size(px(11.5)).font_weight(FontWeight::BOLD).text_color(hex(t.ink)).child(title))
        .children(children)
        .into_any_element()
}

fn prefs_job_progress(t: Theme, job: &DownloadJob) -> AnyElement {
    let frac = if job.total > 0 { ((job.downloaded as f64 / job.total as f64).clamp(0.0, 1.0)) as f32 } else { 0.0 };
    let bar = div()
        .w_full()
        .h(px(6.0))
        .rounded(px(2.0))
        .bg(hex(t.border))
        .overflow_hidden()
        .child(div().h_full().w(relative(frac)).bg(hex(t.focus)));
    let downloaded = prefs::fmt_bytes(job.downloaded);
    let total = if job.total > 0 { prefs::fmt_bytes(job.total) } else { "total unknown".into() };
    let pct = if job.total > 0 { format!(" · {:.0}%", frac * 100.0) } else { String::new() };
    let status = if job.cancelling {
        "cancelling…".to_string()
    } else if job.status.is_empty() {
        "downloading".to_string()
    } else {
        job.status.clone()
    };
    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .min_w(px(0.0))
        .child(bar)
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .gap(px(6.0))
                .w_full()
                .min_w(px(0.0))
                .font_family("IBM Plex Mono")
                .text_size(px(9.5))
                .text_color(hex(t.ink))
                .child(div().min_w(px(0.0)).truncate().child(format!("{downloaded} / {total}{pct}")))
                .child(div().flex_none().child(status)),
        )
        .child(small_note(
            t,
            if job.cancelling {
                "Cancel requested — waiting for scarpa-speech to clean the partial file; the child is killed after a short grace period if it does not exit. Other model actions stay locked until this finishes."
            } else {
                "One-time download into the models folder; checksum-verified before install."
            },
        ));
    if let Some(err) = &job.error {
        col = col.child(div().w_full().min_w(px(0.0)).overflow_hidden().text_size(px(10.0)).line_height(px(14.0)).text_color(hex(t.error)).child(format!("Download error: {err}")));
    }
    col.into_any_element()
}

/// 44 px-high Cancel/Cancelling control shared by the inline model row and the catalog-independent
/// active-download block. While cancellation is in flight it renders disabled with an accessible
/// "unavailable" state instead of vanishing.
fn prefs_cancel_button(entity: &Entity<Shell>, t: Theme, id: &str, job: &DownloadJob) -> AnyElement {
    if job.cancelling {
        ui_btn(
            entity,
            t,
            format!("pref-model-cancel-{id}"),
            "Cancelling…",
            UiAction::PrefCancel(id.to_string()),
            BtnKind::DangerLarge,
            false,
            Some(format!(
                "Cancelling download of {} — waiting for scarpa-speech models cancel and child exit",
                job.model_name
            )),
        )
        .into_any_element()
    } else {
        ui_btn(
            entity,
            t,
            format!("pref-model-cancel-{id}"),
            "Cancel download",
            UiAction::PrefCancel(id.to_string()),
            BtnKind::DangerLarge,
            true,
            Some(format!(
                "Cancel download of {} — asks scarpa-speech models cancel to clean the partial file, waits up to 600 ms for the child to exit, then kills it if needed",
                job.model_name
            )),
        )
        .into_any_element()
    }
}

/// Active job block rendered outside the catalog list when the catalog is missing/errored/unloaded
/// or the downloading model is absent from the current list: the job and its Cancel control never
/// disappear just because a Refresh failed.
fn prefs_active_download_block(entity: &Entity<Shell>, t: Theme, id: &str, job: &DownloadJob) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .w_full()
        .min_w(px(0.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(2.0))
        .bg(hex_a(t.info, 0.08))
        .border_1()
        .border_color(hex_a(t.info, 0.6))
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(t.ink))
                .child(format!("Active download — {} ({id})", job.model_name)),
        )
        .child(small_note(
            t,
            "The catalog status is unavailable or does not list this model, but the download job is still tracked and cancellable here.",
        ))
        .child(prefs_job_progress(t, job))
        .child(row(vec![prefs_cancel_button(entity, t, id, job)]))
        .into_any_element()
}

fn prefs_model_row(
    shell: &Shell,
    entity: &Entity<Shell>,
    t: Theme,
    m: &prefs::SpeechModel,
    models_dir: &Path,
    cli_active: Option<&str>,
) -> AnyElement {
    let job = shell.downloads.get(&m.id);
    let downloading = job.is_some();
    let any_download = !shell.downloads.is_empty();
    let row_active = prefs::row_is_active(m, &shell.settings.speech.model_id, cli_active);
    let (status_label, status_color, filled) = if let Some(job) = job {
        if job.cancelling {
            ("CANCELLING", t.warning, true)
        } else {
            ("DOWNLOADING", t.info, true)
        }
    } else if row_active {
        ("ACTIVE", t.success, true)
    } else if m.active && m.is_usable() {
        // Truthful CLI state when the user's selection is different or empty: never a green
        // ACTIVE chip for a model that is not installed+present+selected.
        ("CLI ACTIVE", t.info, true)
    } else if m.file_unavailable() {
        // Manifest entry exists but file_present:false (missing file or size mismatch): not usable.
        ("UNAVAILABLE", t.warning, true)
    } else if m.installed {
        ("INSTALLED", t.primary, true)
    } else {
        ("MISSING", t.ink_muted, false)
    };
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .w_full()
        .min_w(px(0.0))
        .px(px(8.0))
        .py(px(5.0))
        .bg(if row_active || downloading {
            hex_a(t.focus, 0.08)
        } else if m.file_unavailable() {
            hex_a(t.warning, 0.06)
        } else {
            hex(t.panel)
        })
        .border_b_1()
        .border_color(hex(t.border));
    let mut title = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .w_full()
        .min_w(px(0.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(t.ink))
                .child(m.name.clone()),
        );
    if m.recommended {
        title = title.child(pref_chip(t, "RECOMMENDED", t.info, true));
    }
    title = title.child(pref_chip(t, status_label, status_color, filled));
    d = d.child(title);
    let engine = if m.engine.is_empty() { "engine not reported" } else { m.engine.as_str() };
    d = d.child(
        div()
            .w_full()
            .min_w(px(0.0))
            .overflow_hidden()
            .font_family("IBM Plex Mono")
            .text_size(px(10.0))
            .line_height(px(14.0))
            .text_color(hex(t.ink_muted))
            .child(format!("{} · {} · {}", m.id, engine, prefs::fmt_bytes(m.size_bytes))),
    );
    let langs = if m.languages.is_empty() { "languages not reported".to_string() } else { m.languages.join(", ") };
    d = d.child(
        div()
            .w_full()
            .min_w(px(0.0))
            .overflow_hidden()
            .text_size(px(10.5))
            .line_height(px(14.0))
            .text_color(hex(t.ink))
            .child(format!("Languages: {langs}")),
    );
    let mut chip_row: Vec<AnyElement> = vec![
        pref_chip(t, if m.streaming { "STREAMING" } else { "BATCH" }, t.info, m.streaming),
        pref_chip(t, if m.punctuation { "PUNCTUATION" } else { "NO PUNCTUATION" }, t.info, m.punctuation),
    ];
    if let Some(note) = &m.speed_note {
        chip_row.push(div().flex_1().min_w(px(0.0)).truncate().text_size(px(9.5)).text_color(hex(t.ink_muted)).child(note.clone()).into_any_element());
    }
    d = d.child(row(chip_row));
    let mut provenance = format!("Licence / attribution: {}", if m.licence.trim().is_empty() { "not stated" } else { m.licence.trim() });
    if let Some(a) = &m.attribution {
        provenance.push_str(&format!(" · {a}"));
    }
    d = d.child(
        div()
            .w_full()
            .min_w(px(0.0))
            .overflow_hidden()
            .text_size(px(9.5))
            .line_height(px(13.0))
            .text_color(hex(t.ink_muted))
            .child(provenance),
    );
    let mut links: Vec<String> = Vec::new();
    if let Some(lu) = &m.licence_url {
        links.push(format!("Licence URL: {lu}"));
    }
    if let Some(u) = &m.url {
        links.push(format!("Source: {u}"));
    }
    if !links.is_empty() {
        d = d.child(
            div()
                .w_full()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_size(px(9.5))
                .line_height(px(13.0))
                .text_color(hex(t.ink_muted))
                .child(links.join(" · ")),
        );
    }
    if m.file_unavailable() {
        d = d.child(
            div()
                .w_full()
                .min_w(px(0.0))
                .overflow_hidden()
                .px(px(6.0))
                .py(px(4.0))
                .rounded(px(2.0))
                .bg(hex_a(t.warning, 0.12))
                .border_1()
                .border_color(hex_a(t.warning, 0.65))
                .text_size(px(10.0))
                .line_height(px(14.0))
                .text_color(hex(t.ink))
                .child(
                    "Manifest entry exists, but the model file is missing or its size does not match the recorded size (file_present:false) — not installed/usable until repaired with Download or removed. Set active is disabled.",
                ),
        );
    }
    if m.installed {
        if let Some(path) = &m.path {
            let path_label = if m.file_present {
                format!("Installed at {path}")
            } else {
                format!("Recorded path: {path} (missing or size mismatch)")
            };
            d = d.child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .font_family("IBM Plex Mono")
                    .text_size(px(9.5))
                    .text_color(hex(if m.file_present { t.ink_muted } else { t.warning }))
                    .truncate()
                    .child(path_label),
            );
        }
    }
    if let Some(job) = job {
        d = d.child(prefs_job_progress(t, job));
    }
    if let Some((eid, msg)) = &shell.last_download_error {
        if eid == &m.id {
            d = d.child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_size(px(10.0))
                    .line_height(px(14.0))
                    .text_color(hex(t.error))
                    .child(msg.clone()),
            );
        }
    }
    let mut actions: Vec<AnyElement> = Vec::new();
    if let Some(job) = job {
        actions.push(prefs_cancel_button(entity, t, &m.id, job));
    } else if m.file_unavailable() {
        // Manifest installed but file missing/size-mismatched: repair download + Remove are
        // offered; Set active is rendered disabled with an accessible reason and never offered
        // to keyboard focus.
        actions.push(
            ui_btn(
                entity,
                t,
                format!("pref-model-download-{}", m.id),
                if any_download {
                    "Repair download".to_string()
                } else {
                    format!("Repair download ({})", prefs::fmt_bytes(m.size_bytes))
                },
                UiAction::PrefDownload(m.id.clone()),
                BtnKind::SmallPrimary,
                !any_download,
                Some(format!(
                    "Repair {} ({}) — the manifest entry exists but its file is missing or size-mismatched; re-downloads one-time into {} to restore a present file with the recorded size{}",
                    m.name,
                    prefs::fmt_bytes(m.size_bytes),
                    models_dir.display(),
                    if any_download { " — blocked while a model download is in progress; wait or cancel it first" } else { "" }
                )),
            )
            .into_any_element(),
        );
        actions.push(
            ui_btn(
                entity,
                t,
                format!("pref-model-active-{}", m.id),
                "Set active",
                UiAction::PrefSetActive(m.id.clone()),
                BtnKind::SmallPrimary,
                false,
                Some(format!(
                    "Set {} active — the model file is missing or does not match the recorded size; repair or re-download it first",
                    m.name
                )),
            )
            .into_any_element(),
        );
        actions.push(
            ui_btn(
                entity,
                t,
                format!("pref-model-remove-{}", m.id),
                "Remove",
                UiAction::PrefRemove(m.id.clone()),
                BtnKind::SmallDanger,
                !any_download,
                Some(format!(
                    "Remove manifest entry for {} via scarpa-speech models remove; clears the selection honestly if it was selected (no automatic fallback){}",
                    m.name,
                    if any_download { " — blocked while a model download is in progress; wait or cancel it first" } else { "" }
                )),
            )
            .into_any_element(),
        );
    } else if m.is_usable() {
        if !row_active {
            actions.push(
                ui_btn(
                    entity,
                    t,
                    format!("pref-model-active-{}", m.id),
                    "Set active",
                    UiAction::PrefSetActive(m.id.clone()),
                    BtnKind::SmallPrimary,
                    !any_download,
                    Some(format!(
                        "Set {} as the active speech recognition model (installed + file present + selected); saves speech.model_id{}",
                        m.name,
                        if any_download { " — blocked while a model download is in progress; wait or cancel it first" } else { "" }
                    )),
                )
                .into_any_element(),
            );
        }
        actions.push(
            ui_btn(
                entity,
                t,
                format!("pref-model-remove-{}", m.id),
                "Remove",
                UiAction::PrefRemove(m.id.clone()),
                BtnKind::SmallDanger,
                !any_download,
                Some(format!(
                    "Remove installed model {} from disk via scarpa-speech models remove; if selected it clears the selection honestly (no automatic fallback){}",
                    m.name,
                    if any_download { " — blocked while a model download is in progress; wait or cancel it first" } else { "" }
                )),
            )
            .into_any_element(),
        );
    } else if !any_download {
        actions.push(
            ui_btn(
                entity,
                t,
                format!("pref-model-download-{}", m.id),
                format!("Download ({})", prefs::fmt_bytes(m.size_bytes)),
                UiAction::PrefDownload(m.id.clone()),
                BtnKind::SmallPrimary,
                true,
                Some(format!(
                    "Download {} ({}) one-time into {}; shows source URL, licence and progress before/while downloading — never silent",
                    m.name,
                    prefs::fmt_bytes(m.size_bytes),
                    models_dir.display()
                )),
            )
            .into_any_element(),
        );
    } else {
        actions.push(
            ui_btn(
                entity,
                t,
                format!("pref-model-download-{}", m.id),
                "Download",
                UiAction::PrefDownload(m.id.clone()),
                BtnKind::SmallPrimary,
                false,
                Some(format!(
                    "Download {} — blocked while another model is downloading; cancel it before starting another",
                    m.name
                )),
            )
            .into_any_element(),
        );
    }
    d.child(row(actions)).into_any_element()
}

fn render_preferences(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    let models_dir = prefs::effective_models_dir(shell.settings.models_dir.as_deref());

    let mut meta = format!("scarpa.settings/1 · {}", shell.settings_path.display());
    if let Some(err) = &shell.settings_error {
        meta = format!("save failed: {err} · {}", shell.settings_path.display());
    }
    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .h(px(36.0))
        .px(px(12.0))
        .flex_none()
        .bg(hex(t.panel_raised))
        .border_b_1()
        .border_color(hex(t.border))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .min_w(px(0.0))
                .flex_1()
                .child(div().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(hex(t.ink)).child("Preferences"))
                .child(div().w_full().truncate().text_size(px(9.5)).font_family("IBM Plex Mono").text_color(if shell.settings_error.is_some() { hex(t.error) } else { hex(t.ink_muted) }).child(meta)),
        )
        .child(ui_btn(
            entity,
            t,
            "pref-close",
            "Close (Esc)",
            UiAction::ClosePreferences,
            BtnKind::Small,
            true,
            Some("Close Preferences (Esc)".into()),
        ));

    let mut sections: Vec<AnyElement> = Vec::new();

    // Appearance
    sections.push(prefs_section(
        t,
        "Appearance",
        vec![
            div().text_size(px(10.5)).text_color(hex(t.ink_muted)).child("Theme").into_any_element(),
            row(vec![
                ui_btn(
                    entity,
                    t,
                    "pref-theme-dark",
                    "Tokyonight dark",
                    UiAction::PrefSetTheme(ThemeMode::Dark),
                    BtnKind::SmallToggle(shell.theme.mode == ThemeMode::Dark),
                    true,
                    Some("Use Tokyonight dark theme; applies immediately and persists to settings".into()),
                )
                .into_any_element(),
                ui_btn(
                    entity,
                    t,
                    "pref-theme-light",
                    "Catppuccin light",
                    UiAction::PrefSetTheme(ThemeMode::Light),
                    BtnKind::SmallToggle(shell.theme.mode == ThemeMode::Light),
                    true,
                    Some("Use Catppuccin light theme; applies immediately and persists to settings".into()),
                )
                .into_any_element(),
            ]),
            small_note(t, "Theme applies immediately and is saved to settings. A launch-time --theme overrides it without rewriting the saved choice."),
        ],
    ));

    // Speech recognition
    let mut speech_children: Vec<AnyElement> = Vec::new();
    let (status_line, status_color) = match &shell.speech {
        SpeechState::Unloaded => ("Speech service: not checked yet — press Refresh status.".to_string(), t.ink_muted),
        SpeechState::Missing { .. } => ("Speech service: scarpa-speech not built/found".to_string(), t.warning),
        SpeechState::Error { .. } => ("Speech service: scarpa-speech catalog failed".to_string(), t.error),
        SpeechState::Ready { exe, models, status_error, .. } => {
            if let Some(err) = status_error {
                (
                    format!(
                        "Speech service catalog only · {} · {} catalog model(s) · models status failed: {err}",
                        exe.display(),
                        models.len()
                    ),
                    t.error,
                )
            } else {
                (format!("Speech service ready · {} · {} catalog model(s)", exe.display(), models.len()), t.success)
            }
        }
    };
    speech_children.push(row(vec![
        ui_btn(
            entity,
            t,
            "pref-refresh",
            "Refresh status",
            UiAction::PrefRefreshSpeech,
            BtnKind::Small,
            true,
            Some("Re-run scarpa-speech models list --json, models status --json and info".into()),
        )
        .into_any_element(),
        div().flex_1().min_w(px(0.0)).truncate().text_size(px(10.0)).text_color(hex(status_color)).child(status_line).into_any_element(),
    ]));
    if let SpeechState::Ready { status_error: Some(err), .. } = &shell.speech {
        let (bg, border, fg) = semantic_chip(t, t.error);
        speech_children.push(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .w_full()
                .min_w(px(0.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(3.0))
                .bg(bg)
                .border_1()
                .border_color(border)
                .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(fg).child("scarpa-speech models status failed"))
                .child(
                    div()
                        .w_full()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .font_family("IBM Plex Mono")
                        .text_size(px(10.0))
                        .line_height(px(14.0))
                        .text_color(hex(t.ink))
                        .child(err.clone()),
                )
                .child(small_note(t, "Model rows below still come from models list --json; file_present:false rows are shown as unavailable. Active and storage checks may be stale until Refresh status succeeds."))
                .into_any_element(),
        );
    }
    if let SpeechState::Ready { status_error: None, status, .. } = &shell.speech {
        if let Some(problem) = &status.active_problem {
            speech_children.push(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(2.0))
                    .bg(hex_a(t.warning, 0.12))
                    .border_1()
                    .border_color(hex_a(t.warning, 0.65))
                    .text_size(px(10.0))
                    .line_height(px(14.0))
                    .text_color(hex(t.ink))
                    .child(format!("Active model is not usable — scarpa-speech reports: {problem}"))
                    .into_any_element(),
            );
        }
    }
    // Active / selected model status sits above the catalog: green only when installed with file
    // present + selected + CLI agrees; missing selections, CLI mismatches and unverified status
    // (models status failed) are warnings, never false success.
    let (active_text, active_color) = match &shell.speech {
        SpeechState::Ready { models, status, status_error, .. } => {
            let summary = prefs::active_model_summary(models, &shell.settings.speech.model_id, status);
            if status_error.is_some() && summary.ok {
                (
                    format!("{} (models status failed — based on the catalog list only, not independently verified)", summary.text),
                    t.warning,
                )
            } else {
                (
                    summary.text,
                    if summary.ok {
                        t.success
                    } else if summary.warning {
                        t.warning
                    } else {
                        t.ink
                    },
                )
            }
        }
        SpeechState::Missing { .. } => (
            "Selected model unavailable: speech service not built/found (scarpa-speech) — speech recognition is unavailable.".to_string(),
            t.warning,
        ),
        SpeechState::Error { .. } => (
            "Selected model unavailable: speech service catalog error — speech recognition is unavailable until Refresh status succeeds.".to_string(),
            t.warning,
        ),
        SpeechState::Unloaded => ("Selected model: not loaded yet — press Refresh status.".to_string(), t.ink_muted),
    };
    speech_children.push(
        div()
            .w_full()
            .min_w(px(0.0))
            .overflow_hidden()
            .text_size(px(11.0))
            .line_height(px(15.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hex(active_color))
            .child(active_text)
            .into_any_element(),
    );
    if let SpeechState::Ready { models, .. } = &shell.speech {
        if let Some(problem) = prefs::selected_model_problem(models, &shell.settings.speech.model_id) {
            speech_children.push(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(2.0))
                    .bg(hex_a(t.warning, 0.12))
                    .border_1()
                    .border_color(hex_a(t.warning, 0.65))
                    .text_size(px(10.0))
                    .line_height(px(14.0))
                    .text_color(hex(t.ink))
                    .child(problem)
                    .into_any_element(),
            );
        }
    }
    let mut rendered_models: Vec<String> = Vec::new();
    match &shell.speech {
        SpeechState::Unloaded => {
            speech_children.push(small_note(t, "Speech model catalog has not been loaded. Press Refresh status."));
        }
        SpeechState::Missing { message } | SpeechState::Error { message } => {
            let is_missing = matches!(&shell.speech, SpeechState::Missing { .. });
            let color = if is_missing { t.warning } else { t.error };
            let (bg, border, fg) = semantic_chip(t, color);
            let title = if is_missing { "scarpa-speech not built/found" } else { "scarpa-speech catalog error" };
            speech_children.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .w_full()
                    .min_w(px(0.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(3.0))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(fg).child(title))
                    .child(
                        div()
                            .w_full()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .font_family("IBM Plex Mono")
                            .text_size(px(10.0))
                            .line_height(px(14.0))
                            .text_color(hex(t.ink))
                            .child(message.clone()),
                    )
                    .child(small_note(t, "No model catalog, new download, remove or active controls are shown until scarpa-speech is available — no fake download is offered. Any already-running download stays tracked with its Cancel control; Theme, speech defaults and storage path below still work and save."))
                    .into_any_element(),
            );
        }
        SpeechState::Ready { models, status, .. } => {
            if models.is_empty() {
                speech_children.push(small_note(t, "scarpa-speech is available but its catalog returned no models. Press Refresh status or check the scarpa-speech build."));
            }
            let cli_active = prefs::cli_active_id(models, status);
            for m in models {
                rendered_models.push(m.id.clone());
                speech_children.push(prefs_model_row(shell, entity, t, m, &models_dir, cli_active.as_deref()));
            }
        }
    }
    // Render active download jobs independent of catalog state: a failed Refresh (SpeechState::Error
    // / Missing / empty catalog) must never hide the only Cancel control for a live download.
    let mut orphan_jobs: Vec<String> = shell
        .downloads
        .keys()
        .filter(|id| !rendered_models.iter().any(|r| r == *id))
        .cloned()
        .collect();
    orphan_jobs.sort();
    for id in orphan_jobs {
        if let Some(job) = shell.downloads.get(&id) {
            speech_children.push(prefs_active_download_block(entity, t, &id, job));
        }
    }
    if !shell.downloads.is_empty() {
        let cancelling = shell.downloads.values().any(|j| j.cancelling);
        speech_children.push(small_note(
            t,
            if cancelling {
                "Cancellation in progress — other model actions are locked until the background cancel worker finishes and reports whether the child exited or was killed."
            } else {
                "One download at a time — other model actions (Download, Set active, Remove) are disabled while it runs. Cancel download asks scarpa-speech models cancel, waits briefly for a clean exit, then kills the child if needed; the active job stays cancellable even if a catalog refresh fails."
            },
        ));
    }
    speech_children.push(div().text_size(px(10.5)).text_color(hex(t.ink_muted)).child("Recognition language").into_any_element());
    speech_children.push(row(
        SpeechLanguage::ALL
            .iter()
            .map(|lang| {
                ui_btn(
                    entity,
                    t,
                    format!("pref-language-{}", lang.id()),
                    if *lang == SpeechLanguage::Auto { "Auto".to_string() } else { format!("{} ({})", lang.label(), lang.id()) },
                    UiAction::PrefSetLanguage(*lang),
                    BtnKind::SmallToggle(shell.settings.speech.language == *lang),
                    true,
                    Some(format!("Recognition language {} ({})", lang.label(), lang.id())),
                )
                .into_any_element()
            })
            .collect(),
    ));
    speech_children.push(div().text_size(px(10.5)).text_color(hex(t.ink_muted)).child("Transcript cleanup style").into_any_element());
    speech_children.push(row(
        CleanupStyle::ALL
            .iter()
            .map(|style| {
                ui_btn(
                    entity,
                    t,
                    format!("pref-cleanup-{}", style.id()),
                    style.label(),
                    UiAction::PrefSetCleanup(*style),
                    BtnKind::SmallToggle(shell.settings.speech.cleanup_style == *style),
                    true,
                    Some(format!("Cleanup style {} — {}", style.label(), style.description())),
                )
                .into_any_element()
            })
            .collect(),
    ));
    speech_children.push(small_note(t, shell.settings.speech.cleanup_style.description()));
    speech_children.push(div().text_size(px(10.5)).text_color(hex(t.ink_muted)).child("Vocabulary note").into_any_element());
    let vocab = shell.settings.speech.vocabulary_note.trim();
    speech_children.push(if vocab.is_empty() {
        small_note(t, "No vocabulary note yet — add project terms, room names and units so the recognizer hears them correctly (shared across engines).")
    } else {
        div()
            .w_full()
            .min_w(px(0.0))
            .overflow_hidden()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(2.0))
            .bg(hex(t.panel_raised))
            .border_1()
            .border_color(hex(t.border))
            .font_family("IBM Plex Mono")
            .text_size(px(10.5))
            .line_height(px(14.0))
            .text_color(hex(t.ink))
            .child(vocab.to_string())
            .into_any_element()
    });
    let mut vocab_actions = vec![ui_btn(
        entity,
        t,
        "pref-vocab-edit",
        "Edit note in command line…",
        UiAction::PrefEditVocabulary,
        BtnKind::Small,
        true,
        Some("Edit the vocabulary note using the command line (Enter saves, Esc cancels)".into()),
    )
    .into_any_element()];
    if !vocab.is_empty() {
        vocab_actions.push(
            ui_btn(
                entity,
                t,
                "pref-vocab-clear",
                "Clear note",
                UiAction::PrefClearVocabulary,
                BtnKind::Small,
                true,
                Some("Clear the saved vocabulary note".into()),
            )
            .into_any_element(),
        );
    }
    speech_children.push(row(vocab_actions));
    if shell.prefs_vocab_edit {
        speech_children.push(small_note(t, "Editing in the command line: type the note and press Enter to save, or Esc to cancel."));
    }
    sections.push(prefs_section(t, "Speech recognition", speech_children));

    // Voice output
    let mut voice_children: Vec<AnyElement> = Vec::new();
    let voice_status = match &shell.voice_state {
        VoiceState::Unloaded => "Voice status: not checked yet — press Refresh status above.".to_string(),
        VoiceState::Unavailable { message } => format!("Voice output unavailable / not yet wired: {message}"),
        VoiceState::Ready(info) => format!("scarpa-speech info: {}", info.summary),
    };
    let voice_ok = matches!(shell.voice_state, VoiceState::Ready(_));
    voice_children.push(
        div()
            .w_full()
            .min_w(px(0.0))
            .overflow_hidden()
            .text_size(px(10.0))
            .line_height(px(14.0))
            .text_color(hex(if voice_ok { t.ink } else { t.warning }))
            .child(voice_status)
            .into_any_element(),
    );
    voice_children.push(row(vec![ui_btn(
        entity,
        t,
        "pref-speaking",
        format!("Speaking {}", on_word(shell.settings.voice.enabled)),
        UiAction::PrefToggleSpeaking,
        BtnKind::SmallToggle(shell.settings.voice.enabled),
        true,
        Some(format!(
            "Speaking preference: {}. Toggle and save; TTS playback is not wired in this shell yet — honest 'not yet'.",
            on_word(shell.settings.voice.enabled)
        )),
    )
    .into_any_element()]));
    let engine_text = match &shell.voice_state {
        VoiceState::Ready(info) => info.engine.clone().filter(|s| !s.is_empty()),
        _ => None,
    }
    .or_else(|| (!shell.settings.voice.engine.trim().is_empty()).then(|| shell.settings.voice.engine.clone()))
    .unwrap_or_else(|| "not reported yet".to_string());
    let voice_text = match &shell.voice_state {
        VoiceState::Ready(info) if !info.voices.is_empty() => {
            let shown = info.voices.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
            if info.voices.len() > 4 {
                format!("{shown} (+{} more)", info.voices.len() - 4)
            } else {
                shown
            }
        }
        _ if !shell.settings.voice.voice_id.trim().is_empty() => shell.settings.voice.voice_id.clone(),
        _ => "system default (not selected)".to_string(),
    };
    voice_children.push(prop_row(t, "Engine", engine_text));
    voice_children.push(prop_row(t, "Voice", voice_text));
    voice_children.push(small_note(t, "Playback wiring arrives with the speech pipeline; the toggle only saves your preference now and never pretends audio is live."));
    sections.push(prefs_section(t, "Voice output", voice_children));

    // Storage
    let storage_usage = match &shell.speech {
        SpeechState::Ready { models, status, status_error, .. } => {
            let s = prefs::storage_summary(models, status);
            format!(
                "Installed {} of {} catalog ({} of {} usable models){}",
                prefs::fmt_bytes(s.installed_bytes),
                prefs::fmt_bytes(s.total_bytes),
                s.installed_count,
                s.total_count,
                if status_error.is_some() { " — catalog estimate, models status unavailable" } else { "" }
            )
        }
        _ => "Installed — / catalog — (scarpa-speech not available)".to_string(),
    };
    let storage_children = vec![
        prop_row(t, "Models folder", models_dir.display().to_string()),
        prop_row(t, "Disk usage", storage_usage),
        row(vec![
            ui_btn(
                entity,
                t,
                "pref-open-folder",
                "Open folder",
                UiAction::PrefOpenFolder,
                BtnKind::Small,
                true,
                Some(format!("Create (if needed) and open models folder {} in the system file manager", models_dir.display())),
            )
            .into_any_element(),
            ui_btn(
                entity,
                t,
                "pref-copy-path",
                "Copy path",
                UiAction::PrefCopyPath,
                BtnKind::Small,
                true,
                Some(format!("Copy models folder path {} to the clipboard", models_dir.display())),
            )
            .into_any_element(),
        ]),
        prop_row(t, "Settings file", shell.settings_path.display().to_string()),
        small_note(t, "Models never bundle with Scarpa and are never downloaded silently. Override the folder with SCARPA_MODEL_DIR or the settings models_dir field; no writes happen outside it."),
    ];
    sections.push(prefs_section(t, "Storage", storage_children));

    // Agent / relay honest placeholders (no dead buttons)
    sections.push(
        div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .w_full()
            .child(div().text_size(px(11.5)).font_weight(FontWeight::BOLD).text_color(hex(t.ink)).child("Agent & relay"))
            .child(small_note(t, "Agent workspaces and phone relay devices are later slices — no controls are shown until they are real. Settings never store API keys or secrets; keys stay in environment variables."))
            .into_any_element(),
    );

    let body = div()
        .id("preferences-body")
        .flex()
        .flex_col()
        .gap(px(6.0))
        .w_full()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px(px(12.0))
        .py(px(7.0))
        .children(sections);

    div()
        .id("preferences-panel")
        .occlude()
        .role(gpui::accesskit::Role::Group)
        .aria_label("Preferences — non-modal settings panel. Esc closes. Sections: Appearance, Speech recognition, Voice output, Storage, Agent and relay.")
        .absolute()
        .top(px(6.0))
        .right(px(6.0))
        // Leave the command dock fully visible below the overlay (no hidden controls / no
        // layout shift): the panel floats over the drawing + palettes only.
        .bottom(px(76.0))
        .w(px(580.0))
        .flex()
        .flex_col()
        .bg(hex(t.panel))
        .border_1()
        .border_color(hex(t.border))
        .rounded(px(4.0))
        .overflow_hidden()
        .child(header)
        .child(body)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .h(px(20.0))
                .px(px(12.0))
                .flex_none()
                .bg(hex(t.panel_raised))
                .border_t_1()
                .border_color(hex(t.border))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(9.5))
                        .text_color(hex(t.ink_muted))
                        .child("Mouse wheel scrolls this panel · Appearance · Speech recognition · Voice output · Storage · Agent & relay"),
                )
                .child(div().flex_none().text_size(px(9.5)).text_color(hex(t.ink_muted)).child("Esc closes")),
        )
        .into_any_element()
}

fn render_status(shell: &Shell, entity: &Entity<Shell>) -> AnyElement {
    let t = shell.theme;
    if shell.home {
        let mode = t.mode;
        let disabled = |id: &'static str, label: &'static str| {
            ui_btn(entity, t, id, label, UiAction::Toggle(ToggleKind::Grid), BtnKind::StatusToggle(false), false, Some(format!("{label} — unavailable: no plan open")))
        };
        return div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .w_full()
            .min_h(px(25.0))
            .px(px(3.0))
            .py(px(1.0))
            .gap(px(0.0))
            .flex_none()
            .bg(hex(t.chrome))
            .border_t_1()
            .border_color(hex(t.border))
            .child(div().flex_none().px(px(4.0)).font_family("IBM Plex Mono").text_size(px(10.0)).text_color(hex(t.ink_muted)).child("—, — mm"))
            .child(vsep(t))
            .child(ui_btn(entity, t, "st-model", "Model", UiAction::SetViewMode(ViewMode::Model), BtnKind::Segment(false), false, Some("Model tab toggle — unavailable: no plan open".into())))
            .child(ui_btn(entity, t, "st-paper", "Paper", UiAction::SetViewMode(ViewMode::Paper), BtnKind::Segment(false), false, Some("Paper tab toggle — unavailable: no plan open".into())))
            .child(vsep(t))
            .child(disabled("st-grid", "Grid off"))
            .child(disabled("st-snap", "Snap off"))
            .child(disabled("st-ortho", "Ortho off"))
            .child(disabled("st-polar", "Polar off"))
            .child(disabled("st-osnap", "OSNAP off"))
            .child(disabled("st-otrack", "OTracking off"))
            .child(disabled("st-dyn", "Dynamic Input off"))
            .child(disabled("st-lwt", "Lineweight off"))
            .child(disabled("st-cycle", "Selection Cycling off"))
            .child(vsep(t))
            .child(div().flex_none().px(px(4.0)).font_family("IBM Plex Mono").text_size(px(9.5)).text_color(hex(t.ink_muted)).child("Start — no plan open"))
            .child(vsep(t))
            .child(disabled("st-isolate", "Isolate off"))
            .child(ui_btn(entity, t, "st-register", "REG  —", UiAction::RegisterToggle, BtnKind::StatusToggle(false), false, Some("Register chip — unavailable: no plan open".into())))
            .child(ui_btn(entity, t, "st-theme", format!("Theme: {}", mode.label()), UiAction::ThemeToggle, BtnKind::StatusToggle(false), true, Some(format!("Workspace theme: {} {}. Click to switch to {} {}.", mode.label(), if t.is_dark() { "dark" } else { "light" }, mode.toggle().label(), if t.is_dark() { "light" } else { "dark" }))))
            .child(ui_btn(entity, t, "st-prefs", "Preferences", UiAction::TogglePreferences, BtnKind::StatusToggle(shell.preferences_open), true, Some(format!("Preferences (status-bar gear): {}. Open settings — theme, speech models, voice, storage (Ctrl+,).", if shell.preferences_open { "open" } else { "closed" }))))
            .child(ui_btn(entity, t, "st-clean", format!("Clean Screen {}", on_word(shell.clean_screen)), UiAction::CleanToggle, BtnKind::StatusToggle(shell.clean_screen), true, Some(format!("Clean Screen: hide ribbon and palettes (Ctrl+0). {}", on_word(shell.clean_screen)))))
            .into_any_element();
    }
    let coord = match shell.pointer_world {
        Some(w) => format!("{}, {} mm", fmt_mm(w.x), fmt_mm(w.y)),
        None => "—, — mm".to_string(),
    };
    let view_scale = shell.view_scale_label();
    let on_model = shell.active_space == EntitySpace::Model;
    let on_sheet = !on_model;
    let polar_on = shell.polar;
    let polar_label = format!("Polar {:.0}° {}", shell.polar_step, on_word(polar_on));
    let reg = shell.report.register.chip_full();
    let mode = t.mode;

    let toggle_aria = |name: &str, on: bool, key: &str| format!("{name}: {}. Toggle ({key}).", on_word(on));

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .w_full()
        .min_h(px(25.0))
        .px(px(3.0))
        .py(px(1.0))
        .gap(px(0.0))
        .flex_none()
        .bg(hex(t.chrome))
        .border_t_1()
        .border_color(hex(t.border))
        .child(
            div()
                .flex_none()
                .px(px(4.0))
                .font_family("IBM Plex Mono")
                .text_size(px(10.0))
                .text_color(hex(if shell.pointer_world.is_some() { t.ink } else { t.ink_muted }))
                .child(coord),
        )
        .child(vsep(t))
        .child(ui_btn(entity, t, "st-model", "Model", UiAction::SetViewMode(ViewMode::Model), BtnKind::Segment(on_model), true, Some(space_toggle_aria(ViewMode::Model).into())))
        .child(ui_btn(entity, t, "st-paper", "Paper", UiAction::SetViewMode(ViewMode::Paper), BtnKind::Segment(on_sheet), true, Some(space_toggle_aria(ViewMode::Paper).into())))
        .child(vsep(t))
        .child(ui_btn(entity, t, "st-grid", format!("Grid {}", on_word(shell.show_grid)), UiAction::Toggle(ToggleKind::Grid), BtnKind::StatusToggle(shell.show_grid), true, Some(toggle_aria("Grid display", shell.show_grid, "F7"))))
        .child(ui_btn(entity, t, "st-snap", format!("Snap {}", on_word(shell.snap)), UiAction::Toggle(ToggleKind::Snap), BtnKind::StatusToggle(shell.snap), true, Some(toggle_aria("Snap to grid", shell.snap, "F9"))))
        .child(ui_btn(entity, t, "st-ortho", format!("Ortho {}", on_word(shell.ortho)), UiAction::Toggle(ToggleKind::Ortho), BtnKind::StatusToggle(shell.ortho), true, Some(format!("Ortho: {}. Shift temporarily overrides. Toggle (F8).", on_word(shell.ortho)))))
        .child(ui_btn(entity, t, "st-polar", polar_label, UiAction::Toggle(ToggleKind::Polar), BtnKind::StatusToggle(polar_on), true, Some(format!("Polar tracking at {:.0} degrees: {}. Toggle (F10); presets 15/30/45/90 in the View ribbon.", shell.polar_step, on_word(polar_on)))))
        .child(ui_btn(entity, t, "st-osnap", format!("OSNAP {}", on_word(shell.osnap)), UiAction::Toggle(ToggleKind::Osnap), BtnKind::StatusToggle(shell.osnap), true, Some(toggle_aria("Running object snaps (endpoint, midpoint, centre, intersection, perpendicular, nearest)", shell.osnap, "F3"))))
        .child(ui_btn(entity, t, "st-otrack", format!("OTracking {}", on_word(shell.otrack)), UiAction::Toggle(ToggleKind::Otrack), BtnKind::StatusToggle(shell.otrack), true, Some(toggle_aria("Object snap tracking", shell.otrack, "F11"))))
        .child(ui_btn(entity, t, "st-dyn", format!("Dynamic Input {}", on_word(shell.dyn_input)), UiAction::Toggle(ToggleKind::Dyn), BtnKind::StatusToggle(shell.dyn_input), true, Some(toggle_aria("Dynamic input boxes", shell.dyn_input, "F12"))))
        .child(ui_btn(entity, t, "st-lwt", format!("Lineweight {}", on_word(shell.lineweights)), UiAction::Toggle(ToggleKind::Lineweight), BtnKind::StatusToggle(shell.lineweights), true, Some(toggle_aria("Display lineweights", shell.lineweights, "LWT command"))))
        .child(ui_btn(entity, t, "st-cycle", format!("Selection Cycling {}", on_word(shell.sel_cycle)), UiAction::Toggle(ToggleKind::Cycle), BtnKind::StatusToggle(shell.sel_cycle), true, Some(toggle_aria("Selection cycling picker on overlapping clicks", shell.sel_cycle, "CYCLE command"))))
        .child(vsep(t))
        .child(div().flex_none().px(px(4.0)).font_family("IBM Plex Mono").text_size(px(9.5)).text_color(hex(t.ink_muted)).child(format!("View {view_scale}")))
        .child(vsep(t))
        .child(ui_btn(entity, t, "st-isolate", format!("Isolate Proposed {}", on_word(shell.isolate_proposed)), UiAction::Toggle(ToggleKind::Isolate), BtnKind::StatusToggle(shell.isolate_proposed), true, Some(toggle_aria("Isolate PROPOSED: ghost all confirmed geometry", shell.isolate_proposed, "ISOLATE command"))))
        .child(ui_btn(entity, t, "st-register", reg, UiAction::RegisterToggle, BtnKind::StatusToggle(shell.register_popup), true, Some(format!("Register chip: {}. Click for breakdown and Error Inbox counts.", shell.report.register.full_line()))))
        .child(ui_btn(entity, t, "st-theme", format!("Theme: {}", mode.label()), UiAction::ThemeToggle, BtnKind::StatusToggle(false), true, Some(format!("Workspace theme: {} {}. Click to switch to {} {}.", mode.label(), if t.is_dark() { "dark" } else { "light" }, mode.toggle().label(), if t.is_dark() { "light" } else { "dark" }))))
        .child(ui_btn(entity, t, "st-prefs", "Preferences", UiAction::TogglePreferences, BtnKind::StatusToggle(shell.preferences_open), true, Some(format!("Preferences (status-bar gear): {}. Open settings — theme, speech models, voice, storage (Ctrl+,).", if shell.preferences_open { "open" } else { "closed" }))))
        .child(ui_btn(entity, t, "st-clean", format!("Clean Screen {}", on_word(shell.clean_screen)), UiAction::CleanToggle, BtnKind::StatusToggle(shell.clean_screen), true, Some(toggle_aria("Clean Screen: hide ribbon and palettes", shell.clean_screen, "Ctrl+0"))))
        .into_any_element()
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.frames == 0 {
            let ms = self.app_start.elapsed().as_millis() as u64;
            self.first_frame_ms = Some(ms);
            println!("scarpa-ui: first frame after {} ms (boot+plan load {} ms)", ms, self.boot_open_ms);
            // First-launch health marker: scheduled once per process to run after this frame
            // is presented (Window::on_next_frame). Best-effort: IO errors never disrupt launch.
            if let Some(dir) = self.update_data_dir.clone() {
                let version = env!("SCARPA_VERSION").to_string();
                window.on_next_frame(move |_window, _cx| {
                    let at = crate::platform::now_utc_iso8601();
                    if let Err(e) = write_boot_ok_marker(&dir, &version, &at) {
                        eprintln!("scarpa-ui: boot-ok marker not written: {e}");
                    }
                });
            }
        }
        self.frames += 1;

        // Native titlebar follows the app theme on Windows (DWM dark flag + caption/text
        // colours); applied once the window exists (first render) and on every theme change.
        let native_chrome = crate::window_chrome::native_chrome(&self.theme);
        if self.last_native_chrome != Some(native_chrome) {
            crate::window_chrome::apply_native_chrome(window, native_chrome);
            self.last_native_chrome = Some(native_chrome);
        }

        // Push the state-derived native window title to the OS (Start → "Scarpa", plan →
        // "Scarpa — <plan name>", dirty → "… *"). Only calls the platform on change.
        let app_title = self.native_title();
        if self.last_window_title.as_deref() != Some(app_title.as_str()) {
            window.set_window_title(&app_title);
            self.last_window_title = Some(app_title.clone());
        }
        // Linux CSD fallback: only when the compositor refuses server-side decorations.
        let csd_bar = match window.window_decorations() {
            Decorations::Client { .. } => Some(render_csd_titlebar(self.theme, &app_title)),
            Decorations::Server => None,
        };

        // Publish the current keyboard-focus target for `ui_btn`'s 2 px focus ring.
        let focus_id = self.kb_focus.and_then(|i| focus_items(self).get(i).map(|it| it.id.clone()));
        KB_FOCUS_ID.with(|f| *f.borrow_mut() = focus_id);

        let entity = cx.entity();
        let t = self.theme;
        let title = render_title(self, &entity);
        let ribbon = if self.clean_screen { None } else { Some(render_ribbon(self, &entity)) };
        let confirm = render_confirm_strip(self, &entity);
        let dock = render_command_dock(self, &entity);
        let (left, palettes) = if self.home {
            let home_view = render_home(self, &entity);
            let left = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .relative()
                .child(home_view)
                .child(dock);
            let palettes = if self.clean_screen { None } else { Some(render_home_palettes(self, &entity)) };
            (left, palettes)
        } else {
            let viewport = render_viewport(self, &entity, cx);
            let view_tabs = render_view_tabs(self, &entity);
            let picker = render_cycle_picker(self, &entity);
            let left = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .relative()
                .child(viewport)
                .child(view_tabs)
                .child(dock)
                .when_some(picker, |d, p| d.child(p));
            let palettes = if self.clean_screen { None } else { Some(render_palettes(self, &entity)) };
            (left, palettes)
        };
        let prefs_panel = if self.preferences_open { Some(render_preferences(self, &entity)) } else { None };
        let main = div()
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_hidden()
            .child(left)
            .when_some(palettes, |d, p| d.child(p))
            .when_some(prefs_panel, |d, p| d.child(p));
        let status = render_status(self, &entity);
        let popup = if self.register_popup { Some(render_register_popup(self, &entity)) } else { None };

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(hex(t.canvas))
            .text_color(hex(t.ink))
            .font_family("IBM Plex Sans")
            .text_size(px(12.0))
            .on_action(cx.listener(Self::act_grid))
            .on_action(cx.listener(Self::act_snap))
            .on_action(cx.listener(Self::act_ortho))
            .on_action(cx.listener(Self::act_polar))
            .on_action(cx.listener(Self::act_osnap))
            .on_action(cx.listener(Self::act_otrack))
            .on_action(cx.listener(Self::act_dyn))
            .on_action(cx.listener(Self::act_undo))
            .on_action(cx.listener(Self::act_redo))
            .on_action(cx.listener(Self::act_save))
            .on_action(cx.listener(Self::act_open))
            .on_action(cx.listener(Self::act_new))
            .on_action(cx.listener(Self::act_plot))
            .on_action(cx.listener(Self::act_clean))
            .on_action(cx.listener(Self::act_zoom_extents))
            .on_action(cx.listener(Self::act_help))
            .on_action(cx.listener(Self::act_preferences))
            .when_some(csd_bar, |d, bar| d.child(bar))
            .child(title)
            .when_some(ribbon, |d, r| d.child(r))
            .when_some(confirm, |d, c| d.child(c))
            .child(main)
            .child(status)
            .when_some(popup, |d, p| d.child(p))
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        for (_, job) in self.downloads.drain() {
            job.cancel.store(true, Ordering::Relaxed);
            prefs::kill_download_child(&job.child);
        }
        self.core.cleanup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drafting::SnapKind;
    use gpui::{Modifiers, TestAppContext, VisualTestContext};

    fn screen_of(shell: &Entity<Shell>, vcx: &VisualTestContext, w: Pt) -> Point<Pixels> {
        shell.read_with(vcx, |s, _| {
            let v = s.viewport.expect("viewport measured");
            let (x, y) = s.camera.world_to_screen(w, &v);
            point(px(x), px(y))
        })
    }

    fn test_settings_file(tag: &str) -> PathBuf {
        let dir = test_tmp(tag);
        let path = dir.join("settings.json");
        prefs::save_settings(&path, &prefs::Settings::default()).unwrap();
        path
    }

    fn test_settings_path(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        prefs::save_settings(&path, &prefs::Settings::default()).unwrap();
        path
    }

    fn test_settings_with(tag: &str, edit: impl FnOnce(&mut prefs::Settings)) -> PathBuf {
        let dir = test_tmp(tag);
        let path = dir.join("settings.json");
        let mut settings = prefs::Settings::default();
        edit(&mut settings);
        prefs::save_settings(&path, &settings).unwrap();
        path
    }

    async fn open_test_shell(cx: &mut TestAppContext, plan: Option<PathBuf>) -> (Entity<Shell>, VisualTestContext) {
        let settings = test_settings_file("settings");
        open_test_shell_with_settings(cx, plan, Some(settings)).await
    }

    /// Legacy blank-plan helper: launches in Start state, then explicitly runs NEW (used by
    /// tests that formerly relied on the implicit blank plan).
    async fn open_test_shell_blank(cx: &mut TestAppContext) -> (Entity<Shell>, VisualTestContext) {
        let (shell, mut vcx) = open_test_shell(cx, None).await;
        shell.update(&mut vcx, |s, cx| {
            if s.home {
                s.new_blank(cx);
            }
        });
        vcx.run_until_parked();
        (shell, vcx)
    }

    async fn open_test_shell_with_settings(
        cx: &mut TestAppContext,
        plan: Option<PathBuf>,
        settings_path: Option<PathBuf>,
    ) -> (Entity<Shell>, VisualTestContext) {
        open_test_shell_with_options(
            cx,
            ShellOptions {
                open_path: plan,
                settings_path,
                app_start: Some(Instant::now()),
                ..Default::default()
            },
        )
        .await
    }

    async fn open_test_shell_with_options(cx: &mut TestAppContext, options: ShellOptions) -> (Entity<Shell>, VisualTestContext) {
        let window = cx
            .update(|cx| {
                let _ = crate::load_fonts(cx);
                crate::command_line::bind_keys(cx);
                crate::shell::bind_shortcuts(cx);
                cx.open_window(Default::default(), move |window, cx| {
                    let shell = cx.new(|cx| Shell::new(cx, options));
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
        (shell, vcx)
    }

    fn example_plan() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/architects/scarpa-jointed-threshold.scarpa")
    }

    fn type_line(vcx: &mut VisualTestContext, text: &str) {
        vcx.simulate_input(text);
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
    }

    fn echo_tail(shell: &Entity<Shell>, vcx: &VisualTestContext) -> String {
        shell.read_with(vcx, |s, _| s.history.back().map(|e| e.text.clone()).unwrap_or_default())
    }

    fn count(shell: &Entity<Shell>, vcx: &VisualTestContext) -> usize {
        shell.read_with(vcx, |s, _| s.plan.entities.len())
    }

    /// Headless gpui window driven by typed command lines: every edit goes through the
    /// real Blood binary (`scarpa.command/1` exec), then export-json + report.
    #[gpui::test]
    async fn typed_commands_edit_through_blood_and_undo(cx: &mut TestAppContext) {
        let plan = example_plan();
        let window = cx
            .update(|cx| {
                let _ = crate::load_fonts(cx);
                crate::command_line::bind_keys(cx);
                crate::shell::bind_shortcuts(cx);
                cx.open_window(Default::default(), move |window, cx| {
                    let shell = cx.new(|cx| {
                        Shell::new(
                            cx,
                            ShellOptions {
                                open_path: Some(plan.clone()),
                                settings_path: Some(test_settings_file("settings-typed")),
                                app_start: Some(Instant::now()),
                                ..Default::default()
                            },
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

        let base = count(&shell, &vcx);
        assert_eq!(base, 271, "example opens with 271 entities");
        assert!(shell.read_with(&vcx, |s, _| s.inbox.is_empty()));

        // Draw a circle and inspect the result.
        type_line(&mut vcx, "CIRCLE 200,150 10");
        assert_eq!(count(&shell, &vcx), base + 1);
        let (sel, echo, kind, radius) = shell.read_with(&vcx, |s, _| {
            let e = s.plan.entity(&s.selection[0]).cloned();
            (s.selection.clone(), s.history.back().map(|e| e.text.clone()).unwrap_or_default(), e.as_ref().map(|e| e.kind().to_string()), e.map(|e| match e.shape { Shape::Circle { radius, .. } => radius, _ => 0.0 }).unwrap_or(0.0))
        });
        assert_eq!(sel.len(), 1);
        assert!((radius - 10.0).abs() < 1e-6);
        assert_eq!(kind.as_deref(), Some("circle"));
        assert!(echo.contains("CIRCLE: e272 added"), "{echo}");

        // Undo names the edit; redo restores it.
        type_line(&mut vcx, "U");
        assert_eq!(count(&shell, &vcx), base);
        let undo_echo = echo_tail(&shell, &vcx);
        assert!(undo_echo.contains("UNDO: CIRCLE e272 undone"), "{undo_echo}");
        type_line(&mut vcx, "REDO");
        assert_eq!(count(&shell, &vcx), base + 1);
        assert!(echo_tail(&shell, &vcx).contains("REDO: CIRCLE e272"));

        // Unknown command lands in the Error Inbox (not a toast) and leaves the plan alone.
        type_line(&mut vcx, "BADCOMMAND");
        let (inbox_len, sev, status, msg) = shell.read_with(&vcx, |s, _| {
            let e = s.inbox.last().cloned();
            (s.inbox.len(), e.as_ref().map(|x| x.severity), e.as_ref().map(|x| x.status.clone()), e.as_ref().map(|x| x.message.clone()))
        });
        assert_eq!(inbox_len, 1);
        assert_eq!(sev, Some(Severity::Error));
        assert_eq!(status.as_deref(), Some("failed"));
        assert!(msg.unwrap().contains("BADCOMMAND"));
        assert_eq!(count(&shell, &vcx), base + 1);

        // Select by kind, then COPY, ROTATE, MOVE, OFFSET through the new backend commands.
        type_line(&mut vcx, "SELECT kind:circle");
        let n_circles = shell.read_with(&vcx, |s, _| s.selection.len());
        assert_eq!(n_circles, 26, "25 circles in the example + e272");
        type_line(&mut vcx, "COPY 20,0");
        assert_eq!(count(&shell, &vcx), base + 27, "271 + e272 + 26 copies");
        let copied = shell.read_with(&vcx, |s, _| s.selection.clone());
        assert_eq!(copied.len(), 26);
        type_line(&mut vcx, "ROTATE 90");
        assert!(echo_tail(&shell, &vcx).contains("ROTATE:"));
        type_line(&mut vcx, "MOVE 0,5");
        assert!(echo_tail(&shell, &vcx).contains("MOVE:"));
        let before_offset = count(&shell, &vcx);
        type_line(&mut vcx, "OFFSET 5 e272 left");
        assert_eq!(count(&shell, &vcx), before_offset + 1, "offset creates one new entity");
        let off = shell.read_with(&vcx, |s, _| s.selection.first().and_then(|id| s.plan.entity(id)).map(|e| match &e.shape { Shape::Circle { radius, .. } => (e.id.clone(), *radius), _ => (e.id.clone(), 0.0) }));
        let (off_id, off_r) = off.expect("offset entity selected");
        assert!((off_r - 15.0).abs() < 1e-6, "circle r=10 offset left by 5 -> r=15, got {off_r} ({off_id})");
        type_line(&mut vcx, "OFFSET 2 e272 right");
        let inner_r = shell.read_with(&vcx, |s, _| s.selection.first().and_then(|id| s.plan.entity(id)).map(|e| match &e.shape { Shape::Circle { radius, .. } => *radius, _ => 0.0 })).unwrap_or(0.0);
        assert!((inner_r - 8.0).abs() < 1e-6, "circle r=10 offset right by 2 -> r=8, got {inner_r}");

        // Erase the last created circle, then undo the erase.
        let off_count = count(&shell, &vcx);
        type_line(&mut vcx, &format!("ERASE {off_id}"));
        assert_eq!(count(&shell, &vcx), off_count - 1);
        type_line(&mut vcx, "U");
        assert_eq!(count(&shell, &vcx), off_count);
        assert!(echo_tail(&shell, &vcx).contains("undone"));

        // Layers: create + layer.set visibility/lock; new geometry uses the current layer.
        let layers_before = shell.read_with(&vcx, |s, _| s.plan.layers.len());
        type_line(&mut vcx, "LAYER NEW drafting #7AA2F7 0.35 dashed");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.layers.len()), layers_before + 1);
        assert_eq!(shell.read_with(&vcx, |s, _| s.current_layer.clone()), "drafting");
        let lay = shell.read_with(&vcx, |s, _| s.plan.layer("drafting").cloned()).unwrap();
        assert_eq!(lay.color, 0x7aa2f7);
        assert!((lay.lineweight_mm - 0.35).abs() < 1e-9);
        assert_eq!(lay.linetype, "dashed");
        type_line(&mut vcx, "CIRCLE 50,50 12");
        let new_lay = shell.read_with(&vcx, |s, _| s.selection.first().and_then(|id| s.plan.entity(id)).map(|e| e.layer.clone()));
        assert_eq!(new_lay.as_deref(), Some("drafting"), "new circle is on the current layer");
        type_line(&mut vcx, "LAYER SET drafting color=#FF9E64 visible=false locked=true");
        let lay = shell.read_with(&vcx, |s, _| s.plan.layer("drafting").cloned()).unwrap();
        assert_eq!(lay.color, 0xff9e64);
        assert!(!lay.visible);
        assert!(lay.locked);
        type_line(&mut vcx, "LAYER ON drafting");
        assert!(shell.read_with(&vcx, |s, _| s.plan.layer("drafting").cloned()).unwrap().visible);
        // A locked current layer refuses edits (typed backend error); unlock before drawing again.
        let locked_count = count(&shell, &vcx);
        type_line(&mut vcx, "CIRCLE 20,20 5");
        assert_eq!(count(&shell, &vcx), locked_count, "locked layer blocks edits");
        assert!(shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| e.message.contains("locked")).unwrap_or(false)), "locked-layer refusal lands in Error Inbox");
        type_line(&mut vcx, "LAYER UNLOCK drafting");
        assert!(!shell.read_with(&vcx, |s, _| s.plan.layer("drafting").cloned()).unwrap().locked);

        // Interactive LINE tool chains segments; empty Enter finishes the tool.
        let n0 = count(&shell, &vcx);
        type_line(&mut vcx, "LINE");
        assert!(shell.read_with(&vcx, |s, _| matches!(s.active_tool, Some(ActiveTool::Line { base: None }))));
        type_line(&mut vcx, "10,250");
        type_line(&mut vcx, "60,250");
        assert_eq!(count(&shell, &vcx), n0 + 1, "first segment committed immediately");
        type_line(&mut vcx, "90,270");
        assert_eq!(count(&shell, &vcx), n0 + 2, "second segment chains from 60,250");
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.active_tool.is_none()), "Enter ends the LINE tool");

        // Interactive CIRCLE tool by typed centre + radius, and TEXT tool stages.
        let n1 = count(&shell, &vcx);
        type_line(&mut vcx, "CIRCLE");
        type_line(&mut vcx, "300,60");
        type_line(&mut vcx, "15");
        assert_eq!(count(&shell, &vcx), n1 + 1);
        assert!(shell.read_with(&vcx, |s, _| s.active_tool.is_none()));
        type_line(&mut vcx, "TEXT");
        type_line(&mut vcx, "30,270");
        type_line(&mut vcx, "5");
        type_line(&mut vcx, "Health check");
        let text = shell.read_with(&vcx, |s, _| s.selection.first().and_then(|id| s.plan.entity(id)).map(|e| match &e.shape { Shape::Text { text, height, .. } => (text.clone(), *height), _ => (String::new(), 0.0) }));
        assert_eq!(text, Some(("Health check".to_string(), 5.0)));

        // Save, open, and plot through the core; paths with spaces are accepted unquoted.
        let tmp = std::env::temp_dir().join(format!("scarpa-ui-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let save_path = tmp.join("saved plan.scarpa");
        let svg_path = tmp.join("saved plan plot.svg");
        type_line(&mut vcx, &format!("SAVE {}", save_path.display()));
        assert!(save_path.is_file(), "SAVE wrote {}", save_path.display());
        assert!(!shell.read_with(&vcx, |s, _| s.dirty));
        type_line(&mut vcx, &format!("PLOT {}", svg_path.display()));
        assert!(svg_path.is_file(), "PLOT wrote {}", svg_path.display());
        assert!(echo_tail(&shell, &vcx).contains("PLOT: SVG written"));
        type_line(&mut vcx, "NEW");
        assert_eq!(count(&shell, &vcx), 0, "NEW creates a blank plan");
        type_line(&mut vcx, &format!("OPEN {}", save_path.display()));
        assert_eq!(count(&shell, &vcx), n1 + 2, "OPEN restores the saved plan (CIRCLE + TEXT added after n1)");
        assert_eq!(shell.read_with(&vcx, |s, _| s.doc_path.clone()), Some(save_path.clone()));

        // ZOOM / GRID / SELECT / Esc semantics.
        type_line(&mut vcx, "GRID OFF");
        assert!(!shell.read_with(&vcx, |s, _| s.show_grid));
        type_line(&mut vcx, "SELECT kind:circle");
        let sel_before = shell.read_with(&vcx, |s, _| s.selection.len());
        assert!(sel_before > 0);
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.selection.is_empty()), "Esc with nothing running clears the selection");

        // F-key shortcuts are bound in the command-line context and dispatch to the shell.
        let before_flags = shell.read_with(&vcx, |s, _| (s.ortho, s.show_grid, s.osnap));
        vcx.simulate_keystrokes("f8");
        vcx.run_until_parked();
        assert_eq!(shell.read_with(&vcx, |s, _| s.ortho), !before_flags.0, "F8 toggles Ortho");
        vcx.simulate_keystrokes("f8");
        vcx.simulate_keystrokes("f7");
        vcx.run_until_parked();
        assert_eq!(shell.read_with(&vcx, |s, _| (s.ortho, s.show_grid)), (before_flags.0, !before_flags.1));

        // TRIM and EXTEND through the backend envelope; Esc cancels an active draw tool.
        type_line(&mut vcx, "NEW");
        type_line(&mut vcx, "LINE 20,20 100,20");
        let e1 = shell.read_with(&vcx, |s, _| s.selection[0].clone());
        type_line(&mut vcx, "LINE 60,0 60,80");
        let e2 = shell.read_with(&vcx, |s, _| s.selection[0].clone());
        type_line(&mut vcx, &format!("TRIM {e1} {e2} 80,20"));
        assert!(shell.read_with(&vcx, |s, _| s.inbox.is_empty()), "TRIM should succeed");
        assert!(echo_tail(&shell, &vcx).starts_with("TRIM:"), "{}", echo_tail(&shell, &vcx));
        type_line(&mut vcx, "LINE 20,100 40,100");
        let e3 = shell.read_with(&vcx, |s, _| s.selection[0].clone());
        type_line(&mut vcx, "LINE 80,80 80,140");
        let e4 = shell.read_with(&vcx, |s, _| s.selection[0].clone());
        type_line(&mut vcx, &format!("EXTEND {e3} {e4} 35,100"));
        assert!(shell.read_with(&vcx, |s, _| s.inbox.is_empty()), "EXTEND should succeed");
        let end = shell.read_with(&vcx, |s, _| s.plan.entity(&e3).map(|e| match &e.shape { Shape::Line { b, .. } => *b, _ => Pt::default() }));
        assert_eq!(end, Some(Pt::new(80.0, 100.0)), "e3 extends to the x=80 boundary");
        type_line(&mut vcx, "CIRCLE");
        assert!(shell.read_with(&vcx, |s, _| s.active_tool.is_some()));
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.active_tool.is_none()), "Esc cancels the active tool");

        // Keyboard focus ring: Tab on an empty line enters the chrome order; Tab moves,
        // Esc returns to the command line; typing + Tab autocompletes commands.
        vcx.simulate_keystrokes("tab");
        vcx.run_until_parked();
        assert_eq!(shell.read_with(&vcx, |s, _| s.kb_focus), Some(0), "Tab from empty line focuses New");
        let prompt = shell.read_with(&vcx, |s, app| s.command.read(app).prompt.clone());
        assert!(prompt.contains("Keyboard focus") && prompt.contains("New"), "prompt: {prompt}");
        vcx.simulate_keystrokes("tab tab tab");
        vcx.run_until_parked();
        assert_eq!(shell.read_with(&vcx, |s, _| s.kb_focus), Some(3), "three Tabs reach Plot");
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.kb_focus.is_none()), "Esc leaves keyboard focus mode");
        vcx.simulate_input("pl");
        vcx.simulate_keystrokes("tab");
        vcx.run_until_parked();
        assert_eq!(shell.read_with(&vcx, |s, app| s.command.read(app).text.clone()), "PLINE ", "Tab completes PLINE from PL");
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, app| s.command.read(app).text.is_empty()), "Esc clears the typed line first");

        let _ = fs::remove_dir_all(&tmp);
    }

    fn click_world(shell: &Entity<Shell>, vcx: &mut VisualTestContext, w: Pt) {
        let p = screen_of(shell, vcx, w);
        vcx.simulate_click(p, Modifiers::default());
        vcx.run_until_parked();
    }

    fn move_world(shell: &Entity<Shell>, vcx: &mut VisualTestContext, w: Pt) {
        let p = screen_of(shell, vcx, w);
        vcx.simulate_mouse_move(p, None, Modifiers::default());
        vcx.run_until_parked();
    }

    /// Headless gpui pointer test: click-drawn line, running endpoint snap, ortho override,
    /// polar tracking, selection cycling and window/crossing marquee selection.
    #[gpui::test]
    async fn pointer_drawing_snaps_polar_and_marquee(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell_blank(cx).await;
        let (n0, vp) = shell.read_with(&vcx, |s, _| (s.plan.entities.len(), s.viewport));
        assert_eq!(n0, 0, "blank startup plan");
        assert!(vp.is_some(), "viewport bounds are measured during prepaint");

        // LINE tool by pointer: click first point, move, click second point.
        type_line(&mut vcx, "LINE");
        click_world(&shell, &mut vcx, Pt::new(60.0, 60.0));
        let base = shell.read_with(&vcx, |s, _| match s.active_tool { Some(ActiveTool::Line { base }) => base, _ => None });
        let base = base.expect("first click sets LINE base point");
        assert!((base.x - 60.0).abs() < 0.15 && (base.y - 60.0).abs() < 0.15, "base {base:?}");
        let ghost = shell.read_with(&vcx, |s, _| s.current_preview().len());
        assert_eq!(ghost, 1, "rubber-band ghost starts at the base point");
        move_world(&shell, &mut vcx, Pt::new(140.0, 60.0));
        let ghost_end = shell.read_with(&vcx, |s, _| s.current_preview().first().and_then(|p| p.pts.last().copied()));
        assert_eq!(ghost, 1, "rubber-band ghost follows the pointer");
        let ge = ghost_end.expect("preview stroke");
        assert!((ge.x - 140.0).abs() < 0.15 && (ge.y - 60.0).abs() < 0.15, "ghost end {ge:?}");
        click_world(&shell, &mut vcx, Pt::new(140.0, 60.0));
        assert_eq!(count(&shell, &vcx), 1, "second click commits the line through Blood");
        let (a, b) = shell.read_with(&vcx, |s, _| match &s.plan.entities[0].shape {
            Shape::Line { a, b } => (*a, *b),
            _ => (Pt::default(), Pt::default()),
        });
        assert!((a.x - 60.0).abs() < 0.15 && (a.y - 60.0).abs() < 0.15, "a {a:?}");
        assert!((b.x - 140.0).abs() < 0.15 && (b.y - 60.0).abs() < 0.15, "b {b:?}");
        assert!(echo_tail(&shell, &vcx).contains("LINE: e1 added"));
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.active_tool.is_none()), "Enter finishes LINE");

        // Running OSNAP: a click near the endpoint (60,60) snaps to Endpoint; second point
        // near (140,60) snaps to its Endpoint (creating an overlapping duplicate line e2).
        type_line(&mut vcx, "LINE");
        click_world(&shell, &mut vcx, Pt::new(57.5, 61.0));
        let (snap, base) = shell.read_with(&vcx, |s, _| {
            let k = s.snapped.as_ref().map(|x| x.kind);
            let b = match s.active_tool { Some(ActiveTool::Line { base }) => base, _ => None };
            (k, b)
        });
        assert_eq!(snap, Some(SnapKind::Endpoint), "endpoint marker acquired near the line end");
        let base = base.unwrap();
        assert!((base.x - 60.0).abs() < 0.01 && (base.y - 60.0).abs() < 0.01, "base snapped to endpoint, got {base:?}");
        let p = screen_of(&shell, &vcx, Pt::new(142.5, 62.5));
        vcx.simulate_mouse_move(p, None, Modifiers::default());
        vcx.run_until_parked();
        let snap = shell.read_with(&vcx, |s, _| s.snapped.as_ref().map(|x| (x.kind, x.point)));
        assert_eq!(snap.map(|x| x.0), Some(SnapKind::Endpoint));
        let (_, sp) = snap.unwrap();
        assert!((sp.x - 140.0).abs() < 0.01 && (sp.y - 60.0).abs() < 0.01, "snap point {sp:?}");
        click_world(&shell, &mut vcx, Pt::new(142.5, 62.5));
        assert_eq!(count(&shell, &vcx), 2, "snapped second point commits duplicate line e2");
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.active_tool.is_none()));

        // Ortho (F8) constrains the rubber band to the dominant axis.
        type_line(&mut vcx, "LINE");
        click_world(&shell, &mut vcx, Pt::new(250.0, 160.0));
        vcx.simulate_keystrokes("f8");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.ortho));
        move_world(&shell, &mut vcx, Pt::new(300.0, 175.0));
        let base = shell.read_with(&vcx, |s, _| match s.active_tool { Some(ActiveTool::Line { base }) => base, _ => None }).unwrap();
        let pw = shell.read_with(&vcx, |s, _| s.pointer_world).unwrap();
        assert!((pw.y - base.y).abs() < 0.05, "ortho keeps y at base: base {base:?}, cursor {pw:?}");
        assert!((pw.x - 300.0).abs() < 0.3, "ortho keeps x free: {pw:?}");
        vcx.simulate_keystrokes("f8");
        vcx.run_until_parked();

        // Polar tracking (F10, default 45°): a near-45° cursor is pulled onto the 45° ray.
        vcx.simulate_keystrokes("f10");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.polar));
        move_world(&shell, &mut vcx, Pt::new(300.0, 208.0)); // dx=50, dy=48 -> 43.83°
        let (pw, guide) = shell.read_with(&vcx, |s, _| (s.pointer_world, s.polar_guide.clone()));
        let pw = pw.unwrap();
        let dx = (pw.x - base.x).abs();
        let dy = (pw.y - base.y).abs();
        assert!((dx - dy).abs() < 0.8, "polar pulls onto 45° ray: base {base:?}, cursor {pw:?}, dx {dx}, dy {dy}");
        let g = guide.expect("polar guide is present");
        assert!((g.angle_deg - 45.0).abs() < 1e-6, "guide angle {}", g.angle_deg);
        vcx.simulate_keystrokes("f10");
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.active_tool.is_none() && !s.polar));

        // Selection cycling: clicking the overlapped line opens the picker list (2 entities).
        click_world(&shell, &mut vcx, Pt::new(100.0, 60.0));
        let picker = shell.read_with(&vcx, |s, _| s.cycle_picker.clone()).expect("selection cycling picker");
        assert_eq!(picker.ids.len(), 2, "both overlapping lines offered: {:?}", picker.ids);
        assert!(picker.ids.contains(&"e1".to_string()) && picker.ids.contains(&"e2".to_string()));
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.cycle_picker.is_none()));
        type_line(&mut vcx, "CYCLE OFF");
        click_world(&shell, &mut vcx, Pt::new(100.0, 60.0));
        let sel = shell.read_with(&vcx, |s, _| s.selection.clone());
        assert_eq!(sel, vec!["e2".to_string()], "without cycling the topmost entity is picked");
        type_line(&mut vcx, "CYCLE ON");

        // Window marquee left→right requires enclosure: a box cutting the lines selects nothing.
        let drag = |vcx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>| {
            vcx.simulate_mouse_move(from, None, Modifiers::default());
            vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            let mid = point(px((from.x.as_f32() + to.x.as_f32()) * 0.5), px((from.y.as_f32() + to.y.as_f32()) * 0.5));
            vcx.simulate_mouse_move(mid, Some(MouseButton::Left), Modifiers::default());
            vcx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
            vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            vcx.run_until_parked();
        };
        let a = screen_of(&shell, &vcx, Pt::new(100.0, 50.0));
        let b = screen_of(&shell, &vcx, Pt::new(130.0, 70.0));
        drag(&mut vcx, a, b);
        assert!(shell.read_with(&vcx, |s, _| s.selection.is_empty()), "window marquee must enclose; cut lines are not selected");
        let last = echo_tail(&shell, &vcx);
        assert!(last.contains("window — encloses"), "{last}");
        // Crossing marquee right→left selects the lines it touches.
        drag(&mut vcx, b, a);
        let sel = shell.read_with(&vcx, |s, _| s.selection.clone());
        assert_eq!(sel.len(), 2, "crossing marquee selects both touched lines: {sel:?}");
        let last = echo_tail(&shell, &vcx);
        assert!(last.contains("crossing — touches"), "{last}");
        // A window that fully encloses both lines selects them.
        let c = screen_of(&shell, &vcx, Pt::new(50.0, 48.0));
        let d = screen_of(&shell, &vcx, Pt::new(150.0, 72.0));
        drag(&mut vcx, c, d);
        let sel = shell.read_with(&vcx, |s, _| s.selection.clone());
        assert_eq!(sel.len(), 2, "enclosing window selects both lines: {sel:?}");
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.selection.is_empty()));

        // Middle-button drag pans the camera by the screen delta.
        let center_before = shell.read_with(&vcx, |s, _| (s.camera.center, s.camera.px_per_mm));
        let start = point(px(vp.unwrap().x + vp.unwrap().w * 0.5), px(vp.unwrap().y + vp.unwrap().h * 0.5));
        let end = point(px(start.x.as_f32() + 24.0), px(start.y.as_f32() + 12.0));
        vcx.simulate_mouse_move(start, None, Modifiers::default());
        vcx.simulate_mouse_down(start, MouseButton::Middle, Modifiers::default());
        vcx.simulate_mouse_move(end, Some(MouseButton::Middle), Modifiers::default());
        vcx.simulate_mouse_up(end, MouseButton::Middle, Modifiers::default());
        vcx.run_until_parked();
        let center_after = shell.read_with(&vcx, |s, _| s.camera.center);
        assert!((center_before.0.x - center_after.x - 24.0 / center_before.1).abs() < 1e-3, "pan x: {:?} -> {:?}", center_before.0, center_after);
        assert!((center_after.y - center_before.0.y - 12.0 / center_before.1).abs() < 1e-3, "pan y: {:?} -> {:?}", center_before.0, center_after);

        // UI action hub (the closures behind ribbon/QAT/status/palette buttons): tabs, theme,
        // toggles, zoom, selection, Clean Screen, inbox ack/clear.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetTab(RibbonTab::View), cx));
        assert_eq!(shell.read_with(&vcx, |s, _| s.ribbon_tab), RibbonTab::View);
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::ThemeToggle, cx));
        assert_eq!(shell.read_with(&vcx, |s, _| s.theme.mode), ThemeMode::Light);
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::Toggle(ToggleKind::Grid), cx));
        assert!(!shell.read_with(&vcx, |s, _| s.show_grid));
        let scale_before = shell.read_with(&vcx, |s, _| s.camera.px_per_mm);
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::ZoomIn, cx));
        assert!(shell.read_with(&vcx, |s, _| s.camera.px_per_mm) > scale_before, "ZoomIn increases scale");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::CleanToggle, cx));
        assert!(shell.read_with(&vcx, |s, _| s.clean_screen));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::CleanToggle, cx));
        assert!(!shell.read_with(&vcx, |s, _| s.clean_screen));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SelectEntity("e1".into()), cx));
        assert_eq!(shell.read_with(&vcx, |s, _| s.selection.clone()), vec!["e1".to_string()]);
        // Error Inbox click highlights affected entities; Ack removes one row; Clear empties the list.
        let seq = shell.update(&mut vcx, |s, cx| {
            s.report_error("test", "simulated failure on e1", vec![]);
            s.refresh(cx);
            s.inbox.last().map(|e| e.seq).unwrap()
        });
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SelectEntity("e2".into()), cx));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::InboxRow(seq), cx));
        assert_eq!(shell.read_with(&vcx, |s, _| s.selection.clone()), vec!["e1".to_string()], "inbox row click selects affected id");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::InboxAck(seq), cx));
        assert!(shell.read_with(&vcx, |s, _| s.inbox.is_empty()), "Ack removes the row");
    }

    // ------------------------------------------------- P1 regression tests ----

    fn test_tmp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("scarpa-ui-test-{tag}-{}-{}", std::process::id(), temp_counter()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn lingering_temps(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| e.file_name().into_string().ok())
                    .filter(|n| n.contains(".tmp-") || n.contains(".plot-"))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn atomic_write_replaces_whole_file_and_preserves_destination_on_failure() {
        let dir = test_tmp("atomic");
        let dest = dir.join("plan.scarpa");
        fs::write(&dest, b"OLD-CONTENT").unwrap();
        atomic_write_bytes(&dest, b"NEW-CONTENT-LONGER").unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"NEW-CONTENT-LONGER");
        assert!(lingering_temps(&dir).is_empty(), "temp sibling must be moved/removed");
        // A second replace over an existing destination works without deleting first.
        atomic_write_bytes(&dest, b"THIRD").unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"THIRD");
        assert!(lingering_temps(&dir).is_empty());

        // Failure: destination is a directory — untouched, no temp left.
        let target_dir = dir.join("a-directory");
        fs::create_dir_all(&target_dir).unwrap();
        let err = atomic_write_bytes(&target_dir, b"data").unwrap_err();
        assert!(err.contains("directory") || err.contains("replace"), "unexpected error: {err}");
        assert!(target_dir.is_dir());
        assert!(lingering_temps(&dir).is_empty(), "failed write must clean its temp sibling");

        // Failure: missing parent directory — no partial destination created.
        let missing = dir.join("no-such-dir").join("out.scarpa");
        assert!(atomic_write_bytes(&missing, b"data").is_err());
        assert!(!missing.exists());
        assert!(lingering_temps(&dir).is_empty());

        // Failure: read-only destination (Windows MoveFileEx replace is refused) — old bytes intact.
        #[cfg(windows)]
        {
            let ro = dir.join("readonly.scarpa");
            fs::write(&ro, b"ORIGINAL-VALID-BYTES").unwrap();
            let mut perms = fs::metadata(&ro).unwrap().permissions();
            perms.set_readonly(true);
            fs::set_permissions(&ro, perms).unwrap();
            let err = atomic_write_bytes(&ro, b"REPLACEMENT-SHOULD-NOT-LAND").unwrap_err();
            assert!(err.contains("replace"), "unexpected error: {err}");
            assert_eq!(fs::read(&ro).unwrap(), b"ORIGINAL-VALID-BYTES", "read-only target must keep old bytes");
            assert!(lingering_temps(&dir).is_empty(), "failed replace must clean its temp sibling");
            let mut perms = fs::metadata(&ro).unwrap().permissions();
            perms.set_readonly(false);
            fs::set_permissions(&ro, perms).unwrap();
            atomic_write_bytes(&ro, b"NOW-WRITABLE").unwrap();
            assert_eq!(fs::read(&ro).unwrap(), b"NOW-WRITABLE");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn boot_ok_marker_creates_nested_dir_writes_exact_json_and_reports_io_errors() {
        let dir = test_tmp("boot-ok");
        let nested = dir.join("nested").join("updates");
        let path = write_boot_ok_marker(&nested, "0.1.0", "2027-01-01T12:00:00Z").unwrap();
        assert_eq!(path, nested.join("boot-ok.json"));
        let raw = fs::read_to_string(&path).unwrap();
        assert_eq!(
            raw,
            r#"{"schema":"scarpa.update.boot-ok/1","version":"0.1.0","at":"2027-01-01T12:00:00Z"}"#
        );
        assert!(lingering_temps(&nested).is_empty(), "atomic marker write leaves no temp sibling");
        // Replacing an existing marker works (atomic replace over old file).
        write_boot_ok_marker(&nested, "0.2.0", "2027-01-02T00:00:00Z").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"{"schema":"scarpa.update.boot-ok/1","version":"0.2.0","at":"2027-01-02T00:00:00Z"}"#
        );
        // IO failure returns Err (callers ignore it) and leaves no partial marker.
        let blocker = dir.join("not-a-dir");
        fs::write(&blocker, b"file").unwrap();
        let bad_dir = blocker.join("updates");
        assert!(write_boot_ok_marker(&bad_dir, "0.1.0", "2027-01-01T12:00:00Z").is_err());
        assert!(!bad_dir.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[gpui::test]
    async fn failed_open_keeps_current_plan_and_later_save_never_writes_bad_bytes(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell(cx, Some(example_plan())).await;
        let tmp = test_tmp("failed-open");
        let good = tmp.join("good.scarpa");
        type_line(&mut vcx, &format!("SAVE {}", good.display()));
        assert!(good.is_file());
        assert!(!shell.read_with(&vcx, |s, _| s.dirty));
        let good_saved = fs::read(&good).unwrap();

        // Make a valid unsaved edit (dirty, undo stack, selection, path = good).
        type_line(&mut vcx, "CIRCLE 200,150 10");
        let before = shell.read_with(&vcx, |s, _| {
            (
                s.plan.entities.len(),
                s.doc_path.clone(),
                s.dirty,
                s.undo_stack.len(),
                s.redo_stack.len(),
                s.selection.clone(),
                s.working_bytes.clone(),
                s.clean_bytes.clone(),
                s.current_layer.clone(),
            )
        });
        assert_eq!(before.0, 272);
        assert!(before.2, "edit makes the plan dirty");
        assert_eq!(before.3, 1);

        // Three invalid candidates: missing file, non-plan text, corrupt SCMB bytes.
        let missing = tmp.join("missing.scarpa");
        let malformed = tmp.join("malformed.scarpa");
        fs::write(&malformed, b"this is a text file, not a binary .scarpa plan").unwrap();
        let corrupt = tmp.join("corrupt.scarpa");
        fs::write(&corrupt, &good_saved[..good_saved.len().min(12)]).unwrap();
        assert!(good_saved.len() > 12);

        for bad in [&missing, &malformed, &corrupt] {
            // Dirty OPEN asks first; the document is untouched while the prompt is up.
            type_line(&mut vcx, &format!("OPEN {}", bad.display()));
            assert!(
                shell.read_with(&vcx, |s, _| matches!(s.pending_confirm.as_ref().map(|p| &p.action), Some(PendingAction::Open(_)))),
                "dirty OPEN must prompt before opening {}",
                bad.display()
            );
            let during = shell.read_with(&vcx, |s, _| {
                (s.plan.entities.len(), s.doc_path.clone(), s.dirty, s.undo_stack.len(), s.redo_stack.len(), s.selection.clone(), s.working_bytes.clone(), s.current_layer.clone())
            });
            assert_eq!((during.0, during.1.clone(), during.2, during.3, during.4, during.5.clone(), during.6.clone(), during.7.clone()), (before.0, before.1.clone(), before.2, before.3, before.4, before.5.clone(), before.6.clone(), before.8.clone()));
            // Confirm discard -> validation fails -> everything remains untouched.
            type_line(&mut vcx, "Y");
            let after = shell.read_with(&vcx, |s, _| {
                (
                    s.plan.entities.len(),
                    s.doc_path.clone(),
                    s.dirty,
                    s.undo_stack.len(),
                    s.redo_stack.len(),
                    s.selection.clone(),
                    s.working_bytes.clone(),
                    s.clean_bytes.clone(),
                    s.current_layer.clone(),
                    s.pending_confirm.is_some(),
                    s.inbox.last().map(|e| (e.source.clone(), e.status.clone(), e.message.clone())),
                )
            });
            assert_eq!(after.0, before.0, "failed OPEN must not change the plan ({})", bad.display());
            assert_eq!(after.1, before.1, "failed OPEN must not change doc_path");
            assert_eq!(after.2, before.2, "failed OPEN must not change dirty state");
            assert_eq!(after.3, before.3, "failed OPEN must keep the undo stack");
            assert_eq!(after.4, before.4, "failed OPEN must keep the redo stack");
            assert_eq!(after.5, before.5, "failed OPEN must keep selection");
            assert_eq!(after.6, before.6, "failed OPEN must not poison the working bytes");
            assert_eq!(after.7, before.7, "failed OPEN must keep the clean baseline");
            assert_eq!(after.8, before.8, "failed OPEN must keep the current layer");
            assert!(!after.9, "pending prompt cleared after the failed attempt");
            let (src, status, msg) = after.10.expect("OPEN failure lands in Error Inbox");
            assert_eq!(src, "OPEN");
            assert_eq!(status, "failed");
            assert!(!msg.is_empty());
            assert_eq!(fs::read(&good).unwrap(), good_saved, "destination file is untouched by failed OPEN");
        }
        // The working copy on disk is still the valid edited plan (not any bad candidate).
        let (work_bytes, work_path) = shell.read_with(&vcx, |s, _| (s.working_bytes.clone(), s.work_plan.clone()));
        assert_eq!(fs::read(&work_path).unwrap(), work_bytes);

        // SAVE now writes the valid edited plan, never the bad bytes from a failed OPEN.
        type_line(&mut vcx, "SAVE");
        assert!(!shell.read_with(&vcx, |s, _| s.dirty));
        let saved = fs::read(&good).unwrap();
        assert_eq!(saved, work_bytes);
        assert_ne!(saved, b"this is a text file, not a binary .scarpa plan");
        let mut check_core = CoreClient::new(locate_core().unwrap());
        check_core.load_catalog().unwrap();
        let exported = check_core.export_plan_text(&good).expect("saved file must be a valid .scarpa plan");
        let model = PlanModel::from_json(&exported).unwrap();
        assert_eq!(model.entities.len(), 272, "saved file holds the edited plan (271 + circle)");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[gpui::test]
    async fn save_failure_leaves_old_file_intact_and_reports_typed_error(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell_blank(cx).await;
        let tmp = test_tmp("save-failure");
        type_line(&mut vcx, "CIRCLE 100,100 20");
        assert_eq!(count(&shell, &vcx), 1);
        let (work_bytes, _) = shell.read_with(&vcx, |s, _| (s.working_bytes.clone(), s.dirty));
        assert!(shell.read_with(&vcx, |s, _| s.dirty));

        // Failure 1: destination is a directory.
        let dir_target = tmp.join("target-dir");
        fs::create_dir_all(&dir_target).unwrap();
        shell.update(&mut vcx, |s, cx| s.save_to(&dir_target, cx));
        let st = shell.read_with(&vcx, |s, _| (s.dirty, s.doc_path.clone(), s.inbox.last().map(|e| (e.source.clone(), e.status.clone(), e.message.clone()))));
        assert!(st.0, "failed SAVE keeps dirty");
        assert_eq!(st.1, None, "failed SAVE does not adopt the bad destination as doc_path");
        let (src, status, msg) = st.2.expect("typed SAVE error in inbox");
        assert_eq!(src, "SAVE");
        assert_eq!(status, "failed");
        assert!(msg.contains("directory") || msg.contains("replace"), "error: {msg}");
        assert!(dir_target.is_dir());
        assert!(lingering_temps(&tmp).is_empty());

        // Failure 2: read-only existing destination keeps the old bytes.
        #[cfg(windows)]
        {
            let ro = tmp.join("locked.scarpa");
            fs::write(&ro, b"OLD-VALID-SCARPA-BYTES").unwrap();
            let mut perms = fs::metadata(&ro).unwrap().permissions();
            perms.set_readonly(true);
            fs::set_permissions(&ro, perms).unwrap();
            shell.update(&mut vcx, |s, cx| s.save_to(&ro, cx));
            assert_eq!(fs::read(&ro).unwrap(), b"OLD-VALID-SCARPA-BYTES", "read-only target must remain intact");
            let st = shell.read_with(&vcx, |s, _| (s.dirty, s.doc_path.clone(), s.clean_bytes.clone(), s.working_bytes.clone()));
            assert!(st.0, "failed SAVE stays dirty");
            assert_eq!(st.1, None, "failed SAVE keeps previous doc_path");
            assert_ne!(st.2, st.3, "clean baseline not updated on failure");
            assert_eq!(shell.read_with(&vcx, |s, _| fs::read(&s.work_plan).unwrap()), work_bytes, "working copy intact after failed SAVE");
            assert!(lingering_temps(&tmp).is_empty(), "no temp sibling left after failed SAVE");
            let mut perms = fs::metadata(&ro).unwrap().permissions();
            perms.set_readonly(false);
            fs::set_permissions(&ro, perms).unwrap();
            shell.update(&mut vcx, |s, cx| s.save_to(&ro, cx));
            let st = shell.read_with(&vcx, |s, _| (s.dirty, s.doc_path.clone(), fs::read(&ro).unwrap()));
            assert!(!st.0, "successful retry clears dirty");
            assert_eq!(st.1, Some(ro.clone()));
            assert_eq!(st.2, work_bytes, "successful SAVE writes the working bytes atomically");
            assert_eq!(&st.2[..4], b"SCMB");
            assert!(lingering_temps(&tmp).is_empty());
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[gpui::test]
    async fn dirty_new_open_quit_require_confirmation_and_clean_plans_do_not_prompt(cx: &mut TestAppContext) {
        let example = example_plan();
        let (shell, mut vcx) = open_test_shell(cx, Some(example.clone())).await;
        let tmp = test_tmp("confirm");
        let mine = tmp.join("mine.scarpa");

        // Clean plan: NEW and OPEN happen immediately with no prompt.
        type_line(&mut vcx, "NEW");
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_none()), "clean NEW never prompts");
        assert_eq!(count(&shell, &vcx), 0);
        type_line(&mut vcx, &format!("OPEN {}", example.display()));
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_none()), "clean OPEN never prompts");
        assert_eq!(count(&shell, &vcx), 271);
        assert_eq!(shell.read_with(&vcx, |s, _| s.doc_path.clone()), Some(example.clone()));

        // Edit, save a working copy under tmp, edit again -> dirty with doc_path = mine.
        type_line(&mut vcx, "CIRCLE 200,150 10");
        type_line(&mut vcx, &format!("SAVE {}", mine.display()));
        assert!(mine.is_file());
        assert!(!shell.read_with(&vcx, |s, _| s.dirty));
        type_line(&mut vcx, "CIRCLE 300,150 10");
        let before = shell.read_with(&vcx, |s, _| {
            (s.plan.entities.len(), s.doc_path.clone(), s.dirty, s.undo_stack.len(), s.selection.clone(), s.working_bytes.clone())
        });
        assert_eq!(before.0, 273);
        assert_eq!(before.1, Some(mine.clone()));
        assert!(before.2);
        assert_eq!(before.3, 2);

        // Dirty NEW -> prompt; Esc cancels and keeps plan, path, dirty, selection, undo.
        type_line(&mut vcx, "NEW");
        assert!(shell.read_with(&vcx, |s, _| matches!(s.pending_confirm.as_ref().map(|p| &p.action), Some(PendingAction::New))));
        let prompt = shell.read_with(&vcx, |s, app| s.command.read(app).prompt.clone());
        assert!(prompt.contains("Unsaved changes") && prompt.contains("NEW"), "prompt: {prompt}");
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        let after_cancel = shell.read_with(&vcx, |s, _| (s.plan.entities.len(), s.doc_path.clone(), s.dirty, s.undo_stack.len(), s.selection.clone(), s.working_bytes.clone(), s.pending_confirm.is_some()));
        assert_eq!((after_cancel.0, after_cancel.1.clone(), after_cancel.2, after_cancel.3, after_cancel.4.clone(), after_cancel.5.clone(), after_cancel.6), (before.0, before.1.clone(), before.2, before.3, before.4.clone(), before.5.clone(), false));

        // While the prompt is up, other commands are blocked; N cancels via typing.
        type_line(&mut vcx, "NEW");
        type_line(&mut vcx, "CIRCLE 1,1 1");
        assert_eq!(count(&shell, &vcx), before.0, "command blocked while unsaved-changes prompt is open");
        assert!(echo_tail(&shell, &vcx).contains("Unsaved changes"), "{}", echo_tail(&shell, &vcx));
        type_line(&mut vcx, "N");
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_none()));
        assert_eq!(count(&shell, &vcx), before.0);
        assert!(shell.read_with(&vcx, |s, _| s.dirty));
        assert_eq!(shell.read_with(&vcx, |s, _| s.undo_stack.len()), before.3);

        // Dirty OPEN -> prompt; N cancels and keeps everything.
        type_line(&mut vcx, &format!("OPEN {}", example.display()));
        assert!(shell.read_with(&vcx, |s, _| matches!(s.pending_confirm.as_ref().map(|p| &p.action), Some(PendingAction::Open(_)))));
        type_line(&mut vcx, "N");
        let after_n = shell.read_with(&vcx, |s, _| (s.plan.entities.len(), s.doc_path.clone(), s.dirty, s.undo_stack.len(), s.selection.clone(), s.pending_confirm.is_some()));
        assert_eq!(after_n, (before.0, before.1.clone(), true, before.3, before.4.clone(), false));

        // Dirty OPEN + explicit Y discards and opens; undo/redo/selection cleared only now.
        type_line(&mut vcx, &format!("OPEN {}", example.display()));
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_some()));
        type_line(&mut vcx, "Y");
        let opened = shell.read_with(&vcx, |s, _| (s.plan.entities.len(), s.doc_path.clone(), s.dirty, s.undo_stack.len(), s.redo_stack.len(), s.selection.is_empty(), s.pending_confirm.is_none(), s.inbox.is_empty()));
        assert_eq!(opened, (271, Some(example.clone()), false, 0, 0, true, true, true));

        // Dirty NEW + explicit Y discards; undo is cleared only after confirmation.
        type_line(&mut vcx, "CIRCLE 210,150 10");
        assert!(shell.read_with(&vcx, |s, _| s.dirty));
        assert_eq!(shell.read_with(&vcx, |s, _| s.undo_stack.len()), 1);
        type_line(&mut vcx, "NEW");
        assert_eq!(shell.read_with(&vcx, |s, _| s.undo_stack.len()), 1, "undo kept until confirmation");
        type_line(&mut vcx, "Y");
        let blank = shell.read_with(&vcx, |s, _| (s.plan.entities.len(), s.doc_path.clone(), s.dirty, s.undo_stack.len(), s.redo_stack.len(), s.selection.is_empty(), s.pending_confirm.is_none()));
        assert_eq!(blank, (0, None, false, 0, 0, true, true));
        type_line(&mut vcx, "NEW");
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_none()), "clean blank NEW does not prompt");

        // Save & continue: save the edits, then apply the pending NEW.
        // `mine.scarpa` holds 272 entities (271 + first circle); the second circle was not saved.
        type_line(&mut vcx, &format!("OPEN {}", mine.display()));
        assert_eq!(count(&shell, &vcx), 272);
        type_line(&mut vcx, "CIRCLE 310,150 10");
        assert_eq!(count(&shell, &vcx), 273);
        assert!(shell.read_with(&vcx, |s, _| s.dirty));
        type_line(&mut vcx, "NEW");
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_some()));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SaveThenPending, cx));
        let after_save_new = shell.read_with(&vcx, |s, _| (s.plan.entities.len(), s.doc_path.clone(), s.dirty, s.pending_confirm.is_some()));
        assert_eq!(after_save_new, (0, None, false, false), "Save & continue saved then created the blank plan");
        type_line(&mut vcx, &format!("OPEN {}", mine.display()));
        assert_eq!(count(&shell, &vcx), 273, "Save & continue persisted the edits before NEW");

        // QUIT guard: clean plan may close; dirty plan blocks and shows the same prompt.
        assert!(shell.update(&mut vcx, |s, cx| s.allow_close(cx)), "clean plan closes without prompt");
        type_line(&mut vcx, "CIRCLE 340,150 10");
        assert_eq!(count(&shell, &vcx), 274);
        assert!(shell.read_with(&vcx, |s, _| s.dirty));
        assert!(!shell.update(&mut vcx, |s, cx| s.allow_close(cx)), "dirty plan must block close");
        let quit_state = shell.read_with(&vcx, |s, _| (s.pending_confirm.as_ref().map(|p| p.action.clone()), s.plan.entities.len(), s.dirty, s.undo_stack.len()));
        assert_eq!(quit_state, (Some(PendingAction::Quit), 274, true, 1));
        assert!(!shell.update(&mut vcx, |s, cx| s.allow_close(cx)), "second close request stays blocked while prompt is open");
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        let after_quit_cancel = shell.read_with(&vcx, |s, _| (s.pending_confirm.is_some(), s.plan.entities.len(), s.dirty, s.undo_stack.len()));
        assert_eq!(after_quit_cancel, (false, 274, true, 1), "Esc cancels QUIT and keeps edits");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[gpui::test]
    async fn undo_restores_current_layer_and_dirty_baseline(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell(cx, Some(example_plan())).await;
        let tmp = test_tmp("undo-layer");
        let saved = tmp.join("layer.scarpa");
        type_line(&mut vcx, "CIRCLE 200,150 10");
        type_line(&mut vcx, &format!("SAVE {}", saved.display()));
        assert!(!shell.read_with(&vcx, |s, _| s.dirty));
        let saved_count = count(&shell, &vcx);
        assert_eq!(saved_count, 272);

        type_line(&mut vcx, "LAYER NEW drafting #7AA2F7");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.layers.len()), 9);
        assert_eq!(shell.read_with(&vcx, |s, _| s.current_layer.clone()), "drafting");
        assert!(shell.read_with(&vcx, |s, _| s.dirty));
        type_line(&mut vcx, "CIRCLE 300,150 12");
        let layer_of_new = shell.read_with(&vcx, |s, _| s.selection.first().and_then(|id| s.plan.entity(id)).map(|e| e.layer.clone()));
        assert_eq!(layer_of_new.as_deref(), Some("drafting"), "new circle uses the new current layer");
        assert_eq!(count(&shell, &vcx), saved_count + 1);
        // Undo stack: CIRCLE (saved), LAYER NEW, CIRCLE on drafting.
        assert_eq!(shell.read_with(&vcx, |s, _| s.undo_stack.len()), 3);

        // Undo circle: current layer remains the still-existing `drafting`.
        type_line(&mut vcx, "U");
        assert_eq!(count(&shell, &vcx), saved_count);
        assert_eq!(shell.read_with(&vcx, |s, _| s.current_layer.clone()), "drafting");
        assert!(shell.read_with(&vcx, |s, _| s.plan.layer("drafting").is_some()));
        assert!(shell.read_with(&vcx, |s, _| s.dirty), "edits still differ from saved baseline");

        // Undo layer creation: current layer falls back to 0 (not the deleted layer),
        // and the plan matches the saved baseline again -> dirty is false.
        type_line(&mut vcx, "U");
        let after = shell.read_with(&vcx, |s, _| (s.current_layer.clone(), s.plan.layer("drafting").is_some(), s.plan.layer("0").is_some(), s.dirty, s.working_bytes.clone(), s.clean_bytes.clone()));
        assert_eq!(after.0, "0", "undoing LAYER NEW restores the previous current layer");
        assert!(!after.1, "drafting layer removed by undo");
        assert!(after.2, "layer 0 exists");
        assert!(!after.3, "undoing back to the saved bytes is clean, not dirty forever");
        assert_eq!(after.4, after.5, "working bytes equal the saved baseline");

        // REDO back through layer creation: current layer is restored to `drafting`.
        type_line(&mut vcx, "REDO");
        let redo_layer = shell.read_with(&vcx, |s, _| (s.current_layer.clone(), s.plan.layer("drafting").is_some(), s.dirty));
        assert_eq!(redo_layer, ("drafting".to_string(), true, true), "redo restores current_layer with the layer");
        type_line(&mut vcx, "REDO");
        assert_eq!(count(&shell, &vcx), saved_count + 1);
        assert_eq!(shell.read_with(&vcx, |s, _| s.current_layer.clone()), "drafting");
        let layer_of_redone = shell.read_with(&vcx, |s, _| s.selection.first().and_then(|id| s.plan.entity(id)).map(|e| e.layer.clone()));
        assert_eq!(layer_of_redone.as_deref(), Some("drafting"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[gpui::test]
    async fn focus_order_reaches_palettes_inbox_rows_and_command_line(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell_blank(cx).await;
        type_line(&mut vcx, "CIRCLE 100,100 10"); // e1
        shell.update(&mut vcx, |s, cx| {
            s.report_error("test", "simulated failure on e1", vec![]);
            s.refresh(cx);
        });
        let ids = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        for want in [
            "palette-header-PROPERTIES",
            "palette-header-LAYERS",
            "palette-header-PROPOSALS",
            "palette-header-ERROR INBOX",
            "inbox-f-all",
            "inbox-clear",
            "inbox-row-1",
            "inbox-ack-1",
            "command-line",
        ] {
            assert!(ids.iter().any(|id| id == want), "focus order missing {want}: {ids:?}");
        }
        assert_eq!(ids.last().map(String::as_str), Some("command-line"));

        // Shift+Tab from the empty line lands on the command-line item; Enter returns to typing.
        vcx.simulate_keystrokes("shift-tab");
        vcx.run_until_parked();
        assert_eq!(shell.read_with(&vcx, |s, _| s.kb_focus), Some(ids.len() - 1));
        let prompt = shell.read_with(&vcx, |s, app| s.command.read(app).prompt.clone());
        assert!(prompt.contains("Keyboard focus") && prompt.contains("Command line"), "{prompt}");
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.kb_focus.is_none()), "Enter on Command line returns to typing");

        // Palette header focus renders its ring target and Enter toggles the palette.
        let layers_idx = ids.iter().position(|id| id == "palette-header-LAYERS").unwrap();
        shell.update(&mut vcx, |s, cx| {
            s.kb_focus = Some(layers_idx);
            s.refresh(cx);
        });
        vcx.run_until_parked();
        assert_eq!(KB_FOCUS_ID.with(|f| f.borrow().clone()).as_deref(), Some("palette-header-LAYERS"));
        shell.update(&mut vcx, |s, cx| s.kb_focus_activate(cx));
        assert!(!shell.read_with(&vcx, |s, _| s.open_layers), "Enter on Layers palette header collapses it");
        shell.update(&mut vcx, |s, cx| s.kb_focus_activate(cx));
        assert!(shell.read_with(&vcx, |s, _| s.open_layers), "Enter again expands it");

        // Error Inbox row focus: Enter highlights affected e1; Ack focus removes the row.
        let row_idx = shell.read_with(&vcx, |s, _| focus_items(s).iter().position(|it| it.id == "inbox-row-1")).unwrap();
        shell.update(&mut vcx, |s, cx| {
            s.selection.clear();
            s.kb_focus = Some(row_idx);
            s.kb_focus_activate(cx);
        });
        assert_eq!(shell.read_with(&vcx, |s, _| s.selection.clone()), vec!["e1".to_string()], "Enter on inbox row selects affected entity");
        let ack_idx = shell.read_with(&vcx, |s, _| focus_items(s).iter().position(|it| it.id == "inbox-ack-1")).unwrap();
        shell.update(&mut vcx, |s, cx| {
            s.kb_focus = Some(ack_idx);
            s.kb_focus_activate(cx);
        });
        assert!(shell.read_with(&vcx, |s, _| s.inbox.is_empty()), "Enter on Ack removes the inbox row");
    }

    fn curves_fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/ui0-curves.scarpa")
    }

    fn sheet_example_plan() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/ui0-model-sheet.scarpa")
    }

    /// Schema 10 space tabs: Model + sheets from plan.sheets in order; switching updates the
    /// active space, fits the page/model, clears space-local selection/tool state, updates the
    /// View scale (1:100 on the viewport sheet, 1:1 on Model/empty sheet), and picks paper
    /// entities in sheet composition coordinates.
    #[gpui::test]
    async fn sheet_tabs_switch_spaces_update_scale_and_pick_paper_entities(cx: &mut TestAppContext) {
        let fixture = sheet_example_plan();
        assert!(fixture.is_file(), "missing schema-10 example {}", fixture.display());
        let (shell, mut vcx) = open_test_shell(cx, Some(fixture)).await;
        let initial = shell.read_with(&vcx, |s, _| {
            (
                s.plan.name.clone(),
                s.plan.entities.len(),
                s.plan.sheets.len(),
                s.plan
                    .sheets
                    .iter()
                    .map(|sh| (sh.id.clone(), sh.name.clone(), sh.entities.len(), sh.viewports.len()))
                    .collect::<Vec<_>>(),
                s.active_space,
                s.view_scale_label(),
                s.view_mode(),
                s.inbox.len(),
                s.plan.bounds(),
                s.camera,
            )
        });
        assert_eq!(initial.0, "ui0-model-sheet");
        assert_eq!(initial.1, 8, "model-space entities parse");
        assert_eq!(initial.2, 2, "two sheets parse in declaration order");
        assert_eq!(
            initial.3,
            vec![
                ("layout1".to_string(), "Layout1".to_string(), 8, 1),
                ("A102".to_string(), "A102".to_string(), 1, 0)
            ],
            "sheets carry paper entities and viewports"
        );
        assert_eq!(initial.4, EntitySpace::Model, "opens on Model tab");
        assert_eq!(initial.5, "1:1", "Model tab reports View 1:1");
        assert_eq!(initial.6, ViewMode::Model);
        assert_eq!(initial.7, 0, "schema-10 example opens with no inbox errors");
        let (mn, mx) = initial.8.expect("model bounds");
        assert!((initial.9.center.x - (mn.x + mx.x) * 0.5).abs() < 1e-6 && (initial.9.center.y - (mn.y + mx.y) * 0.5).abs() < 1e-6, "Model tab fits model extents");
        // Sheet 0 viewport is 1:100; sheet 1 has no viewports (paper 1:1).
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets[0].viewports[0].scale_denominator), 100);

        // Make an undoable model edit, select a model entity and start a tool, then switch tab.
        type_line(&mut vcx, "CIRCLE 1000,1000 200");
        assert_eq!(count(&shell, &vcx), 9);
        shell.update(&mut vcx, |s, cx| {
            s.on_ui(UiAction::SelectEntity("e1".into()), cx);
            s.start_tool("LINE");
        });
        assert_eq!(shell.read_with(&vcx, |s, _| s.selection.clone()), vec!["e1".to_string()]);

        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetSpace(EntitySpace::Sheet(0)), cx));
        vcx.run_until_parked();
        let sheet_state = shell.read_with(&vcx, |s, _| {
            (
                s.active_space,
                s.view_scale_label(),
                s.view_mode(),
                s.selection.is_empty(),
                s.active_tool.is_none(),
                s.undo_stack.len(),
                s.dirty,
                s.camera.center,
                s.camera.px_per_mm,
                s.plan.entities.len(),
                s.plan.sheets[0].entities.len(),
                s.viewport,
            )
        });
        assert_eq!(sheet_state.0, EntitySpace::Sheet(0));
        assert_eq!(sheet_state.1, "1:100", "active viewport scale shown in status");
        assert_eq!(sheet_state.2, ViewMode::Paper, "Model/Paper status reflects active tab");
        assert!(sheet_state.3, "selection cleared on tab switch");
        assert!(sheet_state.4, "active tool cancelled on tab switch");
        assert_eq!(sheet_state.5, 1, "undo history preserved across tab switch");
        assert!(sheet_state.6, "dirty flag preserved across tab switch");
        assert!((sheet_state.7.x - 210.0).abs() < 1e-6 && (sheet_state.7.y - 148.5).abs() < 1e-6, "sheet tab fits the page: {:?}", sheet_state.7);
        let v = sheet_state.11.expect("viewport measured");
        let expected_scale = (((v.w - 2.0 * FIT_MARGIN_PX) / 420.0) as f64).min(((v.h - 2.0 * FIT_MARGIN_PX) / 297.0) as f64);
        assert!((sheet_state.8 - expected_scale).abs() < 1e-6, "page fit scale {} vs {}", sheet_state.8, expected_scale);
        assert_eq!((sheet_state.9, sheet_state.10), (9, 8), "tab switch never changes the plan");
        // Paint/pointer/zoom paths run on the composed sheet tab without errors; clicking the
        // paper titleblock line selects its paper entity in sheet-paper coordinates.
        assert!(echo_tail(&shell, &vcx).contains("View 1:100"), "{}", echo_tail(&shell, &vcx));
        click_world(&shell, &mut vcx, Pt::new(340.0, 12.0));
        assert_eq!(shell.read_with(&vcx, |s, _| s.selection.clone()), vec!["e9".to_string()], "paper titleblock line picked on sheet tab");
        move_world(&shell, &mut vcx, Pt::new(150.0, 150.0));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::ZoomIn, cx));
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.inbox.is_empty()), "sheet rendering/selection adds no errors");

        // Second sheet: no viewports -> View 1:1, selection cleared; invalid index ignored.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetSpace(EntitySpace::Sheet(1)), cx));
        vcx.run_until_parked();
        assert_eq!(
            shell.read_with(&vcx, |s, _| (s.active_space, s.view_scale_label(), s.selection.is_empty())),
            (EntitySpace::Sheet(1), "1:1".to_string(), true)
        );
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetSpace(EntitySpace::Sheet(9)), cx));
        assert_eq!(shell.read_with(&vcx, |s, _| s.active_space), EntitySpace::Sheet(1), "invalid sheet index ignored");

        // Model/Paper toggle: Model tab -> Model/1:1; Paper returns to the last sheet shown.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetViewMode(ViewMode::Model), cx));
        assert_eq!(
            shell.read_with(&vcx, |s, _| (s.active_space, s.view_scale_label(), s.view_mode(), s.plan.entities.len(), s.undo_stack.len())),
            (EntitySpace::Model, "1:1".to_string(), ViewMode::Model, 9, 1)
        );
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetViewMode(ViewMode::Paper), cx));
        assert_eq!(
            shell.read_with(&vcx, |s, _| (s.active_space, s.view_scale_label(), s.view_mode())),
            (EntitySpace::Sheet(1), "1:1".to_string(), ViewMode::Paper)
        );
    }

    /// Schema 10 drawing on a sheet tab goes to paper space with `sheet_id`; Model tab still
    /// draws model entities; SHEET/VPORT commands list, switch, create (sheet.create) and give
    /// honest messages for deferred viewport editing.
    #[gpui::test]
    async fn sheet_tab_drawing_targets_paper_space_and_sheet_commands_create_sheets(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell(cx, Some(sheet_example_plan())).await;
        assert_eq!(count(&shell, &vcx), 8);
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets[0].entities.len()), 8);

        // Typed SHEET USE switches tab.
        type_line(&mut vcx, "SHEET USE layout1");
        assert_eq!(shell.read_with(&vcx, |s, _| s.active_space), EntitySpace::Sheet(0));
        assert!(echo_tail(&shell, &vcx).contains("View 1:100"), "{}", echo_tail(&shell, &vcx));

        // TEXT tool command on the sheet tab creates a paper entity on layout1 with sheet_id.
        type_line(&mut vcx, "TEXT 50,60 4 PAPER NOTE");
        let paper_text = shell.read_with(&vcx, |s, _| {
            s.selection.first().cloned().map(|id| {
                (
                    id.clone(),
                    s.plan.entity_space(&id),
                    s.plan.entity(&id).map(|e| match &e.shape {
                        Shape::Text { text, height, .. } => (text.clone(), *height),
                        _ => (String::new(), 0.0),
                    }),
                )
            })
        });
        let (pt_id, pt_space, pt_shape) = paper_text.expect("TEXT on a sheet tab creates a paper entity");
        assert_eq!(pt_space, Some(EntitySpace::Sheet(0)), "{pt_id} must be a paper-space entity of layout1");
        assert_eq!(pt_shape, Some(("PAPER NOTE".to_string(), 4.0)));
        assert_eq!(count(&shell, &vcx), 8, "model space unchanged by paper drawing");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets[0].entities.len()), 9);
        assert!(shell.read_with(&vcx, |s, _| s.inbox.is_empty()), "paper text accepted: {:?}", shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| e.message.clone())));

        // LINE on the sheet tab also targets paper space (sheet_id).
        type_line(&mut vcx, "LINE 60,70 100,70");
        let paper_line = shell.read_with(&vcx, |s, _| {
            s.selection.first().cloned().map(|id| (id.clone(), s.plan.entity_space(&id), s.plan.entity(&id).and_then(|e| match &e.shape {
                Shape::Line { a, b } => Some((*a, *b)),
                _ => None,
            })))
        });
        let (pl_id, pl_space, pl_ends) = paper_line.expect("LINE on a sheet tab creates a paper entity");
        assert_eq!(pl_space, Some(EntitySpace::Sheet(0)), "{pl_id}");
        let (a, b) = pl_ends.unwrap();
        assert!((a.x - 60.0).abs() < 0.01 && (a.y - 70.0).abs() < 0.01 && (b.x - 100.0).abs() < 0.01 && (b.y - 70.0).abs() < 0.01, "paper coords {:?}..{:?}", a, b);
        assert_eq!(count(&shell, &vcx), 8);
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets[0].entities.len()), 10);
        let paper_after = shell.read_with(&vcx, |s, _| (s.plan.sheets[0].entities.len(), s.plan.sheets[1].entities.len()));

        // MOVE / COPY / ERASE act on the paper entity by id in its own space.
        type_line(&mut vcx, "MOVE 10,0");
        let moved = shell.read_with(&vcx, |s, _| {
            s.plan.entity(&pl_id).and_then(|e| match &e.shape {
                Shape::Line { a, b } => Some((s.plan.entity_space(&pl_id), *a, *b)),
                _ => None,
            })
        });
        let (mv_space, ma, mb) = moved.expect("paper line after MOVE");
        assert_eq!(mv_space, Some(EntitySpace::Sheet(0)));
        assert!((ma.x - 70.0).abs() < 0.01 && (mb.x - 110.0).abs() < 0.01, "paper line moved by 10 mm: {:?}..{:?}", ma, mb);
        type_line(&mut vcx, "COPY 0,10");
        let copy_id = shell.read_with(&vcx, |s, _| s.selection.first().cloned()).expect("copied paper entity selected");
        assert!(copy_id != pl_id);
        let copied = shell.read_with(&vcx, |s, _| {
            (s.plan.entity_space(&copy_id), s.plan.sheets[0].entities.len(), s.plan.entity(&copy_id).and_then(|e| match &e.shape {
                Shape::Line { a, b } => Some((*a, *b)),
                _ => None,
            }))
        });
        assert_eq!(copied.0, Some(EntitySpace::Sheet(0)), "copy of a paper entity stays in paper space");
        assert_eq!(copied.1, 11);
        let (ca, cb) = copied.2.unwrap();
        assert!((ca.x - 70.0).abs() < 0.01 && (ca.y - 80.0).abs() < 0.01 && (cb.y - 80.0).abs() < 0.01, "copy offset in paper mm: {:?}..{:?}", ca, cb);
        type_line(&mut vcx, &format!("ERASE {copy_id}"));
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets[0].entities.len()), paper_after.0, "paper entity erased by id");
        assert_eq!(count(&shell, &vcx), 8, "model space unchanged by paper modify commands");

        // Off-page paper geometry is refused by the backend typed validation and changes nothing.
        type_line(&mut vcx, "TEXT 500,60 3 OFF PAGE");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets[0].entities.len()), paper_after.0, "off-page paper text must be refused");
        assert!(shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| e.message.to_ascii_lowercase().contains("paper") || e.message.to_ascii_lowercase().contains("outside") || e.message.to_ascii_lowercase().contains("sheet")).unwrap_or(false)), "typed refusal in Inbox: {:?}", shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| e.message.clone())));

        // Back on Model tab, TEXT creates a model entity (no sheet_id).
        type_line(&mut vcx, "SHEET MODEL");
        assert_eq!(shell.read_with(&vcx, |s, _| s.active_space), EntitySpace::Model);
        type_line(&mut vcx, "TEXT 20,20 3 MODEL NOTE");
        let model_text = shell.read_with(&vcx, |s, _| s.selection.first().and_then(|id| s.plan.entity_space(id).map(|sp| (id.clone(), sp))));
        let (mt_id, mt_space) = model_text.expect("TEXT on Model tab creates a model entity");
        assert_eq!(mt_space, EntitySpace::Model, "{mt_id} must be model space");
        assert_eq!(count(&shell, &vcx), 9, "model space gained one entity");
        assert_eq!(shell.read_with(&vcx, |s, _| (s.plan.sheets[0].entities.len(), s.plan.sheets[1].entities.len())), paper_after, "paper sheets untouched by Model drawing");

        // SHEET NEW creates a sheet through sheet.create with custom paper size and switches to it.
        type_line(&mut vcx, "SHEET NEW B201 297 210");
        let created = shell.read_with(&vcx, |s, _| {
            (
                s.plan.sheets.len(),
                s.plan.sheets.last().map(|sh| (sh.id.clone(), sh.name.clone(), sh.paper_w_mm, sh.paper_h_mm, sh.entities.len(), sh.viewports.len())),
                s.active_space,
                s.view_scale_label(),
                s.inbox.last().map(|e| e.message.clone()),
            )
        });
        assert_eq!(created.0, 3, "sheet.create appended a sheet: {:?}", created.4);
        assert_eq!(created.1, Some(("B201".to_string(), "B201".to_string(), 297.0, 210.0, 0, 0)));
        assert_eq!(created.2, EntitySpace::Sheet(2), "new sheet becomes active tab");
        assert_eq!(created.3, "1:1");
        assert_eq!(count(&shell, &vcx), 9, "creating a sheet never changes model entities");

        // Duplicate / invalid sheet commands are refused typed with no plan change.
        let before_bad = shell.read_with(&vcx, |s, _| (s.plan.sheets.len(), s.plan.sheets.clone().len()));
        type_line(&mut vcx, "SHEET NEW B201");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets.len()), before_bad.0);
        assert!(shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| e.message.contains("already exists")).unwrap_or(false)), "duplicate sheet id refused in Inbox: {:?}", shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| e.message.clone())));
        type_line(&mut vcx, "SHEET NEW bad/name");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets.len()), before_bad.0);
        type_line(&mut vcx, "SHEET NEW C301 0 210");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets.len()), before_bad.0);
        // Trailing tokens (and a missing height) are rejected with a typed usage message.
        type_line(&mut vcx, "SHEET NEW D401 297 210 junk");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets.len()), before_bad.0, "SHEET NEW must reject trailing tokens");
        let trailing_msg = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap_or_default());
        assert_eq!(trailing_msg.0, "SHEET");
        assert!(trailing_msg.1.contains("SHEET NEW expects") && trailing_msg.1.contains("extra arguments"), "{trailing_msg:?}");
        type_line(&mut vcx, "SHEET NEW D401 297");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets.len()), before_bad.0, "SHEET NEW with 3 tokens rejected");
        let missing_h_msg = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap_or_default());
        assert_eq!(missing_h_msg.0, "SHEET");
        assert!(missing_h_msg.1.contains("missing height_mm"), "{missing_h_msg:?}");
        assert!(shell.read_with(&vcx, |s, _| s.plan.sheets.iter().all(|sh| sh.id != "D401")));

        // SHEET LIST / USE by id, name and 1-based index; unknown sheet is a typed error.
        type_line(&mut vcx, "SHEET LIST");
        let tail = echo_tail(&shell, &vcx);
        assert!(tail.contains("Model") && tail.contains("Layout1 (layout1)") && tail.contains("A102 (A102)") && tail.contains("B201 (B201)") && tail.contains("[active]"), "SHEET LIST: {tail}");
        type_line(&mut vcx, "SHEET USE A102");
        assert_eq!(shell.read_with(&vcx, |s, _| s.active_space), EntitySpace::Sheet(1));
        type_line(&mut vcx, "SHEET USE 3");
        assert_eq!(shell.read_with(&vcx, |s, _| s.active_space), EntitySpace::Sheet(2));
        type_line(&mut vcx, "SHEET USE nope");
        assert_eq!(shell.read_with(&vcx, |s, _| s.active_space), EntitySpace::Sheet(2), "unknown sheet leaves active tab alone");
        assert!(shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| e.message.contains("no sheet 'nope'")).unwrap_or(false)));

        // VPORT LIST reports the active sheet's viewport; editing requests are refused honestly.
        type_line(&mut vcx, "SHEET USE layout1");
        type_line(&mut vcx, "VPORT LIST");
        let vtail = echo_tail(&shell, &vcx);
        assert!(vtail.contains("vp1") && vtail.contains("1:100") && vtail.contains("200.000 × 130.000"), "VPORT LIST: {vtail}");
        let before_vp = shell.read_with(&vcx, |s, _| s.working_bytes.clone());
        type_line(&mut vcx, "VPORT SET vp1 scale_denominator 50");
        let vmsg = echo_tail(&shell, &vcx);
        assert!(vmsg.contains("not exposed") && vmsg.contains("deferred") && vmsg.contains("nothing was changed"), "VPORT edit honesty: {vmsg}");
        assert_eq!(shell.read_with(&vcx, |s, _| s.working_bytes.clone()), before_vp, "VPORT edit hint changes nothing");
        assert_eq!(shell.read_with(&vcx, |s, _| s.plan.sheets[0].viewports[0].scale_denominator), 100);

        // PLOT on a sheet tab renders the active composed sheet through `render --sheet`.
        let ptmp = test_tmp("sheet-plot");
        let svg = ptmp.join("layout1.svg");
        let inbox_before_plot = shell.read_with(&vcx, |s, _| s.inbox.len());
        type_line(&mut vcx, &format!("PLOT {}", svg.display()));
        assert!(svg.is_file(), "PLOT on a sheet tab wrote {}", svg.display());
        assert_eq!(shell.read_with(&vcx, |s, _| s.inbox.len()), inbox_before_plot, "PLOT active sheet added no inbox error: {:?}", shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| e.message.clone())));
        assert!(echo_tail(&shell, &vcx).contains("PLOT: SVG written"), "{}", echo_tail(&shell, &vcx));
        let _ = fs::remove_dir_all(&ptmp);

        // VPORT on Model tab is a typed error; the [+] / ribbon NewSheet affordance creates layout4.
        type_line(&mut vcx, "SHEET MODEL");
        type_line(&mut vcx, "VPORT LIST");
        assert!(shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| e.source == "VPORT" && e.message.contains("active sheet tab")).unwrap_or(false)));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::NewSheet, cx));
        assert_eq!(shell.read_with(&vcx, |s, _| (s.plan.sheets.len(), s.plan.sheets.last().map(|sh| (sh.id.clone(), sh.name.clone())), s.active_space)), (4, Some(("layout4".to_string(), "Layout4".to_string())), EntitySpace::Sheet(3)));

        // Paper entity persists through the core (export-json has the sheet paper text/line).
        let mut core = CoreClient::new(locate_core().unwrap());
        core.load_catalog().unwrap();
        let exported = core.export_plan_text(&shell.read_with(&vcx, |s, _| s.work_plan.clone())).expect("working plan exports");
        let persisted = PlanModel::from_json(&exported).unwrap();
        assert_eq!(persisted.sheets[0].entities.len(), 10, "paper entities saved to the working plan");
        assert!(persisted.sheets[0].entities.iter().any(|e| matches!(&e.shape, Shape::Text { text, .. } if text == "PAPER NOTE")));
        assert!(persisted.sheets[1].entities.iter().any(|e| matches!(&e.shape, Shape::Text { text, .. } if text == "A102 - DETAIL SHEET (EMPTY)")));
    }

    #[test]
    fn status_space_toggle_accessible_names_are_stable_and_tab_scroll_helpers_clamp() {
        let model = space_toggle_aria(ViewMode::Model);
        let paper = space_toggle_aria(ViewMode::Paper);
        assert!(model.starts_with("Model tab toggle") && model.contains("true-size model space"));
        assert!(paper.starts_with("Paper tab toggle") && paper.contains("sheet page"));
        assert_ne!(model, paper);
        for s in [model, paper] {
            for forbidden in ["Layout1", "A102", "sheet '", "×", "View 1:100"] {
                assert!(!s.contains(forbidden), "status accessible name must not embed active-sheet details ({forbidden}): {s}");
            }
        }
        assert_eq!(tab_item_index(EntitySpace::Model), 0);
        assert_eq!(tab_item_index(EntitySpace::Sheet(0)), 1);
        assert_eq!(tab_item_index(EntitySpace::Sheet(4)), 5);
        assert_eq!(tab_scroll_target(0.0, 300.0, -160.0), -160.0);
        assert_eq!(tab_scroll_target(-200.0, 300.0, -160.0), -300.0);
        assert_eq!(tab_scroll_target(-300.0, 300.0, 160.0), -140.0);
        assert_eq!(tab_scroll_target(-20.0, 300.0, 160.0), 0.0);
        assert_eq!(tab_scroll_target(0.0, 0.0, -160.0), 0.0);
        assert_eq!(tab_scroll_target(0.0, -5.0, -160.0), 0.0);
    }

    /// P2-3 tab overflow: many sheet tabs must not become unreachable clipped children; the tab
    /// strip scrolls horizontally, switching to a far tab scrolls it into view, and the explicit
    /// ‹ / › scroll actions move and clamp the offset.
    #[gpui::test]
    async fn view_tab_strip_scrolls_many_sheet_tabs_so_active_and_plus_stay_reachable(cx: &mut TestAppContext) {
        let mut sheets_json = String::new();
        for i in 0..24 {
            if i > 0 {
                sheets_json.push(',');
            }
            sheets_json.push_str(&format!(
                r#"{{"id":"S{:02}","name":"VeryLongSheetName{:02}","paper":{{"width_um":420000,"height_um":297000}},"entities":[],"viewports":[]}}"#,
                i + 1,
                i + 1
            ));
        }
        let json = format!(
            r##"{{"schema":"scarpa.plan/1","name":"many","paper":{{"width_um":420000,"height_um":297000}},"layers":[{{"name":"0","color":"#1B222A","lineweight_mm":0.25,"linetype":"continuous","visible":true,"locked":false}}],"entities":[],"sheets":[{sheets_json}],"next_id":1}}"##
        );
        let model = PlanModel::from_json(&json).unwrap();
        let (shell, mut vcx) = open_test_shell_blank(cx).await;
        shell.update(&mut vcx, |s, cx| {
            s.plan = Arc::new(model);
            s.active_space = EntitySpace::Model;
            s.last_sheet = 0;
            s.selection.clear();
            s.camera_fitted = false;
            s.fit_camera();
            s.tab_scroll.scroll_to_item(0);
            s.refresh(cx);
        });
        vcx.run_until_parked();
        // With 24 long sheet tabs the strip overflows; switch to the far last sheet and render.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetSpace(EntitySpace::Sheet(23)), cx));
        vcx.run_until_parked();
        vcx.run_until_parked();
        assert_eq!(shell.read_with(&vcx, |s, _| s.active_space), EntitySpace::Sheet(23));
        let (max_x, offset_x) = shell.read_with(&vcx, |s, _| (s.tab_scroll.max_offset().x.as_f32(), s.tab_scroll.offset().x.as_f32()));
        assert!(max_x > 0.0, "24 long sheet tabs must overflow the view tab strip (max_x={max_x})");
        assert!(offset_x < 0.0, "switching to the last sheet must scroll the tab strip so the active tab is visible (offset={offset_x}, max={max_x})");
        assert!(shell.read_with(&vcx, |s, _| s.inbox.is_empty()), "rendering 24 tab buttons + overflow controls adds no errors");

        // Explicit scroll buttons/actions clamp at both ends.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::ScrollTabs(100000.0), cx));
        assert_eq!(shell.read_with(&vcx, |s, _| s.tab_scroll.offset().x.as_f32()), 0.0, "scroll left clamps at the start");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::ScrollTabs(-100000.0), cx));
        let at_end = shell.read_with(&vcx, |s, _| s.tab_scroll.offset().x.as_f32());
        assert!((at_end + max_x).abs() < 0.5, "scroll right clamps at max offset: {at_end} vs -{max_x}");
        // Switching back to Model returns the strip to the first tab.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetViewMode(ViewMode::Model), cx));
        vcx.run_until_parked();
        vcx.run_until_parked();
        let model_offset = shell.read_with(&vcx, |s, _| s.tab_scroll.offset().x.as_f32());
        assert!(model_offset > -0.5, "active Model tab is scrolled back into view (offset={model_offset})");
    }

    /// Schema-9 plans opened through the schema-10 core keep their 271 model entities and the
    /// default layout1/vp1 full-page 1:1 sheet; Model tab display and Layout1 composition match.
    #[gpui::test]
    async fn migrated_schema9_example_keeps_model_display_and_default_layout_tab(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell(cx, Some(example_plan())).await;
        let m = shell.read_with(&vcx, |s, _| {
            (
                s.plan.entities.len(),
                s.plan.sheets.len(),
                s.plan.sheets.first().map(|sh| (sh.id.clone(), sh.name.clone(), sh.entities.len(), sh.viewports.len())),
                s.plan.sheets.first().and_then(|sh| {
                    sh.viewports.first().map(|v| {
                        (v.id.clone(), v.center, v.width, v.height, v.model_center, v.scale_denominator, v.rotation_deg, v.locked)
                    })
                }),
                s.active_space,
                s.view_scale_label(),
                s.inbox.len(),
                s.plan.proposed_count(),
                s.report.confirmed,
            )
        });
        assert_eq!(m.0, 271, "migrated model entities unchanged");
        assert_eq!(m.1, 1, "default sheet synthesised/migrated");
        assert_eq!(m.2, Some(("layout1".to_string(), "Layout1".to_string(), 0, 1)));
        assert_eq!(
            m.3,
            Some(("vp1".to_string(), Pt::new(210.0, 148.5), 420.0, 297.0, Pt::new(210.0, 148.5), 1, 0.0, false)),
            "default full-page 1:1 viewport at the page centre"
        );
        assert_eq!(m.4, EntitySpace::Model);
        assert_eq!(m.5, "1:1");
        assert_eq!(m.6, 0, "no inbox errors opening a schema-9 plan");
        assert_eq!(m.7, 0);
        assert_eq!(m.8, 271, "report counts unchanged (migrated plan)");
        let identity_ok = shell.read_with(&vcx, |s, _| {
            let vp = &s.plan.sheets[0].viewports[0];
            s.plan.entities.iter().all(|e| {
                let t = vp.transform_entity(e);
                let a = flatten_entity(e);
                let b = flatten_entity(&t);
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(p, q)| p.distance(*q) < 1e-6)
            })
        });
        assert!(identity_ok, "1:1 full-page viewport maps every migrated model entity identically");
        // Default Layout1 tab composes the same drawing on the white page with View 1:1.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetSpace(EntitySpace::Sheet(0)), cx));
        vcx.run_until_parked();
        let on_sheet = shell.read_with(&vcx, |s, _| (s.active_space, s.view_scale_label(), s.view_mode(), s.camera.center, s.inbox.len(), s.plan.sheets[0].entities.len()));
        assert_eq!(on_sheet.0, EntitySpace::Sheet(0));
        assert_eq!(on_sheet.1, "1:1");
        assert_eq!(on_sheet.2, ViewMode::Paper);
        assert!((on_sheet.3.x - 210.0).abs() < 1e-6 && (on_sheet.3.y - 148.5).abs() < 1e-6, "Layout1 fits the A3 page");
        assert_eq!(on_sheet.4, 0, "composing 271 model entities through vp1 renders without errors");
        assert_eq!(on_sheet.5, 0, "migrated default sheet has no paper entities");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SetViewMode(ViewMode::Model), cx));
        assert_eq!(shell.read_with(&vcx, |s, _| (s.active_space, s.view_scale_label(), s.plan.entities.len())), (EntitySpace::Model, "1:1".to_string(), 271));
    }

    /// Committed display fixture exercising the ellipse, spline and bulged-polyline paths
    /// end-to-end in the shell (the six architect studies contain none of these kinds).
    #[gpui::test]
    async fn curves_fixture_exercises_ellipse_spline_and_bulge_paths(cx: &mut TestAppContext) {
        let fixture = curves_fixture();
        assert!(fixture.is_file(), "missing fixture {}", fixture.display());
        let (shell, mut vcx) = open_test_shell(cx, Some(fixture)).await;
        let summary = shell.read_with(&vcx, |s, _| {
            let mut bulged = 0usize;
            let mut ellipse_full = 0usize;
            let mut ellipse_partial = 0usize;
            let mut spline_open = 0usize;
            let mut spline_closed = 0usize;
            for e in &s.plan.entities {
                match &e.shape {
                    Shape::Polyline { bulges_mdeg, .. } if bulges_mdeg.iter().any(|b| *b != 0) => bulged += 1,
                    Shape::Ellipse { sweep_deg, .. } if (*sweep_deg - 360.0).abs() < 1e-6 => ellipse_full += 1,
                    Shape::Ellipse { .. } => ellipse_partial += 1,
                    Shape::Spline { closed: true, .. } => spline_closed += 1,
                    Shape::Spline { closed: false, .. } => spline_open += 1,
                    _ => {}
                }
            }
            (s.plan.entities.len(), bulged, ellipse_full, ellipse_partial, spline_open, spline_closed, s.inbox.is_empty())
        });
        assert_eq!(summary, (12, 2, 1, 1, 1, 1, true), "fixture must carry bulged polylines, full/partial ellipses, open/closed splines, no errors");

        // Every curve kind is pickable through the adaptive flattening (hit test near sampled points).
        let hits = shell.read_with(&vcx, |s, _| {
            let mut out = Vec::new();
            for e in &s.plan.entities {
                if matches!(e.shape, Shape::Ellipse { .. } | Shape::Spline { .. }) || matches!(&e.shape, Shape::Polyline { bulges_mdeg, .. } if bulges_mdeg.iter().any(|b| *b != 0)) {
                    let pts = flatten_entity(e);
                    let mid = pts[pts.len() / 2];
                    let hit = s.plan.hit_test(mid, 0.05).map(|id| id.to_string());
                    out.push((e.id.clone(), hit));
                }
            }
            out
        });
        assert_eq!(hits.len(), 6, "two bulged polylines + two ellipses + two splines");
        for (id, hit) in &hits {
            assert_eq!(hit.as_deref(), Some(id.as_str()), "sampled point of {id} should hit exactly that curve");
        }

        // Typed selection reaches the curve kinds; adaptive viewport flatten runs through the paint path.
        type_line(&mut vcx, "SELECT kind:ellipse");
        assert_eq!(shell.read_with(&vcx, |s, _| s.selection.len()), 2);
        type_line(&mut vcx, "SELECT kind:spline");
        assert_eq!(shell.read_with(&vcx, |s, _| s.selection.len()), 2);
        let zoom_before = shell.read_with(&vcx, |s, _| s.camera.px_per_mm);
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::ZoomIn, cx));
        // Force a few more frames at deeper zoom so display_tol drives denser flattening.
        for _ in 0..3 {
            shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::ZoomIn, cx));
            vcx.run_until_parked();
        }
        assert!(shell.read_with(&vcx, |s, _| s.camera.px_per_mm) > zoom_before * 2.0);
        assert!(shell.read_with(&vcx, |s, _| s.inbox.is_empty()), "rendering curves at higher zoom produces no errors");
    }

    // --------------------------------------- review-004 regression tests ----

    /// Start-state contract (updated from the old implicit-blank fallback): a failed startup
    /// OPEN stays in Start with a typed OPEN Error row and no working copy/file. An explicit
    /// NEW then creates the blank A3 starter and SAVE safely replaces an existing destination.
    #[gpui::test]
    async fn startup_open_failure_falls_back_to_valid_blank_and_save_is_safe(cx: &mut TestAppContext) {
        let tmp = test_tmp("startup-fallback");
        let missing = tmp.join("missing.scarpa");
        let malformed = tmp.join("malformed.scarpa");
        fs::write(&malformed, b"this is not a .scarpa plan").unwrap();
        for (tag, bad) in [("missing", missing), ("malformed", malformed)] {
            let (shell, mut vcx) = open_test_shell(cx, Some(bad.clone())).await;
            let state = shell.read_with(&vcx, |s, _| {
                (
                    s.home,
                    s.plan.entities.len(),
                    s.doc_path.clone(),
                    s.dirty,
                    s.working_bytes.clone(),
                    s.clean_bytes.clone(),
                    s.work_plan.clone(),
                    s.inbox.iter().map(|e| (e.source.clone(), e.severity, e.status.clone(), e.message.clone())).collect::<Vec<_>>(),
                )
            });
            assert!(state.0, "{tag}: failed startup OPEN stays in Start/Home state");
            assert_eq!(state.1, 0, "{tag}: no plan entities loaded");
            assert_eq!(state.2, None, "{tag}: no doc_path");
            assert!(!state.3, "{tag}: Start state is not dirty");
            assert!(state.4.is_empty() && state.5.is_empty(), "{tag}: no plan buffer bytes in Start");
            assert!(!state.6.exists(), "{tag}: no working-copy temp file created in Start");
            let open_rows: Vec<_> = state.7.iter().filter(|(src, ..)| src == "OPEN").collect();
            assert!(!open_rows.is_empty(), "{tag}: startup OPEN error stays in Inbox: {:?}", state.7);
            assert_eq!(open_rows[0].1, Severity::Error);
            assert!(open_rows[0].3.contains(bad.file_name().unwrap().to_str().unwrap()) || open_rows[0].3.contains("file not found") || open_rows[0].3.contains("export") || open_rows[0].3.contains("parse") || open_rows[0].3.contains("invalid"), "{tag}: {:?}", open_rows[0]);

            // Plan/Save commands are refused typed in Start; destination stays untouched.
            let dest = tmp.join(format!("dest-{tag}.scarpa"));
            fs::write(&dest, b"EXISTING-NON-SCARPA-JUNK").unwrap();
            type_line(&mut vcx, &format!("SAVE {}", dest.display()));
            assert_eq!(fs::read(&dest).unwrap(), b"EXISTING-NON-SCARPA-JUNK", "{tag}: refused SAVE in Start writes nothing");
            let last = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap_or_default());
            assert!(last.1.contains("no plan open") && last.1.contains("NEW") && last.1.contains("OPEN") && last.1.contains("example"), "{last:?}");
            assert!(shell.read_with(&vcx, |s, _| s.home), "{tag}: remains in Start");

            // Explicit NEW creates the blank A3 starter; SAVE replaces junk with valid SCMB bytes.
            type_line(&mut vcx, "NEW");
            let blank_bytes = shell.read_with(&vcx, |s, _| (s.home, s.working_bytes.clone(), s.plan.entities.len(), s.plan.layers.len()));
            assert!(!blank_bytes.0, "NEW leaves Start state");
            assert_eq!((blank_bytes.2, blank_bytes.3), (0, 1), "NEW creates blank plan with layer 0");
            assert!(blank_bytes.1.len() > 4 && &blank_bytes.1[..4] == b"SCMB");
            type_line(&mut vcx, &format!("SAVE {}", dest.display()));
            let saved = fs::read(&dest).unwrap();
            assert_eq!(saved, blank_bytes.1, "{tag}: SAVE writes the validated blank plan");
            let mut core = CoreClient::new(locate_core().unwrap());
            core.load_catalog().unwrap();
            let exported = core.export_plan_text(&dest).expect("saved blank plan validates via export-json");
            let model = PlanModel::from_json(&exported).unwrap();
            assert_eq!(model.entities.len(), 0);
            assert!(!shell.read_with(&vcx, |s, _| s.dirty), "{tag}: SAVE clears dirty");
            assert_eq!(shell.read_with(&vcx, |s, _| s.doc_path.clone()), Some(dest));
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    /// P1-4 guard: save_to refuses empty or invalid working bytes and never touches an
    /// existing destination; a valid retry still succeeds.
    #[gpui::test]
    async fn save_to_refuses_empty_or_invalid_working_plan_and_preserves_destination(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell_blank(cx).await;
        let tmp = test_tmp("save-guard");
        let dest = tmp.join("existing.scarpa");
        fs::write(&dest, b"KEEP-THIS-DESTINATION-INTACT").unwrap();
        let (orig_bytes, orig_clean) = shell.read_with(&vcx, |s, _| (s.working_bytes.clone(), s.clean_bytes.clone()));
        assert!(orig_bytes.len() > 4 && &orig_bytes[..4] == b"SCMB");

        // Case 1: empty working bytes (unbacked shell) must be refused, writing nothing.
        shell.update(&mut vcx, |s, _| {
            s.working_bytes.clear();
            s.clean_bytes.clear();
            s.dirty = false;
            s.doc_path = None;
        });
        shell.update(&mut vcx, |s, cx| s.save_to(&dest, cx));
        assert_eq!(fs::read(&dest).unwrap(), b"KEEP-THIS-DESTINATION-INTACT", "empty working plan must not truncate destination");
        let (src, msg) = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap());
        assert_eq!(src, "SAVE");
        assert!(msg.contains("no valid working plan"), "{msg}");
        assert_eq!(shell.read_with(&vcx, |s, _| (s.doc_path.clone(), s.dirty)), (None, false));

        // Case 2: bytes with the SCMB magic but invalid contents must fail validation before write.
        shell.update(&mut vcx, |s, _| {
            s.working_bytes = b"SCMB-not-a-real-encoded-plan".to_vec();
            s.clean_bytes = s.working_bytes.clone();
            s.dirty = false;
            s.doc_path = None;
        });
        shell.update(&mut vcx, |s, cx| s.save_to(&dest, cx));
        assert_eq!(fs::read(&dest).unwrap(), b"KEEP-THIS-DESTINATION-INTACT", "invalid working plan must not replace destination");
        let (src, msg) = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap());
        assert_eq!(src, "SAVE");
        assert!(msg.contains("failed validation"), "{msg}");
        let lingering: Vec<String> = fs::read_dir(shell.read_with(&vcx, |s, _| s.core.work_dir.clone()))
            .map(|rd| rd.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with("save-validate-")).collect())
            .unwrap_or_default();
        assert!(lingering.is_empty(), "save validation candidate must be cleaned up: {lingering:?}");
        assert!(lingering_temps(&tmp).is_empty());

        // Case 3: restore the valid working plan; SAVE now atomically replaces the destination.
        shell.update(&mut vcx, |s, _| {
            s.working_bytes = orig_bytes.clone();
            s.clean_bytes = orig_clean.clone();
            s.dirty = false;
            s.doc_path = None;
        });
        shell.update(&mut vcx, |s, cx| s.save_to(&dest, cx));
        let saved = fs::read(&dest).unwrap();
        assert_eq!(saved, orig_bytes);
        assert!(saved.len() > 4 && &saved[..4] == b"SCMB");
        assert_eq!(shell.read_with(&vcx, |s, _| (s.doc_path.clone(), s.dirty)), (Some(dest.clone()), false));
        let mut core = CoreClient::new(locate_core().unwrap());
        core.load_catalog().unwrap();
        assert!(core.export_plan_text(&dest).is_ok(), "saved file validates");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// P2-1: while the unsaved-changes strip is pending, every non-confirm control and
    /// shortcut is blocked; only Cancel/Discard/Save-then-continue/Y/N/Esc work.
    #[gpui::test]
    async fn pending_confirm_blocks_ui_actions_shortcuts_and_stray_commands(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell_blank(cx).await;
        let tmp = test_tmp("pending-block");
        let mine = tmp.join("mine.scarpa");
        type_line(&mut vcx, "CIRCLE 100,100 20"); // e1
        type_line(&mut vcx, &format!("SAVE {}", mine.display())); // clean, doc_path deeply under tmp
        type_line(&mut vcx, "CIRCLE 200,100 20"); // e2, dirty
        shell.update(&mut vcx, |s, cx| {
            s.report_error("test", "simulated failure on e1", vec![]);
            s.refresh(cx);
        });
        type_line(&mut vcx, "NEW");
        assert!(shell.read_with(&vcx, |s, _| matches!(s.pending_confirm.as_ref().map(|p| &p.action), Some(PendingAction::New))));

        let snapshot = |shell: &Entity<Shell>, vcx: &VisualTestContext| -> Vec<String> {
            shell.read_with(vcx, |s, _| {
                vec![
                    format!("entities={}", s.plan.entities.len()),
                    format!("sheets={}", s.plan.sheets.len()),
                    format!("layers={}", s.plan.layers.len()),
                    format!("dirty={}", s.dirty),
                    format!("undo={}", s.undo_stack.len()),
                    format!("redo={}", s.redo_stack.len()),
                    format!("selection={:?}", s.selection),
                    format!("theme={:?}", s.theme.mode),
                    format!("tab={:?}", s.ribbon_tab),
                    format!("toggles={}{}{}{}{}{}{}{}{}{}{}", s.show_grid, s.snap, s.ortho, s.polar, s.osnap, s.otrack, s.dyn_input, s.lineweights, s.sel_cycle, s.isolate_proposed, s.clean_screen),
                    format!("space={:?}", s.active_space),
                    format!("prefs={}", s.preferences_open),
                    format!("settings={:?}", s.settings),
                    format!("palettes={}{}{}{}", s.open_properties, s.open_layers, s.open_proposals, s.open_inbox),
                    format!("popups={}{}", s.history_open, s.register_popup),
                    format!("inbox={}", s.inbox.len()),
                    format!("camera={:?}", s.camera),
                    format!("working={:?}", s.working_bytes),
                    format!("doc={:?}", s.doc_path),
                    format!("layer={}", s.current_layer),
                    format!("tool={}", s.active_tool.is_some()),
                    format!("kb_focus={:?}", s.kb_focus),
                    format!("pending={:?}", s.pending_confirm.as_ref().map(|p| p.action.clone())),
                ]
            })
        };
        let before = snapshot(&shell, &vcx);
        let before_bytes = shell.read_with(&vcx, |s, _| s.working_bytes.clone());

        // Every QAT/ribbon/palette/tool action is blocked through on_ui (the click funnel).
        let blocked = vec![
            UiAction::Toggle(ToggleKind::Grid),
            UiAction::Toggle(ToggleKind::Ortho),
            UiAction::Toggle(ToggleKind::Osnap),
            UiAction::Toggle(ToggleKind::Isolate),
            UiAction::PolarStep(90.0),
            UiAction::ThemeToggle,
            UiAction::SetTab(RibbonTab::View),
            UiAction::SetViewMode(ViewMode::Paper),
            UiAction::SetSpace(EntitySpace::Sheet(0)),
            UiAction::NewSheet,
            UiAction::ScrollTabs(-120.0),
            UiAction::TogglePreferences,
            UiAction::PrefSetTheme(ThemeMode::Light),
            UiAction::PrefDownload("qwen3-asr-0.6b".into()),
            UiAction::Undo,
            UiAction::Redo,
            UiAction::Palette(PaletteKind::Properties),
            UiAction::Palette(PaletteKind::Layers),
            UiAction::Palette(PaletteKind::Proposals),
            UiAction::Palette(PaletteKind::Inbox),
            UiAction::SelectEntity("e1".into()),
            UiAction::ZoomEntity("e2".into()),
            UiAction::InboxFilter(InboxFilter::Errors),
            UiAction::InboxRow(1),
            UiAction::InboxAck(1),
            UiAction::InboxClear,
            UiAction::ZoomIn,
            UiAction::ZoomOut,
            UiAction::ZoomExtents,
            UiAction::CleanToggle,
            UiAction::CopyRegister,
            UiAction::HistoryToggle,
            UiAction::RegisterToggle,
            UiAction::RunCmd("LINE"),
            UiAction::RunCmd("MOVE"),
            UiAction::RunCmd("ERASE"),
            UiAction::RunCmd("LAYER"),
            UiAction::AcceptAll,
            UiAction::LayerCurrent("0".into()),
            UiAction::LayerToggleVisible("0".into()),
            UiAction::LayerToggleLocked("0".into()),
            UiAction::Plot,
            UiAction::Save,
            UiAction::CyclePick("e1".into()),
        ];
        for action in blocked {
            shell.update(&mut vcx, |s, cx| s.on_ui(action, cx));
        }
        assert_eq!(snapshot(&shell, &vcx), before, "blocked on_ui actions must not change any state");

        // Keyboard shortcuts (F-keys and Ctrl combos) are blocked as well.
        for keys in ["f8", "f7", "f9", "f10", "f3", "f11", "f12", "f1", "f2", "ctrl-z", "ctrl-e", "ctrl-0", "ctrl-p", "ctrl-n"] {
            vcx.simulate_keystrokes(keys);
            vcx.run_until_parked();
        }
        assert_eq!(snapshot(&shell, &vcx), before, "shortcuts must not change state while prompt is open");
        assert!(!tmp.join("mine-plot.svg").exists(), "Ctrl+P must not plot while prompt is open");

        // Stray typed commands (not Y/N/Esc/Enter/SAVE) are refused and change nothing.
        for line in ["UNDO", "CIRCLE 1,1 1", "GRID OFF", "THEME LIGHT", "LAYER OFF walls", "OPEN x.scarpa", "HELP", "SHEET NEW blocked", "SHEET USE layout1", "VPORT LIST", "PREFERENCES", "PREF"] {
            type_line(&mut vcx, line);
        }
        assert_eq!(snapshot(&shell, &vcx), before, "typed commands must not change state while prompt is open");
        assert!(echo_tail(&shell, &vcx).contains("Unsaved changes"), "{}", echo_tail(&shell, &vcx));

        // Cancel is an allowed confirm control; state stays exactly as before.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::CancelPending, cx));
        let after_cancel = shell.read_with(&vcx, |s, _| (s.pending_confirm.is_none(), s.plan.entities.len(), s.dirty, s.undo_stack.len(), s.kb_focus.clone(), s.inbox.len(), s.working_bytes.clone()));
        assert_eq!(after_cancel, (true, 2, true, 2, None, 1, before_bytes), "CancelPending clears the prompt and keeps the plan");

        // Confirm controls still work: new prompt, then discard via the confirm action.
        type_line(&mut vcx, "NEW");
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_some()));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::ConfirmDiscard, cx));
        let after_discard = shell.read_with(&vcx, |s, _| (s.pending_confirm.is_some(), s.plan.entities.len(), s.undo_stack.len(), s.kb_focus.clone()));
        assert_eq!(after_discard, (false, 0, 0, None), "confirmed discard creates the blank plan, clears undo and resets focus");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// P2-2: "Save, then continue" with no doc path opens Save As; a chosen path saves
    /// and immediately continues the pending action; cancelling Save As keeps the strip.
    #[gpui::test]
    async fn save_then_continue_without_doc_path_uses_save_as_and_continues(cx: &mut TestAppContext) {
        let (shell, mut vcx) = open_test_shell_blank(cx).await;
        let tmp = test_tmp("save-as-continue");
        type_line(&mut vcx, "CIRCLE 100,100 20"); // dirty, doc_path None, 1 entity
        assert_eq!(count(&shell, &vcx), 1);
        assert!(shell.read_with(&vcx, |s, _| s.dirty && s.doc_path.is_none()));

        // Button path: SaveThenPending without a doc path -> Save As -> save -> continue NEW.
        type_line(&mut vcx, "NEW");
        assert!(shell.read_with(&vcx, |s, _| matches!(s.pending_confirm.as_ref().map(|p| &p.action), Some(PendingAction::New))));
        let focus_ids = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(focus_ids.iter().any(|id| id == "confirm-save"), "Save As, then continue must be a confirm control: {focus_ids:?}");
        let save_path = tmp.join("from dialog.scarpa");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SaveThenPending, cx));
        let sp = save_path.clone();
        vcx.simulate_new_path_selection(move |_dir| Some(sp.clone()));
        vcx.run_until_parked();
        vcx.run_until_parked();
        let saved = fs::read(&save_path).expect("Save As wrote the pending plan");
        assert!(saved.len() > 4 && &saved[..4] == b"SCMB");
        let mut core = CoreClient::new(locate_core().unwrap());
        core.load_catalog().unwrap();
        let model = PlanModel::from_json(&core.export_plan_text(&save_path).unwrap()).unwrap();
        assert_eq!(model.entities.len(), 1, "saved copy holds the circle before NEW");
        let after = shell.read_with(&vcx, |s, _| (s.pending_confirm.is_some(), s.plan.entities.len(), s.doc_path.clone(), s.dirty, s.undo_stack.len(), s.kb_focus.clone()));
        assert_eq!(after, (false, 0, None, false, 0, None), "Save As success continued the pending NEW and reset focus");

        // Typed SAVE without a doc path while pending behaves the same way.
        type_line(&mut vcx, "CIRCLE 120,120 25");
        assert_eq!(count(&shell, &vcx), 1);
        type_line(&mut vcx, "NEW");
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_some()));
        let save_path2 = tmp.join("typed save.scarpa");
        vcx.simulate_input("SAVE");
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        let sp2 = save_path2.clone();
        vcx.simulate_new_path_selection(move |_dir| Some(sp2.clone()));
        vcx.run_until_parked();
        vcx.run_until_parked();
        let saved2 = fs::read(&save_path2).expect("typed SAVE chose a path and wrote the plan");
        assert!(saved2.len() > 4 && &saved2[..4] == b"SCMB");
        let model2 = PlanModel::from_json(&core.export_plan_text(&save_path2).unwrap()).unwrap();
        assert_eq!(model2.entities.len(), 1);
        let after2 = shell.read_with(&vcx, |s, _| (s.pending_confirm.is_some(), s.plan.entities.len(), s.doc_path.clone(), s.dirty));
        assert_eq!(after2, (false, 0, None, false), "typed SAVE continued the pending NEW");

        // Ctrl+S with an existing doc path while pending = Save, then continue (synchronous).
        type_line(&mut vcx, "CIRCLE 160,160 20");
        let ctrl_path = tmp.join("ctrl-s.scarpa");
        type_line(&mut vcx, &format!("SAVE {}", ctrl_path.display()));
        type_line(&mut vcx, "CIRCLE 180,160 20");
        assert_eq!(count(&shell, &vcx), 2);
        type_line(&mut vcx, "NEW");
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_some()));
        vcx.simulate_keystrokes("ctrl-s");
        vcx.run_until_parked();
        let ctrl_model = PlanModel::from_json(&core.export_plan_text(&ctrl_path).unwrap()).unwrap();
        assert_eq!(ctrl_model.entities.len(), 2, "Ctrl+S saved both circles before continuing");
        assert_eq!(shell.read_with(&vcx, |s, _| (s.pending_confirm.is_some(), s.plan.entities.len(), s.dirty)), (false, 0, false));

        // Cancelling Save As leaves the strip pending and the document intact (no stale UI).
        type_line(&mut vcx, "CIRCLE 140,140 20");
        assert_eq!(count(&shell, &vcx), 1);
        type_line(&mut vcx, "NEW");
        let before_cancel = snapshot_pending_state(&shell, &vcx);
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::SaveThenPending, cx));
        vcx.simulate_new_path_selection(|_dir| None);
        vcx.run_until_parked();
        vcx.run_until_parked();
        assert_eq!(snapshot_pending_state(&shell, &vcx), before_cancel, "cancelled Save As must keep the pending prompt and plan intact");
        assert!(shell.read_with(&vcx, |s, _| matches!(s.pending_confirm.as_ref().map(|p| &p.action), Some(PendingAction::New))));
        let prompt = shell.read_with(&vcx, |s, app| s.command.read(app).prompt.clone());
        assert!(prompt.contains("Unsaved changes"), "prompt remains truthful after cancelled Save As: {prompt}");
        type_line(&mut vcx, "N");
        assert!(shell.read_with(&vcx, |s, _| s.pending_confirm.is_none() && s.plan.entities.len() == 1 && s.dirty));
        let _ = fs::remove_dir_all(&tmp);
    }

    // ------------------------------------------------------- preferences tests ----

    static SPEECH_ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvGuard {
        key: &'static str,
        old: Option<String>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let old = std::env::var(key).ok();
            unsafe { std::env::set_var(key, value) };
            Self { key, old }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.old {
                Some(v) => unsafe { std::env::set_var(self.key, v) },
                None => unsafe { std::env::remove_var(self.key) },
            }
        }
    }

    #[cfg(windows)]
    fn fake_speech_script(dir: &Path) -> String {
        let d = dir.display().to_string();
        format!(
            concat!(
                "@echo off\r\n",
                "if \"%1\"==\"models\" if \"%2\"==\"list\" goto list\r\n",
                "if \"%1\"==\"models\" if \"%2\"==\"status\" goto status\r\n",
                "if \"%1\"==\"models\" if \"%2\"==\"download\" goto download\r\n",
                "if \"%1\"==\"models\" if \"%2\"==\"cancel\" goto cancel\r\n",
                "if \"%1\"==\"models\" if \"%2\"==\"remove\" goto remove\r\n",
                "if \"%1\"==\"models\" if \"%2\"==\"set-active\" goto setactive\r\n",
                "if \"%1\"==\"info\" goto info\r\n",
                "echo scarpa-speech: unsupported command %* 1>&2\r\n",
                "exit /b 2\r\n",
                ":list\r\n",
                "if exist \"{d}\\removed.flag\" goto list_removed\r\n",
                "if exist \"{d}\\installed.flag\" goto list_installed\r\n",
                "if exist \"{d}\\active.flag\" goto list_active\r\n",
                "type \"{d}\\list.json\"\r\n",
                "exit /b 0\r\n",
                ":list_active\r\n",
                "type \"{d}\\list-active.json\"\r\n",
                "exit /b 0\r\n",
                ":list_installed\r\n",
                "type \"{d}\\list-installed.json\"\r\n",
                "exit /b 0\r\n",
                ":list_removed\r\n",
                "type \"{d}\\list-removed.json\"\r\n",
                "exit /b 0\r\n",
                ":status\r\n",
                "type \"{d}\\status.json\"\r\n",
                "exit /b 0\r\n",
                ":info\r\n",
                "type \"{d}\\info.txt\"\r\n",
                "exit /b 0\r\n",
                ":setactive\r\n",
                "echo %3> \"{d}\\set-active.id\"\r\n",
                "echo x> \"{d}\\active.flag\"\r\n",
                "exit /b 0\r\n",
                ":remove\r\n",
                "echo %3> \"{d}\\remove.id\"\r\n",
                "echo x> \"{d}\\removed.flag\"\r\n",
                "exit /b 0\r\n",
                ":cancel\r\n",
                "echo %3> \"{d}\\cancel.id\"\r\n",
                "exit /b 0\r\n",
                ":download\r\n",
                "echo %3> \"{d}\\download.id\"\r\n",
                "type \"{d}\\progress.jsonl\"\r\n",
                "if exist \"{d}\\slow.flag\" goto slow\r\n",
                "echo x> \"{d}\\installed.flag\"\r\n",
                "exit /b 0\r\n",
                ":slow\r\n",
                "ping -n 4 127.0.0.1 >nul\r\n",
                "exit /b 0\r\n"
            ),
            d = d
        )
    }

    #[cfg(not(windows))]
    fn fake_speech_script(dir: &Path) -> String {
        // POSIX sh mock: speech_command executes Unix scripts directly via their shebang.
        let d = format!("'{}'", dir.to_string_lossy().replace('\'', "'\\''"));
        format!(
            r#"#!/bin/sh
if [ "$1" = "models" ]; then
  case "$2" in
    list)
      if [ -f {d}/removed.flag ]; then cat {d}/list-removed.json; exit 0; fi
      if [ -f {d}/installed.flag ]; then cat {d}/list-installed.json; exit 0; fi
      if [ -f {d}/active.flag ]; then cat {d}/list-active.json; exit 0; fi
      cat {d}/list.json; exit 0;;
    status) cat {d}/status.json; exit 0;;
    set-active) printf '%s\n' "$3" > {d}/set-active.id; printf 'x\n' > {d}/active.flag; exit 0;;
    remove) printf '%s\n' "$3" > {d}/remove.id; printf 'x\n' > {d}/removed.flag; exit 0;;
    cancel) printf '%s\n' "$3" > {d}/cancel.id; exit 0;;
    download)
      printf '%s\n' "$3" > {d}/download.id
      cat {d}/progress.jsonl
      if [ -f {d}/slow.flag ]; then exec sleep 3; fi
      printf 'x\n' > {d}/installed.flag
      exit 0;;
    *) printf '%s\n' "scarpa-speech: unsupported command $*" >&2; exit 2;;
  esac
fi
if [ "$1" = "info" ]; then cat {d}/info.txt; exit 0; fi
printf '%s\n' "scarpa-speech: unsupported command $*" >&2
exit 2
"#
        )
    }

    struct FakeSpeech {
        dir: PathBuf,
        exe: PathBuf,
    }

    impl FakeSpeech {
        fn new(tag: &str) -> Self {
            let dir = test_tmp(tag);
            #[cfg(windows)]
            let exe = dir.join("scarpa-speech.cmd");
            #[cfg(not(windows))]
            let exe = dir.join("scarpa-speech");
            let script = fake_speech_script(&dir);
            fs::write(&exe, script.as_bytes()).unwrap();
            #[cfg(not(windows))]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut perms = fs::metadata(&exe).unwrap().permissions();
                perms.set_mode(0o755);
                fs::set_permissions(&exe, perms).unwrap();
            }
            fs::write(dir.join("info.txt"), r#"{"tts_engine":"Windows SAPI","voices":[{"name":"Microsoft Zira"}]}"#).unwrap();
            fs::write(dir.join("status.json"), r#"{"installed_bytes":1199000000,"total_bytes":1199001000}"#).unwrap();
            fs::write(
                dir.join("progress.jsonl"),
                "{\"downloaded_bytes\":250,\"total_bytes\":1000,\"stage\":\"downloading\"}\n{\"downloaded_bytes\":750,\"total_bytes\":1000,\"stage\":\"downloading\"}\n",
            )
            .unwrap();
            Self { dir, exe }
        }

        fn write(&self, name: &str, text: &str) {
            fs::write(self.dir.join(name), text.as_bytes()).unwrap();
        }

        fn flag(&self, name: &str) {
            fs::write(self.dir.join(name), b"1").unwrap();
        }

        fn clear_flag(&self, name: &str) {
            let _ = fs::remove_file(self.dir.join(name));
        }

        fn marker(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.dir.join(name)).ok().map(|s| s.trim().to_string())
        }
    }

    fn catalog_json(active_id: &str, qwen_installed: bool, include_whisper: bool) -> Value {
        let mut arr = vec![
            json!({"id":"parakeet-unified-en-0.6b","name":"Parakeet Unified English 0.6B","engine":"transcribe.cpp GGUF","languages":["en"],"size_bytes":733000000u64,"streaming":true,"punctuation":true,"licence":"MIT / Apache-2.0","installed":true,"active":active_id=="parakeet-unified-en-0.6b","path":"C:/models/parakeet.gguf","url":"https://example.invalid/parakeet"}),
        ];
        if include_whisper {
            arr.push(json!({"id":"whisper-small","name":"Whisper Small","engine":"whisper.cpp","languages":["en","zh","fr"],"size_bytes":466000000u64,"streaming":false,"punctuation":true,"licence":"MIT","installed":true,"active":active_id=="whisper-small","path":"C:/models/whisper-small.bin"}));
        }
        arr.push(json!({"id":"qwen3-asr-0.6b","name":"Qwen3 ASR 0.6B","engine":"transcribe.cpp GGUF","languages":["zh","en","ja"],"size_bytes":1000u64,"streaming":false,"punctuation":true,"licence":"Apache-2.0","installed":qwen_installed,"active":false,"path": if qwen_installed { json!("C:/models/qwen3.gguf") } else { Value::Null }}));
        Value::Array(arr)
    }

    fn wait_for_download<F: Fn(&Shell) -> bool>(shell: &Entity<Shell>, vcx: &mut VisualTestContext, want: F) -> bool {
        // Foreground jobs poll every 60 ms on the simulated clock; cancel workers also include a
        // real 600 ms grace period before the fallback kill, so allow ~5 s of wall time.
        for _ in 0..500 {
            vcx.cx.executor().advance_clock(Duration::from_millis(70));
            vcx.run_until_parked();
            if shell.read_with(vcx, |s, _| want(s)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        shell.read_with(vcx, |s, _| want(s))
    }

    /// Opening/closing/focus/Esc + missing settings fallback + theme persistence + honest
    /// missing scarpa-speech state (no fake catalog or download).
    #[gpui::test]
    async fn preferences_open_close_focus_esc_theme_persists_and_missing_speech_is_honest(cx: &mut TestAppContext) {
        let _lock = SPEECH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = test_tmp("prefs-missing");
        let missing_exe = tmp.join("not-built").join(crate::platform::current_exe_file_name("scarpa-speech"));
        let _env = EnvGuard::set("SCARPA_SPEECH_EXE", &missing_exe.to_string_lossy());
        let settings_path = tmp.join("settings.json");
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;

        let missing = shell.read_with(&vcx, |s, _| (s.inbox.len(), s.inbox.first().map(|e| (e.source.clone(), e.severity, e.status.clone(), e.message.clone())), s.settings_path.clone(), s.settings.theme, s.theme.mode));
        assert_eq!(missing.0, 1, "missing settings falls back with one typed Inbox row");
        let (src, sev, status, msg) = missing.1.expect("SETTINGS row");
        assert_eq!(src, "SETTINGS");
        assert_eq!(sev, Severity::Warning);
        assert!(status == "skipped" || msg.contains("skipped"), "{status} {msg}");
        assert!(msg.contains("settings file not found") && msg.contains("using defaults"), "{msg}");
        assert_eq!(missing.2, settings_path);
        assert_eq!(missing.3, ThemeMode::Dark);
        assert_eq!(missing.4, ThemeMode::Dark);

        // Command opens Preferences; missing scarpa-speech is a clear message, no fake models.
        type_line(&mut vcx, "PREFERENCES");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.preferences_open));
        let speech = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Missing { message } => Some(message.clone()),
            _ => None,
        });
        let speech_msg = speech.expect("speech should be Missing");
        assert!(speech_msg.contains("not found") || speech_msg.contains("not built"), "{speech_msg}");
        assert!(speech_msg.contains("scarpa-speech"), "{speech_msg}");
        assert!(shell.read_with(&vcx, |s, _| s.downloads.is_empty()), "no fake download job");
        let focus_ids = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert_eq!(focus_ids.first().map(String::as_str), Some("pref-close"));
        for want in ["pref-theme-dark", "pref-theme-light", "pref-refresh", "pref-language-auto", "pref-cleanup-polished", "pref-vocab-edit", "pref-speaking", "pref-open-folder", "pref-copy-path", "command-line"] {
            assert!(focus_ids.iter().any(|id| id == want), "focus order missing {want}: {focus_ids:?}");
        }
        assert!(!focus_ids.iter().any(|id| id.starts_with("pref-model-")), "no fake model controls while binary absent");

        // Keyboard focus ring: Tab to theme light, Enter applies + persists.
        vcx.simulate_keystrokes("tab tab tab");
        vcx.run_until_parked();
        let idx = shell.read_with(&vcx, |s, _| s.kb_focus);
        let focused_id = shell.read_with(&vcx, |s, _| s.kb_focus.and_then(|i| focus_items(s).get(i).map(|it| it.id.clone())));
        assert_eq!(focused_id.as_deref(), Some("pref-theme-light"), "Tab reached theme light (index {idx:?})");
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert_eq!(shell.read_with(&vcx, |s, _| (s.theme.mode, s.settings.theme)), (ThemeMode::Light, ThemeMode::Light));
        let saved = prefs::load_settings(&settings_path);
        assert_eq!(saved.status, prefs::SettingsLoadStatus::Loaded);
        assert_eq!(saved.settings.theme, ThemeMode::Light);
        let v: Value = serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
        assert_eq!(v["schema"], "scarpa.settings/1");
        assert_eq!(v["theme"], "light");
        assert!(lingering_temps(&tmp).is_empty(), "settings save leaves no temp siblings");

        // Direct Download action while the binary is absent is a typed error, never a fake job.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefDownload("qwen3-asr-0.6b".into()), cx));
        let last = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap_or_default());
        assert_eq!(last.0, "SPEECH");
        assert!(last.1.contains("cannot download") && last.1.contains("scarpa-speech"), "{last:?}");
        assert!(shell.read_with(&vcx, |s, _| s.downloads.is_empty()));

        // Esc closes Preferences even with the focus ring active.
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert_eq!(shell.read_with(&vcx, |s, _| (s.preferences_open, s.kb_focus.clone())), (false, None));

        // Alias PREF opens; status-bar toggle closes; Ctrl+, reopens; Escape closes.
        type_line(&mut vcx, "PREF");
        assert!(shell.read_with(&vcx, |s, _| s.preferences_open));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::TogglePreferences, cx));
        assert!(!shell.read_with(&vcx, |s, _| s.preferences_open));
        vcx.simulate_keystrokes("ctrl-,");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| s.preferences_open), "Ctrl+, opens Preferences");
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(!shell.read_with(&vcx, |s, _| s.preferences_open));
    }

    /// Corrupt settings fall back with a typed Error Inbox row; the next saved theme change
    /// replaces the corrupt file atomically with valid `scarpa.settings/1` JSON.
    #[gpui::test]
    async fn corrupt_settings_fall_back_and_next_save_replaces_atomically(cx: &mut TestAppContext) {
        let tmp = test_tmp("prefs-corrupt");
        let settings_path = tmp.join("settings.json");
        fs::write(&settings_path, b"{ this is not valid settings JSON").unwrap();
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;
        let row = shell.read_with(&vcx, |s, _| (s.settings.theme, s.theme.mode, s.inbox.iter().find(|e| e.source == "SETTINGS").map(|e| (e.severity, e.status.clone(), e.message.clone()))));
        assert_eq!(row.0, ThemeMode::Dark);
        assert_eq!(row.1, ThemeMode::Dark);
        let (sev, status, msg) = row.2.expect("SETTINGS inbox row");
        assert_eq!(sev, Severity::Error);
        assert_eq!(status, "failed");
        assert!(msg.contains("invalid") && msg.contains("using defaults") && msg.contains("atomically"), "{msg}");
        // Change theme -> valid file atomically replaces corrupt content.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefSetTheme(ThemeMode::Light), cx));
        let loaded = prefs::load_settings(&settings_path);
        assert_eq!(loaded.status, prefs::SettingsLoadStatus::Loaded);
        assert_eq!(loaded.settings.theme, ThemeMode::Light);
        assert!(lingering_temps(&tmp).is_empty(), "no temp files left after replacing corrupt settings");
        let raw = fs::read_to_string(&settings_path).unwrap();
        assert!(raw.trim_start().starts_with('{'), "corrupt file replaced with JSON: {raw}");
    }

    /// `SCARPA_SETTINGS_PATH` overrides the real `%APPDATA%` path and its saved theme applies
    /// at startup.
    #[gpui::test]
    async fn settings_env_override_loads_saved_theme_at_startup(cx: &mut TestAppContext) {
        let _lock = SPEECH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = test_tmp("prefs-env");
        let settings_path = tmp.join("custom-settings.json");
        let mut s = prefs::Settings::default();
        s.theme = ThemeMode::Light;
        prefs::save_settings(&settings_path, &s).unwrap();
        let _env = EnvGuard::set("SCARPA_SETTINGS_PATH", &settings_path.to_string_lossy());
        let (shell, vcx) = open_test_shell_with_settings(cx, None, None).await;
        let state = shell.read_with(&vcx, |s, _| (s.settings_path.clone(), s.settings.theme, s.theme.mode, s.inbox.len()));
        assert_eq!(state.0, settings_path, "SCARPA_SETTINGS_PATH is used when no test override is passed");
        assert_eq!(state.1, ThemeMode::Light);
        assert_eq!(state.2, ThemeMode::Light, "saved theme applies to the first frame");
        assert_eq!(state.3, 0, "valid settings adds no Inbox row");
    }

    /// Mock `scarpa-speech` via `SCARPA_SPEECH_EXE`: catalog parsing, voice info, preferences
    /// persistence for language/cleanup/vocabulary/voice, Set active, and Remove active honesty.
    #[gpui::test]
    async fn preferences_mock_speech_catalog_active_remove_and_voice_info(cx: &mut TestAppContext) {
        let _lock = SPEECH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let fake = FakeSpeech::new("prefs-mock");
        fake.write("list.json", &catalog_json("parakeet-unified-en-0.6b", false, true).to_string());
        fake.write("list-active.json", &catalog_json("whisper-small", false, true).to_string());
        fake.write("list-installed.json", &catalog_json("parakeet-unified-en-0.6b", true, true).to_string());
        fake.write("list-removed.json", &catalog_json("", false, false).to_string());
        let _env = EnvGuard::set("SCARPA_SPEECH_EXE", &fake.exe.to_string_lossy());
        let settings_path = test_settings_file("prefs-mock-settings");
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;

        type_line(&mut vcx, "PREFERENCES");
        vcx.run_until_parked();
        let info = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { exe, models, status, .. } => Some((exe.clone(), models.clone(), status.clone(), s.voice_state.clone())),
            _ => None,
        });
        let (exe, models, status, voice) = info.expect("fake speech catalog Ready");
        assert_eq!(exe, fake.exe);
        assert_eq!(models.len(), 3);
        let parakeet = &models[0];
        assert_eq!(parakeet.id, "parakeet-unified-en-0.6b");
        assert_eq!(parakeet.name, "Parakeet Unified English 0.6B");
        assert_eq!(parakeet.engine, "transcribe.cpp GGUF");
        assert_eq!(parakeet.languages, vec!["en"]);
        assert_eq!(parakeet.size_bytes, 733_000_000);
        assert!(parakeet.streaming && parakeet.punctuation && parakeet.installed && parakeet.active);
        assert_eq!(parakeet.licence, "MIT / Apache-2.0");
        assert_eq!(parakeet.path.as_deref(), Some("C:/models/parakeet.gguf"));
        let whisper = &models[1];
        assert!(whisper.installed && !whisper.active && !whisper.streaming && whisper.punctuation);
        assert_eq!(whisper.languages, vec!["en", "zh", "fr"]);
        let qwen = &models[2];
        assert!(!qwen.installed && qwen.path.is_none());
        assert_eq!(status.installed_bytes, Some(1_199_000_000));
        assert_eq!(status.total_bytes, Some(1_199_001_000));
        assert!(prefs::active_model(&models).unwrap().id == "parakeet-unified-en-0.6b");
        match voice {
            VoiceState::Ready(vi) => {
                assert_eq!(vi.engine.as_deref(), Some("Windows SAPI"));
                assert_eq!(vi.voices, vec!["Microsoft Zira"]);
            }
            other => panic!("expected voice info Ready, got {other:?}"),
        }
        let focus_ids = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        for want in [
            "pref-model-download-qwen3-asr-0.6b",
            "pref-model-active-whisper-small",
            "pref-model-remove-whisper-small",
            "pref-model-remove-parakeet-unified-en-0.6b",
            "pref-speaking",
        ] {
            assert!(focus_ids.iter().any(|id| id == want), "focus order missing {want}: {focus_ids:?}");
        }

        // Settings controls: language, cleanup, vocabulary note via command line, speaking.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefSetLanguage(SpeechLanguage::En), cx));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefSetCleanup(CleanupStyle::Casual), cx));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefToggleSpeaking, cx));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefEditVocabulary, cx));
        assert!(shell.read_with(&vcx, |s, app| s.prefs_vocab_edit && s.command.read(app).prompt.contains("Vocabulary note")));
        type_line(&mut vcx, "soffit, mullion, girih");
        let s1 = prefs::load_settings(&settings_path).settings;
        assert_eq!(s1.speech.language, SpeechLanguage::En);
        assert_eq!(s1.speech.cleanup_style, CleanupStyle::Casual);
        assert_eq!(s1.speech.vocabulary_note, "soffit, mullion, girih");
        assert_eq!(s1.voice.enabled, true);
        assert!(!shell.read_with(&vcx, |s, _| s.prefs_vocab_edit));
        assert!(shell.read_with(&vcx, |s, _| s.preferences_open), "Preferences stays open after saving the note");

        // Set active on installed-not-active model: CLI set-active + settings.model_id persisted.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefSetActive("whisper-small".into()), cx));
        assert_eq!(fake.marker("set-active.id").as_deref(), Some("whisper-small"));
        let s2 = prefs::load_settings(&settings_path).settings;
        assert_eq!(s2.speech.model_id, "whisper-small");
        let active_after = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, .. } => prefs::active_model(models).map(|m| m.id.clone()),
            _ => None,
        });
        assert_eq!(active_after.as_deref(), Some("whisper-small"));

        // Remove the active model: CLI remove marker + active cleared honestly in UI/settings.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRemove("whisper-small".into()), cx));
        assert_eq!(fake.marker("remove.id").as_deref(), Some("whisper-small"));
        let after_remove = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, .. } => (models.iter().map(|m| m.id.clone()).collect::<Vec<_>>(), prefs::active_model(models).map(|m| m.id.clone())),
            _ => (Vec::new(), None),
        });
        assert!(!after_remove.0.contains(&"whisper-small".to_string()));
        assert_eq!(after_remove.1, None, "no active model reported after removing the active one");
        let s3 = prefs::load_settings(&settings_path).settings;
        assert_eq!(s3.speech.model_id, "", "removing active clears persisted selection honestly");
        assert!(echo_tail(&shell, &vcx).contains("no active model") || shell.read_with(&vcx, |s, _| s.history.iter().rev().take(3).any(|h| h.text.contains("no active model"))), "remove echo should state no active model");
        let _ = fs::remove_dir_all(&fake.dir);
        let _ = fs::remove_dir_all(settings_path.parent().unwrap());
    }

    /// Mock `scarpa-speech` download: progress JSON lines update the job/progress UI, Cancel
    /// kills the child and cleans partial via `models cancel`, and a successful download
    /// refreshes installed state from `models list` without auto-activating.
    #[gpui::test]
    async fn preferences_download_progress_cancel_and_install_flow(cx: &mut TestAppContext) {
        let _lock = SPEECH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let fake = FakeSpeech::new("prefs-download");
        fake.write("list.json", &catalog_json("parakeet-unified-en-0.6b", false, true).to_string());
        fake.write("list-installed.json", &catalog_json("parakeet-unified-en-0.6b", true, true).to_string());
        fake.write("list-active.json", &catalog_json("parakeet-unified-en-0.6b", false, true).to_string());
        fake.write("list-removed.json", &catalog_json("parakeet-unified-en-0.6b", false, true).to_string());
        fake.flag("slow.flag");
        let _env = EnvGuard::set("SCARPA_SPEECH_EXE", &fake.exe.to_string_lossy());
        let settings_path = test_settings_file("prefs-download-settings");
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;
        type_line(&mut vcx, "PREFERENCES");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| matches!(s.speech, SpeechState::Ready { .. })));

        let id = "qwen3-asr-0.6b";
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefDownload(id.into()), cx));
        assert!(shell.read_with(&vcx, |s, _| s.downloads.contains_key(id)), "download job tracked");
        let mut download_marker = None;
        for _ in 0..100 {
            download_marker = fake.marker("download.id");
            // The mock script creates the marker empty before its write completes; wait
            // for the content, not merely the file's existence.
            if download_marker.as_deref() == Some(id) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(download_marker.as_deref(), Some(id));
        let saw_progress = wait_for_download(&shell, &mut vcx, |s| s.downloads.get(id).map(|j| j.downloaded >= 750).unwrap_or(false));
        let progress = shell.read_with(&vcx, |s, _| s.downloads.get(id).map(|j| (j.downloaded, j.total, j.status.clone())));
        assert!(saw_progress, "progress JSON lines should update the job: {progress:?}");
        let (downloaded, total, status) = progress.expect("job still active while script waits");
        assert_eq!((downloaded, total), (750, 1000));
        assert_eq!(status, "downloading");
        let focus_ids = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(focus_ids.iter().any(|f| f == &format!("pref-model-cancel-{id}")), "focus order shows Cancel for active download: {focus_ids:?}");
        assert!(!focus_ids.iter().any(|f| f == &format!("pref-model-download-{id}")), "Download hidden while downloading");

        // Cancel is asynchronous: the job stays tracked (controls locked, Cancelling… shown) until
        // the background worker calls CLI `models cancel <id>`, waits the grace period and kills.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefCancel(id.into()), cx));
        let immediate = shell.read_with(&vcx, |s, _| s.downloads.get(id).map(|j| (j.cancelling, j.status.clone())));
        assert_eq!(immediate, Some((true, "cancelling…".into())), "cancel marks the job cancelling; UI stays responsive");
        let focus_cancelling = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(!focus_cancelling.iter().any(|f| f == &format!("pref-model-cancel-{id}")), "disabled Cancelling… control is not focusable");
        assert!(!focus_cancelling.iter().any(|f| f.starts_with("pref-model-")), "other model actions stay locked while cancelling: {focus_cancelling:?}");
        let cancelled = wait_for_download(&shell, &mut vcx, |s| !s.downloads.contains_key(id));
        assert!(cancelled, "background cancel worker removes the job after cleanup/kill");
        assert_eq!(fake.marker("cancel.id").as_deref(), Some(id), "cancel cleaned partial via scarpa-speech models cancel");
        assert!(!shell.read_with(&vcx, |s, _| s.downloads.contains_key(id)), "cancelled job removed");
        assert!(shell.read_with(&vcx, |s, _| s.history.iter().rev().take(6).any(|h| h.text.contains("cancelled") && h.text.contains("models cancel"))));
        // Give the reader thread's Finished event time to be drained before reusing the id.
        let _ = wait_for_download(&shell, &mut vcx, |s| s.downloads.is_empty());
        std::thread::sleep(Duration::from_millis(120));
        vcx.cx.executor().advance_clock(Duration::from_millis(200));
        vcx.run_until_parked();

        // Quick successful download: installed status refreshes from CLI list, not auto-active.
        fake.clear_flag("slow.flag");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefDownload(id.into()), cx));
        let done = wait_for_download(&shell, &mut vcx, |s| !s.downloads.contains_key(id) && matches!(&s.speech, SpeechState::Ready { models, .. } if models.iter().any(|m| m.id == id && m.installed)));
        assert!(done, "quick download should finish and refresh installed state");
        let after = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, .. } => (models.iter().find(|m| m.id == id).map(|m| (m.installed, m.active)), prefs::active_model(models).map(|m| m.id.clone())),
            _ => (None, None),
        });
        assert_eq!(after.0, Some((true, false)), "downloaded model installed but not auto-active");
        assert_eq!(after.1.as_deref(), Some("parakeet-unified-en-0.6b"), "existing active model unchanged");
        assert_eq!(prefs::load_settings(&settings_path).settings.speech.model_id, "", "download does not silently select a model");
        assert!(shell.read_with(&vcx, |s, _| s.history.iter().rev().take(4).any(|h| h.text.contains("downloaded and installed"))));
        let _ = fs::remove_dir_all(&fake.dir);
        let _ = fs::remove_dir_all(settings_path.parent().unwrap());
    }

    /// Review 008b P2-2: active/selected display is derived from settings.model_id + installed +
    /// models-status reconciliation; missing selections and CLI mismatches are warnings (never
    /// green / never a false ACTIVE chip), and removing the selected model clears the selection
    /// instead of silently falling back to another CLI-active model.
    #[gpui::test]
    async fn preferences_active_model_honesty_reconciles_status_and_never_false_green(cx: &mut TestAppContext) {
        let _lock = SPEECH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let fake = FakeSpeech::new("prefs-active-honesty");
        fake.write("list.json", &catalog_json("parakeet-unified-en-0.6b", false, true).to_string());
        // status.json is authoritative over the stale list active flag.
        fake.write(
            "status.json",
            &json!({"active_model":"whisper-small","installed_bytes":1199000000u64,"total_bytes":1199001000u64}).to_string(),
        );
        fake.write("list-active.json", &catalog_json("whisper-small", false, true).to_string());
        fake.write("list-installed.json", &catalog_json("parakeet-unified-en-0.6b", true, true).to_string());
        // Even if the CLI lists another active model after removal, the UI must not auto-select it.
        fake.write("list-removed.json", &catalog_json("parakeet-unified-en-0.6b", false, true).to_string());
        let _env = EnvGuard::set("SCARPA_SPEECH_EXE", &fake.exe.to_string_lossy());
        let settings_path = test_settings_with("prefs-active-missing", |s| {
            s.speech.model_id = "qwen3-asr-0.6b".into();
        });
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;
        type_line(&mut vcx, "PREFERENCES");
        vcx.run_until_parked();

        let (models, status, summary, selected) = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, status, .. } => (
                models.clone(),
                status.clone(),
                prefs::active_model_summary(models, &s.settings.speech.model_id, status),
                s.settings.speech.model_id.clone(),
            ),
            other => panic!("expected Ready catalog, got {other:?}"),
        });
        assert_eq!(
            prefs::active_model(&models).map(|m| m.id.as_str()),
            Some("whisper-small"),
            "models status active wins over the stale list flag"
        );
        assert!(!summary.ok && summary.warning, "{summary:?}");
        assert!(matches!(summary.state, prefs::ModelActiveState::SelectedUnavailable { .. }));
        assert!(summary.text.contains("Selected model unavailable") && summary.text.contains("qwen3-asr-0.6b"), "{}", summary.text);
        let cli_active = prefs::cli_active_id(&models, &status);
        assert!(
            !models.iter().any(|m| prefs::row_is_active(m, &selected, cli_active.as_deref())),
            "no row may show ACTIVE while the selected model is missing"
        );
        let warnings = shell.read_with(&vcx, |s, _| {
            s.inbox
                .iter()
                .filter(|e| e.source == "SPEECH" && e.severity == Severity::Warning && e.message.contains("qwen3-asr-0.6b"))
                .count()
        });
        assert_eq!(warnings, 1, "selected-missing warning lands once in the Inbox");
        let focus_ids = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(focus_ids.iter().any(|id| id == "pref-model-active-whisper-small"), "Set active offered to make an explicit choice: {focus_ids:?}");

        // Pick whisper explicitly while the CLI status still reports parakeet active: the panel
        // must say the CLI disagrees, not show green ACTIVE.
        fake.write(
            "status.json",
            &json!({"active_model":"parakeet-unified-en-0.6b","installed_bytes":1199000000u64,"total_bytes":1199001000u64}).to_string(),
        );
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefSetActive("whisper-small".into()), cx));
        let (mismatch, selected) = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, status, .. } => (
                prefs::active_model_summary(models, &s.settings.speech.model_id, status),
                s.settings.speech.model_id.clone(),
            ),
            other => panic!("expected Ready catalog, got {other:?}"),
        });
        assert_eq!(selected, "whisper-small", "Set active persists the selection");
        assert_eq!(fake.marker("set-active.id").as_deref(), Some("whisper-small"));
        assert!(!mismatch.ok && mismatch.warning, "{mismatch:?}");
        assert!(
            matches!(&mismatch.state, prefs::ModelActiveState::NotActiveInCli { cli_active: Some(cid), .. } if cid == "parakeet-unified-en-0.6b"),
            "{mismatch:?}"
        );
        assert!(mismatch.text.contains("scarpa-speech reports active 'parakeet-unified-en-0.6b'"), "{}", mismatch.text);
        let focus_mismatch = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(
            focus_mismatch.iter().any(|id| id == "pref-model-active-whisper-small"),
            "Set active still offered to align the CLI: {focus_mismatch:?}"
        );

        // Status catches up (reported active whisper): only installed+selected+CLI agreement is green.
        fake.write("status.json", &json!({"active_model":"whisper-small","installed_bytes":1199000000u64,"total_bytes":1199001000u64}).to_string());
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRefreshSpeech, cx));
        let (agreed, row_ok, parakeet_ok) = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, status, .. } => {
                let summary = prefs::active_model_summary(models, &s.settings.speech.model_id, status);
                let cli = prefs::cli_active_id(models, status);
                let whisper = models.iter().find(|m| m.id == "whisper-small").unwrap();
                let parakeet = models.iter().find(|m| m.id == "parakeet-unified-en-0.6b").unwrap();
                (summary, prefs::row_is_active(whisper, &s.settings.speech.model_id, cli.as_deref()), prefs::row_is_active(parakeet, &s.settings.speech.model_id, cli.as_deref()))
            }
            other => panic!("expected Ready catalog, got {other:?}"),
        });
        assert!(agreed.ok && !agreed.warning, "{agreed:?}");
        assert!(agreed.text.starts_with("Active model: Whisper Small (whisper-small)"), "{}", agreed.text);
        assert!(row_ok && !parakeet_ok, "only the selected installed CLI-active row is ACTIVE");
        let focus_agreed = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(!focus_agreed.iter().any(|id| id == "pref-model-active-whisper-small"), "already active row hides Set active");

        // Removing the selected model while the CLI would report parakeet active: selection is
        // cleared honestly, never auto-reverted to parakeet.
        fake.write("status.json", &json!({"active_model":"parakeet-unified-en-0.6b","installed_bytes":1199000000u64,"total_bytes":1199001000u64}).to_string());
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRemove("whisper-small".into()), cx));
        assert_eq!(fake.marker("remove.id").as_deref(), Some("whisper-small"));
        let after = shell.read_with(&vcx, |s, _| {
            let settings = prefs::load_settings(&settings_path).settings;
            let summary = match &s.speech {
                SpeechState::Ready { models, status, .. } => Some(prefs::active_model_summary(models, &s.settings.speech.model_id, status)),
                _ => None,
            };
            let models = match &s.speech {
                SpeechState::Ready { models, .. } => models.clone(),
                _ => Vec::new(),
            };
            (s.settings.speech.model_id.clone(), settings.speech.model_id, summary, models)
        });
        assert_eq!(after.0, "", "in-memory selection cleared after removing the selected model");
        assert_eq!(after.1, "", "persisted selection cleared after removing the selected model");
        let summary = after.2.expect("speech should still be Ready");
        assert!(!summary.ok && summary.warning, "{summary:?}");
        assert_eq!(summary.state, prefs::ModelActiveState::NoSelection { cli_active: Some("parakeet-unified-en-0.6b".into()) });
        assert!(summary.text.contains("no model is selected"), "{}", summary.text);
        assert_eq!(prefs::active_model(&after.3).map(|m| m.id.as_str()), Some("parakeet-unified-en-0.6b"), "CLI still reports parakeet active");
        assert!(
            !after.3.iter().any(|m| prefs::row_is_active(m, &after.0, Some("parakeet-unified-en-0.6b"))),
            "CLI-active model is not shown as selected ACTIVE after the selection was cleared"
        );
        assert!(
            echo_tail(&shell, &vcx).contains("no active model") || shell.read_with(&vcx, |s, _| s.history.iter().rev().take(4).any(|h| h.text.contains("no active model"))),
            "remove echo explicitly says no active model selected"
        );
        let warnings_after_remove = shell.read_with(&vcx, |s, _| {
            s.inbox
                .iter()
                .filter(|e| e.source == "SPEECH" && e.severity == Severity::Warning)
                .map(|e| e.message.clone())
                .collect::<Vec<_>>()
        });
        assert!(
            !warnings_after_remove.iter().any(|m| m.contains("whisper-small")),
            "no stale selected-missing SPEECH warning for the removed model: {warnings_after_remove:?}"
        );
        let _ = fs::remove_dir_all(&fake.dir);
        let _ = fs::remove_dir_all(settings_path.parent().unwrap());
    }

    /// Review 008b P2-3 + busy locking: one download at a time, conflicting model actions are
    /// disabled (and guarded server-side), cancel is async/non-blocking, and the active job with
    /// its Cancel control survives a failed catalog Refresh.
    #[gpui::test]
    async fn preferences_download_busy_locks_controls_and_job_survives_refresh_error(cx: &mut TestAppContext) {
        let _lock = SPEECH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let fake = FakeSpeech::new("prefs-busy");
        let mut catalog = catalog_json("parakeet-unified-en-0.6b", false, true);
        if let Value::Array(arr) = &mut catalog {
            arr.push(json!({
                "id":"moonshine-tiny","name":"Moonshine Tiny","engine":"transcribe.cpp GGUF","languages":["en"],
                "size_bytes":250000000u64,"streaming":false,"punctuation":false,"licence":"MIT",
                "installed":false,"active":false,"path":null,"url":"https://example.invalid/moonshine"
            }));
        }
        fake.write("list.json", &catalog.to_string());
        fake.write("list-installed.json", &catalog.to_string());
        fake.write("list-active.json", &catalog_json("parakeet-unified-en-0.6b", false, true).to_string());
        fake.write("list-removed.json", &catalog_json("parakeet-unified-en-0.6b", false, true).to_string());
        fake.flag("slow.flag");
        let _env = EnvGuard::set("SCARPA_SPEECH_EXE", &fake.exe.to_string_lossy());
        let settings_path = test_settings_with("prefs-busy-settings", |s| {
            s.speech.model_id = "parakeet-unified-en-0.6b".into();
        });
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;
        type_line(&mut vcx, "PREFERENCES");
        vcx.run_until_parked();
        assert!(shell.read_with(&vcx, |s, _| matches!(s.speech, SpeechState::Ready { .. })));

        let id = "qwen3-asr-0.6b";
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefDownload(id.into()), cx));
        assert!(shell.read_with(&vcx, |s, _| s.downloads.contains_key(id)), "download job tracked");
        let saw_progress = wait_for_download(&shell, &mut vcx, |s| s.downloads.get(id).map(|j| j.downloaded >= 750).unwrap_or(false));
        assert!(saw_progress, "slow mock download should report progress");

        // While busy: only Cancel for the downloading model is focusable; all conflicting model
        // actions are rendered disabled (with accessible unavailable state) and omitted from focus.
        let busy_focus = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(busy_focus.iter().any(|f| f == &format!("pref-model-cancel-{id}")), "{busy_focus:?}");
        for disabled in [
            format!("pref-model-download-{id}"),
            "pref-model-download-moonshine-tiny".to_string(),
            "pref-model-active-whisper-small".to_string(),
            "pref-model-remove-whisper-small".to_string(),
            "pref-model-remove-parakeet-unified-en-0.6b".to_string(),
        ] {
            assert!(!busy_focus.iter().any(|f| f == &disabled), "disabled control must not be focusable: {disabled} in {busy_focus:?}");
        }

        // Direct actions are refused too (not just visually disabled).
        let before_settings = prefs::load_settings(&settings_path).settings;
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefDownload("moonshine-tiny".into()), cx));
        let msg = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap_or_default());
        assert_eq!(msg.0, "SPEECH");
        assert!(msg.1.contains("already running"), "{msg:?}");
        assert_eq!(shell.read_with(&vcx, |s, _| s.downloads.len()), 1, "second download refused");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRemove("whisper-small".into()), cx));
        let msg = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap_or_default());
        assert_eq!(msg.0, "SPEECH");
        assert!(msg.1.contains("download is in progress"), "{msg:?}");
        assert_eq!(fake.marker("remove.id"), None, "remove blocked while download is busy");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefSetActive("whisper-small".into()), cx));
        let msg = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap_or_default());
        assert_eq!(msg.0, "SPEECH");
        assert!(msg.1.contains("download is in progress"), "{msg:?}");
        assert_eq!(fake.marker("set-active.id"), None, "set-active blocked while download is busy");
        assert_eq!(prefs::load_settings(&settings_path).settings, before_settings, "busy guards do not mutate settings");

        // Failed Refresh: SpeechState becomes Error, but the active job and Cancel stay available.
        fake.write("list.json", "not valid JSON");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRefreshSpeech, cx));
        let err = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Error { message } => Some(message.clone()),
            _ => None,
        });
        assert!(err.as_deref().map(|m| m.contains("JSON")).unwrap_or(false), "refresh error should be typed: {err:?}");
        assert!(shell.read_with(&vcx, |s, _| s.downloads.contains_key(id)), "job survives failed catalog refresh");
        let error_focus = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(
            error_focus.iter().any(|f| f == &format!("pref-model-cancel-{id}")),
            "Cancel stays focusable outside the errored catalog: {error_focus:?}"
        );
        assert!(!error_focus.iter().any(|f| f.starts_with("pref-model-download-") || f.starts_with("pref-model-remove-") || f.starts_with("pref-model-active-")));

        // Cancel from the Error state still works: the job carries its spawn-time Exe/models dir.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefCancel(id.into()), cx));
        let cancelling = shell.read_with(&vcx, |s, _| s.downloads.get(id).map(|j| j.cancelling));
        assert_eq!(cancelling, Some(true), "cancel marks job cancelling immediately");
        // Duplicate Cancel while cancelling is a no-op; Remove stays blocked.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefCancel(id.into()), cx));
        assert!(echo_tail(&shell, &vcx).contains("already in progress"), "{}", echo_tail(&shell, &vcx));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRemove("whisper-small".into()), cx));
        assert_eq!(fake.marker("remove.id"), None, "remove stays blocked during cancellation");
        let focus_cancelling = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(!focus_cancelling.iter().any(|f| f.starts_with("pref-model-")), "Cancelling… is disabled and hidden from focus: {focus_cancelling:?}");
        let cancelled = wait_for_download(&shell, &mut vcx, |s| !s.downloads.contains_key(id));
        assert!(cancelled, "background cancel worker completes and removes the job even from Error state");
        assert_eq!(fake.marker("cancel.id").as_deref(), Some(id), "models cancel marker written");
        assert!(
            shell.read_with(&vcx, |s, _| s.history.iter().rev().take(10).any(|h| h.text.contains("cancelled") && h.text.contains("models cancel"))),
            "cancel outcome reported honestly"
        );

        // Catalog recovery unlocks the remaining model actions again.
        fake.write("list.json", &catalog.to_string());
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRefreshSpeech, cx));
        assert!(shell.read_with(&vcx, |s, _| matches!(s.speech, SpeechState::Ready { .. })));
        let recovered_focus = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(recovered_focus.iter().any(|f| f == "pref-model-remove-whisper-small"), "{recovered_focus:?}");
        assert!(recovered_focus.iter().any(|f| f == "pref-model-active-whisper-small"), "{recovered_focus:?}");
        assert!(recovered_focus.iter().any(|f| f == "pref-model-download-moonshine-tiny"), "{recovered_focus:?}");
        assert!(shell.read_with(&vcx, |s, _| s.downloads.is_empty()));
        let _ = fs::remove_dir_all(&fake.dir);
        let _ = fs::remove_dir_all(settings_path.parent().unwrap());
    }

    /// Contract-honesty: `file_present:false` (missing file OR size mismatch) with stale
    /// installed/active flags must not show as installed/active usable; selected model triggers
    /// SelectedUnavailable + Inbox warning, Set active is refused in UI and handler, repair
    /// Download is allowed instead.
    #[gpui::test]
    async fn preferences_file_present_false_model_unavailable_and_set_active_refused(cx: &mut TestAppContext) {
        let _lock = SPEECH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let fake = FakeSpeech::new("prefs-file-present");
        let mut broken = catalog_json("parakeet-unified-en-0.6b", false, true);
        if let Value::Array(arr) = &mut broken {
            for v in arr.iter_mut() {
                match v.get("id").and_then(Value::as_str) {
                    Some("parakeet-unified-en-0.6b") => {
                        v["file_present"] = json!(false);
                    }
                    Some("whisper-small") => {
                        v["file_present"] = json!(true);
                    }
                    _ => {}
                }
            }
        }
        fake.write("list.json", &broken.to_string());
        fake.write(
            "status.json",
            &json!({
                "schema":"scarpa.models.status/1",
                "active":"parakeet-unified-en-0.6b",
                "active_path": Value::Null,
                "active_problem":"installed model size is 12 bytes, manifest records 733000000 bytes; verify or re-download",
                "disk_used_bytes": 1234u64,
                "installed":[
                    {"id":"parakeet-unified-en-0.6b","file":"parakeet.gguf","path":"C:/models/parakeet.gguf","size_bytes":733000000u64,"active":true,"in_catalog":true,"file_present":false},
                    {"id":"whisper-small","file":"whisper-small.bin","path":"C:/models/whisper-small.bin","size_bytes":466000000u64,"active":false,"in_catalog":true,"file_present":true}
                ],
                "in_progress":[],
                "orphan_files":[]
            })
            .to_string(),
        );
        fake.flag("slow.flag");
        let _env = EnvGuard::set("SCARPA_SPEECH_EXE", &fake.exe.to_string_lossy());
        let settings_path = test_settings_with("prefs-file-present-settings", |s| {
            s.speech.model_id = "parakeet-unified-en-0.6b".into();
        });
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;
        type_line(&mut vcx, "PREFERENCES");
        vcx.run_until_parked();

        let (models, status, status_error, summary) = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, status, status_error, .. } => (
                models.clone(),
                status.clone(),
                status_error.clone(),
                prefs::active_model_summary(models, &s.settings.speech.model_id, status),
            ),
            other => panic!("expected Ready catalog, got {other:?}"),
        });
        assert_eq!(status_error, None, "valid status snapshot reconciles");
        assert!(status.active_problem.as_deref().unwrap().contains("size"), "{:?}", status.active_problem);
        assert_eq!(status.installed_models.len(), 2);
        assert!(!status.installed_models[0].file_present);
        let parakeet = &models[0];
        assert!(parakeet.installed && !parakeet.file_present && parakeet.active, "raw flags kept");
        assert!(!parakeet.is_usable() && parakeet.file_unavailable());
        assert!(models[1].is_usable(), "present model stays usable");
        assert!(prefs::active_model(&models).is_none(), "file_present:false active flag never counts as active");
        assert!(!summary.ok && summary.warning, "{summary:?}");
        assert!(matches!(summary.state, prefs::ModelActiveState::SelectedUnavailable { .. }));
        assert!(summary.text.contains("Selected model unavailable"), "{}", summary.text);

        let warnings = shell.read_with(&vcx, |s, _| {
            s.inbox
                .iter()
                .filter(|e| e.source == "SPEECH" && e.severity == Severity::Warning)
                .map(|e| e.message.clone())
                .collect::<Vec<_>>()
        });
        assert!(
            warnings.iter().any(|m| m.contains("file is missing") && m.contains("size does not match") && m.contains("file_present:false")),
            "selected-missing/size-mismatch Inbox warning: {warnings:?}"
        );
        assert!(
            warnings.iter().any(|m| m.contains("active model is not usable") && m.contains("installed model size is 12")),
            "status active_problem Inbox warning: {warnings:?}"
        );

        let focus_ids = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(focus_ids.iter().any(|id| id == "pref-model-download-parakeet-unified-en-0.6b"), "repair Download offered: {focus_ids:?}");
        assert!(focus_ids.iter().any(|id| id == "pref-model-remove-parakeet-unified-en-0.6b"), "Remove offered: {focus_ids:?}");
        assert!(!focus_ids.iter().any(|id| id == "pref-model-active-parakeet-unified-en-0.6b"), "Set active must not be offered for file_present:false: {focus_ids:?}");
        assert!(focus_ids.iter().any(|id| id == "pref-model-active-whisper-small"), "usable model can be explicitly chosen: {focus_ids:?}");

        // Direct handler call is refused too: missing/size-mismatched file cannot become active.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefSetActive("parakeet-unified-en-0.6b".into()), cx));
        let err = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.severity, e.message.clone()))).expect("SPEECH error row");
        assert_eq!(err.0, "SPEECH");
        assert_eq!(err.1, Severity::Error);
        assert!(err.2.contains("file_present:false") && err.2.contains("missing or its size"), "{err:?}");
        assert_eq!(fake.marker("set-active.id"), None, "CLI set-active not invoked for an unavailable file");
        assert_eq!(prefs::load_settings(&settings_path).settings.speech.model_id, "parakeet-unified-en-0.6b", "selection unchanged by refused Set active");

        // Repair download is allowed for a manifest entry whose file is missing/size-mismatched.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefDownload("parakeet-unified-en-0.6b".into()), cx));
        assert!(shell.read_with(&vcx, |s, _| s.downloads.contains_key("parakeet-unified-en-0.6b")), "repair download job starts");
        assert!(echo_tail(&shell, &vcx).contains("repair"), "echo says repair download: {}", echo_tail(&shell, &vcx));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefCancel("parakeet-unified-en-0.6b".into()), cx));
        let cancelled = wait_for_download(&shell, &mut vcx, |s| !s.downloads.contains_key("parakeet-unified-en-0.6b"));
        assert!(cancelled, "repair job cancels cleanly");
        let _ = fs::remove_dir_all(&fake.dir);
        let _ = fs::remove_dir_all(settings_path.parent().unwrap());
    }

    /// `models status --json` failure is surfaced as a deduplicated typed SPEECH Error row while
    /// the models-list catalog stays usable; file_present:false still drives SelectedUnavailable
    /// even while status is failing, and recovery clears the Ready status_error and applies status.
    #[gpui::test]
    async fn preferences_models_status_failure_is_typed_deduped_and_keeps_catalog(cx: &mut TestAppContext) {
        let _lock = SPEECH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let fake = FakeSpeech::new("prefs-status-fail");
        fake.write("list.json", &catalog_json("parakeet-unified-en-0.6b", false, true).to_string());
        fake.write("status.json", "not valid JSON status output");
        let _env = EnvGuard::set("SCARPA_SPEECH_EXE", &fake.exe.to_string_lossy());
        let settings_path = test_settings_with("prefs-status-fail-settings", |s| {
            s.speech.model_id = "parakeet-unified-en-0.6b".into();
        });
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;
        type_line(&mut vcx, "PREFERENCES");
        vcx.run_until_parked();

        let (models, status, status_error, error_rows) = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, status, status_error, .. } => (
                models.clone(),
                status.clone(),
                status_error.clone(),
                s.inbox
                    .iter()
                    .filter(|e| e.source == "SPEECH" && e.severity == Severity::Error)
                    .map(|e| (e.message.clone(), e.status.clone()))
                    .collect::<Vec<_>>(),
            ),
            other => panic!("expected Ready catalog with list data kept, got {other:?}"),
        });
        let err = status_error.expect("status failure must be surfaced in Ready state");
        assert!(err.contains("parse") || err.contains("JSON"), "{err}");
        assert_eq!(models.len(), 3, "catalog rows retained from models list");
        assert!(models[0].installed && models[0].file_present && models[0].active);
        assert_eq!(prefs::active_model(&models).map(|m| m.id.as_str()), Some("parakeet-unified-en-0.6b"), "list active fallback still works");
        assert!(status.installed_bytes.is_none(), "no fake status defaults applied");
        assert_eq!(error_rows.len(), 1, "one typed SPEECH Error row: {error_rows:?}");
        assert!(error_rows[0].0.contains("models status --json failed") && error_rows[0].0.contains("catalog from models list only"), "{error_rows:?}");
        assert_eq!(error_rows[0].1, "failed");

        // Repeating the same failing refresh does not duplicate the Error row.
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRefreshSpeech, cx));
        let error_count = shell.read_with(&vcx, |s, _| s.inbox.iter().filter(|e| e.source == "SPEECH" && e.severity == Severity::Error).count());
        assert_eq!(error_count, 1, "status error row is deduplicated");

        // Even while status is failing, the list's file_present:false still marks the selected
        // model unavailable and blocks Set active.
        let mut broken = catalog_json("parakeet-unified-en-0.6b", false, true);
        if let Value::Array(arr) = &mut broken {
            for v in arr.iter_mut() {
                if v.get("id").and_then(Value::as_str) == Some("parakeet-unified-en-0.6b") {
                    v["file_present"] = json!(false);
                }
            }
        }
        fake.write("list.json", &broken.to_string());
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRefreshSpeech, cx));
        let (broken_models, summary, still_error) = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, status, status_error, .. } => (
                models.clone(),
                prefs::active_model_summary(models, &s.settings.speech.model_id, status),
                status_error.clone(),
            ),
            other => panic!("expected Ready catalog, got {other:?}"),
        });
        assert!(still_error.is_some());
        assert!(!broken_models[0].file_present && !broken_models[0].is_usable());
        assert!(prefs::active_model(&broken_models).is_none(), "file_present:false never active even without status");
        assert!(!summary.ok && summary.warning, "{summary:?}");
        assert!(matches!(summary.state, prefs::ModelActiveState::SelectedUnavailable { .. }));
        let focus_ids = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(!focus_ids.iter().any(|id| id == "pref-model-active-parakeet-unified-en-0.6b"), "{focus_ids:?}");
        assert!(focus_ids.iter().any(|id| id == "pref-model-download-parakeet-unified-en-0.6b"), "repair offered without status: {focus_ids:?}");
        let error_count = shell.read_with(&vcx, |s, _| s.inbox.iter().filter(|e| e.source == "SPEECH" && e.severity == Severity::Error).count());
        assert_eq!(error_count, 1, "same status failure still deduplicated");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefSetActive("parakeet-unified-en-0.6b".into()), cx));
        assert_eq!(fake.marker("set-active.id"), None, "Set active refused without status too");
        let last = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.severity, e.message.clone()))).expect("SPEECH error row");
        assert_eq!(last.0, "SPEECH");
        assert_eq!(last.1, Severity::Error);
        assert!(last.2.contains("file_present:false"), "{last:?}");

        // Status recovers with real status shape: status_error clears, disk bytes + active_problem apply.
        fake.write(
            "status.json",
            &json!({
                "schema":"scarpa.models.status/1",
                "active":"parakeet-unified-en-0.6b",
                "active_path": Value::Null,
                "active_problem":"installed model file is missing; re-download it",
                "disk_used_bytes":456u64,
                "installed":[{"id":"parakeet-unified-en-0.6b","file":"parakeet.gguf","path":"C:/models/parakeet.gguf","size_bytes":733000000u64,"active":true,"in_catalog":true,"file_present":false}],
                "in_progress":[],
                "orphan_files":[]
            })
            .to_string(),
        );
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefRefreshSpeech, cx));
        let (recovered_error, recovered_status, recovered_models) = shell.read_with(&vcx, |s, _| match &s.speech {
            SpeechState::Ready { models, status, status_error, .. } => (status_error.clone(), status.clone(), models.clone()),
            other => panic!("expected Ready catalog, got {other:?}"),
        });
        assert_eq!(recovered_error, None, "status_error clears when models status succeeds");
        assert_eq!(recovered_status.installed_bytes, Some(456));
        assert!(recovered_status.active_problem.as_deref().unwrap().contains("missing"));
        assert!(!recovered_models[0].file_present && !recovered_models[0].is_usable());
        let error_count = shell.read_with(&vcx, |s, _| s.inbox.iter().filter(|e| e.source == "SPEECH" && e.severity == Severity::Error).count());
        assert_eq!(error_count, 2, "historical status Error row stays once, plus the refused Set-active Error row");
        let _ = fs::remove_dir_all(&fake.dir);
        let _ = fs::remove_dir_all(settings_path.parent().unwrap());
    }

    /// Start-state contract: no-arg launch has no plan buffer/temp working file, examples are
    /// listed, plan commands are refused typed, NEW creates the old blank A3 starter, HOME
    /// returns to Start, Open path entry opens + records recent, missing recent is honest, and
    /// Clear recent persists atomically.
    #[gpui::test]
    async fn start_state_home_no_plan_examples_new_open_recent_clear_and_home_command(cx: &mut TestAppContext) {
        let tmp = test_tmp("start-home");
        let open_src = tmp.join("opened-plan.scarpa");
        fs::copy(example_plan(), &open_src).unwrap();
        let missing = tmp.join("missing-recent.scarpa");
        let settings_path = tmp.join("settings.json");
        let mut s = prefs::Settings::default();
        s.recent_plans = vec![missing.to_string_lossy().to_string(), open_src.to_string_lossy().to_string()];
        prefs::save_settings(&settings_path, &s).unwrap();
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;

        let home_state = shell.read_with(&vcx, |s, _| {
            (
                s.home,
                s.working_bytes.len(),
                s.clean_bytes.len(),
                s.doc_path.clone(),
                s.dirty,
                s.work_plan.exists(),
                s.viewport,
                s.gallery.entries.len(),
                s.gallery.entries.iter().map(|e| e.title.clone()).collect::<Vec<_>>(),
                s.inbox.clone(),
            )
        });
        assert!(home_state.0, "no-arg launch opens Start state");
        assert_eq!((home_state.1, home_state.2), (0, 0), "no plan buffer bytes in Start");
        assert_eq!(home_state.3, None);
        assert!(!home_state.4);
        assert!(!home_state.5, "no working-copy temp plan file in Start");
        assert!(home_state.6.is_none(), "no viewport model in Start");
        assert_eq!(home_state.7, 9, "repo gallery lists all six architect studies + three UI-0 examples");
        assert!(home_state.8.iter().any(|t| t == "Kahn — Served / Servant Square"), "{:?}", home_state.8);
        assert!(home_state.8.iter().any(|t| t == "UI-0 — Model & Sheet"), "{:?}", home_state.8);
        assert!(home_state.9.is_empty(), "valid settings + valid gallery add no Inbox row: {:?}", home_state.9.iter().map(|e| (&e.source, &e.message)).collect::<Vec<_>>());

        let focus_ids = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        for want in ["home-new", "home-open-submit", "home-example-0", "home-recent-0", "home-clear-recent", "title-theme", "st-prefs", "command-line"] {
            assert!(focus_ids.iter().any(|id| id == want), "Start focus order missing {want}: {focus_ids:?}");
        }

        // Plan commands are refused typed in Start and create no working file/state.
        for cmd in ["CIRCLE 0,0 5", "SAVE nowhere.scarpa", "PLOT out.svg", "LAYER LIST"] {
            type_line(&mut vcx, cmd);
            let last = shell.read_with(&vcx, |s, _| s.inbox.last().map(|e| (e.source.clone(), e.severity, e.message.clone()))).expect("refusal row");
            assert_eq!(last.0, "command line");
            assert_eq!(last.1, Severity::Error);
            assert!(last.2.contains("no plan open") && last.2.contains("NEW") && last.2.contains("OPEN") && last.2.contains("example"), "{cmd}: {last:?}");
        }
        assert!(shell.read_with(&vcx, |s, _| s.home && !s.work_plan.exists() && s.working_bytes.is_empty()));
        let refused_save = tmp.join("nowhere.scarpa");
        assert!(!refused_save.exists(), "refused SAVE in Start writes nothing");

        // NEW creates the blank A3 starter (old default) and HOME returns to Start deleting the temp copy.
        type_line(&mut vcx, "NEW");
        let blank = shell.read_with(&vcx, |s, _| (s.home, s.plan.entities.len(), s.plan.layers.len(), s.plan.sheets.len(), s.doc_path.clone(), s.dirty, s.working_bytes.clone(), s.work_plan.exists()));
        assert!(!blank.0, "NEW leaves Start");
        assert_eq!((blank.1, blank.2), (0, 1), "blank starter has no entities and layer 0");
        assert!(blank.3 >= 1, "blank starter has Layout1 sheet");
        assert_eq!(blank.4, None);
        assert!(!blank.5);
        assert!(blank.6.len() > 4 && &blank.6[..4] == b"SCMB");
        assert!(blank.7, "NEW creates a working copy temp file");
        // HOME from a dirty plan must not discard unsaved edits: confirm strip appears; N keeps.
        type_line(&mut vcx, "CIRCLE 100,100 20");
        assert!(shell.read_with(&vcx, |s, _| s.dirty && s.plan.entities.len() == 1));
        type_line(&mut vcx, "HOME");
        assert!(shell.read_with(&vcx, |s, _| matches!(s.pending_confirm.as_ref().map(|p| &p.action), Some(PendingAction::Home))));
        type_line(&mut vcx, "N");
        let kept = shell.read_with(&vcx, |s, _| (s.home, s.pending_confirm.is_some(), s.plan.entities.len(), s.dirty));
        assert_eq!(kept, (false, false, 1, true), "N cancels HOME and keeps the edited plan");
        type_line(&mut vcx, "HOME");
        type_line(&mut vcx, "Y");
        let back = shell.read_with(&vcx, |s, _| (s.home, s.working_bytes.len(), s.work_plan.exists(), s.doc_path.clone()));
        assert_eq!(back, (true, 0, false, None), "confirmed HOME returns to Start and removes the working temp file");

        // Missing recent plan: marked unavailable in UI, clicking reports typed error and stays Start.
        assert!(!missing.exists());
        let recent_focus = shell.read_with(&vcx, |s, _| focus_items(s).iter().map(|it| it.id.clone()).collect::<Vec<_>>());
        assert!(recent_focus.iter().any(|id| id == "home-recent-0") && recent_focus.iter().any(|id| id == "home-recent-1"), "{recent_focus:?}");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::HomeOpenRecent(missing.to_string_lossy().to_string()), cx));
        let err = shell.read_with(&vcx, |s, _| (s.home, s.inbox.last().map(|e| (e.source.clone(), e.severity, e.message.clone()))));
        let err = (err.0, err.1.expect("missing recent error row"));
        assert!(err.0, "missing recent stays in Start");
        assert_eq!(err.1 .0, "OPEN");
        assert_eq!(err.1 .1, Severity::Error);
        assert!(err.1 .2.contains("missing-recent.scarpa"), "{:?}", err.1);

        // Open path entry (field + Open action) opens the plan and records recent atomically.
        shell.update(&mut vcx, |s, cx| {
            s.path_input.update(cx, |p, cx| p.set_value(open_src.to_string_lossy().to_string(), None, cx));
        });
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::HomeOpenSubmit, cx));
        let opened = shell.read_with(&vcx, |s, _| (s.home, s.doc_path.clone(), s.plan.entities.len(), s.settings.recent_plans.clone()));
        assert!(!opened.0, "Open path entry leaves Start");
        assert_eq!(opened.1.as_deref(), Some(open_src.as_path()));
        assert_eq!(opened.2, 271, "opened plan loaded through the core");
        let open_str = open_src.to_string_lossy().to_string();
        assert_eq!(opened.3, vec![open_str.clone(), missing.to_string_lossy().to_string()], "open path moved to front of recent (exact dedupe)");
        let disk = prefs::load_settings(&settings_path).settings.recent_plans;
        assert_eq!(disk, opened.3, "recent plans persisted atomically on open");

        // HOME returns to Start; Clear recent clears + persists.
        type_line(&mut vcx, "HOME");
        assert!(shell.read_with(&vcx, |s, _| s.home));
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::HomeClearRecent, cx));
        assert!(shell.read_with(&vcx, |s, _| s.settings.recent_plans.is_empty()));
        assert!(prefs::load_settings(&settings_path).settings.recent_plans.is_empty(), "clear recent persisted");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Opening an example loads a held unsaved working copy (no doc_path), names the title,
    /// never modifies the shipped source, SAVE takes a new path, and overwriting the source is
    /// refused typed. Corrupt/missing examples stay on Start with typed Error Inbox rows.
    #[gpui::test]
    async fn start_state_example_open_save_as_guard_and_corrupt_missing_examples(cx: &mut TestAppContext) {
        let tmp = test_tmp("start-example");
        let settings_path = test_settings_path(&tmp, "settings.json");
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings_path.clone())).await;
        let (idx, title, source, src_bytes) = shell.read_with(&vcx, |s, _| {
            let i = s.gallery.entries.iter().position(|e| e.file == "ui0-model-sheet.scarpa").expect("ui0-model-sheet in gallery");
            let e = s.gallery.entries[i].clone();
            let p = s.gallery.resolved_path(&e);
            let bytes = fs::read(&p).unwrap();
            (i, e.title, p, bytes)
        });
        assert_eq!(title, "UI-0 — Model & Sheet");
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::HomeOpenExample(idx), cx));
        let held = shell.read_with(&vcx, |s, _| (s.home, s.doc_path.clone(), s.doc_title.clone(), s.dirty, s.doc_display_name(), s.plan.entities.len(), s.plan.sheets.len(), s.working_bytes.len() > 4));
        assert!(!held.0, "example opens into a plan working state");
        assert_eq!(held.1, None, "example working copy has no doc_path so SAVE requires Save-As");
        assert_eq!(held.2.as_deref(), Some(title.as_str()));
        assert!(!held.3, "fresh example copy is clean but unsaved");
        assert_eq!(held.4.as_deref(), Some(title.as_str()), "title names the example");
        assert_eq!(held.5, 8, "ui0-model-sheet model entities loaded");
        assert_eq!(held.6, 2, "ui0-model-sheet sheets loaded");
        assert!(held.7);
        assert_eq!(fs::read(&source).unwrap(), src_bytes, "opening the example never edits its source file");
        assert!(shell.read_with(&vcx, |s, _| s.settings.recent_plans.is_empty()), "held example is not recorded as recent until saved");

        // Explicit SAVE to the example source is refused typed and leaves the source untouched.
        type_line(&mut vcx, &format!("SAVE {}", source.display()));
        let refused = shell.read_with(&vcx, |s, _| (s.doc_path.clone(), s.inbox.last().map(|e| (e.source.clone(), e.severity, e.message.clone()))));
        let refused = (refused.0, refused.1.expect("refused SAVE row"));
        assert_eq!(refused.0, None, "source overwrite refused; still no doc_path");
        assert_eq!(refused.1 .0, "SAVE");
        assert_eq!(refused.1 .1, Severity::Error);
        assert!(refused.1 .2.contains("refusing to overwrite the shipped example"), "{:?}", refused.1);
        assert_eq!(fs::read(&source).unwrap(), src_bytes, "refused SAVE left source byte-identical");

        // SAVE to a user path works (Save-As), adopts doc_path and records recent.
        let dest = tmp.join("saved-example.scarpa");
        type_line(&mut vcx, &format!("SAVE {}", dest.display()));
        let saved = shell.read_with(&vcx, |s, _| (s.doc_path.clone(), s.dirty, s.settings.recent_plans.clone()));
        assert_eq!(saved.0.as_deref(), Some(dest.as_path()));
        assert!(!saved.1);
        assert_eq!(saved.2.first().map(String::as_str), Some(dest.to_string_lossy().as_ref()));
        assert!(fs::read(&dest).unwrap().len() > 4);
        assert_eq!(fs::read(&source).unwrap(), src_bytes, "source still unchanged after Save-As");

        // Corrupt/missing example in an explicit gallery dir: typed Error row + stays on Start.
        let examples = tmp.join("examples-bundle");
        fs::create_dir_all(&examples).unwrap();
        fs::write(examples.join("corrupt.scarpa"), b"this is not a scarpa plan").unwrap();
        let missing = examples.join("missing.scarpa");
        fs::write(
            examples.join("gallery.json"),
            r#"{"schema":"scarpa.gallery/1","examples":[
              {"file":"missing.scarpa","title":"Missing Example","subtitle":"gone","description":"not on disk","badge":"Test"},
              {"file":"corrupt.scarpa","title":"Corrupt Example","subtitle":"bad bytes","description":"invalid plan","badge":"Test"}
            ]}"#,
        )
        .unwrap();
        let settings2 = test_settings_path(&tmp, "settings2.json");
        let (shell2, mut vcx2) = open_test_shell_with_options(
            cx,
            ShellOptions {
                settings_path: Some(settings2),
                examples_dir: Some(examples.clone()),
                app_start: Some(Instant::now()),
                ..Default::default()
            },
        )
        .await;
        assert!(shell2.read_with(&vcx2, |s, _| s.home && s.gallery.entries.len() == 2));
        for (i, name) in [(0usize, "Missing Example"), (1, "Corrupt Example")] {
            shell2.update(&mut vcx2, |s, cx| s.on_ui(UiAction::HomeOpenExample(i), cx));
            let state = shell2.read_with(&vcx2, |s, _| (s.home, s.working_bytes.is_empty(), s.doc_path.clone(), s.inbox.last().map(|e| (e.source.clone(), e.severity, e.message.clone()))));
            let state = (state.0, state.1, state.2, state.3.expect("example error row"));
            assert!(state.0, "{name}: stays in Start/Home state on failure");
            assert!(state.1, "{name}: no working copy bytes created");
            assert_eq!(state.2, None);
            assert_eq!(state.3 .0, "OPEN");
            assert_eq!(state.3 .1, Severity::Error);
            assert!(state.3 .2.contains("example") && (state.3 .2.contains("missing.scarpa") || state.3 .2.contains("corrupt.scarpa")), "{name}: {:?}", state.3);
        }
        assert!(!missing.exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Missing gallery manifest falls back to raw .scarpa listing with a typed GALLERY warning;
    /// `--home` forces Start even when a valid plan path was supplied; invalid recent settings
    /// entries are ignored with a SETTINGS warning row.
    #[gpui::test]
    async fn start_state_manifest_fallback_home_flag_and_invalid_recent_warnings(cx: &mut TestAppContext) {
        let tmp = test_tmp("start-fallback");
        let raw_dir = tmp.join("raw-examples");
        fs::create_dir_all(&raw_dir).unwrap();
        fs::copy(example_plan(), raw_dir.join("raw-study.scarpa")).unwrap();
        let settings_path = test_settings_path(&tmp, "settings.json");
        let (shell, vcx) = open_test_shell_with_options(
            cx,
            ShellOptions {
                settings_path: Some(settings_path),
                examples_dir: Some(raw_dir),
                app_start: Some(Instant::now()),
                ..Default::default()
            },
        )
        .await;
        let state = shell.read_with(&vcx, |s, _| {
            (
                s.home,
                s.gallery.entries.iter().map(|e| e.title.clone()).collect::<Vec<_>>(),
                s.inbox.iter().map(|e| (e.source.clone(), e.severity, e.message.clone())).collect::<Vec<_>>(),
            )
        });
        assert!(state.0);
        assert_eq!(state.1, vec!["raw-study"], "missing manifest falls back to listing raw *.scarpa");
        assert!(state.2.iter().any(|(src, sev, msg)| src == "GALLERY" && *sev == Severity::Warning && msg.contains("manifest unavailable") && msg.contains("raw .scarpa")), "{:?}", state.2);

        // --home forces Start even with a valid plan path; OPEN still works afterwards.
        let settings2 = test_settings_path(&tmp, "settings2.json");
        let (shell2, mut vcx2) = open_test_shell_with_options(
            cx,
            ShellOptions {
                open_path: Some(example_plan()),
                home: true,
                settings_path: Some(settings2),
                app_start: Some(Instant::now()),
                ..Default::default()
            },
        )
        .await;
        let forced = shell2.read_with(&vcx2, |s, _| (s.home, s.working_bytes.is_empty(), s.work_plan.exists(), s.plan.entities.len()));
        assert!(forced.0 && forced.1 && !forced.2, "--home forces Start without loading the supplied path: {forced:?}");
        shell2.update(&mut vcx2, |s, cx| s.on_ui(UiAction::HomeOpenSubmit, cx)); // empty field -> typed error, stays Start
        let empty_err = shell2.read_with(&vcx2, |s, _| (s.home, s.inbox.last().map(|e| (e.source.clone(), e.message.clone())).unwrap_or_default()));
        assert!(empty_err.0 && empty_err.1 .0 == "OPEN" && empty_err.1 .1.contains("OPEN needs a path"), "{empty_err:?}");
        shell2.update(&mut vcx2, |s, cx| {
            s.path_input.update(cx, |p, cx| p.set_value(example_plan().to_string_lossy().to_string(), None, cx));
        });
        shell2.update(&mut vcx2, |s, cx| s.on_ui(UiAction::HomeOpenSubmit, cx));
        assert!(!shell2.read_with(&vcx2, |s, _| s.home), "OPEN path works from a --home launch");

        // Invalid recent_plans entries load honestly: ignored + SETTINGS Warning row.
        let settings3 = tmp.join("settings3.json");
        let long = "p".repeat(prefs::MAX_RECENT_PATH_CHARS + 1);
        fs::write(
            &settings3,
            format!(r#"{{"schema":"scarpa.settings/1","recent_plans":["valid.scarpa", 12, "{long}"]}}"#),
        )
        .unwrap();
        let (shell3, vcx3) = open_test_shell_with_settings(cx, None, Some(settings3)).await;
        let recent_state = shell3.read_with(&vcx3, |s, _| {
            (
                s.settings.recent_plans.clone(),
                s.inbox.iter().filter(|e| e.source == "SETTINGS" && e.severity == Severity::Warning).map(|e| e.message.clone()).collect::<Vec<_>>(),
            )
        });
        assert_eq!(recent_state.0, vec!["valid.scarpa"]);
        assert!(recent_state.1.iter().any(|m| m.contains("not a string")), "{:?}", recent_state.1);
        assert!(recent_state.1.iter().any(|m| m.contains("too long")), "{:?}", recent_state.1);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn native_window_title_uses_start_plan_and_dirty_marker() {
        assert_eq!(native_window_title(true, Some("ignored.scarpa"), "ignored", true), "Scarpa");
        assert_eq!(native_window_title(false, Some("plan.scarpa"), "ignored", false), "Scarpa — plan.scarpa");
        assert_eq!(native_window_title(false, Some("plan.scarpa"), "ignored", true), "Scarpa — plan.scarpa *");
        assert_eq!(native_window_title(false, None, "untitled", false), "Scarpa — untitled");
        assert_eq!(native_window_title(false, Some("  "), "example", true), "Scarpa — example *");
        assert_eq!(native_window_title(false, Some(""), "", false), "Scarpa — untitled");
    }

    fn redraw_window(shell: &Entity<Shell>, vcx: &mut VisualTestContext) {
        shell.update(vcx, |_, cx| cx.notify());
        vcx.run_until_parked();
        vcx.update(|window, cx| {
            window.refresh();
            let clear = window.draw(cx);
            clear.clear(cx);
        });
        vcx.run_until_parked();
    }

    /// Native OS window title follows state: Start "Scarpa", plan "Scarpa — <name>", dirty " *",
    /// and updates on NEW/OPEN/SAVE/save-as/Home/example open.
    #[gpui::test]
    async fn window_title_tracks_start_new_open_save_dirty_and_home(cx: &mut TestAppContext) {
        let tmp = test_tmp("window-title");
        let settings = test_settings_path(&tmp, "settings.json");
        let source = tmp.join("current.scarpa");
        fs::copy(example_plan(), &source).unwrap();
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings)).await;
        redraw_window(&shell, &mut vcx);
        assert_eq!(vcx.window_title().as_deref(), Some("Scarpa"), "Start/Home native title");

        type_line(&mut vcx, "NEW");
        redraw_window(&shell, &mut vcx);
        let new_name = shell.read_with(&vcx, |s, _| format!("{}.scarpa", s.plan.name));
        assert_eq!(vcx.window_title(), Some(format!("Scarpa — {new_name}")), "NEW title names the blank plan");
        assert!(!vcx.window_title().unwrap().contains('*'));

        type_line(&mut vcx, "CIRCLE 100,100 20");
        redraw_window(&shell, &mut vcx);
        assert_eq!(vcx.window_title(), Some(format!("Scarpa — {new_name} *")), "dirty edit adds dirty marker");

        let saved = tmp.join("saved.scarpa");
        type_line(&mut vcx, &format!("SAVE {}", saved.display()));
        redraw_window(&shell, &mut vcx);
        assert_eq!(vcx.window_title().as_deref(), Some("Scarpa — saved.scarpa"), "SAVE-as clears dirty marker and names destination");

        type_line(&mut vcx, "CIRCLE 120,100 20");
        redraw_window(&shell, &mut vcx);
        assert_eq!(vcx.window_title().as_deref(), Some("Scarpa — saved.scarpa *"));
        // Clean again, then OPEN another plan (clean OPEN is immediate).
        type_line(&mut vcx, "U");
        redraw_window(&shell, &mut vcx);
        assert_eq!(vcx.window_title().as_deref(), Some("Scarpa — saved.scarpa"));
        type_line(&mut vcx, &format!("OPEN {}", source.display()));
        redraw_window(&shell, &mut vcx);
        assert_eq!(vcx.window_title().as_deref(), Some("Scarpa — current.scarpa"), "OPEN names the opened file");
        type_line(&mut vcx, "CIRCLE 50,50 5");
        redraw_window(&shell, &mut vcx);
        assert_eq!(vcx.window_title().as_deref(), Some("Scarpa — current.scarpa *"));

        // Save As to a new path (typed SAVE path) updates the title and clears dirty.
        let renamed = tmp.join("renamed.scarpa");
        type_line(&mut vcx, &format!("SAVE {}", renamed.display()));
        redraw_window(&shell, &mut vcx);
        assert_eq!(vcx.window_title().as_deref(), Some("Scarpa — renamed.scarpa"));

        // HOME (clean) returns to Start title.
        type_line(&mut vcx, "HOME");
        redraw_window(&shell, &mut vcx);
        assert_eq!(vcx.window_title().as_deref(), Some("Scarpa"));

        // Opening an example names the held example in the native title.
        let idx = shell.read_with(&vcx, |s, _| s.gallery.entries.iter().position(|e| e.file == "ui0-model-sheet.scarpa").unwrap());
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::HomeOpenExample(idx), cx));
        redraw_window(&shell, &mut vcx);
        let example_title = shell.read_with(&vcx, |s, _| s.doc_title.clone().unwrap());
        assert_eq!(vcx.window_title(), Some(format!("Scarpa — {example_title}")), "example title names the example");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// CSD fallback titlebar is rendered only when `window_decorations()` is Client; hidden on
    /// Server (native Windows/macOS/cooperating Linux WMs). Controls carry window-control areas
    /// and debug bounds.
    #[gpui::test]
    async fn csd_fallback_titlebar_only_when_client_decorations(cx: &mut TestAppContext) {
        let tmp = test_tmp("csd-fallback");
        let settings = test_settings_path(&tmp, "settings.json");
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings)).await;
        clear_csd_bounds_probe();
        redraw_window(&shell, &mut vcx);
        assert!(
            csd_bounds_probe("scarpa-csd-drag").is_none()
                && csd_bounds_probe("scarpa-csd-min").is_none(),
            "no app-drawn titlebar when native Server decorations are active"
        );

        let handle = vcx.cx.windows().into_iter().next().expect("window handle");
        vcx.cx.simulate_window_decorations_change(handle, Decorations::Client { tiling: gpui::Tiling::default() });
        clear_csd_bounds_probe();
        redraw_window(&shell, &mut vcx);
        let drag = csd_bounds_probe("scarpa-csd-drag")
            .expect("CSD fallback bar renders under Client decorations");
        let min = csd_bounds_probe("scarpa-csd-min")
            .expect("missing CSD control bounds scarpa-csd-min");
        let max = csd_bounds_probe("scarpa-csd-max")
            .expect("missing CSD control bounds scarpa-csd-max");
        let close = csd_bounds_probe("scarpa-csd-close")
            .expect("missing CSD control bounds scarpa-csd-close");
        // The bar has a 1px bottom border; its children fill the 32px bar's content box.
        let bar_height = drag.size.height.as_f32() + 1.0;
        assert!((bar_height - 32.0).abs() <= 1.0, "fallback bar height: {bar_height}");
        // The CSD bar is a flex row of drag area + min + max + close.
        let bar_width = drag.size.width.as_f32()
            + min.size.width.as_f32()
            + max.size.width.as_f32()
            + close.size.width.as_f32();
        assert!(bar_width > 500.0, "fallback bar spans window width: {bar_width}");
        for (sel, b) in [
            ("scarpa-csd-min", min),
            ("scarpa-csd-max", max),
            ("scarpa-csd-close", close),
        ] {
            assert!(
                b.size.height.as_f32() >= 30.0 && b.size.height.as_f32() <= 32.0,
                "{sel} height: {:?}",
                b
            );
            assert!(b.size.width.as_f32() >= 34.0, "{sel} width: {:?}", b);
        }
        // Back to Server decorations: fallback disappears and the native bar is the only bar.
        vcx.cx.simulate_window_decorations_change(handle, Decorations::Server);
        clear_csd_bounds_probe();
        redraw_window(&shell, &mut vcx);
        assert!(
            csd_bounds_probe("scarpa-csd-drag").is_none()
                && csd_bounds_probe("scarpa-csd-min").is_none(),
            "CSD fallback hidden when Server decorations return"
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    /// First-launch health marker: after the first frame is presented (`on_next_frame` runs on
    /// the following frame), `<data-dir>/boot-ok.json` contains the exact schema/version/time
    /// JSON, nested dirs are created atomically, and it is written once per launch. Uses a
    /// per-test ShellOptions data-dir override, so no global env or real user dir is touched.
    #[gpui::test]
    async fn boot_ok_marker_written_once_after_first_frame_with_data_dir_override(cx: &mut TestAppContext) {
        let tmp = test_tmp("boot-ok-gpui");
        let settings = test_settings_path(&tmp, "settings.json");
        let data_dir = tmp.join("updates").join("nested");
        let marker = data_dir.join("boot-ok.json");
        let (shell, mut vcx) = open_test_shell_with_options(
            cx,
            ShellOptions {
                settings_path: Some(settings),
                update_data_dir: Some(data_dir.clone()),
                app_start: Some(Instant::now()),
                ..Default::default()
            },
        )
        .await;
        // First render schedules the marker callback for after the frame; it is not written during render.
        redraw_window(&shell, &mut vcx);
        assert!(!marker.exists(), "marker must wait for the first frame to be presented (on_next_frame)");
        // Simulate delivery of the next frame: the queued callback runs and writes the marker.
        let ran = vcx.update(|window, cx| window.simulate_next_frame(cx));
        assert!(ran >= 1, "first frame queued a next-frame callback");
        let raw = fs::read_to_string(&marker).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["schema"], "scarpa.update.boot-ok/1");
        assert_eq!(parsed["version"], env!("SCARPA_VERSION"));
        let at = parsed["at"].as_str().expect("at string");
        assert_eq!(at.len(), 20, "UTC ISO8601 Z timestamp: {at}");
        assert!(at.ends_with('Z') && at.as_bytes()[4] == b'-' && at.as_bytes()[10] == b'T', "{at}");
        assert_eq!(
            raw,
            format!(
                "{{\"schema\":\"scarpa.update.boot-ok/1\",\"version\":\"{}\",\"at\":\"{at}\"}}",
                env!("SCARPA_VERSION")
            ),
            "exact compact marker JSON"
        );
        assert!(lingering_temps(&data_dir).is_empty(), "no temp sibling left in data dir");

        // Write once per launch: overwrite with a sentinel, render again, deliver next frame —
        // no new callback runs and the marker is untouched.
        fs::write(&marker, "SENTINEL").unwrap();
        redraw_window(&shell, &mut vcx);
        let ran_again = vcx.update(|window, cx| window.simulate_next_frame(cx));
        assert_eq!(ran_again, 0, "boot-ok callback scheduled only on the first frame");
        assert_eq!(fs::read_to_string(&marker).unwrap(), "SENTINEL");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Native chrome request follows the active theme: applied on first render (dark default),
    /// recomputed after theme toggle / Preferences theme choice (light and back). The gpui test
    /// platform has no raw HWND (apply is a safe no-op), but the tracked style change proves the
    /// render path invokes it on startup and every set_theme.
    #[gpui::test]
    async fn native_window_chrome_tracks_theme_changes(cx: &mut TestAppContext) {
        let tmp = test_tmp("native-chrome");
        let settings = test_settings_path(&tmp, "settings.json");
        let (shell, mut vcx) = open_test_shell_with_settings(cx, None, Some(settings)).await;
        redraw_window(&shell, &mut vcx);
        let initial = shell.read_with(&vcx, |s, _| s.last_native_chrome);
        assert_eq!(initial, Some(crate::window_chrome::native_chrome(&Theme::TOKYONIGHT)));
        assert!(initial.unwrap().dark);
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::ThemeToggle, cx));
        redraw_window(&shell, &mut vcx);
        let light = shell.read_with(&vcx, |s, _| s.last_native_chrome);
        assert_eq!(light, Some(crate::window_chrome::native_chrome(&Theme::CATPPUCCIN)));
        assert!(!light.unwrap().dark);
        shell.update(&mut vcx, |s, cx| s.on_ui(UiAction::PrefSetTheme(ThemeMode::Dark), cx));
        redraw_window(&shell, &mut vcx);
        assert_eq!(
            shell.read_with(&vcx, |s, _| s.last_native_chrome),
            Some(crate::window_chrome::native_chrome(&Theme::TOKYONIGHT)),
            "Preferences theme choice re-applies native chrome"
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    fn snapshot_pending_state(shell: &Entity<Shell>, vcx: &VisualTestContext) -> (usize, bool, Option<PathBuf>, bool, Option<PendingAction>, usize) {
        shell.read_with(vcx, |s, _| {
            (
                s.plan.entities.len(),
                s.dirty,
                s.doc_path.clone(),
                s.kb_focus.is_some(),
                s.pending_confirm.as_ref().map(|p| p.action.clone()),
                s.undo_stack.len(),
            )
        })
    }
}
