use crate::launchers::config_home;
use crate::runners::{
    flatpak_id, locations, shared_link_in, shared_locations, shared_root, Location,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::io::{BufReader, Read};
use std::os::unix::{
    ffi::OsStrExt,
    fs::{symlink, MetadataExt, PermissionsExt},
};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
#[cfg(feature = "tauri-app")]
use tauri::{AppHandle, Emitter};

static MIGRATING: AtomicBool = AtomicBool::new(false);
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize)]
pub struct Candidate {
    pub path: String,
    pub label: String,
    pub flatpak: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub kind: String,
    pub name: String,
    pub shared_exists: bool,
    pub shared_blocked: bool,
    pub candidates: Vec<Candidate>,
}

#[derive(Serialize)]
pub struct MigrationPlan {
    pub groups: Vec<Group>,
    pub warnings: Vec<String>,
}

fn scan(local: &[Location], shared: &[Location]) -> Result<MigrationPlan, String> {
    let mut groups: BTreeMap<(String, String), Vec<Candidate>> = BTreeMap::new();
    let mut warnings = Vec::new();
    for location in local {
        let entries = match fs::read_dir(&location.path) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("Cannot inspect {}: {e}", location.path.display())),
        };
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| format!("Non-UTF-8 runner name in {}", location.path.display()))?;
            if name.starts_with('.') {
                continue;
            }
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_symlink() {
                warnings.push(format!("Skipped existing link {}.", entry.path().display()));
            } else if kind.is_dir() {
                groups
                    .entry((location.kind.into(), name))
                    .or_default()
                    .push(Candidate {
                        path: entry.path().display().to_string(),
                        label: format!(
                            "{}{}",
                            location.label,
                            if location.flatpak { " (Flatpak)" } else { "" }
                        ),
                        flatpak: location.flatpak,
                    });
            }
        }
    }
    let mut result = Vec::new();
    for ((kind, name), candidates) in groups {
        let destination = shared
            .iter()
            .find(|l| l.kind == kind)
            .ok_or("Unknown runner kind")?
            .path
            .join(&name);
        let (shared_exists, shared_blocked) = match fs::symlink_metadata(&destination) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => (true, false),
            Ok(_) => (false, true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (false, false),
            Err(e) => return Err(format!("Cannot inspect {}: {e}", destination.display())),
        };
        result.push(Group {
            kind,
            name,
            shared_exists,
            shared_blocked,
            candidates,
        });
    }
    Ok(MigrationPlan {
        groups: result,
        warnings,
    })
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn scan_runner_migration() -> Result<MigrationPlan, String> {
    tokio::task::spawn_blocking(|| scan(&locations(), &shared_locations()?))
        .await
        .map_err(|e| format!("Runner scan failed: {e}"))?
}

#[derive(Deserialize)]
pub struct Selection {
    pub kind: String,
    pub name: String,
    pub source: Option<String>,
}

#[derive(Serialize)]
pub struct MigrationResult {
    pub copied: usize,
    pub linked: usize,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Clone, Serialize)]
pub struct MigrationProgress {
    pub completed: u64,
    pub total: u64,
}

fn count_files(path: &Path) -> Result<u64, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Cannot inspect {}: {e}", path.display()))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(format!("Source {} is not a directory.", path.display()));
    }
    let mut count = 0u64;
    for entry in fs::read_dir(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let additional = if kind.is_dir() {
            count_files(&entry.path())?
        } else if kind.is_file() {
            1
        } else {
            0
        };
        count = count
            .checked_add(additional)
            .ok_or("Too many files to calculate migration progress.")?;
    }
    Ok(count)
}

fn progress_total(selections: &[Selection]) -> Result<u64, String> {
    let mut total = u64::try_from(selections.len()).map_err(|e| e.to_string())?;
    for selection in selections {
        if let Some(source) = &selection.source {
            let work = count_files(Path::new(source))?
                .checked_mul(3)
                .ok_or("Too many files to calculate migration progress.")?;
            total = total
                .checked_add(work)
                .ok_or("Too many files to calculate migration progress.")?;
        }
    }
    Ok(total)
}

fn validate_selections(
    plan: &MigrationPlan,
    selections: &[Selection],
    allow_flatpak: bool,
) -> Result<(), String> {
    let mut seen = HashSet::new();
    for selection in selections {
        if !seen.insert((&selection.kind, &selection.name)) {
            return Err("Duplicate runner selection.".into());
        }
        let group = plan
            .groups
            .iter()
            .find(|g| g.kind == selection.kind && g.name == selection.name)
            .ok_or_else(|| format!("{}: runner is no longer available; rescan.", selection.name))?;
        if group.shared_blocked
            || match &selection.source {
                Some(source) => {
                    group.shared_exists
                        || !group
                            .candidates
                            .iter()
                            .any(|c| &c.path == source && (allow_flatpak || !c.flatpak))
                }
                None => !group.shared_exists,
            }
        {
            return Err(format!(
                "{}: invalid selection or conflict changed; rescan.",
                selection.name
            ));
        }
    }
    Ok(())
}

fn copy_tree(
    source: &Path,
    dest: &Path,
    root: &Path,
    progress: &mut dyn FnMut(&Path),
) -> Result<(), String> {
    for entry in
        fs::read_dir(source).map_err(|e| format!("Cannot read {}: {e}", source.display()))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        let meta = fs::symlink_metadata(&from).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            let target = fs::read_link(&from).map_err(|e| e.to_string())?;
            let mut depth = from
                .parent()
                .unwrap()
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .components()
                .count();
            for component in target.components() {
                match component {
                    Component::Normal(_) => depth += 1,
                    Component::CurDir => {}
                    Component::ParentDir if depth > 0 => depth -= 1,
                    _ => {
                        return Err(format!(
                            "Link {} points outside the runner; cannot safely move it.",
                            from.display()
                        ))
                    }
                }
            }
            symlink(target, &to).map_err(|e| e.to_string())?;
        } else if meta.is_dir() {
            fs::create_dir(&to).map_err(|e| e.to_string())?;
            copy_tree(&from, &to, root, progress)?;
            fs::set_permissions(&to, meta.permissions()).map_err(|e| e.to_string())?;
        } else if meta.is_file() {
            progress(&from);
            fs::copy(&from, &to).map_err(|e| format!("Cannot copy {}: {e}", from.display()))?;
        } else {
            return Err(format!("Unsupported file type in {}.", from.display()));
        }
    }
    Ok(())
}

pub(crate) fn verify_tree(
    source: &Path,
    dest: &Path,
    progress: &mut dyn FnMut(&Path),
) -> Result<(), String> {
    verify_tree_inner(source, dest, progress, true)
}

fn verify_tree_inner(
    source: &Path,
    dest: &Path,
    progress: &mut dyn FnMut(&Path),
    check_root_permissions: bool,
) -> Result<(), String> {
    let source_meta = fs::symlink_metadata(source).map_err(|e| e.to_string())?;
    let dest_meta = fs::symlink_metadata(dest).map_err(|e| e.to_string())?;
    if !source_meta.is_dir()
        || !dest_meta.is_dir()
        || (check_root_permissions
            && source_meta.permissions().mode() & 0o7777 != dest_meta.permissions().mode() & 0o7777)
    {
        return Err(format!("Directory metadata differs: {}", source.display()));
    }
    let left: Vec<_> = fs::read_dir(source)
        .map_err(|e| e.to_string())?
        .map(|e| e.map(|e| e.file_name()))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let right: Vec<_> = fs::read_dir(dest)
        .map_err(|e| e.to_string())?
        .map(|e| e.map(|e| e.file_name()))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    if left.len() != right.len() || left.iter().any(|name| !right.contains(name)) {
        return Err(format!(
            "Directory changed during copy: {}",
            source.display()
        ));
    }
    for name in left {
        let a = source.join(&name);
        let b = dest.join(&name);
        let ma = fs::symlink_metadata(&a).map_err(|e| e.to_string())?;
        let mb = fs::symlink_metadata(&b).map_err(|e| e.to_string())?;
        if ma.file_type() != mb.file_type()
            || ma.permissions().mode() & 0o7777 != mb.permissions().mode() & 0o7777
        {
            return Err(format!(
                "File metadata changed during copy: {}",
                a.display()
            ));
        }
        if ma.file_type().is_symlink() {
            if fs::read_link(&a).map_err(|e| e.to_string())?
                != fs::read_link(&b).map_err(|e| e.to_string())?
            {
                return Err(format!("Link changed during copy: {}", a.display()));
            }
        } else if ma.is_dir() {
            verify_tree(&a, &b, progress)?;
        } else if ma.is_file() {
            progress(&a);
            let mut left = BufReader::new(fs::File::open(&a).map_err(|e| e.to_string())?);
            let mut right = BufReader::new(fs::File::open(&b).map_err(|e| e.to_string())?);
            let mut ab = [0; 65536];
            let mut bb = [0; 65536];
            loop {
                let n = left.read(&mut ab).map_err(|e| e.to_string())?;
                let m = right.read(&mut bb).map_err(|e| e.to_string())?;
                if n != m || ab[..n] != bb[..m] {
                    return Err(format!("File changed during copy: {}", a.display()));
                }
                if n == 0 {
                    break;
                }
            }
        } else {
            return Err(format!("Unsupported file type in {}.", a.display()));
        }
    }
    Ok(())
}

pub(crate) fn unique_dir(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    let path = parent.join(format!(
        ".penguindb-{prefix}-{}-{}",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
    Ok(path)
}

pub(crate) fn rename_atomic(from: &Path, to: &Path, flags: u32) -> Result<(), String> {
    let from = CString::new(from.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let to = CString::new(to.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // Both paths are local, validated paths; renameat2 prevents overwriting an existing runner.
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            flags,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}

fn replace_with_link(
    source: &Path,
    destination: &Path,
    progress: &mut dyn FnMut(&Path),
) -> Result<PathBuf, String> {
    let parent = source.parent().ok_or("Invalid runner source")?;
    let backup = parent.join(format!(
        ".penguindb-backup-{}-{}",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    symlink(destination, &backup)
        .map_err(|e| format!("Cannot prepare link {}: {e}", backup.display()))?;
    if let Err(e) = rename_atomic(source, &backup, libc::RENAME_EXCHANGE) {
        fs::remove_file(&backup)
            .map_err(|cleanup| format!("{e}; cannot remove {}: {cleanup}", backup.display()))?;
        return Err(format!("Cannot exchange {}: {e}", source.display()));
    }
    if let Err(e) = verify_tree(&backup, destination, progress) {
        if fs::read_link(source).is_ok_and(|link| link == destination) {
            rename_atomic(source, &backup, libc::RENAME_EXCHANGE)
                .map_err(|err| format!("{e}; original remains at {}: {err}", backup.display()))?;
            fs::remove_file(&backup)
                .map_err(|err| format!("{e}; cannot remove {}: {err}", backup.display()))?;
            return Err(e);
        }
        return Err(format!("{e}; original remains at {}", backup.display()));
    }
    Ok(backup)
}

fn copy_and_replace(
    source: &Path,
    destination: &Path,
    report: &mut dyn FnMut(String),
    advance: &mut dyn FnMut(),
) -> Result<PathBuf, String> {
    if !source.is_absolute() || !destination.is_absolute() {
        return Err("Runner paths must be absolute.".into());
    }
    let meta = fs::symlink_metadata(source).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(format!("Source {} is not a directory.", source.display()));
    }
    let parent = destination.parent().ok_or("Invalid shared destination")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    if fs::canonicalize(parent)
        .map_err(|e| e.to_string())?
        .starts_with(fs::canonicalize(source).map_err(|e| e.to_string())?)
    {
        return Err("Shared storage cannot be inside the source runner.".into());
    }
    if fs::symlink_metadata(destination).is_ok() {
        return Err(format!(
            "Shared destination {} already exists.",
            destination.display()
        ));
    }
    let scratch = unique_dir(parent, "copy")?;
    let result = (|| {
        report(format!("Copying {} to shared storage.", source.display()));
        let mut last = None;
        let mut started = false;
        let copied = copy_tree(source, &scratch, source, &mut |path| {
            if started {
                advance();
            }
            started = true;
            report_file(report, &mut last, "Copying", path)
        });
        if copied.is_ok() && started {
            advance();
        }
        copied?;
        fs::set_permissions(&scratch, meta.permissions()).map_err(|e| e.to_string())?;
        report("Verifying copied files against the original.".into());
        let mut last = None;
        let mut started = false;
        let verified = verify_tree(source, &scratch, &mut |path| {
            if started {
                advance();
            }
            started = true;
            report_file(report, &mut last, "Verifying", path)
        });
        if verified.is_ok() && started {
            advance();
        }
        verified?;
        if fs::symlink_metadata(destination).is_ok() {
            return Err(format!(
                "Shared destination {} already exists.",
                destination.display()
            ));
        }
        report(format!("Saving shared copy to {}.", destination.display()));
        rename_atomic(&scratch, destination, libc::RENAME_NOREPLACE)?;
        report("Replacing the original with a link and verifying its backup.".into());
        let mut last = None;
        let mut started = false;
        let replaced = replace_with_link(source, destination, &mut |path| {
            if started {
                advance();
            }
            started = true;
            report_file(report, &mut last, "Verifying backup", path)
        });
        if replaced.is_ok() && started {
            advance();
        }
        replaced.map_err(|e| {
            format!(
                "{e}; the copied shared runner remains at {}",
                destination.display()
            )
        })
    })();
    if scratch.exists() {
        if let Err(e) = fs::remove_dir_all(&scratch) {
            return Err(format!(
                "{}Cannot remove temporary copy {}: {e}",
                result
                    .as_ref()
                    .err()
                    .map(|error| format!("{error}; "))
                    .unwrap_or_default(),
                scratch.display()
            ));
        }
    }
    result
}

fn report_file(
    report: &mut dyn FnMut(String),
    last: &mut Option<Instant>,
    stage: &str,
    path: &Path,
) {
    if last.is_none_or(|time| time.elapsed() >= Duration::from_secs(1)) {
        report(format!("{stage}: {}", path.display()));
        *last = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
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
}

fn allow_access(location: &Location) -> Result<(), String> {
    allow_access_to(location, &shared_root()?)
}

fn allow_access_to(location: &Location, root: &Path) -> Result<(), String> {
    let id = flatpak_id(location.launcher).ok_or("Unknown Flatpak launcher")?;
    let permission = format!("--filesystem={}:ro", root.display());
    let output = std::process::Command::new("flatpak")
        .args(["override", "--user", &permission, id])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "Cannot grant access to {id}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub fn runner_storage_path() -> Result<String, String> {
    Ok(shared_root()?.display().to_string())
}

fn save_storage_path(root: &Path) -> Result<(), String> {
    let path = config_home().join("penguindb-desktop/runner-storage.json");
    let parent = path.parent().ok_or("Invalid configuration path")?;
    fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    let temp = parent.join(format!(
        ".runner-storage-{}-{}.tmp",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let text = serde_json::to_string(root).map_err(|e| e.to_string())?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .and_then(|mut f| {
                use std::io::Write;
                f.write_all(text.as_bytes())
            })
            .map_err(|e| format!("Cannot write {}: {e}", temp.display()))?;
        fs::rename(&temp, &path).map_err(|e| format!("Cannot save {}: {e}", path.display()))
    })();
    if temp.exists() {
        fs::remove_file(&temp).map_err(|e| format!("Cannot remove {}: {e}", temp.display()))?;
    }
    result
}

#[derive(Serialize)]
pub struct StorageChange {
    pub path: String,
    pub backup: Option<String>,
}

fn move_storage(old: &Path, new: &Path, flatpaks: &[Location]) -> Result<PathBuf, String> {
    let parent = new.parent().ok_or("Invalid new storage path")?;
    let scratch = unique_dir(parent, "storage-copy")?;
    let scratch_meta = fs::symlink_metadata(&scratch).map_err(|e| e.to_string())?;
    let copied = (|| {
        let meta = fs::symlink_metadata(old).map_err(|e| e.to_string())?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err("Current storage changed before the move.".into());
        }
        copy_tree(old, &scratch, old, &mut |_| {})?;
        fs::set_permissions(&scratch, meta.permissions()).map_err(|e| e.to_string())?;
        verify_tree(old, &scratch, &mut |_| {})?;
        fs::set_permissions(&scratch, fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        let created = match fs::create_dir(new) {
            Ok(()) => {
                fs::set_permissions(new, fs::Permissions::from_mode(0o700))
                    .map_err(|e| e.to_string())?;
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let destination = fs::symlink_metadata(new).map_err(|e| e.to_string())?;
                if !destination.is_dir() || destination.file_type().is_symlink() {
                    return Err("The new storage path must be a real directory.".into());
                }
                false
            }
            Err(e) => return Err(format!("Cannot create {}: {e}", new.display())),
        };
        if fs::read_dir(new)
            .map_err(|e| e.to_string())?
            .next()
            .transpose()
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Err(format!(
                "The new storage folder {} is not empty.",
                new.display()
            ));
        }
        let entries = fs::read_dir(&scratch)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        for entry in entries {
            let dest = new.join(entry.file_name());
            rename_atomic(&entry.path(), &dest, libc::RENAME_NOREPLACE)
                .map_err(|e| format!("Cannot copy to {}: {e}", dest.display()))?;
        }
        if created {
            fs::set_permissions(new, meta.permissions()).map_err(|e| e.to_string())?;
        }
        verify_tree_inner(old, new, &mut |_| {}, false)?;
        for location in flatpaks {
            allow_access_to(location, new)?;
        }
        let old_parent = old.parent().ok_or("Invalid old storage path")?;
        let backup = old_parent.join(format!(
            ".penguindb-storage-backup-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        symlink(new, &backup)
            .map_err(|e| format!("Cannot prepare storage link {}: {e}", backup.display()))?;
        if let Err(e) = rename_atomic(old, &backup, libc::RENAME_EXCHANGE) {
            fs::remove_file(&backup)
                .map_err(|cleanup| format!("{e}; cannot remove {}: {cleanup}", backup.display()))?;
            return Err(format!("Cannot move storage: {e}"));
        }
        if let Err(e) = verify_tree_inner(&backup, new, &mut |_| {}, false) {
            if !fs::read_link(old).is_ok_and(|link| link == new) {
                return Err(format!(
                    "{e}; original storage remains at {}",
                    backup.display()
                ));
            }
            rename_atomic(old, &backup, libc::RENAME_EXCHANGE).map_err(|err| {
                format!(
                    "{e}; original storage remains at {}: {err}",
                    backup.display()
                )
            })?;
            if !fs::read_link(&backup).is_ok_and(|link| link == new) {
                return Err(format!(
                    "{e}; changed entry retained at {}",
                    backup.display()
                ));
            }
            fs::remove_file(&backup)
                .map_err(|err| format!("{e}; cannot remove {}: {err}", backup.display()))?;
            return Err(e);
        }
        Ok(backup)
    })();
    if fs::symlink_metadata(&scratch)
        .is_ok_and(|meta| meta.dev() == scratch_meta.dev() && meta.ino() == scratch_meta.ino())
    {
        fs::remove_dir_all(&scratch)
            .map_err(|e| format!("Cannot remove temporary copy {}: {e}", scratch.display()))?;
    } else if fs::symlink_metadata(&scratch).is_ok() {
        return Err(format!(
            "Temporary path changed; it was retained at {}.",
            scratch.display()
        ));
    }
    copied.map_err(|e| {
        format!(
            "{e}; if a copy was created at {}, it has been retained.",
            new.display()
        )
    })
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn change_runner_storage(
    path: String,
    move_contents: bool,
    allow_flatpak: bool,
) -> Result<StorageChange, String> {
    let guard = begin_runner_operation()?;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        let requested = PathBuf::from(path);
        if !requested.is_absolute() || requested.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
            return Err("Choose an absolute folder path without . or .. components.".into());
        }
        let name = requested.file_name().ok_or("Cannot use the filesystem root as runner storage.")?;
        let parent = fs::canonicalize(requested.parent().ok_or("Invalid storage path")?)
            .map_err(|e| format!("The parent folder must exist: {e}"))?;
        let new = parent.join(name);
        for location in locations() {
            if new.starts_with(&location.path) || location.path.starts_with(&new) {
                return Err(format!("Storage cannot overlap launcher folder {}.", location.path.display()));
            }
        }
        let old = shared_root()?;
        if old == new { return Ok(StorageChange { path: old.display().to_string(), backup: None }); }
        let old_meta = match fs::symlink_metadata(&old) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => Some(meta),
            Ok(_) => return Err(format!("Current storage {} is not a real directory.", old.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("Cannot inspect {}: {e}", old.display())),
        };
        let old_real = if old_meta.is_some() { Some(fs::canonicalize(&old).map_err(|e| e.to_string())?) } else { None };
        if old_real.as_ref().is_some_and(|p| new.starts_with(p) || p.starts_with(&new)) {
            return Err("The old and new storage folders cannot contain each other.".into());
        }
        let new_meta = match fs::symlink_metadata(&new) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => Some(meta),
            Ok(_) => return Err("The new storage path must be a real directory.".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("Cannot inspect {}: {e}", new.display())),
        };
        if let Some(_) = new_meta {
            if fs::read_dir(&new).map_err(|e| e.to_string())?.next().transpose().map_err(|e| e.to_string())?.is_some() {
                return Err("The new storage folder must be empty.".into());
            }
        }
        let has_contents = match &old_meta {
            Some(_) => fs::read_dir(&old).map_err(|e| e.to_string())?.next().transpose().map_err(|e| e.to_string())?.is_some(),
            None => false,
        };
        if has_contents && !move_contents {
            return Err("The current storage is not empty. Move its contents or cancel.".into());
        }
        if !has_contents {
            let shared = shared_locations()?;
            for location in locations() {
                let entries = match fs::read_dir(&location.path) {
                    Ok(entries) => entries,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(format!("Cannot inspect {}: {e}", location.path.display())),
                };
                for entry in entries {
                    if shared_link_in(&entry.map_err(|e| e.to_string())?.path(), &shared) {
                        return Err("Launcher links to the old storage still exist. Restore their targets before changing the folder.".into());
                    }
                }
            }
            save_storage_path(&new)?;
            return Ok(StorageChange { path: new.display().to_string(), backup: None });
        }
        let shared = shared_locations()?;
        let mut flatpaks = Vec::new();
        for location in locations().into_iter().filter(|l| l.flatpak) {
            let entries = match fs::read_dir(&location.path) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(format!("Cannot inspect {}: {e}", location.path.display())),
            };
            for entry in entries {
                if shared_link_in(&entry.map_err(|e| e.to_string())?.path(), &shared) {
                    if !allow_flatpak { return Err("Flatpak launcher links exist. Explicitly allow access to the new folder before moving.".into()); }
                    flatpaks.push(location);
                    break;
                }
            }
        }
        let backup = move_storage(&old, &new, &flatpaks)?;
        if let Err(e) = save_storage_path(&new) {
            if fs::read_link(&old).is_ok_and(|target| target == new) {
                rename_atomic(&old, &backup, libc::RENAME_EXCHANGE).map_err(|err| format!("{e}; original storage remains at {}: {err}", backup.display()))?;
                if !fs::read_link(&backup).is_ok_and(|link| link == new) {
                    return Err(format!("{e}; changed entry retained at {}", backup.display()));
                }
                fs::remove_file(&backup).map_err(|err| format!("{e}; cannot remove {}: {err}", backup.display()))?;
                return Err(format!("{e}; original storage restored, copied data remains at {}", new.display()));
            }
            return Err(format!("{e}; original storage remains at {}", backup.display()));
        }
        Ok(StorageChange { path: new.display().to_string(), backup: Some(backup.display().to_string()) })
    }).await.map_err(|e| format!("Cannot change runner storage: {e}"))?
}

fn link_others(
    destination: &Path,
    source: Option<&Path>,
    kind: &str,
    name: &str,
    allow_flatpak: bool,
    local: &[Location],
    result: &mut MigrationResult,
) {
    for location in local.iter().filter(|l| l.kind == kind) {
        let path = location.path.join(name);
        if source == Some(path.as_path()) {
            continue;
        }
        if location.rename_to_tag && matches!(kind, "dxvk" | "vkd3d") {
            result.warnings.push(format!("{}: not linked automatically; this launcher uses a different version naming format.", location.label));
            continue;
        }
        if location.flatpak {
            if !allow_flatpak {
                result.warnings.push(format!(
                    "{} (Flatpak): not linked without permission to access shared storage.",
                    location.label
                ));
                continue;
            }
            if let Err(e) = allow_access(location) {
                result.warnings.push(e);
                continue;
            }
        }
        if fs::symlink_metadata(&path).is_ok() {
            if fs::read_link(&path).is_ok_and(|p| p == destination) {
                continue;
            }
            result
                .warnings
                .push(format!("Kept existing {}.", path.display()));
            continue;
        }
        match fs::create_dir_all(&location.path).and_then(|_| symlink(destination, &path)) {
            Ok(()) => result.linked += 1,
            Err(e) => result
                .warnings
                .push(format!("Cannot link {}: {e}", path.display())),
        }
    }
}

pub(crate) struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        MIGRATING.store(false, Ordering::Release);
    }
}

pub(crate) fn begin_runner_operation() -> Result<Guard, String> {
    if MIGRATING
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return Err("Another runner operation is already running.".into());
    }
    Ok(Guard)
}

#[cfg(any(feature = "tauri-app", test))]
fn separate_link(path: &Path) -> Result<(), String> {
    let target = fs::read_link(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let link_meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    let source =
        fs::canonicalize(path).map_err(|e| format!("Cannot resolve {}: {e}", path.display()))?;
    let meta = fs::metadata(&source).map_err(|e| e.to_string())?;
    if !meta.is_dir() {
        return Err(format!("{} does not point to a directory.", path.display()));
    }
    let scratch = unique_dir(path.parent().ok_or("Invalid link path")?, "separate")?;
    let scratch_meta = fs::symlink_metadata(&scratch).map_err(|e| e.to_string())?;
    let same_inode = |path: &Path, original: &fs::Metadata| {
        fs::symlink_metadata(path)
            .is_ok_and(|meta| meta.dev() == original.dev() && meta.ino() == original.ino())
    };
    let result = (|| {
        copy_tree(&source, &scratch, &source, &mut |_| {})?;
        fs::set_permissions(&scratch, meta.permissions()).map_err(|e| e.to_string())?;
        verify_tree(&source, &scratch, &mut |_| {})?;
        if !same_inode(path, &link_meta)
            || fs::read_link(path).map_err(|e| e.to_string())? != target
        {
            return Err(format!("{} changed during copying.", path.display()));
        }
        rename_atomic(path, &scratch, libc::RENAME_EXCHANGE)?;
        if !same_inode(&scratch, &link_meta) || !same_inode(path, &scratch_meta) {
            return Err(format!(
                "Paths changed during copying; inspect {} and {} before retrying.",
                path.display(),
                scratch.display()
            ));
        }
        let verification = verify_tree(&source, path, &mut |_| {});
        if let Err(e) = verification {
            rename_atomic(path, &scratch, libc::RENAME_EXCHANGE).map_err(|err| {
                format!(
                    "{e}; cannot restore original at {}: {err}",
                    scratch.display()
                )
            })?;
            if !same_inode(&scratch, &scratch_meta) {
                return Err(format!(
                    "{e}; a changed folder remains at {}",
                    scratch.display()
                ));
            }
            return Err(e);
        }
        fs::remove_file(&scratch).map_err(|e| {
            format!(
                "Copy installed, but original link remains at {}: {e}",
                scratch.display()
            )
        })
    })();
    if same_inode(&scratch, &scratch_meta) {
        fs::remove_dir_all(&scratch).map_err(|e| {
            format!(
                "{}; cannot remove {}: {e}",
                result.as_ref().err().cloned().unwrap_or_default(),
                scratch.display()
            )
        })?;
    }
    result
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn separate_shared_runners() -> Result<MigrationResult, String> {
    let guard = begin_runner_operation()?;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        let shared = shared_locations()?;
        let mut result = MigrationResult {
            copied: 0,
            linked: 0,
            warnings: Vec::new(),
            errors: Vec::new(),
        };
        for location in locations() {
            let entries = match fs::read_dir(&location.path) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    result
                        .errors
                        .push(format!("Cannot inspect {}: {e}", location.path.display()));
                    continue;
                }
            };
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(e) => {
                        result.errors.push(e.to_string());
                        continue;
                    }
                };
                let path = entry.path();
                if !shared
                    .iter()
                    .filter(|l| l.kind == location.kind)
                    .any(|l| shared_link_in(&path, std::slice::from_ref(l)))
                {
                    continue;
                }
                match separate_link(&path) {
                    Ok(()) => result.copied += 1,
                    Err(e) => result.errors.push(format!("{}: {e}", path.display())),
                }
            }
        }
        Ok(result)
    })
    .await
    .map_err(|e| format!("Cannot separate shared runners: {e}"))?
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn migrate_runners(
    app: AppHandle,
    selections: Vec<Selection>,
    allow_flatpak: bool,
) -> Result<MigrationResult, String> {
    let progress_app = app.clone();
    migrate_runners_with_progress(
        selections,
        allow_flatpak,
        move |message| {
            if let Err(error) = app.emit("runner-migration-progress", &message) {
                eprintln!("Cannot report runner migration progress: {error}");
            }
        },
        move |progress| {
            if let Err(error) = progress_app.emit("runner-migration-file-progress", progress) {
                eprintln!("Cannot report runner migration file progress: {error}");
            }
        },
    )
    .await
}

pub(crate) async fn migrate_runners_with_progress(
    selections: Vec<Selection>,
    allow_flatpak: bool,
    report_log: impl Fn(String) + Send + Sync + 'static,
    report_progress: impl Fn(MigrationProgress) + Send + Sync + 'static,
) -> Result<MigrationResult, String> {
    let guard = begin_runner_operation()?;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        let mut report = |message: String| report_log(message);
        report("Checking launcher folders and validating selections.".into());
        let local = locations();
        let shared = shared_locations()?;
        let plan = scan(&local, &shared)?;
        validate_selections(&plan, &selections, allow_flatpak)?;
        report("Counting files to estimate migration progress.".into());
        let total = progress_total(&selections)?;
        let emit_progress = |completed| {
            report_progress(MigrationProgress { completed, total });
        };
        emit_progress(0);
        let mut completed = 0u64;
        let mut last_update = Instant::now();
        let mut advance = || {
            completed = completed.saturating_add(1);
            if last_update.elapsed() >= Duration::from_millis(200) {
                emit_progress(completed);
                last_update = Instant::now();
            }
        };
        let mut result = MigrationResult { copied: 0, linked: 0, warnings: plan.warnings, errors: Vec::new() };
        for selection in selections {
            report(format!("Processing {} ({}).", selection.name, selection.kind));
            let Some(group) = plan.groups.iter().find(|g| g.kind == selection.kind && g.name == selection.name) else {
                result.errors.push(format!("{}: runner is no longer available; rescan.", selection.name));
                continue;
            };
            if group.shared_blocked {
                result.errors.push(format!("{}: the shared destination is occupied.", selection.name));
                continue;
            }
            let destination = shared.iter().find(|l| l.kind == group.kind).ok_or("Unknown runner kind")?.path.join(&group.name);
            let source = if let Some(source) = &selection.source {
                if group.shared_exists || !group.candidates.iter().any(|c| &c.path == source) {
                    result.errors.push(format!("{}: conflict changed; rescan.", selection.name));
                    continue;
                }
                let path = PathBuf::from(source);
                let location = local.iter().find(|l| path.parent() == Some(l.path.as_path()) && l.kind == group.kind).ok_or("Invalid runner source")?;
                if location.flatpak {
                    if !allow_flatpak { result.errors.push(format!("{}: Flatpak access must be enabled before replacing its original folder.", selection.name)); continue; }
                    report(format!("Granting Flatpak access for {}.", location.label));
                    if let Err(e) = allow_access(location) { result.errors.push(e); continue; }
                }
                let backup = match copy_and_replace(&path, &destination, &mut report, &mut advance) {
                    Ok(backup) => backup,
                    Err(e) => {
                        let error = format!("{}: {e}", selection.name);
                        report(format!("Error: {error}"));
                        result.errors.push(error);
                        continue;
                    }
                };
                report(format!("Original backup retained at {}.", backup.display()));
                result.warnings.push(format!("Original backup kept at {}. Remove it manually only after closing the launcher and checking the shared runner.", backup.display()));
                result.copied += 1;
                result.linked += 1;
                Some(path)
            } else if group.shared_exists {
                report(format!("Using existing shared copy at {}.", destination.display()));
                None
            } else {
                result.errors.push(format!("{}: no shared copy exists.", selection.name));
                continue;
            };
            report(format!("Linking {} to compatible launcher folders.", selection.name));
            let linked = result.linked;
            let warnings = result.warnings.len();
            link_others(&destination, source.as_deref(), &group.kind, &group.name, allow_flatpak, &local, &mut result);
            report(format!("Created {} additional launcher links.", result.linked - linked));
            for warning in &result.warnings[warnings..] { report(format!("Warning: {warning}")); }
            advance();
        }
        drop(advance);
        emit_progress(completed);
        report(format!("Finished: {} copied, {} links, {} errors.", result.copied, result.linked, result.errors.len()));
        Ok(result)
    }).await.map_err(|e| format!("Runner migration failed: {e}"))?
}
