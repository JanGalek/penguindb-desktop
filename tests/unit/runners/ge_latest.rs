use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        Self(runner_migration::unique_dir(&std::env::temp_dir(), "ge-latest-test").unwrap())
    }

    fn runner(&self, name: &str, tag: &str, stamp: u32, identifier: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("version"), format!("{stamp} {tag}\n")).unwrap();
        fs::write(path.join("proton"), tag).unwrap();
        fs::set_permissions(path.join("proton"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(path.join("compatibilitytool.vdf"), format!(
            r#""compatibilitytools" {{ "compat_tools" {{ "{identifier}" {{ "install_path" "." "display_name" "{name}" "from_oslist" "windows" "to_oslist" "linux" }} }} }}"#
        )).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn latest_preserves_steam_identity_and_backup_and_never_downgrades() {
    let fixture = Fixture::new();
    fixture.runner("GE-Proton11-2-x86_64", "GE-Proton11-2", 1, "version-2");
    fixture.runner("GE-Proton10-100", "GE-Proton10-100", 2, "version-100");
    let newest = fixture.runner("GE-Proton11-17-x86_64", "GE-Proton11-17", 3, "version-17");
    fixture.runner(NAME, "GE-Proton11-9", 0, "existing-steam-latest-id");
    let launcher = fixture.0.join("launcher");
    fs::create_dir(&launcher).unwrap();
    symlink(fixture.0.join(NAME), launcher.join(NAME)).unwrap();
    let updated = update(&fixture.0).unwrap();
    assert!(updated.changed);
    assert_eq!(updated.version, "GE-Proton11-17");
    assert_eq!(
        fs::read_to_string(launcher.join(NAME).join("proton")).unwrap(),
        "GE-Proton11-17"
    );
    let backup = PathBuf::from(updated.backup.unwrap());
    assert_eq!(
        fs::read_to_string(backup.join("proton")).unwrap(),
        "GE-Proton11-9"
    );
    assert_eq!(
        fs::metadata(fixture.0.join(NAME).join("proton"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
    let mut alias_manifest = manifest(&fixture.0.join(NAME)).unwrap();
    assert_eq!(
        tools(&mut alias_manifest).unwrap()[0].0,
        "existing-steam-latest-id"
    );
    let mut source_manifest = manifest(&newest).unwrap();
    assert_eq!(tools(&mut source_manifest).unwrap()[0].0, "version-17");
    fixture.runner("GE-Proton11-16-x86_64", "GE-Proton11-16", 4, "version-16");
    let unchanged = update(&fixture.0).unwrap();
    assert!(!unchanged.changed && unchanged.backup.is_none());
    assert_eq!(unchanged.version, "GE-Proton11-17");
    fs::remove_dir_all(&newest).unwrap();
    let retained = update(&fixture.0).unwrap();
    assert!(!retained.changed);
    assert_eq!(retained.version, "GE-Proton11-17");
    assert!(fixture.0.join(NAME).join("proton").is_file());
    for name in [
        "GE-Proton11-2-x86_64",
        "GE-Proton10-100",
        "GE-Proton11-16-x86_64",
    ] {
        fs::remove_dir_all(fixture.0.join(name)).unwrap();
    }
    let alias_only = update(&fixture.0).unwrap();
    assert!(!alias_only.changed && alias_only.backup.is_none());
    assert_eq!(alias_only.version, "GE-Proton11-17");
}

#[test]
fn failed_copy_preserves_latest_and_cleans_preparation() {
    let fixture = Fixture::new();
    fixture.runner(NAME, "GE-Proton11-9", 0, "latest-id");
    let new = fixture.runner("GE-Proton11-17", "GE-Proton11-17", 1, "version-17");
    symlink("/outside-the-runner", new.join("external")).unwrap();
    assert!(update(&fixture.0)
        .unwrap_err()
        .contains("outside the runner"));
    assert_eq!(
        fs::read_to_string(fixture.0.join(NAME).join("proton")).unwrap(),
        "GE-Proton11-9"
    );
    assert!(fs::read_dir(&fixture.0).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".penguindb-latest")));
}

#[test]
fn shared_alias_links_are_idempotent_and_keep_launcher_owned_copies() {
    let fixture = Fixture::new();
    fixture.runner("GE-Proton11-17", "GE-Proton11-17", 1, "version-17");
    update(&fixture.0).unwrap();
    let first = fixture.0.join("first");
    let second = fixture.0.join("second");
    fs::create_dir(&first).unwrap();
    fs::create_dir(first.join(NAME)).unwrap();
    fs::write(first.join(NAME).join("original"), b"keep").unwrap();
    let locations: Vec<_> = [&first, &second]
        .into_iter()
        .map(|path| crate::runners::Location {
            launcher: "steam",
            label: "Steam",
            path: path.clone(),
            flatpak: false,
            kind: "proton",
            rename_to_tag: false,
            anchor: path.clone(),
        })
        .collect();
    let warnings = link_shared(&fixture.0, &locations);
    assert_eq!(warnings.len(), 1);
    assert_eq!(
        fs::read(first.join(NAME).join("original")).unwrap(),
        b"keep"
    );
    assert_eq!(
        fs::canonicalize(second.join(NAME)).unwrap(),
        fs::canonicalize(fixture.0.join(NAME)).unwrap()
    );
    assert_eq!(link_shared(&fixture.0, &locations).len(), 1);
}

#[test]
fn ambiguous_builds_do_not_create_latest() {
    let fixture = Fixture::new();
    fixture.runner("GE-Proton11-17-first", "GE-Proton11-17", 1, "first");
    fixture.runner("GE-Proton11-17-second", "GE-Proton11-17", 2, "second");
    assert!(update(&fixture.0).unwrap_err().contains("Multiple builds"));
    assert!(!fixture.0.join(NAME).exists());
}

#[test]
fn older_ambiguous_builds_do_not_block_the_newest_version() {
    let fixture = Fixture::new();
    fixture.runner("GE-Proton10-1-first", "GE-Proton10-1", 1, "first");
    fixture.runner("GE-Proton10-1-second", "GE-Proton10-1", 2, "second");
    fixture.runner("GE-Proton11-17", "GE-Proton11-17", 3, "newest");
    let updated = update(&fixture.0).unwrap();
    assert!(updated.changed);
    assert_eq!(updated.version, "GE-Proton11-17");
}

#[test]
fn conflicting_steam_identifier_does_not_replace_latest() {
    let fixture = Fixture::new();
    fixture.runner(NAME, "GE-Proton11-9", 0, "version-9");
    fixture.runner("GE-Proton11-9", "GE-Proton11-9", 0, "version-9");
    fixture.runner("GE-Proton11-17", "GE-Proton11-17", 1, "version-17");
    assert!(update(&fixture.0).unwrap_err().contains("also belongs"));
    assert_eq!(
        fs::read_to_string(fixture.0.join(NAME).join("proton")).unwrap(),
        "GE-Proton11-9"
    );
}
