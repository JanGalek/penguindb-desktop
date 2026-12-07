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

#[test]
fn report_versions_are_fetched_fresh_even_with_query_parameters() {
    for path in ["/report-options", "/report-options?refresh=1"] {
        assert!(cache_key(&reqwest::Method::GET, None, "https://example.test", path).is_none());
    }
}

#[test]
fn game_detail_and_client_catalogue_revalidate_fresh_cache_and_keep_search_cached() {
    use std::io::{Read, Write};
    let folder =
        crate::runner_migration::unique_dir(&std::env::temp_dir(), "detail-cache-test").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let cache = ApiCache {
        path: Some(folder.join("api-cache.json")),
        entries: BTreeMap::from([
            (
                format!("{base}/games/example"),
                CacheEntry {
                    saved_at_ms: now_ms().unwrap(),
                    value: serde_json::json!({"version": 1}),
                },
            ),
            (
                format!("{base}/clients"),
                CacheEntry {
                    saved_at_ms: now_ms().unwrap(),
                    value: serde_json::json!({"version": 1}),
                },
            ),
            (
                format!("{base}/clients/community?page=2"),
                CacheEntry {
                    saved_at_ms: now_ms().unwrap(),
                    value: serde_json::json!({"version": 1}),
                },
            ),
            (
                format!("{base}/games"),
                CacheEntry {
                    saved_at_ms: now_ms().unwrap(),
                    value: serde_json::json!({"cached": true}),
                },
            ),
        ]),
        ..Default::default()
    };
    assert!(API_CACHE.set(Mutex::new(cache)).is_ok());
    let server = std::thread::spawn(move || {
        for path in ["/games/example", "/clients", "/clients/community?page=2"] {
            for version in [2, 3] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut bytes = [0; 2048];
                let size = stream.read(&mut bytes).unwrap();
                assert!(std::str::from_utf8(&bytes[..size])
                    .unwrap()
                    .starts_with(&format!("GET /api/v1{path} ")));
                let body = format!("{{\"version\":{version}}}");
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        }
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    for path in ["/games/example", "/clients", "/clients/community?page=2"] {
        for version in [2, 3] {
            let value = runtime
                .block_on(request(
                    reqwest::Method::GET,
                    base.clone(),
                    path.into(),
                    None,
                    None,
                ))
                .unwrap();
            assert_eq!(value["version"], version);
        }
    }
    assert_eq!(
        runtime
            .block_on(request(
                reqwest::Method::GET,
                base,
                "/games".into(),
                None,
                None
            ))
            .unwrap()["cached"],
        true
    );
    server.join().unwrap();
    std::fs::remove_dir_all(folder).unwrap();
}
