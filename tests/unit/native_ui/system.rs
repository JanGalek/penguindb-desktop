use super::*;

#[test]
fn edits_accept_string_ram_and_preserve_unrecognized_saved_specs() {
    let saved: SavedSystem = serde_json::from_value(json!({
        "id": "system-1",
        "name": "My PC",
        "kind": "desktop",
        "default": true,
        "specs": {
            "cpu": "Old CPU",
            "ramGb": "16",
            "cpuFeatures": ["avx2"]
        },
        "gear": {"gamepad": "Controller"}
    }))
    .unwrap();
    let mut info = system_info_from_saved(&saved).unwrap();
    assert_eq!(info.ram_gb, 16);
    info.gear = saved.gear.clone();
    assert_eq!(info.gear["gamepad"], "Controller");
    info.cpu = "New CPU".into();

    let body = system_payload("Renamed PC", "desktop", &info, Some(&saved.specs)).unwrap();
    assert_eq!(body["specs"]["cpu"], "New CPU");
    assert_eq!(body["specs"]["ramGb"], 16);
    assert_eq!(body["specs"]["cpuFeatures"], json!(["avx2"]));
    assert_eq!(body["gear"]["gamepad"], "Controller");
    assert!(body["specs"].get("gear").is_none());
}

#[test]
fn saved_system_routes_reject_path_injection() {
    assert_eq!(
        system_path("550e8400-e29b-41d4-a716-446655440000", "/default").unwrap(),
        "/me/systems/550e8400-e29b-41d4-a716-446655440000/default"
    );
    assert!(system_path("../other", "").is_err());
}

#[test]
fn automatic_sync_updates_hardware_without_overwriting_equipment_or_extra_specs() {
    let saved: SavedSystem = serde_json::from_value(json!({
        "id": "system-1",
        "name": "My PC",
        "kind": "desktop",
        "default": true,
        "specs": {
            "distro": "Old Linux",
            "cpu": "Saved CPU",
            "ramGb": 32,
            "cpuFeatures": ["avx2"]
        },
        "gear": {
            "gamepad": "My controller",
            "storage": ""
        }
    }))
    .unwrap();
    let detected = crate::system::SystemInfo {
        distro: "New Linux".into(),
        gear: BTreeMap::from([
            ("gamepad".into(), "Detected controller".into()),
            ("storage".into(), "Detected SSD".into()),
        ]),
        ..Default::default()
    };

    let body = sync_payload(&saved, &detected).unwrap().unwrap();
    assert_eq!(body["specs"]["distro"], "New Linux");
    assert_eq!(body["specs"]["cpu"], "Saved CPU");
    assert_eq!(body["specs"]["ramGb"], 32);
    assert_eq!(body["specs"]["cpuFeatures"], json!(["avx2"]));
    assert_eq!(body["gear"]["gamepad"], "My controller");
    assert_eq!(body["gear"]["storage"], "Detected SSD");

    let updated: SavedSystem = serde_json::from_value(json!({
        "id": saved.id,
        "name": saved.name,
        "kind": saved.kind,
        "default": saved.is_default,
        "specs": body["specs"],
        "gear": body["gear"]
    }))
    .unwrap();
    assert!(sync_payload(&updated, &detected).unwrap().is_none());
}
