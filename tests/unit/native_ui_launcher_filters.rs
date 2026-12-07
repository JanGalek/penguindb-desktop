use super::components::SteamFilter;
use super::cover_art::CoverArt;
use super::filtered_launcher_games;
use super::finish_cover_lookup;
use super::{cover_match_candidates, lookup_cover, CoverMatch, MatchState};
use crate::launchers::{LauncherInfo, LibraryGame};
use std::collections::HashMap;

#[test]
fn library_details_use_manual_links_before_matches_and_cover_only_discovery() {
    let manual = crate::matching::ManualLink {
        slug: "manual".into(),
        title: "Manual".into(),
    };
    let game = |slug: &str| {
        MatchState::Ready(Some(crate::matching::MatchedGame {
            slug: slug.into(),
            title: slug.into(),
            cover: None,
            rating: None,
            report_count: 0,
        }))
    };
    let matched = game("matched");
    let cover = game("cover-only");
    assert_eq!(
        super::library_detail_slug(Some(&manual), Some(&matched), Some(&cover)),
        Some("manual")
    );
    assert_eq!(
        super::library_detail_slug(None, Some(&matched), Some(&cover)),
        Some("matched")
    );
    assert_eq!(
        super::library_detail_slug(None, Some(&MatchState::Ready(None)), Some(&cover)),
        Some("cover-only")
    );
    assert_eq!(
        super::library_detail_slug(None, Some(&MatchState::Loading), None),
        None
    );
}

#[test]
fn unnamed_games_display_cached_or_matched_titles_instead_of_app_ids() {
    let mut game = LibraryGame::new("10".into(), String::new(), false, None);
    let manual = crate::matching::ManualLink {
        slug: "manual".into(),
        title: "Manual title".into(),
    };
    let state = |title: &str| {
        MatchState::Ready(Some(crate::matching::MatchedGame {
            slug: title.into(),
            title: title.into(),
            cover: None,
            report_count: 0,
            rating: None,
        }))
    };
    let matched = state("Half-Life");
    let cover = state("Cover lookup title");
    assert_eq!(super::library_game_title(&game, None, None, None), "10");
    assert_eq!(
        super::library_game_title(&game, None, Some(&matched), Some(&cover)),
        "Half-Life"
    );
    assert_eq!(
        super::library_game_title(&game, None, Some(&MatchState::Ready(None)), Some(&cover)),
        "Cover lookup title"
    );
    assert_eq!(
        super::library_game_title(&game, Some(&manual), Some(&matched), Some(&cover)),
        "Manual title"
    );
    game.title = "Steam's local title".into();
    assert_eq!(
        super::library_game_title(&game, Some(&manual), Some(&matched), Some(&cover)),
        "Steam's local title"
    );
}

#[test]
fn restored_matches_supply_card_metadata_without_repeating_cover_api_lookups() {
    let mut links = crate::matching::ManualLinks::default();
    let game = crate::matching::MatchedGame {
        slug: "saved-game".into(),
        title: "Saved game".into(),
        cover: Some("https://images.igdb.com/igdb/image/upload/t_cover_big/saved.jpg".into()),
        report_count: 7,
        rating: Some("Gold".into()),
    };
    links.remember_match("steam", "42", &game);
    let serialized = serde_json::to_value(&links).unwrap();
    let reopened = serde_json::from_value(serialized).unwrap();
    let states = super::restored_match_states(&reopened);
    let state = states.get("steam:42").unwrap();
    assert!(matches!(state, MatchState::Ready(Some(matched)) if matched.report_count == 7));
    assert_eq!(lookup_cover(Some(state), None), game.cover.as_deref());
    let launcher = library("steam");
    let covers = CoverArt::default();
    assert!(cover_match_candidates(
        &[&launcher.games[0]],
        "steam",
        &covers,
        &states,
        &HashMap::new()
    )
    .is_empty());
    let manual = reopened.get("steam", "42").unwrap().first().unwrap();
    assert_eq!(
        super::library_detail_slug(Some(manual), Some(state), None),
        Some("saved-game")
    );
}

#[test]
fn automatic_cover_lookups_are_bounded_and_do_not_repeat_completed_requests() {
    let context = eframe::egui::Context::default();
    let mut covers = CoverArt::default();
    let mut launcher = library("steam");
    launcher.games[0].cover = Some("/fixture/pending-image.jpg".into());
    launcher.games[1].cover = Some("/fixture/broken-image.txt".into());
    covers.request_library_many(&context, ["/fixture/broken-image.txt".into()]);
    let games = vec![
        &launcher.games[0],
        &launcher.games[1],
        &launcher.games[2],
        &launcher.games[2],
        &launcher.games[3],
    ];
    let mut matches = HashMap::new();
    let mut lookups = HashMap::new();
    assert_eq!(
        cover_match_candidates(&games, "steam", &covers, &matches, &lookups)
            .iter()
            .map(|game| game.id.as_str())
            .collect::<Vec<_>>(),
        vec!["43", "shortcut-1", "shortcut-2"]
    );
    matches.insert("steam:43".into(), MatchState::Ready(None));
    lookups.insert(
        "steam:shortcut-1".into(),
        CoverMatch {
            request: 1,
            state: MatchState::Error("API unavailable".into()),
        },
    );
    assert_eq!(
        cover_match_candidates(&games, "steam", &covers, &matches, &lookups)[0].id,
        "shortcut-2"
    );
    assert_eq!(
        cover_match_candidates(&games, "steam", &covers, &matches, &lookups).len(),
        1
    );
    let many: Vec<_> = (0..10)
        .map(|id| LibraryGame::new(id.to_string(), "Game".into(), true, None))
        .collect();
    let refs: Vec<_> = many.iter().collect();
    matches.clear();
    lookups.clear();
    assert_eq!(
        cover_match_candidates(&refs, "steam", &covers, &matches, &lookups).len(),
        4
    );
    for request in 0..3 {
        lookups.insert(
            format!("other:{request}"),
            CoverMatch {
                request,
                state: MatchState::Loading,
            },
        );
    }
    assert_eq!(
        cover_match_candidates(&refs, "steam", &covers, &matches, &lookups).len(),
        1
    );
    lookups.insert(
        "other:fourth".into(),
        CoverMatch {
            request: 4,
            state: MatchState::Loading,
        },
    );
    assert!(cover_match_candidates(&refs, "steam", &covers, &matches, &lookups).is_empty());
}

#[test]
fn unnamed_steam_games_request_metadata_even_when_their_cover_is_available() {
    let covers = CoverArt::default();
    let mut game = LibraryGame::new(
        "10".into(),
        String::new(),
        false,
        Some("/fixture/pending-image.jpg".into()),
    );
    let matches = HashMap::new();
    let mut lookups = HashMap::new();
    assert_eq!(
        cover_match_candidates(&[&game], "steam", &covers, &matches, &lookups).len(),
        1
    );
    assert!(cover_match_candidates(&[&game], "lutris", &covers, &matches, &lookups).is_empty());
    game.nonsteam = true;
    assert!(cover_match_candidates(&[&game], "steam", &covers, &matches, &lookups).is_empty());
    game.nonsteam = false;
    lookups.insert(
        "steam:10".into(),
        CoverMatch {
            request: 1,
            state: MatchState::Ready(None),
        },
    );
    assert!(cover_match_candidates(&[&game], "steam", &covers, &matches, &lookups).is_empty());
}

#[test]
fn automatic_covers_do_not_override_manual_links_or_their_loading_state() {
    let game = |cover: Option<&str>| crate::matching::MatchedGame {
        slug: "fixture".into(),
        title: "Fixture".into(),
        cover: cover.map(str::to_string),
        report_count: 0,
        rating: None,
    };
    let automatic = MatchState::Ready(Some(game(Some("automatic-cover"))));
    let manual = MatchState::Ready(Some(game(Some("manual-cover"))));
    assert_eq!(
        lookup_cover(None, Some(&automatic)),
        Some("automatic-cover")
    );
    assert_eq!(
        lookup_cover(Some(&manual), Some(&automatic)),
        Some("manual-cover")
    );
    let manual_without_cover = MatchState::Ready(Some(game(None)));
    assert_eq!(
        lookup_cover(Some(&manual_without_cover), Some(&automatic)),
        None
    );
    let loading = MatchState::Loading;
    assert_eq!(lookup_cover(Some(&loading), Some(&automatic)), None);
    let error = MatchState::Error("Lookup failed".into());
    assert_eq!(
        lookup_cover(Some(&error), Some(&automatic)),
        Some("automatic-cover")
    );
}

#[test]
fn obsolete_cover_results_cannot_replace_a_new_or_removed_link_lookup() {
    let mut covers = HashMap::new();
    covers.insert(
        "steam:42".into(),
        CoverMatch {
            request: 2,
            state: MatchState::Loading,
        },
    );
    finish_cover_lookup(&mut covers, "steam:42", 1, Err("Old request failed".into()));
    assert!(matches!(covers["steam:42"].state, MatchState::Loading));
    finish_cover_lookup(
        &mut covers,
        "steam:42",
        2,
        Ok(Some(crate::matching::MatchedGame {
            slug: "new".into(),
            title: "New game".into(),
            cover: Some("new-cover".into()),
            report_count: 0,
            rating: None,
        })),
    );
    assert_eq!(
        lookup_cover(None, Some(&covers["steam:42"].state)),
        Some("new-cover")
    );
    covers.remove("steam:42");
    finish_cover_lookup(&mut covers, "steam:42", 2, Ok(None));
    assert!(covers.is_empty());
}

fn library(kind: &str) -> LauncherInfo {
    let games = [
        ("42", "A Steam Game", true, false),
        ("43", "Another Steam Game", false, false),
        ("shortcut-1", "A Non-Steam Game", true, true),
        ("shortcut-2", "Another Non-Steam Game", false, true),
    ]
    .into_iter()
    .map(|(id, title, installed, nonsteam)| {
        let mut game = LibraryGame::new(id.into(), title.into(), installed, None);
        game.nonsteam = nonsteam;
        game
    })
    .collect();
    LauncherInfo {
        kind: kind.into(),
        name: kind.into(),
        root: None,
        flatpak: false,
        games,
        error: None,
    }
}

#[test]
fn steam_source_combines_with_installation_state_and_search() {
    let launcher = library("steam");
    for (installed, source, expected) in [
        (true, SteamFilter::All, vec!["42", "shortcut-1"]),
        (false, SteamFilter::All, vec!["43", "shortcut-2"]),
        (true, SteamFilter::Steam, vec!["42"]),
        (false, SteamFilter::Steam, vec!["43"]),
        (true, SteamFilter::NonSteam, vec!["shortcut-1"]),
        (false, SteamFilter::NonSteam, vec!["shortcut-2"]),
    ] {
        let games = filtered_launcher_games(&launcher, installed, source, "");
        assert_eq!(
            games
                .iter()
                .map(|game| game.id.as_str())
                .collect::<Vec<_>>(),
            expected
        );
    }
    assert_eq!(
        filtered_launcher_games(&launcher, true, SteamFilter::Steam, "  STEAM GAME  ").len(),
        1
    );
    assert_eq!(
        filtered_launcher_games(&launcher, true, SteamFilter::Steam, " 42 ")[0].id,
        "42"
    );
    assert!(filtered_launcher_games(&launcher, true, SteamFilter::Steam, "shortcut").is_empty());
    assert_eq!(
        filtered_launcher_games(&launcher, false, SteamFilter::NonSteam, "SHORTCUT")[0].id,
        "shortcut-2"
    );
}

#[test]
fn other_launchers_ignore_the_retained_steam_source_filter() {
    let launcher = library("lutris");
    for source in [SteamFilter::All, SteamFilter::Steam, SteamFilter::NonSteam] {
        let games = filtered_launcher_games(&launcher, true, source, "");
        assert_eq!(
            games
                .iter()
                .map(|game| game.id.as_str())
                .collect::<Vec<_>>(),
            vec!["42", "shortcut-1"]
        );
    }
    assert_eq!(
        filtered_launcher_games(&launcher, false, SteamFilter::NonSteam, "another").len(),
        2
    );
}
