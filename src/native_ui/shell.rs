use super::{
    components, paint_page_icon, Page, ACCENT_SURFACE, BACKGROUND, BORDER, MUTED, PURPLE, SIDEBAR,
    TEXT,
};
use eframe::egui;

pub(super) fn workspace<R>(
    ui: &mut egui::Ui,
    mut page: Page,
    logo: &egui::TextureHandle,
    contents: impl FnOnce(&mut egui::Ui, Page) -> R,
) -> egui::InnerResponse<R> {
    let compact = ui.available_width() < 1100.0;
    let sidebar_width = if compact { 72.0 } else { 220.0 };
    let size = ui.available_size();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            egui::vec2(sidebar_width, size.y),
            egui::Layout::top_down(egui::Align::Min),
            |ui| navigation(ui, &mut page, logo, compact, sidebar_width, size.y),
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 6.0);
            ui.set_width((size.x - sidebar_width).max(1.0));
            toolbar(ui, &mut page);
            egui::ScrollArea::vertical()
                .id_salt(("workspace-scroll", page))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(24, 12))
                        .show(ui, |ui| {
                            components::content_column(ui, 1600.0, |ui| contents(ui, page)).inner
                        })
                        .inner
                })
                .inner
        })
        .inner
    })
}

fn navigation(
    ui: &mut egui::Ui,
    page: &mut Page,
    logo: &egui::TextureHandle,
    compact: bool,
    width: f32,
    height: f32,
) {
    egui::Frame::new()
        .fill(SIDEBAR)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 6.0);
            ui.set_width(width - 24.0);
            ui.set_min_height((height - 24.0).max(1.0));
            ui.horizontal(|ui| {
                if compact {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(8.0);
                }
                ui.add(egui::Image::new(logo).fit_to_exact_size(egui::vec2(32.0, 32.0)));
                if !compact {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("PenguinDB").size(17.0).strong());
                        ui.label(egui::RichText::new("DESKTOP").size(9.0).color(MUTED));
                    });
                }
            });
            ui.add_space(18.0);
            let nav_height = (ui.available_height() - 32.0).max(1.0);
            egui::ScrollArea::vertical()
                .id_salt("navigation-scroll")
                .max_height(nav_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let mut last_group = "";
                    for (target, label) in Page::ALL {
                        let group = page_group(target);
                        if !compact && group != last_group {
                            if !last_group.is_empty() {
                                ui.add_space(12.0);
                            }
                            ui.label(egui::RichText::new(group).size(9.0).strong().color(MUTED));
                            ui.add_space(4.0);
                        }
                        last_group = group;
                        if navigation_item(ui, target, label, *page, compact).clicked() {
                            *page = target;
                        }
                    }
                });
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(
                    egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .size(10.0)
                        .color(MUTED),
                );
            });
        });
}

fn navigation_item(
    ui: &mut egui::Ui,
    target: Page,
    label: &str,
    current: Page,
    compact: bool,
) -> egui::Response {
    ui.push_id(target, |ui| {
        let selected = current == target || (current == Page::GameDetail && target == Page::Games);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), egui::Sense::click());
        let fill = if selected {
            ACCENT_SURFACE
        } else if response.hovered() {
            super::SURFACE
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(8), fill);
        let icon = egui::Rect::from_center_size(
            egui::pos2(
                if compact {
                    rect.center().x
                } else {
                    rect.left() + 22.0
                },
                rect.center().y,
            ),
            egui::vec2(18.0, 18.0),
        );
        paint_page_icon(
            ui.painter(),
            icon,
            target,
            if selected { PURPLE } else { MUTED },
        );
        if !compact {
            ui.painter().text(
                egui::pos2(rect.left() + 44.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(13.0),
                if selected { TEXT } else { MUTED },
            );
        }
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(label)
    })
    .inner
}

fn toolbar(ui: &mut egui::Ui, page: &mut Page) {
    egui::Frame::new()
        .fill(BACKGROUND)
        .inner_margin(egui::Margin::symmetric(24, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Find a game").clicked() {
                        *page = Page::Games;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(page_group(*page))
                                .size(10.0)
                                .color(MUTED),
                        );
                        ui.label(egui::RichText::new("/").color(MUTED));
                        ui.label(egui::RichText::new(page_title(*page)).strong());
                    });
                });
            });
        });
    let rect = ui.max_rect();
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), ui.cursor().top()),
            egui::pos2(rect.right(), ui.cursor().top()),
        ],
        egui::Stroke::new(1.0, BORDER),
    );
}

fn page_group(page: Page) -> &'static str {
    match page {
        Page::Home | Page::Games | Page::GameDetail | Page::Launchers | Page::CustomLaunchers => {
            "LIBRARY"
        }
        Page::Install | Page::Runners | Page::Environment | Page::GamingTools => "PLAY & TOOLS",
        Page::MySystem | Page::Settings => "WORKSPACE",
    }
}

fn page_title(page: Page) -> &'static str {
    match page {
        Page::GameDetail => "Game details",
        Page::Home => "Home",
        Page::Games => "Games",
        Page::Launchers => "Launchers",
        Page::CustomLaunchers => "Custom launchers",
        Page::Install => "Install",
        Page::Runners => "Runners",
        Page::Environment => "Environment",
        Page::GamingTools => "Gaming tools",
        Page::MySystem => "My system",
        Page::Settings => "Settings",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/shell.rs"]
mod tests;
