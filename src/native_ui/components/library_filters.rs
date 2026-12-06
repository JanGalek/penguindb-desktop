use crate::launchers::LibraryGame;
use eframe::egui;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::native_ui) enum SteamFilter {
    #[default]
    All,
    Steam,
    NonSteam,
}

impl SteamFilter {
    pub(in crate::native_ui) fn includes(self, nonsteam: bool) -> bool {
        match self {
            Self::All => true,
            Self::Steam => !nonsteam,
            Self::NonSteam => nonsteam,
        }
    }
}

pub(in crate::native_ui) fn library_filters(
    ui: &mut egui::Ui,
    games: &[LibraryGame],
    is_steam: bool,
    installed: &mut bool,
    source: &mut SteamFilter,
    query: &mut String,
) -> egui::InnerResponse<bool> {
    let frame = super::panel();
    let width = (ui.available_width() - frame.total_margin().sum().x).max(1.0);
    frame.show(ui, |ui| {
        ui.set_width(width);
        let mut changed = false;
        if is_steam {
            ui.label(
                egui::RichText::new("Game source")
                    .size(10.0)
                    .color(super::super::MUTED),
            );
            changed |= super::tab_group(ui, |ui| {
                let mut changed = false;
                for (value, label) in [
                    (SteamFilter::All, "All"),
                    (SteamFilter::Steam, "Steam"),
                    (SteamFilter::NonSteam, "Non-Steam"),
                ] {
                    if ui.add(super::tab(*source == value, label)).clicked() && *source != value {
                        *source = value;
                        changed = true;
                    }
                }
                changed
            })
            .inner;
            ui.add_space(8.0);
        }
        let (installed_count, other_count) = games
            .iter()
            .filter(|game| !is_steam || source.includes(game.nonsteam))
            .fold((0, 0), |(installed, other), game| {
                if game.installed {
                    (installed + 1, other)
                } else {
                    (installed, other + 1)
                }
            });
        let search = |ui: &mut egui::Ui, query: &mut String| {
            ui.add(
                egui::TextEdit::singleline(query)
                    .hint_text("Search games…")
                    .desired_width(ui.available_width()),
            )
            .changed()
        };
        if width >= 600.0 {
            changed |= ui
                .horizontal_top(|ui| {
                    let status = installation_tabs(ui, installed, installed_count, other_count);
                    let query = search(ui, query);
                    status || query
                })
                .inner;
        } else {
            changed |= installation_tabs(ui, installed, installed_count, other_count);
            ui.add_space(8.0);
            changed |= search(ui, query);
        }
        changed
    })
}

fn installation_tabs(
    ui: &mut egui::Ui,
    installed: &mut bool,
    installed_count: usize,
    other_count: usize,
) -> bool {
    super::tab_group(ui, |ui| {
        let mut changed = false;
        for (value, label) in [
            (true, format!("Installed · {installed_count}")),
            (false, format!("Not installed · {other_count}")),
        ] {
            if ui.add(super::tab(*installed == value, &label)).clicked() && *installed != value {
                *installed = value;
                changed = true;
            }
        }
        changed
    })
    .inner
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/library_filters.rs"]
mod tests;
