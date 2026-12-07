use super::*;

#[test]
fn web_title_classification_matches_aliases_but_never_guesses_similar_or_ambiguous_games() {
    let check = |games| {
        serde_json::from_value::<TitleCheck>(serde_json::json!({
            "games": games, "canSuggest": false, "requiresConfirmation": false
        }))
        .unwrap()
    };
    let alias =
        serde_json::json!({"slug":"canonical","title":"Different canonical title","exact":true});
    assert_eq!(
        check(serde_json::json!([alias.clone()]))
            .exact_match()
            .unwrap()
            .slug,
        "canonical"
    );
    assert!(
        check(serde_json::json!([{"slug":"similar","title":"Similar title","exact":false}]))
            .exact_match()
            .is_none()
    );
    assert!(check(
        serde_json::json!([alias, {"slug":"another","title":"Another edition","exact":true}])
    )
    .exact_match()
    .is_none());
}

fn game(title: &str) -> MatchedGame {
    MatchedGame {
        slug: title.to_lowercase().replace(' ', "-"),
        title: title.into(),
        cover: None,
        report_count: 1,
        rating: Some("Gold".into()),
    }
}

#[test]
fn reads_single_and_multiple_legacy_manual_links() {
    let links: ManualLinks = serde_json::from_value(serde_json::json!({
        "links": {
            "steam:1": {"slug": "one", "title": "One"},
            "lutris:2": [
                {"slug": "two", "title": "Two"},
                {"slug": "three", "title": "Three"}
            ]
        }
    }))
    .unwrap();
    assert_eq!(links.get("steam", "1").unwrap().len(), 1);
    assert_eq!(links.get("lutris", "2").unwrap().len(), 2);
}

#[test]
fn adds_and_removes_individual_manual_links() {
    let mut links = ManualLinks::default();
    links.add("steam", "1", &game("One"));
    links.add("steam", "1", &game("Two"));
    links.add("steam", "1", &game("Two"));
    assert_eq!(links.get("steam", "1").unwrap().len(), 2);
    assert!(links.remove_one("steam", "1", "one"));
    assert_eq!(links.get("steam", "1").unwrap()[0].slug, "two");
}

#[test]
fn encodes_search_and_lookup_query_parameters() {
    assert_eq!(
        api_path("/games", &[("q", "A Game & More"), ("page", "1")]).unwrap(),
        "/games?q=A+Game+%26+More&page=1"
    );
    assert_eq!(
        api_path(
            "/games",
            &[
                ("q", ""),
                ("page", "2"),
                ("perPage", "24"),
                ("sort", "popular")
            ]
        )
        .unwrap(),
        "/games?q=&page=2&perPage=24&sort=popular"
    );
}

#[test]
fn explicit_matches_and_card_metadata_survive_reload_and_unlink_removes_them() {
    let path = std::env::temp_dir()
        .join(format!("penguindb-persist-matches-{}", std::process::id()))
        .join("native-matches.json");
    let mut matched = game("One");
    matched.cover = Some("https://images.igdb.com/igdb/image/upload/t_cover_big/one.jpg".into());
    let mut links = ManualLinks::default();
    links.remember_match("steam", "1", &matched);
    links.save_to(&path).unwrap();
    let mut reopened = ManualLinks::load_from(&path).unwrap();
    let (key, cached) = reopened.cached_matches().next().unwrap();
    assert_eq!(key, "steam:1");
    assert_eq!(cached.slug, matched.slug);
    assert_eq!(cached.cover, matched.cover);
    assert_eq!(cached.report_count, matched.report_count);
    assert_eq!(cached.rating, matched.rating);
    assert!(reopened.remove("steam", "1"));
    reopened.save_to(&path).unwrap();
    let unlinked = ManualLinks::load_from(&path).unwrap();
    assert!(unlinked.get("steam", "1").is_none());
    assert_eq!(unlinked.cached_matches().count(), 0);
    assert!(unlinked.cached_games.is_empty());
    fs::remove_file(&path).unwrap();
    fs::remove_dir(path.parent().unwrap()).unwrap();
}

#[test]
fn refreshing_matches_keeps_multiple_manual_links_and_their_precedence() {
    let mut links = ManualLinks::default();
    links.add("lutris", "1", &game("One"));
    links.add("lutris", "1", &game("Two"));
    let mut refreshed = game("One");
    refreshed.report_count = 12;
    links.remember_match("lutris", "1", &refreshed);
    assert_eq!(links.get("lutris", "1").unwrap().len(), 2);
    assert_eq!(links.cached_matches().next().unwrap().1.report_count, 12);
    links.remove_one("lutris", "1", "one");
    assert_eq!(links.cached_matches().next().unwrap().1.slug, "two");
    assert!(!links.cached_games.contains_key("one"));
}
