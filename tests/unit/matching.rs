use super::*;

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
fn exact_title_matching_normalizes_punctuation_and_trademarks() {
    let candidates = [game("Baldur’s Gate® 3"), game("Battle.net")];
    assert_eq!(
        candidates
            .iter()
            .find(
                |candidate| normalize_title(&candidate.title) == normalize_title("Baldur's Gate 3")
            )
            .map(|candidate| candidate.slug.as_str()),
        Some("baldur’s-gate®-3")
    );
}

#[test]
fn exact_title_matching_does_not_make_fuzzy_guesses() {
    let candidates = [game("Battlement")];
    let wanted = normalize_title("Battle.net");
    assert!(!candidates
        .iter()
        .any(|candidate| normalize_title(&candidate.title) == wanted));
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
