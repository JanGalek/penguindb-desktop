use super::*;

#[test]
fn round_trips_and_edits() {
    let text = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"480\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"old \\\"q\\\"\"\n\t\t\t\t\t\t\"Playtime\"\t\t\"5\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";
    let mut tree = parse(text).unwrap();
    assert_eq!(serialize(&tree), text);
    let root = child(&mut tree, "UserLocalConfigStore").unwrap();
    let apps = child(
        child(
            child(child(root, "Software").unwrap(), "valve").unwrap(),
            "steam",
        )
        .unwrap(),
        "apps",
    )
    .unwrap();
    let app = child(apps, "480").unwrap();
    set_value(app, "LaunchOptions", "gamemoderun %command%");
    let out = serialize(&tree);
    assert!(out.contains("\"LaunchOptions\"\t\t\"gamemoderun %command%\""));
    assert!(out.contains("\"Playtime\""));
    let reparsed = parse(&out).unwrap();
    assert_eq!(reparsed, tree);
}

#[test]
fn rejects_unbalanced() {
    assert!(parse("\"a\" { \"b\" \"c\"").is_err());
}

#[test]
#[ignore = "reads this machine's Steam configuration"]
fn parses_local_steam_config() {
    let root = crate::launchers::find_steam().expect("steam").0;
    for user in std::fs::read_dir(root.join("userdata")).unwrap().flatten() {
        let Ok(text) = std::fs::read_to_string(user.path().join("config/localconfig.vdf")) else {
            continue;
        };
        let tree = parse(&text).unwrap();
        let again = parse(&serialize(&tree)).unwrap();
        assert_eq!(tree, again);
        println!("{} ok ({} bytes)", user.path().display(), text.len());
    }
}
