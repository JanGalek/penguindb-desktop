use super::super::components::SteamFilter;
use super::*;
use crate::launchers::{LauncherInfo, LibraryGame};

#[test]
fn scope_dialog_separates_sections_and_keeps_readable_lines_inside_compact_windows() {
    for width in [450.0, 900.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut scope = Scope::All;
        let mut labels = Vec::new();
        for frame in 0..6 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 600.0),
                    )),
                    ..Default::default()
                },
                |_| {
                    components::dialog(&context, "Auto-match games")
                        .default_width(580.0)
                        .default_height(480.0)
                        .collapsible(false)
                        .frame(
                            components::panel()
                                .fill(super::super::PANEL)
                                .inner_margin(18),
                        )
                        .vscroll(true)
                        .max_height(580.0)
                        .show(&context, |ui| {
                            scope_controls(ui, &mut scope, Some("Steam"), 739, 1, false);
                            ui.add_space(12.0);
                            ui.separator();
                            ui.add_space(6.0);
                            scope_note(ui);
                            let _ = ui.button("Close");
                            if frame >= 3 {
                                ui.scroll_to_cursor_animation(
                                    Some(egui::Align::Max),
                                    egui::style::ScrollAnimation::none(),
                                );
                            }
                        });
                },
            );
            if frame == 2 || frame == 5 {
                labels.extend(
                    output
                        .shapes
                        .iter()
                        .filter_map(|shape| {
                            if let egui::Shape::Text(text) = &shape.shape {
                                Some((
                                    text.galley.text().to_owned(),
                                    text.visual_bounding_rect(),
                                    text.galley
                                        .rows
                                        .iter()
                                        .map(|row| row.pos.y)
                                        .collect::<Vec<_>>(),
                                ))
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>(),
                );
            }
            output.drop_without_applying_deltas();
        }
        for (label, rect, _) in &labels {
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "{label}: {rect:?}"
            );
        }
        let intro = labels
            .iter()
            .find(|(text, _, _)| text.starts_with("Match Steam"))
            .unwrap();
        let note = labels
            .iter()
            .find(|(text, _, _)| text.starts_with("Manual links"))
            .unwrap_or_else(|| panic!("Missing footer at {width}: {labels:?}"));
        let heading = labels
            .iter()
            .find(|(text, _, _)| text == "Matching scope")
            .unwrap();
        assert!(intro.2[1] - intro.2[0] >= 22.0);
        assert!(note.2[1] - note.2[0] >= 17.0);
        assert!(heading.1.top() - intro.1.bottom() >= 16.0);
        assert!(labels.iter().any(|(text, _, _)| text == "739 games to try"));
    }
}

fn game(slug: &str) -> MatchedGame {
    MatchedGame {
        slug: slug.into(),
        title: slug.into(),
        cover: None,
        rating: None,
        report_count: 0,
    }
}

fn library(kind: &str) -> LauncherInfo {
    LauncherInfo {
        kind: kind.into(),
        name: kind.into(),
        root: Some("/fixture".into()),
        flatpak: false,
        error: None,
        games: vec![
            LibraryGame::new("1".into(), "Installed game".into(), true, None),
            LibraryGame::new("2".into(), "Available game".into(), false, None),
        ],
    }
}

#[test]
fn scopes_apply_filters_only_when_requested_and_exclude_environments() {
    let mut steam = library("steam");
    let mut shortcut = LibraryGame::new("shortcut".into(), "Shortcut".into(), true, None);
    shortcut.nonsteam = true;
    steam.games.push(shortcut);
    let mut absent = library("absent");
    absent.root = None;
    let launchers = [steam, library("lutris"), library("bottles"), absent];
    let filter =
        |launcher| filtered_launcher_games(launcher, true, SteamFilter::NonSteam, "shortcut");
    let links = ManualLinks::default();
    let matches = HashMap::new();
    for (scope, expected) in [
        (Scope::Filtered, vec!["steam:shortcut"]),
        (Scope::Library, vec!["steam:1", "steam:2", "steam:shortcut"]),
        (
            Scope::All,
            vec![
                "steam:1",
                "steam:2",
                "steam:shortcut",
                "lutris:1",
                "lutris:2",
            ],
        ),
    ] {
        let (candidates, _) =
            collect_candidates(&launchers, scope, Some(0), filter, &links, &matches);
        assert_eq!(
            candidates.iter().map(Candidate::key).collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn manual_links_and_successes_are_preserved_but_misses_and_errors_can_retry() {
    let mut steam = library("steam");
    for id in ["3", "4", "5"] {
        steam
            .games
            .push(LibraryGame::new(id.into(), "Same title".into(), true, None));
    }
    let launchers = [steam, library("steam"), library("lutris")];
    let mut links = ManualLinks::default();
    links.set("steam", "1", &game("manual"));
    let matches = HashMap::from([
        ("steam:2".into(), MatchState::Ready(Some(game("matched")))),
        ("steam:3".into(), MatchState::Loading),
        ("steam:4".into(), MatchState::Ready(None)),
        ("steam:5".into(), MatchState::Error("offline".into())),
    ]);
    let (candidates, skipped) = collect_candidates(
        &launchers,
        Scope::All,
        None,
        |launcher| launcher.games.iter().collect(),
        &links,
        &matches,
    );
    assert_eq!(
        candidates.iter().map(Candidate::key).collect::<Vec<_>>(),
        ["steam:4", "steam:5", "lutris:1", "lutris:2"]
    );
    assert_eq!(skipped, 3);
    assert_eq!(links.get("steam", "1").unwrap()[0].slug, "manual");
}

#[test]
fn invalidated_workers_keep_their_slots_and_cannot_replace_new_results() {
    let mut jobs = MatchJobs::default();
    let old = jobs.begin("steam:1").unwrap();
    jobs.invalidate("steam:1");
    let new = jobs.begin("steam:1").unwrap();
    let second = jobs.begin("steam:2").unwrap();
    let third = jobs.begin("steam:3").unwrap();
    assert_eq!(jobs.available(), 0);
    assert!(jobs.begin("steam:4").is_none());
    assert!(!jobs.finish("steam:1", old));
    assert_eq!(jobs.current("steam:1"), Some(new));
    assert_eq!(jobs.available(), 1);
    assert!(jobs.finish("steam:1", new));
    jobs.invalidate_all();
    assert!(!jobs.finish("steam:2", second));
    assert!(!jobs.finish("steam:3", third));
    assert_eq!(jobs.available(), CONCURRENCY);
}

#[test]
fn stopping_cancels_only_queued_work_and_preserves_running_results() {
    let candidate = Candidate {
        launcher: "steam".into(),
        id: "1".into(),
        title: "Game".into(),
        nonsteam: false,
    };
    let mut batch = Batch::new(vec![candidate; 5], 2);
    let active = batch.queue.pop_front().unwrap();
    batch.active.insert(42, active);
    batch.stop();
    assert!(batch.running());
    assert_eq!(batch.cancelled, 4);
    let mut state = State {
        batch: Some(batch),
        ..Default::default()
    };
    state.finish(42, &Ok(Some(game("found"))), true);
    let batch = state.batch.unwrap();
    assert!(!batch.running());
    assert_eq!(batch.matched, 1);
    assert_eq!(batch.finished + batch.cancelled, batch.total);
}

#[test]
fn results_count_failures_misses_and_stale_completions_separately() {
    let candidate = Candidate {
        launcher: "steam".into(),
        id: "1".into(),
        title: "Game".into(),
        nonsteam: false,
    };
    let mut batch = Batch::new(vec![candidate; 4], 0);
    for request in 1..=4 {
        batch
            .active
            .insert(request, batch.queue.pop_front().unwrap());
    }
    let mut state = State {
        batch: Some(batch),
        ..Default::default()
    };
    state.finish(1, &Ok(Some(game("found"))), true);
    state.finish(2, &Ok(None), true);
    state.finish(3, &Err("API unavailable".into()), true);
    state.finish(4, &Ok(Some(game("stale"))), false);
    state.finish(99, &Ok(None), true);
    let batch = state.batch.unwrap();
    assert_eq!(
        (batch.matched, batch.missing, batch.skipped, batch.finished),
        (1, 1, 1, 4)
    );
    assert_eq!(batch.errors, [("Game".into(), "API unavailable".into())]);
    assert!(!batch.running());
}
