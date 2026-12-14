//! Window effects: a main window that lets the desktop show through its
//! background, with Windows 11's own compositor materials (Acrylic, Mica,
//! Mica Alt) behind it.
//!
//! Two halves, kept apart:
//!
//! - **What gets painted.** [`Surfaces`] turns the palette and the settings
//!   into the fills of the three background surfaces: the page behind
//!   everything, the sidebar and side panels, and the player bar. Only these
//!   fills lose opacity. The palette itself is never made translucent, so
//!   text, icons, artwork and controls that are drawn in a palette colour
//!   (the play button's glyph is drawn in `window`) keep theirs.
//! - **What the compositor does behind it.** [`Native`] asks DWM for the
//!   material behind a window whose framebuffer has an alpha channel. All of
//!   it is the documented `DwmSetWindowAttribute`; there is no screen
//!   capture, no blur of our own and no repaint on a timer.
//!
//! The window's alpha channel is chosen when the GL surface is created, so
//! turning effects on or off replaces the native window, the way the custom
//! title bar switch does, while the material, the opacities and the tint
//! apply on the next frame.

use egui::Color32;
use serde::{Deserialize, Serialize};

/// What the compositor puts behind the see-through parts of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    /// The windows and desktop behind, unblurred. Works on Windows 10 too.
    Transparent,
    /// Frosted glass: what is behind the window, blurred
    /// (`DWMSBT_TRANSIENTWINDOW`).
    #[default]
    Acrylic,
    /// The desktop wallpaper, blurred and tinted (`DWMSBT_MAINWINDOW`). It
    /// shows the wallpaper, never the windows behind.
    Mica,
    /// Mica with more of the wallpaper's colour (`DWMSBT_TABBEDWINDOW`).
    MicaAlt,
}

impl Material {
    pub const ALL: [Self; 4] = [Self::Transparent, Self::Acrylic, Self::Mica, Self::MicaAlt];

    /// Whether DWM has to draw something behind the window for it.
    pub fn needs_backdrop(self) -> bool {
        self != Self::Transparent
    }
}

/// The Window effects settings, saved in `settings.json` as
/// `window_effects`. Every field has a default, so a file from before this
/// existed, or one that leaves fields out, still loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowEffects {
    /// Off is Spotifast's own opaque window, exactly as before.
    pub enabled: bool,
    pub material: Material,
    /// The page behind everything, 0.0 (clear) to 1.0 (the theme's colour).
    pub background_opacity: f32,
    /// The library sidebar and the queue, lyrics and friends panels.
    pub sidebar_opacity: f32,
    pub player_bar_opacity: f32,
    /// A colour for the background surfaces in place of the theme's, as
    /// sRGB. `None` keeps the theme's own window and panel colours.
    pub tint: Option<[u8; 3]>,
}

impl Default for WindowEffects {
    fn default() -> Self {
        Self {
            enabled: false,
            material: Material::Acrylic,
            background_opacity: 0.45,
            sidebar_opacity: 0.30,
            player_bar_opacity: 0.60,
            tint: None,
        }
    }
}

impl WindowEffects {
    /// Back to the defaults, keeping whether effects are on: Restore
    /// defaults tunes the look, it does not switch the window back.
    pub fn restore_defaults(&mut self) {
        *self = Self {
            enabled: self.enabled,
            ..Self::default()
        };
    }

    /// The same settings with every opacity in 0..=1, whatever a
    /// hand-edited file said.
    pub fn clamped(&self) -> Self {
        let unit = |value: f32| {
            if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                1.0
            }
        };
        Self {
            background_opacity: unit(self.background_opacity),
            sidebar_opacity: unit(self.sidebar_opacity),
            player_bar_opacity: unit(self.player_bar_opacity),
            ..self.clone()
        }
    }
}

/// Whether this build can show the desktop through the main window at all.
/// Only Windows does so far; elsewhere the settings stay hidden and the
/// window stays opaque.
pub const fn platform_supported() -> bool {
    cfg!(windows)
}

/// Whether Windows' own Transparency effects switch (Personalization,
/// Colors) is off. DWM then paints its materials as a plain colour; the
/// see-through itself still works. One registry read, made only while the
/// Window effects settings are on screen.
pub fn system_transparency_off() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::{
            HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW,
        };
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let value = wide("EnableTransparency");
        let mut data: u32 = 1;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: both names are NUL-terminated UTF-16, and `data` has room
        // for the DWORD the flags restrict the value to.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&raw mut data).cast(),
                &mut size,
            )
        };
        status == 0 && data == 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// One background surface: a colour and how much of it to paint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// The surface's colour at full opacity: the theme's, or the tint.
    pub base: Color32,
    pub opacity: f32,
}

impl Surface {
    const fn solid(base: Color32) -> Self {
        Self { base, opacity: 1.0 }
    }

    /// What to fill the surface with. At full opacity this is `base`
    /// exactly, so the opaque window paints what it always did.
    pub fn fill(self) -> Color32 {
        self.apply(self.base)
    }

    /// `color`, painted as this surface: a colour mixed from `base` (the
    /// player bar's cover tint) keeps the surface's see-through.
    pub fn apply(self, color: Color32) -> Color32 {
        if self.opacity >= 1.0 {
            color
        } else {
            // Color32 is premultiplied, so scaling every channel scales the
            // coverage and keeps the colour.
            color.gamma_multiply(self.opacity.max(0.0))
        }
    }

    pub fn see_through(self) -> bool {
        self.opacity < 1.0
    }
}

/// The background fills of the main window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surfaces {
    /// Behind every page, and under the header's wash.
    pub window: Surface,
    /// The library sidebar and the queue, lyrics and friends panels.
    pub sidebar: Surface,
    pub player_bar: Surface,
}

impl Surfaces {
    /// The palette's own window and panel colours, fully opaque.
    pub fn opaque(palette: &crate::theme::Palette) -> Self {
        Self {
            window: Surface::solid(palette.window),
            sidebar: Surface::solid(palette.panel),
            player_bar: Surface::solid(palette.panel),
        }
    }

    /// The fills for `palette` with `effects`, when `active` (the window
    /// was made see-through). Inactive, it is [`Surfaces::opaque`].
    pub fn new(palette: &crate::theme::Palette, effects: &WindowEffects, active: bool) -> Self {
        if !active {
            return Self::opaque(palette);
        }
        let effects = effects.clamped();
        let tint = effects.tint.map(|[r, g, b]| Color32::from_rgb(r, g, b));
        let surface = |theme: Color32, opacity: f32| Surface {
            base: tint.unwrap_or(theme),
            opacity,
        };
        Self {
            window: surface(palette.window, effects.background_opacity),
            sidebar: surface(palette.panel, effects.sidebar_opacity),
            player_bar: surface(palette.panel, effects.player_bar_opacity),
        }
    }
}

/// What the native window should look like, as [`Native::sync`] applies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub material: Material,
    /// The material's light or dark variant, after the palette.
    pub dark: bool,
}

/// What became of the last request to the compositor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    /// Nothing has been asked yet, or the window is opaque.
    #[default]
    Unknown,
    /// DWM draws the material.
    Applied,
    /// This Windows has no system backdrops (before Windows 11 22H2): the
    /// window is see-through without a material behind it.
    Unsupported,
}

/// The main window's compositor state: one per native window, owned by
/// the shell beside the window it belongs to.
#[derive(Debug, Default)]
pub struct Native {
    #[cfg(windows)]
    hwnd: Option<windows_sys::Win32::Foundation::HWND>,
    applied: Option<Wanted>,
    backdrop: Backdrop,
}

impl Native {
    /// For the window behind `handle`; other platforms keep nothing.
    pub fn new(handle: Option<raw_window_handle::RawWindowHandle>) -> Self {
        #[cfg(windows)]
        {
            let hwnd = match handle {
                Some(raw_window_handle::RawWindowHandle::Win32(window)) => {
                    Some(window.hwnd.get() as windows_sys::Win32::Foundation::HWND)
                }
                _ => None,
            };
            Self {
                hwnd,
                ..Self::default()
            }
        }
        #[cfg(not(windows))]
        {
            let _ = handle;
            Self::default()
        }
    }

    /// Asks the compositor for `wanted` when it differs from what it was
    /// last asked for. Called every frame; it does nothing until something
    /// changes, so an idle window makes no calls.
    pub fn sync(&mut self, wanted: Option<Wanted>) -> Backdrop {
        if self.applied == wanted {
            return self.backdrop;
        }
        self.backdrop = imp::apply(self, wanted);
        self.applied = wanted;
        self.backdrop
    }
}

#[cfg(windows)]
mod imp {
    use super::{Backdrop, Material, Native, Wanted};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW,
        DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
    };

    fn set(hwnd: windows_sys::Win32::Foundation::HWND, attribute: i32, value: i32) -> i32 {
        // SAFETY: `hwnd` is the live window this state belongs to, on its
        // own thread, and the value is a 4-byte integer, as both attributes
        // take.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attribute as u32,
                (&raw const value).cast(),
                size_of::<i32>() as u32,
            )
        }
    }

    pub(super) fn apply(native: &Native, wanted: Option<Wanted>) -> Backdrop {
        let Some(hwnd) = native.hwnd else {
            return Backdrop::Unknown;
        };
        let Some(wanted) = wanted else {
            // Effects off: the window is opaque and recreated without an
            // alpha channel, so nothing is left to undo. Clear the material
            // in case this window outlives the setting.
            if native.applied.is_some() {
                set(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE);
            }
            return Backdrop::Unknown;
        };
        // The material's own light or dark tint follows the palette rather
        // than the system, so a dark theme in light mode gets dark glass.
        // The native title bar, where there is one, follows it too.
        let dark = set(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(wanted.dark));
        let backdrop = match wanted.material {
            Material::Transparent => DWMSBT_NONE,
            Material::Acrylic => DWMSBT_TRANSIENTWINDOW,
            Material::Mica => DWMSBT_MAINWINDOW,
            Material::MicaAlt => DWMSBT_TABBEDWINDOW,
        };
        let result = set(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, backdrop);
        log::info!(
            "Window effects: {:?}, dark {}: backdrop 0x{result:08x}, dark mode 0x{dark:08x}",
            wanted.material,
            wanted.dark,
        );
        // Windows before 11 22H2 refuses the attribute (E_INVALIDARG).
        // Transparent asks for no material, so it works everywhere.
        if result >= 0 || !wanted.material.needs_backdrop() {
            Backdrop::Applied
        } else {
            Backdrop::Unsupported
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Backdrop, Native, Wanted};

    pub(super) fn apply(_native: &Native, _wanted: Option<Wanted>) -> Backdrop {
        Backdrop::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Palette;

    #[test]
    fn inactive_effects_paint_the_palette_exactly() {
        let palette = Palette::dark();
        let effects = WindowEffects {
            enabled: true,
            ..WindowEffects::default()
        };
        let surfaces = Surfaces::new(&palette, &effects, false);
        assert_eq!(surfaces.window.fill(), palette.window);
        assert_eq!(surfaces.sidebar.fill(), palette.panel);
        assert_eq!(surfaces.player_bar.fill(), palette.panel);
        assert!(!surfaces.window.see_through());
    }

    #[test]
    fn each_surface_takes_its_own_opacity() {
        let palette = Palette::dark();
        let effects = WindowEffects {
            enabled: true,
            background_opacity: 0.5,
            sidebar_opacity: 0.25,
            player_bar_opacity: 1.0,
            ..WindowEffects::default()
        };
        let surfaces = Surfaces::new(&palette, &effects, true);
        assert_eq!(surfaces.window.fill().a(), 128);
        assert_eq!(surfaces.sidebar.fill().a(), 64);
        assert_eq!(surfaces.player_bar.fill(), palette.panel);
        // The colour stays the theme's: unmultiplied it is the same.
        let [r, g, b, _] = surfaces.window.fill().to_srgba_unmultiplied();
        let [wr, wg, wb, _] = palette.window.to_srgba_unmultiplied();
        assert!(r.abs_diff(wr) <= 2 && g.abs_diff(wg) <= 2 && b.abs_diff(wb) <= 2);
    }

    #[test]
    fn the_palette_itself_is_never_made_see_through() {
        // The play button's glyph is drawn in `window`; only the fills may
        // lose opacity.
        let palette = Palette::light();
        let effects = WindowEffects {
            enabled: true,
            background_opacity: 0.0,
            ..WindowEffects::default()
        };
        let _ = Surfaces::new(&palette, &effects, true);
        assert_eq!(palette.window.a(), 255);
    }

    #[test]
    fn a_tint_replaces_the_theme_colour_of_every_surface() {
        let palette = Palette::dark();
        let effects = WindowEffects {
            enabled: true,
            tint: Some([0x1e, 0x1e, 0x2e]),
            ..WindowEffects::default()
        };
        let surfaces = Surfaces::new(&palette, &effects, true);
        let tint = Color32::from_rgb(0x1e, 0x1e, 0x2e);
        assert_eq!(surfaces.window.base, tint);
        assert_eq!(surfaces.sidebar.base, tint);
        assert_eq!(surfaces.player_bar.base, tint);
    }

    #[test]
    fn hand_edited_opacities_are_kept_in_range() {
        let effects = WindowEffects {
            background_opacity: 7.0,
            sidebar_opacity: -1.0,
            player_bar_opacity: f32::NAN,
            ..WindowEffects::default()
        }
        .clamped();
        assert_eq!(effects.background_opacity, 1.0);
        assert_eq!(effects.sidebar_opacity, 0.0);
        assert_eq!(effects.player_bar_opacity, 1.0);
    }

    #[test]
    fn restoring_defaults_keeps_effects_on() {
        let mut effects = WindowEffects {
            enabled: true,
            material: Material::Mica,
            background_opacity: 0.9,
            tint: Some([1, 2, 3]),
            ..WindowEffects::default()
        };
        effects.restore_defaults();
        assert!(effects.enabled);
        assert_eq!(effects.material, Material::Acrylic);
        assert_eq!(effects.tint, None);
        assert_eq!(effects.background_opacity, 0.45);
    }

    #[test]
    fn older_settings_files_load_with_effects_off() {
        let effects: WindowEffects = serde_json::from_str("{}").unwrap();
        assert_eq!(effects, WindowEffects::default());
        assert!(!effects.enabled);
        let partial: WindowEffects =
            serde_json::from_str(r#"{"enabled":true,"material":"mica_alt"}"#).unwrap();
        assert!(partial.enabled);
        assert_eq!(partial.material, Material::MicaAlt);
        assert_eq!(partial.sidebar_opacity, 0.30);
    }

    #[test]
    fn a_native_window_is_asked_only_when_something_changes() {
        let mut native = Native::default();
        let wanted = Some(Wanted {
            material: Material::Acrylic,
            dark: true,
        });
        native.sync(wanted);
        assert_eq!(native.applied, wanted);
        // Without a window handle nothing is applied, but the request is
        // remembered so the next frame does not ask again.
        assert_eq!(native.sync(wanted), Backdrop::Unknown);
    }
}
