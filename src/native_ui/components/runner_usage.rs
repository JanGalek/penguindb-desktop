use super::super::{RichText, MUTED, PURPLE};
use crate::runner_usage::{SteamDefault, UsageResult};
use eframe::egui;

pub(in crate::native_ui) fn steam_default_summary(
    ui: &mut egui::Ui,
    default: &SteamDefault,
) -> egui::Response {
    let text = match &default.version {
        Some(version) => format!("Steam default: {} · {version}", default.name),
        None => format!("Steam default: {}", default.name),
    };
    ui.label(RichText::new(text).size(12.0).color(MUTED))
        .on_hover_text("The default tool's installed version is independent of the newest available release below.")
}

pub(in crate::native_ui) fn runner_usage(
    ui: &mut egui::Ui,
    usage: &Option<Result<UsageResult, String>>,
    path: &str,
) -> egui::Response {
    let text = runner_usage_label(usage, path);
    let size = egui::vec2(120.0, ui.spacing().interact_size.y);
    let response = if let Some((marker, details)) = text.split_once('\n') {
        ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(marker).size(11.0).color(PURPLE));
            ui.add(egui::Label::new(RichText::new(details).size(12.0).color(MUTED)).truncate());
        })
        .response
    } else {
        ui.add_sized(
            size,
            egui::Label::new(RichText::new(&text).size(12.0).color(MUTED)).truncate(),
        )
    };
    response.on_hover_text(text)
}

pub(in crate::native_ui) fn runner_usage_label(
    usage: &Option<Result<UsageResult, String>>,
    path: &str,
) -> String {
    match usage {
        Some(Ok(usage)) => usage
            .runners
            .iter()
            .find(|count| count.path == path)
            .map(|count| {
                let games = count.games.saturating_add(count.alias_games);
                let mut label =
                    format!("{games} detected game{}", if games == 1 { "" } else { "s" });
                if count.steam_default {
                    label = format!("Steam default\n{label}");
                }
                if count.bottles > 0 {
                    label.push_str(&format!(
                        " · {} bottle{}",
                        count.bottles,
                        if count.bottles == 1 { "" } else { "s" }
                    ));
                }
                if let Some(alias) = &count.alias_for {
                    label.push_str(&format!(" · alias for {alias}"));
                }
                label
            })
            .unwrap_or_else(|| "No detected usage".into()),
        Some(Err(_)) => "Usage unavailable".into(),
        None => "Usage loading".into(),
    }
}
