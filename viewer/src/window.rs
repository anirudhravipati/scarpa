//! RQ-037 / RQ-181 — the interactive window host (winit 0.31 + wgpu surface)
//! and the headless scripted host. Blood (`src/viewer_window.blood`) drives
//! the loop and owns the handler; this module only pumps raw window events
//! into a byte buffer, paces frames, runs the async `HoverPicker`, paints the
//! frame through the one `encode_frame(target_view)` and writes shot PNGs.
//! Contract: docs/phase10-window-contract.md §4.
//!
//! Skeleton: the exports exist so the Blood side links; the host is built in
//! the following commits.

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_open(_request: *const u8, _request_len: usize, _scene: *const u8, _scene_len: usize) -> i32 {
    eprintln!("scarpa view: window host is not built yet");
    2
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_poll(_buf: *mut u8, _cap: usize) -> i32 {
    -2
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_frame_begin(_buf: *mut u8, _cap: usize) -> i32 {
    -2
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_paint(_request: *const u8, _request_len: usize, _target: i32) -> i32 {
    2
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_shot(_png_path: *const u8, _png_len: usize, _sidecar_path: *const u8, _sidecar_len: usize, _meta: *const u8, _meta_len: usize) -> i32 {
    2
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_window_close() -> i32 {
    0
}
