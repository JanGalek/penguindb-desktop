use eframe::egui;

pub(in crate::native_ui) fn form_field(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    editor: egui::TextEdit<'_>,
) -> egui::Response {
    ui.label(label);
    ui.add(editor)
}
