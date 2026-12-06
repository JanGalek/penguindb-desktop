use super::*;

#[test]
fn cache_serves_fresh_values_and_keeps_expired_values_for_offline_use() {
    let key = "https://example.test/api/v1/games";
    let cache = ApiCache {
        entries: BTreeMap::from([(
            key.into(),
            CacheEntry {
                saved_at_ms: 10,
                value: serde_json::json!({"games": []}),
            },
        )]),
        ..ApiCache::default()
    };
    assert_eq!(
        cache.get(key, 10 + CACHE_TTL_MS - 1, false),
        Some(serde_json::json!({"games": []}))
    );
    assert_eq!(cache.get(key, 10 + CACHE_TTL_MS, false), None);
    assert_eq!(
        cache.get(key, 10 + CACHE_TTL_MS, true),
        Some(serde_json::json!({"games": []}))
    );
}

#[test]
fn only_unauthenticated_get_requests_are_cached() {
    assert!(cache_key(
        &reqwest::Method::GET,
        None,
        "https://example.test",
        "/games"
    )
    .is_some());
    assert!(cache_key(
        &reqwest::Method::GET,
        Some("token"),
        "https://example.test",
        "/me"
    )
    .is_none());
    assert!(cache_key(
        &reqwest::Method::POST,
        None,
        "https://example.test",
        "/games"
    )
    .is_none());
}

#[test]
fn cache_entries_persist_and_can_be_cleared() {
    let folder = std::env::temp_dir().join(format!(
        "penguindb-api-cache-test-{}-{}",
        std::process::id(),
        now_ms().unwrap()
    ));
    std::fs::create_dir(&folder).unwrap();
    let path = folder.join("api-cache.json");
    let key = "https://example.test/api/v1/games";
    let value = serde_json::json!({"games": []});
    let mut cache = ApiCache {
        path: Some(path.clone()),
        ..ApiCache::default()
    };
    cache
        .insert(key.into(), value.clone(), now_ms().unwrap())
        .unwrap();

    let mut loaded = ApiCache::load_from(path);
    assert_eq!(loaded.get(key, now_ms().unwrap(), false), Some(value));
    loaded.clear().unwrap();
    assert_eq!(loaded.entries.len(), 0);
    std::fs::remove_dir(folder).unwrap();
}
#[test]
fn game_title_checks_are_not_cached_before_submission() {
    assert!(super::cache_key(
        &reqwest::Method::GET,
        None,
        "https://example.test",
        "/game-requests?q=Game"
    )
    .is_none());
}
