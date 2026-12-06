use super::{BORDER, MUTED, PURPLE, SIDEBAR, TEXT};
use eframe::egui;

pub(super) fn show(ui: &mut egui::Ui, title: &str, logo: &egui::TextureHandle) {
    let context = ui.ctx().clone();
    let maximized = context.input(|input| input.viewport().maximized.unwrap_or(false));
    egui::Panel::top("window-titlebar")
        .exact_size(42.0)
        .frame(
            egui::Frame::new()
                .fill(SIDEBAR)
                .inner_margin(egui::Margin::symmetric(8, 4))
                .stroke(egui::Stroke::new(1.0, BORDER)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 108.0).max(1.0);
                let heading = ui.allocate_ui_with_layout(
                    egui::vec2(width, 32.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(width);
                        ui.set_height(32.0);
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.add(egui::Image::new(logo).fit_to_exact_size(egui::vec2(24.0, 24.0)));
                        ui.add(
                            egui::Label::new(egui::RichText::new(title).size(13.0).color(TEXT))
                                .truncate(),
                        );
                    },
                );
                let drag = ui.interact(
                    heading.response.rect,
                    ui.make_persistent_id("window-title-drag"),
                    egui::Sense::click_and_drag(),
                );
                let at_edge = context
                    .input(|input| input.pointer.interact_pos())
                    .is_some_and(|pos| resize_direction(context.content_rect(), pos).is_some());
                if !at_edge {
                    if drag.double_clicked() {
                        context.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    } else if drag.drag_started() {
                        context.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                }
                drag.on_hover_text(title);
                window_button(ui, Control::Minimize, maximized);
                window_button(ui, Control::Maximize, maximized);
                window_button(ui, Control::Close, maximized);
            });
        });
}

#[derive(Clone, Copy)]
enum Control {
    Minimize,
    Maximize,
    Close,
}

fn window_button(ui: &mut egui::Ui, control: Control, maximized: bool) {
    let label = match control {
        Control::Minimize => "Minimize",
        Control::Maximize if maximized => "Restore window",
        Control::Maximize => "Maximize",
        Control::Close => "Close PenguinDB",
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(36.0, 32.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let activated = response.clicked()
        || (response.has_focus()
            && ui.input(|input| {
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
            }));
    let fill = if response.hovered() {
        if matches!(control, Control::Close) {
            egui::Color32::from_rgb(177, 51, 69)
        } else {
            super::SURFACE
        }
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect.shrink(1.0), 6, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            6,
            egui::Stroke::new(1.0, PURPLE),
            egui::StrokeKind::Inside,
        );
    }
    let icon = egui::Rect::from_center_size(rect.center(), egui::vec2(12.0, 12.0));
    let stroke = egui::Stroke::new(1.5, if response.hovered() { TEXT } else { MUTED });
    match control {
        Control::Minimize => {
            ui.painter()
                .line_segment([icon.left_bottom(), icon.right_bottom()], stroke);
        }
        Control::Maximize => {
            if maximized {
                ui.painter().rect_stroke(
                    icon.translate(egui::vec2(2.0, -2.0)),
                    1,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                ui.painter().rect_filled(
                    icon,
                    1,
                    if response.hovered() {
                        super::SURFACE
                    } else {
                        SIDEBAR
                    },
                );
            }
            ui.painter()
                .rect_stroke(icon, 1, stroke, egui::StrokeKind::Inside);
        }
        Control::Close => {
            ui.painter()
                .line_segment([icon.left_top(), icon.right_bottom()], stroke);
            ui.painter()
                .line_segment([icon.right_top(), icon.left_bottom()], stroke);
        }
    }
    if activated {
        ui.ctx().send_viewport_cmd(match control {
            Control::Minimize => egui::ViewportCommand::Minimized(true),
            Control::Maximize => egui::ViewportCommand::Maximized(!maximized),
            Control::Close => egui::ViewportCommand::Close,
        });
    }
    response.on_hover_text(label);
}

fn resize_direction(rect: egui::Rect, pos: egui::Pos2) -> Option<egui::ResizeDirection> {
    if !rect.contains(pos) {
        return None;
    }
    let left = pos.x < rect.left() + 6.0;
    let right = pos.x > rect.right() - 6.0;
    let top = pos.y < rect.top() + 6.0;
    let bottom = pos.y > rect.bottom() - 6.0;
    use egui::ResizeDirection::*;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(NorthWest),
        (_, true, true, _) => Some(NorthEast),
        (true, _, _, true) => Some(SouthWest),
        (_, true, _, true) => Some(SouthEast),
        (true, _, _, _) => Some(West),
        (_, true, _, _) => Some(East),
        (_, _, true, _) => Some(North),
        (_, _, _, true) => Some(South),
        _ => None,
    }
}

pub(super) fn resize_edges(context: &egui::Context) {
    if context.input(|input| {
        input.viewport().maximized.unwrap_or(false) || input.viewport().fullscreen.unwrap_or(false)
    }) {
        return;
    }
    let Some(pos) = context.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    let Some(direction) = resize_direction(context.content_rect(), pos) else {
        return;
    };
    use egui::ResizeDirection::*;
    context.set_cursor_icon(match direction {
        North | South => egui::CursorIcon::ResizeVertical,
        East | West => egui::CursorIcon::ResizeHorizontal,
        NorthWest | SouthEast => egui::CursorIcon::ResizeNwSe,
        NorthEast | SouthWest => egui::CursorIcon::ResizeNeSw,
    });
    if context.input(|input| input.pointer.button_pressed(egui::PointerButton::Primary)) {
        context.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
    }
}

pub(super) fn title(page: super::Page, game: Option<&str>) -> String {
    let heading = if page == super::Page::GameDetail {
        game.unwrap_or(super::shell::page_title(page))
    } else {
        super::shell::page_title(page)
    };
    format!("PenguinDB - {heading}")
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/window_chrome.rs"]
mod tests;
