use super::*;

fn state(store: ClientStore) -> State {
    let (tx, rx) = mpsc::channel();
    State {
        store: Some(store),
        load_error: None,
        notice: None,
        busy: false,
        editor: None,
        binding_editor: None,
        installer: None,
        remove: None,
        detected_games: std::collections::HashMap::new(),
        catalogue: Vec::new(),
        catalogue_started: true,
        catalogue_busy: false,
        catalogue_error: None,
        catalogue_search: String::new(),
        catalogue_platform: String::new(),
        selected_client: None,
        detail: None,
        detail_page: 1,
        detail_request: 0,
        detail_busy: false,
        detail_error: None,
        tx,
        rx,
    }
}

fn installation(id: &str, prefix: &str) -> ClientInstallation {
    ClientInstallation {
        id: id.into(),
        kind: ClientKind::EaApp,
        client_code: None,
        native: false,
        steam_shortcut: None,
        name: id.into(),
        prefix: prefix.into(),
        executable: format!("{prefix}/drive_c/client.exe"),
        runner_dir: String::new(),
        proton: false,
        profile_id: None,
    }
}

fn binding(id: &str) -> ClientGameBinding {
    ClientGameBinding {
        installation_id: id.into(),
        slug: "example-game".into(),
        title: "Example game".into(),
        distribution: "steam".into(),
        product_id: None,
        game_executable: None,
        launch: None,
    }
}

fn render(
    context: &egui::Context,
    events: Vec<egui::Event>,
    render: impl FnMut(&mut egui::Ui),
) -> Vec<(String, egui::Rect)> {
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 1000.0),
            )),
            events,
            ..Default::default()
        },
        render,
    );
    let labels = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => {
                Some((text.galley.text().to_string(), text.visual_bounding_rect()))
            }
            _ => None,
        })
        .collect();
    output.drop_without_applying_deltas();
    labels
}

#[test]
fn shared_impact_counts_original_and_destination_prefix_but_not_name_only_edits() {
    let original = installation("first", "/shared");
    let mut store = ClientStore::default();
    store.installations = vec![
        original.clone(),
        installation("second", "/shared"),
        installation("third", "/other"),
    ];
    store.bindings = vec![binding("first"), binding("second"), binding("third")];
    let mut edited = original.clone();
    edited.name = "Renamed".into();
    assert_eq!(affected_links(&store, &edited), 0);
    edited.runner_dir = "/runner".into();
    assert_eq!(affected_links(&store, &edited), 2);
    edited.prefix = "/shared/./".into();
    assert_eq!(affected_links(&store, &edited), 2);
    edited.prefix = "/other".into();
    assert_eq!(affected_links(&store, &edited), 3);
}

fn catalogue_client(code: &str, label: &str, platform: &str) -> ClientDefinition {
    serde_json::from_value(serde_json::json!({
        "code": code, "label": label, "platform": platform,
        "description": "Client description", "coverUrl": null,
    }))
    .unwrap()
}

fn steam_launcher(flatpak: bool) -> LauncherInfo {
    let installed = crate::launchers::LibraryGame::new("10".into(), "Installed".into(), true, None);
    let uninstalled =
        crate::launchers::LibraryGame::new("20".into(), "Uninstalled".into(), false, None);
    let mut shortcut =
        crate::launchers::LibraryGame::new("2147483648".into(), "Non-Steam".into(), true, None);
    shortcut.nonsteam = true;
    LauncherInfo {
        kind: "steam".into(),
        name: "Steam".into(),
        root: Some("/fixture/Steam".into()),
        flatpak,
        games: vec![installed, uninstalled, shortcut],
        error: None,
    }
}

#[test]
fn steam_cards_and_details_reuse_the_launcher_library_without_wine_registration() {
    for flatpak in [false, true] {
        for surface in ["catalogue", "client", "game"] {
            for button in ["View installed games", "Rescan Steam"] {
                let context = egui::Context::default();
                super::super::configure_style(&context);
                let mut state = state(ClientStore::default());
                state.catalogue.push(ClientDefinition::steam());
                state.selected_client = (surface == "client").then(|| "steam".into());
                let requirements = vec![("steam".into(), "steam".into(), Some("10".into()))];
                let launchers = Ok(vec![steam_launcher(flatpak)]);
                let mut covers = super::super::cover_art::CoverArt::default();
                let mut target = egui::Pos2::ZERO;
                let mut selected = None;
                for frame in 0..5 {
                    let events = if frame >= 3 {
                        vec![
                            egui::Event::PointerMoved(target),
                            egui::Event::PointerButton {
                                pos: target,
                                button: egui::PointerButton::Primary,
                                pressed: frame == 3,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ]
                    } else {
                        vec![]
                    };
                    let labels = render(&context, events, |ui| {
                        selected = if surface == "game" {
                            state.detail_controls(
                                ui,
                                "example",
                                "Example",
                                &requirements,
                                &[],
                                Some(&launchers),
                            )
                        } else {
                            state.catalogue_page(ui, &mut covers, &[], Some(&launchers))
                        };
                    });
                    assert!(labels
                        .iter()
                        .any(|(text, _)| text == "Installed Steam games: 1"));
                    assert!(labels.iter().any(|(text, _)| text
                        == if flatpak {
                            "Flatpak installation"
                        } else {
                            "Native Linux installation"
                        }));
                    if surface != "catalogue" {
                        assert!(!labels.iter().any(|(text, _)| matches!(
                            text.as_str(),
                            "Register existing client"
                                | "Install Windows client"
                                | "Install client"
                        )));
                    }
                    if frame == 2 {
                        target = labels
                            .iter()
                            .find(|(text, _)| text == button)
                            .unwrap()
                            .1
                            .center();
                    }
                }
                assert_eq!(
                    selected,
                    Some(if button == "Rescan Steam" {
                        CatalogueAction::RescanSteam
                    } else {
                        CatalogueAction::SteamLibrary
                    })
                );
                assert_eq!(
                    state.selected_client.as_deref(),
                    (surface == "client").then_some("steam")
                );
                assert!(state.store.as_ref().unwrap().installations.is_empty());
                assert!(state.editor.is_none());
                assert!(state.installer.is_none());
            }
        }
    }
}

#[test]
fn steam_scanning_errors_absence_and_offline_installations_remain_visible() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut state = state(ClientStore::default());
    state.catalogue.push(ClientDefinition::steam());
    let mut missing = steam_launcher(false);
    missing.root = None;
    let missing = Ok(vec![missing]);
    let failed = Err("Cannot scan launcher libraries".into());
    let mut partial = steam_launcher(false);
    partial.error = Some("Unreadable Steam library".into());
    let partial = Ok(vec![partial]);
    let mut covers = super::super::cover_art::CoverArt::default();
    for (launchers, expected) in [
        (None, "Scanning Steam…"),
        (Some(&missing), "Steam was not detected."),
        (Some(&failed), "Cannot scan launcher libraries"),
        (Some(&partial), "Unreadable Steam library"),
    ] {
        let labels = render(&context, vec![], |ui| {
            state.catalogue_page(ui, &mut covers, &[], launchers);
        });
        assert!(
            labels.iter().any(|(text, _)| text == expected),
            "{expected}"
        );
        if expected != "Unreadable Steam library" {
            assert!(!labels.iter().any(|(text, _)| text == "Open Steam"));
        }
    }
    state.catalogue.clear();
    state.catalogue_error = Some("Offline catalogue".into());
    state.store = None;
    state.load_error = Some("Client registry unavailable".into());
    let labels = render(&context, vec![], |ui| {
        state.catalogue_page(ui, &mut covers, &[], Some(&partial));
    });
    for expected in [
        "Steam",
        "Installed Steam games: 1",
        "View installed games",
        "Offline catalogue",
    ] {
        assert!(
            labels.iter().any(|(text, _)| text == expected),
            "{expected}"
        );
    }
    let labels = render(&context, vec![], |ui| {
        state.detail_controls(
            ui,
            "example",
            "Example",
            &[("steam".into(), "steam".into(), None)],
            &[],
            Some(&partial),
        );
    });
    assert!(labels.iter().any(|(text, _)| text == "Open Steam"));
    assert!(labels
        .iter()
        .any(|(text, _)| text == "Client registry unavailable"));
}

#[test]
fn steam_cannot_be_chosen_in_the_generic_wine_client_picker() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut kind = ClientKind::EaApp;
    let mut code = None;
    let catalogue = [
        ClientDefinition::steam(),
        catalogue_client("ea_app", "EA app", "windows"),
    ];
    let mut target = egui::Pos2::ZERO;
    let mut labels = Vec::new();
    for frame in 0..6 {
        let events = if matches!(frame, 3 | 4) {
            vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 3,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        } else {
            vec![]
        };
        labels = render(&context, events, |ui| {
            client_picker(ui, &mut kind, &mut code, &catalogue);
        });
        if frame == 2 {
            target = labels
                .iter()
                .find(|(text, _)| text == "EA app")
                .unwrap()
                .1
                .center();
        }
    }
    assert!(labels.iter().any(|(text, _)| text == "Battle.net"));
    assert!(!labels.iter().any(|(text, _)| text == "Steam"));
}

#[test]
fn catalogue_covers_resolve_at_the_website_origin_and_reject_non_web_schemes() {
    let url =
        reqwest::Url::parse(&absolute_cover_url("/game-client-covers/cover-id").unwrap()).unwrap();
    let base = reqwest::Url::parse(super::super::API_BASE).unwrap();
    assert_eq!(url.host_str(), base.host_str());
    assert_eq!(url.path(), "/game-client-covers/cover-id");
    assert_eq!(
        absolute_cover_url("https://example.test/cover.webp").unwrap(),
        "https://example.test/cover.webp"
    );
    assert!(absolute_cover_url("file:///tmp/cover.webp").is_err());
}

#[test]
fn catalogue_selection_preserves_custom_identity_and_selects_native_linux_only_when_available() {
    let mut state = state(ClientStore::default());
    let client = catalogue_client("community_native", "Community Native", "linux_mac");
    state.register_catalogue_client(&client);
    let registered = &state.editor.as_ref().unwrap().installation;
    assert_eq!(registered.client_code.as_deref(), Some("community_native"));
    assert_eq!(registered.name, "Community Native");
    assert!(registered.native);
    assert!(!client.windows_installer_supported());
    let client = catalogue_client("community_windows", "Community Windows", "windows_mac");
    state.register_catalogue_client(&client);
    assert!(!state.editor.as_ref().unwrap().installation.native);
    state.install_catalogue_client(&client);
    let installer = state.installer.as_ref().unwrap();
    assert_eq!(installer.client_code.as_deref(), Some("community_windows"));
    assert_eq!(installer.name, "Community Windows");
    assert!(!installer.trusted);
}

#[test]
fn mac_only_and_linux_mac_clients_cannot_submit_the_windows_installer_dialog() {
    for (platform, blocked) in [("mac", true), ("linux_mac", true), ("windows_mac", false)] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = state(ClientStore::default());
        state.catalogue.push(catalogue_client(
            "community_client",
            "Community client",
            platform,
        ));
        state.open_installer(ClientKind::Custom);
        let installer = state.installer.as_mut().unwrap();
        installer.client_code = Some("community_client".into());
        installer.trusted = true;
        let mut target = egui::Pos2::ZERO;
        for frame in 0..10 {
            let events = if frame == 3 {
                vec![
                    egui::Event::PointerMoved(egui::pos2(500.0, 400.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -1600.0),
                        source: egui::MouseWheelSource::Wheel,
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            } else if frame == 7 || frame == 8 {
                vec![
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        pos: target,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 7,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            } else {
                vec![]
            };
            let labels = render(&context, events, |_| state.install_dialog(&context, &[]));
            if frame == 6 {
                target = labels
                    .iter()
                    .find(|(text, _)| text == "Run client installer")
                    .unwrap_or_else(|| {
                        panic!(
                            "Missing installer action for {platform}: {:?}",
                            labels.iter().map(|(text, _)| text).collect::<Vec<_>>()
                        )
                    })
                    .1
                    .center();
            }
        }
        assert_eq!(state.notice.is_none(), blocked, "{platform}");
        assert!(!state.busy);
    }
}

#[test]
fn superseded_detail_results_do_not_replace_selection_or_finish_installation_work() {
    let mut state = state(ClientStore::default());
    state.busy = true;
    state.detail_busy = true;
    state.detail_request = 2;
    state
        .tx
        .send(Task::ClientDetails(1, Err("Old failure".into())))
        .unwrap();
    state.poll();
    assert!(state.detail_busy);
    assert!(state.busy);
    assert!(state.detail_error.is_none());
    state
        .tx
        .send(Task::ClientDetails(2, Err("Current detail failure".into())))
        .unwrap();
    state.poll();
    assert!(!state.detail_busy);
    assert!(state.busy);
    assert_eq!(
        state.detail_error.as_deref(),
        Some("Current detail failure")
    );
}

#[test]
fn catalogue_detail_prepares_a_client_scoped_binding_and_returns_the_game_slug() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut first = installation("first", "/first");
    first.kind = ClientKind::Custom;
    first.client_code = Some("community_client".into());
    let mut second = first.clone();
    second.id = "second".into();
    second.name = "second".into();
    second.client_code = Some("other_client".into());
    let mut store = ClientStore::default();
    store.installations = vec![first, second];
    let mut state = state(store);
    let client = catalogue_client("community_client", "Community client", "windows_mac");
    state.catalogue.push(client.clone());
    state.selected_client = Some(client.code.clone());
    state.detail = Some(ClientDetails {
        client,
        total: 1,
        game_count: 1,
        page: 1,
        per_page: 40,
        games: vec![ClientGame {
            title: "Linked game".into(),
            slug: "linked-game".into(),
            cover: None,
            product_id: Some("verified-product".into()),
        }],
    });
    let mut covers = super::super::cover_art::CoverArt::default();
    for action in ["Link with first", "View game", "Linked game"] {
        let mut target = egui::Pos2::ZERO;
        let mut selected = None;
        for frame in 0..5 {
            let events = if frame >= 3 {
                vec![
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        pos: target,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 3,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            } else {
                vec![]
            };
            let labels = render(&context, events, |ui| {
                selected = state.catalogue_page(ui, &mut covers, &[], None);
            });
            assert!(!labels.iter().any(|(text, _)| text == "Link with second"));
            if frame == 2 {
                target = labels
                    .iter()
                    .find(|(text, _)| text == action)
                    .unwrap()
                    .1
                    .center();
            }
        }
        if action != "Link with first" {
            assert_eq!(selected, Some(CatalogueAction::Game("linked-game".into())));
        }
    }
    let binding = &state.binding_editor.as_ref().unwrap().binding;
    assert_eq!(binding.installation_id, "first");
    assert_eq!(binding.distribution, "community_client");
    assert_eq!(binding.slug, "linked-game");
    assert_eq!(binding.product_id.as_deref(), Some("verified-product"));
}

#[test]
fn known_game_link_hides_identity_fields_but_manual_linking_still_accepts_a_game() {
    for fixed_game in [true, false] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut store = ClientStore::default();
        store.installations.push(installation("first", "/first"));
        let mut state = state(store);
        let mut proposed = binding("first");
        if !fixed_game {
            proposed.slug.clear();
        }
        state.open_binding(proposed.clone());
        let mut labels = vec![];
        for _ in 0..3 {
            labels = render(&context, vec![], |ui| state.binding_dialog(ui.ctx()));
        }
        let has_label = |label: &str| labels.iter().any(|(text, _)| text == label);
        assert_eq!(has_label("PenguinDB game slug"), !fixed_game);
        assert_eq!(has_label("Game title"), !fixed_game);
        assert_eq!(has_label("Distribution / storefront"), !fixed_game);
        assert!(has_label("Advanced launch settings"));
        if fixed_game {
            assert!(has_label("Example game"));
            assert!(has_label("Client installation: first"));
        }
        assert_eq!(
            state.binding_editor.as_ref().unwrap().binding.slug,
            proposed.slug
        );
        assert_eq!(
            state.binding_editor.as_ref().unwrap().binding.distribution,
            proposed.distribution
        );
    }
}

#[test]
fn launch_recipe_preview_requires_review_and_does_not_replace_saved_recipes() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut store = ClientStore::default();
    store.installations.push(installation("first", "/first"));
    store.bindings.push(binding("first"));
    let mut state = state(store);
    let recipe = ClientLaunch {
        executable: "client.exe".into(),
        arguments: vec!["--launch={productId}".into()],
        source_url: "https://example.test/verified".into(),
    };
    let mut client = catalogue_client("ea_app", "Example client", "windows");
    client.launch = Some(recipe.clone());
    state.catalogue.push(client);
    let mut proposed = binding("first");
    proposed.product_id = Some("123".into());
    state.open_binding(proposed.clone());
    assert_eq!(
        state
            .binding_editor
            .as_ref()
            .unwrap()
            .binding
            .product_id
            .as_deref(),
        Some("123")
    );
    assert!(!state.binding_editor.as_ref().unwrap().launch_reviewed);
    assert!(crate::game_clients::can_play(
        &state.store.as_ref().unwrap().installations[0],
        &state.binding_editor.as_ref().unwrap().binding,
    ));
    for action in [
        "I reviewed these arguments and want to enable Play",
        "Load current catalogue launch recipe",
    ] {
        let mut target = egui::Pos2::ZERO;
        for frame in 0..5 {
            let events = if frame >= 3 {
                vec![
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        pos: target,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 3,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            } else {
                vec![]
            };
            let labels = render(&context, events, |ui| state.binding_dialog(ui.ctx()));
            if frame >= 2 {
                assert!(
                    labels.iter().any(|(text, _)| text == "--launch=123"),
                    "{action}: {labels:?}"
                );
            }
            if frame == 2 {
                target = labels
                    .iter()
                    .find(|(text, _)| text == action)
                    .unwrap()
                    .1
                    .center();
            }
        }
        assert_eq!(
            state.binding_editor.as_ref().unwrap().launch_reviewed,
            action.starts_with("I reviewed"),
            "{action}, target={target:?}, binding={:?}",
            state.binding_editor.as_ref().unwrap().binding,
        );
        assert!(state.store.as_ref().unwrap().bindings[0].launch.is_none());
    }
    let mut saved = proposed.clone();
    saved.launch = Some(recipe.clone());
    state.store.as_mut().unwrap().bindings[0] = saved;
    state.catalogue[0].launch.as_mut().unwrap().arguments = vec!["--changed={productId}".into()];
    state.open_binding(proposed);
    let editor = state.binding_editor.as_ref().unwrap();
    assert!(editor.launch_reviewed);
    assert_eq!(editor.binding.launch.as_ref(), Some(&recipe));
}

#[test]
fn catalogue_cards_reflow_keep_equal_sizes_and_open_the_clicked_client_below_installation_controls()
{
    for width in [460.0, 1000.0, 1500.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = state(ClientStore::default());
        let mut short = catalogue_client("short", "Short client", "windows");
        short.description = "Short description.".into();
        short.legacy = true;
        let mut long = catalogue_client("long", "Long client", "linux");
        long.description =
            "A much longer description for another client that must not change its card size."
                .into();
        long.active = false;
        state.catalogue = vec![short, long];
        let mut covers = super::super::cover_art::CoverArt::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1800.0));
        let mut target = egui::Pos2::ZERO;
        for frame in 0..5 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: if frame >= 3 {
                        vec![
                            egui::Event::PointerMoved(target),
                            egui::Event::PointerButton {
                                pos: target,
                                button: egui::PointerButton::Primary,
                                pressed: frame == 3,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
                |ui| {
                    state.catalogue_page(ui, &mut covers, &[], None);
                },
            );
            if frame == 2 {
                let label = |value: &str| {
                    output
                        .shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) if text.galley.text() == value => {
                                Some(text.visual_bounding_rect())
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("Missing {value} at width {width}"))
                };
                let catalogue = label("Client catalogue");
                assert!(label("Import detected clients").bottom() < catalogue.top());
                label("Legacy client");
                label("Retired client");
                let row = |title: &str| {
                    let heading = label(title);
                    output
                        .shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Rect(rect)
                                if rect.fill == super::super::SURFACE
                                    && rect.rect.contains(heading.center()) =>
                            {
                                Some(rect.rect)
                            }
                            _ => None,
                        })
                        .expect("Client heading must be inside its panel")
                };
                let short = row("Short client");
                let long = row("Long client");
                assert!(
                    (short.width() - long.width()).abs() < 1.0,
                    "width {width}: {short:?} {long:?}"
                );
                assert!(
                    (short.height() - long.height()).abs() < 1.0,
                    "width {width}: {short:?} {long:?}"
                );
                assert!(short.width() <= 340.0 + 1.0, "width {width}: {short:?}");
                assert!(short.right() <= screen.right() + 1.0);
                assert!(long.right() <= screen.right() + 1.0);
                if width < 1000.0 {
                    assert!(long.top() > short.bottom());
                } else {
                    assert!((short.top() - long.top()).abs() < 1.0);
                    assert!(long.left() > short.right());
                }
                target = long.center();
            }
            output.drop_without_applying_deltas();
        }
        assert_eq!(
            state.selected_client.as_deref(),
            Some("long"),
            "width {width}"
        );
    }
}

#[test]
fn catalogue_groups_installations_inside_matching_cards_and_actions_do_not_open_detail() {
    for (width, action) in [
        (460.0, "Edit installation"),
        (1100.0, "Edit installation"),
        (460.0, "Remove registration"),
        (1100.0, "Remove registration"),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut store = ClientStore::default();
        store.installations = vec![
            installation("first", "/first"),
            installation("second", "/second"),
        ];
        let mut custom = installation("Offline client", "/custom");
        custom.kind = ClientKind::Custom;
        custom.client_code = Some("local_only".into());
        store.installations.push(custom);
        let mut state = state(store);
        state.catalogue = vec![
            catalogue_client("ea_app", "EA App", "windows"),
            catalogue_client("epic_games", "Epic Games", "windows"),
        ];
        let mut covers = super::super::cover_art::CoverArt::default();
        let mut target = egui::Pos2::ZERO;
        for frame in 0..5 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 2600.0),
                    )),
                    events: if frame >= 3 {
                        vec![
                            egui::Event::PointerMoved(target),
                            egui::Event::PointerButton {
                                pos: target,
                                button: egui::PointerButton::Primary,
                                pressed: frame == 3,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
                |ui| {
                    state.catalogue_page(ui, &mut covers, &[], None);
                },
            );
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => {
                        Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
                    }
                    _ => None,
                })
                .collect();
            let panels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.fill == super::super::SURFACE => {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect();
            output.drop_without_applying_deltas();
            if frame == 2 {
                let label = |value: &str| {
                    labels
                        .iter()
                        .find(|(text, _)| text == value)
                        .unwrap_or_else(|| panic!("Missing {value}"))
                        .1
                };
                let card = |title: &str| {
                    *panels
                        .iter()
                        .find(|bounds| bounds.contains(label(title).center()))
                        .unwrap()
                };
                let ea = card("EA App");
                let epic = card("Epic Games");
                let offline = card("Offline client");
                for bounds in [ea, epic, offline] {
                    assert!(
                        bounds.left() >= 0.0 && bounds.right() <= width + 1.0,
                        "width {width}: {bounds:?}"
                    );
                }
                assert!(ea.contains(label("first · ea_app").center()));
                assert!(ea.contains(label("second · ea_app").center()));
                assert!(offline.contains(label("Offline client · local_only").center()));
                let open: Vec<_> = labels
                    .iter()
                    .filter(|(text, _)| text == "Open client")
                    .collect();
                assert_eq!(open.len(), 3);
                assert_eq!(
                    open.iter()
                        .filter(|(_, bounds)| ea.contains(bounds.center()))
                        .count(),
                    2
                );
                assert!(!open
                    .iter()
                    .any(|(_, bounds)| epic.contains(bounds.center())));
                assert!(
                    label("Import detected clients").bottom() < label("Client catalogue").top()
                );
                target = labels
                    .iter()
                    .filter(|(text, bounds)| text == action && ea.contains(bounds.center()))
                    .nth(1)
                    .unwrap()
                    .1
                    .center();
            }
        }
        assert!(state.selected_client.is_none());
        if action == "Edit installation" {
            assert_eq!(state.editor.as_ref().unwrap().installation.id, "second");
        } else {
            assert_eq!(state.remove.as_deref(), Some("second"));
        }
    }
}

#[test]
fn client_detail_cards_wrap_within_compact_and_wide_viewports_and_open_the_clicked_game() {
    for width in [460.0, 1000.0, 1500.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut store = ClientStore::default();
        let mut local = installation("Local client", "/local");
        local.kind = ClientKind::Custom;
        local.client_code = Some("community_client".into());
        store.installations.push(local);
        let mut state = state(store);
        let client = catalogue_client("community_client", "Community client", "windows_mac");
        state.catalogue.push(client.clone());
        state.selected_client = Some(client.code.clone());
        state.detail = Some(ClientDetails {
            client,
            total: 3,
            game_count: 3,
            page: 1,
            per_page: 40,
            games: (0..3)
                .map(|index| ClientGame {
                    title: format!("Connected adventure {index}"),
                    slug: format!("adventure-{index}"),
                    cover: None,
                    product_id: None,
                })
                .collect(),
        });
        let mut covers = super::super::cover_art::CoverArt::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1400.0));
        let mut target = egui::Pos2::ZERO;
        let mut selected = None;
        for frame in 0..5 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: if frame >= 3 {
                        vec![
                            egui::Event::PointerMoved(target),
                            egui::Event::PointerButton {
                                pos: target,
                                button: egui::PointerButton::Primary,
                                pressed: frame == 3,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
                |ui| {
                    selected = state.catalogue_page(ui, &mut covers, &[], None);
                },
            );
            if frame == 2 {
                let label = |value: &str| {
                    output
                        .shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) if text.galley.text() == value => {
                                Some(text.visual_bounding_rect())
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("Missing {value} at width {width}"))
                };
                let installation = label("Windows client · Wine / Proton prefix");
                let games = label("3 linked games");
                assert!(
                    games.top() - installation.bottom() >= 24.0,
                    "width {width}: {installation:?} {games:?}"
                );
                let titles: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Text(text)
                            if text.galley.text().starts_with("Connected adventure") =>
                        {
                            Some((text.galley.text(), text.visual_bounding_rect()))
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(titles.len(), 3, "width {width}");
                for (_, bounds) in &titles {
                    assert!(
                        bounds.left() >= screen.left() && bounds.right() <= screen.right(),
                        "width {width}: {bounds:?}"
                    );
                }
                if width >= 1000.0 {
                    assert!((titles[0].1.top() - titles[1].1.top()).abs() < 1.0);
                } else {
                    assert!(titles[1].1.top() > titles[0].1.bottom());
                }
                target = titles[1].1.center();
            }
            output.drop_without_applying_deltas();
        }
        assert_eq!(
            selected,
            Some(CatalogueAction::Game("adventure-1".into())),
            "width {width}"
        );
    }
}

#[test]
fn relinking_a_game_preserves_its_existing_executable_and_edit_identity() {
    let mut existing = binding("first");
    existing.game_executable = Some("/shared/drive_c/game.exe".into());
    let mut store = ClientStore::default();
    store.bindings.push(existing.clone());
    let mut state = state(store);
    state.open_binding(binding("first"));
    let editor = state.binding_editor.as_mut().unwrap();
    assert_eq!(editor.binding.game_executable, existing.game_executable);
    editor.binding.distribution = "ea".into();
    assert_eq!(editor.original_key, Some(binding_key(&existing)));
}

#[test]
fn load_failure_disables_mutation_and_is_visible_in_the_client_panel() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut state = state(ClientStore::default());
    state.store = None;
    state.load_error = Some("Client registrations are malformed".into());
    let labels = render(&context, vec![], |ui| state.section(ui, &[]));
    assert!(labels
        .iter()
        .any(|(text, _)| text == "Client registrations are malformed"));
    assert!(!labels
        .iter()
        .any(|(text, _)| text == "Register existing client"));
}

#[test]
fn installer_requires_an_existing_absolute_windows_file_and_reports_errors_in_its_dialog() {
    let directory =
        crate::runner_migration::unique_dir(&std::env::temp_dir(), "client-ui-installer-test")
            .unwrap();
    let file = directory.join("client.EXE");
    std::fs::write(&file, []).unwrap();
    let other = directory.join("client.txt");
    std::fs::write(&other, []).unwrap();
    let valid = validate_installer(file.to_str().unwrap());
    let invalid = validate_installer(other.to_str().unwrap());
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(other).unwrap();
    std::fs::remove_dir(directory).unwrap();
    assert!(valid.is_ok());
    assert!(validate_installer("client.exe").is_err());
    assert!(validate_installer("/missing/client.exe").is_err());
    assert!(invalid.is_err());
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut state = state(ClientStore::default());
    state.open_installer(ClientKind::BattleNet);
    state.notice = Some(Err("Client installer validation failed".into()));
    let mut labels = Vec::new();
    for _ in 0..3 {
        labels = render(&context, vec![], |_| state.install_dialog(&context, &[]));
    }
    assert!(labels
        .iter()
        .any(|(text, _)| text == "Client installer validation failed"));
}

#[test]
fn detail_link_selects_the_clicked_instance_and_unverified_play_does_not_run() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut store = ClientStore::default();
    store.installations = vec![
        installation("first", "/first"),
        installation("second", "/second"),
    ];
    store.bindings = vec![binding("first")];
    let mut state = state(store);
    let requirements = vec![("ea_app".into(), "ea_app".into(), None)];
    let mut target = egui::Pos2::ZERO;
    for frame in 0..5 {
        let events = if frame < 3 {
            vec![]
        } else {
            vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 3,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        let labels = render(&context, events, |ui| {
            state.detail_controls(ui, "example-game", "Example game", &requirements, &[], None);
        });
        if frame == 2 {
            target = labels
                .iter()
                .filter(|(text, _)| text == "Link this game")
                .nth(1)
                .unwrap()
                .1
                .center();
        }
    }
    assert_eq!(
        state
            .binding_editor
            .as_ref()
            .unwrap()
            .binding
            .installation_id,
        "second"
    );
    state.binding_editor = None;
    for frame in 0..5 {
        let events = if frame < 3 {
            vec![]
        } else {
            vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 3,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        let labels = render(&context, events, |ui| {
            state.detail_controls(ui, "example-game", "Example game", &requirements, &[], None);
        });
        if frame == 2 {
            target = labels
                .iter()
                .find(|(text, _)| text == "Play")
                .unwrap()
                .1
                .center();
        }
    }
    assert!(!state.busy);
    assert!(state.notice.is_none());
}

#[test]
fn detected_epic_games_require_a_manual_penguin_link_and_preserve_manifest_identity() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut installed = installation("epic", "/epic");
    installed.kind = ClientKind::EpicGames;
    let mut store = ClientStore::default();
    store.installations.push(installed);
    let mut state = state(store);
    state
        .tx
        .send(Task::Games(
            "epic".into(),
            Ok(vec![crate::game_clients::DetectedClientGame {
                title: "Manifest game".into(),
                catalog_item_id: Some("catalogue-id".into()),
                install_path: "/epic/drive_c/Games/Manifest".into(),
            }]),
        ))
        .unwrap();
    state.poll();
    assert!(state.store.as_ref().unwrap().bindings.is_empty());
    let mut target = egui::Pos2::ZERO;
    for frame in 0..5 {
        let events = if frame < 3 {
            vec![]
        } else {
            vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 3,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        let labels = render(&context, events, |ui| state.section(ui, &[]));
        if frame == 2 {
            target = labels
                .iter()
                .find(|(text, _)| text == "Link detected game")
                .unwrap()
                .1
                .center();
        }
    }
    let editor = state.binding_editor.as_ref().unwrap();
    assert_eq!(editor.binding.title, "Manifest game");
    assert_eq!(editor.binding.installation_id, "epic");
    assert_eq!(editor.binding.distribution, "epic");
    assert_eq!(editor.binding.product_id.as_deref(), Some("catalogue-id"));
    assert!(editor.binding.slug.is_empty());
    assert!(editor.binding.game_executable.is_none());
    assert!(!state.busy);
}

#[test]
fn custom_catalogue_requirements_match_only_their_registered_client_code() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut first = installation("first", "/first");
    first.kind = ClientKind::Custom;
    first.client_code = Some("community_client".into());
    let mut second = installation("second", "/second");
    second.kind = ClientKind::Custom;
    second.client_code = Some("other_client".into());
    let mut store = ClientStore::default();
    store.installations = vec![first, second];
    let mut state = state(store);
    state.catalogue.push(ClientDefinition {
        code: "community_client".into(),
        label: "Community Client".into(),
        legacy: false,
        website_url: None,
        active: true,
        platform: None,
        description: String::new(),
        cover_url: None,
        launch: None,
    });
    let requirements = vec![("community_client".into(), "community_client".into(), None)];
    let mut target = egui::Pos2::ZERO;
    for frame in 0..5 {
        let events = if frame < 3 {
            vec![]
        } else {
            vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 3,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        let labels = render(&context, events, |ui| {
            state.detail_controls(ui, "example-game", "Example game", &requirements, &[], None);
        });
        if frame == 2 {
            assert!(labels
                .iter()
                .any(|(text, _)| text.contains("Community Client")));
            assert!(!labels.iter().any(|(text, _)| text == "second"));
            target = labels
                .iter()
                .find(|(text, _)| text == "Link this game")
                .unwrap()
                .1
                .center();
        }
    }
    assert_eq!(
        state
            .binding_editor
            .as_ref()
            .unwrap()
            .binding
            .installation_id,
        "first"
    );
}

#[test]
fn steam_managed_client_editor_keeps_runtime_and_profile_fields_read_only() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut client = installation("steam-client", "/steam/compatdata/2147483649/pfx");
    client.steam_shortcut = Some("2147483649".into());
    client.proton = true;
    let mut store = ClientStore::default();
    store.installations.push(client.clone());
    let mut state = state(store);
    state.editor = Some(Editor {
        installation: client.clone(),
        acknowledge_shared: false,
    });
    let mut labels = Vec::new();
    for _ in 0..3 {
        labels = render(&context, vec![], |_| state.edit_dialog(&context, &[]));
    }
    assert!(labels
        .iter()
        .any(|(text, _)| text.contains("Steam manages Proton")));
    for editable in [
        "Runner folder (empty = system Wine)",
        "Use Proton rather than Wine",
        "No environment profile",
    ] {
        assert!(!labels.iter().any(|(text, _)| text == editable));
    }
    let edited = &state.editor.as_ref().unwrap().installation;
    assert_eq!(edited.steam_shortcut, client.steam_shortcut);
    assert_eq!(edited.prefix, client.prefix);
    assert_eq!(edited.executable, client.executable);
    assert!(edited.proton);
}
