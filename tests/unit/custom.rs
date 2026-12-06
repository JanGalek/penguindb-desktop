use super::*;

#[test]
fn rejects_bad_launchers() {
    let mut l = CustomLauncher {
        id: "mine".into(),
        name: "Mine".into(),
        games: vec![CustomGame {
            id: "a".into(),
            title: "A".into(),
            command: "true".into(),
            ..Default::default()
        }],
    };
    assert!(validate(&l).is_ok());
    l.games.push(l.games[0].clone());
    assert!(validate(&l).is_err());
    l.id = "../x".into();
    assert!(validate(&l).is_err());
}

#[test]
fn backup_restore_replaces_matching_launchers_and_keeps_other_ones() {
    let current = vec![
        CustomLauncher {
            id: "shared".into(),
            name: "Old name".into(),
            ..Default::default()
        },
        CustomLauncher {
            id: "local".into(),
            name: "Keep me".into(),
            ..Default::default()
        },
    ];
    let restored = vec![CustomLauncher {
        id: "shared".into(),
        name: "Backup name".into(),
        ..Default::default()
    }];

    let merged = merge_restored_launchers(current, restored).unwrap();
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].name, "Backup name");
    assert_eq!(merged[1].name, "Keep me");
}
