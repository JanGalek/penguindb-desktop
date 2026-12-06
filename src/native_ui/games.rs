use super::{
    Color32, CornerRadius, Frame, Margin, NativeApp, RichText, Stroke, BORDER, MUTED, PURPLE,
    SURFACE,
};
use eframe::egui;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const PAGE_SIZE: u32 = 24;
const SORTS: [(&str, &str); 6] = [
    ("relevance", "Best match"),
    ("title", "Title A–Z"),
    ("popular", "Most reports"),
    ("rating", "Best rated"),
    ("newest", "Newly added"),
    ("liked", "Most liked"),
];

struct SearchTask {
    sequence: u64,
    result: Result<crate::matching::SearchResults, String>,
}

pub(super) struct State {
    query: String,
    sort: String,
    page: u32,
    sequence: u64,
    loading: bool,
    results: Option<crate::matching::SearchResults>,
    error: Option<String>,
    tx: Sender<SearchTask>,
    rx: Receiver<SearchTask>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            query: String::new(),
            sort: "relevance".into(),
            page: 1,
            sequence: 0,
            loading: false,
            results: None,
            error: None,
            tx,
            rx,
        }
    }
}

impl State {
    fn load(&mut self, context: &egui::Context) {
        self.sequence = self.sequence.wrapping_add(1);
        self.loading = true;
        self.error = None;
        let sequence = self.sequence;
        let query = self.query.trim().to_string();
        let sort = self.sort.clone();
        let page = self.page;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::matching::search_catalog(
                        &query, page, PAGE_SIZE, &sort,
                    ))
                });
            let _ = sender.send(SearchTask { sequence, result });
            context.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(task) = self.rx.try_recv() {
            if task.sequence != self.sequence {
                continue;
            }
            self.loading = false;
            match task.result {
                Ok(results) => {
                    self.error = None;
                    self.results = Some(results);
                }
                Err(error) => self.error = Some(error),
            }
        }
    }
}

pub(super) fn page(app: &mut NativeApp, ui: &mut egui::Ui) {
    let state = &mut app.games;
    let context = ui.ctx().clone();
    state.poll();
    if state.results.is_none() && !state.loading && state.error.is_none() {
        state.load(&context);
    }

    ui.add_space(16.0);
    ui.heading(
        RichText::new("Games")
            .size(28.0)
            .strong()
            .color(Color32::WHITE),
    );
    ui.label(
        RichText::new("Search PenguinDB and browse community compatibility reports.")
            .size(13.0)
            .color(MUTED),
    );
    ui.add_space(14.0);

    let mut submit = false;
    ui.horizontal(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.query)
                .hint_text("Search games…")
                .desired_width(300.0),
        );
        submit |= response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if ui
            .add_enabled(!state.loading, egui::Button::new("Search"))
            .clicked()
        {
            submit = true;
        }
        let old_sort = state.sort.clone();
        egui::ComboBox::from_id_salt("native-games-sort")
            .selected_text(
                SORTS
                    .iter()
                    .find(|(value, _)| *value == state.sort)
                    .map_or("Best match", |(_, label)| *label),
            )
            .show_ui(ui, |ui| {
                for (value, label) in SORTS {
                    ui.selectable_value(&mut state.sort, value.to_string(), label);
                }
            });
        if old_sort != state.sort {
            submit = true;
        }
    });
    if submit {
        state.page = 1;
        state.load(&context);
    }

    if state.loading {
        ui.add_space(12.0);
        ui.label(RichText::new("Loading games…").color(MUTED));
    }
    if let Some(error) = &state.error {
        ui.add_space(10.0);
        ui.label(RichText::new(error).color(Color32::LIGHT_RED));
    }

    if let Some(results) = state.results.clone() {
        app.cover_art.request_many(
            &context,
            results
                .games
                .iter()
                .filter_map(|game| game.cover.clone())
                .collect::<Vec<_>>(),
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new(format!("{} games", results.total))
                .size(11.0)
                .color(MUTED),
        );
        if results.games.is_empty() {
            ui.add_space(18.0);
            ui.label(RichText::new("No games found.").color(MUTED));
        } else {
            ui.add_space(8.0);
            let mut open_slug = None;
            let available_width = ui.available_width();
            let columns = if available_width >= 820.0 {
                3
            } else if available_width >= 500.0 {
                2
            } else {
                1
            };
            let gap = ui.spacing().item_spacing.x;
            let card_width = (available_width - gap * (columns - 1) as f32) / columns as f32;
            let content_width = card_width - 28.0;
            for row in results.games.chunks(columns) {
                ui.horizontal(|ui| {
                    for game in row {
                        Frame::new()
                            .fill(SURFACE)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_min_width(content_width);
                                ui.set_max_width(content_width);
                                ui.horizontal(|ui| {
                                    app.cover_art.show(
                                        ui,
                                        game.cover.as_deref(),
                                        egui::vec2(72.0, 96.0),
                                    );
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&game.title)
                                                .strong()
                                                .color(Color32::WHITE),
                                        );
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "{} reports{}",
                                                game.report_count,
                                                game.rating
                                                    .as_deref()
                                                    .map(|rating| format!(" · {rating}"))
                                                    .unwrap_or_default()
                                            ))
                                            .size(11.0)
                                            .color(PURPLE),
                                        );
                                        ui.add_space(8.0);
                                        if ui.button("View details").clicked() {
                                            open_slug = Some(game.slug.clone());
                                        }
                                    });
                                });
                            });
                    }
                });
            }
            if let Some(slug) = open_slug {
                app.game_detail.open(slug, &context);
                app.game_detail.set_back_page(super::Page::Games);
                app.page = super::Page::GameDetail;
            }
        }

        if results.pages > 1 {
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        state.page > 1 && !state.loading,
                        egui::Button::new("Previous"),
                    )
                    .clicked()
                {
                    state.page -= 1;
                    state.load(&context);
                }
                ui.label(
                    RichText::new(format!("{} / {}", results.page, results.pages))
                        .size(12.0)
                        .color(MUTED),
                );
                if ui
                    .add_enabled(
                        state.page < results.pages && !state.loading,
                        egui::Button::new("Next"),
                    )
                    .clicked()
                {
                    state.page += 1;
                    state.load(&context);
                }
            });
        }
    }
}
