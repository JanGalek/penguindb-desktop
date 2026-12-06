use eframe::egui;

pub(in crate::native_ui) fn dialog<'open>(
    context: &egui::Context,
    title: impl Into<egui::WidgetText>,
) -> egui::Window<'open> {
    egui::Window::new(title.into().size(18.0))
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(context.content_rect().center())
        .constrain_to(context.content_rect().shrink(8.0))
}

pub(in crate::native_ui) enum ConfirmationAction {
    Confirm,
    Cancel,
}

pub(in crate::native_ui) fn confirmation_actions(
    ui: &mut egui::Ui,
    confirm: egui::Button<'_>,
    enabled: bool,
) -> Option<ConfirmationAction> {
    ui.horizontal(|ui| {
        let confirmed = ui.add_enabled(enabled, confirm).clicked();
        let cancelled = ui.button("Cancel").clicked();
        if confirmed {
            Some(ConfirmationAction::Confirm)
        } else if cancelled {
            Some(ConfirmationAction::Cancel)
        } else {
            None
        }
    })
    .inner
}

pub(in crate::native_ui) fn result_dialog(
    context: &egui::Context,
    title: &str,
    result: &Result<String, String>,
) -> bool {
    let mut open = true;
    let mut close = false;
    dialog(context, title)
        .open(&mut open)
        .collapsible(false)
        .default_width(640.0)
        .show(context, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            egui::ScrollArea::vertical()
                .id_salt("operation-result")
                .max_height((context.content_rect().height() * 0.6).min(400.0))
                .show(ui, |ui| match result {
                    Ok(message) => {
                        super::status_message(ui, message, super::StatusKind::Success);
                    }
                    Err(error) => {
                        super::status_message(ui, error, super::StatusKind::Error);
                    }
                });
            ui.add_space(10.0);
            close = ui.button("Close").clicked();
        });
    !open || close
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/dialog.rs"]
mod tests;
