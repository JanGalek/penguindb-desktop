use eframe::egui;

pub(in crate::native_ui) fn dialog<'open>(
    context: &egui::Context,
    title: impl Into<egui::WidgetText>,
) -> egui::Window<'open> {
    egui::Window::new(title).constrain_to(context.content_rect().shrink(8.0))
}
