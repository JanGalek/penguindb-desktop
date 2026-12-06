use super::*;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        Self(unique_dir(&std::env::temp_dir(), "migration-test").unwrap())
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn runner(&self, name: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("runner"), b"original").unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn nested_runner_migration_fits_worker_stack_and_preserves_backup() {
    let fixture = Fixture::new();
    let source = fixture.runner("launcher/GE");
    let destination = fixture.path("shared/GE");
    let nested = source.join(std::iter::repeat_n("nested", 24).collect::<PathBuf>());
    fs::create_dir_all(&nested).unwrap();
    let payload = vec![42u8; 150_000];
    fs::write(nested.join("payload"), &payload).unwrap();

    let original = source.clone();
    let shared = destination.clone();
    let backup = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || copy_and_replace(&original, &shared, &mut |_| {}, &mut || {}))
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    let relative = nested.strip_prefix(&source).unwrap().join("payload");
    assert_eq!(fs::read_link(&source).unwrap(), destination);
    assert_eq!(fs::read(destination.join(&relative)).unwrap(), payload);
    assert_eq!(fs::read(backup.join(&relative)).unwrap(), payload);
    fs::write(destination.join(&relative), vec![43u8; 150_000]).unwrap();
    assert!(verify_tree(&backup, &destination, &mut |_| {}).is_err());
}

#[test]
fn copies_and_links_only_selected_original_and_keeps_backup() {
    let fixture = Fixture::new();
    let source = fixture.runner("launcher-a/GE");
    let other = fixture.runner("launcher-b/GE");
    let destination = fixture.path("shared/GE");
    fs::create_dir(source.join("bin")).unwrap();
    symlink("../runner", source.join("bin/link")).unwrap();
    let mut messages = Vec::new();
    let mut completed = 0;
    let backup = copy_and_replace(
        &source,
        &destination,
        &mut |message| messages.push(message),
        &mut || completed += 1,
    )
    .unwrap();
    assert_eq!(completed, 3);
    assert_eq!(fs::read_link(&source).unwrap(), destination);
    assert_eq!(fs::read(source.join("bin/link")).unwrap(), b"original");
    assert_eq!(fs::read(backup.join("runner")).unwrap(), b"original");
    assert!(messages
        .iter()
        .any(|message| message.starts_with("Copying:")));
    assert!(messages
        .iter()
        .any(|message| message.starts_with("Verifying:")));
    assert!(messages
        .iter()
        .any(|message| message.starts_with("Verifying backup:")));
    assert!(
        other.is_dir()
            && !fs::symlink_metadata(other)
                .unwrap()
                .file_type()
                .is_symlink()
    );
}

#[test]
fn estimates_file_operations_without_following_links() {
    let fixture = Fixture::new();
    let source = fixture.runner("launcher/GE");
    fs::create_dir(source.join("empty")).unwrap();
    fs::write(source.join("empty/zero"), b"").unwrap();
    symlink("../runner", source.join("empty/link")).unwrap();
    let selections = [
        Selection {
            kind: "proton".into(),
            name: "GE".into(),
            source: Some(source.display().to_string()),
        },
        Selection {
            kind: "wine".into(),
            name: "existing".into(),
            source: None,
        },
    ];
    assert_eq!(progress_total(&selections).unwrap(), 8);
    assert_eq!(progress_total(&[]).unwrap(), 0);
}

#[test]
fn never_overwrites_existing_destination() {
    let fixture = Fixture::new();
    let source = fixture.runner("launcher/GE");
    let destination = fixture.runner("shared/GE");
    fs::write(destination.join("runner"), b"existing").unwrap();
    assert!(copy_and_replace(&source, &destination, &mut |_| {}, &mut || {}).is_err());
    assert_eq!(fs::read(source.join("runner")).unwrap(), b"original");
    assert_eq!(fs::read(destination.join("runner")).unwrap(), b"existing");
    let empty = fixture.path("empty");
    fs::create_dir(&empty).unwrap();
    assert!(rename_atomic(&source, &empty, libc::RENAME_NOREPLACE).is_err());
    assert!(source.is_dir() && empty.is_dir());
}

#[test]
fn rejects_external_links_without_changing_original() {
    for target in ["../../outside", "/tmp/outside"] {
        let fixture = Fixture::new();
        let source = fixture.runner("launcher/GE");
        symlink(target, source.join("link")).unwrap();
        let destination = fixture.path("shared/GE");
        assert!(
            copy_and_replace(&source, &destination, &mut |_| {}, &mut || {})
                .unwrap_err()
                .contains("outside")
        );
        assert!(
            source.is_dir()
                && !fs::symlink_metadata(&source)
                    .unwrap()
                    .file_type()
                    .is_symlink()
        );
        assert!(!destination.exists());
    }
}

#[test]
fn failed_verification_restores_original() {
    let fixture = Fixture::new();
    let source = fixture.runner("launcher/GE");
    let destination = fixture.runner("shared/GE");
    fs::write(destination.join("runner"), b"different").unwrap();
    assert!(replace_with_link(&source, &destination, &mut |_| {}).is_err());
    assert!(
        source.is_dir()
            && !fs::symlink_metadata(&source)
                .unwrap()
                .file_type()
                .is_symlink()
    );
    assert_eq!(fs::read(source.join("runner")).unwrap(), b"original");
}

#[test]
fn failed_copy_keeps_original_and_cleans_scratch() {
    let fixture = Fixture::new();
    let source = fixture.runner("launcher/GE");
    let _socket = std::os::unix::net::UnixListener::bind(source.join("socket")).unwrap();
    let destination = fixture.path("shared/GE");
    let mut completed = 0;
    assert!(
        copy_and_replace(&source, &destination, &mut |_| {}, &mut || completed += 1)
            .unwrap_err()
            .contains("Unsupported")
    );
    assert!(completed < 3);
    assert!(source.is_dir() && !destination.exists());
    assert_eq!(fs::read_dir(fixture.path("shared")).unwrap().count(), 0);
}

#[test]
fn validates_all_selections_before_mutation() {
    let plan = MigrationPlan {
        groups: vec![Group {
            kind: "proton".into(),
            name: "GE".into(),
            shared_exists: false,
            shared_blocked: false,
            candidates: vec![Candidate {
                path: "/source/GE".into(),
                label: "Flatpak".into(),
                flatpak: true,
            }],
        }],
        warnings: vec![],
    };
    let selection = || Selection {
        kind: "proton".into(),
        name: "GE".into(),
        source: Some("/source/GE".into()),
    };
    assert!(validate_selections(&plan, &[selection()], false).is_err());
    assert!(validate_selections(&plan, &[selection(), selection()], true).is_err());
    assert!(validate_selections(&plan, &[selection()], true).is_ok());
}

#[test]
fn separating_a_link_keeps_shared_and_other_links() {
    let fixture = Fixture::new();
    let source = fixture.runner("shared/GE");
    fs::create_dir(fixture.path("launcher")).unwrap();
    let selected = fixture.path("launcher/GE");
    let other = fixture.path("launcher/other");
    symlink(&source, &selected).unwrap();
    symlink(&source, &other).unwrap();
    separate_link(&selected).unwrap();
    assert!(!fs::symlink_metadata(&selected)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read(selected.join("runner")).unwrap(), b"original");
    assert_eq!(fs::read_link(other).unwrap(), source);
    assert_eq!(fs::read(source.join("runner")).unwrap(), b"original");
}

#[test]
fn separating_failed_copy_leaves_link_untouched() {
    let fixture = Fixture::new();
    let source = fixture.runner("shared/GE");
    let _socket = std::os::unix::net::UnixListener::bind(source.join("socket")).unwrap();
    fs::create_dir(fixture.path("launcher")).unwrap();
    let link = fixture.path("launcher/GE");
    symlink(&source, &link).unwrap();
    assert!(separate_link(&link).is_err());
    assert_eq!(fs::read_link(link).unwrap(), source);
}

#[test]
fn moving_storage_preserves_original_links_and_backup() {
    let fixture = Fixture::new();
    let runner = fixture.runner("old/proton/GE");
    let old = fixture.path("old");
    let new = fixture.path("new");
    let link = fixture.path("launcher-link");
    symlink(&runner, &link).unwrap();
    let backup = move_storage(&old, &new, &[]).unwrap();
    assert_eq!(fs::read_link(&old).unwrap(), new);
    assert_eq!(fs::read(link.join("runner")).unwrap(), b"original");
    assert_eq!(
        fs::read(backup.join("proton/GE/runner")).unwrap(),
        b"original"
    );
}

#[test]
fn moving_storage_into_existing_empty_folder_preserves_folder() {
    let fixture = Fixture::new();
    let runner = fixture.runner("old/proton/GE");
    let new = fixture.path("chosen");
    fs::create_dir(&new).unwrap();
    fs::set_permissions(&new, fs::Permissions::from_mode(0o700)).unwrap();
    let before = fs::metadata(&new).unwrap();
    let backup = move_storage(&fixture.path("old"), &new, &[]).unwrap();
    let after = fs::metadata(&new).unwrap();
    assert_eq!((after.dev(), after.ino()), (before.dev(), before.ino()));
    assert_eq!(after.permissions().mode() & 0o7777, 0o700);
    assert_eq!(fs::read(new.join("proton/GE/runner")).unwrap(), b"original");
    assert_eq!(fs::read(runner.join("runner")).unwrap(), b"original");
    assert_eq!(
        fs::read(backup.join("proton/GE/runner")).unwrap(),
        b"original"
    );
}

#[test]
fn moving_storage_never_overwrites_destination() {
    let fixture = Fixture::new();
    let original = fixture.runner("old/proton/GE");
    let destination = fixture.runner("new/proton/GE");
    assert!(move_storage(&fixture.path("old"), &fixture.path("new"), &[]).is_err());
    assert_eq!(fs::read(original.join("runner")).unwrap(), b"original");
    assert_eq!(fs::read(destination.join("runner")).unwrap(), b"original");
    assert!(!fs::symlink_metadata(fixture.path("old"))
        .unwrap()
        .file_type()
        .is_symlink());
}
