use super::*;

#[test]
fn decodes_game_and_report_api_shapes() {
    let game: GameDetail = serde_json::from_value(serde_json::json!({
        "title": "Example",
        "cover": "https://images.igdb.com/igdb/image/upload/t_cover_small_2x/co1.webp",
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
    assert_eq!(
        game.cover.as_deref(),
        Some("https://images.igdb.com/igdb/image/upload/t_cover_small_2x/co1.webp")
    );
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
fn report_runner_matches_installed_runner_and_launcher_kind() {
    let dirs = vec![
        crate::runners::RunnerDir {
            launcher: "steam",
            label: "Steam",
            path: "/steam/compatibilitytools.d".into(),
            flatpak: false,
            installable: true,
            kind: "proton",
            runners: vec![crate::runners::Runner {
                name: "GE-Proton10-1".into(),
                path: "/steam/compatibilitytools.d/GE-Proton10-1".into(),
                size: 0,
                shared_link: false,
            }],
        },
        crate::runners::RunnerDir {
            launcher: "steam",
            label: "Steam Wine",
            path: "/steam/wine".into(),
            flatpak: false,
            installable: true,
            kind: "wine",
            runners: vec![crate::runners::Runner {
                name: "GE-Proton10-1".into(),
                path: "/steam/wine/GE-Proton10-1".into(),
                size: 0,
                shared_link: false,
            }],
        },
    ];

    let (dir, runner) = find_installed_runner(&dirs, "steam", "ge proton 10.1").unwrap();
    assert_eq!(dir.kind, "proton");
    assert_eq!(runner.name, "GE-Proton10-1");
    assert!(find_installed_runner(&dirs, "lutris", "GE-Proton10-1").is_none());
    assert!(find_installed_runner(&dirs, "steam", "GE-Proton10").is_none());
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
