use crate::profiles::EnvironmentProfile;
use eframe::egui;

pub(in crate::native_ui) fn profile_picker(
    ui: &mut egui::Ui,
    id: egui::IdSalt,
    selected: &mut Option<String>,
    profiles: &[EnvironmentProfile],
    empty_label: &str,
) -> egui::Response {
    let name = selected
        .as_deref()
        .and_then(|id| profiles.iter().find(|profile| profile.id == id))
        .map_or(empty_label, |profile| profile.name.as_str());
    let combo = egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .selected_text(name)
        .truncate()
        .show_ui(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            let mut changed = ui.selectable_value(selected, None, empty_label).changed();
            for profile in profiles {
                changed |= ui
                    .selectable_value(selected, Some(profile.id.clone()), &profile.name)
                    .on_hover_text(&profile.name)
                    .changed();
            }
            changed
        });
    let mut response = combo.response.on_hover_text(name);
    if combo.inner == Some(true) {
        response.mark_changed();
    }
    response
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/profile_picker.rs"]
mod tests;
