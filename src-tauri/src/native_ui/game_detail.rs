use super::{Color32, CornerRadius, Frame, Margin, NativeApp, RichText, MUTED, PANEL, PURPLE};
use eframe::egui;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use super::report;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameDetail {
    title: String,
    rating: Option<String>,
    report_count: u32,
    anticheat: Option<String>,
    #[serde(default)]
    launchers: Vec<GameLauncher>,
    summary: Option<String>,
    storyline: Option<String>,
    release_date: Option<String>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    themes: Vec<String>,
    #[serde(default)]
    modes: Vec<String>,
    #[serde(default)]
    platforms: Vec<String>,
    #[serde(default)]
    developers: Vec<String>,
    #[serde(default)]
    publishers: Vec<String>,
    #[serde(default)]
    engines: Vec<String>,
    score: Option<f64>,
    website: Option<String>,
    proton_tier: Option<String>,
    proton_reports: Option<u32>,
    requirements: Option<Requirements>,
    url: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameLauncher {
    #[serde(rename = "type")]
    kind: String,
    app_id: String,
}

#[derive(Clone, Deserialize)]
struct Requirements {
    platforms: BTreeMap<String, BTreeMap<String, BTreeMap<String, Value>>>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    rating: String,
    launcher: Option<String>,
    runner: Option<String>,
    notes: Option<String>,
    launch_args: Option<String>,
    distro: Option<String>,
    gpu: Option<Value>,
    driver: Option<Value>,
}

#[derive(Deserialize)]
struct ReportsResponse {
    reports: Vec<Report>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Extras {
    #[serde(default)]
    variants: Vec<ExtraGame>,
    #[serde(default)]
    mods: Vec<ExtraGame>,
    #[serde(default)]
    videos: Vec<ExtraVideo>,
    #[serde(default)]
    screenshots: Vec<ExtraScreenshot>,
    #[serde(default)]
    guides: Vec<ExtraGuide>,
    #[serde(default)]
    articles: Vec<ExtraArticle>,
}

#[derive(Clone, Deserialize)]
struct ExtraGame {
    slug: String,
    title: String,
    kind: String,
    rating: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ExtraVideo {
    url: String,
    title: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ExtraScreenshot {
    url: String,
    title: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ExtraGuide {
    title: String,
    excerpt: String,
    language: String,
    category: String,
    url: String,
}

#[derive(Clone, Deserialize)]
struct ExtraArticle {
    title: String,
    excerpt: Option<String>,
    url: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ExtrasTab {
    #[default]
    Variants,
    Mods,
    Videos,
    Screenshots,
    Guides,
    Articles,
}

impl ExtrasTab {
    fn label(self) -> &'static str {
        match self {
            Self::Variants => "Variants",
            Self::Mods => "Mods",
            Self::Videos => "Videos",
            Self::Screenshots => "Screenshots",
            Self::Guides => "Guides",
            Self::Articles => "Articles",
        }
    }
}

struct LoadTask {
    sequence: u64,
    result: Result<(GameDetail, Vec<Report>, Result<Extras, String>), String>,
}

pub(super) struct State {
    slug: String,
    sequence: u64,
    loading: bool,
    data: Option<Result<(GameDetail, Vec<Report>, Result<Extras, String>), String>>,
    extras_tab: ExtrasTab,
    link_error: Option<String>,
    report_notice: Option<String>,
    report: report::State,
    tx: Sender<LoadTask>,
    rx: Receiver<LoadTask>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            slug: String::new(),
            sequence: 0,
            loading: false,
            data: None,
            extras_tab: ExtrasTab::default(),
            link_error: None,
            report_notice: None,
            report: report::State::default(),
            tx,
            rx,
        }
    }
}

impl State {
    pub(super) fn open(&mut self, slug: String, context: &egui::Context) {
        self.sequence = self.sequence.wrapping_add(1);
        self.slug = slug.clone();
        self.loading = true;
        self.data = None;
        self.link_error = None;
        self.report_notice = None;
        let sequence = self.sequence;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(load_game(&slug)));
            let _ = sender.send(LoadTask { sequence, result });
            context.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(task) = self.rx.try_recv() {
            if task.sequence != self.sequence {
                continue;
            }
            self.loading = false;
            self.data = Some(task.result);
        }
    }
}

async fn load_game(
    slug: &str,
) -> Result<(GameDetail, Vec<Report>, Result<Extras, String>), String> {
    if slug.is_empty()
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err("Invalid game slug.".into());
    }
    let (game, reports, extras) = tokio::join!(
        crate::api::request(
            reqwest::Method::GET,
            super::API_BASE.to_string(),
            format!("/games/{slug}"),
            None,
            None,
        ),
        crate::api::request(
            reqwest::Method::GET,
            super::API_BASE.to_string(),
            format!("/games/{slug}/reports"),
            None,
            None,
        ),
        crate::api::request(
            reqwest::Method::GET,
            super::API_BASE.to_string(),
            format!("/games/{slug}/extras"),
            None,
            None,
        ),
    );
    let game =
        serde_json::from_value(game?).map_err(|error| format!("Invalid game response: {error}"))?;
    let reports = serde_json::from_value::<ReportsResponse>(reports?)
        .map_err(|error| format!("Invalid reports response: {error}"))?;
    let extras = extras.and_then(|value| {
        serde_json::from_value(value).map_err(|error| format!("Invalid extras response: {error}"))
    });
    Ok((game, reports.reports, extras))
}

pub(super) fn page(app: &mut NativeApp, ui: &mut egui::Ui) {
    let state = &mut app.game_detail;
    state.poll();
    let context = ui.ctx().clone();
    let mut open_game = None;
    let mut link_error = state.link_error.clone();
    ui.add_space(16.0);
    if ui.button("‹ Back to Games").clicked() {
        app.page = super::Page::Games;
        return;
    }

    if state.loading {
        ui.add_space(16.0);
        ui.label(RichText::new("Loading game details…").color(MUTED));
    }
    match state.data.clone() {
        Some(Ok((game, reports, extras))) => {
            ui.add_space(12.0);
            ui.heading(
                RichText::new(&game.title)
                    .size(28.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.horizontal_wrapped(|ui| {
                if let Some(rating) = &game.rating {
                    ui.label(RichText::new(rating).strong().color(PURPLE));
                }
                ui.label(
                    RichText::new(format!("{} reports", game.report_count))
                        .size(12.0)
                        .color(MUTED),
                );
                if let Some(anticheat) = &game.anticheat {
                    ui.label(
                        RichText::new(format!("Anti-cheat: {anticheat}"))
                            .size(11.0)
                            .color(Color32::LIGHT_RED),
                    );
                }
            });
            if ui.button("Add compatibility report").clicked() {
                state.report.open(
                    state.slug.clone(),
                    game.title.clone(),
                    game.platforms.clone(),
                    &context,
                );
            }

            section(ui, "About", |ui| {
                if let Some(summary) = &game.summary {
                    ui.label(RichText::new(summary).color(Color32::from_rgb(209, 213, 219)));
                }
                if let Some(storyline) = &game.storyline {
                    ui.collapsing("Storyline", |ui| {
                        ui.label(RichText::new(storyline).color(MUTED));
                    });
                }
                fact(ui, "Released", game.release_date.clone());
                fact(ui, "Developers", joined(&game.developers));
                fact(ui, "Publishers", joined(&game.publishers));
                fact(ui, "Genres", joined(&game.genres));
                fact(ui, "Themes", joined(&game.themes));
                fact(ui, "Modes", joined(&game.modes));
                fact(ui, "Platforms", joined(&game.platforms));
                fact(ui, "Engine", joined(&game.engines));
                if let Some(score) = game.score {
                    fact(ui, "Score", Some(format!("{score} / 10")));
                }
                if let Some(tier) = &game.proton_tier {
                    fact(
                        ui,
                        "ProtonDB",
                        Some(match game.proton_reports {
                            Some(count) => format!("{tier} · {count} reports"),
                            None => tier.clone(),
                        }),
                    );
                }
                for launcher in &game.launchers {
                    fact(
                        ui,
                        "Launcher ID",
                        Some(format!("{} · {}", launcher.kind, launcher.app_id)),
                    );
                }
                if let Some(url) = &game.website {
                    if ui.link("Official website ↗").clicked() {
                        if let Err(error) = crate::system::open_url(url.clone()) {
                            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                        }
                    }
                }
                if ui.link("Open on PenguinDB ↗").clicked() {
                    if let Err(error) = crate::system::open_url(game.url.clone()) {
                        ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                    }
                }
            });

            if let Some(requirements) = &game.requirements {
                for (platform, tiers) in &requirements.platforms {
                    section(ui, &format!("System requirements · {platform}"), |ui| {
                        for (tier, values) in tiers {
                            ui.label(
                                RichText::new(tier)
                                    .strong()
                                    .color(Color32::from_rgb(196, 181, 253)),
                            );
                            for (name, value) in values {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(name).color(MUTED));
                                    ui.label(
                                        RichText::new(value_text(value)).color(Color32::WHITE),
                                    );
                                });
                            }
                            ui.add_space(5.0);
                        }
                    });
                }
            }

            match extras {
                Ok(extras) => render_extras(
                    ui,
                    &extras,
                    &mut state.extras_tab,
                    &mut open_game,
                    &mut link_error,
                ),
                Err(error) => section(ui, "Extras", |ui| {
                    ui.label(
                        RichText::new(format!("Could not load game extras: {error}"))
                            .color(Color32::LIGHT_RED),
                    );
                }),
            }

            ui.add_space(12.0);
            ui.heading(
                RichText::new("Reports")
                    .size(18.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            if reports.is_empty() {
                ui.label(RichText::new("No reports yet.").color(MUTED));
            }
            for report in reports {
                section(ui, &report.rating, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if let Some(launcher) = &report.launcher {
                            ui.label(RichText::new(launcher).color(Color32::WHITE));
                        }
                        if let Some(runner) = &report.runner {
                            ui.label(RichText::new(format!("· {runner}")).color(MUTED));
                        }
                    });
                    let system = [
                        report.distro,
                        report.gpu.map(|value| value_text(&value)),
                        report.driver.map(|value| value_text(&value)),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · ");
                    if !system.is_empty() {
                        ui.label(RichText::new(system).size(11.0).color(MUTED));
                    }
                    if let Some(args) = &report.launch_args {
                        ui.label(
                            RichText::new(format!("Launch options: {args}"))
                                .monospace()
                                .color(MUTED),
                        );
                    }
                    if let Some(notes) = &report.notes {
                        ui.label(RichText::new(notes).color(Color32::from_rgb(209, 213, 219)));
                    }
                });
            }
        }
        Some(Err(error)) => {
            ui.add_space(16.0);
            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
        }
        None if !state.loading => {
            ui.add_space(16.0);
            ui.label(RichText::new("Choose a game from the catalogue.").color(MUTED));
        }
        None => {}
    }
    if let Some(slug) = open_game {
        state.open(slug, &ui.ctx().clone());
    } else {
        state.link_error = link_error;
    }
    state.report.render(&context);
    if state.report.take_submitted() {
        state.open(state.slug.clone(), &context);
        state.report_notice = Some("Compatibility report submitted. Thank you.".into());
    }
    if let Some(notice) = &state.report_notice {
        ui.colored_label(Color32::from_rgb(110, 231, 183), notice);
    }
    if let Some(error) = &state.link_error {
        ui.label(RichText::new(error).color(Color32::LIGHT_RED));
    }
}

fn section(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(10.0);
    Frame::new()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong().color(Color32::WHITE));
            ui.add_space(6.0);
            content(ui);
        });
}

fn fact(ui: &mut egui::Ui, label: &str, value: Option<String>) {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{label}:")).color(MUTED));
            ui.label(RichText::new(value).color(Color32::WHITE));
        });
    }
}

fn joined(values: &[String]) -> Option<String> {
    (!values.is_empty()).then(|| values.join(", "))
}

fn value_text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
}

fn render_extras(
    ui: &mut egui::Ui,
    extras: &Extras,
    selected_tab: &mut ExtrasTab,
    open_game: &mut Option<String>,
    link_error: &mut Option<String>,
) {
    let tabs = [
        (ExtrasTab::Variants, extras.variants.len()),
        (ExtrasTab::Mods, extras.mods.len()),
        (ExtrasTab::Videos, extras.videos.len()),
        (ExtrasTab::Screenshots, extras.screenshots.len()),
        (ExtrasTab::Guides, extras.guides.len()),
        (ExtrasTab::Articles, extras.articles.len()),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .collect::<Vec<_>>();

    section(ui, "Extras and media", |ui| {
        if tabs.is_empty() {
            ui.label(RichText::new("No extras or media are available.").color(MUTED));
            return;
        }
        if !tabs.iter().any(|(tab, _)| tab == selected_tab) {
            *selected_tab = tabs[0].0;
        }
        ui.horizontal_wrapped(|ui| {
            for (tab, count) in &tabs {
                ui.selectable_value(selected_tab, *tab, format!("{} · {count}", tab.label()));
            }
        });
        ui.separator();
        match *selected_tab {
            ExtrasTab::Variants => {
                for game in &extras.variants {
                    ui.horizontal_wrapped(|ui| {
                        if ui.link(&game.title).clicked() {
                            *open_game = Some(game.slug.clone());
                        }
                        ui.label(RichText::new(&game.kind).size(11.0).color(MUTED));
                        if let Some(rating) = &game.rating {
                            ui.label(RichText::new(rating).size(11.0).color(PURPLE));
                        }
                    });
                }
            }
            ExtrasTab::Mods => {
                for game in &extras.mods {
                    ui.horizontal_wrapped(|ui| {
                        if ui.link(&game.title).clicked() {
                            *open_game = Some(game.slug.clone());
                        }
                        ui.label(RichText::new(&game.kind).size(11.0).color(MUTED));
                        if let Some(rating) = &game.rating {
                            ui.label(RichText::new(rating).size(11.0).color(PURPLE));
                        }
                    });
                }
            }
            ExtrasTab::Videos => {
                for video in &extras.videos {
                    let title = video.title.as_deref().unwrap_or("Video");
                    if ui.link(format!("▶ {title} ↗")).clicked() {
                        open_external(&video.url, link_error);
                    }
                }
            }
            ExtrasTab::Screenshots => {
                for screenshot in &extras.screenshots {
                    let title = screenshot.title.as_deref().unwrap_or("View screenshot");
                    if ui.link(format!("▧ {title} ↗")).clicked() {
                        open_external(&screenshot.url, link_error);
                    }
                }
            }
            ExtrasTab::Guides => {
                for guide in &extras.guides {
                    if ui.link(format!("{} ↗", guide.title)).clicked() {
                        open_external(&guide.url, link_error);
                    }
                    ui.label(
                        RichText::new(format!(
                            "{} · {} — {}",
                            guide.category, guide.language, guide.excerpt
                        ))
                        .size(11.0)
                        .color(MUTED),
                    );
                }
            }
            ExtrasTab::Articles => {
                for article in &extras.articles {
                    if ui.link(format!("{} ↗", article.title)).clicked() {
                        open_external(&article.url, link_error);
                    }
                    if let Some(excerpt) = &article.excerpt {
                        ui.label(RichText::new(excerpt).size(11.0).color(MUTED));
                    }
                }
            }
        }
    });
}

fn open_external(url: &str, error: &mut Option<String>) {
    *error = crate::system::open_url(url.to_string()).err();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_game_and_report_api_shapes() {
        let game: GameDetail = serde_json::from_value(serde_json::json!({
            "title": "Example",
            "rating": "gold",
            "reportCount": 2,
            "launchers": [{"type": "steam", "appId": "123"}],
            "releaseDate": "2024-01-01",
            "requirements": {
                "platforms": {
                    "linux": {
                        "minimum": {"ram": "8 GB"}
                    }
                }
            },
            "url": "https://penguindb.jangalek.dev/en/game/example"
        }))
        .unwrap();
        assert_eq!(game.launchers[0].kind, "steam");
        assert_eq!(game.launchers[0].app_id, "123");
        assert_eq!(game.report_count, 2);
        assert_eq!(
            game.requirements.unwrap().platforms["linux"]["minimum"]["ram"],
            "8 GB"
        );

        let reports: ReportsResponse = serde_json::from_value(serde_json::json!({
            "reports": [{
                "rating": "Platinum",
                "launcher": "Steam",
                "runner": "GE-Proton",
                "launchArgs": "gamemoderun %command%",
                "distro": "Fedora"
            }]
        }))
        .unwrap();
        assert_eq!(
            reports.reports[0].launch_args.as_deref(),
            Some("gamemoderun %command%")
        );
    }

    #[test]
    fn decodes_game_extras_and_media_api_shape() {
        let extras: Extras = serde_json::from_value(serde_json::json!({
            "variants": [{"slug": "example-remaster", "title": "Example Remaster", "kind": "remaster"}],
            "mods": [{"slug": "example-mod", "title": "Example Mod", "kind": "mod", "rating": "gold"}],
            "videos": [{"url": "https://example.test/video", "title": "Trailer"}],
            "screenshots": [{"url": "https://example.test/image", "title": "Screenshot"}],
            "guides": [{
                "title": "Guide",
                "excerpt": "A walkthrough",
                "language": "en",
                "category": "Gameplay",
                "url": "https://example.test/guide"
            }],
            "articles": [{"title": "Article", "excerpt": "Details", "url": "https://example.test/article"}]
        }))
        .unwrap();

        assert_eq!(extras.variants[0].slug, "example-remaster");
        assert_eq!(extras.mods[0].rating.as_deref(), Some("gold"));
        assert_eq!(extras.videos[0].title.as_deref(), Some("Trailer"));
        assert_eq!(extras.screenshots[0].title.as_deref(), Some("Screenshot"));
        assert_eq!(extras.guides[0].category, "Gameplay");
        assert_eq!(extras.articles[0].excerpt.as_deref(), Some("Details"));
    }
}
