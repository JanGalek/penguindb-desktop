use super::{components::WebIcon, cover_art::CoverArt, video::Player, BORDER, MUTED, PURPLE};
use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Image,
    Video,
}

#[derive(Clone)]
pub(super) struct Item {
    pub kind: Kind,
    pub url: String,
    pub preview: Option<String>,
    pub title: Option<String>,
}

#[derive(Default)]
pub(super) struct State {
    items: Vec<Item>,
    index: usize,
    playing: Option<usize>,
    scroll_to_selected: bool,
    seek_position: Option<f64>,
    full_images: Option<CoverArt>,
}

impl State {
    pub(super) fn open(&mut self, items: Vec<Item>, index: usize) {
        assert!(!items.is_empty(), "A gallery must contain the clicked item");
        self.index = index.min(items.len() - 1);
        self.items = items;
        self.playing = None;
        self.scroll_to_selected = true;
        self.seek_position = None;
    }

    pub(super) fn selected(&self) -> Option<&Item> {
        self.items.get(self.index)
    }

    pub(super) fn reset(&mut self) {
        self.items.clear();
        self.full_images = None;
    }

    fn step(&mut self, next: bool) {
        if self.items.len() > 1 {
            self.index = if next {
                (self.index + 1) % self.items.len()
            } else {
                (self.index + self.items.len() - 1) % self.items.len()
            };
            self.scroll_to_selected = true;
            self.seek_position = None;
        }
    }

    pub(super) fn close(&mut self, video: &mut Player) {
        if self.playing.take().is_some() {
            video.stop();
        }
        self.items.clear();
        self.full_images = None;
    }

    pub(super) fn render(
        &mut self,
        context: &egui::Context,
        covers: &mut CoverArt,
        video: &mut Player,
        link_error: &mut Option<String>,
    ) {
        if self.items.is_empty() {
            self.close(video);
            return;
        }
        context.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                self.step(true);
            }
            if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                self.step(false);
            }
        });
        let item = self
            .selected()
            .expect("The gallery contains its selected item")
            .clone();
        if self.playing != Some(self.index) {
            video.stop();
            if item.kind == Kind::Video {
                video.play(&item.url);
            }
            self.playing = Some(self.index);
        }
        let width = (context.content_rect().width() - 48.0).max(120.0);
        let stage_height = (context.content_rect().height() - 300.0).max(48.0);
        let mut close = false;
        let mut change = None;
        let modal = egui::Modal::new(egui::Id::unique("game-media-gallery"))
            .backdrop_color(egui::Color32::from_black_alpha(230))
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(12, 12, 18))
                    .inner_margin(12),
            )
            .show(context, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                ui.horizontal(|ui| {
                    let caption = format!(
                        "{} / {} · {}",
                        self.index + 1,
                        self.items.len(),
                        item.title
                            .as_deref()
                            .unwrap_or(if item.kind == Kind::Video {
                                "Video"
                            } else {
                                "Screenshot"
                            }),
                    );
                    ui.add_sized(
                        egui::vec2((width - 48.0).max(1.0), 32.0),
                        egui::Label::new(egui::RichText::new(caption).color(MUTED)).truncate(),
                    );
                    close = ui
                        .add_sized([40.0, 32.0], egui::Button::new("X"))
                        .on_hover_text("Close (Escape)")
                        .clicked();
                });
                ui.horizontal(|ui| {
                    let nav_width = if self.items.len() > 1 { 40.0 } else { 0.0 };
                    if self.items.len() > 1
                        && navigation_arrow(
                            ui,
                            nav_width,
                            stage_height,
                            WebIcon::ArrowLeft,
                            "Previous (Left arrow)",
                        )
                        .clicked()
                    {
                        change = Some((self.index + self.items.len() - 1) % self.items.len());
                    }
                    let bounds =
                        egui::vec2((width - nav_width * 2.0 - 16.0).max(1.0), stage_height);
                    if item.kind == Kind::Image {
                        let images = self.full_images.get_or_insert_with(CoverArt::gallery);
                        images.poll(context);
                        images.request_many(context, [item.url.clone()]);
                        images.show_preview(ui, Some(&item.url), bounds);
                    } else {
                        video.show(ui, bounds);
                    }
                    if self.items.len() > 1
                        && navigation_arrow(
                            ui,
                            nav_width,
                            stage_height,
                            WebIcon::ArrowRight,
                            "Next (Right arrow)",
                        )
                        .clicked()
                    {
                        change = Some((self.index + 1) % self.items.len());
                    }
                });
                if item.kind == Kind::Video {
                    video_controls(ui, context, video, &mut self.seek_position);
                }
                if self.items.len() > 1 {
                    egui::ScrollArea::horizontal()
                        .id_salt("gallery-thumbnails")
                        .max_height(76.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (index, item) in self.items.iter().enumerate() {
                                    ui.push_id(index, |ui| {
                                        let frame = egui::Frame::new()
                                            .stroke(egui::Stroke::new(
                                                2.0,
                                                if index == self.index { PURPLE } else { BORDER },
                                            ))
                                            .inner_margin(2)
                                            .show(ui, |ui| {
                                                covers.show_preview(
                                                    ui,
                                                    item.preview.as_deref(),
                                                    egui::vec2(96.0, 54.0),
                                                );
                                            });
                                        let response = ui
                                            .interact(
                                                frame.response.rect,
                                                ui.make_persistent_id("thumbnail"),
                                                egui::Sense::click(),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text(
                                                item.title.as_deref().unwrap_or("View media"),
                                            );
                                        if index == self.index && self.scroll_to_selected {
                                            response.scroll_to_me(Some(egui::Align::Center));
                                        }
                                        if item.kind == Kind::Video {
                                            ui.painter().text(
                                                frame.response.rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                "\u{f04b}",
                                                egui::FontId::new(
                                                    20.0,
                                                    egui::FontFamily::Name("web-solid".into()),
                                                ),
                                                egui::Color32::WHITE,
                                            );
                                        }
                                        if response.clicked() {
                                            change = Some(index);
                                        }
                                    });
                                }
                                self.scroll_to_selected = false;
                            });
                        });
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Open original in browser").clicked() {
                        *link_error = crate::system::open_url(item.url.clone()).err();
                    }
                    close |= ui.button("Close").clicked();
                });
            });
        if close || modal.should_close() {
            self.close(video);
        } else if let Some(index) = change {
            self.index = index;
            self.scroll_to_selected = true;
            self.seek_position = None;
            context.request_repaint();
        }
    }
}

fn navigation_arrow(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    icon: WebIcon,
    tooltip: &str,
) -> egui::Response {
    let (space, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    ui.put(
        egui::Rect::from_center_size(space.center(), egui::vec2(40.0, 40.0)),
        egui::Button::new(icon.text(18.0, egui::Color32::WHITE))
            .fill(egui::Color32::from_white_alpha(20))
            .corner_radius(20),
    )
    .on_hover_text(tooltip)
}

fn video_controls(
    ui: &mut egui::Ui,
    context: &egui::Context,
    video: &mut Player,
    seek_position: &mut Option<f64>,
) {
    let state = video.snapshot();
    if let Some(error) = &state.error {
        egui::ScrollArea::vertical()
            .id_salt("gallery-video-error")
            .max_height(80.0)
            .show(ui, |ui| {
                super::components::status_message(ui, error, super::components::StatusKind::Error);
            });
        return;
    }
    if state.loading {
        super::components::loading_message(ui, "Loading video…");
    }
    egui::Frame::new()
        .fill(egui::Color32::from_rgb(22, 22, 31))
        .corner_radius(10)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut position = seek_position
                .unwrap_or(state.position)
                .clamp(0.0, state.duration.max(0.0));
            ui.scope(|ui| {
                ui.spacing_mut().slider_width = ui.available_width();
                let response = ui
                    .add_enabled(
                        state.duration.is_finite() && state.duration > 0.0,
                        egui::Slider::new(&mut position, 0.0..=state.duration.max(0.0))
                            .trailing_fill(true)
                            .show_value(false),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.dragged() {
                    *seek_position = Some(position);
                } else if response.drag_stopped() || response.changed() {
                    video.seek(position);
                    *seek_position = None;
                }
            });
            ui.horizontal(|ui| {
                let space = context
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Space));
                let (icon, action) = if state.ended {
                    (WebIcon::Replay, "Replay")
                } else if state.paused {
                    (WebIcon::Play, "Play (Space)")
                } else {
                    (WebIcon::Pause, "Pause (Space)")
                };
                if ui
                    .add_sized(
                        [36.0, 36.0],
                        egui::Button::new(icon.text(16.0, egui::Color32::WHITE))
                            .fill(PURPLE)
                            .corner_radius(18),
                    )
                    .on_hover_text(action)
                    .clicked()
                    || space
                {
                    if state.ended {
                        video.replay();
                    } else {
                        video.pause();
                    }
                }
                ui.label(
                    egui::RichText::new(format!(
                        "{} / {}",
                        timestamp(position),
                        timestamp(state.duration)
                    ))
                    .size(12.0)
                    .color(MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut volume = state.volume;
                    ui.spacing_mut().slider_width =
                        (ui.available_width() - 28.0).clamp(32.0, 100.0);
                    if ui
                        .add(egui::Slider::new(&mut volume, 0.0..=100.0).show_value(false))
                        .on_hover_text(format!("Volume: {}%", volume.round()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .changed()
                    {
                        video.volume(volume);
                    }
                    ui.label(WebIcon::Volume.text(14.0, MUTED));
                });
            });
        });
}

fn timestamp(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/gallery.rs"]
mod tests;
