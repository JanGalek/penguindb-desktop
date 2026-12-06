use super::form_field;
use crate::native_ui::MUTED;
use crate::profiles::EnvironmentProfile;
use eframe::egui;

pub(in crate::native_ui) fn profile_editor(
    ui: &mut egui::Ui,
    profile: &mut EnvironmentProfile,
) -> bool {
    let mut changed = false;
    let mut fields = |ui: &mut egui::Ui, field: usize| {
        let (label, value, multiline) = match field {
            0 => ("Profile name", &mut profile.name, false),
            1 => ("Extra launch arguments", &mut profile.arguments, false),
            2 => ("Environment · KEY=VALUE", &mut profile.environment, true),
            3 => (
                "Wrapper commands · one per line",
                &mut profile.wrappers,
                true,
            ),
            _ => unreachable!("only the four profile fields are rendered"),
        };
        let editor = if multiline {
            egui::TextEdit::multiline(value).desired_rows(8)
        } else {
            egui::TextEdit::singleline(value)
        };
        changed |= form_field(
            ui,
            egui::RichText::new(label).size(12.0).color(MUTED),
            editor.desired_width(f32::INFINITY),
        )
        .changed();
    };
    if ui.available_width() >= 620.0 {
        for row in [0, 2] {
            ui.columns(2, |columns| {
                fields(&mut columns[0], row);
                fields(&mut columns[1], row + 1);
            });
            ui.add_space(10.0);
        }
    } else {
        for field in 0..4 {
            fields(ui, field);
            ui.add_space(10.0);
        }
    }
    changed
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/profile_editor.rs"]
mod tests;
