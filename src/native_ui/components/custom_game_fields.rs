use super::form_field;
use crate::custom::CustomGame;
use eframe::egui;

pub(in crate::native_ui) fn custom_game_fields(
    ui: &mut egui::Ui,
    game: &mut CustomGame,
    environment: &mut String,
    wrappers: &mut String,
) {
    form_field(ui, "Game ID", egui::TextEdit::singleline(&mut game.id));
    form_field(ui, "Title", egui::TextEdit::singleline(&mut game.title));
    form_field(
        ui,
        "Command",
        egui::TextEdit::multiline(&mut game.command)
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    );
    form_field(
        ui,
        "Working directory",
        egui::TextEdit::singleline(&mut game.cwd),
    );
    form_field(
        ui,
        "Cover URL or path",
        egui::TextEdit::singleline(&mut game.cover),
    );
    form_field(
        ui,
        "Environment variables (KEY=VALUE, one per line)",
        egui::TextEdit::multiline(environment)
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    );
    form_field(
        ui,
        "Wrapper commands (one per line)",
        egui::TextEdit::multiline(wrappers)
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    );
    form_field(ui, "Arguments", egui::TextEdit::singleline(&mut game.args));
}
