//! Native window-frame theming.
//!
//! Windows: ask DWM to render the native caption in the app's theme colours
//! (`DWMWA_USE_IMMERSIVE_DARK_MODE` 20 with the pre-20H1 attribute 19 fallback, plus
//! Windows 11 `DWMWA_CAPTION_COLOR` 35 / `DWMWA_TEXT_COLOR` 36 / optional
//! `DWMWA_BORDER_COLOR` 34). Best-effort: any failure or missing handle is ignored.
//!
//! macOS and Linux: the native titlebar follows the system/WM theme; there is no
//! per-app recolour (documented as deferred in `docs/research/ui0-build.md`).

use gpui::Window;

use crate::theme::Theme;

/// Convert an sRGB `0xRRGGBB` token to a Win32 `COLORREF` (`0x00BBGGRR`).
pub fn colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    (b << 16) | (g << 8) | r
}

/// Theme-derived native window chrome: dark-mode flag + `COLORREF` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeChrome {
    pub dark: bool,
    /// Caption bar background.
    pub caption: u32,
    /// Caption text / control glyph colour.
    pub text: u32,
    /// Window border colour (Windows 11 accent/edge).
    pub border: u32,
}

/// Map app theme tokens to native caption colours:
/// dark Tokyonight (`chrome` bg #1e2030, `ink` fg #c0caf5, `border` #3b4261);
/// light Catppuccin (`chrome` base #e6e9ef, `ink` text #4c4f69, `border` #bcc0cc).
pub fn native_chrome(theme: &Theme) -> NativeChrome {
    NativeChrome {
        dark: theme.is_dark(),
        caption: colorref(theme.chrome),
        text: colorref(theme.ink),
        border: colorref(theme.border),
    }
}

#[cfg(windows)]
pub fn apply_native_chrome(window: &Window, chrome: NativeChrome) {
    use std::ffi::c_void;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_USE_IMMERSIVE_DARK_MODE_PRE_20H1: u32 = 19;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: *mut c_void, attr: u32, pv: *const c_void, size: u32) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowPos(
            hwnd: *mut c_void,
            insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }

    // `Window` also has an inherent `window_handle() -> AnyWindowHandle`; call the trait method.
    let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else { return };
    let hwnd = win32.hwnd.get() as *mut c_void;
    let attr_size = std::mem::size_of::<u32>() as u32;

    let dark: i32 = i32::from(chrome.dark);
    let dark_hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            attr_size,
        )
    };
    if dark_hr < 0 {
        // Older Windows 10 builds only know attribute 19. Ignore failures either way.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE_PRE_20H1,
                &dark as *const i32 as *const c_void,
                attr_size,
            );
        }
    }
    // Windows 11 caption/text/border colours; Windows 10 returns E_INVALIDARG (ignored).
    let caption = chrome.caption;
    let text = chrome.text;
    let border = chrome.border;
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &caption as *const u32 as *const c_void, attr_size);
        DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR, &text as *const u32 as *const c_void, attr_size);
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border as *const u32 as *const c_void, attr_size);
        // Ask the non-client frame to repaint so live theme switches take effect immediately.
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

#[cfg(not(windows))]
pub fn apply_native_chrome(_window: &Window, _chrome: NativeChrome) {
    // macOS/Linux: native titlebar follows the system/WM theme; no per-app recolour.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeMode;

    #[test]
    fn colorref_conversion_swaps_rgb_to_00bbggrr() {
        assert_eq!(colorref(0x000000), 0x000000);
        assert_eq!(colorref(0xffffff), 0x00ff_ffff, "COLORREF high byte stays zero");
        assert_eq!(colorref(0xff0000), 0x0000_00ff);
        assert_eq!(colorref(0x00ff00), 0x0000_ff00);
        assert_eq!(colorref(0x0000ff), 0x00ff_0000);
        assert_eq!(colorref(0x1e2030), 0x0030_201e);
        assert_eq!(colorref(0xc0caf5), 0x00f5_cac0);
    }

    #[test]
    fn native_chrome_dark_flag_and_theme_token_mapping() {
        let dark = native_chrome(&Theme::for_mode(ThemeMode::Dark));
        assert!(dark.dark);
        assert_eq!(dark.caption, colorref(0x1e2030), "Tokyonight chrome bg");
        assert_eq!(dark.text, colorref(0xc0caf5), "Tokyonight ink");
        assert_eq!(dark.border, colorref(0x3b4261), "Tokyonight border");
        assert_eq!(dark.caption, 0x0030_201e);
        assert_eq!(dark.text, 0x00f5_cac0);

        let light = native_chrome(&Theme::for_mode(ThemeMode::Light));
        assert!(!light.dark);
        assert_eq!(light.caption, colorref(0xe6e9ef), "Catppuccin chrome/base");
        assert_eq!(light.text, colorref(0x4c4f69), "Catppuccin ink/text");
        assert_eq!(light.border, colorref(0xbcc0cc), "Catppuccin border");
        assert_eq!(light.caption, 0x00ef_e9e6);
        assert_eq!(light.text, 0x0069_4f4c);
        assert_ne!(dark, light);
    }
}
