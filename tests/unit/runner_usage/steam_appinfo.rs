use super::*;

pub(crate) fn cache(apps: &[(u32, &str)], version: u32) -> Vec<u8> {
    common_cache(apps, version, "oslist")
}

pub(crate) fn title_cache(apps: &[(u32, &str)], version: u32) -> Vec<u8> {
    common_cache(apps, version, "name")
}

fn common_cache(apps: &[(u32, &str)], version: u32, field: &str) -> Vec<u8> {
    let names = ["appinfo", "common", field];
    let mut cache = Vec::from(version.to_le_bytes());
    cache.extend(1u32.to_le_bytes());
    if version == 0x07564429 {
        cache.extend(0u64.to_le_bytes());
    }
    for (id, platforms) in apps {
        let mut entry = vec![0; if version == 0x07564427 { 40 } else { 60 }];
        for (index, kind) in [(0, 0), (1, 0), (2, 1)] {
            entry.push(kind);
            if version == 0x07564429 {
                entry.extend((index as u32).to_le_bytes());
            } else {
                entry.extend(names[index].as_bytes());
                entry.push(0);
            }
        }
        entry.extend(platforms.as_bytes());
        entry.extend([0, 8, 8, 8]);
        cache.extend(id.to_le_bytes());
        cache.extend((entry.len() as u32).to_le_bytes());
        cache.extend(entry);
    }
    cache.extend(0u32.to_le_bytes());
    if version == 0x07564429 {
        let offset = cache.len() as u64;
        cache[8..16].copy_from_slice(&offset.to_le_bytes());
        cache.extend((names.len() as u32).to_le_bytes());
        for name in names {
            cache.extend(name.as_bytes());
            cache.push(0);
        }
    }
    cache
}

#[test]
fn reads_owned_game_names_from_indexed_and_legacy_appinfo_without_api_matching() {
    for version in [0x07564427, 0x07564428, 0x07564429] {
        let bytes = title_cache(
            &[
                (10, "Half-Life"),
                (10180, "Call of Duty"),
                (1030830, "Mafia II"),
            ],
            version,
        );
        let selected = ["10".into(), "1030830".into()].into();
        assert_eq!(
            titles(&bytes, &selected).unwrap(),
            [
                ("10".into(), "Half-Life".into()),
                ("1030830".into(), "Mafia II".into()),
            ]
            .into()
        );
    }
}

#[test]
fn reads_installed_platforms_from_indexed_and_legacy_appinfo() {
    for version in [0x07564427, 0x07564428, 0x07564429] {
        let bytes = cache(
            &[(1, "windows"), (2, "windows,linux"), (3, "macos")],
            version,
        );
        let platforms = platforms(&bytes, &["1".into(), "2".into()].into()).unwrap();
        assert_eq!(
            platforms,
            [
                ("1".into(), "windows".into()),
                ("2".into(), "windows,linux".into())
            ]
            .into()
        );
    }
}

#[test]
fn rejects_truncated_appinfo_and_invalid_key_indexes() {
    let installed = ["1".into()].into();
    for version in [0x07564427, 0x07564428, 0x07564429] {
        let bytes = cache(&[(1, "windows")], version);
        assert!(platforms(&bytes[..bytes.len() - 1], &installed).is_err());
        assert!(platforms(&bytes[..4], &installed).is_err());
    }
    let mut bytes = cache(&[(1, "windows")], 0x07564429);
    bytes[85..89].copy_from_slice(&999u32.to_le_bytes());
    assert!(platforms(&bytes, &installed).is_err());
}
