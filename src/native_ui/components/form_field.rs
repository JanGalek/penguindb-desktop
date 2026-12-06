use eframe::egui;

pub(in crate::native_ui) fn form_field(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    editor: egui::TextEdit<'_>,
) -> egui::Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(label);
        ui.add(editor)
    })
    .inner
}
