//! Colours for the Windows light and dark app themes, and the system settings
//! that change the look.

use std::sync::OnceLock;

use windows::core::{BOOL, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

use crate::win::wide;

/// A DWORD of the current user's theme settings.
fn personalize(value: &str) -> Option<u32> {
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value = wide(value);
    let mut data = 0u32;
    let mut size = 4u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}

static FORCED: OnceLock<bool> = OnceLock::new();

/// Lets a test instance show one theme without changing Windows.
pub fn force_dark(dark: bool) {
    let _ = FORCED.set(dark);
}

pub fn system_dark() -> bool {
    FORCED
        .get()
        .copied()
        .unwrap_or_else(|| personalize("AppsUseLightTheme") == Some(0))
}

pub fn transparency_enabled() -> bool {
    personalize("EnableTransparency") != Some(0)
}

/// Windows' "Animation effects" setting.
pub fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut on as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || on.as_bool()
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

/// The glass itself and what is written on it.
pub struct Theme {
    pub dark: bool,
    /// Without transparency effects, a plain background.
    pub translucent: bool,
    pub background: D2D1_COLOR_F,
    /// Colour and amount of the frost over the screen behind.
    pub tint: D2D1_COLOR_F,
    pub saturation: f32,
    pub brightness: f32,
    pub text: D2D1_COLOR_F,
    pub secondary: D2D1_COLOR_F,
    /// The soft fill of the search field, the segmented track and the bar.
    pub surface: D2D1_COLOR_F,
    /// How much the selected segment's bubble whitens what is under it.
    pub bubble: f32,
    /// The same for the grid's and the category bar's selection; below zero it
    /// darkens instead.
    pub mark: f32,
    pub sheet: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    /// The one edge: around the panel and what floats over it.
    pub line: D2D1_COLOR_F,
    pub scrollbar: D2D1_COLOR_F,
}

impl Theme {
    /// `translucent` lets the screen behind show through.
    pub fn new(dark: bool, translucent: bool) -> Self {
        if dark {
            Theme {
                dark,
                translucent,
                background: rgba(36, 36, 40, 1.0),
                // Calm enough that nothing behind competes with what is on it.
                tint: rgba(36, 36, 40, 0.86),
                saturation: 1.2,
                brightness: 0.9,
                text: rgba(255, 255, 255, 1.0),
                secondary: rgba(235, 235, 245, 0.80),
                surface: rgba(255, 255, 255, 0.08),
                bubble: 0.16,
                mark: 0.12,
                sheet: rgba(48, 48, 54, 0.96),
                accent: rgba(10, 132, 255, 1.0),
                line: rgba(255, 255, 255, 0.14),
                scrollbar: rgba(255, 255, 255, 0.35),
            }
        } else {
            Theme {
                dark,
                translucent,
                background: rgba(248, 248, 250, 1.0),
                // White frosted glass.
                tint: rgba(249, 249, 251, 0.86),
                saturation: 1.3,
                brightness: 1.02,
                text: rgba(12, 12, 14, 1.0),
                secondary: rgba(52, 52, 60, 0.90),
                surface: rgba(0, 0, 0, 0.055),
                bubble: 0.98,
                mark: -0.075,
                sheet: rgba(251, 251, 253, 0.96),
                accent: rgba(0, 122, 255, 1.0),
                line: rgba(0, 0, 0, 0.10),
                scrollbar: rgba(0, 0, 0, 0.28),
            }
        }
    }
}
