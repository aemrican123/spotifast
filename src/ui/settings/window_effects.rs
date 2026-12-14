//! Settings, Window effects: the see-through main window and the material
//! behind it (src/window_effects.rs). Windows only; the section is not
//! drawn where the platform has no such window.

use super::{RowText, filtered_note, filtered_row, section, section_matches, setting_slider};
use crate::app::App;
use crate::i18n::{Locale, gettext};
use crate::model::Action;
use crate::theme::{self, Palette};
use crate::ui::widgets;
use crate::window_effects::{Backdrop, Material};
use std::borrow::Cow;

fn material_label(locale: Locale, material: Material) -> Cow<'static, str> {
    match material {
        Material::Transparent => gettext(locale, "Transparent"),
        Material::Acrylic => gettext(locale, "Acrylic"),
        Material::Mica => gettext(locale, "Mica"),
        Material::MicaAlt => gettext(locale, "Mica Alt"),
    }
}

fn material_detail(locale: Locale, material: Material, backdrop: Backdrop) -> Cow<'static, str> {
    if backdrop == Backdrop::Unsupported && material.needs_backdrop() {
        return gettext(
            locale,
            "This version of Windows has no Acrylic or Mica (they need Windows 11 version 22H2 or later), so the window is see-through without blur.",
        );
    }
    match material {
        Material::Transparent => gettext(
            locale,
            "The windows and desktop behind show through, without blur.",
        ),
        Material::Acrylic => gettext(
            locale,
            "Frosted glass: the windows behind, blurred. Windows sets the blur's strength.",
        ),
        Material::Mica | Material::MicaAlt => gettext(
            locale,
            "Your wallpaper, blurred, never the windows behind. Windows sets its strength.",
        ),
    }
}

/// An opacity as a 0 to 100% slider. Returns whether it moved.
fn opacity_slider(ui: &mut egui::Ui, palette: &Palette, opacity: &mut f32) -> bool {
    let mut percent = (*opacity * 100.0).round();
    let moved = setting_slider(
        ui,
        palette,
        &mut percent,
        0.0..=100.0,
        |slider| slider.step_by(1.0),
        |value| value.suffix("%").speed(1.0).fixed_decimals(0),
    )
    .changed();
    if moved {
        *opacity = (percent / 100.0).clamp(0.0, 1.0);
    }
    moved
}

/// The Window effects section. Returns whether a setting changed; the
/// switch itself goes through [`Action::SetWindowEffects`], since it
/// replaces the native window.
pub(super) fn show(
    app: &mut App,
    ui: &mut egui::Ui,
    palette: &Palette,
    needle: &str,
    any_visible: &mut bool,
) -> bool {
    if !crate::window_effects::platform_supported() {
        return false;
    }
    let locale = app.locale;
    let effects = app.settings.window_effects.clone();
    let enabled = effects.enabled;
    let title = gettext(locale, "Window effects");
    let system_off = enabled
        && effects.material.needs_backdrop()
        && crate::window_effects::system_transparency_off();
    let rows = [
        RowText::new(
            gettext(locale, "See-through window"),
            gettext(
                locale,
                "Let the desktop show through Spotifast's background. Text, covers and controls stay opaque.",
            ),
        ),
        RowText::new(
            gettext(locale, "Material"),
            material_detail(locale, effects.material, app.effects_backdrop),
        )
        .when(enabled),
        RowText::new(
            gettext(locale, "Background opacity"),
            gettext(locale, "The page behind everything."),
        )
        .when(enabled),
        RowText::new(
            gettext(locale, "Sidebar opacity"),
            gettext(
                locale,
                "The library sidebar, and the queue, lyrics and friends panels.",
            ),
        )
        .when(enabled),
        RowText::new(
            gettext(locale, "Player bar opacity"),
            gettext(locale, "The bar with the playback controls."),
        )
        .when(enabled),
        RowText::new(
            gettext(locale, "Background tint"),
            gettext(
                locale,
                "One colour for these surfaces in place of the theme's. It tints Spotifast's own layer; the material's colour comes from Windows.",
            ),
        )
        .when(enabled),
        RowText::new(
            gettext(locale, "Restore defaults"),
            gettext(
                locale,
                "Acrylic, with the background at 45%, the sidebar at 30% and the player bar at 60%, in the theme's colours.",
            ),
        )
        .when(enabled),
        RowText::new(
            gettext(locale, "Transparency effects are off in Windows"),
            gettext(
                locale,
                "Windows shows a plain colour in place of the material. Turn on Transparency effects in Windows Settings, Personalization, Colors.",
            ),
        )
        .when(system_off),
    ];
    if !section_matches(needle, &title, &rows) {
        return false;
    }
    *any_visible = true;
    let mut changed = false;
    section(ui, palette, &title, |ui| {
        filtered_row(ui, palette, needle, &title, &rows[0], |ui| {
            let mut on = enabled;
            if widgets::switch(ui, palette, &rows[0].title, &mut on).changed() {
                app.actions.push(Action::SetWindowEffects(on));
            }
        });
        filtered_note(ui, palette, needle, &title, &rows[7]);
        filtered_row(ui, palette, needle, &title, &rows[1], |ui| {
            let selected = material_label(locale, effects.material);
            let response = egui::ComboBox::from_id_salt("window_effects_material")
                .selected_text(selected.as_ref())
                .width(160.0_f32.min(ui.available_width()))
                .show_ui(ui, |ui| {
                    for material in Material::ALL {
                        if ui
                            .selectable_label(
                                effects.material == material,
                                material_label(locale, material).as_ref(),
                            )
                            .clicked()
                            && effects.material != material
                        {
                            app.settings.window_effects.material = material;
                            changed = true;
                        }
                    }
                });
            response.response.widget_info(|| {
                let mut info = egui::WidgetInfo::labeled(
                    egui::Role::ComboBox,
                    ui.is_enabled(),
                    rows[1].title.as_ref(),
                );
                info.current_text_value = Some(selected.to_string());
                info
            });
        });
        let sliders = [
            (2, &mut app.settings.window_effects.background_opacity),
            (3, &mut app.settings.window_effects.sidebar_opacity),
            (4, &mut app.settings.window_effects.player_bar_opacity),
        ];
        for (row, opacity) in sliders {
            filtered_row(ui, palette, needle, &title, &rows[row], |ui| {
                changed |= opacity_slider(ui, palette, opacity);
            });
        }
        filtered_row(ui, palette, needle, &title, &rows[5], |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let tint = &mut app.settings.window_effects.tint;
                if tint.is_some()
                    && theme::soft_button(
                        ui,
                        palette,
                        None,
                        &gettext(locale, "Theme colours"),
                        false,
                    )
                    .clicked()
                {
                    *tint = None;
                    changed = true;
                }
                // Until one is chosen the button shows the theme's own.
                let [r, g, b, _] = palette.window.to_opaque().to_srgba_unmultiplied();
                let mut rgb = tint.unwrap_or([r, g, b]);
                if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                    *tint = Some(rgb);
                    changed = true;
                }
            });
        });
        filtered_row(ui, palette, needle, &title, &rows[6], |ui| {
            if theme::soft_button(ui, palette, None, &rows[6].title, false).clicked() {
                app.settings.window_effects.restore_defaults();
                changed = true;
            }
        });
    });
    changed
}
