use super::{data_home_for, vdf_values};
use std::path::{Path, PathBuf};

#[test]
fn reads_vdf_values() {
    let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"480\"\n\t\"name\"\t\t\"Spacewar\"\n}";
    assert_eq!(vdf_values(text, "appid").next().as_deref(), Some("480"));
    assert_eq!(vdf_values(text, "name").next().as_deref(), Some("Spacewar"));
    assert!(vdf_values(text, "missing").next().is_none());
}

#[test]
fn flatpak_uses_host_data_home_for_native_steam_and_shared_runners() {
    assert_eq!(
        data_home_for(
            Path::new("/home/deck"),
            Some(PathBuf::from("/app/data")),
            true
        ),
        PathBuf::from("/home/deck/.local/share")
    );
    assert_eq!(
        data_home_for(
            Path::new("/home/deck"),
            Some(PathBuf::from("/custom/data")),
            false
        ),
        PathBuf::from("/custom/data")
    );
}

#[test]
fn converts_iso_dates() {
    assert_eq!(super::iso_to_epoch("1970-01-02T00:00:01.5Z"), Some(86_401));
    assert_eq!(
        super::iso_to_epoch("2026-04-29T05:16:53.676Z"),
        Some(1_777_439_813)
    );
    assert_eq!(super::iso_to_epoch("nonsense"), None);
}

#[test]
fn parses_shortcuts() {
    let mut d = b"\0shortcuts\0\x000\0\x02appid\0".to_vec();
    d.extend_from_slice(&0x8000_0001u32.to_le_bytes());
    d.extend_from_slice(b"\x01AppName\0My Game\0\x08\x08");
    assert_eq!(
        super::parse_shortcuts(&d),
        vec![(0x8000_0001, "My Game".to_string())]
    );
}

#[test]
#[ignore = "reads the launchers installed on this machine"]
fn scans_this_machine() {
    for l in [
        super::scan_steam(),
        super::scan_lutris(),
        super::scan_heroic(),
        super::scan_bottles(),
    ] {
        println!(
            "{}: root={:?} games={} installed={} nonsteam={} err={:?} first={:?}",
            l.kind,
            l.root,
            l.games.len(),
            l.games.iter().filter(|g| g.installed).count(),
            l.games.iter().filter(|g| g.nonsteam).count(),
            l.error,
            l.games.first().map(|g| &g.title)
        );
    }
}
